//! D-Bus service `io.github.cheatbox.Cheatbox` and the calls Cheatbox makes.
//!
//! zbus 6 has no blocking API; its default runtime runs a connection while a
//! thread is inside `zbus::block_on`. The service connection therefore lives on
//! its own thread, which stays inside `block_on` for the life of the process.
//! Outgoing calls use a short-lived connection of their own.

use std::sync::mpsc;
use std::thread;

use futures_channel::oneshot;
use zbus::Connection;

use super::{PlatformEvent, Request, SHARED};

/// Well-known name of the running instance.
pub const SERVICE: &str = "io.github.cheatbox.Cheatbox";
pub const OBJECT_PATH: &str = "/io/github/cheatbox/Cheatbox";
pub const INTERFACE: &str = "io.github.cheatbox.Cheatbox";

const KWIN_SERVICE: &str = "org.kde.KWin";
const BUS_SERVICE: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";

/// Global shortcuts of KWin, including those registered by KWin scripts.
const ACCEL_SERVICE: &str = "org.kde.kglobalaccel";
const ACCEL_PATH: &str = "/component/kwin";
const ACCEL_INTERFACE: &str = "org.kde.kglobalaccel.Component";

/// The service object; its state is in [`SHARED`].
struct Service;

// zbus otherwise spawns handlers that may run out of order. A rapid hide/show
// must process Hidden before Activate; awaiting the UI ack yields the runtime.
#[zbus::interface(name = "io.github.cheatbox.Cheatbox", spawn = false)]
impl Service {
    /// The KWin script shows the popup; `resource_class` is that of the window
    /// that was active before, empty if there was none. `reuse_focus` means it
    /// cancelled a pending hide before the popup was minimised.
    fn activate(&self, resource_class: String, reuse_focus: bool) {
        let context = Some(resource_class).filter(|class| !class.is_empty());
        SHARED.notify(PlatformEvent::Activated {
            context,
            reuse_focus,
        });
    }

    /// Reply only after the UI event loop has processed the hide. Awaiting
    /// yields the D-Bus runtime; later calls are handled in order after the ack.
    async fn hidden(&self) {
        wait_for_ui_hide(|acknowledged| {
            SHARED.notify(PlatformEvent::HideRequested { acknowledged })
        })
        .await;
    }

    /// `cheatbox show` of another instance.
    fn show(&self) {
        SHARED.request(Request::Show);
    }

    /// `cheatbox toggle` of another instance.
    fn toggle(&self) {
        SHARED.request(Request::Toggle);
    }

    /// `cheatbox quit` of another instance.
    fn quit(&self) {
        SHARED.request(Request::Quit);
    }
}

/// Keep the D-Bus reply pending until the UI thread has handled the hide. The
/// sender crosses the event loop; only that thread may complete it.
async fn wait_for_ui_hide(notify: impl FnOnce(oneshot::Sender<()>)) {
    let (acknowledged, finished) = oneshot::channel();
    notify(acknowledged);
    let _ = finished.await;
}

/// Name of the D-Bus method for a request.
fn method(request: Request) -> &'static str {
    match request {
        Request::Show => "Show",
        Request::Toggle => "Toggle",
        Request::Quit => "Quit",
    }
}

/// Starts the service thread and requests the well-known name. Returns whether
/// KWin runs in this session, or `None` if another instance owns the name.
pub fn start_service() -> Result<Option<bool>, String> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("cheatbox-dbus".to_string())
        .spawn(move || zbus::block_on(serve(sender)))
        .map_err(|error| format!("cannot start the D-Bus thread: {error}"))?;
    receiver
        .recv()
        .map_err(|_| "the D-Bus thread ended unexpectedly".to_string())?
}

/// Owns the name and serves the service object for the rest of the process.
async fn serve(started: mpsc::Sender<Result<Option<bool>, String>>) {
    // The name is requested without allowing replacement (and without queueing,
    // which zbus always sets), so a second instance cannot take it over.
    let connection = zbus::connection::Builder::session()
        .name(SERVICE)
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .serve_at(OBJECT_PATH, Service)
        .build()
        .await;
    let connection = match connection {
        Ok(connection) => connection,
        Err(zbus::Error::NameTaken) => {
            let _ = started.send(Ok(None));
            return;
        }
        Err(error) => {
            let _ = started.send(Err(format!(
                "cannot connect to the D-Bus session bus: {error}"
            )));
            return;
        }
    };
    let kwin = has_owner(&connection, KWIN_SERVICE).await.unwrap_or(false);
    let _ = started.send(Ok(Some(kwin)));
    std::future::pending::<()>().await;
}

/// Whether `name` currently has an owner on the bus.
async fn has_owner(connection: &Connection, name: &str) -> zbus::Result<bool> {
    connection
        .call_method(
            Some(BUS_SERVICE),
            BUS_PATH,
            Some(BUS_SERVICE),
            "NameHasOwner",
            &(name,),
        )
        .await?
        .body()
        .deserialize()
}

/// Sends `request` to the running instance.
pub fn forward(request: Request) -> Result<(), String> {
    zbus::block_on(async {
        let connection = Connection::session().await?;
        connection
            .call_method(
                Some(SERVICE),
                OBJECT_PATH,
                Some(INTERFACE),
                method(request),
                &(),
            )
            .await
    })
    .map(|_| ())
    .map_err(|error| format!("cannot reach the running instance: {error}"))
}

/// Triggers the shortcut action of the KWin script as if its shortcut had been
/// pressed, on a thread of its own so the UI does not wait for D-Bus.
pub fn invoke_script_shortcut() {
    let spawned = thread::Builder::new()
        .name("cheatbox-show".to_string())
        .spawn(|| {
            let result = zbus::block_on(async {
                let connection = Connection::session().await?;
                connection
                    .call_method(
                        Some(ACCEL_SERVICE),
                        ACCEL_PATH,
                        Some(ACCEL_INTERFACE),
                        "invokeShortcut",
                        &(super::kwin::SHORTCUT_NAME,),
                    )
                    .await
            });
            if let Err(error) = result {
                eprintln!("cheatbox: cannot show the popup through KWin: {error}");
            }
        });
    if let Err(error) = spawned {
        eprintln!("cheatbox: cannot start a thread to show the popup: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_map_to_interface_methods() {
        assert_eq!(method(Request::Show), "Show");
        assert_eq!(method(Request::Toggle), "Toggle");
        assert_eq!(method(Request::Quit), "Quit");
    }

    #[test]
    fn hide_reply_waits_for_the_ui_acknowledgement() {
        let (notify, event) = mpsc::channel();
        let (complete, replied) = mpsc::channel();
        let service = thread::spawn(move || {
            zbus::block_on(wait_for_ui_hide(|acknowledged| {
                notify.send(acknowledged).unwrap();
            }));
            complete.send(()).unwrap();
        });

        let acknowledged = event.recv().unwrap();
        assert!(replied.try_recv().is_err());
        acknowledged.send(()).unwrap();
        replied.recv().unwrap();
        service.join().unwrap();
    }
}
