//! Linux integration: single instance through a well-known D-Bus name, requests as
//! D-Bus method calls and, on KDE Plasma, a KWin script for the global shortcut,
//! the active window and showing the popup.
//!
//! Wayland does not let a client restore, show or focus its own window, so on
//! KDE the popup is shown by the KWin script and hidden by minimising it. Without
//! KWin (or if the script cannot be loaded) the process is not resident: the popup
//! is shown at start and the process exits when it is hidden.

mod dbus;
mod kwin;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use winit::window::Window;

use super::{Instance, PlatformEvent, Request};

/// Wayland app id of the popup; KWin reports it as the window's resource class.
pub const APP_ID: &str = "io.github.cheatbox.Cheatbox";

/// Callback for events of the popup.
type Notify = Box<dyn Fn(PlatformEvent) + Send + Sync>;
/// Callback for requests of other instances.
type Deliver = Box<dyn Fn(Request) + Send>;

/// Requests of other instances: queued until the application is ready for them.
enum Requests {
    Queued(Vec<Request>),
    Ready(Deliver),
}

/// State shared between the D-Bus thread and the UI thread.
struct Shared {
    /// Whether KWin runs in this session.
    kwin: AtomicBool,
    /// Whether the KWin script is loaded; the process is resident only then.
    script: AtomicBool,
    /// Whether the popup is shown, as far as Cheatbox knows; Wayland does not tell
    /// a client whether its window is minimised.
    visible: AtomicBool,
    epoch: std::sync::atomic::AtomicI32,
    requests: Mutex<Requests>,
    notify: Mutex<Option<Notify>>,
}

static SHARED: Shared = Shared {
    kwin: AtomicBool::new(false),
    script: AtomicBool::new(false),
    visible: AtomicBool::new(false),
    epoch: std::sync::atomic::AtomicI32::new(0),
    requests: Mutex::new(Requests::Queued(Vec::new())),
    notify: Mutex::new(None),
};

impl Shared {
    /// Passes a request on to the application, or queues it until it is ready.
    fn request(&self, request: Request) {
        let mut requests = self.requests.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *requests {
            Requests::Queued(queue) => queue.push(request),
            Requests::Ready(deliver) => deliver(request),
        }
    }

    /// Reports an event of the popup to the application.
    fn notify(&self, event: PlatformEvent) {
        if let PlatformEvent::PopupFocus { epoch, .. } = &event
            && *epoch != self.epoch.load(Ordering::SeqCst)
        {
            return;
        }
        let notify = self.notify.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(notify) = notify.as_ref() {
            notify(event);
        }
    }
}

/// Whether the process stays resident with the popup hidden: only with the KWin
/// script, which is the only way to show the popup again on Wayland.
pub fn is_resident() -> bool {
    SHARED.script.load(Ordering::SeqCst)
}

pub fn visibility_epoch() -> i32 {
    SHARED.epoch.load(Ordering::SeqCst)
}

pub fn set_visibility(epoch: i32, visible: bool) {
    SHARED.epoch.store(epoch, Ordering::SeqCst);
    SHARED.visible.store(visible, Ordering::SeqCst);
}

/// Owns the D-Bus name for the lifetime of the process; unloads the KWin script
/// when dropped.
pub struct InstanceGuard;

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if SHARED.script.swap(false, Ordering::SeqCst) {
            kwin::unload_script();
        }
    }
}

/// Starts the D-Bus service and requests the well-known name; the process is the
/// primary instance if it gets the name.
pub fn acquire_instance() -> Result<Instance, String> {
    match dbus::start_service()? {
        Some(kwin) => {
            SHARED.kwin.store(kwin, Ordering::SeqCst);
            Ok(Instance::Primary(InstanceGuard))
        }
        None => Ok(Instance::Secondary),
    }
}

/// Sends `request` to the running instance as a D-Bus method call.
pub fn forward(request: Request) -> Result<(), String> {
    dbus::forward(request)
}

/// Passes requests of other instances, including those received so far, to
/// `deliver`. On KDE the KWin script is loaded here; if that fails, the process
/// is not resident and the reason is returned for the error area.
pub fn start_request_server(deliver: impl Fn(Request) + Send + 'static) -> Result<(), String> {
    {
        let mut requests = SHARED
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Requests::Queued(queue) = &mut *requests {
            for request in queue.drain(..) {
                deliver(request);
            }
        }
        *requests = Requests::Ready(Box::new(deliver));
    }
    if !SHARED.kwin.load(Ordering::SeqCst) {
        return Ok(());
    }
    kwin::load_script()
        .map(|()| SHARED.script.store(true, Ordering::SeqCst))
        .map_err(|error| format!("cannot load the KWin script: {error}"))
}

/// Console output works as it is.
pub fn attach_console() {}

/// Gives a window of this process the keyboard focus; not supported on Wayland.
pub fn focus_window(window: &Window) {
    window.focus_window();
}

/// Shows and hides the popup window.
pub struct PopupControl;

