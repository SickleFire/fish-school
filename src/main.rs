mod render;
mod sim;

use std::error::Error;
use std::ffi::CString;
use std::num::NonZeroU32;
use std::time::Instant;

use gl_compute::ComputeDevice;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin_winit::DisplayBuilder;
use raw_window_handle::HasWindowHandle;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

// Field order matters: GL objects drop before the context, the context before the window.
struct State {
    sim: sim::Sim,
    renderer: render::Renderer,
    device: ComputeDevice,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Window,
}

#[derive(Default)]
struct App {
    state: Option<State>,
    cursor: Option<(f64, f64)>,
    paused: bool,
    last: Option<Instant>,
    time: f32,
    frames: u32,
    /// `--screenshot FILE`: run 900 fixed steps, save a PPM image and exit.
    screenshot: Option<String>,
    error: Option<Box<dyn Error>>,
}

fn init(el: &ActiveEventLoop) -> Result<State, Box<dyn Error>> {
    let attrs = Window::default_attributes()
        .with_title("fish school (gl-compute)")
        .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
    let (window, config) = DisplayBuilder::new()
        .with_window_attributes(Some(attrs))
        .build(el, ConfigTemplateBuilder::new(), |mut c| {
            c.next().expect("no OpenGL config")
        })?;
    let window = window.ok_or("no window")?;
    let display = config.display();
    let handle = window.window_handle()?.as_raw();
    let ctx_attrs = ContextAttributesBuilder::new()
        .with_context_api(ContextApi::OpenGl(Some(Version::new(4, 3))))
        .build(Some(handle));
    // SAFETY: `handle` belongs to `window`, which outlives context and surface.
    let context = unsafe { display.create_context(&config, &ctx_attrs)? };
    let size = window.inner_size();
    let surface_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
        handle,
        NonZeroU32::new(size.width.max(1)).unwrap(),
        NonZeroU32::new(size.height.max(1)).unwrap(),
    );
    // SAFETY: as above.
    let surface = unsafe { display.create_window_surface(&config, &surface_attrs)? };
    let context = context.make_current(&surface)?;
    let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));

    let load = |name: &str| {
        display.get_proc_address(&CString::new(name).unwrap()).cast::<std::ffi::c_void>()
    };
    gl::load_with(|n| load(n).cast());
    // SAFETY: the context is current and the loader belongs to it.
    let device = unsafe { ComputeDevice::from_loader_function(load) }?;
    let sim = sim::Sim::new(&device)?;
    // SAFETY: context current, functions loaded.
    let renderer = unsafe { render::Renderer::new() };
    Ok(State { sim, renderer, device, surface, context, window })
}

/// Maps a cursor position in pixels to tank coordinates.
fn to_world(c: (f64, f64), size: (u32, u32)) -> [f32; 2] {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let scale = (w / sim::WORLD[0]).min(h / sim::WORLD[1]) / 2.0;
    [(c.0 as f32 - w / 2.0) / scale, (h / 2.0 - c.1 as f32) / scale]
}

fn save_ppm(path: &str, (w, h): (u32, u32)) -> std::io::Result<()> {
    let (w, h) = (w as usize, h as usize);
    let mut px = vec![0u8; w * h * 3];
    // SAFETY: `px` holds exactly w*h tightly packed RGB pixels.
    unsafe {
        gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
        gl::ReadPixels(0, 0, w as i32, h as i32, gl::RGB, gl::UNSIGNED_BYTE, px.as_mut_ptr().cast());
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for row in px.chunks(w * 3).rev() {
        out.extend_from_slice(row);
    }
    std::fs::write(path, out)
}

impl App {
    fn frame(&mut self, el: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let Some(s) = self.state.as_mut() else { return Ok(()) };
        let size = s.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(()); // minimised
        }
        let size = (size.width, size.height);
        let now = Instant::now();
        let dt = self.last.map_or(0.0, |t| (now - t).as_secs_f32()).min(1.0 / 30.0);
        self.last = Some(now);
        let shark = self.cursor.map(|c| to_world(c, size));

        if self.screenshot.is_some() {
            for _ in 0..900 {
                s.sim.step(1.0 / 60.0, None)?;
            }
        } else {
            // A zero step while paused keeps the buffers bound for drawing.
            let dt = if self.paused { 0.0 } else { dt };
            s.sim.step(dt, shark)?;
            self.time += dt;
        }
        // SAFETY: the context is current on this thread.
        unsafe { s.renderer.draw(sim::COUNT, sim::WORLD, self.time, size) };

        if let Some(path) = self.screenshot.as_deref() {
            s.device.finish();
            save_ppm(path, size)?;
            let fish = s.sim.read()?;
            let bad = fish
                .iter()
                .filter(|f| !(f.pos[0].abs() <= sim::WORLD[0] && f.pos[1].abs() <= sim::WORLD[1]))
                .count();
            // SAFETY: context current.
            let err = unsafe { gl::GetError() };
            println!("saved {path}; fish out of bounds or NaN: {bad}; GL error: {err}");
            el.exit();
            return Ok(());
        }
        s.surface.swap_buffers(&s.context)?;

        self.frames += 1;
        if self.frames % 60 == 0 {
            s.window.set_title(&format!(
                "fish school (gl-compute) | {} fish | {:.1} ms",
                sim::COUNT,
                dt * 1000.0
            ));
        }
        Ok(())
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: Box<dyn Error>) {
        self.error = Some(e);
        el.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_none() {
            match init(el) {
                Ok(s) => self.state = Some(s),
                Err(e) => self.fail(el, e),
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some((position.x, position.y))
            }
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => el.exit(),
                    Key::Named(NamedKey::Space) if !event.repeat => self.paused = !self.paused,
                    _ => {}
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(s), Some(w), Some(h)) = (
                    &self.state,
                    NonZeroU32::new(size.width),
                    NonZeroU32::new(size.height),
                ) {
                    s.surface.resize(&s.context, w, h);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.frame(el) {
                    self.fail(el, e);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(s) = &self.state {
            s.window.request_redraw();
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.state = None; // release GL objects while the display is alive
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mut app = App::default();
    if args.next().as_deref() == Some("--screenshot") {
        app.screenshot = Some(args.next().ok_or("--screenshot needs a file name")?);
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
