//! The embedded KWin script: written to a file, loaded and started through the
//! KWin scripting interface on D-Bus, unloaded on exit.

use std::path::PathBuf;

use zbus::Connection;

use super::APP_ID;
use super::dbus::{INTERFACE, OBJECT_PATH, SERVICE};

/// Plugin name of the loaded script; a stale script of this name is unloaded first.
const PLUGIN_NAME: &str = "cheatbox";
/// Unique name of the shortcut action; the key a user assigns in the system
/// settings is stored under it, so it must not change.
pub const SHORTCUT_NAME: &str = "Cheatbox Show Popup";
/// Name of the shortcut in the system settings.
const SHORTCUT_TEXT: &str = "Cheatbox: show popup";
/// Default key of the shortcut, in Qt's key sequence notation.
const SHORTCUT_KEYS: &str = "Meta+Y";

const KWIN_SERVICE: &str = "org.kde.KWin";
const SCRIPTING_PATH: &str = "/Scripting";
const SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
const SCRIPT_INTERFACE: &str = "org.kde.kwin.Script";
const SCRIPT_TEMPLATE: &str = include_str!("kwin_script.js");

/// Where the script is written: the user's runtime directory, else the temporary
/// directory with the process id, since that is shared by all users.
fn script_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir).join("cheatbox-kwin.js"),
        None => std::env::temp_dir().join(format!("cheatbox-kwin-{}.js", std::process::id())),
    }
}

/// The script with its constants filled in. Rust's debug format of these ASCII
/// strings is a valid JavaScript string literal.
fn script_text() -> String {
    [
        ("__SERVICE__", SERVICE),
        ("__OBJECT_PATH__", OBJECT_PATH),
        ("__INTERFACE__", INTERFACE),
        ("__APP_ID__", APP_ID),
        ("__SHORTCUT_NAME__", SHORTCUT_NAME),
        ("__SHORTCUT_TEXT__", SHORTCUT_TEXT),
        ("__SHORTCUT_KEYS__", SHORTCUT_KEYS),
    ]
    .into_iter()
    .fold(SCRIPT_TEMPLATE.to_string(), |text, (placeholder, value)| {
        text.replace(placeholder, &format!("{value:?}"))
    })
}

async fn call_scripting<B>(
    connection: &Connection,
    method: &str,
    body: &B,
) -> zbus::Result<zbus::Message>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    connection
        .call_method(
            Some(KWIN_SERVICE),
            SCRIPTING_PATH,
            Some(SCRIPTING_INTERFACE),
            method,
            body,
        )
        .await
}

/// Writes the script, unloads a stale instance of it, loads and starts it.
pub fn load_script() -> Result<(), String> {
    let path = script_path();
    std::fs::write(&path, script_text())
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    let path = path.to_string_lossy().into_owned();
    zbus::block_on(async {
        let connection = Connection::session()
            .await
            .map_err(|error| format!("cannot connect to the D-Bus session bus: {error}"))?;
        let loaded: bool = call_scripting(&connection, "isScriptLoaded", &(PLUGIN_NAME,))
            .await
            .and_then(|reply| reply.body().deserialize())
            .map_err(|error| format!("KWin scripting interface not available: {error}"))?;
        if loaded {
            // A script left behind by a crashed instance.
            call_scripting(&connection, "unloadScript", &(PLUGIN_NAME,))
                .await
                .map_err(|error| format!("cannot unload the previous script: {error}"))?;
        }
        let id: i32 = call_scripting(&connection, "loadScript", &(path.as_str(), PLUGIN_NAME))
            .await
            .and_then(|reply| reply.body().deserialize())
            .map_err(|error| format!("loadScript failed: {error}"))?;
        if id < 0 {
            return Err(format!("loadScript returned {id}"));
        }
        // Plasma 6: every loaded script is an object with a `run` method; starting
        // all loaded scripts is the fallback.
        let script = format!("{SCRIPTING_PATH}/Script{id}");
        let run = connection
            .call_method(
                Some(KWIN_SERVICE),
                script.as_str(),
                Some(SCRIPT_INTERFACE),
                "run",
                &(),
            )
            .await;
        if run.is_err() {
            call_scripting(&connection, "start", &())
                .await
                .map_err(|error| format!("cannot start the script: {error}"))?;
        }
        Ok(())
    })
}

/// Unloads the script and removes its file. Errors are only reported, since the
/// process is exiting.
pub fn unload_script() {
    let result = zbus::block_on(async {
        let connection = Connection::session().await?;
        call_scripting(&connection, "unloadScript", &(PLUGIN_NAME,)).await
    });
    if let Err(error) = result {
        eprintln!("cheatbox: cannot unload the KWin script: {error}");
    }
    let _ = std::fs::remove_file(script_path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_has_all_placeholders_filled() {
        let text = script_text();
        assert!(!text.contains("__"), "unfilled placeholder in the script");
        assert!(text.contains(r#"const APP_ID = "io.github.cheatbox.Cheatbox";"#));
        assert!(text.contains(r#"const SHORTCUT_KEYS = "Meta+Y";"#));
        assert!(text.contains(r#"const SERVICE = "io.github.cheatbox.Cheatbox";"#));
    }

    #[test]
    fn script_restores_and_focuses_before_reporting_activation() {
        let text = script_text();
        let show = text
            .split("function show(popup, epoch) {")
            .nth(1)
            .expect("show function")
            .split("\n}")
            .next()
            .expect("show body");
        let position = |line: &str| show.find(line).unwrap_or_else(|| panic!("missing {line}"));
        assert!(position("const resourceClass =") < position("popup.minimized = false;"));
        assert!(position("const caption =") < position("popup.minimized = false;"));
        assert!(position("popup.minimized = false;") < position("workspace.activeWindow = popup;"));
        assert!(
            position("workspace.activeWindow = popup;")
                < position("\"Activate\", resourceClass, caption")
        );
        assert!(show.contains("reportFocus(true, epoch);"));
        assert!(text.contains("\"PopupFocus\", active, serial, epoch"));
        assert!(show.contains("\"Activate\", resourceClass, caption, serial, epoch"));
    }

    #[test]
    fn script_uses_kwin_activation_signal_and_no_longer_sends_hidden() {
        let text = script_text();
        assert!(text.contains("workspace.windowActivated.connect(function (window) {"));
        assert!(text.contains("reportFocus(isPopup(window) && !window.minimized, currentEpoch);"));
        assert!(text.contains("\"PrepareShow\", function (epoch, hidden)"));
        assert!(!text.contains("\"Hidden\""));
    }
}
