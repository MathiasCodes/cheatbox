//! Fallback for platforms without their own integration: plain winit window calls,
//! no hotkey, no single instance. The process is not resident: the popup is shown
//! at start and the process exits when it is hidden.

use winit::window::Window;

use super::{Instance, PlatformEvent, Request};

/// Whether the process stays resident with the popup hidden.
pub fn is_resident() -> bool {
    false
}

/// Placeholder; there is no single-instance lock.
pub struct InstanceGuard;

/// Every process is the primary instance.
pub fn acquire_instance() -> Result<Instance, String> {
    Ok(Instance::Primary(InstanceGuard))
}

/// Never called, since there is never a second instance.
pub fn forward(request: Request) -> Result<(), String> {
    Err(format!(
        "cannot forward \"{}\": not supported on this platform",
        request.name()
    ))
}

/// There is nothing to receive requests from.
pub fn start_request_server(_deliver: impl Fn(Request) + Send + 'static) -> Result<(), String> {
    Ok(())
}

/// Console output works as it is.
pub fn attach_console() {}

/// Shows and hides the popup window.
pub struct PopupControl {
    notify: Box<dyn Fn(PlatformEvent) + Send + Sync>,
}

impl PopupControl {
    /// The hotkey is not supported here and therefore ignored.
    pub fn new(
        _window: &Window,
        _hotkey: &str,
        notify: impl Fn(PlatformEvent) + Send + Sync + 'static,
    ) -> Result<(Self, Vec<String>), String> {
        Ok((
            PopupControl {
                notify: Box::new(notify),
            },
            Vec::new(),
        ))
    }

    /// Makes the popup visible, gives it the keyboard focus and reports the activation.
    pub fn show(&self, window: &Window) {
        window.set_visible(true);
        window.focus_window();
        (self.notify)(PlatformEvent::Activated {
            context: None,
            reuse_focus: false,
        });
    }

    /// Hides the popup if it is visible and focused, otherwise shows it.
    pub fn toggle(&self, window: &Window) {
        if self.is_visible(window) && self.is_foreground(window) {
            self.hide(window);
            (self.notify)(PlatformEvent::Hidden);
        } else {
            self.show(window);
        }
    }

    pub fn hide(&self, window: &Window) {
        window.set_visible(false);
    }

    pub fn is_visible(&self, window: &Window) -> bool {
        window.is_visible().unwrap_or(true)
    }

    pub fn is_foreground(&self, window: &Window) -> bool {
        window.has_focus()
    }

    /// The window manager places the window.
    pub fn resized(&self, _window: &Window) {}
}

/// Gives a window of this process the keyboard focus.
pub fn focus_window(window: &Window) {
    window.focus_window();
}
