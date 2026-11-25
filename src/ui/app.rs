//! The application: owns the event loop, the windows and their content.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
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
    Activate {
        context: Option<String>,
        serial: Option<i32>,
        epoch: i32,
    },
    /// KWin's active window, independent of potentially delayed winit focus.
    #[cfg(target_os = "linux")]
    PopupFocus {
        active: bool,
        serial: i32,
        epoch: i32,
    },
    #[cfg(target_os = "linux")]
    PrepareShow {
        reply: futures_channel::oneshot::Sender<(i32, bool)>,
    },
    /// A request from the command line of a second instance.
    Request(Request),
}

/// What a window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowKind {
    Popup,
    Edit,
}

/// Tracks activation and keyboard focus separately: KWin's D-Bus activation
/// message can arrive before Wayland has delivered focus for a restored surface.
/// Focus may also arrive before the D-Bus message.
#[derive(Default)]
struct PopupPresentation {
    visible: bool,
    focused: bool,
    /// A completed frame with keyboard focus in this visibility epoch. KWin's
    /// active report may recover from a late winit Focused(false) only after
    /// the popup has actually been shown and safely presented once.
    painted_with_focus: bool,
}

impl PopupPresentation {
    fn activate_epoch(
        &mut self,
        event_epoch: i32,
        current_epoch: i32,
        retained_focus: bool,
    ) -> bool {
        if event_epoch != current_epoch {
            return false;
        }
        self.visible = true;
        self.focused = retained_focus;
        true
    }

    fn hidden(&mut self) {
        self.visible = false;
        self.focused = false;
        self.painted_with_focus = false;
    }

    fn focus_changed(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn painted(&mut self) {
        if self.visible && self.focused {
            self.painted_with_focus = true;
        }
    }

    /// KWin reports true only for its active, unminimised popup. Do not use
    /// that report to open the gate during a first show or after a local hide:
    /// only a popup already painted with focus in this epoch can recover.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn kwin_focus(&mut self, active: bool, platform_visible: bool) -> bool {
        if !active {
            self.focused = false;
            // A real compositor focus transition may include minimisation or
            // restoration. The old frame no longer proves it is safe to swap.
            self.painted_with_focus = false;
            return false;
        }
        if self.visible && platform_visible && self.painted_with_focus && !self.focused {
            self.focused = true;
            return true;
        }
        false
    }

