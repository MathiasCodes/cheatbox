//! Windows integration: global hotkey, foreground application, showing and hiding
//! the popup with Win32 calls, single instance.
//!
//! The popup is shown directly in the hotkey handler, not in a UI pass, so it has
//! the keyboard focus 5 to 10 ms after the hotkey.

mod hotkey;
mod instance;
mod win32;

use std::sync::Arc;

use cheatbox::core::Foreground;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::Window;

use super::PlatformEvent;
use win32::Rect;

pub use instance::{InstanceGuard, acquire_instance, forward, start_request_server};

/// Whether the process stays resident with the popup hidden.
pub fn is_resident() -> bool {
    true
}

/// Gives a window of this process the keyboard focus. winit's `focus_window` is
/// followed by `SetForegroundWindow`, as for the popup, so a newly shown window is
/// activated even if winit decides it already is.
pub fn focus_window(window: &Window) {
    window.focus_window();
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw())
    {
        win32::set_foreground(handle.hwnd.get());
    }
}

/// Makes `--help` and error output visible when started from a console.
pub fn attach_console() {
    win32::attach_parent_console();
}

/// Shows and hides the popup; shared with the hotkey handler.
struct Shared {
    hwnd: isize,
    notify: Box<dyn Fn(PlatformEvent) + Send + Sync>,
}

impl Shared {
    fn is_visible(&self) -> bool {
        win32::is_visible(self.hwnd)
    }

    fn is_foreground(&self) -> bool {
        win32::foreground_window() == self.hwnd
    }

    /// Records the foreground application, centres the popup on its monitor, shows
    /// and activates the popup and reports the activation.
    fn show(&self) {
        if !needs_activation(self.is_visible(), self.is_foreground()) {
            return;
        }
        let foreground = win32::foreground_window();
        let other = foreground != 0 && foreground != self.hwnd;
        let context = other.then(|| Foreground {
            application: win32::process_image_name(foreground).unwrap_or_default(),
            title: win32::window_title(foreground),
        });
        self.place_on_monitor_of(if other { foreground } else { self.hwnd });
        win32::show_window(self.hwnd, true);
        win32::set_foreground(self.hwnd);
        (self.notify)(PlatformEvent::Activated {
            context,
            serial: None,
            epoch: 0,
        });
    }

    fn hide(&self) {
        win32::show_window(self.hwnd, false);
    }

    /// Centres the popup on the work area of the monitor of `anchor`. The size is
    /// the one the popup will have there: winit rescales it when it changes monitor.
    fn place_on_monitor_of(&self, anchor: isize) {
        let (Some(monitor), Some(rect)) =
            (win32::monitor_area(anchor), win32::window_rect(self.hwnd))
        else {
            return;
        };
        let current_dpi = win32::window_dpi(self.hwnd);
        let width = scale(rect.width(), current_dpi, monitor.dpi);
        let height = scale(rect.height(), current_dpi, monitor.dpi);
        let (x, y) = centred(monitor.work_area, width, height);
        win32::move_window(self.hwnd, x, y);
    }

    /// Centres the popup on the work area of its current monitor, for example after
    /// winit has rescaled it for another monitor.
    fn recentre(&self) {
        let (Some(monitor), Some(rect)) = (
            win32::monitor_area(self.hwnd),
            win32::window_rect(self.hwnd),
        ) else {
            return;
        };
        let (x, y) = centred(monitor.work_area, rect.width(), rect.height());
        if (x, y) != (rect.left, rect.top) {
            win32::move_window(self.hwnd, x, y);
        }
    }
}

/// An already foreground popup keeps its search and context on repeated shows.
fn needs_activation(visible: bool, foreground: bool) -> bool {
    !visible || !foreground
}

/// Shows and hides the popup window and owns the global hotkey.
pub struct PopupControl {
    shared: Arc<Shared>,
    /// Kept alive so the hotkey stays registered.
    _hotkeys: Option<GlobalHotKeyManager>,
}

