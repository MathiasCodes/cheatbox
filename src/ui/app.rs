//! The application: owns the event loop, the windows and their content.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::WindowId;

use super::egui_window::EguiWindow;
use super::popup::{Popup, PopupAction};
use crate::platform;

/// Events sent to the event loop from outside winit.
#[derive(Debug)]
pub enum UserEvent {
    /// egui asks for a repaint of `window` after `delay`.
    Repaint { window: WindowId, delay: Duration },
}

/// What a window shows; milestone 5 adds the edit window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowKind {
    Popup,
}

struct ManagedWindow {
    egui: EguiWindow,
    kind: WindowKind,
}

pub struct App {
    proxy: EventLoopProxy<UserEvent>,
    windows: HashMap<WindowId, ManagedWindow>,
    popup: Popup,
    popup_window: Option<WindowId>,
    /// Fatal error that ended the event loop.
    error: Option<String>,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>, popup: Popup) -> Self {
        Self {
            proxy,
            windows: HashMap::new(),
            popup,
            popup_window: None,
            error: None,
        }
    }

    /// The fatal error that ended the event loop, if any.
    pub fn into_error(self) -> Option<String> {
        self.error
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: String) {
        self.error.get_or_insert(error);
        event_loop.exit();
    }

    fn create_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        kind: WindowKind,
    ) -> Result<WindowId, String> {
        let attributes = match kind {
            WindowKind::Popup => Popup::window_attributes(event_loop),
        };
        let egui = EguiWindow::new(event_loop, attributes, self.proxy.clone())?;
        let id = egui.id();
        self.windows.insert(id, ManagedWindow { egui, kind });
        Ok(id)
    }

    /// Hook for raw keyboard events before egui sees them. Milestone 5 routes them
    /// to the shortcut editor while it records; returning `true` keeps the event
    /// from egui.
    fn route_raw_key(&mut self, _window: WindowId, _event: &KeyEvent, _is_synthetic: bool) -> bool {
        false
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        let Some(managed) = self.windows.get_mut(&id) else {
            return;
        };
        match managed.kind {
            WindowKind::Popup => {
                let popup = &mut self.popup;
                let mut action = PopupAction::None;
                let first = match managed.egui.paint(|ui| action = popup.ui(ui)) {
                    Ok(first) => first,
                    Err(error) => {
                        self.fail(event_loop, error);
                        return;
                    }
                };
                if first {
                    // Shown only after the first frame, so no empty window flashes up.
                    platform::show_popup(managed.egui.window());
                }
                if action == PopupAction::Close {
                    // Milestone 4 hides the popup instead of exiting.
                    platform::hide_popup(managed.egui.window());
                    event_loop.exit();
                }
            }
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.popup_window.is_some() {
            return;
        }
        match self.create_window(event_loop, WindowKind::Popup) {
            Ok(id) => self.popup_window = Some(id),
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !self.windows.contains_key(&id) {
            return;
        }
        match &event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                self.redraw(event_loop, id);
                return;
            }
            // Raw keyboard events go to the shortcut editor first (milestone 5).
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } if self.route_raw_key(id, key_event, *is_synthetic) => return,
            _ => {}
        }
        if let Some(managed) = self.windows.get_mut(&id) {
            managed.egui.on_window_event(&event);
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Repaint { window, delay } => {
                if let Some(managed) = self.windows.get_mut(&window) {
                    managed.egui.schedule_repaint(delay);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let next = self
            .windows
            .values_mut()
            .filter_map(|managed| managed.egui.poll_repaint(now))
            .min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        for managed in self.windows.values_mut() {
            managed.egui.destroy();
        }
    }
}