    /// The first frame maps the popup. Later, do not swap a KWin-managed
    /// Wayland surface until it has been activated and received keyboard focus.
    /// Non-resident Wayland desktops need no KWin handshake.
    fn should_paint(
        &self,
        wayland: bool,
        resident: bool,
        painted: bool,
        platform_visible: bool,
    ) -> bool {
        !wayland || !resident || !painted || (self.visible && self.focused && platform_visible)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivationDisposition {
    Apply,
    Ignore,
    Reminimise,
}

pub(crate) fn activation_disposition(
    serial: Option<i32>,
    event_epoch: i32,
    current_epoch: i32,
    presentation_visible: bool,
    latest_serial: Option<i32>,
) -> ActivationDisposition {
    if serial.is_some_and(|serial| latest_serial.is_some_and(|latest| serial < latest)) {
        return ActivationDisposition::Ignore;
    }
    if event_epoch != current_epoch {
        return if presentation_visible {
            ActivationDisposition::Ignore
        } else {
            ActivationDisposition::Reminimise
        };
    }
    ActivationDisposition::Apply
}

pub(crate) fn handle_activation_disposition(
    disposition: ActivationDisposition,
    reminimise: impl FnOnce(),
) -> bool {
    match disposition {
        ActivationDisposition::Apply => false,
        ActivationDisposition::Ignore => true,
        ActivationDisposition::Reminimise => {
            reminimise();
            true
        }
    }
}

/// Focus-loss timer and KWin's authoritative active-window state. A stale
/// winit focus event must never hide a popup KWin still considers active.
#[derive(Default)]
struct FocusLoss {
    hide_at: Option<Instant>,
    kwin_active: Option<bool>,
    kwin_serial: Option<i32>,
}

impl FocusLoss {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn stale_serial(&self, serial: i32) -> bool {
        self.kwin_serial.is_some_and(|latest| serial < latest)
    }

    fn activated(&mut self, serial: Option<i32>) {
        if let Some(serial) = serial {
            if self.kwin_serial.is_some_and(|latest| latest > serial) {
                // A newer KWin focus loss arrived before this older Activate.
                return;
            }
            // Activate may arrive before its paired PopupFocus(true). It is
            // itself authoritative for this serial; the paired report is then
            // safely discarded when it eventually arrives.
            self.kwin_serial = Some(serial);
            self.kwin_active = Some(true);
        }
        self.hide_at = None;
    }

    fn requested_show(&mut self, resident: bool) {
        // Forwarded Show can race a real KWin focus loss. Wait for the KWin
        // shortcut's new focus report rather than cancelling that hide early.
        if !resident || self.kwin_active != Some(false) {
            self.hide_at = None;
        }
    }

    fn focused(&mut self, focused: bool, now: Instant, enabled: bool) {
        if focused {
            // On KDE a late winit Focused(true) cannot override KWin's newer
            // report that another window is active. Keep its hide deadline.
            if self.kwin_active != Some(false) {
                self.hide_at = None;
            }
        } else if enabled {
            self.hide_at = now.checked_add(FOCUS_LOSS_DELAY);
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn kwin_focus(&mut self, active: bool, serial: i32, now: Instant, enabled: bool) -> bool {
        if self.kwin_serial.is_some_and(|previous| serial <= previous) {
            return false;
        }
        self.kwin_serial = Some(serial);
        self.kwin_active = Some(active);
        if active {
            self.hide_at = None;
        } else if enabled && self.hide_at.is_none() {
            self.hide_at = now.checked_add(FOCUS_LOSS_DELAY);
        }
        true
    }

    fn take_due(
        &mut self,
        now: Instant,
        visible: bool,
        winit_foreground: bool,
        resident: bool,
    ) -> bool {
        if self.hide_at.is_none_or(|at| now < at) {
            return false;
        }
        self.hide_at = None;
        visible
            && if resident {
                // Unknown is not evidence of focus loss: wait for KWin's message.
                self.kwin_active == Some(false)
            } else {
                !winit_foreground
            }
    }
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
    popup_presentation: PopupPresentation,
    visibility_epoch: i32,
    control: Option<PopupControl>,
    /// The edit window, created on demand; at most one exists.
    edit: Option<EditWindow>,
    edit_window: Option<WindowId>,
    /// Title the edit window currently has.
    edit_title: &'static str,
    /// A request to show the popup that arrived before its first frame.
    pending: Option<Request>,
    /// When the popup hides after losing the focus.
    focus_loss: FocusLoss,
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
            popup_presentation: PopupPresentation::default(),
            #[cfg(target_os = "linux")]
            visibility_epoch: platform::linux_epoch(),
            #[cfg(not(target_os = "linux"))]
            visibility_epoch: 0,
            control: None,
            edit: None,
            edit_window: None,
            edit_title: "",
            pending,
            focus_loss: FocusLoss::default(),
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
                PlatformEvent::Activated {
                    context,
                    serial,
                    epoch,
                } => UserEvent::Activate {
                    context,
                    serial,
                    epoch,
                },
                #[cfg(target_os = "linux")]
                PlatformEvent::PopupFocus {
                    active,
                    serial,
                    epoch,
                } => UserEvent::PopupFocus {
                    active,
                    serial,
                    epoch,
                },
                #[cfg(target_os = "linux")]
                PlatformEvent::PrepareShow { reply } => UserEvent::PrepareShow { reply },
            };
            if let Ok(proxy) = proxy.lock() {
                // Fails only when the event loop has exited.
                let _ = proxy.send_event(event);
            }
        };
        let (control, errors) = PopupControl::new(window, &self.settings.hotkey, notify)?;
        for error in errors {
            self.popup.add_hotkey_error(&self.settings.hotkey, &error);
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

    /// Shows the popup; deferred until its first frame is painted, so
    /// no empty window flashes up.
    fn handle_request(&mut self, event_loop: &ActiveEventLoop, request: Request) {
        if request == Request::Quit {
            self.quit(event_loop);
            return;
        }
        // KWin confirms an active shortcut without resetting the popup. Do not
        // override a newer authoritative focus loss while forwarding Show.
        self.focus_loss.requested_show(platform::is_resident());
        match self.popup_parts() {
            Some((managed, control)) if managed.egui.is_painted() => {
                let window = managed.egui.window();
                match request {
                    Request::Show => control.show(window),
                    Request::Quit => {}
                }
            }
            _ => self.pending = Some(request),
        }
    }

    /// Exits the application. With unsaved changes in the edit window, the
    /// window is shown and asks first.
    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(edit), Some(id)) = (self.edit.as_mut(), self.edit_window)
            && !edit.request_quit()
        {
            if let Some(managed) = self.windows.get(&id) {
                show_window(managed.egui.window());
                managed.egui.window().request_redraw();
            }
            return;
        }
        event_loop.exit();
    }

    /// Hides and resets the popup. On Wayland the reset is painted on the next
    /// activation; other platforms can paint it while hidden. Without a resident
    /// process the application exits unless the edit window is open.
    fn hide_popup(&mut self, event_loop: &ActiveEventLoop) {
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        #[cfg(target_os = "linux")]
        platform::linux_set_visibility(self.visibility_epoch, false);
        self.popup_presentation.hidden();

        if !platform::is_resident() && self.edit_window.is_none() {
            event_loop.exit();
            return;
        }
        self.focus_loss.hide_at = None;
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
        if managed.kind == WindowKind::Popup
            && !self.popup_presentation.should_paint(
                matches!(
                    managed
                        .egui
                        .window()
                        .window_handle()
                        .map(|handle| handle.as_raw()),
                    Ok(RawWindowHandle::Wayland(_))
                ),
                platform::is_resident(),
                managed.egui.is_painted(),
                self.control
                    .as_ref()
                    .is_none_or(|control| control.is_visible(managed.egui.window())),
            )
        {
            return;
        }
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
                self.popup_presentation.painted();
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
                self.popup.add_edit_window_error(&error);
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
        match action {
            EditAction::None => {}
            EditAction::Close => self.close_edit(event_loop),
            EditAction::Quit => event_loop.exit(),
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
        if !platform::is_resident() && !self.popup_presentation.visible {
            event_loop.exit();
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
                self.popup_presentation.focus_changed(true);
                self.focus_loss
                    .focused(true, Instant::now(), self.settings.hide_on_focus_loss);
                self.popup.focus_search();
                if self.popup_presentation.visible {
                    // Focus may arrive after Activate's redraw was deferred.
                    self.request_popup_redraw();
                }
            }
            WindowEvent::Focused(false) if is_popup => {
                self.popup_presentation.focus_changed(false);
                self.focus_loss
                    .focused(false, Instant::now(), self.settings.hide_on_focus_loss);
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
            UserEvent::Activate {
                context,
                serial,
                epoch,
            } => {
                let event_epoch = if cfg!(target_os = "linux") && platform::is_resident() {
                    epoch
                } else {
                    self.visibility_epoch
                };
                let disposition = activation_disposition(
                    serial,
                    event_epoch,
                    self.visibility_epoch,
                    self.popup_presentation.visible,
                    self.focus_loss.kwin_serial,
                );
                if handle_activation_disposition(disposition, || {
                    if let Some((managed, control)) = self.popup_parts() {
                        control.hide(managed.egui.window());
                    }
                }) {
                    return;
                }
                let retained_focus = self.popup_os_window().is_some_and(Window::has_focus);
                if !self.popup_presentation.activate_epoch(
                    event_epoch,
                    self.visibility_epoch,
                    retained_focus,
                ) {
                    return;
                }
                self.focus_loss.activated(serial);
                self.popup.activate(context.as_deref());
                #[cfg(target_os = "linux")]
                platform::linux_set_visibility(event_epoch, true);
                self.request_popup_redraw();
            }
            #[cfg(target_os = "linux")]
            UserEvent::PopupFocus {
                active,
                serial,
                epoch,
            } => {
                if epoch != self.visibility_epoch || self.focus_loss.stale_serial(serial) {
                    return;
                }
                if !self.focus_loss.kwin_focus(
                    active,
                    serial,
                    Instant::now(),
                    self.settings.hide_on_focus_loss,
                ) {
                    return;
                }
                let platform_visible = self
                    .popup_parts()
                    .is_some_and(|(managed, control)| control.is_visible(managed.egui.window()));
                if self.popup_presentation.kwin_focus(active, platform_visible) {
                    self.request_popup_redraw();
                }
            }
            UserEvent::Request(request) => self.handle_request(event_loop, request),
            #[cfg(target_os = "linux")]
            UserEvent::PrepareShow { reply } => {
                let hidden = !self.popup_presentation.visible;
                let _ = reply.send((self.visibility_epoch, hidden));
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let visible = self.popup_parts().is_some_and(|(managed, control)| {
            let window = managed.egui.window();
            control.is_visible(window) && self.popup_presentation.visible
        });
        let foreground = self
            .popup_parts()
            .is_some_and(|(managed, control)| control.is_foreground(managed.egui.window()));
        if self
            .focus_loss
            .take_due(now, visible, foreground, platform::is_resident())
        {
            self.hide_popup(event_loop);
        }
        let next = self
            .windows
            .values_mut()
            .filter_map(|managed| managed.egui.poll_repaint(now))
            .chain(self.focus_loss.hide_at)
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

#[cfg(test)]
mod tests {
    use super::{
        ActivationDisposition, FOCUS_LOSS_DELAY, FocusLoss, PopupPresentation,
        activation_disposition, handle_activation_disposition,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn hide_epoch_rejects_late_activation_and_requires_actual_focus_after_reshow() {
        let mut popup = PopupPresentation::default();
        let mut epoch = 0;
        assert!(popup.activate_epoch(0, epoch, false));
        popup.hidden(); // Esc increments epoch before the surface is minimised.
        assert!(!popup.visible); // PrepareShow reports hidden from this UI-owned state.
        epoch += 1;
        assert!(!popup.activate_epoch(0, epoch, true)); // Queued Activate from before Esc.
        assert!(!popup.should_paint(true, true, true, false)); // Queued redraw is safe.
        assert!(popup.activate_epoch(1, epoch, false)); // Restored, but no compositor focus yet.
        assert!(!popup.should_paint(true, true, true, true));
        popup.focus_changed(true); // Only a real winit focus event opens the paint gate.
        assert!(popup.should_paint(true, true, true, true));
    }

    #[test]
    fn rapid_reshow_paints_with_genuinely_retained_winit_focus() {
        let mut popup = PopupPresentation::default();
        popup.focus_changed(true);
        popup.hidden();
        assert!(popup.activate_epoch(3, 3, true)); // Snapshot from Window::has_focus().
        assert!(popup.should_paint(true, true, true, true));
    }

    #[test]
    fn active_repeat_reopens_painted_popup_gate_but_never_first_show_or_hidden_gate() {
        let now = Instant::now();
        let mut popup = PopupPresentation::default();
        let mut loss = FocusLoss::default();
        assert!(popup.activate_epoch(0, 0, false));
        assert!(loss.kwin_focus(true, 1, now, true));
        assert!(!popup.kwin_focus(true, true)); // First show still awaits winit focus.
        assert!(!popup.should_paint(true, true, true, true));
        popup.focus_changed(true);
        assert!(popup.should_paint(true, true, true, true));
        popup.painted(); // Only a successfully presented frame establishes trust.

        popup.focus_changed(false); // Delayed winit event while KWin remains active.
        loss.focused(false, now, true);
        assert!(!popup.should_paint(true, true, true, true));
        assert!(loss.kwin_focus(true, 2, now, true)); // Repeat: no Activate.
        assert!(popup.kwin_focus(true, true)); // Requests a new redraw.
        assert!(popup.should_paint(true, true, true, true));
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));

        popup.focus_changed(false);
        assert!(loss.kwin_focus(true, 3, now, true));
        assert!(!popup.kwin_focus(true, false)); // Shared visibility is authoritative.
        assert!(!popup.should_paint(true, true, true, false));
        popup.hidden();
        assert!(loss.kwin_focus(true, 4, now, true));
        assert!(!popup.kwin_focus(true, true)); // Old paint proof died with hide.
        assert!(!popup.should_paint(true, true, true, true));
        assert!(popup.activate_epoch(1, 1, false));
        assert!(!popup.kwin_focus(true, true)); // Restored but not winit-focused.
        assert!(!popup.should_paint(true, true, true, true));
    }

    #[test]
    fn genuine_kwin_focus_loss_still_hides_painted_popup_after_delay() {
        let now = Instant::now();
        let mut popup = PopupPresentation::default();
        let mut loss = FocusLoss::default();
        assert!(popup.activate_epoch(0, 0, true));
        popup.painted();
        assert!(loss.kwin_focus(true, 1, now, true));
        assert!(loss.kwin_focus(false, 2, now, true));
        assert!(!popup.kwin_focus(false, true));
        assert!(!popup.should_paint(true, true, true, true));
        assert!(loss.kwin_focus(true, 3, now, true));
        assert!(!popup.kwin_focus(true, true)); // Restore requires fresh winit focus.
        assert!(!popup.should_paint(true, true, true, true));
        assert!(loss.kwin_focus(false, 4, now, true)); // Real loss still schedules hide.
        assert!(!popup.kwin_focus(false, true));
        assert!(!loss.take_due(
            now + FOCUS_LOSS_DELAY - Duration::from_millis(1),
            true,
            true,
            true
        ));
        assert!(loss.take_due(now + FOCUS_LOSS_DELAY, true, true, true));
    }

    #[test]
    fn older_same_epoch_activate_is_rejected_before_ui_mutations() {
        let mut popup = PopupPresentation::default();
        let context = Some("current-context");
        let disposition = activation_disposition(Some(1), 5, 5, false, Some(2));
        if disposition == ActivationDisposition::Apply {
            popup.activate_epoch(5, 5, true);
        }
        assert_eq!(disposition, ActivationDisposition::Ignore);
        assert!(!popup.visible);
        assert!(!popup.focused);
        assert_eq!(context, Some("current-context"));
    }

    #[test]
    fn late_old_activation_reminimises_only_when_no_new_show_is_visible() {
        let mut presentation = PopupPresentation::default();
        let mut epoch = 4;
        assert_eq!(
            activation_disposition(Some(1), 4, epoch, presentation.visible, None),
            ActivationDisposition::Apply
        );
        assert!(presentation.activate_epoch(4, epoch, false));

        presentation.hidden(); // Esc runs before the D-Bus callback's Activate.
        epoch += 1;
        let mut physically_minimised = false; // The delayed KWin callback already restored it.
        assert!(handle_activation_disposition(
            activation_disposition(Some(1), 4, epoch, presentation.visible, Some(1)),
            || physically_minimised = true
        ));
        assert!(
            physically_minimised,
            "stale callback must be compensated by minimise"
        );
        assert!(!presentation.visible);

        // A valid new show wins; the same stale callback must not minimise it.
        physically_minimised = false;
        assert_eq!(
            activation_disposition(Some(2), epoch, epoch, presentation.visible, Some(1)),
            ActivationDisposition::Apply
        );
        assert!(presentation.activate_epoch(epoch, epoch, false));
        assert!(handle_activation_disposition(
            activation_disposition(Some(1), 4, epoch, presentation.visible, Some(2)),
            || physically_minimised = true
        ));
        assert!(!physically_minimised);
        assert!(presentation.visible);
    }

    #[test]
    fn hide_after_activation_invalidates_the_inverse_event_order() {
        let mut popup = PopupPresentation::default();
        let mut epoch = 7;
        assert!(popup.activate_epoch(7, epoch, false));
        popup.hidden();
        epoch += 1;
        assert!(!popup.activate_epoch(7, epoch, true));
        assert!(!popup.should_paint(true, true, true, false));
    }

    #[test]
    fn first_frame_is_painted_before_activation() {
        let popup = PopupPresentation::default();
        assert!(popup.should_paint(true, true, false, false));
        assert!(!popup.should_paint(true, true, true, false));
    }

    #[test]
    fn activation_before_focus_does_not_present_while_minimised() {
        let mut popup = PopupPresentation::default();
        assert!(popup.activate_epoch(0, 0, false)); // D-Bus precedes winit focus.
        assert!(!popup.should_paint(true, true, true, true));
        popup.focus_changed(true); // Focus requests a fresh redraw.
        assert!(popup.should_paint(true, true, true, true));
        popup.hidden(); // A queued redraw after minimising must be discarded.
        assert!(!popup.should_paint(true, true, true, false));
        assert_eq!(
            activation_disposition(None, 0, 1, popup.visible, None),
            ActivationDisposition::Reminimise
        );
        assert!(!popup.should_paint(true, true, true, true)); // No stale focus from before hide.
        assert!(popup.activate_epoch(1, 1, false)); // Fresh activation, no focus yet.
        assert!(!popup.should_paint(true, true, true, true));
        popup.focus_changed(true);
        assert!(popup.should_paint(true, true, true, true));
    }

    #[test]
    fn active_kwin_shortcut_survives_focus_loss_before_and_after_shortcut() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.kwin_focus(true, 1, now, true);
        loss.focused(false, now, true); // Stale winit focus before shortcut.
        loss.kwin_focus(true, 2, now, true); // Shortcut: no Activate or reset.
        loss.focused(false, now, true); // Or winit focus arrives after shortcut.
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
        loss.kwin_focus(false, 3, now + FOCUS_LOSS_DELAY, true);
        assert!(loss.take_due(now + 2 * FOCUS_LOSS_DELAY, true, true, true));
    }

    #[test]
    fn kwin_focus_loss_survives_stale_winit_focus_gain() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.kwin_focus(true, 1, now, true);
        loss.kwin_focus(false, 2, now, true); // Genuine KWin focus loss starts timer.
        loss.focused(true, now, true); // Stale winit Focused(true); no later events.
        assert_eq!(loss.hide_at, now.checked_add(FOCUS_LOSS_DELAY));
        assert!(loss.take_due(now + FOCUS_LOSS_DELAY, true, true, true));

        // Inverse order: a show-only shortcut restores KWin active status and
        // must cancel the timer even when winit still reports focus loss.
        loss.kwin_focus(false, 3, now, true);
        loss.kwin_focus(true, 4, now, true);
        loss.focused(false, now, true);
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
    }

    #[test]
    fn older_activate_cannot_cancel_newer_kwin_focus_loss() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.kwin_focus(true, 1, now, true); // Paired with Activate(1).
        loss.kwin_focus(false, 2, now, true); // Genuine focus loss arrives first.
        loss.activated(Some(1)); // Outer ActivationDisposition must reject all UI mutation.
        assert_eq!(loss.kwin_serial, Some(2));
        assert_eq!(loss.kwin_active, Some(false));
        assert_eq!(loss.hide_at, now.checked_add(FOCUS_LOSS_DELAY));
        assert!(loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
    }

    #[test]
    fn new_activate_before_its_focus_report_cancels_older_hide() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.kwin_focus(false, 1, now, true);
        loss.activated(Some(2)); // Activate overtakes its PopupFocus(true).
        assert_eq!(loss.kwin_serial, Some(2));
        assert_eq!(loss.kwin_active, Some(true));
        assert_eq!(loss.hide_at, None);
        loss.kwin_focus(true, 2, now, true); // Paired report, delivered late.
        loss.kwin_focus(false, 1, now, true); // Older false is ignored.
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
        loss.kwin_focus(false, 3, now, true); // Genuine newer loss still hides.
        assert!(loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
    }

    #[test]
    fn forwarded_show_waits_for_kwin_and_nonresident_activation_still_cancels() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.kwin_focus(false, 2, now, true);
        loss.requested_show(true); // Forwarded Show precedes script callback.
        loss.focused(true, now, true); // Stale winit focus gain cannot cancel.
        loss.activated(Some(1)); // Nor can a delayed older activation.
        assert!(loss.take_due(now + FOCUS_LOSS_DELAY, true, true, true));

        loss.kwin_focus(false, 3, now, true);
        loss.requested_show(true);
        loss.activated(Some(4)); // The new script show cancels the hide.
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));

        let mut nonresident = FocusLoss::default();
        nonresident.focused(false, now, true);
        nonresident.requested_show(false);
        assert!(!nonresident.take_due(now + FOCUS_LOSS_DELAY, true, false, false));
        nonresident.focused(false, now, true);
        nonresident.activated(None); // Windows and other Wayland desktops.
        assert!(!nonresident.take_due(now + FOCUS_LOSS_DELAY, true, false, false));
    }

