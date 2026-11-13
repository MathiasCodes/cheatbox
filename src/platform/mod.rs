//! Platform integration: showing and hiding the popup.
//!
//! For now only the generic winit implementation exists. Windows (`ShowWindow` and
//! `SetForegroundWindow`, hotkey, single instance) follows in milestone 4, KDE
//! (D-Bus service and KWin script) in milestone 6.

mod generic;

pub use generic::{hide_popup, show_popup};
