//! Remaster Havoc: a native modern engine for Rayman 3: Hoodlum Havoc.
//! Requires a pre-installed copy of Rayman 3; no original game assets are bundled.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod achievements;
mod assets;
mod audio;
mod bench;
mod changelog;
mod video;
mod capture;
mod climate;
mod data;
mod fonts;
mod fps;
mod gamepad;
mod gpu;
mod hud;
mod hud_classic;
mod i18n;
mod launcher;
mod logging;
mod modern;
mod play;
mod qc;
mod render;
mod replay;
mod rework;
mod rework_mesh;
mod save;
mod settings;
mod text;
mod ui;
mod updater;
mod viewer;
mod water_activity;

use std::sync::Arc;

use egui_wgpu::wgpu;
use egui_winit::winit;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use data::GameData;
use settings::Settings;

struct MenuVideo {
    player: video::VideoPlayer,
    title: String,
    started: std::time::Instant,
    hint_until: std::time::Instant,
}

struct Running {
    // Drop `renderer` (which shuts down NVIDIA NGX on the Vulkan device) and
    // `egui_renderer` BEFORE `gpu` drops the underlying `wgpu::Device`.
    // Built lazily on a background thread while the Main Menu stays immediately usable.
    renderer: Option<render::Renderer>,
    renderer_init: Option<std::sync::mpsc::Receiver<render::Renderer>>,
    renderer_progress: Option<Arc<render::InitProgress>>,
    egui_renderer: egui_wgpu::Renderer,
    egui_input: egui_winit::State,
    egui: egui::Context,
    gpu: gpu::Gpu,
    window: Arc<Window>,
    frames_presented: u32,
}

impl Drop for Running {
    fn drop(&mut self) {
        // If the user exits while background renderer init is still in-flight,
        // wait for it to finish and drop the Renderer BEFORE `self.gpu` drops `VkDevice`.
        if let Some(rx) = self.renderer_init.take() {
            if let Ok(ren) = rx.recv() {
                self.renderer = Some(ren);
            }
        }
        self.renderer = None;
    }
}

impl Running {
    fn apply_renderer_display(renderer: &mut render::Renderer, display: &settings::Display) {
        renderer.set_dlss_mode(display.dlss);
        renderer.set_quality(display.quality);
        renderer.set_render_scale(display.render_scale);
        renderer.set_ray_tracing(display.effective_ray_tracing());
    }

    /// Starts lazy background pipeline/NGX initialization for the active MSAA sample
    /// count so the Main Menu opens immediately and shaders compile quietly in the background.
    fn start_renderer_init(&mut self, preferred_samples: u32) {
        if self.renderer.is_some()
            || self.renderer_init.is_some()
            || self.gpu.adapter_info.device_type == wgpu::DeviceType::Cpu
        {
            return;
        }
        let device = self.gpu.device.clone();
        let format = self.gpu.config.format;
        let adapter_info = self.gpu.adapter_info.clone();
        let total = render::InitProgress::total_steps_for_samples(Some(preferred_samples));
        let progress = Arc::new(render::InitProgress::new_with_total(total));
        let progress_bg = progress.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("renderer-init".into())
            .spawn(move || {
                let renderer = render::Renderer::new_with_cache_progress_for_samples(
                    &device,
                    format,
                    Some(&adapter_info),
                    Some(progress_bg.as_ref()),
                    Some(preferred_samples),
                );
                let _ = tx.send(renderer);
                // Pre-warm remastered prop caches AFTER shaders finish so CPU never
                // competes with window creation or Vulkan PSO compilation on startup.
                render::spawn_asset_prewarm();
            });
        if spawned.is_ok() {
            self.renderer_init = Some(rx);
            self.renderer_progress = Some(progress);
        }
    }

    /// Non-blocking poll: installs the background-built `Renderer` in <0.01 ms
    /// as soon as it finishes.
    fn poll_renderer(&mut self, display: &settings::Display) {
        if self.renderer.is_some() {
            return;
        }
        let Some(rx) = self.renderer_init.as_ref() else { return };
        match rx.try_recv() {
            Ok(mut renderer) => {
                self.renderer_init = None;
                self.renderer_progress = None;
                Self::apply_renderer_display(&mut renderer, display);
                self.renderer = Some(renderer);
                self.window.request_redraw();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.renderer_init = None;
                self.renderer_progress = None;
            }
        }
    }

    fn renderer_progress_snapshot(&self) -> render::InitProgressSnapshot {
        self.renderer_progress
            .as_ref()
            .map(|p| p.snapshot())
            .unwrap_or(render::InitProgressSnapshot {
                done: 0,
                total: render::InitProgress::TOTAL_STEPS,
                stage: render::InitStage::OpeningCache,
                cache_warm: false,
            })
    }

    fn ensure_renderer(&mut self, display: &settings::Display) {
        if self.renderer.is_none() {
            let mut renderer = if let Some(rx) = self.renderer_init.take() {
                self.renderer_progress = None;
                rx.recv().unwrap_or_else(|_| {
                    render::Renderer::new_with_cache(
                        &self.gpu.device,
                        self.gpu.config.format,
                        Some(&self.gpu.adapter_info),
                    )
                })
            } else {
                let r = render::Renderer::new_with_cache(
                    &self.gpu.device,
                    self.gpu.config.format,
                    Some(&self.gpu.adapter_info),
                );
                render::spawn_asset_prewarm();
                r
            };
            Self::apply_renderer_display(&mut renderer, display);
            self.renderer = Some(renderer);
        }
    }
}

/// Developer options from the command line.
#[derive(Default)]
struct DevOptions {
    /// `--screenshot <file.bmp>`: save a frame after the menu settled, then quit.
    screenshot: Option<std::path::PathBuf>,
    /// `--wait <seconds>`: when to take the screenshot (default 2).
    wait: Option<f64>,
    /// `--era-transition <0.0..1.0>`: freeze a Classic ↔ Remastered transition frame for inspection.
    era_transition: Option<f32>,
    era_transition_armed: bool,
    started: Option<std::time::Instant>,
}

/// `--camera x,y,z,yaw,pitch` (angles in degrees), as the viewer's overlay shows it.
fn parse_camera(s: &str) -> Option<render::FlyCamera> {
    let v: Vec<f32> = s.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let [x, y, z, yaw, pitch] = v[..] else { return None };
    Some(render::FlyCamera::new(glam::Vec3::new(x, y, z), yaw.to_radians(), pitch.to_radians()))
}

struct App {
    settings: Settings,
    assets: assets::AssetHub,
    /// Fonts version the menus were last given.
    fonts_installed: Option<u64>,
    data: Result<GameData, String>,
    saves: save::SaveBank,
    menu: ui::Menu,
    /// A level shown in 3D, in front of the menu.
    view: Option<viewer::LevelView>,
    running: Option<Running>,
    dev: DevOptions,
    /// The cursor is captured for playing (raw mouse motion turns the camera).
    mouse_locked: bool,
    /// Cross-platform controller / gamepad manager (`gilrs`).
    gamepad: gamepad::GamepadManager,
    /// Timestamp of last gamepad poll for menu/nav repeat timing.
    last_pad_poll: Option<std::time::Instant>,
    /// Active gameplay cheats persisted across stage transitions (Pause → Cheats).
    cheats: r3_sim::Cheats,
    /// Ultra-lightweight rolling framerate counter HUD (`F3` anytime).
    fps: fps::FpsCounter,
    /// Frame-pacing deadline for FPS cap and automatic Main Menu frame cap.
    next_frame_deadline: Option<std::time::Instant>,
    /// Recomp Achievements IPC channel + standalone local tracker & toasts.
    achievements: achievements::Achievements,
    /// Last OS theme reported by `winit::window::Window::theme()` / `WindowEvent::ThemeChanged`.
    winit_theme: Option<winit::window::Theme>,
    /// Last resolved dark/light UI theme applied to `egui::Context`.
    applied_dark_theme: Option<bool>,
    /// Tracks whether the OS window currently has input focus (drives auto-pause & background mute).
    window_focused: bool,
    /// Fullscreen `.bik` cutscene currently playing from Extras → Cutscene Theater.
    menu_video: Option<MenuVideo>,
    /// Timestamp when the player began waiting for lazy background shaders to finish.
    shader_wait_started: Option<std::time::Instant>,
}