    #[test]
    fn kwin_report_can_arrive_after_timeout_and_out_of_order() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.focused(false, now, true);
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
        loss.kwin_focus(false, 2, now + FOCUS_LOSS_DELAY, true);
        loss.kwin_focus(true, 1, now + FOCUS_LOSS_DELAY, true);
        assert!(loss.take_due(now + 2 * FOCUS_LOSS_DELAY, true, false, true));
        loss.kwin_focus(true, 3, now + 2 * FOCUS_LOSS_DELAY, true);
        loss.focused(false, now + 2 * FOCUS_LOSS_DELAY, true);
        assert!(!loss.take_due(now + 3 * FOCUS_LOSS_DELAY, true, false, true));
    }

    #[test]
    fn non_resident_focus_loss_still_checks_foreground() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.focused(false, now, true);
        loss.focused(true, now, true); // Windows/generic focus gain cancels the hide.
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, false));
        loss.focused(false, now, true);
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, true, false));
        loss.focused(false, now, true);
        assert!(loss.take_due(now + FOCUS_LOSS_DELAY, true, false, false));
    }

    #[test]
    fn disabled_focus_loss_does_not_hide_on_kwin_or_winit_events() {
        let now = Instant::now();
        let mut loss = FocusLoss::default();
        loss.kwin_focus(false, 1, now, false);
        loss.focused(false, now, false);
        assert!(!loss.take_due(now + FOCUS_LOSS_DELAY, true, false, true));
    }

    #[test]
    fn focus_before_activation_keeps_repaint_pending() {
        let mut popup = PopupPresentation::default();
        popup.focus_changed(true);
        assert!(!popup.should_paint(true, true, true, false));
        assert!(popup.activate_epoch(0, 0, true)); // Real winit focus was retained.
        assert!(popup.should_paint(true, true, true, true));
        popup.focus_changed(false);
        assert!(!popup.should_paint(true, true, true, true));
        popup.focus_changed(true);
        assert!(popup.should_paint(true, true, true, true));
    }

    #[test]
    fn hidden_surface_skips_queued_repaint() {
        let mut popup = PopupPresentation::default();
        assert!(popup.activate_epoch(0, 0, false));
        popup.focus_changed(true);
        assert!(popup.should_paint(true, true, true, true));
        // No queued redraw may swap buffers on a hidden Wayland surface.
        assert!(!popup.should_paint(true, true, true, false));
        popup.hidden();
        assert!(!popup.should_paint(true, true, true, false));
    }

    #[test]
    fn other_platforms_and_non_resident_wayland_do_not_need_focus() {
        let mut popup = PopupPresentation::default();
        assert!(popup.should_paint(false, true, true, false)); // Windows and X11 hidden frames.
        assert!(popup.should_paint(true, false, true, false)); // Wayland without KWin script.
        assert!(popup.activate_epoch(0, 0, false));
        assert!(popup.should_paint(false, true, true, false));
        assert!(popup.should_paint(true, false, true, false));
    }
}
