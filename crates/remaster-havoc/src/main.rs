//! Remaster Havoc: a new engine for Rayman 3, running natively. It needs an
//! installed copy of the game and reads its data files; no game data is bundled.

mod assets;
mod capture;
mod data;
mod fonts;
mod gpu;
mod rework;
mod settings;
mod text;
mod ui;

use std::sync::Arc;

use egui_wgpu::wgpu;
use egui_winit::winit;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Fullscreen, Window, WindowId};

use data::GameData;
use settings::Settings;

struct Running {
    window: Arc<Window>,
    gpu: gpu::Gpu,
    egui: egui::Context,
    egui_input: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
}

/// Developer options from the command line.
#[derive(Default)]
struct DevOptions {
    /// `--screenshot <file.bmp>`: save a frame after the menu settled, then quit.
    screenshot: Option<std::path::PathBuf>,
    /// `--wait <seconds>`: when to take the screenshot (default 2).
    wait: Option<f64>,
    started: Option<std::time::Instant>,
}

struct App {
    settings: Settings,
    assets: assets::AssetHub,
    /// Fonts version the menus were last given.
    fonts_installed: Option<u64>,
    data: Result<GameData, String>,
    menu: ui::Menu,
    running: Option<Running>,
    dev: DevOptions,
}

impl App {
    fn new() -> Self {
        let mut settings = Settings::load();
        if settings.game_dir.is_none() {
            settings.game_dir = r3_data::install::guess();
        }
        let data = open_data(&settings);
        let assets = assets::AssetHub::new(settings.rework());
        let mut menu = ui::Menu::new(&settings);
        let mut dev = DevOptions::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--screenshot" => dev.screenshot = args.next().map(Into::into),
                "--wait" => dev.wait = args.next().and_then(|s| s.parse().ok()),
                // `--page home|levels|textures|fonts|options|data`
                "--page" => {
                    let page = args.next().unwrap_or_default();
                    menu.open(&page, &data, &assets.current());
                }
                // after `--page textures`: `--select bonus` or `--select bonus/ball_water.gf`;
                // after `--page levels`: `--select wood_10`
                "--select" => menu.select(&args.next().unwrap_or_default()),
                other => log::warn!("unknown option {other}"),
            }
        }
        Self { settings, assets, fonts_installed: None, data, menu, running: None, dev }
    }

    fn apply_display(&mut self) {
        let Some(r) = &mut self.running else { return };
        r.gpu.set_vsync(self.settings.display.vsync);
        let want_fullscreen = self.settings.display.fullscreen;
        if r.window.fullscreen().is_some() != want_fullscreen {
            r.window.set_fullscreen(want_fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        r.egui.set_zoom_factor(self.settings.display.ui_scale);
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(r) = &mut self.running else { return };
        self.assets.refresh();
        let assets = self.assets.current();
        if self.fonts_installed != Some(assets.fonts_version) {
            ui::theme::install_fonts(&r.egui, &assets.fonts);
            self.fonts_installed = Some(assets.fonts_version);
        }
        let raw_input = r.egui_input.take_egui_input(&r.window);
        let mut actions = Vec::new();
        let gpu_name = r.gpu.adapter_name.clone();
        let (settings, data, menu) = (&mut self.settings, &self.data, &mut self.menu);
        let mut output = r.egui.run_ui(raw_input, |ui| {
            actions = menu.show(ui, settings, data, &assets, &gpu_name);
        });
        r.egui_input.handle_platform_output(&r.window, output.platform_output);
        let primitives = r.egui.tessellate(output.shapes, output.pixels_per_point);

        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in deltas {
                r.egui_renderer.update_texture(&r.gpu.device, &r.gpu.queue, id, &delta);
            }
        }
        if let gpu::Frame::Ready(frame) = r.gpu.acquire() {
            let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = r.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [r.gpu.config.width, r.gpu.config.height],
                pixels_per_point: output.pixels_per_point,
            };
            let extra = r.egui_renderer.update_buffers(&r.gpu.device, &r.gpu.queue, &mut encoder, &primitives, &screen);
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                let mut pass = pass.forget_lifetime();
                r.egui_renderer.render(&mut pass, &primitives, &screen);
            }
            r.gpu.queue.submit(extra.into_iter().chain([encoder.finish()]));
            let started = *self.dev.started.get_or_insert_with(std::time::Instant::now);
            let due = started.elapsed().as_secs_f64() >= self.dev.wait.unwrap_or(2.0);
            if let Some(path) = self.dev.screenshot.as_ref().filter(|_| due) {
                match capture::save_bmp(&r.gpu.device, &r.gpu.queue, &frame.texture, path) {
                    Ok(()) => log::info!("screenshot saved to {}", path.display()),
                    Err(e) => log::error!("screenshot: {e}"),
                }
                event_loop.exit();
            }
            r.window.pre_present_notify();
            r.gpu.queue.present(frame);
        }
        for id in output.textures_delta.free.drain() {
            r.egui_renderer.free_texture(&id);
        }
        let repaint = output.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay);
        if repaint.is_some_and(|d| d.is_zero()) || self.dev.screenshot.is_some() {
            r.window.request_redraw();
        } else if let Some(d) = repaint.filter(|d| *d < std::time::Duration::from_secs(10)) {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::wait_duration(d));
        }

        for action in actions {
            match action {
                ui::Action::Quit => event_loop.exit(),
                ui::Action::SettingsChanged => {
                    self.settings.save();
                    self.apply_display();
                }
                ui::Action::ReloadData => {
                    self.settings.save();
                    self.data = open_data(&self.settings);
                    self.assets = assets::AssetHub::new(self.settings.rework());
                    self.fonts_installed = None;
                    self.menu.data_changed();
                }
            }
        }
    }
}

fn open_data(settings: &Settings) -> Result<GameData, String> {
    match &settings.game_dir {
        Some(dir) => GameData::open(dir),
        None => Err("No installed copy found".into()),
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("Remaster Havoc")
            .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(960.0, 600.0));
        if self.settings.display.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                log::error!("could not open a window: {e}");
                event_loop.exit();
                return;
            }
        };
        let gpu = match gpu::Gpu::new(window.clone(), self.settings.display.vsync) {
            Ok(g) => g,
            Err(e) => {
                log::error!("{e}");
                event_loop.exit();
                return;
            }
        };
        let egui = egui::Context::default();
        ui::theme::install_style(&egui);
        egui.set_zoom_factor(self.settings.display.ui_scale);
        let egui_input = egui_winit::State::new(
            egui.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let egui_renderer = egui_wgpu::Renderer::new(&gpu.device, gpu.config.format, egui_wgpu::RendererOptions::default());
        self.running = Some(Running { window, gpu, egui, egui_input, egui_renderer });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(r) = &mut self.running else { return };
        let response = r.egui_input.on_window_event(&r.window, &event);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                r.gpu.resize(size.width, size.height);
                r.window.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {
                if response.repaint {
                    r.window.request_redraw();
                }
            }
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // release the window, surface and clipboard while the display connection
        // is still open; dropping them after the event loop crashes on Wayland
        self.running = None;
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // redraw when a requested repaint delay has passed
        if let Some(r) = &self.running {
            r.window.request_redraw();
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"))
        .init();
    let event_loop = match EventLoop::new() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("could not start: {e}");
            std::process::exit(1);
        }
    };
    let mut app = App::new();
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