impl PopupControl {
    /// Takes control of the popup. The `hotkey` setting is not used: on KDE the
    /// shortcut is registered by the KWin script and configured in the system
    /// settings.
    pub fn new(
        _window: &Window,
        _hotkey: &str,
        notify: impl Fn(PlatformEvent) + Send + Sync + 'static,
    ) -> Result<(Self, Vec<String>), String> {
        *SHARED.notify.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(notify));
        Ok((PopupControl, Vec::new()))
    }

    /// Routes resident requests through KWin, whose active-window state is more
    /// reliable than winit focus during a focus transition.
    pub fn show(&self, window: &Window) {
        if is_resident() {
            // Maps the window under X11, so the script can see it; no effect on
            // Wayland, where the first frame maps it.
            window.set_visible(true);
            dbus::invoke_script_shortcut();
        } else {
            if self.is_visible(window) && self.is_foreground(window) {
                return;
            }
            window.set_visible(true);
            window.set_minimized(false);
            window.focus_window();
            SHARED.notify(PlatformEvent::Activated {
                context: None,
                serial: None,
                epoch: SHARED.epoch.load(Ordering::SeqCst),
            });
        }
    }

    /// Hides the popup by minimising it; KWin and Wayland have no other way.
    pub fn hide(&self, window: &Window) {
        window.set_minimized(true);
    }

    pub fn is_visible(&self, _window: &Window) -> bool {
        SHARED.visible.load(Ordering::SeqCst)
    }

    pub fn is_foreground(&self, window: &Window) -> bool {
        window.has_focus()
    }

    /// The KWin script places the popup when it shows it.
    pub fn resized(&self, _window: &Window) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{ActivationDisposition, activation_disposition, handle_activation_disposition};
    use cheatbox::core::Foreground;
    use std::sync::Arc;
    use std::sync::atomic::AtomicI32;

    #[test]
    fn stale_activation_reaches_ui_compensation_without_minimising_new_show() {
        let delivered = Arc::new(Mutex::new(Vec::<PlatformEvent>::new()));
        let callback_events = Arc::clone(&delivered);
        let shared = Shared {
            kwin: AtomicBool::new(true),
            script: AtomicBool::new(true),
            visible: AtomicBool::new(false),
            epoch: AtomicI32::new(0),
            requests: Mutex::new(Requests::Queued(Vec::new())),
            notify: Mutex::new(Some(Box::new(move |event| {
                callback_events.lock().unwrap().push(event);
            }))),
        };

        let mut ui_epoch = 0;
        let mut ui_visible = true;
        let mut latest_serial = Some(1);
        let mut physically_minimised = false;
        assert!(ui_visible);
        assert!(!physically_minimised);

        // Esc is handled on the UI thread before KWin's final Activate arrives.
        ui_epoch += 1;
        ui_visible = false;
        shared.epoch.store(ui_epoch, Ordering::SeqCst);
        physically_minimised = true;
        assert!(physically_minimised); // UI hide minimises before the callback arrives.
        // The delayed KWin callback then restores the native window before it
        // sends Activate(resourceClass, serial=1, epoch=0).
        physically_minimised = false;
        shared.notify(PlatformEvent::Activated {
            context: Some(Foreground {
                application: "editor".into(),
                title: String::new(),
            }),
            serial: Some(1),
            epoch: 0,
        });
        let stale = delivered
            .lock()
            .unwrap()
            .pop()
            .expect("stale Activate delivered");
        let PlatformEvent::Activated { serial, epoch, .. } = stale else {
            panic!("Shared callback must preserve Activate for the UI event path");
        };
        let disposition =
            activation_disposition(serial, epoch, ui_epoch, ui_visible, latest_serial);
        assert_eq!(disposition, ActivationDisposition::Reminimise);
        assert!(handle_activation_disposition(disposition, || {
            physically_minimised = true
        }));
        assert!(physically_minimised);
        assert!(!shared.visible.load(Ordering::SeqCst));

        // Deliver and accept a newer show through the same Shared callback.
        shared.notify(PlatformEvent::Activated {
            context: Some(Foreground {
                application: "new-editor".into(),
                title: String::new(),
            }),
            serial: Some(2),
            epoch: ui_epoch,
        });
        let new_show = delivered
            .lock()
            .unwrap()
            .pop()
            .expect("new Activate delivered");
        let PlatformEvent::Activated { serial, epoch, .. } = new_show else {
            panic!("Shared callback must preserve Activate for the UI event path");
        };
        let disposition =
            activation_disposition(serial, epoch, ui_epoch, ui_visible, latest_serial);
        assert_eq!(disposition, ActivationDisposition::Apply);
        assert!(!handle_activation_disposition(disposition, || {
            physically_minimised = true
        }));
        ui_visible = true;
        latest_serial = Some(2);
        physically_minimised = false;

        // A newer UI-accepted show is visible; neither its older epoch nor an
        // old same-epoch serial may cause the compensation closure to minimise.
        shared.notify(PlatformEvent::Activated {
            context: Some(Foreground {
                application: "other-editor".into(),
                title: String::new(),
            }),
            serial: Some(1),
            epoch: 0,
        });
        let stale_after_show = delivered
            .lock()
            .unwrap()
            .pop()
            .expect("old Activate delivered");
        let PlatformEvent::Activated { serial, epoch, .. } = stale_after_show else {
            panic!("Shared callback must preserve Activate for the UI event path");
        };
        let disposition =
            activation_disposition(serial, epoch, ui_epoch, ui_visible, latest_serial);
        assert_eq!(disposition, ActivationDisposition::Ignore);
        assert!(handle_activation_disposition(disposition, || {
            physically_minimised = true
        }));
        assert!(!physically_minimised);

        shared.notify(PlatformEvent::Activated {
            context: Some(Foreground {
                application: "old-context".into(),
                title: String::new(),
            }),
            serial: Some(1),
            epoch: ui_epoch,
        });
        let stale_serial = delivered
            .lock()
            .unwrap()
            .pop()
            .expect("stale serial delivered");
        let PlatformEvent::Activated { serial, epoch, .. } = stale_serial else {
            panic!("Shared callback must preserve Activate for the UI event path");
        };
        let disposition =
            activation_disposition(serial, epoch, ui_epoch, ui_visible, latest_serial);
        assert_eq!(disposition, ActivationDisposition::Ignore);
        assert!(handle_activation_disposition(disposition, || {
            physically_minimised = true
        }));
        assert!(!physically_minimised);
    }
}