impl App {
    fn new() -> Self {
        let raw_args: Vec<String> = std::env::args().skip(1).collect();
        let cli_game_dir = launcher::extract_path_arg(&raw_args, &["--game-dir", "--game"]);
        let env_game_dir = std::env::var_os("R3_DATA")
            .filter(|v| !v.is_empty())
            .and_then(|v| r3_data::install::validate_install(std::path::Path::new(&v)).ok());
        let guessed_game_dir = if env_game_dir.is_none() && cli_game_dir.is_none() {
            r3_data::install::guess()
        } else {
            None
        };
        let initial_hint = env_game_dir
            .clone()
            .or_else(|| cli_game_dir.clone())
            .or_else(|| guessed_game_dir.clone());
        let mut settings = Settings::load_with_game_dir_hint(initial_hint.as_deref());
        if let Some(p) = cli_game_dir {
            settings.game_dir = Some(p);
        }
        // Prefer an explicit `R3_DATA` override if valid; otherwise auto-detect
        // when unset or when a previously saved path no longer exists (including
        // an installation placed directly alongside this executable).
        if let Some(valid) = env_game_dir {
            settings.game_dir = Some(valid);
        }
        let saved_valid = settings
            .game_dir
            .as_deref()
            .is_some_and(|p| r3_data::install::validate_install(p).is_ok());
        if !saved_valid {
            if let Some(detected) = guessed_game_dir.or_else(r3_data::install::guess) {
                settings.game_dir = Some(detected);
            }
        }
        let data = open_data(&settings);
        let saves = save::SaveBank::load();
        let assets = assets::AssetHub::new(settings.rework());
        let mut menu = ui::Menu::new(&settings);
        let mut dev = DevOptions::default();
        let mut dev_update_banner: Option<String> = None;
        let mut view = None;
        let mut args = raw_args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--game-dir" | "--game" | "--data-dir" => {
                    let _ = args.next();
                }
                a if a.starts_with("--game-dir=") || a.starts_with("--game=") || a.starts_with("--data-dir=") => {}
                "--screenshot" => dev.screenshot = args.next().map(Into::into),
                "--wait" => dev.wait = args.next().and_then(|s| s.parse().ok()),
                // `--page home|play|levels|textures|fonts|options|data`
                "--page" => {
                    let page = args.next().unwrap_or_default();
                    menu.open(&page, &data, &assets.current());
                }
                // after `--page textures`: `--select bonus` or `--select bonus/ball_water.gf`;
                // after `--page levels`: `--select wood_10`
                "--select" => menu.select(&args.next().unwrap_or_default()),
                // `--dev-playground`: launch directly into the BeamNG-style Model Showcase Playground
                "--dev-playground" => {
                    match &data {
                        Ok(d) => {
                            menu.open("dev", &data, &assets.current());
                            let sandbox_save = saves.active().cloned().unwrap_or_default();
                            view = Some(viewer::LevelView::open_session(
                                render::dev_playground::DEV_PLAYGROUND_LEVEL,
                                d,
                                assets.current(),
                                sandbox_save,
                                viewer::PlaySession::Sandbox,
                                settings.language,
                                settings.display.effective_ray_tracing().any(),
                            ));
                        }
                        Err(e) => log::warn!("{e}"),
                    }
                }
                // `--view wood_10`: show a level in 3D sandbox (never mutates campaign saves)
                "--view" => {
                    let name = args.next().unwrap_or_default();
                    match &data {
                        Ok(d) if d.levels.iter().any(|l| l.eq_ignore_ascii_case(&name)) => {
                            menu.open("levels", &data, &assets.current());
                            menu.select(&name);
                            let sandbox_save = saves.active().cloned().unwrap_or_default();
                            view = Some(viewer::LevelView::open_session(
                                &name,
                                d,
                                assets.current(),
                                sandbox_save,
                                viewer::PlaySession::Sandbox,
                                settings.language,
                                settings.display.effective_ray_tracing().any(),
                            ));
                        }
                        Ok(_) => log::warn!("no level named {name}"),
                        Err(e) => log::warn!("{e}"),
                    }
                }
                // after `--view`: `--camera x,y,z,yaw,pitch`
                "--camera" => match args.next().as_deref().and_then(parse_camera) {
                    Some(camera) => match &mut view {
                        Some(v) => v.set_camera(camera),
                        None => log::warn!("--camera goes after --view"),
                    },
                    None => log::warn!("--camera wants x,y,z,yaw,pitch"),
                },
                // after `--view`: send a gust of wind over the camera
                "--gust" => match &mut view {
                    Some(v) => v.request_gust(),
                    None => log::warn!("--gust goes after --view"),
                },
                // after `--view`: play Rayman from where he starts, or (`--play-here`)
                // from the ground under the camera
                "--play" | "--play-here" => match &mut view {
                    Some(v) => v.request_play(arg == "--play-here"),
                    None => log::warn!("{arg} goes after --view"),
                },
                // after `--view`: start playing and record inputs/milestones to a `.r3rec` clip
                "--record" => {
                    let path = args
                        .next()
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| replay::ReplayRecorder::default_clip_path("clip"));
                    match &mut view {
                        Some(v) => {
                            v.request_play(false);
                            v.request_record(path);
                        }
                        None => log::warn!("--record goes after --view"),
                    }
                },
                // after `--view`: open directly in interactive Photo Mode (`F2`)
                "--photo-mode" => match &mut view {
                    Some(v) => v.request_photo_mode(),
                    None => log::warn!("--photo-mode goes after --view"),
                },
                // after `--view`: open paused (optionally with Settings / Graphics / Controls / Cheats or sample save toast)
                "--pause" | "--pause-saved" | "--pause-settings" | "--pause-graphics" | "--pause-controls" | "--pause-cheats" => match &mut view {
                    Some(v) => {
                        if arg == "--pause-cheats" {
                            v.request_pause_cheats();
                        } else {
                            v.request_pause(
                                arg == "--pause-settings" || arg == "--pause-graphics" || arg == "--pause-controls",
                                arg == "--pause-saved",
                                match arg.as_str() {
                                    "--pause-graphics" => 1,
                                    "--pause-controls" => 3,
                                    _ => 0,
                                },
                            );
                        }
                    }
                    None => log::warn!("{arg} goes after --view"),
                },
                // after `--view`: hold the stick while playing, `--stick 0,1` forward
                "--stick" => {
                    let stick = args.next().and_then(|s| {
                        let (x, y) = s.split_once(',')?;
                        Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
                    });
                    match (&mut view, stick) {
                        (Some(v), Some(stick)) => v.hold_stick(stick),
                        (None, _) => log::warn!("--stick goes after --view"),
                        (_, None) => log::warn!("--stick wants x,y"),
                    }
                }
                // after `--view`: hold a button while playing, `--hold shoot`
                // (jump, shoot, strafe, crouch, walk/sneak, grimace; `shoot@6` from 6 s on),
                // or tap it once a second
                "--hold" | "--tap" => {
                    let name = args.next().unwrap_or_default();
                    match &mut view {
                        Some(v) => {
                            if !v.hold_button(&name, arg == "--tap") {
                                log::warn!("{arg} wants jump, shoot, strafe, crouch, walk/sneak or grimace");
                            }
                        }
                        None => log::warn!("{arg} goes after --view"),
                    }
                }
                // after `--view`: splash the water where the camera looks
                "--splash" => match &mut view {
                    Some(v) => v.request_splash(),
                    None => log::warn!("--splash goes after --view"),
                },
                // start directly in Classic 2003 or Remastered graphics mode (same as pressing F1 in-game)
                "--classic" => settings.display.classic_graphics = true,
                "--modern" => settings.display.classic_graphics = false,
                "--hud" => {
                    if let Some(style) = args.next().as_deref().and_then(settings::HudStyle::from_cli) {
                        settings.display.hud_style = style;
                    } else {
                        log::warn!("--hud wants auto|modern|classic");
                    }
                }
                "--dlss" => {
                    if let Some(m) = args.next().as_deref().and_then(settings::DlssMode::from_cli) {
                        settings.display.dlss = m;
                    } else {
                        log::warn!("--dlss wants off|dlaa|quality|balanced|performance|ultra");
                    }
                }
                "--fps" => settings.display.show_fps = true,
                "--no-fps" => settings.display.show_fps = false,
                "--theme" => {
                    if let Some(m) = args.next().as_deref().and_then(settings::ThemeMode::from_cli) {
                        settings.display.theme = m;
                    } else {
                        log::warn!("--theme wants system|light|dark");
                    }
                }
                "--era-transition" => {
                    dev.era_transition = args.next().and_then(|s| s.parse::<f32>().ok()).map(|t| t.clamp(0.0, 1.0));
                }
                "--dev-update-banner" => {
                    dev_update_banner = args.next();
                }
                "--dev-stat-popup" => match &mut view {
                    Some(v) => v.simulate_stat_popups(),
                    None => log::warn!("--dev-stat-popup goes after --view"),
                },
                other => log::warn!("unknown option {other}"),
            }
        }
        if let Some(ver) = dev_update_banner {
            menu.simulate_update_banner(&ver);
        } else if !launcher::is_managed() && dev.screenshot.is_none() && settings.updates.check_on_startup {
            menu.start_startup_update_check();
        }
        let mut achievements = achievements::Achievements::new();
        if view.is_some() {
            achievements.on_casual("sandbox");
        }
        Self {
            settings,
            assets,
            fonts_installed: None,
            data,
            saves,
            menu,
            view,
            running: None,
            dev,
            mouse_locked: false,
            gamepad: gamepad::GamepadManager::new(),
            last_pad_poll: None,
            cheats: r3_sim::Cheats::default(),
            fps: fps::FpsCounter::new(),
            next_frame_deadline: None,
            achievements,
            winit_theme: None,
            applied_dark_theme: None,
            window_focused: true,
            menu_video: None,
            shader_wait_started: None,
        }
    }

    fn sync_ui_theme(&mut self) {
        let dark = ui::theme::resolve_dark_mode(self.settings.display.theme, self.winit_theme);
        if self.applied_dark_theme != Some(dark) {
            if let Some(r) = &self.running {
                ui::theme::apply_theme(&r.egui, dark);
                r.window.request_redraw();
            }
            self.applied_dark_theme = Some(dark);
        }
    }

    fn apply_display(&mut self) {
        self.sync_ui_theme();
        let Some(r) = &mut self.running else { return };
        r.gpu.set_vsync(self.settings.display.vsync);
        let want_fullscreen = self.settings.display.fullscreen;
        if r.window.fullscreen().is_some() != want_fullscreen {
            r.window.set_fullscreen(want_fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        r.egui.set_zoom_factor(self.settings.display.ui_scale);
        if let Some(renderer) = r.renderer.as_mut() {
            renderer.set_dlss_mode(self.settings.display.dlss);
            renderer.set_quality(self.settings.display.quality);
            renderer.set_render_scale(self.settings.display.render_scale);
            renderer.set_ray_tracing(self.settings.display.effective_ray_tracing());
        }
    }

    fn pace_frame(&mut self) {
        if self.settings.display.vsync || self.dev.screenshot.is_some() {
            self.next_frame_deadline = None;
            return;
        }
        // Automatically cap idle Main Menu at 120 FPS when VSync is off to avoid
        // 900+ FPS GPU coil whine & power draw while keeping menus snappy.
        let target_hz = if self.view.is_none() {
            Some(self.settings.display.fps_cap.limit_hz().map_or(120, |c| c.min(120)))
        } else {
            self.settings.display.fps_cap.limit_hz()
        };
        let Some(hz) = target_hz else {
            self.next_frame_deadline = None;
            return;
        };
        let frame_dur = std::time::Duration::from_secs_f64(1.0 / f64::from(hz));
        let now = std::time::Instant::now();
        if let Some(deadline) = self.next_frame_deadline {
            if deadline > now {
                let rem = deadline - now;
                if rem > std::time::Duration::from_micros(1500) {
                    std::thread::sleep(rem - std::time::Duration::from_micros(1200));
                }
                while std::time::Instant::now() < deadline {
                    std::hint::spin_loop();
                }
            }
            let after = std::time::Instant::now();
            self.next_frame_deadline = Some(if after > deadline + frame_dur { after + frame_dur } else { deadline + frame_dur });
        } else {
            self.next_frame_deadline = Some(now + frame_dur);
        }
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        self.pace_frame();
        let Some(r) = &mut self.running else { return };
        self.assets.refresh();
        let assets = self.assets.current();
        if self.fonts_installed != Some(assets.fonts_version) {
            ui::theme::install_fonts(&r.egui, &assets.fonts);
            self.fonts_installed = Some(assets.fonts_version);
        }
        let preferred_samples = if self.settings.display.dlss.is_enabled() && !self.settings.display.classic_graphics {
            1
        } else {
            render::SAMPLES
        };
        if self.data.is_ok() && (r.frames_presented >= 1 || self.view.is_some()) {
            r.start_renderer_init(preferred_samples);
        }
        r.poll_renderer(&self.settings.display);
        // Lazy non-blocking startup: the Main Menu opens immediately while shaders
        // compile in the background. ONLY show the full-screen branded shader loading
        // screen when the player actually launches into gameplay/3D before shaders finish!
        let waiting_for_shaders = self.view.is_some()
            && r.renderer.is_none()
            && r.gpu.adapter_info.device_type != wgpu::DeviceType::Cpu;
        if waiting_for_shaders {
            self.shader_wait_started.get_or_insert_with(std::time::Instant::now);
        } else {
            self.shader_wait_started = None;
        }
        if self.view.is_some() && !waiting_for_shaders {
            r.ensure_renderer(&self.settings.display);
        }
        if !waiting_for_shaders {
            if let Some(view) = &mut self.view {
                let renderer = r.renderer.as_mut().expect("renderer initialized for active 3D view");
                view.update(&r.gpu.device, &r.gpu.queue, renderer, &assets, &self.settings.display, self.settings.audio, self.settings.language);
                if let Some((slot, state)) = view.take_saved_sync() {
                    if slot < save::SLOT_COUNT {
                        self.saves.slots[slot] = Some(state);
                    }
                }
                if let Some(qs_meta) = view.take_quicksave_sync() {
                    self.saves.quicksave = Some(qs_meta);
                }
                view.sync_quicksave_if_needed(&r.gpu.device, &r.gpu.queue);
            }
        }
        self.achievements.tick();
        let cheats_unlocked = self.achievements.is_unlocked("beat_game")
            || self.saves.slots.iter().flatten().any(|s| s.end_of_game);
        if let Some(view) = &mut self.view {
            view.set_cheats_unlocked(cheats_unlocked);
            self.achievements.set_presence(&view.presence_text());
        } else {
            self.achievements.set_presence("Main Menu");
        }
        let now_frame = std::time::Instant::now();
        self.fps.tick(now_frame);
        let pad_dt = self.last_pad_poll.map_or(1.0 / 60.0, |t| (now_frame - t).as_secs_f32()).min(0.1);
        self.last_pad_poll = Some(now_frame);
        let in_main_menu = self.view.is_none()
            && self.menu_video.is_none()
            && !waiting_for_shaders
            && self.dev.screenshot.is_none();
        let bg_muted = !self.window_focused && self.settings.audio.mute_in_background;
        self.menu
            .sync_menu_audio(in_main_menu, &self.data, self.settings.audio, bg_muted, pad_dt);
        let pad = self.gamepad.poll(pad_dt, &self.settings.controller);
        let controller_name = self.gamepad.connected_name().map(str::to_owned);

        let raw_input = r.egui_input.take_egui_input(&r.window);
        let mut actions = Vec::new();
        let mut view_action = None;
        let mut view_settings_changed = false;
        let mut fps_toggled = false;
        let mut cancel_shader_wait = false;
        let dlss_available = r.renderer.as_ref().is_some_and(|ren| ren.dlss_available());
        let active_dlss = r
            .renderer
            .as_ref()
            .and_then(|ren| ren.active_dlss_mode(self.settings.display.effective_modern()));
        let render_res = r
            .renderer
            .as_ref()
            .and_then(|ren| ren.last_render_size())
            .or(Some((r.gpu.config.width, r.gpu.config.height)));
        let (settings, data, saves, menu, view, menu_video, fps, achievements) = (
            &mut self.settings,
            &self.data,
            &self.saves,
            &mut self.menu,
            &mut self.view,
            &mut self.menu_video,
            &mut self.fps,
            &self.achievements,
        );
        let ach_toasts = if achievements.quiet_toasts() {
            &[][..]
        } else {
            achievements.active_toasts()
        };
        let shader_wait_snap = waiting_for_shaders.then(|| r.renderer_progress_snapshot());
        let bg_shader_snap = (!waiting_for_shaders
            && view.is_none()
            && data.is_ok()
            && r.renderer.is_none()
            && r.renderer_progress.is_some())
            .then(|| r.renderer_progress_snapshot());
        let wait_elapsed = self
            .shader_wait_started
            .map_or(0.0, |t0| t0.elapsed().as_secs_f32());
        let gpu_name = r.gpu.adapter_info.name.clone();
        let mut output = r.egui.run_ui(raw_input, |ui| {
            if let Some(snap) = shader_wait_snap {
                if menu.show_startup_loading(ui, settings.language, &gpu_name, snap, wait_elapsed, pad) {
                    cancel_shader_wait = true;
                }
                return;
            }
            if ui.input(|i| i.key_pressed(egui::Key::F3) && !i.modifiers.ctrl) {
                if ui.input(|i| i.modifiers.shift) {
                    settings.display.show_perf_graph = !settings.display.show_perf_graph;
                    if settings.display.show_perf_graph {
                        settings.display.show_fps = true;
                    }
                } else {
                    settings.display.show_fps = !settings.display.show_fps;
                }
                fps_toggled = true;
            }
            match view {
                Some(view) => {
                    let (act, changed) = view.ui(ui, settings, dlss_available, pad, controller_name.as_deref());
                    view_action = act;
                    view_settings_changed = changed;
                }
                None if menu_video.is_some() => {
                    let screen = ui.max_rect();
                    let painter = ui.painter().clone();
                    painter.rect_filled(screen, 0.0, egui::Color32::BLACK);
                    let (skip_key, any_input) = ui.input(|i| {
                        let skip = i.key_pressed(egui::Key::Escape)
                            || i.key_pressed(egui::Key::Space)
                            || i.key_pressed(egui::Key::Enter)
                            || i.key_pressed(egui::Key::Tab);
                        let any = !i.keys_down.is_empty() || i.pointer.any_click();
                        (skip, any)
                    });
                    let skip_pad = pad.start_pressed || pad.south_pressed || pad.east_pressed;
                    let mut close_vid = false;
                    if let Some(mv) = menu_video.as_mut() {
                        if any_input || pad.active_this_frame {
                            mv.hint_until = std::time::Instant::now() + std::time::Duration::from_secs(3);
                        }
                        if mv.started.elapsed().as_secs_f32() > 0.35 && (skip_key || skip_pad) {
                            close_vid = true;
                        } else if let Some(tex) = mv.player.poll(ui.ctx()) {
                            let target_aspect = 4.0f32 / 3.0f32;
                            let (w, h) = if screen.width() / screen.height().max(1.0) > target_aspect {
                                let h = screen.height();
                                (h * target_aspect, h)
                            } else {
                                let w = screen.width();
                                (w, w / target_aspect)
                            };
                            let dst = egui::Rect::from_center_size(screen.center(), egui::vec2(w, h));
                            painter.image(
                                tex.id(),
                                dst,
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                egui::Color32::WHITE,
                            );
                        } else if mv.player.is_finished() {
                            close_vid = true;
                        }
                        let rem = mv.hint_until.saturating_duration_since(std::time::Instant::now()).as_secs_f32();
                        if rem > 0.0 && !close_vid {
                            let alpha = (rem / 0.6).clamp(0.0, 1.0);
                            let hint_text = crate::i18n::t(
                                settings.language,
                                "Enter / Space / Esc — Close",
                                "Entrée / Espace / Échap — Fermer",
                                "Intro / Espacio / Esc — Cerrar",
                                "Invio / Spazio / Esc — Chiudi",
                                "Enter / Leertaste / Esc — Schließen",
                            );
                            let title_g = painter.layout_no_wrap(
                                mv.title.clone(),
                                ui::theme::semibold(15.0),
                                ui::theme::MIST.gamma_multiply(alpha),
                            );
                            let t_pos = screen.left_top() + egui::vec2(24.0, 20.0);
                            let t_bg = egui::Rect::from_min_size(t_pos, title_g.size()).expand2(egui::vec2(12.0, 6.0));
                            painter.rect_filled(t_bg, 8.0, ui::theme::NIGHT.gamma_multiply(0.72 * alpha));
                            painter.galley(t_pos, title_g, ui::theme::MIST.gamma_multiply(alpha));

                            let g = painter.layout_no_wrap(
                                hint_text.to_owned(),
                                ui::theme::semibold(14.0),
                                ui::theme::MIST.gamma_multiply(alpha),
                            );
                            let pos = screen.right_bottom() - g.size() - egui::vec2(26.0, 22.0);
                            let bg = egui::Rect::from_min_size(pos, g.size()).expand2(egui::vec2(12.0, 7.0));
                            painter.rect_filled(bg, 8.0, ui::theme::NIGHT.gamma_multiply(0.72 * alpha));
                            painter.galley(pos, g, ui::theme::MIST.gamma_multiply(alpha));
                        }
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
                    }
                    if close_vid {
                        *menu_video = None;
                    }
                }
                None => {
                    actions = menu.show(
                        ui,
                        settings,
                        data,
                        &assets,
                        saves,
                        achievements,
                        dlss_available,
                        pad,
                        controller_name.as_deref(),
                        bg_shader_snap,
                    )
                }
            }
            let hide_fps = view.as_ref().is_some_and(|v| v.hide_global_hud()) || menu_video.is_some();
            if settings.display.show_fps && !hide_fps {
                fps.draw_detailed(
                    ui.ctx(),
                    now_frame,
                    active_dlss,
                    settings.display.show_perf_graph,
                    Some(&gpu_name),
                    render_res,
                );
            }
            if !ach_toasts.is_empty() && !hide_fps {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("achievement_toasts"),
                ));
                let toast_frame = hud::hud_safe_rect(ui.ctx().content_rect(), settings.display.hud_safe_zone);
                hud::draw_achievement_toasts_in(&painter, toast_frame, ach_toasts, settings.language);
            }
        });
        if cancel_shader_wait {
            self.view = None;
            self.shader_wait_started = None;
        }
        if fps_toggled {
            self.settings.save();
        }
        if let Some(view) = &mut self.view {
            let ach_ev = view.take_achievement_events();
            if ach_ev.cheats_used {
                self.achievements.on_casual("cheats");
            }
            if ach_ev.quickloaded {
                self.achievements.on_casual("save_state");
            }
            if ach_ev.stage_skipped {
                self.achievements.on_casual("stage_skip");
            }
            if ach_ev.gems_mask != 0 {
                self.achievements.record_gems(ach_ev.gems_mask);
            }
            if let Some(pw) = ach_ev.powerup_kind {
                self.achievements.record_powerup(pw);
            }
            if ach_ev.skipped_cutscene {
                self.achievements.unlock("skip_cutscene");
            }
            if ach_ev.toggled_classic {
                self.achievements.unlock("classic_toggle");
            }
            if let Some(snap) = ach_ev.save_snapshot {
                self.achievements.sync_save_milestones(&snap, true);
            }
            self.cheats = view.cheats();
            if view.is_paused() {
                self.gamepad.stop_rumble();
            } else if let Some(pulse) = view.take_rumble() {
                self.gamepad.rumble(pulse, &self.settings.controller);
            }
            if let Some((slot, state)) = view.take_saved_sync() {
                if slot < save::SLOT_COUNT {
                    self.achievements.sync_save_milestones(&state, true);
                    self.saves.slots[slot] = Some(state);
                }
            }
            if let Some(qs_meta) = view.take_quicksave_sync() {
                self.saves.quicksave = Some(qs_meta);
            }
            view.sync_quicksave_if_needed(&r.gpu.device, &r.gpu.queue);
        } else {
            self.gamepad.stop_rumble();
        }
        if view_settings_changed {
            self.settings.save();
            let dark = ui::theme::resolve_dark_mode(self.settings.display.theme, self.winit_theme);
            if self.applied_dark_theme != Some(dark) {
                ui::theme::apply_theme(&r.egui, dark);
                r.window.request_redraw();
                self.applied_dark_theme = Some(dark);
            }
            r.gpu.set_vsync(self.settings.display.vsync);
            let want_fullscreen = self.settings.display.fullscreen;
            if r.window.fullscreen().is_some() != want_fullscreen {
                r.window.set_fullscreen(want_fullscreen.then_some(Fullscreen::Borderless(None)));
            }
            r.egui.set_zoom_factor(self.settings.display.ui_scale);
            let prev_rt = r.renderer.as_ref().is_some_and(|ren| ren.ray_tracing().any());
            if let Some(renderer) = r.renderer.as_mut() {
                renderer.set_dlss_mode(self.settings.display.dlss);
                renderer.set_quality(self.settings.display.quality);
                renderer.set_render_scale(self.settings.display.render_scale);
            }
            if let Some(view) = &mut self.view {
                r.ensure_renderer(&self.settings.display);
                let renderer = r.renderer.as_mut().expect("renderer initialized");
                let want_modern = self.settings.display.effective_modern();
                let was_modern = view.scene().map(|s| s.modern() || prev_rt);
                if was_modern == Some(!want_modern) {
                    let size = (r.gpu.config.width, r.gpu.config.height);
                    let camera = view.camera_uniform(size.0 as f32 / size.1.max(1) as f32);
                    let water_input = view.water_input();
                    let overrides = view.post_overrides();
                    if let Some(scene) = view.scene() {
                        renderer.capture_era_snapshot(
                            &r.gpu.device,
                            &r.gpu.queue,
                            size,
                            scene,
                            &camera,
                            &water_input,
                            overrides,
                            want_modern,
                            None,
                        );
                    }
                }
                renderer.set_ray_tracing(self.settings.display.effective_ray_tracing());
                view.sync_display(&r.gpu.device, &r.gpu.queue, renderer, &self.settings.display);
                view.set_background_muted(!self.window_focused && self.settings.audio.mute_in_background);
            } else if let Some(renderer) = r.renderer.as_mut() {
                renderer.set_ray_tracing(self.settings.display.effective_ray_tracing());
            }
            self.menu
                .set_gallery_background_muted(!self.window_focused && self.settings.audio.mute_in_background);
        }
        // Optional deterministic dev transition capture (`--era-transition <0..1>`): once the
        // scene finishes loading, snapshot the opposite era and lock transition progress at `t`.
        if let Some(fixed_t) = self.dev.era_transition {
            if !self.dev.era_transition_armed {
                if let Some(view) = &mut self.view {
                    if view.scene().is_some() {
                        r.ensure_renderer(&self.settings.display);
                        let renderer = r.renderer.as_mut().expect("renderer initialized");
                        let size = (r.gpu.config.width, r.gpu.config.height);
                        let target_modern = self.settings.display.effective_modern();
                        let mut prev_display = self.settings.display.clone();
                        prev_display.classic_graphics = target_modern;
                        if target_modern {
                            prev_display.updated_models = false;
                            prev_display.updated_textures = false;
                            prev_display.modern_water_glass = false;
                            prev_display.modern_foliage_cloth = false;
                            prev_display.modern_vfx = false;
                            prev_display.modern_lighting = false;
                        } else {
                            prev_display.classic_graphics = false;
                            prev_display.updated_models = true;
                            prev_display.updated_textures = true;
                            prev_display.modern_water_glass = true;
                            prev_display.modern_foliage_cloth = true;
                            prev_display.modern_vfx = true;
                        }
                        renderer.set_ray_tracing(prev_display.effective_ray_tracing());
                        view.sync_display(&r.gpu.device, &r.gpu.queue, renderer, &prev_display);
                        let camera = view.camera_uniform(size.0 as f32 / size.1.max(1) as f32);
                        let water_input = view.water_input();
                        let overrides = view.post_overrides();
                        if let Some(scene) = view.scene() {
                            renderer.capture_era_snapshot(
                                &r.gpu.device,
                                &r.gpu.queue,
                                size,
                                scene,
                                &camera,
                                &water_input,
                                overrides,
                                target_modern,
                                Some(fixed_t),
                            );
                        }
                        renderer.set_ray_tracing(self.settings.display.effective_ray_tracing());
                        view.sync_display(&r.gpu.device, &r.gpu.queue, renderer, &self.settings.display);
                        self.dev.era_transition_armed = true;
                    }
                }
            }
        }
        r.egui_input.handle_platform_output(&r.window, output.platform_output);
        let primitives = r.egui.tessellate(output.shapes, output.pixels_per_point);

        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in deltas {
                r.egui_renderer.update_texture(&r.gpu.device, &r.gpu.queue, id, &delta);
            }
        }
        let phys = r.window.inner_size();
        if phys.width == 0 || phys.height == 0 {
            return;
        }
        if let gpu::Frame::Ready(frame) = r.gpu.acquire() {
            let started = *self.dev.started.get_or_insert_with(std::time::Instant::now);
            let dev_shot_due = self
                .dev
                .screenshot
                .as_ref()
                .filter(|_| started.elapsed().as_secs_f64() >= self.dev.wait.unwrap_or(2.0))
                .cloned();
            let photo_capture = self.view.as_mut().and_then(|v| v.take_photo_capture());
            let surface_can_copy = frame.texture.usage().contains(wgpu::TextureUsages::COPY_SRC);
            let need_offscreen_dev = !surface_can_copy && dev_shot_due.is_some();

            let target = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = r.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [r.gpu.config.width, r.gpu.config.height],
                pixels_per_point: output.pixels_per_point,
            };
            let extra = r.egui_renderer.update_buffers(&r.gpu.device, &r.gpu.queue, &mut encoder, &primitives, &screen);
            let size = (r.gpu.config.width, r.gpu.config.height);
            let water_input = if waiting_for_shaders {
                render::water::WaterInput::default()
            } else {
                self.view.as_mut().map(|v| v.water_input()).unwrap_or_default()
            };
            let scene = if waiting_for_shaders {
                None
            } else {
                self.view.as_ref().and_then(|v| Some((v, v.scene()?)))
            };
            let mut render_cmds = Vec::new();
            if let Some((view, scene)) = scene {
                let camera = view.camera_uniform(size.0 as f32 / size.1.max(1) as f32);
                let overrides = view.post_overrides();
                let renderer = r.renderer.as_mut().expect("renderer initialized for active 3D scene");
                render_cmds = renderer.draw(&r.gpu.device, &r.gpu.queue, &mut encoder, &target, size, scene, &camera, &water_input, overrides);
            }
            // Capture Photo Mode screenshots BEFORE drawing the `egui` overlay so PNGs
            // are ALWAYS 100% UI-free (whether triggered via `Save PNG (F12)`, `F12`,
            // `Enter`, `PrintScreen`, or gamepad, with HUD shown or hidden via `H`).
            let photo_clean_tex = if photo_capture.is_some() {
                if surface_can_copy {
                    let extent = frame.texture.size();
                    let tex = r.gpu.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("photo clean capture"),
                        size: extent,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: frame.texture.format(),
                        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                        view_formats: &[],
                    });
                    encoder.copy_texture_to_texture(
                        frame.texture.as_image_copy(),
                        tex.as_image_copy(),
                        extent,
                    );
                    Some(tex)
                } else {
                    let tex = r.gpu.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("photo offscreen clean capture"),
                        size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: r.gpu.config.format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                        view_formats: &[],
                    });
                    let off_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                    if let Some((view, scene)) = scene {
                        let camera = view.camera_uniform(size.0 as f32 / size.1.max(1) as f32);
                        let overrides = view.post_overrides();
                        let renderer = r.renderer.as_mut().expect("renderer initialized for active 3D scene");
                        let extra_cap = renderer.draw(&r.gpu.device, &r.gpu.queue, &mut encoder, &off_view, size, scene, &camera, &water_input, overrides);
                        render_cmds.extend(extra_cap);
                    }
                    Some(tex)
                }
            } else {
                None
            };
            // the UI goes over the level, when one was drawn
            let dark_ui = self.applied_dark_theme.unwrap_or_else(ui::theme::is_dark);
            let clear = ui::theme::clear_color(dark_ui, r.gpu.config.format.is_srgb());
            let load = if scene.is_some() { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(clear) };
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                let mut pass = pass.forget_lifetime();
                r.egui_renderer.render(&mut pass, &primitives, &screen);
            }
            // When the swapchain does not support `COPY_SRC` (some DX12/Wayland/Metal configs),
            // render an identical offscreen `COPY_SRC` copy for CLI `--screenshot` captures.
            let offscreen_dev_tex = if need_offscreen_dev {
                let tex = r.gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("offscreen dev capture"),
                    size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: r.gpu.config.format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let off_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                if let Some((view, scene)) = scene {
                    let camera = view.camera_uniform(size.0 as f32 / size.1.max(1) as f32);
                    let overrides = view.post_overrides();
                    let renderer = r.renderer.as_mut().expect("renderer initialized for active 3D scene");
                    let extra_cap = renderer.draw(&r.gpu.device, &r.gpu.queue, &mut encoder, &off_view, size, scene, &camera, &water_input, overrides);
                    render_cmds.extend(extra_cap);
                }
                {
                    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ui capture"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &off_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    let mut pass = pass.forget_lifetime();
                    r.egui_renderer.render(&mut pass, &primitives, &screen);
                }
                Some(tex)
            } else {
                None
            };
            r.gpu.queue.submit(extra.into_iter().chain(render_cmds).chain([encoder.finish()]));
            if let Some(path) = photo_capture {
                let photo_src = photo_clean_tex.as_ref().unwrap_or(&frame.texture);
                match capture::save_png(&r.gpu.device, &r.gpu.queue, photo_src, &path) {
                    Ok(()) => {
                        let msg = format!("Saved {}", path.display());
                        log::info!("{msg}");
                        self.achievements.unlock("photo_snap");
                        if let Some(v) = &mut self.view {
                            v.note_photo_saved(msg);
                        }
                    }
                    Err(e) => {
                        log::error!("photo screenshot: {e}");
                        if let Some(v) = &mut self.view {
                            v.note_photo_saved(format!("Save failed: {e}"));
                        }
                    }
                }
            }
            if let Some(path) = dev_shot_due.as_ref() {
                let dev_src = offscreen_dev_tex.as_ref().unwrap_or(&frame.texture);
                match capture::save_bmp(&r.gpu.device, &r.gpu.queue, dev_src, path) {
                    Ok(()) => log::info!("screenshot saved to {}", path.display()),
                    Err(e) => log::error!("screenshot: {e}"),
                }
                event_loop.exit();
            }
            r.window.pre_present_notify();
            r.gpu.queue.present(frame);
            r.frames_presented = r.frames_presented.saturating_add(1);
        }
        for id in output.textures_delta.free.drain() {
            r.egui_renderer.free_texture(&id);
        }
        let era_active = r.renderer.as_ref().is_some_and(|ren| ren.era_transition_active());
        let repaint = output.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay);
        if waiting_for_shaders {
            // Paint Frame 1 immediately so background renderer-init starts without delay, then
            // refresh smoothly at ~60 Hz for silky glowing Lums while shaders compile.
            if r.frames_presented <= 1 {
                r.window.request_redraw();
            } else {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::wait_duration(
                    std::time::Duration::from_millis(16),
                ));
            }
        } else if bg_shader_snap.is_some() {
            // Keep the tiny Main Menu shader-progress pill fresh without hogging CPU/GPU.
            event_loop.set_control_flow(winit::event_loop::ControlFlow::wait_duration(
                std::time::Duration::from_millis(60),
            ));
        } else if repaint.is_some_and(|d| d.is_zero()) || self.dev.screenshot.is_some() || era_active {
            r.window.request_redraw();
        } else if let Some(d) = repaint.filter(|d| *d < std::time::Duration::from_secs(10)) {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::wait_duration(d));
        }

        match view_action {
            Some(viewer::ViewAction::Close { save: latest_save }) => {
                if let Some((slot, s)) = latest_save {
                    self.achievements.sync_save_milestones(&s, true);
                    self.saves.save_slot(slot, s);
                }
                self.saves.refresh_quicksave();
                if let Some(r) = &mut self.running {
                    if let Some(renderer) = r.renderer.as_mut() {
                        renderer.cancel_era_transition();
                        renderer.reset_dlss();
                    }
                }
                self.view = None;
            }
            Some(viewer::ViewAction::LoadQuicksave) => {
                if let Some(r) = &mut self.running {
                    if let Some(renderer) = r.renderer.as_mut() {
                        renderer.cancel_era_transition();
                        renderer.reset_dlss();
                    }
                }
                if let (Ok(d), Some(qs)) = (&self.data, save::load_quicksave()) {
                    self.achievements.on_casual("save_state");
                    if let Some(slot) = qs.meta.slot {
                        if slot < save::SLOT_COUNT {
                            self.saves.select_slot(slot);
                        }
                    }
                    let build_gi = self.settings.display.effective_ray_tracing().any();
                    let mut next = viewer::LevelView::open_quicksave(qs, d, assets.clone(), self.settings.language, build_gi);
                    next.set_cheats(self.cheats);
                    self.view = Some(next);
                }
            }
            Some(viewer::ViewAction::ChangeLevel { name, play, save: next_save, session }) => {
                if let viewer::PlaySession::Campaign { slot, .. } = session {
                    self.achievements.sync_save_milestones(&next_save, true);
                    self.saves.save_slot(slot, next_save.clone());
                    self.saves.record_stage_checkpoint(slot, &next_save);
                }
                if let Some(r) = &mut self.running {
                    if let Some(renderer) = r.renderer.as_mut() {
                        renderer.cancel_era_transition();
                        renderer.reset_dlss();
                    }
                }
                if let Ok(d) = &self.data {
                    let build_gi = self.settings.display.effective_ray_tracing().any();
                    let mut next = viewer::LevelView::open_session(&name, d, assets.clone(), next_save, session, self.settings.language, build_gi);
                    next.set_cheats(self.cheats);
                    if play {
                        next.request_play(false);
                    }
                    self.view = Some(next);
                }
            }
            None => {}
        }
        let lock = self.view.as_ref().is_some_and(|v| v.wants_mouse_lock());
        if lock != self.mouse_locked {
            if let Some(r) = &self.running {
                let grabbed = if lock {
                    r.window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| r.window.set_cursor_grab(CursorGrabMode::Confined))
                } else {
                    r.window.set_cursor_grab(CursorGrabMode::None)
                };
                if let Err(e) = grabbed {
                    log::warn!("cursor capture: {e}");
                }
                r.window.set_cursor_visible(!lock);
            }
            self.mouse_locked = lock;
        }
        for action in actions {
            match action {
                ui::Action::Quit => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    event_loop.exit();
                }
                ui::Action::OpenDevTestMap => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let Ok(d) = &self.data {
                        self.achievements.on_casual("sandbox");
                        let sandbox_save = self.saves.active().cloned().unwrap_or_default();
                        let build_gi = self.settings.display.effective_ray_tracing().any();
                        let mut v = viewer::LevelView::open_session(
                            render::dev_playground::DEV_PLAYGROUND_LEVEL,
                            d,
                            assets.clone(),
                            sandbox_save,
                            viewer::PlaySession::Sandbox,
                            self.settings.language,
                            build_gi,
                        );
                        v.set_cheats(self.cheats);
                        self.view = Some(v);
                    }
                }
                ui::Action::ViewLevel(name) => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let Ok(d) = &self.data {
                        self.achievements.on_casual("sandbox");
                        let sandbox_save = self.saves.active().cloned().unwrap_or_default();
                        let build_gi = self.settings.display.effective_ray_tracing().any();
                        let mut v = viewer::LevelView::open_session(
                            &name,
                            d,
                            assets.clone(),
                            sandbox_save,
                            viewer::PlaySession::Sandbox,
                            self.settings.language,
                            build_gi,
                        );
                        v.set_cheats(self.cheats);
                        self.view = Some(v);
                    }
                }
                ui::Action::SelectSlot(slot) => {
                    self.saves.select_slot(slot);
                }
                ui::Action::DeleteSlot(slot) => {
                    self.saves.delete_slot(slot);
                }
                ui::Action::NewCampaign { slot } => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let Ok(d) = &self.data {
                        let fresh = self.saves.start_new_campaign(slot);
                        let start = if d.levels.iter().any(|l| l.eq_ignore_ascii_case(r3_sim::campaign::CAMPAIGN_START_LEVEL)) {
                            r3_sim::campaign::CAMPAIGN_START_LEVEL
                        } else {
                            d.levels.first().map(String::as_str).unwrap_or("wood_11")
                        };
                        let build_gi = self.settings.display.effective_ray_tracing().any();
                        let mut v = viewer::LevelView::open_session(
                            start,
                            d,
                            assets.clone(),
                            fresh,
                            viewer::PlaySession::Campaign { slot, revisit_env: 0 },
                            self.settings.language,
                            build_gi,
                        );
                        v.set_cheats(self.cheats);
                        v.request_play(false);
                        self.view = Some(v);
                    }
                }
                ui::Action::LoadQuicksave => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let (Ok(d), Some(qs)) = (&self.data, save::load_quicksave()) {
                        self.achievements.on_casual("save_state");
                        if let Some(slot) = qs.meta.slot {
                            if slot < save::SLOT_COUNT {
                                self.saves.select_slot(slot);
                            }
                        }
                        let build_gi = self.settings.display.effective_ray_tracing().any();
                        let mut v = viewer::LevelView::open_quicksave(qs, d, assets.clone(), self.settings.language, build_gi);
                        v.set_cheats(self.cheats);
                        self.view = Some(v);
                    }
                }
                ui::Action::ContinueCampaign { slot } => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let Ok(d) = &self.data {
                        self.saves.select_slot(slot);
                        let state = self
                            .saves
                            .slot(slot)
                            .cloned()
                            .unwrap_or_else(|| self.saves.start_new_campaign(slot));
                        if self.saves.checkpoints(slot).is_empty() {
                            self.saves.record_stage_checkpoint(slot, &state);
                        }
                        self.achievements.on_save_loaded(&state);
                        let cont = state.continue_level();
                        let target = d
                            .levels
                            .iter()
                            .find(|l| l.eq_ignore_ascii_case(&cont))
                            .cloned()
                            .unwrap_or_else(|| r3_sim::campaign::CAMPAIGN_START_LEVEL.to_owned());
                        let build_gi = self.settings.display.effective_ray_tracing().any();
                        let mut v = viewer::LevelView::open_session(
                            &target,
                            d,
                            assets.clone(),
                            state,
                            viewer::PlaySession::Campaign { slot, revisit_env: 0 },
                            self.settings.language,
                            build_gi,
                        );
                        v.set_cheats(self.cheats);
                        v.request_play(false);
                        self.view = Some(v);
                    }
                }
                ui::Action::PlayCampaignStage { slot, level, revisit } => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let Ok(d) = &self.data {
                        self.saves.select_slot(slot);
                        if let Some(real) = d.levels.iter().find(|l| l.eq_ignore_ascii_case(&level)).cloned() {
                            let state = self
                                .saves
                                .slot(slot)
                                .cloned()
                                .unwrap_or_else(|| self.saves.start_new_campaign(slot));
                            if self.saves.checkpoints(slot).is_empty() {
                                self.saves.record_stage_checkpoint(slot, &state);
                            }
                            self.achievements.on_save_loaded(&state);
                            let revisit_env = if revisit {
                                r3_sim::campaign::find_stage(&real).map_or(0, |(_, w, _)| i32::from(w.env))
                            } else {
                                0
                            };
                            let build_gi = self.settings.display.effective_ray_tracing().any();
                            let mut v = viewer::LevelView::open_session(
                                &real,
                                d,
                                assets.clone(),
                                state,
                                viewer::PlaySession::Campaign { slot, revisit_env },
                                self.settings.language,
                                build_gi,
                            );
                            v.set_cheats(self.cheats);
                            v.request_play(false);
                            self.view = Some(v);
                        }
                    }
                }
                ui::Action::RestoreCheckpoint { slot, index } => {
                    self.menu.stop_gallery_playback();
                    self.menu_video = None;
                    if let Some(r) = &mut self.running {
                        if let Some(renderer) = r.renderer.as_mut() {
                            renderer.cancel_era_transition();
                            renderer.reset_dlss();
                        }
                    }
                    if let (Ok(d), Some(restored)) = (&self.data, self.saves.load_checkpoint(slot, index)) {
                        self.saves.select_slot(slot);
                        self.saves.save_slot(slot, restored.clone());
                        self.achievements.on_save_loaded(&restored);
                        let cont = restored.continue_level();
                        let target = d
                            .levels
                            .iter()
                            .find(|l| l.eq_ignore_ascii_case(&cont))
                            .cloned()
                            .unwrap_or_else(|| r3_sim::campaign::CAMPAIGN_START_LEVEL.to_owned());
                        let build_gi = self.settings.display.effective_ray_tracing().any();
                        let mut v = viewer::LevelView::open_session(
                            &target,
                            d,
                            assets.clone(),
                            restored,
                            viewer::PlaySession::Campaign { slot, revisit_env: 0 },
                            self.settings.language,
                            build_gi,
                        );
                        v.set_cheats(self.cheats);
                        v.request_play(false);
                        self.view = Some(v);
                    }
                }
                ui::Action::PlayCutscene { path, title } => {
                    self.menu.stop_gallery_playback();
                    let lang_idx = match self.settings.language {
                        settings::Language::English => 0,
                        settings::Language::French => 1,
                        settings::Language::Spanish => 2,
                        settings::Language::Italian => 3,
                        settings::Language::German => 4,
                    };
                    let vol = if self.settings.audio.muted {
                        0.0
                    } else {
                        self.settings.audio.master
                    };
                    if let Some(player) = video::VideoPlayer::open_file(&path, &title, lang_idx, vol) {
                        let now = std::time::Instant::now();
                        self.menu_video = Some(MenuVideo {
                            player,
                            title,
                            started: now,
                            hint_until: now + std::time::Duration::from_secs(4),
                        });
                    }
                }
                ui::Action::SettingsChanged => {
                    self.settings.save();
                    self.apply_display();
                    let bg_mute = !self.window_focused && self.settings.audio.mute_in_background;
                    self.menu.set_gallery_background_muted(bg_mute);
                    if let Some(v) = &mut self.view {
                        v.set_background_muted(bg_mute);
                    }
                }
                ui::Action::ReloadData => {
                    self.settings.save();
                    self.data = open_data(&self.settings);
                    self.assets = assets::AssetHub::new(self.settings.rework());
                    self.fonts_installed = None;
                    self.view = None;
                    self.menu.data_changed();
                }
                ui::Action::RestartAfterUpdate(exe_path) => {
                    if let Some((slot, state)) = self.view.as_mut().and_then(|v| v.flush_campaign_save()) {
                        self.saves.save_slot(slot, state);
                    }
                    self.settings.save();
                    match updater::relaunch_updated(&exe_path) {
                        Ok(()) => event_loop.exit(),
                        Err(e) => {
                            log::error!("update relaunch failed: {e}");
                            self.menu.note_relaunch_failed(e);
                        }
                    }
                }
            }
        }
    }
}

