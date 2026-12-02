//! egui user interface on an own integration of winit, egui-winit and egui_glow.

mod app;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use app::{
    ActivationDisposition, activation_disposition, handle_activation_disposition,
};
mod display;
mod edit_window;
mod egui_window;
mod environment_editor;
mod fonts;
mod gl_window;
mod icon;
mod popup;
mod shortcut_editor;
mod theme;
mod widgets;

use cheatbox::core::{Config, LoadError};
use winit::event_loop::EventLoop;

use crate::platform;
use app::{App, Settings, UserEvent};
use popup::Popup;

/// Loads the data, runs the event loop with the popup and serves requests of
/// other instances until the application exits. The popup is shown at start if
/// `show` is set or the platform has no resident process.
pub fn run(config: &Config, config_error: Option<LoadError>, show: bool) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|error| format!("cannot create event loop: {error}"))?;
    let mut popup = Popup::new(config, config_error);

    let proxy = event_loop.create_proxy();
    let server = platform::start_request_server(move |request| {
        // Fails only when the event loop has exited.
        let _ = proxy.send_event(UserEvent::Request(request));
    });
    if let Err(error) = server {
        popup.add_request_error(&error);
    }

    let settings = Settings {
        hotkey: config.hotkey.clone(),
        hide_on_focus_loss: config.hide_on_focus_loss,
        show_at_start: show || !platform::is_resident(),
    };
    let mut app = App::new(event_loop.create_proxy(), popup, settings);
    event_loop
        .run_app(&mut app)
        .map_err(|error| format!("event loop error: {error}"))?;
    app.into_error().map_or(Ok(()), Err)
}
