//! Platform integration: single instance, forwarded requests, global hotkey,
//! showing and hiding the popup, the trash.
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

use std::io;
use std::path::Path;

use cheatbox::core::Foreground;

#[cfg(target_os = "linux")]
pub use imp::APP_ID;
#[cfg(target_os = "linux")]
pub use imp::set_visibility as linux_set_visibility;
#[cfg(target_os = "linux")]
pub use imp::visibility_epoch as linux_epoch;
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
    Quit,
}

impl Request {
    /// Name on the command line and in the forwarding protocol.
    pub fn name(self) -> &'static str {
        match self {
            Request::Show => "show",
            Request::Quit => "quit",
        }
    }

    pub fn from_name(name: &str) -> Option<Request> {
        [Request::Show, Request::Quit]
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
    #[cfg(target_os = "linux")]
    PrepareShow {
        reply: futures_channel::oneshot::Sender<(i32, bool)>,
    },
    /// The popup was shown. `context` is the window that was in the foreground
    /// before; `None` if there was none or it is unknown.
    Activated {
        context: Option<Foreground>,
        /// KWin's sequence number shared with the preceding PopupFocus(true).
        /// Other platforms do not send one.
        serial: Option<i32>,
        epoch: i32,
    },
    /// KWin reports its authoritative active-window state. Sequence numbers
    /// reject notifications delivered out of order across D-Bus connections.
    #[cfg(target_os = "linux")]
    PopupFocus {
        active: bool,
        serial: i32,
        epoch: i32,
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

/// Moves a file to the trash: the recycle bin on Windows, the freedesktop.org
/// trash on Linux.
pub fn move_to_trash(path: &Path) -> io::Result<()> {
    trash::delete(path).map_err(|error| io::Error::other(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_lines_round_trip() {
        for request in [Request::Show, Request::Quit] {
            assert_eq!(Request::parse_line(&request.to_line()), Some(request));
        }
        assert_eq!(Request::parse_line("toggle\n"), None);
        assert_eq!(Request::parse_line(" show\r\n"), Some(Request::Show));
        assert_eq!(Request::parse_line("Show"), None);
        assert_eq!(Request::parse_line(""), None);
    }
}