fn open_data(settings: &Settings) -> Result<GameData, String> {
    match &settings.game_dir {
        Some(dir) => GameData::open(dir),
        None => Err("No installed copy of Rayman 3 was detected automatically.".into()),
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        // Fit initial window cleanly inside the primary display's logical work area so
        // 1080p@150% laptops, 13" MacBooks, 1366×768 screens, and Steam Deck never overflow.
        let (init_w, init_h) = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next())
            .map(|m| {
                let sf = m.scale_factor().max(1.0);
                let sz = m.size();
                let lw = (sz.width as f64 / sf) * 0.88;
                let lh = (sz.height as f64 / sf) * 0.84;
                (lw.clamp(800.0, 1600.0), lh.clamp(480.0, 900.0))
            })
            .unwrap_or((1280.0, 720.0));
        let mut attrs = Window::default_attributes()
            .with_title("Remaster Havoc")
            .with_inner_size(winit::dpi::LogicalSize::new(init_w, init_h))
            .with_min_inner_size(winit::dpi::LogicalSize::new(800.0, 480.0));
        // Bind Wayland `app_id` and X11 `WM_CLASS` to `"remaster-havoc"` so Linux
        // taskbars/docks always match `remaster-havoc.desktop` and show our icon.
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            use winit::platform::x11::WindowAttributesExtX11;
            attrs = WindowAttributesExtWayland::with_name(attrs, "remaster-havoc", "");
            attrs = WindowAttributesExtX11::with_name(attrs, "remaster-havoc", "remaster-havoc");
        }
        if let Some(icon) = load_window_icon() {
            attrs = attrs.with_window_icon(Some(icon));
        }
        if self.settings.display.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                logging::show_fatal_error("Remaster Havoc — Window Error", &format!("Could not open a window:\n{e}"));
                event_loop.exit();
                return;
            }
        };
        let gpu = match gpu::Gpu::new(window.clone(), self.settings.display.vsync) {
            Ok(g) => g,
            Err(e) => {
                logging::show_fatal_error(
                    "Remaster Havoc — Graphics Error",
                    &format!("Could not initialize a Vulkan / DirectX 12 / Metal GPU device:\n{e}"),
                );
                event_loop.exit();
                return;
            }
        };
        let egui = egui::Context::default();
        self.winit_theme = window.theme();
        let dark_ui = ui::theme::resolve_dark_mode(self.settings.display.theme, self.winit_theme);
        ui::theme::apply_theme(&egui, dark_ui);
        self.applied_dark_theme = Some(dark_ui);
        log::info!(
            "UI theme: {} (setting={:?}, os={:?})",
            if dark_ui { "dark" } else { "light" },
            self.settings.display.theme,
            self.winit_theme
        );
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
        self.running = Some(Running {
            renderer: None,
            renderer_init: None,
            renderer_progress: None,
            egui_renderer,
            egui_input,
            egui,
            gpu,
            window,
            frames_presented: 0,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(r) = &mut self.running else { return };
        let response = r.egui_input.on_window_event(&r.window, &event);
        match event {
            WindowEvent::CloseRequested => {
                self.menu.stop_gallery_playback();
                self.menu_video = None;
                if let Some(v) = self.view.as_mut() {
                    v.flush_recording();
                }
                if let Some((slot, state)) = self.view.as_mut().and_then(|v| v.flush_campaign_save()) {
                    self.saves.save_slot(slot, state);
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                r.gpu.resize(size.width, size.height);
                r.window.request_redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                self.winit_theme = Some(theme);
                let dark = ui::theme::resolve_dark_mode(self.settings.display.theme, self.winit_theme);
                if self.applied_dark_theme != Some(dark) {
                    ui::theme::apply_theme(&r.egui, dark);
                    r.window.request_redraw();
                    self.applied_dark_theme = Some(dark);
                }
            }
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                if !focused {
                    // Release cursor lock cleanly on Alt+Tab so refocus re-acquires it reliably across OSes.
                    if self.mouse_locked {
                        let _ = r.window.set_cursor_grab(CursorGrabMode::None);
                        r.window.set_cursor_visible(true);
                        self.mouse_locked = false;
                    }
                    if self.settings.display.pause_on_focus_loss {
                        if let Some(view) = &mut self.view {
                            view.pause_on_focus_loss();
                        }
                    }
                    if self.settings.audio.mute_in_background {
                        if let Some(view) = &mut self.view {
                            view.set_background_muted(true);
                        }
                        self.menu.set_gallery_background_muted(true);
                    }
                } else {
                    if let Some(view) = &mut self.view {
                        view.set_background_muted(false);
                    }
                    self.menu.set_gallery_background_muted(false);
                }
                r.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event: key_ev, .. } => {
                if key_ev.state == winit::event::ElementState::Pressed && !key_ev.repeat {
                    if let Some(view) = &mut self.view {
                        if view.is_ready_for_screenshot() {
                            use winit::keyboard::{KeyCode, NamedKey, PhysicalKey};
                            let is_shot_key = matches!(
                                key_ev.physical_key,
                                PhysicalKey::Code(KeyCode::F12 | KeyCode::PrintScreen)
                            ) || matches!(
                                key_ev.logical_key,
                                winit::keyboard::Key::Named(NamedKey::F12 | NamedKey::PrintScreen)
                            ) || (view.is_photo_hud_hidden()
                                && matches!(
                                    key_ev.physical_key,
                                    PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter)
                                ));
                            if is_shot_key {
                                view.request_screenshot_from_key();
                                r.window.request_redraw();
                            }
                        }
                    }
                }
                if response.repaint {
                    r.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {
                if response.repaint {
                    r.window.request_redraw();
                }
            }
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        // raw mouse motion, for the camera while playing
        if let (DeviceEvent::MouseMotion { delta }, true) = (event, self.mouse_locked) {
            if let Some(view) = &mut self.view {
                view.mouse_motion(delta.0 as f32, delta.1 as f32, self.settings.mouse);
            }
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.achievements.shutdown();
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
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    launcher::init_from_args(&raw_args);
    logging::init();
    if !launcher::is_managed() {
        updater::cleanup_previous_binary();
    }
    // Headless CLI utility: `--export-meshes <level|all>` exports deduplicated
    // CPA character/prop & static meshes as `.obj` into `rework/meshes/exported/`
    // for automated batch remeshing (`tools/batch_rework_meshes.py`) and exits.
    if let Some(pos) = raw_args.iter().position(|a| a == "--export-meshes") {
        let target = raw_args.get(pos + 1).map(String::as_str).unwrap_or("all");
        let cli_game_dir = launcher::extract_path_arg(&raw_args, &["--game-dir", "--game"]);
        let guessed_game_dir = if cli_game_dir.is_none() {
            r3_data::install::guess()
        } else {
            None
        };
        let hint = cli_game_dir.clone().or_else(|| guessed_game_dir.clone());
        let mut settings = Settings::load_with_game_dir_hint(hint.as_deref());
        if let Some(p) = cli_game_dir {
            settings.game_dir = Some(p);
        }
        if settings.game_dir.is_none() {
            settings.game_dir = guessed_game_dir.or_else(r3_data::install::guess);
        }
        let data = match open_data(&settings) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("export-meshes failed: {e}");
                std::process::exit(1);
            }
        };
        let rework = settings.rework();
        match rework_mesh::export_level_meshes(&data, &rework, target) {
            Ok(rep) => {
                println!(
                    "exported meshes ({target}): {} level(s), {} written, {} kept, {} failed -> {}",
                    rep.levels,
                    rep.written,
                    rep.kept,
                    rep.failed.len(),
                    rework.meshes_dir().join("exported").display()
                );
                for err in &rep.failed {
                    eprintln!("  warning: {err}");
                }
                return;
            }
            Err(e) => {
                eprintln!("export-meshes failed: {e}");
                std::process::exit(1);
            }
        }
    }
    // Headless QC suite: `--qc [all|lvl1,lvl2]`, `--qc-sim [...]`, `--qc-gpu [...]`.
    if let Some((qc_pos, qc_mode)) = raw_args.iter().enumerate().find_map(|(i, a)| match a.as_str() {
        "--qc" => Some((i, (true, true))),
        "--qc-sim" => Some((i, (true, false))),
        "--qc-gpu" => Some((i, (false, true))),
        _ => None,
    }) {
        let mut opts = qc::QcOptions::default();
        opts.run_sim = qc_mode.0;
        opts.run_gpu = qc_mode.1;
        if let Some(spec) = raw_args.get(qc_pos + 1).filter(|s| !s.starts_with('-')) {
            opts.levels_spec = spec.clone();
        }
        if let Some(dir) = raw_args.iter().position(|a| a == "--qc-out").and_then(|i| raw_args.get(i + 1)) {
            opts.out_dir = std::path::PathBuf::from(dir);
        }
        if let Some(ticks) = raw_args
            .iter()
            .position(|a| a == "--qc-ticks")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| s.parse().ok())
        {
            opts.sim_ticks = ticks;
        }
        if let Some(frames) = raw_args
            .iter()
            .position(|a| a == "--qc-frames")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| s.parse().ok())
        {
            opts.gpu_frames = frames;
        }
        if let Some(size) = raw_args
            .iter()
            .position(|a| a == "--size")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        {
            opts.size = size;
        }
        opts.capture_classic = raw_args.iter().any(|a| a == "--qc-classic");
        if let Some(dlss) = raw_args
            .iter()
            .position(|a| a == "--dlss")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| settings::DlssMode::from_cli(s))
        {
            opts.dlss_mode = dlss;
        }
        if let Some(rdir) = raw_args.iter().position(|a| a == "--qc-replays").and_then(|i| raw_args.get(i + 1)) {
            opts.replays_dir = Some(std::path::PathBuf::from(rdir));
        }

        let cli_game_dir = launcher::extract_path_arg(&raw_args, &["--game-dir", "--game"]);
        let guessed_game_dir = if cli_game_dir.is_none() { r3_data::install::guess() } else { None };
        let hint = cli_game_dir.clone().or_else(|| guessed_game_dir.clone());
        let mut settings = Settings::load_with_game_dir_hint(hint.as_deref());
        if let Some(p) = cli_game_dir {
            settings.game_dir = Some(p);
        }
        if settings.game_dir.is_none() {
            settings.game_dir = guessed_game_dir.or_else(r3_data::install::guess);
        }
        let data = match open_data(&settings) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("qc failed: {e}");
                std::process::exit(1);
            }
        };
        match qc::run(&settings, &data, &opts) {
            Ok(report) => {
                if report.summary.failed > 0 || report.summary.replays_failed > 0 {
                    std::process::exit(2);
                }
                return;
            }
            Err(e) => {
                eprintln!("qc failed: {e}");
                std::process::exit(1);
            }
        }
    }
    // Headless deterministic gameplay replay runner: `--replay <file_or_dir>`.
    if let Some(pos) = raw_args.iter().position(|a| a == "--replay") {
        let target = raw_args
            .get(pos + 1)
            .filter(|s| !s.starts_with('-'))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("qc/replays"));
        let cli_game_dir = launcher::extract_path_arg(&raw_args, &["--game-dir", "--game"]);
        let guessed_game_dir = if cli_game_dir.is_none() { r3_data::install::guess() } else { None };
        let hint = cli_game_dir.clone().or_else(|| guessed_game_dir.clone());
        let mut settings = Settings::load_with_game_dir_hint(hint.as_deref());
        if let Some(p) = cli_game_dir {
            settings.game_dir = Some(p);
        }
        if settings.game_dir.is_none() {
            settings.game_dir = guessed_game_dir.or_else(r3_data::install::guess);
        }
        let data = match open_data(&settings) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("replay failed: {e}");
                std::process::exit(1);
            }
        };
        match replay::run_replay_path(&data, &target) {
            Ok(reports) => {
                let mut any_failed = false;
                for r in &reports {
                    let tag = if r.passed { "PASS" } else { "FAIL" };
                    println!(
                        "[replay] {:4} | {:12} | {} ({} frames, {:.1} ms, {}/{} assertions)",
                        tag,
                        r.level,
                        r.clip_path,
                        r.frames_run,
                        r.elapsed_ms,
                        r.assertions_passed,
                        r.assertions_passed + r.assertions_failed,
                    );
                    for f in &r.failures {
                        eprintln!("  FAIL: {f}");
                    }
                    for n in &r.notes {
                        println!("  note: {n}");
                    }
                    if !r.passed {
                        any_failed = true;
                    }
                }
                if any_failed {
                    std::process::exit(1);
                }
                return;
            }
            Err(e) => {
                eprintln!("replay failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(pos) = raw_args.iter().position(|a| a == "--bench") {
        let frames: usize = raw_args.get(pos + 1).and_then(|s| s.parse().ok()).unwrap_or(100);
        let level_name = raw_args
            .iter()
            .position(|a| a == "--view")
            .and_then(|i| raw_args.get(i + 1))
            .map(String::as_str)
            .unwrap_or("moor_60");
        let cam_override = raw_args
            .iter()
            .position(|a| a == "--camera")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| parse_camera(s));
        let size = raw_args
            .iter()
            .position(|a| a == "--size")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
            .unwrap_or((1920, 1080));
        let modern = !raw_args.iter().any(|a| a == "--classic");
        let updated_models = !raw_args.iter().any(|a| a == "--no-updated-models");
        let dlss_mode = raw_args
            .iter()
            .position(|a| a == "--dlss")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| settings::DlssMode::from_cli(s))
            .unwrap_or(settings::DlssMode::Off);
        let screenshot_path = raw_args
            .iter()
            .position(|a| a == "--screenshot")
            .and_then(|i| raw_args.get(i + 1))
            .map(std::path::PathBuf::from);
        let era_transition = raw_args
            .iter()
            .position(|a| a == "--era-transition")
            .and_then(|i| raw_args.get(i + 1))
            .and_then(|s| s.parse::<f32>().ok())
            .map(|t| t.clamp(0.0, 1.0));
        let cli_game_dir = launcher::extract_path_arg(&raw_args, &["--game-dir", "--game"]);
        let guessed_game_dir = if cli_game_dir.is_none() {
            r3_data::install::guess()
        } else {
            None
        };
        let hint = cli_game_dir.clone().or_else(|| guessed_game_dir.clone());
        let mut settings = Settings::load_with_game_dir_hint(hint.as_deref());
        if let Some(p) = cli_game_dir {
            settings.game_dir = Some(p);
        }
        if settings.game_dir.is_none() {
            settings.game_dir = guessed_game_dir.or_else(r3_data::install::guess);
        }
        let data = match open_data(&settings) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("bench failed: {e}");
                std::process::exit(1);
            }
        };
        if let Err(e) = bench::run(
            &settings,
            &data,
            level_name,
            cam_override,
            size,
            frames,
            modern,
            updated_models,
            dlss_mode,
            screenshot_path.as_deref(),
            era_transition,
        ) {
            eprintln!("bench failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if !raw_args.iter().any(|a| a == "--screenshot") {
        logging::enable_error_dialogs();
    }
    let event_loop = match EventLoop::new() {
        Ok(l) => l,
        Err(e) => {
            logging::show_fatal_error("Remaster Havoc — Startup Error", &format!("Could not create window event loop:\n{e}"));
            std::process::exit(1);
        }
    };
    let mut app = App::new();
    if let Err(e) = event_loop.run_app(&mut app) {
        logging::show_fatal_error("Remaster Havoc — Runtime Error", &format!("{e}"));
        std::process::exit(1);
    }
}

/// Decodes the embedded 256×256 RGBA PNG app icon for native window & taskbar display.
fn load_window_icon() -> Option<winit::window::Icon> {
    const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        _ => return None,
    };
    winit::window::Icon::from_rgba(rgba, info.width, info.height).ok()
}
