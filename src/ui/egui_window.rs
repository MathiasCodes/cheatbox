//! One window with its own GL context and egui context.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui_glow::EguiGlow;
use glow::HasContext as _;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Window, WindowAttributes, WindowId};

use super::app::UserEvent;
use super::gl_window::GlWindow;

/// A window rendered with egui; every window has its own GL and egui context.
pub struct EguiWindow {
    gl_window: GlWindow,
    gl: Arc<glow::Context>,
    egui_glow: EguiGlow,
    /// Whether the first frame has been painted.
    painted: bool,
    /// Whether the input method currently shows a non-empty preedit text.
    preedit_active: bool,
    /// Time of a repaint egui asked for with a delay.
    repaint_at: Option<Instant>,
}

impl EguiWindow {
    /// Creates the window; egui's repaint requests arrive as [`UserEvent::Repaint`].
    pub fn new(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, String> {
        let gl_window = GlWindow::new(event_loop, attributes)?;
        let gl = Arc::new(gl_window.glow_context());
        let scale = gl_window.window.scale_factor() as f32;
        let egui_glow = EguiGlow::new(event_loop, Arc::clone(&gl), None, Some(scale), true);
        super::fonts::install(&egui_glow.egui_ctx);
        super::theme::apply(&egui_glow.egui_ctx);

        let window = gl_window.window.id();
        // The callback must be `Sync`; the proxy is not on every platform.
        let proxy = Mutex::new(proxy);
        egui_glow
            .egui_ctx
            .set_request_repaint_callback(move |info| {
                if let Ok(proxy) = proxy.lock() {
                    // Fails only when the event loop has exited.
                    let _ = proxy.send_event(UserEvent::Repaint {
                        window,
                        delay: info.delay,
                    });
                }
            });
        gl_window.window.request_redraw();

        Ok(Self {
            gl_window,
            gl,
            egui_glow,
            painted: false,
            preedit_active: false,
            repaint_at: None,
        })
    }

    pub fn id(&self) -> WindowId {
        self.gl_window.window.id()
    }

    pub fn window(&self) -> &Window {
        &self.gl_window.window
    }

    /// Whether the first frame has been painted, so the window can be shown.
    pub fn is_painted(&self) -> bool {
        self.painted
    }

    /// Passes a window event on to egui and requests a redraw if egui needs one.
    pub fn on_window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::Resized(size) => {
                if self.gl_window.make_current().is_ok() {
                    self.gl_window.resize(*size);
                }
            }
            WindowEvent::Ime(ime) if !self.accept_ime(ime) => return,
            _ => {}
        }
        let response = self
            .egui_glow
            .on_window_event(&self.gl_window.window, event);
        if response.repaint {
            self.gl_window.window.request_redraw();
        }
    }

    /// Filters input method events. Under KWin, egui's updates of the input method
    /// cursor area are answered with empty preedit events; passing them on makes egui
    /// repaint again, which results in a permanent repaint loop. Empty preedit events
    /// are therefore dropped unless a non-empty preedit is active.
    fn accept_ime(&mut self, ime: &Ime) -> bool {
        match ime {
            Ime::Preedit(text, _) if text.is_empty() && !self.preedit_active => false,
            Ime::Preedit(text, _) => {
                self.preedit_active = !text.is_empty();
                true
            }
            _ => {
                self.preedit_active = false;
                true
            }
        }
    }

    /// Schedules a repaint after `delay`; a zero delay redraws as soon as possible.
    pub fn schedule_repaint(&mut self, delay: Duration) {
        if delay.is_zero() {
            self.gl_window.window.request_redraw();
        } else if let Some(at) = Instant::now().checked_add(delay) {
            self.repaint_at = Some(self.repaint_at.map_or(at, |old| old.min(at)));
        }
    }

    /// Requests a redraw if a scheduled repaint is due; returns the time of the
    /// next pending repaint.
    pub fn poll_repaint(&mut self, now: Instant) -> Option<Instant> {
        if self.repaint_at.is_some_and(|at| now >= at) {
            self.repaint_at = None;
            self.gl_window.window.request_redraw();
        }
        self.repaint_at
    }

    /// Runs the UI and paints a frame. Returns `true` for the first frame, after
    /// which the window can be shown.
    pub fn paint(&mut self, run_ui: impl FnMut(&mut egui::Ui)) -> Result<bool, String> {
        // With several windows another GL context may be current.
        self.gl_window.make_current()?;
        self.egui_glow.run(&self.gl_window.window, run_ui);

        let fill = egui::Rgba::from(self.egui_glow.egui_ctx.global_style().visuals.panel_fill);
        // SAFETY: plain GL calls on this window's context, which is current.
        unsafe {
            self.gl.clear_color(fill.r(), fill.g(), fill.b(), 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
        self.egui_glow.paint(&self.gl_window.window);
        self.gl_window.swap_buffers()?;

        let first = !self.painted;
        self.painted = true;
        Ok(first)
    }

    /// Releases the GL resources; call before the window is dropped.
    pub fn destroy(&mut self) {
        if self.gl_window.make_current().is_ok() {
            self.egui_glow.destroy();
        }
    }
}
