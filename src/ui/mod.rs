//! egui user interface on an own integration of winit, egui-winit and egui_glow.

mod app;
mod display;
mod egui_window;
mod gl_window;
mod popup;

use cheatbox::core::{Config, LoadError};
use winit::event_loop::EventLoop;

use app::{App, UserEvent};
use popup::Popup;

/// Loads the data, shows the popup and runs the event loop until the application exits.
pub fn run(config: &Config, config_error: Option<LoadError>) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|error| format!("cannot create event loop: {error}"))?;
    let mut app = App::new(event_loop.create_proxy(), Popup::new(config, config_error));
    event_loop
        .run_app(&mut app)
        .map_err(|error| format!("event loop error: {error}"))?;
    app.into_error().map_or(Ok(()), Err)
}