impl PopupControl {
    /// Takes control of the popup `window` and registers `hotkey` (the setting, for
    /// example `Super+Y`). Why the hotkey could not be registered is returned for
    /// the error area; the popup then works without the hotkey.
    pub fn new(
        window: &Window,
        hotkey: &str,
        notify: impl Fn(PlatformEvent) + Send + Sync + 'static,
    ) -> Result<(Self, Vec<String>), String> {
        let hwnd = match window.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            Ok(other) => return Err(format!("unexpected window handle: {other:?}")),
            Err(error) => return Err(format!("cannot get the window handle: {error}")),
        };
        let shared = Arc::new(Shared {
            hwnd,
            notify: Box::new(notify),
        });
        let mut errors = Vec::new();
        let hotkeys = match register_hotkey(hotkey, &shared) {
            Ok(manager) => Some(manager),
            Err(error) => {
                errors.push(error);
                None
            }
        };
        Ok((
            PopupControl {
                shared,
                _hotkeys: hotkeys,
            },
            errors,
        ))
    }

    pub fn show(&self, _window: &Window) {
        self.shared.show();
    }

    pub fn hide(&self, _window: &Window) {
        self.shared.hide();
    }

    pub fn is_visible(&self, _window: &Window) -> bool {
        self.shared.is_visible()
    }

    /// Whether the popup really is the foreground window; Windows reports focus
    /// changes several times in quick succession.
    pub fn is_foreground(&self, _window: &Window) -> bool {
        self.shared.is_foreground()
    }

    /// Keeps the popup centred when its size changes.
    pub fn resized(&self, _window: &Window) {
        self.shared.recentre();
    }
}

/// Registers the hotkey; the handler shows the popup directly on the hotkey
/// event, outside the UI update.
fn register_hotkey(setting: &str, shared: &Arc<Shared>) -> Result<GlobalHotKeyManager, String> {
    let hotkey = hotkey::parse_hotkey(setting)?;
    let manager = GlobalHotKeyManager::new()
        .map_err(|error| format!("cannot set up global hotkeys: {error}"))?;
    manager
        .register(hotkey)
        .map_err(|error| error.to_string())?;
    let id = hotkey.id();
    let shared = Arc::clone(shared);
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.id() == id && event.state() == HotKeyState::Pressed {
            shared.show();
        }
    }));
    Ok(manager)
}

/// `size` in pixels at `from_dpi`, converted to `to_dpi`.
fn scale(size: i32, from_dpi: u32, to_dpi: u32) -> i32 {
    if from_dpi == 0 || from_dpi == to_dpi {
        return size;
    }
    let scaled = i64::from(size) * i64::from(to_dpi) / i64::from(from_dpi);
    i32::try_from(scaled).unwrap_or(size)
}

/// Top-left position that centres a window of the given size on `area`; a window
/// larger than the area starts at its top-left corner.
fn centred(area: Rect, width: i32, height: i32) -> (i32, i32) {
    let x = area.left + (area.width() - width).max(0) / 2;
    let y = area.top + (area.height() - height).max(0) / 2;
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_show_does_not_reactivate_but_background_or_hidden_does() {
        assert!(!needs_activation(true, true));
        assert!(needs_activation(true, false));
        assert!(needs_activation(false, true));
        assert!(needs_activation(false, false));
    }

    fn area(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    #[test]
    fn centres_on_work_area() {
        assert_eq!(centred(area(0, 0, 1920, 1040), 720, 480), (600, 280));
        assert_eq!(
            centred(area(-2560, 40, 2560, 1400), 1080, 720),
            (-2560 + 740, 40 + 340)
        );
    }

    #[test]
    fn larger_window_starts_at_work_area() {
        assert_eq!(centred(area(100, 50, 600, 400), 720, 480), (100, 50));
    }

    #[test]
    fn scales_between_dpi() {
        assert_eq!(scale(720, 96, 144), 1080);
        assert_eq!(scale(1080, 144, 96), 720);
        assert_eq!(scale(720, 96, 96), 720);
        assert_eq!(scale(720, 0, 144), 720);
    }
}
