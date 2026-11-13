//! Fallback for all platforms: plain winit window calls.

use winit::window::Window;

/// Makes the popup visible and gives it the keyboard focus.
pub fn show_popup(window: &Window) {
    window.set_visible(true);
    window.focus_window();
}

/// Hides the popup.
pub fn hide_popup(window: &Window) {
    window.set_visible(false);
}
