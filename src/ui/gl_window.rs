//! A winit window with its own OpenGL context and surface (glutin), modelled on
//! egui_glow's `pure_glow` example (0.37).

use std::ffi::CStr;
use std::num::NonZeroU32;

use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext as _, PossiblyCurrentContext,
    PossiblyCurrentGlContext as _,
};
use glutin::display::{GetGlDisplay as _, GlDisplay as _};
use glutin::prelude::GlSurface as _;
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle as _;
use winit::window::{Window, WindowAttributes};

/// A window together with its GL context; the context is current after creation.
pub struct GlWindow {
    // Dropped in declaration order: the GL objects before the window they belong to.
    gl_surface: Surface<WindowSurface>,
    gl_context: PossiblyCurrentContext,
    gl_display: glutin::display::Display,
    pub window: Window,
}

impl GlWindow {
    /// Creates the window as described by `attributes` and makes its GL context current.
    pub fn new(event_loop: &ActiveEventLoop, attributes: WindowAttributes) -> Result<Self, String> {
        let template = glutin::config::ConfigTemplateBuilder::new()
            .prefer_hardware_accelerated(None)
            .with_depth_size(0)
            .with_stencil_size(0)
            .with_transparency(false);

        let (window, gl_config) = glutin_winit::DisplayBuilder::new()
            .with_preference(glutin_winit::ApiPreference::FallbackEgl)
            .with_window_attributes(Some(attributes.clone()))
            .build(event_loop, template, |mut configs| {
                // The picker cannot fail; glutin's backends report "no matching
                // config" as an error of `find_configs` before calling it.
                configs.next().expect("no matching GL config")
            })
            .map_err(|error| format!("cannot create GL config: {error}"))?;
        let gl_display = gl_config.display();

        let raw_handle = window
            .as_ref()
            .and_then(|window| window.window_handle().ok())
            .map(|handle| handle.as_raw());
        let context_attributes = ContextAttributesBuilder::new().build(raw_handle);
        let fallback_attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(None))
            .build(raw_handle);
        // SAFETY: the raw window handle belongs to a window that outlives the context.
        let not_current = unsafe {
            gl_display
                .create_context(&gl_config, &context_attributes)
                .or_else(|_| gl_display.create_context(&gl_config, &fallback_attributes))
        }
        .map_err(|error| format!("cannot create GL context: {error}"))?;

        let window = match window {
            Some(window) => window,
            None => glutin_winit::finalize_window(event_loop, attributes, &gl_config)
                .map_err(|error| format!("cannot create window: {error}"))?,
        };
        let (width, height): (u32, u32) = window.inner_size().into();
        let surface_attributes = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            window
                .window_handle()
                .map_err(|error| format!("cannot get window handle: {error}"))?
                .as_raw(),
            NonZeroU32::new(width).unwrap_or(NonZeroU32::MIN),
            NonZeroU32::new(height).unwrap_or(NonZeroU32::MIN),
        );
        // SAFETY: the surface is created for the window we own and drop together with it.
        let gl_surface =
            unsafe { gl_display.create_window_surface(&gl_config, &surface_attributes) }
                .map_err(|error| format!("cannot create GL surface: {error}"))?;
        let gl_context = not_current
            .make_current(&gl_surface)
            .map_err(|error| format!("cannot make GL context current: {error}"))?;
        // Vsync is a preference only; rendering works without it.
        let _ = gl_surface.set_swap_interval(&gl_context, SwapInterval::Wait(NonZeroU32::MIN));

        Ok(Self {
            window,
            gl_context,
            gl_display,
            gl_surface,
        })
    }

    /// A glow context for this window's GL context, which must be current.
    pub fn glow_context(&self) -> glow::Context {
        // SAFETY: the GL context is current on this thread (see `new`).
        unsafe {
            glow::Context::from_loader_function_cstr(|name: &CStr| {
                self.gl_display.get_proc_address(name)
            })
        }
    }

    /// Makes this window's GL context current; required before painting when
    /// several windows exist.
    pub fn make_current(&self) -> Result<(), String> {
        if self.gl_context.is_current() {
            return Ok(());
        }
        self.gl_context
            .make_current(&self.gl_surface)
            .map_err(|error| format!("cannot make GL context current: {error}"))
    }

    /// Resizes the surface; the GL context must be current.
    pub fn resize(&self, size: PhysicalSize<u32>) {
        if let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        {
            self.gl_surface.resize(&self.gl_context, width, height);
        }
    }

    pub fn swap_buffers(&self) -> Result<(), String> {
        self.gl_surface
            .swap_buffers(&self.gl_context)
            .map_err(|error| format!("cannot swap buffers: {error}"))
    }
}
