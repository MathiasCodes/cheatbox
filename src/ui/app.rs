//! The application: owns the event loop, the windows and their content.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::{Window, WindowId};

use super::edit_window::{EditAction, EditRequest, EditWindow};
use super::egui_window::EguiWindow;
use super::popup::{Popup, PopupAction};
use crate::platform::{self, PlatformEvent, PopupControl, Request};

/// Delay before the popup hides after losing the focus; focus changes are reported
/// several times in quick succession, and a new activation cancels the hide.
const FOCUS_LOSS_DELAY: Duration = Duration::from_millis(200);

/// Events sent to the event loop from outside winit.
#[derive(Debug)]
pub enum UserEvent {
    /// egui asks for a repaint of `window` after `delay`.
    Repaint { window: WindowId, delay: Duration },
    /// The popup was shown; `context` identifies the application that was in the
    /// foreground before (the process image name on Windows, the window resource
    /// class on KDE).
    Activate { context: Option<String> },
    /// The platform hid the popup (hotkey); without a resident process the
    /// application exits unless the edit window is open.
    Hidden,
    /// A request from the command line of a second instance.
    Request(Request),
}

/// What a window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowKind {
    Popup,
    Edit,
}

struct ManagedWindow {
    egui: EguiWindow,
    kind: WindowKind,
}

/// Settings of the application that come from the configuration.
pub struct Settings {
    /// The `hotkey` setting, not yet parsed.
    pub hotkey: String,
    pub hide_on_focus_loss: bool,
    /// Show the popup as soon as its first frame is painted.
    pub show_at_start: bool,
}

