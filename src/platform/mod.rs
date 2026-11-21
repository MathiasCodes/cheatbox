//! Platform integration: single instance, forwarded requests, global hotkey,
//! showing and hiding the popup.
//!
//! Windows has its own implementation (`ShowWindow` and `SetForegroundWindow`,
//! hotkey, named mutex and pipe). Linux uses a D-Bus service and, on KDE Plasma,
//! a KWin script. Other platforms use the generic winit fallback.

#[cfg(not(any(windows, target_os = "linux")))]
mod generic;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
use self::windows as imp;
#[cfg(not(any(windows, target_os = "linux")))]
use generic as imp;
#[cfg(target_os = "linux")]
use linux as imp;

#[cfg(target_os = "linux")]
pub use imp::APP_ID;
pub use imp::{
    InstanceGuard, PopupControl, acquire_instance, attach_console, focus_window, forward,
    is_resident, start_request_server,
};

/// A request to the running instance, from the command line or forwarded by a
/// second instance. On Windows, forwarded requests are sent as one line with the
/// request name; on Linux, as D-Bus method calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Show,
    Toggle,
    Quit,
}

impl Request {
    /// Name on the command line and in the forwarding protocol.
    pub fn name(self) -> &'static str {
        match self {
            Request::Show => "show",
            Request::Toggle => "toggle",
            Request::Quit => "quit",
        }
    }

    pub fn from_name(name: &str) -> Option<Request> {
        [Request::Show, Request::Toggle, Request::Quit]
            .into_iter()
            .find(|request| request.name() == name)
    }

    /// The request as sent to the running instance, terminated by a line feed.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn to_line(self) -> String {
        format!("{}\n", self.name())
    }

    /// Parses a received line; surrounding white space is ignored.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn parse_line(line: &str) -> Option<Request> {
        Request::from_name(line.trim())
    }
}

/// What the platform reports to the application.
#[derive(Debug)]
pub enum PlatformEvent {
    /// The popup was shown. `context` identifies the application that was in the
    /// foreground before: the process image name on Windows, for example `Code.exe`,
    /// the window resource class on KDE, for example `code`. `reuse_focus` is
    /// true only when KWin cancels a pending hide before minimising the popup.
    Activated {
        context: Option<String>,
        reuse_focus: bool,
    },
    /// The platform hid the popup, for example on the hotkey.
    Hidden,
    /// KWin requests a hide; acknowledge only after the UI has finished any
    /// in-flight paint and handled the event, before KWin minimises the popup.
    #[cfg(target_os = "linux")]
    HideRequested {
        acknowledged: futures_channel::oneshot::Sender<()>,
    },
}

/// Result of [`acquire_instance`].
pub enum Instance {
    /// This process is the only instance; keep the guard until it exits.
    Primary(InstanceGuard),
    /// Another instance is running; forward the request to it.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    Secondary,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_lines_round_trip() {
        for request in [Request::Show, Request::Toggle, Request::Quit] {
            assert_eq!(Request::parse_line(&request.to_line()), Some(request));
        }
        assert_eq!(Request::to_line(Request::Toggle), "toggle\n");
        assert_eq!(Request::parse_line(" show\r\n"), Some(Request::Show));
        assert_eq!(Request::parse_line("Show"), None);
        assert_eq!(Request::parse_line(""), None);
    }
}