pub struct App {
    proxy: EventLoopProxy<UserEvent>,
    settings: Settings,
    windows: HashMap<WindowId, ManagedWindow>,
    popup: Popup,
    popup_window: Option<WindowId>,
    /// Whether the popup is shown, as far as the application knows.
    popup_visible: bool,
    control: Option<PopupControl>,
    /// The edit window, created on demand; at most one exists.
    edit: Option<EditWindow>,
    edit_window: Option<WindowId>,
    /// Title the edit window currently has.
    edit_title: &'static str,
    /// A request to show or toggle the popup that arrived before its first frame.
    pending: Option<Request>,
    /// When the popup hides after losing the focus.
    hide_at: Option<Instant>,
    /// Fatal error that ended the event loop.
    error: Option<String>,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>, popup: Popup, settings: Settings) -> Self {
        let pending = settings.show_at_start.then_some(Request::Show);
        Self {
            proxy,
            settings,
            windows: HashMap::new(),
            popup,
            popup_window: None,
            popup_visible: false,
            control: None,
            edit: None,
            edit_window: None,
            edit_title: "",
            pending,
            hide_at: None,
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
        let attributes = match (kind, &self.edit) {
            (WindowKind::Edit, Some(edit)) => edit.window_attributes(),
            _ => Popup::window_attributes(event_loop),
        };
        let egui = EguiWindow::new(event_loop, attributes, self.proxy.clone())?;
        let id = egui.id();
        self.windows.insert(id, ManagedWindow { egui, kind });
        Ok(id)
    }

    /// Creates the popup window and takes control of it (hotkey, showing, hiding).
    fn create_popup(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let id = self.create_window(event_loop, WindowKind::Popup)?;
        self.popup_window = Some(id);
        let window = self.windows[&id].egui.window();
        // The callback must be `Sync`; the proxy is not on every platform.
        let proxy = Mutex::new(self.proxy.clone());
        let notify = move |event: PlatformEvent| {
            let event = match event {
                PlatformEvent::Activated { context } => UserEvent::Activate { context },
                PlatformEvent::Hidden => UserEvent::Hidden,
            };
            if let Ok(proxy) = proxy.lock() {
                // Fails only when the event loop has exited.
                let _ = proxy.send_event(event);
            }
        };
        let (control, errors) = PopupControl::new(window, &self.settings.hotkey, notify)?;
        for error in errors {
            self.popup.add_platform_error(error);
        }
        self.control = Some(control);
        Ok(())
    }

    /// The popup window and its control, once both exist.
    fn popup_parts(&self) -> Option<(&ManagedWindow, &PopupControl)> {
        let managed = self.windows.get(&self.popup_window?)?;
        Some((managed, self.control.as_ref()?))
    }

    fn popup_os_window(&self) -> Option<&Window> {
        self.popup_parts().map(|(managed, _)| managed.egui.window())
    }

    fn request_popup_redraw(&self) {
        if let Some(window) = self.popup_os_window() {
            window.request_redraw();
        }
    }

    /// Shows or toggles the popup; deferred until its first frame is painted, so
    /// no empty window flashes up.
    fn handle_request(&mut self, event_loop: &ActiveEventLoop, request: Request) {
        if request == Request::Quit {
            event_loop.exit();
            return;
        }
        match self.popup_parts() {
            Some((managed, control)) if managed.egui.is_painted() => {
                let window = managed.egui.window();
                match request {
                    Request::Show => control.show(window),
                    Request::Toggle => control.toggle(window),
                    Request::Quit => {}
                }
            }
            _ => self.pending = Some(request),
        }
    }

    /// Hides the popup and resets it, so it is painted without stale content while
    /// hidden. Without a resident process the application exits instead, unless the
    /// edit window is open.
    fn hide_popup(&mut self, event_loop: &ActiveEventLoop) {
        self.popup_visible = false;
        if !platform::is_resident() && self.edit_window.is_none() {
            event_loop.exit();
            return;
        }
        self.hide_at = None;
        if let Some((managed, control)) = self.popup_parts() {
            control.hide(managed.egui.window());
        }
        self.popup.reset();
        self.request_popup_redraw();
    }

    /// Hook for raw keyboard events before egui sees them: while the shortcut
    /// editor records, they go to it. Returns `true` to keep the event from egui;
    /// release events are passed on, so egui's key state stays consistent (egui
    /// creates no text input from them).
    fn route_raw_key(&mut self, window: WindowId, event: &KeyEvent, is_synthetic: bool) -> bool {
        if self.edit_window != Some(window) {
            return false;
        }
        let Some(edit) = self.edit.as_mut() else {
            return false;
        };
        if !edit.is_recording() {
            return false;
        }
        if edit.handle_key(event, is_synthetic)
            && let Some(managed) = self.windows.get(&window)
        {
            managed.egui.window().request_redraw();
        }
        event.state == ElementState::Pressed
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
                if first && let Some(request) = self.pending.take() {
                    self.handle_request(event_loop, request);
                }
                match action {
                    PopupAction::None => {}
                    PopupAction::Hide => self.hide_popup(event_loop),
                    PopupAction::Edit(request) => self.open_edit(event_loop, *request),
                }
            }
            WindowKind::Edit => self.redraw_edit(event_loop, id),
        }
    }

    /// Opens `request` in the edit window, creating the window if needed. A new
    /// window is shown after its first frame; the popup is hidden once the edit
    /// window is shown, so the focus moves directly from one to the other.
    fn open_edit(&mut self, event_loop: &ActiveEventLoop, request: EditRequest) {
        if let (Some(edit), Some(id)) = (self.edit.as_mut(), self.edit_window) {
            // With unsaved changes, the edit window asks before opening.
            edit.open(request);
            self.place_edit_over_popup(id);
            if let Some(managed) = self.windows.get(&id) {
                show_window(managed.egui.window());
                managed.egui.window().request_redraw();
            }
            self.hide_popup(event_loop);
            return;
        }
        let edit = EditWindow::new(request);
        self.edit_title = edit.title();
        self.edit = Some(edit);
        match self.create_window(event_loop, WindowKind::Edit) {
            Ok(id) => {
                self.edit_window = Some(id);
                self.place_edit_over_popup(id);
                // The window is shown after its first frame, which is painted right
                // away: Windows sends no WM_PAINT to a hidden window.
                self.redraw(event_loop, id);
            }
            Err(error) => {
                self.edit = None;
                self.popup
                    .add_platform_error(format!("cannot open the edit window: {error}"));
                self.request_popup_redraw();
            }
        }
    }

    /// Centres the edit window `id` on the popup, so it appears where the popup
    /// was. Without window positions (Wayland) the window manager places it.
    fn place_edit_over_popup(&self, id: WindowId) {
        let (Some(popup), Some(edit)) = (self.popup_os_window(), self.windows.get(&id)) else {
            return;
        };
        let edit = edit.egui.window();
        let Ok(popup_position) = popup.outer_position() else {
            return;
        };
        let (popup_size, edit_size) = (popup.outer_size(), edit.outer_size());
        let centre = |position: i32, popup: u32, edit: u32| {
            position + (i64::from(popup) - i64::from(edit)).div_euclid(2) as i32
        };
        edit.set_outer_position(PhysicalPosition::new(
            centre(popup_position.x, popup_size.width, edit_size.width),
            centre(popup_position.y, popup_size.height, edit_size.height),
        ));
    }

    fn redraw_edit(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        let (Some(managed), Some(edit)) = (self.windows.get_mut(&id), self.edit.as_mut()) else {
            return;
        };
        let mut action = EditAction::None;
        let first = match managed.egui.paint(|ui| action = edit.ui(ui)) {
            Ok(first) => first,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        if let Some(modifiers) = edit.take_stopped_recording() {
            managed
                .egui
                .on_window_event(&WindowEvent::ModifiersChanged(modifiers));
        }
        let window = managed.egui.window();
        if edit.title() != self.edit_title {
            self.edit_title = edit.title();
            window.set_title(self.edit_title);
        }
        if first {
            show_window(window);
            self.hide_popup(event_loop);
        }
        if action == EditAction::Close {
            self.close_edit(event_loop);
        }
    }

    /// Destroys the edit window. Without a resident process the application exits
    /// if the popup is hidden as well.
    fn close_edit(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(id) = self.edit_window.take()
            && let Some(mut managed) = self.windows.remove(&id)
        {
            managed.egui.destroy();
        }
        self.edit = None;
        if !platform::is_resident() && !self.popup_visible {
            event_loop.exit();
        }
    }

    /// Hides the popup if the focus loss is confirmed: the popup is still visible
    /// and another window really is in the foreground.
    fn hide_after_focus_loss(&mut self, event_loop: &ActiveEventLoop) {
        let lost = self.popup_parts().is_some_and(|(managed, control)| {
            let window = managed.egui.window();
            control.is_visible(window) && !control.is_foreground(window)
        });
        if lost {
            self.hide_popup(event_loop);
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.popup_window.is_some() {
            return;
        }
        match self.create_popup(event_loop) {
            // Painted right away: Windows sends no WM_PAINT to a hidden window, so
            // a redraw request would not arrive before the popup is shown.
            Ok(()) => {
                if let Some(id) = self.popup_window {
                    self.redraw(event_loop, id);
                }
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !self.windows.contains_key(&id) {
            return;
        }
        let is_popup = self.popup_window == Some(id);
        let is_edit = self.edit_window == Some(id);
        match &event {
            WindowEvent::CloseRequested => {
                // For example Alt+F4 on the popup.
                if is_popup {
                    self.hide_popup(event_loop);
                } else if is_edit {
                    let close = self.edit.as_mut().is_none_or(EditWindow::request_close);
                    if close {
                        self.close_edit(event_loop);
                    } else if let Some(managed) = self.windows.get(&id) {
                        managed.egui.window().request_redraw();
                    }
                }
                return;
            }
            WindowEvent::ModifiersChanged(modifiers) if is_edit => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.set_modifiers(modifiers);
                    // egui is brought up to date when recording stops.
                    if edit.is_recording() {
                        return;
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw(event_loop, id);
                return;
            }
            WindowEvent::Focused(true) if is_popup => {
                self.hide_at = None;
                self.popup.focus_search();
            }
            WindowEvent::Focused(false) if is_popup && self.settings.hide_on_focus_loss => {
                self.hide_at = Instant::now().checked_add(FOCUS_LOSS_DELAY);
            }
            WindowEvent::Resized(_) if is_popup => {
                if let Some((managed, control)) = self.popup_parts() {
                    control.resized(managed.egui.window());
                }
            }
            // Raw keyboard events go to the shortcut editor first.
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

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Repaint { window, delay } => {
                if let Some(managed) = self.windows.get_mut(&window) {
                    managed.egui.schedule_repaint(delay);
                }
            }
            UserEvent::Activate { context } => {
                self.hide_at = None;
                self.popup_visible = true;
                self.popup.activate(context.as_deref());
                self.request_popup_redraw();
            }
            UserEvent::Hidden => {
                self.hide_at = None;
                self.popup_visible = false;
                if !platform::is_resident() && self.edit_window.is_none() {
                    event_loop.exit();
                    return;
                }
                self.popup.reset();
                self.request_popup_redraw();
            }
            UserEvent::Request(request) => self.handle_request(event_loop, request),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.hide_at.is_some_and(|at| now >= at) {
            self.hide_at = None;
            self.hide_after_focus_loss(event_loop);
        }
        let next = self
            .windows
            .values_mut()
            .filter_map(|managed| managed.egui.poll_repaint(now))
            .chain(self.hide_at)
            .min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        for managed in self.windows.values_mut() {
            managed.egui.destroy();
        }
    }
}

/// Shows a window, restores it if minimised and gives it the focus.
fn show_window(window: &Window) {
    window.set_visible(true);
    window.set_minimized(false);
    platform::focus_window(window);
}
