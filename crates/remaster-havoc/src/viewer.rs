//! The level viewer: a level's geometry with a free camera. It is the first
//! part of the debug tools (level select, free camera; teleport, noclip and
//! the rest follow as the engine grows).
//!
//! Loading runs on a worker thread: reading the level, building its geometry
//! and decoding its textures. Only the upload happens on the main thread.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::Key;
use egui_wgpu::wgpu;
use glam::Vec3;
use r3_data::cnt::CntArchive;
use r3_data::level::geometry::{Material, StaticGeometry};
use r3_data::level::ai::Ai;
use r3_data::level::character::Characters;
use r3_data::sound::{AudioArchives, SoundBank};
use r3_sim::collide::CollisionWorld;
use r3_sim::{MenuRequest, SaveState, VideoRequest, World};
use r3_data::level::sector::Sector;
use r3_data::level::Level;

use crate::assets::Assets;
use crate::audio::{AudioEngine, AudioEnvironment};
use crate::climate::Climates;
use crate::data::GameData;
use crate::gamepad::{ControllerKind, GamepadFrame, RumblePulse};
use crate::i18n::{self, t};
use crate::modern::ModernMaterials;
use crate::render::water::WaterInput;
use crate::render::lighting::Lighting;
use crate::render::lights::LevelLights;
use crate::render::wind::{self, Wind, WindUniform};
use crate::settings::{
    AudioSettings, BindAction, BindKey, Display, DlssMode, FpsCap, GraphicsQuality, HudSafeZone,
    KeyBindings, Language, LightShadows, MouseSettings, PromptStyle, Settings, ThemeMode,
};
use crate::play::{Keys, Play};
use crate::water_activity::WaterActivity;
use crate::render::characters::CharacterSceneData;
use crate::render::environment::Environment;
use crate::render::level::TextureLookup;
use crate::render::post::PostOverrides;
use crate::render::{
    CameraUniform, FlyCamera, LevelLoadProgress, LevelLoadStage, LevelScene, LevelSceneData,
    Renderer,
};
use crate::ui::theme::*;

/// Whether this level view belongs to a persistent campaign save slot or is
/// a sandboxed free-play / level-browser session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaySession {
    /// Level Browser / `--view` sandbox — never modifies any campaign save slot.
    Sandbox,
    /// Persistent campaign save slot (`0..crate::save::SLOT_COUNT`).
    /// When `revisit_env > 0`, Rayman 3's native world-revisit mode
    /// (`PS2_MagicBox(6002)`) is active.
    Campaign { slot: usize, revisit_env: i32 },
}

impl PlaySession {
    pub fn campaign_slot(self) -> Option<usize> {
        match self {
            PlaySession::Campaign { slot, .. } => Some(slot),
            PlaySession::Sandbox => None,
        }
    }

    pub fn revisit_env(self) -> i32 {
        match self {
            PlaySession::Campaign { revisit_env, .. } => revisit_env,
            PlaySession::Sandbox => 0,
        }
    }
}

/// What the viewer asks the application to do.
pub enum ViewAction {
    /// Back to the menu, carrying the latest campaign save state if this was a campaign session.
    Close { save: Option<(usize, SaveState)> },
    /// Seamless level transition requested by `ChangeMap` or Restart Stage.
    ChangeLevel { name: String, play: bool, save: SaveState, session: PlaySession },
    /// Load the latest full-state quicksave from disk (used when pressing `F9` in another level).
    LoadQuicksave,
}

struct Loaded {
    data: LevelSceneData,
    hud_images: HashMap<r3_data::level::memory::Ptr, crate::hud::HudSpriteImage>,
    camera: FlyCamera,
    sound: Option<(SoundBank, AudioArchives)>,
    took: Duration,
}

enum State {
    Loading(Receiver<Result<Loaded, String>>),
    Ready(Box<LevelScene>),
    Failed(String),
}

/// Achievement-relevant gameplay signals drained each frame by `App::redraw`.
#[derive(Debug, Default)]
pub struct AchievementEvents {
    pub gems_mask: u8,
    pub powerup_kind: Option<u8>,
    pub skipped_cutscene: bool,
    pub toggled_classic: bool,
    pub cheats_used: bool,
    pub quickloaded: bool,
    pub stage_skipped: bool,
    pub save_snapshot: Option<SaveState>,
}

/// Interactive Photo Mode (`F2`): freezes gameplay, unlocks free camera,
/// exposes FOV / Bokeh DoF / custom Sun Angle sliders, HUD toggle (`H`), and clean PNG capture (`F12`).
struct PhotoMode {
    active: bool,
    frozen: bool,
    hide_hud: bool,
    fov_deg: f32,
    dof_enabled: bool,
    /// `0.0` = auto-focus screen center; `> 0` = manual focus distance in game units.
    dof_focus: f32,
    dof_aperture: f32,
    sun_override: bool,
    sun_azimuth_deg: f32,
    sun_elevation_deg: f32,
    saved_camera: Option<FlyCamera>,
    frozen_time: f32,
    pending_capture: Option<PathBuf>,
    saved_toast: Option<(String, Instant)>,
    shutter_flash: Option<Instant>,
    /// CLI option `--photo-mode`: open directly into Photo Mode once the level is ready.
    requested: bool,
}

impl Default for PhotoMode {
    fn default() -> Self {
        Self {
            active: false,
            frozen: true,
            hide_hud: false,
            fov_deg: 60.0,
            dof_enabled: false,
            dof_focus: 0.0,
            dof_aperture: 0.55,
            sun_override: false,
            sun_azimuth_deg: 40.0,
            sun_elevation_deg: 55.0,
            saved_camera: None,
            frozen_time: 0.0,
            pending_capture: None,
            saved_toast: None,
            shutter_flash: None,
            requested: false,
        }
    }
}

impl PhotoMode {
    fn sun_dir(&self) -> Option<Vec3> {
        if !self.sun_override {
            return None;
        }
        let az = self.sun_azimuth_deg.to_radians();
        let el = self.sun_elevation_deg.to_radians();
        Some(Vec3::new(el.cos() * az.cos(), el.cos() * az.sin(), el.sin()).normalize())
    }
}

struct ActiveVideo {
    player: crate::video::VideoPlayer,
    queue: VecDeque<VideoRequest>,
    after_action: Option<ViewAction>,
    started: Instant,
    hint_until: Instant,
    master_volume: f32,
    language_index: usize,
}

pub struct LevelView {
    pub name: String,
    state: State,
    camera: FlyCamera,
    /// A camera given on the command line, used instead of the start camera.
    fixed_camera: Option<FlyCamera>,
    archives: Vec<(String, Arc<CntArchive>)>,
    /// The assets the textures were loaded with.
    assets: Arc<Assets>,
    shown: Instant,
    last_frame: Option<Instant>,
    frame_ms: f32,
    took: Duration,
    water: WaterActivity,
    last_update: Option<Instant>,
    /// A splash was asked for (F, or `--splash` once the level is shown).
    splash: bool,
    ambient_ripples: bool,
    /// The level's weather, from the moment it is shown.
    wind: Option<Wind>,
    /// A gust was asked for (G, or `--gust` once the level is shown).
    gust: bool,
    /// Playing Rayman (P): the camera follows him and the keys move him.
    play: Option<Play>,
    /// Play as soon as the level is shown (`--play`, `--play-here`).
    play_requested: bool,
    play_here_requested: bool,
    /// A stick held while playing, whatever the keys (`--stick`).
    held_stick: Option<[f32; 2]>,
    /// Buttons held or tapped while playing (`--hold`, `--tap`): jump,
    /// shoot, strafe, crouch, walk/sneak, grimace.
    held_buttons: [Press; 6],
    /// Where to put Rayman once his scripts have started (Shift+P).
    teleport: Option<Vec3>,
    /// Since when (simulation ms) Rayman has stood still, for the teleport.
    still_since: Option<u32>,
    /// Why playing couldn't start, shown for a moment.
    play_note: Option<(String, Instant)>,
    /// Whether the viewport was following the scripted `StdCamer` on the last frame.
    scripted_camera: bool,
    /// Last logged player & camera positions in play mode (for detecting sudden jumps).
    last_play_pos: Option<(Vec3, Vec3)>,
    /// Native audio playback engine for this level.
    audio: Option<AudioEngine>,
    data_dir: PathBuf,
    /// Available level names (for validating `ChangeMap` targets).
    available_levels: Vec<String>,
    /// Persistent save state injected into `World` once loaded.
    initial_save: Option<SaveState>,
    /// Campaign save slot binding (or `Sandbox` when browsing levels freely).
    session: PlaySession,
    /// Latest save state persisted to disk while inside the level, to keep `App::saves` synced.
    saved_sync: Option<(usize, SaveState)>,
    /// Whether the in-game pause menu is open (`Esc` in Play mode).
    paused: bool,
    /// Open Pause Menu immediately once Play mode begins (`--pause`, `--pause-settings`).
    pause_requested: bool,
    /// Whether the embedded Settings panel inside the Pause Menu is open.
    pause_settings_open: bool,
    /// Active tab inside Pause Settings: `0` = Display, `1` = Audio, `2` = Controls.
    pause_settings_tab: usize,
    /// When set, Pause Settings → Controls is listening for a replacement keybind.
    rebinding_action: Option<BindAction>,
    /// Queued controller rumble pulse consumed each frame by `App`.
    pending_rumble: Option<RumblePulse>,
    /// Previous gameplay frame telemetry for detecting tactile rumble events.
    rumble_prev_hp: Option<i32>,
    rumble_prev_cages: Option<i32>,
    rumble_prev_powerup: Option<Option<u8>>,
    rumble_prev_target_hp: Option<i32>,
    rumble_prev_vz: f32,
    rumble_prev_shoot: bool,
    rumble_prev_rocket: bool,
    /// Whether the embedded Cheats panel inside the Pause Menu is open.
    pause_cheats_open: bool,
    /// Focused row inside Pause Cheats for controller D-Pad/stick navigation.
    pause_cheats_focus: usize,
    /// Active gameplay cheats (synced onto `World::cheats` on load & live).
    cheats: r3_sim::Cheats,
    /// True once the player has beaten Rayman 3 (or explicitly opened via `--pause-cheats`).
    cheats_unlocked: bool,
    /// Brief feedback note inside Pause Cheats (e.g. `"Equipped LockJaw!"`).
    cheat_note: Option<(String, Instant)>,
    /// Focused button index inside the Pause Menu for controller D-Pad/stick navigation.
    pause_focus: usize,
    /// Focused row index inside Pause → Settings for controller/keyboard navigation.
    pause_settings_focus: usize,
    pause_settings_item_count: usize,
    pause_settings_focus_visible: bool,
    /// True when the most recent gameplay/menu input came from a controller (switches HUD hints & pause focus border).
    using_gamepad: bool,
    /// Brief feedback message inside the pause menu (e.g. `"Saved to Slot 1!"`).
    pause_note: Option<(String, Instant)>,
    /// Last time progress was saved to disk (for the brief HUD toast).
    last_saved: Option<Instant>,
    /// Pending level/menu transition detected in `update()`, returned from `ui()`.
    pending_action: Option<ViewAction>,
    /// Show the developer telemetry panel in play mode (toggled with F3).
    show_debug_hud: bool,
    /// Fast-forwarding an active cutscene or intro flight (`Enter` / `Tab`).
    skipping_cutscene: bool,
    /// Decoded `LaunchAGO(125)` HUD sprite images waiting to be uploaded to `egui`.
    pending_hud_images: HashMap<r3_data::level::memory::Ptr, crate::hud::HudSpriteImage>,
    /// Uploaded `egui` textures for script-driven 2D HUD sprites (`LaunchAGO(125)`).
    hud_textures: HashMap<r3_data::level::memory::Ptr, egui::TextureHandle>,
    /// Lazily decoded authentic 2003 Rayman 3 HUD & classic pause frame textures (`tex32_*.cnt`).
    classic_hud_textures: Option<crate::hud_classic::ClassicHudTextures>,
    /// Rolling odometer & pulse animation state for the classic 2003 HUD.
    classic_hud_anim: crate::hud_classic::ClassicHudAnim,
    /// Cached embedded Remaster Havoc graphic logo for the in-game Pause Menu.
    brand_logo: Option<egui::TextureHandle>,
    /// Active text & voice language.
    language: Language,
    /// Interactive Photo Mode (`F2`).
    photo: PhotoMode,
    /// Brief top-center toast shown after toggling Classic ↔ Remastered graphics (`F1`).
    graphics_toast: Option<(bool, Instant)>,
    /// Brief top-center toast for Quicksave / Quickload (`F5` / `F9`) status or block reason.
    quicksave_toast: Option<(String, egui::Color32, Instant)>,
    /// Active in-game collectible/secret stat-update popups (Matuvu, Secret, Tribelle, Cage).
    stat_popups: Vec<crate::hud::StatPopup>,
    /// Deferred `--dev-stat-popup` trigger spawned once the 3D scene finishes loading.
    pending_dev_stat_popups: bool,
    /// Pending full-state quicksave to apply as soon as the level finishes loading.
    pending_quicksave: Option<crate::save::QuicksaveFile>,
    /// Saved orbit camera `(yaw, pitch, distance)` to apply once Play starts after quickload.
    pending_quicksave_orbit: Option<(f32, f32, f32)>,
    /// Set after an in-place `F9` quickload so `update()` re-syncs GPU movers & materials.
    needs_quicksave_scene_sync: bool,
    /// Set on the exact frame first-person look mode toggles so Rayman's visibility
    /// resynchronizes before `renderer.draw(...)` (eliminating 1-frame hair/head clipping).
    needs_fp_scene_sync: bool,
    /// Latest quicksave metadata written this session so `App::saves` stays in sync.
    quicksave_sync: Option<crate::save::QuicksaveMeta>,
    /// Active fullscreen Bink (`.bik`) video cutscene (Doctor interludes, world FMVs).
    active_video: Option<ActiveVideo>,
    /// Teensie Highway skip prompt shown every 10 wipeouts (offering full score skip or 10 more tries).
    sk8_skip_prompt: bool,
    sk8_skip_focus: usize,
    /// Dev Model Showcase Playground inspector state.
    dev_selected_bay: usize,
    dev_locked_cam_pos: Option<Vec3>,
    dev_turntable: bool,
    dev_turntable_angle: f32,
    dev_show_labels: bool,
    dev_animate: bool,
    /// Temporally smoothed sector fog & sky background so crossing CPA sector
    /// boundaries in open spaces glides smoothly instead of snapping in 1 frame.
    smoothed_fog: Option<crate::render::environment::Fog>,
    last_fog_eye: Vec3,
    /// Queued achievement events drained each frame by `App::redraw`.
    ach_events: AchievementEvents,
    /// Prevents cheat-equipped suits from counting toward `all_powerups`.
    cheat_equipped_suit: Option<u8>,
    /// Live multi-stage level-loading progress tracker shared with the loader thread.
    load_progress: Arc<LevelLoadProgress>,
    /// Timestamp when asynchronous level loading started (drives loading screen animations).
    load_started: Instant,
    /// Reusable full-bleed branded animated loading screen.
    loading_screen: crate::ui::loading::BrandedLoadingScreen,
    /// Active live `.r3rec` gameplay recorder (toggled via `F10` or `--record`).
    recorder: Option<crate::replay::ReplayRecorder>,
    /// Deferred `--record <path>` target started once Play mode begins.
    pending_record_path: Option<PathBuf>,
    /// Deterministic tip index picked when opening the stage.
    tip_seed: usize,
    /// In-Game Time spent actively playing the current stage (paused in menus/photo/FMVs).
    stage_elapsed_secs: f64,
    /// Display brightness & contrast calibration mirrored from `Display` settings.
    calibration_brightness: f32,
    calibration_contrast: f32,
    /// True while the window is unfocused and `audio.mute_in_background` is enabled.
    background_muted: bool,
    /// Transient feedback note after clicking Clear Shader Cache in Pause Settings.
    shader_cache_note: Option<(String, Instant)>,
}

impl LevelView {
    pub fn open_session(
        name: &str,
        data: &GameData,
        assets: Arc<Assets>,
        mut save: SaveState,
        session: PlaySession,
        language: Language,
        build_gi: bool,
    ) -> LevelView {
        let (tx, rx) = channel();
        let dir = data.dir.clone();
        let data_dir = dir.clone();
        let available_levels: Vec<String> = data.levels.clone();
        if let PlaySession::Campaign { revisit_env, .. } = session {
            save.record_stage_entered(name, revisit_env != 0);
        }
        let archives = data.tex32_archives.clone();
        let tex32_index = data.tex32_index.clone();
        let load_progress = Arc::new(LevelLoadProgress::new());
        let worker_progress = load_progress.clone();
        let level_name = name.to_owned();
        let worker_archives = archives.clone();
        let worker_assets = assets.clone();
        let name_hash = name
            .bytes()
            .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
        let epoch_mix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| (d.as_secs() / 5) as usize);
        let tip_seed = name_hash.wrapping_add(epoch_mix);
        std::thread::Builder::new()
            .name("level-loader".into())
            .spawn(move || {
                let start = Instant::now();
                let result = load_with_progress(
                    &dir,
                    &level_name,
                    &worker_archives,
                    Some(&tex32_index),
                    &worker_assets,
                    language,
                    build_gi,
                    Some(worker_progress.as_ref()),
                )
                .map(|(data, hud_images, camera, sound)| Loaded {
                    data,
                    hud_images,
                    camera,
                    sound,
                    took: start.elapsed(),
                });
                let _ = tx.send(result);
            })
            .expect("spawn level-loader thread");
        LevelView {
            name: name.to_owned(),
            state: State::Loading(rx),
            camera: FlyCamera::new(Vec3::ZERO, 0.0, 0.0),
            fixed_camera: None,
            archives,
            assets,
            shown: Instant::now(),
            last_frame: None,
            frame_ms: 0.0,
            took: Duration::ZERO,
            water: WaterActivity::default(),
            last_update: None,
            splash: false,
            ambient_ripples: true,
            wind: None,
            gust: false,
            play: None,
            play_requested: false,
            play_here_requested: false,
            held_stick: None,
            held_buttons: [Press::Off; 6],
            teleport: None,
            still_since: None,
            play_note: None,
            scripted_camera: false,
            last_play_pos: None,
            audio: None,
            data_dir,
            available_levels,
            initial_save: Some(save),
            session,
            saved_sync: None,
            paused: false,
            pause_requested: false,
            pause_settings_open: false,
            pause_settings_tab: 0,
            rebinding_action: None,
            pending_rumble: None,
            rumble_prev_hp: None,
            rumble_prev_cages: None,
            rumble_prev_powerup: None,
            rumble_prev_target_hp: None,
            rumble_prev_vz: 0.0,
            rumble_prev_shoot: false,
            rumble_prev_rocket: false,
            pause_cheats_open: false,
            pause_cheats_focus: 0,
            cheats: r3_sim::Cheats::default(),
            cheats_unlocked: false,
            cheat_note: None,
            pause_focus: 0,
            pause_settings_focus: 0,
            pause_settings_item_count: 1,
            pause_settings_focus_visible: false,
            using_gamepad: false,
            pause_note: None,
            last_saved: None,
            pending_action: None,
            show_debug_hud: false,
            skipping_cutscene: false,
            pending_hud_images: HashMap::new(),
            hud_textures: HashMap::new(),
            classic_hud_textures: None,
            classic_hud_anim: crate::hud_classic::ClassicHudAnim::default(),
            brand_logo: None,
            language,
            photo: PhotoMode::default(),
            graphics_toast: None,
            quicksave_toast: None,
            stat_popups: Vec::new(),
            pending_dev_stat_popups: false,
            pending_quicksave: None,
            pending_quicksave_orbit: None,
            needs_quicksave_scene_sync: false,
            needs_fp_scene_sync: false,
            quicksave_sync: None,
            active_video: None,
            sk8_skip_prompt: false,
            sk8_skip_focus: 0,
            dev_selected_bay: 0,
            dev_locked_cam_pos: None,
            dev_turntable: false,
            dev_turntable_angle: 0.0,
            dev_show_labels: true,
            dev_animate: false,
            smoothed_fog: None,
            last_fog_eye: Vec3::ZERO,
            ach_events: AchievementEvents::default(),
            cheat_equipped_suit: None,
            load_progress,
            load_started: Instant::now(),
            loading_screen: crate::ui::loading::BrandedLoadingScreen::new(),
            tip_seed,
            stage_elapsed_secs: 0.0,
            calibration_brightness: 1.0,
            calibration_contrast: 1.0,
            background_muted: false,
            shader_cache_note: None,
            recorder: None,
            pending_record_path: None,
        }
    }

    /// Opens the level recorded in `qs` and restores the exact full-state
    /// quicksave snapshot as soon as the level finishes loading.
    pub fn open_quicksave(
        qs: crate::save::QuicksaveFile,
        data: &GameData,
        assets: Arc<Assets>,
        language: Language,
        build_gi: bool,
    ) -> LevelView {
        let level_name = data
            .levels
            .iter()
            .find(|l| l.eq_ignore_ascii_case(&qs.meta.level))
            .cloned()
            .unwrap_or_else(|| qs.meta.level.clone());
        let session = match qs.meta.slot {
            Some(slot) if slot < crate::save::SLOT_COUNT => {
                PlaySession::Campaign { slot, revisit_env: qs.meta.revisit_env }
            }
            _ => PlaySession::Sandbox,
        };
        let mut view = Self::open_session(
            &level_name,
            data,
            assets,
            SaveState::default(),
            session,
            language,
            build_gi,
        );
        view.initial_save = None;
        view.pending_quicksave = Some(qs);
        view.request_play(false);
        view
    }

    /// Takes any quicksave metadata written since the last frame so `App::saves`
    /// stays immediately up to date.
    pub fn take_quicksave_sync(&mut self) -> Option<crate::save::QuicksaveMeta> {
        self.quicksave_sync.take()
    }

    /// Attempts a full-state quicksave (`F5`), showing a clear HUD toast with
    /// either confirmation or the exact reason quicksave is currently unavailable.
    fn attempt_quicksave(&mut self, lang: Language) {
        if self.active_video.is_some() || self.sk8_skip_prompt {
            self.set_quicksave_toast(
                t(
                    lang,
                    "Quicksave is not available during cutscenes",
                    "Sauvegarde rapide indisponible pendant les cinématiques",
                    "Guardado rápido no disponible durante cinemáticas",
                    "Salvataggio rapido non disponibile durante i filmati",
                    "Schnellspeichern in Zwischensequenzen nicht verfügbar",
                ),
                BERRY,
            );
            return;
        }
        if self.photo.active {
            self.set_quicksave_toast(
                t(
                    lang,
                    "Exit Photo Mode to quicksave",
                    "Quittez le Mode Photo pour sauvegarder",
                    "Sal del Modo Foto para guardado rápido",
                    "Esci dalla Modalità Foto per salvare",
                    "Fotomodus zum Schnellspeichern beenden",
                ),
                BERRY,
            );
            return;
        }
        if self.play.is_none() {
            self.set_quicksave_toast(
                t(
                    lang,
                    "Quicksave is only available while playing Rayman",
                    "Sauvegarde rapide disponible uniquement en jouant Rayman",
                    "Guardado rápido solo disponible al controlar a Rayman",
                    "Salvataggio rapido disponibile solo controllando Rayman",
                    "Schnellspeichern nur beim Spielen von Rayman verfügbar",
                ),
                BERRY,
            );
            return;
        }
        let cam_orbit = self
            .play
            .as_ref()
            .map_or((self.camera.yaw, self.camera.pitch, 5.5), |p| p.camera_orbit());
        let level_name = self.name.clone();
        let session = self.session;
        let State::Ready(scene) = &mut self.state else {
            self.set_quicksave_toast(
                t(
                    lang,
                    "Quicksave is not available while loading",
                    "Sauvegarde rapide indisponible pendant le chargement",
                    "Guardado rápido no disponible durante la carga",
                    "Salvataggio rapido non disponibile durante il caricamento",
                    "Schnellspeichern beim Laden nicht verfügbar",
                ),
                BERRY,
            );
            return;
        };
        let Some(world) = scene.world_mut() else {
            self.set_quicksave_toast(
                t(
                    lang,
                    "Quicksave is not available right now",
                    "Sauvegarde rapide indisponible pour le moment",
                    "Guardado rápido no disponible ahora mismo",
                    "Salvataggio rapido non disponibile al momento",
                    "Schnellspeichern ist momentan nicht verfügbar",
                ),
                BERRY,
            );
            return;
        };
        if let Some(reason) = world.quicksave_block_reason(&level_name) {
            let localized_reason = localize_quicksave_block_reason(reason, lang);
            self.set_quicksave_toast(localized_reason, BERRY);
            if self.paused {
                self.pause_note = Some((localized_reason.to_owned(), Instant::now()));
            }
            return;
        }
        let world_bytes = world.capture_quicksave_bytes();
        let hud = world.hud_snapshot();
        let now_epoch = crate::save::now_epoch_secs();
        let meta = crate::save::QuicksaveMeta {
            level: level_name,
            slot: session.campaign_slot(),
            revisit_env: session.revisit_env(),
            saved_epoch_secs: now_epoch,
            saved_time_display: crate::save::format_local_datetime(now_epoch),
            score: hud.score_total,
            cages: hud.cages_total,
            play_time_secs: world.save_state().play_time_secs,
            cam_yaw: cam_orbit.0,
            cam_pitch: cam_orbit.1,
            cam_distance: cam_orbit.2,
        };
        if crate::save::write_quicksave(&meta, &world_bytes) {
            let msg = format!(
                "{}  ·  {}",
                t(
                    lang,
                    "Quicksaved",
                    "Sauvegarde rapide effectuée",
                    "Guardado rápido realizado",
                    "Salvataggio rapido effettuato",
                    "Schnellgespeichert",
                ),
                meta.saved_time_display
            );
            self.quicksave_sync = Some(meta);
            self.set_quicksave_toast(msg.clone(), EMERALD);
            if self.paused {
                self.pause_note = Some((msg, Instant::now()));
            }
        } else {
            let err_msg = t(
                lang,
                "Could not write quicksave file",
                "Impossible d'écrire la sauvegarde rapide",
                "No se pudo guardar el archivo rápido",
                "Impossibile scrivere il salvataggio rapido",
                "Schnellspeicherung konnte nicht gespeichert werden",
            );
            self.set_quicksave_toast(err_msg, BERRY);
            if self.paused {
                self.pause_note = Some((err_msg.to_owned(), Instant::now()));
            }
        }
    }

    /// Attempts to load the latest full-state quicksave (`F9`). Restores
    /// instantaneously in-place when already inside the same level, or returns
    /// `Some(ViewAction::LoadQuicksave)` to seamlessly load the saved level.
    fn attempt_quickload(&mut self, lang: Language) -> Option<ViewAction> {
        let Some(qs) = crate::save::load_quicksave() else {
            self.set_quicksave_toast(
                t(
                    lang,
                    "No quicksave found  ·  Press F5 to quicksave",
                    "Aucune sauvegarde rapide  ·  Appuyez sur F5",
                    "Sin guardado rápido  ·  Pulsa F5 para guardar",
                    "Nessun salvataggio rapido  ·  Premi F5",
                    "Keine Schnellspeicherung  ·  F5 zum Speichern",
                ),
                BERRY,
            );
            if self.paused {
                self.pause_note = Some((
                    t(
                        lang,
                        "No quicksave found (press F5 first)",
                        "Aucune sauvegarde rapide (appuyez d'abord sur F5)",
                        "Sin guardado rápido (pulsa F5 primero)",
                        "Nessun salvataggio rapido (premi prima F5)",
                        "Keine Schnellspeicherung (zuerst F5 drücken)",
                    )
                    .to_owned(),
                    Instant::now(),
                ));
            }
            return None;
        };
        if !qs.meta.level.eq_ignore_ascii_case(&self.name) || !matches!(self.state, State::Ready(_)) {
            return Some(ViewAction::LoadQuicksave);
        }
        let prev_session = self.session;
        let restore_res = match &mut self.state {
            State::Ready(scene) => match scene.world_mut() {
                Some(world) => {
                    let pre_save = world.save_state().clone();
                    let r = world.restore_quicksave_bytes(&qs.world_bytes);
                    if r.is_ok() {
                        // Never regress collectibles/unlocks/scores on quickload (including
                        // pre-update v1 quicksaves that lacked `stage_progress`!): merge both
                        // the persistent on-disk slot and live session progress back in.
                        if let Some(slot) = qs.meta.slot.filter(|&s| s < crate::save::SLOT_COUNT) {
                            if prev_session.campaign_slot() == Some(slot) {
                                world.game_flow.save.merge_persistent_progress(&pre_save);
                            }
                            if let Some(disk_save) = crate::save::read_slot_state(slot) {
                                world.game_flow.save.merge_persistent_progress(&disk_save);
                            }
                            if crate::save::write_slot_state_merged(slot, &mut world.game_flow.save) {
                                self.saved_sync = Some((slot, world.game_flow.save.clone()));
                            }
                        }
                        world.cheats = self.cheats;
                        scene.reset_generated_characters();
                    }
                    r
                }
                None => return Some(ViewAction::LoadQuicksave),
            },
            _ => return Some(ViewAction::LoadQuicksave),
        };
        match restore_res {
            Ok(()) => {
                self.paused = false;
                self.pause_settings_open = false;
                self.pause_cheats_open = false;
                self.sk8_skip_prompt = false;
                self.skipping_cutscene = false;
                self.photo.active = false;
                self.active_video = None;
                self.scripted_camera = false;
                self.last_play_pos = None;
                self.teleport = None;
                self.still_since = None;
                self.session = match qs.meta.slot {
                    Some(slot) if slot < crate::save::SLOT_COUNT => {
                        PlaySession::Campaign { slot, revisit_env: qs.meta.revisit_env }
                    }
                    _ => PlaySession::Sandbox,
                };
                self.needs_quicksave_scene_sync = true;
                self.ach_events.quickloaded = true;
                if let Some(play) = self.play.as_mut() {
                    play.restore_camera_orbit(qs.meta.cam_yaw, qs.meta.cam_pitch, qs.meta.cam_distance);
                } else {
                    self.pending_quicksave_orbit = Some((qs.meta.cam_yaw, qs.meta.cam_pitch, qs.meta.cam_distance));
                    self.play_requested = true;
                }
                self.camera.yaw = qs.meta.cam_yaw;
                self.camera.pitch = qs.meta.cam_pitch;
                let msg = format!(
                    "{}  ·  {}",
                    t(
                        lang,
                        "Quicksave Loaded",
                        "Sauvegarde rapide chargée",
                        "Guardado rápido cargado",
                        "Salvataggio rapido caricato",
                        "Schnellspeicherung geladen",
                    ),
                    localize_stage_title(&qs.meta.level, lang)
                );
                self.set_quicksave_toast(msg, egui::Color32::from_rgb(132, 228, 255));
                log::info!(
                    "{}: in-place quicksave restored (saved {})",
                    self.name,
                    qs.meta.saved_time_display
                );
                None
            }
            Err(e) => {
                log::warn!("{}: in-place quickload failed: {e}", self.name);
                self.set_quicksave_toast(
                    t(
                        lang,
                        "Failed to load quicksave",
                        "Échec du chargement rapide",
                        "Error al cargar el guardado rápido",
                        "Impossibile caricare il salvataggio rapido",
                        "Schnellspeicherung konnte nicht geladen werden",
                    ),
                    BERRY,
                );
                None
            }
        }
    }

    fn set_quicksave_toast(&mut self, msg: impl Into<String>, color: egui::Color32) {
        self.quicksave_toast = Some((msg.into(), color, Instant::now()));
    }

    /// Drains queued achievement events since the previous frame.
    pub fn take_achievement_events(&mut self) -> AchievementEvents {
        std::mem::take(&mut self.ach_events)
    }

    /// Rich presence text describing the player's current world & stage.
    pub fn presence_text(&self) -> String {
        if self.name == crate::render::dev_playground::DEV_PLAYGROUND_LEVEL {
            return "Dev Playground".to_owned();
        }
        let cages = self
            .scene()
            .and_then(|s| s.world())
            .map(|w| w.save_state().total_cages().max(0))
            .unwrap_or(0);
        if let Some((_, world, stage)) = r3_sim::campaign::find_stage(&self.name) {
            format!("{} — {} ({cages}/60 Cages)", world.name, stage.title)
        } else {
            format!("Exploring {}", self.name)
        }
    }

    /// Injects sample Matuvu & Secret stat-update popups for visual verification (`--dev-stat-popup`).
    pub fn simulate_stat_popups(&mut self) {
        self.pending_dev_stat_popups = true;
    }

    fn push_dev_stat_popups(popups: &mut Vec<crate::hud::StatPopup>, level_name: &str) {
        let now = Instant::now();
        let stage_id = level_name.to_ascii_lowercase();
        popups.push(crate::hud::StatPopup {
            event: r3_sim::StatUpdateEvent {
                kind: r3_sim::StatUpdateKind::Matuvu,
                stage_id: stage_id.clone(),
                stage_found: 2,
                stage_total: 2,
                world_found: 4,
                world_total: 6,
                campaign_found: 11,
                campaign_total: r3_sim::campaign::TOTAL_CAMPAIGN_MATUVUS,
            },
            spawned: now,
            delay_secs: 0.0,
        });
        popups.push(crate::hud::StatPopup {
            event: r3_sim::StatUpdateEvent {
                kind: r3_sim::StatUpdateKind::Secret,
                stage_id,
                stage_found: 1,
                stage_total: 2,
                world_found: 3,
                world_total: 6,
                campaign_found: 5,
                campaign_total: r3_sim::campaign::TOTAL_CAMPAIGN_SECRETS,
            },
            spawned: now,
            delay_secs: 0.16,
        });
    }

    /// Takes any in-level campaign save written since the last frame so `App`
    /// keeps its in-memory `SaveBank` in sync.
    pub fn take_saved_sync(&mut self) -> Option<(usize, SaveState)> {
        self.saved_sync.take()
    }

    /// Flushes live in-level progress for an active campaign session (e.g. on
    /// window close) without touching sandboxed sessions.
    pub fn flush_campaign_save(&mut self) -> Option<(usize, SaveState)> {
        let PlaySession::Campaign { slot, .. } = self.session else { return None };
        let State::Ready(scene) = &mut self.state else { return None };
        let world = scene.world_mut()?;
        let is_revisit = world.game_flow.revisit_env != 0;
        world.sync_live_progress_to_save();
        world.game_flow.save.record_stage_entered(&self.name, is_revisit);
        Some((slot, world.save_state().clone()))
    }

    /// Starts Photo Mode once the level finishes loading (CLI `--photo-mode`).
    pub fn request_photo_mode(&mut self) {
        self.photo.requested = true;
        self.photo.dof_enabled = true;
    }

    /// Whether Photo Mode's HUD overlay is currently hidden (`H`).
    pub fn is_photo_hud_hidden(&self) -> bool {
        self.photo.active && self.photo.hide_hud
    }

    /// Whether the level is ready to snap a clean UI-free PNG screenshot
    /// (`F12` / `PrintScreen` anywhere in Play Mode, Free Camera, or Photo Mode).
    pub fn is_ready_for_screenshot(&self) -> bool {
        matches!(self.state, State::Ready(_)) && self.rebinding_action.is_none() && self.active_video.is_none()
    }

    /// Queues a clean UI-free PNG screenshot from a direct OS/winit key event
    /// (`F12`, `PrintScreen`, or `Enter` in hidden-UI Photo Mode) so Wayland/focus
    /// quirks can never swallow screenshot triggers.
    pub fn request_screenshot_from_key(&mut self) {
        if self.is_ready_for_screenshot() {
            self.queue_photo_capture();
        }
    }

    /// Takes any pending Photo Mode PNG capture path requested this frame.
    pub fn take_photo_capture(&mut self) -> Option<PathBuf> {
        self.photo.pending_capture.take()
    }

    /// Records the saved screenshot toast after `capture::save_png` finishes.
    pub fn note_photo_saved(&mut self, msg: String) {
        let lang = self.language;
        let localized = if let Some(rest) = msg.strip_prefix("Saved ") {
            format!(
                "{} {rest}",
                t(lang, "Saved", "Enregistré :", "Guardado:", "Salvato:", "Gespeichert:")
            )
        } else if let Some(rest) = msg.strip_prefix("Save failed: ") {
            format!(
                "{} {rest}",
                t(
                    lang,
                    "Save failed:",
                    "Échec de l'enregistrement :",
                    "Error al guardar:",
                    "Salvataggio fallito:",
                    "Speichern fehlgeschlagen:",
                )
            )
        } else {
            msg
        };
        let now = Instant::now();
        self.photo.saved_toast = Some((localized, now));
        self.photo.shutter_flash = Some(now);
    }

    /// Starts playing Rayman once the level is shown (developer option);
    /// `here` first puts him on the ground under the camera.
    pub fn request_play(&mut self, here: bool) {
        self.play_requested = true;
        self.play_here_requested = here;
    }

    /// Starts recording gameplay inputs to `path` as soon as Play mode is active (`--record`).
    pub fn request_record(&mut self, path: PathBuf) {
        self.pending_record_path = Some(path);
    }

    /// Flushes and saves any active recording (call on window close / exit to menu).
    pub fn flush_recording(&mut self) {
        if let Some(rec) = self.recorder.take() {
            if let State::Ready(scene) = &self.state {
                if let Some(world) = scene.world() {
                    match rec.finish_and_save(world) {
                        Ok((p, clip)) => log::info!(
                            "{}: saved replay {} ({} frames)",
                            self.name,
                            p.display(),
                            clip.frames.len()
                        ),
                        Err(e) => log::warn!("{}: failed to save replay: {e}", self.name),
                    }
                }
            }
        }
    }

    fn toggle_recording(&mut self) {
        let State::Ready(scene) = &mut self.state else { return };
        if let Some(rec) = self.recorder.take() {
            let Some(world) = scene.world() else { return };
            match rec.finish_and_save(world) {
                Ok((p, clip)) => {
                    log::info!(
                        "{}: saved replay {} ({} frames, {:.1}s)",
                        self.name,
                        p.display(),
                        clip.frames.len(),
                        clip.frames.len() as f32 * clip.fixed_dt
                    );
                    self.set_quicksave_toast(
                        format!("Replay saved · {}", p.display()),
                        EMERALD,
                    );
                }
                Err(e) => {
                    log::warn!("{}: failed to save replay: {e}", self.name);
                    self.set_quicksave_toast(format!("Replay save failed: {e}"), BERRY);
                }
            }
            return;
        }
        let orbit = self
            .play
            .as_ref()
            .map_or((self.camera.yaw, self.camera.pitch, 5.5), |p| p.camera_orbit());
        let Some(world) = scene.world_mut() else { return };
        let path = self
            .pending_record_path
            .take()
            .unwrap_or_else(|| crate::replay::ReplayRecorder::default_clip_path(&self.name));
        let rec = crate::replay::ReplayRecorder::start(&self.name, path, world, orbit, true);
        let msg = if rec.has_snapshot() {
            format!("REC started (snapshot) · {}", rec.path().display())
        } else {
            format!("REC started · {}", rec.path().display())
        };
        log::info!("{}: {msg}", self.name);
        self.set_quicksave_toast(msg, egui::Color32::from_rgb(255, 92, 92));
        self.recorder = Some(rec);
    }

    /// Opens the Pause Menu (and optionally Settings) right after Play starts (`--pause`, `--pause-settings`).
    pub fn request_pause(&mut self, open_settings: bool, sample_saved_note: bool, settings_tab: usize) {
        self.play_requested = true;
        self.pause_requested = true;
        self.pause_settings_open = open_settings;
        self.pause_settings_tab = settings_tab;
        self.pause_settings_focus = 0;
        self.pause_settings_focus_visible = false;
        self.pause_cheats_open = false;
        if sample_saved_note {
            let lang = self.language;
            self.pause_note = Some((
                t(
                    lang,
                    "Saved to Slot 1!",
                    "Sauvegardé dans l'emplacement 1 !",
                    "¡Guardado en la ranura 1!",
                    "Salvato nello Slot 1!",
                    "In Slot 1 gespeichert!",
                )
                .to_owned(),
                Instant::now(),
            ));
        }
    }

    /// Opens the Pause → Cheats panel right after Play starts (`--pause-cheats`).
    pub fn request_pause_cheats(&mut self) {
        self.play_requested = true;
        self.pause_requested = true;
        self.pause_settings_open = false;
        self.cheats_unlocked = true;
        self.pause_cheats_open = true;
    }

    /// Updates whether the Pause → Cheats menu is unlocked (after beating the game).
    pub fn set_cheats_unlocked(&mut self, unlocked: bool) {
        if unlocked {
            self.cheats_unlocked = true;
        }
    }

    /// True if cheats are unlocked (campaign beaten in any slot, `beat_game` unlocked,
    /// or the currently loaded save has `end_of_game`).
    fn are_cheats_unlocked(&self) -> bool {
        self.cheats_unlocked
            || self
                .scene()
                .and_then(|s| s.world())
                .is_some_and(|w| w.save_state().end_of_game)
    }

    /// Active gameplay cheats toggled in Pause → Cheats.
    pub fn cheats(&self) -> r3_sim::Cheats {
        self.cheats
    }

    /// Applies gameplay cheat toggles (carried across stage transitions).
    pub fn set_cheats(&mut self, cheats: r3_sim::Cheats) {
        self.cheats = cheats;
        if let State::Ready(scene) = &mut self.state {
            if let Some(world) = scene.world_mut() {
                world.cheats = cheats;
            }
        }
    }

    /// Holds a button while playing: `jump`, `shoot`, `strafe`, `crouch`,
    /// `walk`/`sneak`, or `grimace`; tapped, it is pressed for a tenth of
    /// every second (developer options). `false` for another name.
    pub fn hold_button(&mut self, name: &str, tapped: bool) -> bool {
        // `shoot@6`: held from 6 s on
        let (name, from) = match name.split_once('@') {
            Some((name, at)) => (name, at.parse::<f32>().ok()),
            None => (name, None),
        };
        let i = match name {
            "jump" => 0,
            "shoot" => 1,
            "strafe" => 2,
            "crouch" => 3,
            "walk" | "sneak" => 4,
            "grimace" => 5,
            _ => return false,
        };
        self.held_buttons[i] = match (tapped, from) {
            (true, _) => Press::Tapped,
            (false, Some(t)) => Press::HeldFrom(t),
            (false, None) => Press::Held,
        };
        true
    }

    /// Holds the stick (right, forward) while playing, for checking
    /// movement without input (developer option).
    pub fn hold_stick(&mut self, stick: [f32; 2]) {
        self.held_stick = Some(stick);
    }

    /// Puts Rayman on the ground under `from` (Shift+P, a debug teleport).
    /// His scripts place him at the start of the level and walk him in
    /// first, so this waits until he has stood still on the ground for
    /// half a second.
    fn bring_player_to(&mut self, from: Vec3) -> bool {
        let State::Ready(scene) = &mut self.state else { return false };
        let Some(world) = scene.world_mut() else { return false };
        let Some(a) = world.main_actor else { return false };
        let actor = &world.actors[a];
        let still = actor.motion.report.ground.is_some() && actor.speed.length() < 0.01;
        let now = world.clock.time_ms;
        let since = if still { *self.still_since.get_or_insert(now) } else { now };
        if !still {
            self.still_since = None;
        }
        if now < 1000 || now - since < 500 {
            self.teleport = Some(from);
            return true;
        }
        self.still_since = None;
        let Some(hit) = world.collision.ray(from, from - Vec3::Z * 200.0, true) else {
            let lang = self.language;
            self.play_note = Some((
                t(
                    lang,
                    "No ground under the camera to put Rayman on",
                    "Aucun sol sous la caméra pour placer Rayman",
                    "No hay suelo bajo la cámara para colocar a Rayman",
                    "Nessun terreno sotto la telecamera per posizionare Rayman",
                    "Kein Boden unter der Kamera, um Rayman abzusetzen",
                )
                .to_owned(),
                Instant::now(),
            ));
            return false;
        };
        log::info!("Rayman put at {:?}", hit.point);
        let actor = &mut world.actors[a];
        actor.set_position(hit.point + Vec3::Z * 0.05);
        actor.prev_transform = actor.transform;
        actor.speed = Vec3::ZERO;
        true
    }

    /// Takes any queued dual-motor controller rumble pulse from this frame.
    pub fn take_rumble(&mut self) -> Option<RumblePulse> {
        self.pending_rumble.take()
    }

    /// True when the in-game pause menu is currently open.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Automatically opens the Pause Menu when the OS window loses focus
    /// during active play (never interrupts Photo Mode, FMVs, or loading).
    pub fn pause_on_focus_loss(&mut self) {
        if self.play.is_some()
            && !self.paused
            && !self.photo.active
            && !self.sk8_skip_prompt
            && self.active_video.is_none()
            && matches!(self.state, State::Ready(_))
        {
            self.paused = true;
            self.pause_settings_open = false;
            self.pause_cheats_open = false;
            self.pause_note = None;
            self.cheat_note = None;
            self.pause_focus = 0;
        }
    }

    /// Smoothly mutes or unmutes level audio while the window is unfocused
    /// without altering the player's saved `audio.muted` preference.
    pub fn set_background_muted(&mut self, muted: bool) {
        self.background_muted = muted;
        if let Some(audio) = &mut self.audio {
            audio.set_background_muted(muted);
        }
    }

    /// Raw mouse motion, in counts.
    pub fn mouse_motion(&mut self, dx: f32, dy: f32, mouse: MouseSettings) {
        if self.photo.active || self.paused || self.sk8_skip_prompt || self.active_video.is_some() {
            return;
        }
        if let Some(play) = &mut self.play {
            play.mouse(dx, dy, mouse);
        }
    }

    /// Whether the cursor should be captured (while playing, never inside Photo Mode, Pause Menu, prompts, or FMVs).
    pub fn wants_mouse_lock(&self) -> bool {
        self.play.is_some() && !self.photo.active && !self.paused && !self.sk8_skip_prompt && self.active_video.is_none()
    }

    fn toggle_photo_mode(&mut self) {
        if self.photo.active {
            self.photo.active = false;
            self.photo.hide_hud = false;
            if let Some(cam) = self.photo.saved_camera.take() {
                self.camera = cam;
            }
            log::info!("{}: photo mode exited", self.name);
        } else {
            self.photo.active = true;
            self.photo.frozen = true;
            self.photo.hide_hud = false;
            self.photo.saved_camera = Some(self.camera);
            self.photo.fov_deg = self.camera.fov_y.to_degrees().clamp(25.0, 100.0);
            self.photo.frozen_time = self.shown.elapsed().as_secs_f32();
            // Pre-focus on Rayman when he's in front of the camera so enabling DoF frames him sharply
            if let Some(scene) = self.scene() {
                if let Some((pos, _, _)) = scene.player() {
                    let to_p = (pos + Vec3::Z * 0.8) - self.camera.position;
                    let d = to_p.length();
                    if d > 1.0 && d < 50.0 && to_p.normalize_or_zero().dot(self.camera.forward()) > 0.3 {
                        self.photo.dof_focus = d;
                    }
                }
            }
            log::info!("{}: photo mode entered at {:.1}", self.name, self.camera.position);
        }
    }

    fn queue_photo_capture(&mut self) {
        // Deduplicate multiple triggers on the same frame (e.g. winit `KeyCode::F12`
        // + egui `Key::F12`).
        if self.photo.pending_capture.is_some() {
            return;
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let dir = crate::launcher::screenshots_dir()
            .or_else(|| dirs::picture_dir().map(|p| p.join("Remaster Havoc")))
            .or_else(|| dirs::data_local_dir().map(|p| p.join("remaster-havoc").join("screenshots")))
            .unwrap_or_else(|| PathBuf::from("screenshots"));
        let stem = format!("remaster_{}_{ts}", self.name.to_ascii_lowercase());
        let mut path = dir.join(format!("{stem}.png"));
        if path.exists() {
            for n in 2..=99 {
                let candidate = dir.join(format!("{stem}_{n}.png"));
                if !candidate.exists() {
                    path = candidate;
                    break;
                }
            }
        }
        self.photo.pending_capture = Some(path);
    }

    /// Post-processing overrides for this frame (Photo Mode DoF/sun, Matuvu telephoto
    /// auto-focus bokeh, subtle cutscene background bokeh, and Teensie Highway
    /// music-reactive bloom + radial chromatic aberration; zero GPU cost otherwise).
    pub fn post_overrides(&self) -> PostOverrides {
        let (music_beat, music_bass, music_fx) = self
            .scene()
            .and_then(|s| s.world())
            .filter(|_| self.name.to_ascii_lowercase().starts_with("sk8_"))
            .map(|w| {
                let (beat, bass) = w.sound.music_reactive_pulse();
                // Honor `LevelSk8_00/20` `LaunchAGO(5011)` and `Levelsk8_10`
                // `LaunchAGO(5001)` modulation while keeping a vibrant baseline
                // whenever Teensie Highway's disco theme is playing.
                let fx = if w.sound.is_music_playing() {
                    w.effects.music_fx_strength.max(0.85)
                } else {
                    0.0
                };
                (beat, bass, fx)
            })
            .unwrap_or((0.0, 0.0, 0.0));

        if self.photo.active {
            return PostOverrides {
                dof_focus: self.photo.dof_focus,
                dof_aperture: if self.photo.dof_enabled { self.photo.dof_aperture } else { 0.0 },
                sun_override: self.photo.sun_dir(),
                music_beat,
                music_bass,
                music_fx,
                brightness: self.calibration_brightness,
                contrast: self.calibration_contrast,
            };
        }
        let Some(scene) = self.scene() else {
            return PostOverrides {
                brightness: self.calibration_brightness,
                contrast: self.calibration_contrast,
                ..PostOverrides::default()
            };
        };
        if let Some(play) = &self.play {
            if play.is_first_person() && play.fp_zoom() > 1.25 {
                let ap = ((play.fp_zoom() - 1.20) * 0.26).clamp(0.0, 0.55);
                return PostOverrides {
                    dof_focus: 0.0,
                    dof_aperture: ap,
                    sun_override: None,
                    music_beat,
                    music_bass,
                    music_fx,
                    brightness: self.calibration_brightness,
                    contrast: self.calibration_contrast,
                };
            }
        }
        if scene.world().is_some_and(|w| w.cinemascope) {
            // Auto-focus (`dof_focus = 0.0`) on the framed center subject using the
            // GPU depth cross so shots of André, Globox, Teensies, or the Heart of
            // the World stay razor-sharp instead of blurring onto an off-camera Rayman.
            return PostOverrides {
                dof_focus: 0.0,
                dof_aperture: 0.11,
                sun_override: None,
                music_beat,
                music_bass,
                music_fx,
                brightness: self.calibration_brightness,
                contrast: self.calibration_contrast,
            };
        }
        PostOverrides {
            music_beat,
            music_bass,
            music_fx,
            brightness: self.calibration_brightness,
            contrast: self.calibration_contrast,
            ..PostOverrides::default()
        }
    }

    fn start_playing(&mut self) {
        let info = match &self.state {
            State::Ready(scene) => scene.player().and_then(|(pos, _, _)| {
                let w = scene.world()?;
                let desc = w.main_actor.map(|a| w.describe(a)).unwrap_or_default();
                Some((pos, desc, w.controls.clone()))
            }),
            _ => None,
        };
        match info {
            // keep looking the way the free camera looks (or restore exact quicksave orbit)
            Some((pos, desc, controls)) => {
                log::info!("{}: play mode started ({desc} at {pos:.1})", self.name);
                let mut pl = Play::new(Vec3::new(self.camera.yaw.cos(), self.camera.yaw.sin(), 0.0), &controls);
                if let Some((yaw, pitch, dist)) = self.pending_quicksave_orbit.take() {
                    pl.restore_camera_orbit(yaw, pitch, dist);
                }
                self.play = Some(pl);
                self.scripted_camera = false;
                self.last_play_pos = None;
            }
            None => {
                let lang = self.language;
                self.play_note = Some((
                    t(
                        lang,
                        "Playing needs Character scripts on (Options) and a level with Rayman",
                        "Jouer nécessite les scripts de personnages activés (Options) et un niveau avec Rayman",
                        "Jugar requiere scripts de personajes activos (Opciones) y un nivel con Rayman",
                        "Giocare richiede gli script dei personaggi attivi (Opzioni) e un livello con Rayman",
                        "Zum Spielen müssen Charakter-Skripte (Optionen) aktiv sein und ein Level mit Rayman geladen sein",
                    )
                    .to_owned(),
                    Instant::now(),
                ));
            }
        }
    }

    fn stop_playing(&mut self, reason: &str) {
        self.paused = false;
        if self.play.take().is_some() {
            log::info!("{}: play mode ended ({reason}) · camera at {:.1}", self.name, self.camera.position);
            self.scripted_camera = false;
            self.skipping_cutscene = false;
            self.last_play_pos = None;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.set_first_person_look(None);
                }
            }
        }
    }

    /// Sends a gust over the camera once the level is shown (developer
    /// option, for checking the wind without input).
    pub fn request_gust(&mut self) {
        self.gust = true;
    }

    /// Splashes the water where the camera looks once the level is shown
    /// (developer option, for checking ripples without input).
    pub fn request_splash(&mut self) {
        self.splash = true;
    }

    /// The water's input for this frame.
    pub fn water_input(&mut self) -> WaterInput {
        if let State::Ready(scene) = &mut self.state {
            for d in scene.take_splash_drops() {
                self.water.splash(d);
            }
        }
        let mut input = self.water.take();
        if let State::Ready(scene) = &mut self.state {
            for d in scene.take_cauldron_drops() {
                if input.drops.len() < 16 {
                    input.drops.push(d);
                }
            }
        }
        input
    }

    /// Starts from this camera instead of the level's start (developer option).
    pub fn set_camera(&mut self, camera: FlyCamera) {
        self.camera = camera;
        self.fixed_camera = Some(camera);
    }

    /// Uploads a finished load, and reloads textures whose rework PNG changed.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, assets: &Arc<Assets>, display: &Display, audio_settings: AudioSettings, language: Language) {
        self.ambient_ripples = display.effective_ambient_ripples();
        self.calibration_brightness = display.brightness;
        self.calibration_contrast = display.contrast;
        let lang_changed = self.language != language;
        self.language = language;
        let now = Instant::now();
        let dt = self.last_update.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1);
        self.last_update = Some(now);
        if let State::Ready(scene) = &mut self.state {
            if std::mem::take(&mut self.needs_quicksave_scene_sync) {
                scene.sync_after_quicksave(queue);
            }
            if lang_changed {
                if let Some(world) = scene.world_mut() {
                    world.set_language(language.fix_name());
                }
                if let Some(audio) = &mut self.audio {
                    audio.set_language(language.lang_tag());
                }
            }
            if display.effective_ray_tracing().any() && !scene.gi_surfels_ready() {
                scene.ensure_gi_surfels(device);
            }
            scene.set_features(device, queue, renderer, display.effective_features());
            scene.set_shadows(display.effective_character_shadows());
            scene.set_lights(queue, display.effective_dynamic_lights(), display.effective_light_shadow_slots());
            scene.set_character_ai(display.character_ai);
            let is_dev_playground = self.name.eq_ignore_ascii_case(crate::render::dev_playground::DEV_PLAYGROUND_LEVEL);
            if is_dev_playground {
                if self.dev_turntable && !self.paused && !self.photo.active {
                    self.dev_turntable_angle = (self.dev_turntable_angle + dt * 0.65) % std::f32::consts::TAU;
                    scene.set_dev_turntable_yaw(self.dev_turntable_angle);
                }
            }
            let sim_dt = if self.paused
                || self.sk8_skip_prompt
                || self.active_video.is_some()
                || (self.photo.active && self.photo.frozen)
                || (is_dev_playground && !self.dev_animate)
            {
                0.0
            } else {
                dt
            };
            let fast_forward = !self.paused
                && !self.sk8_skip_prompt
                && self.active_video.is_none()
                && !self.photo.active
                && self.skipping_cutscene
                && scene.world().is_some_and(|w| w.is_cutscene_skippable());
            scene.update_characters(device, queue, sim_dt, &self.camera, fast_forward);
            let still_skippable = scene.world().is_some_and(|w| w.is_cutscene_skippable());
            if !still_skippable {
                self.skipping_cutscene = false;
            }
            let listener_underwater = scene.modern() && scene.is_point_underwater(self.camera.position);
            let env_audio = AudioEnvironment::for_level(&self.name, listener_underwater, scene.modern());
            let (player_in_water, player_water_deep) = scene
                .world()
                .and_then(|w| w.main_actor.map(|a| w.actors[a].position()))
                .map_or((false, false), |feet| {
                    scene.water_height_at(feet.truncate(), feet.z).map_or((false, false), |wh| {
                        let dz = feet.z - wh;
                        ((-1.45..=0.32).contains(&dz), dz < -0.18)
                    })
                });
            if let (Some(audio), Some(world)) = (&mut self.audio, scene.world_mut()) {
                let mut eff_audio = audio_settings;
                if self.active_video.is_some() {
                    eff_audio.muted = true;
                }
                audio.set_user_settings(eff_audio);
                audio.set_environment(env_audio);
                audio.set_player_water_state(player_in_water, player_water_deep);
                audio.update(world, self.camera.position, self.camera.right(), fast_forward);
            }
            let mut start_videos: Option<(Vec<VideoRequest>, Option<ViewAction>, usize)> = None;
            if std::mem::take(&mut self.pending_dev_stat_popups) {
                Self::push_dev_stat_popups(&mut self.stat_popups, &self.name);
            }
            self.stat_popups.retain(|p| !p.is_expired());
            if let Some(world) = scene.world_mut() {
                let gem_mask = world.game_flow.take_gem_mask();
                if gem_mask != 0 {
                    self.ach_events.gems_mask |= gem_mask;
                }
                // Drain newly discovered Matuvu / Secret / Tribelle / Cage popups.
                let new_stats = world.game_flow.take_stat_updates();
                if !new_stats.is_empty() {
                    let now = Instant::now();
                    for (i, ev) in new_stats.into_iter().enumerate() {
                        log::info!(
                            "{}: stat update {:?} ({}/{} stage, {}/{} campaign)",
                            self.name,
                            ev.kind,
                            ev.stage_found,
                            ev.stage_total,
                            ev.campaign_found,
                            ev.campaign_total,
                        );
                        if self.stat_popups.len() >= 4 {
                            self.stat_popups.remove(0);
                        }
                        self.stat_popups.push(crate::hud::StatPopup {
                            event: ev,
                            spawned: now,
                            delay_secs: i as f32 * 0.14,
                        });
                    }
                    self.ach_events.save_snapshot = Some(world.save_state().clone());
                }
                if self.play.is_some() && sim_dt > 0.0 {
                    self.stage_elapsed_secs += sim_dt as f64;
                    if matches!(self.session, PlaySession::Campaign { .. }) {
                        world.game_flow.save.play_time_secs += sim_dt as f64;
                    }
                }
                if world.sk8_skip_prompt_pending && self.play.is_some() && !self.sk8_skip_prompt && self.active_video.is_none() {
                    world.sk8_skip_prompt_pending = false;
                    self.sk8_skip_prompt = true;
                    self.sk8_skip_focus = 0;
                    log::info!("{}: Teensie Highway skip prompt opened after {} fails", self.name, world.sk8_fails);
                }
                // Persist save state when scripts update progress or request autosave (campaign mode only).
                if world.game_flow.save.dirty {
                    world.game_flow.save.dirty = false;
                    if let PlaySession::Campaign { slot, .. } = self.session {
                        let is_revisit = world.game_flow.revisit_env != 0;
                        world.sync_live_progress_to_save();
                        world.game_flow.save.record_stage_entered(&self.name, is_revisit);
                        if crate::save::write_slot_state_merged(slot, &mut world.game_flow.save) {
                            self.last_saved = Some(Instant::now());
                            self.saved_sync = Some((slot, world.game_flow.save.clone()));
                        }
                    }
                }
                // Check for script-driven map transitions (`ChangeMap`), Bink FMVs, or 2D menu calls.
                if self.pending_action.is_none() && self.active_video.is_none() {
                    if let Some(target) = world.game_flow.take_pending_map() {
                        if let Some(mut rec) = self.recorder.take() {
                            rec.note_changemap(&target);
                            match rec.finish_and_save(world) {
                                Ok((p, clip)) => log::info!(
                                    "{}: auto-saved replay on ChangeMap -> `{target}`: {} ({} frames)",
                                    self.name,
                                    p.display(),
                                    clip.frames.len()
                                ),
                                Err(e) => log::warn!("{}: failed to auto-save replay: {e}", self.name),
                            }
                        }
                        let videos = world.game_flow.take_videos_for_transition();
                        let lang_idx = world.language_index();
                        world.sync_live_progress_to_save();
                        let matched = self
                            .available_levels
                            .iter()
                            .find(|l| l.eq_ignore_ascii_case(&target))
                            .cloned();
                        let is_menu = r3_sim::campaign::is_return_to_menu_map(&target);
                        let next_action = if is_menu {
                            log::info!("{}: script requested menu map `{target}` -> returning to menu", self.name);
                            let close_save = if let PlaySession::Campaign { slot, .. } = self.session {
                                if self.name.eq_ignore_ascii_case("endgame") || self.name.eq_ignore_ascii_case("staff") {
                                    world.game_flow.save.record_stage_completed(&self.name, None, false);
                                }
                                Some((slot, world.save_state().clone()))
                            } else {
                                None
                            };
                            Some(ViewAction::Close { save: close_save })
                        } else if let Some(next_name) = matched {
                            let next_session = match self.session {
                                PlaySession::Campaign { slot, .. } => {
                                    let cur_revisit = world.game_flow.revisit_env;
                                    world.game_flow.save.record_stage_completed(&self.name, Some(&next_name), cur_revisit != 0);
                                    PlaySession::Campaign { slot, revisit_env: cur_revisit }
                                }
                                PlaySession::Sandbox => PlaySession::Sandbox,
                            };
                            let save = world.save_state().clone();
                            log::info!("{}: script ChangeMap -> `{next_name}` (session={next_session:?}, videos={})", self.name, videos.len());
                            Some(ViewAction::ChangeLevel {
                                name: next_name,
                                play: self.play.is_some(),
                                save,
                                session: next_session,
                            })
                        } else {
                            log::warn!("{}: script ChangeMap target `{target}` not found in game data", self.name);
                            None
                        };
                        if !videos.is_empty() {
                            start_videos = Some((videos, next_action, lang_idx));
                        } else {
                            self.pending_action = next_action;
                        }
                    } else {
                        let inline_vids = world.game_flow.take_inline_videos();
                        if !inline_vids.is_empty() {
                            start_videos = Some((inline_vids, None, world.language_index()));
                        } else if world.game_flow.take_reload_requested() {
                            let save = world.save_state().clone();
                            log::info!("{}: script PlayerIsDead -> reloading `{}`", self.name, self.name);
                            self.pending_action = Some(ViewAction::ChangeLevel {
                                name: self.name.clone(),
                                play: self.play.is_some(),
                                save,
                                session: self.session,
                            });
                        } else if let Some(req) = world.game_flow.take_menu_request() {
                            if matches!(req, MenuRequest::Main | MenuRequest::BonusExit) {
                                log::info!("{}: script requested {req:?} -> returning to menu", self.name);
                                world.sync_live_progress_to_save();
                                let close_save = if let PlaySession::Campaign { slot, .. } = self.session {
                                    if self.name.eq_ignore_ascii_case("endgame") || self.name.eq_ignore_ascii_case("staff") {
                                        world.game_flow.save.record_stage_completed(&self.name, None, false);
                                    }
                                    Some((slot, world.save_state().clone()))
                                } else {
                                    None
                                };
                                self.pending_action = Some(ViewAction::Close { save: close_save });
                            }
                        }
                    }
                }
            }
            if let Some((vids, after_action, lang_idx)) = start_videos {
                let mut queue: VecDeque<VideoRequest> = vids.into_iter().collect();
                let mut opened = None;
                while let Some(req) = queue.pop_front() {
                    if let Some(player) = crate::video::VideoPlayer::open(&self.data_dir, &req.filename, lang_idx, audio_settings.master) {
                        opened = Some(player);
                        break;
                    }
                }
                if let Some(player) = opened {
                    // For level-transition FMVs, drop level audio cleanly; for inline
                    // mid-level FMVs (`after_action.is_none()`), keep `AudioEngine` alive
                    // and mute it during playback so level audio resumes automatically.
                    if after_action.is_some() {
                        self.audio = None;
                    } else if let Some(audio) = &mut self.audio {
                        let mut muted = audio_settings;
                        muted.muted = true;
                        audio.set_user_settings(muted);
                    }
                    let now = Instant::now();
                    self.active_video = Some(ActiveVideo {
                        player,
                        queue,
                        after_action,
                        started: now,
                        hint_until: now + Duration::from_secs(4),
                        master_volume: audio_settings.master,
                        language_index: lang_idx,
                    });
                } else {
                    self.pending_action = after_action;
                }
            }
            if sim_dt > 0.0 {
                let wind = self.wind.as_ref().map_or(WindUniform::CALM, |w| w.uniform());
                scene.update_cloth(queue, sim_dt, self.shown.elapsed().as_secs_f32(), &wind, self.camera.position);
            }
        }
        if let State::Loading(rx) = &self.state {
            match rx.try_recv() {
                Ok(Ok(loaded)) => {
                    let want_gi = display.effective_ray_tracing().any();
                    let mut scene = LevelScene::upload_with_options(device, queue, renderer, loaded.data, want_gi);
                    self.load_progress.finish();
                    scene.set_features(device, queue, renderer, display.effective_features());
                    scene.set_shadows(display.effective_character_shadows());
                    scene.set_lights(queue, display.effective_dynamic_lights(), display.effective_light_shadow_slots());
                    scene.set_character_ai(display.character_ai);
            if self.name.eq_ignore_ascii_case(crate::render::dev_playground::DEV_PLAYGROUND_LEVEL) {
                if self.dev_turntable && !self.paused && !self.photo.active {
                    self.dev_turntable_angle = (self.dev_turntable_angle + dt * 0.65) % std::f32::consts::TAU;
                    scene.set_dev_turntable_yaw(self.dev_turntable_angle);
                }
            }
                    if let (Some(save), Some(world)) = (self.initial_save.take(), scene.world_mut()) {
                        world.load_save(save);
                        world.game_flow.revisit_env = self.session.revisit_env();
                        world.cheats = self.cheats;
                    } else if let Some(world) = scene.world_mut() {
                        world.cheats = self.cheats;
                    }
                    log::info!(
                        "{}: {} triangles ({} plants, {} pieces of cloth), {} draws ({} reflective surfaces), {} characters, graphics={}, loaded in {} ms",
                        self.name,
                        scene.triangles(),
                        scene.plant_triangles(),
                        scene.cloth_count(),
                        scene.draws.len(),
                        scene.reflective_surfaces(),
                        scene.character_count(),
                        if scene.modern() { "Remastered" } else { "Classic (2003)" },
                        loaded.took.as_millis()
                    );
                    if !scene.missing().is_empty() {
                        log::warn!("{}: textures not found: {:?}", self.name, scene.missing());
                    }
                    self.camera = self.fixed_camera.unwrap_or(loaded.camera);
                    let climate = Climates::load(&assets.rework.wind_file()).for_level(&self.name);
                    log::info!("{}: wind strength {:.2}, turbulence {:.2}", self.name, climate.strength, climate.turbulence);
                    self.wind = Some(Wind::new(wind::seed_of(&self.name), self.camera.position, climate));
                    self.audio = loaded.sound.map(|(bank, archives)| {
                        let mut engine = AudioEngine::start(&self.data_dir, bank, archives, audio_settings, self.language.lang_tag());
                        if self.background_muted {
                            engine.set_background_muted(true);
                        }
                        engine
                    });
                    if let (Some(audio), Some(world)) = (&self.audio, scene.world_mut()) {
                        audio.sync_bank_info(world);
                        world.set_language(self.language.fix_name());
                    }
                    if let Some(qs) = self.pending_quicksave.take() {
                        if let Some(world) = scene.world_mut() {
                            match world.restore_quicksave_bytes(&qs.world_bytes) {
                                Ok(()) => {
                                    // Preserve all persistent collectibles/unlocks from disk across
                                    // quickloads & pre-update quicksaves.
                                    if let Some(slot) = qs.meta.slot.filter(|&s| s < crate::save::SLOT_COUNT) {
                                        if let Some(disk_save) = crate::save::read_slot_state(slot) {
                                            world.game_flow.save.merge_persistent_progress(&disk_save);
                                        }
                                        world.backfill_stage_cages_from_global_bits();
                                        if crate::save::write_slot_state_merged(slot, &mut world.game_flow.save) {
                                            self.saved_sync = Some((slot, world.game_flow.save.clone()));
                                        }
                                    } else {
                                        world.backfill_stage_cages_from_global_bits();
                                    }
                                    world.cheats = self.cheats;
                                    world.set_language(self.language.fix_name());
                                    scene.sync_after_quicksave(queue);
                                    self.pending_quicksave_orbit = Some((
                                        qs.meta.cam_yaw,
                                        qs.meta.cam_pitch,
                                        qs.meta.cam_distance,
                                    ));
                                    self.camera.yaw = qs.meta.cam_yaw;
                                    self.camera.pitch = qs.meta.cam_pitch;
                                    let lang = self.language;
                                    let msg = format!(
                                        "{}  ·  {} ({})",
                                        t(
                                            lang,
                                            "Quicksave Loaded",
                                            "Sauvegarde rapide chargée",
                                            "Guardado rápido cargado",
                                            "Salvataggio rapido caricato",
                                            "Schnellspeicherung geladen",
                                        ),
                                        localize_stage_title(&qs.meta.level, lang),
                                        qs.meta.saved_time_display
                                    );
                                    self.set_quicksave_toast(msg, egui::Color32::from_rgb(132, 228, 255));
                                    log::info!(
                                        "{}: applied quicksave on load (saved {})",
                                        self.name,
                                        qs.meta.saved_time_display
                                    );
                                }
                                Err(e) => {
                                    log::warn!("{}: failed to apply quicksave on load: {e}", self.name);
                                    let lang = self.language;
                                    self.set_quicksave_toast(
                                        t(
                                            lang,
                                            "Could not restore quicksave",
                                            "Impossible de restaurer la sauvegarde rapide",
                                            "No se pudo restaurar el guardado rápido",
                                            "Impossibile ripristinare il salvataggio rapido",
                                            "Schnellspeicherung konnte nicht wiederhergestellt werden",
                                        ),
                                        BERRY,
                                    );
                                }
                            }
                        }
                    }
                    self.pending_hud_images = loaded.hud_images;
                    self.hud_textures.clear();
                    self.took = loaded.took;
                    self.shown = Instant::now();
                    // Pose characters and sync cloth for Frame 0 immediately so newly loaded
                    // scenes never flash 1 frame without characters, shadows, or modern VFX.
                    scene.update_characters(device, queue, 0.0, &self.camera, false);
                    let init_wind = self.wind.as_ref().map_or(WindUniform::CALM, |w| w.uniform());
                    scene.update_cloth(queue, 0.0, 0.0, &init_wind, self.camera.position);
                    self.state = State::Ready(Box::new(scene));
                }
                Ok(Err(e)) => {
                    log::error!("{}: {e}", self.name);
                    self.state = State::Failed(e);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.state = State::Failed("the loader stopped".into()),
            }
        }
        if assets.version != self.assets.version {
            // textures loaded before this point are reloaded once the level is ready
            if let State::Ready(scene) = &mut self.state {
                reload_changed(scene, device, queue, renderer, assets, &self.assets, &self.archives);
                self.assets = assets.clone();
            }
        }
        self.update_smoothed_fog(dt);
    }

    fn update_smoothed_fog(&mut self, dt: f32) {
        let Some(target) = self.scene().and_then(|s| s.fog_at(self.camera.position)) else {
            self.smoothed_fog = None;
            return;
        };
        let eye = self.camera.position;
        let cut = self.smoothed_fog.is_none() || self.last_fog_eye.distance_squared(eye) > 15.0 * 15.0 || dt <= 1e-5;
        self.last_fog_eye = eye;
        if cut {
            self.smoothed_fog = Some(target);
            return;
        }
        let cur = self.smoothed_fog.unwrap();
        let alpha = (1.0 - (-dt.min(0.1) / 0.45).exp()).clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * alpha;
        self.smoothed_fog = Some(crate::render::environment::Fog {
            color: [lerp(cur.color[0], target.color[0]), lerp(cur.color[1], target.color[1]), lerp(cur.color[2], target.color[2])],
            background: [lerp(cur.background[0], target.background[0]), lerp(cur.background[1], target.background[1]), lerp(cur.background[2], target.background[2])],
            near: lerp(cur.near, target.near),
            far: lerp(cur.far, target.far),
            blend_near: lerp(cur.blend_near, target.blend_near),
            blend_far: lerp(cur.blend_far, target.blend_far),
        });
    }

    /// Flushes any pending in-place quicksave GPU sync (`F9`) or first-person
    /// entry/exit visibility toggle immediately before `renderer.draw(...)` so
    /// the frame renders with zero 1-frame flash of pre-load poses or Rayman's head.
    pub fn sync_quicksave_if_needed(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let qs_sync = std::mem::take(&mut self.needs_quicksave_scene_sync);
        let fp_sync = std::mem::take(&mut self.needs_fp_scene_sync);
        if !qs_sync && !fp_sync {
            return;
        }
        let State::Ready(scene) = &mut self.state else { return };
        if qs_sync {
            scene.sync_after_quicksave(queue);
            self.smoothed_fog = None;
        }
        scene.update_characters(device, queue, 0.0, &self.camera, false);
    }

    /// Immediately applies a mid-frame Classic ↔ Remastered display switch
    /// before `renderer.draw(...)` so `F1` has zero-frame latency even when
    /// paused in Photo Mode.
    pub fn sync_display(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, display: &Display) {
        self.ambient_ripples = display.effective_ambient_ripples();
        self.calibration_brightness = display.brightness;
        self.calibration_contrast = display.contrast;
        let State::Ready(scene) = &mut self.state else { return };
        if display.effective_ray_tracing().any() && !scene.gi_surfels_ready() {
            scene.ensure_gi_surfels(device);
        }
        scene.set_features(device, queue, renderer, display.effective_features());
        scene.set_shadows(display.effective_character_shadows());
        scene.set_lights(queue, display.effective_dynamic_lights(), display.effective_light_shadow_slots());
        scene.set_character_ai(display.character_ai);
        scene.update_characters(device, queue, 0.0, &self.camera, false);
        let wind = self.wind.as_ref().map_or(WindUniform::CALM, |w| w.uniform());
        scene.update_cloth(queue, 0.0, self.shown.elapsed().as_secs_f32(), &wind, self.camera.position);
    }

    /// True when Photo Mode is hiding overlays or any UI-free PNG screenshot is pending.
    pub fn hide_global_hud(&self) -> bool {
        self.photo.pending_capture.is_some() || (self.photo.active && self.photo.hide_hud)
    }

    /// Draws the subtle shutter flash & `"Saved ..."` toast on frames *after* a
    /// clean UI-free PNG screenshot finishes (never baked into the saved PNG).
    fn draw_screenshot_feedback(&self, painter: &egui::Painter, screen: egui::Rect, draw_toast: bool) {
        if self.photo.pending_capture.is_some() {
            return;
        }
        if let Some(at) = self.photo.shutter_flash {
            let age = at.elapsed().as_secs_f32();
            if age < 0.20 {
                let alpha = (1.0 - age / 0.20).powi(2) * 0.34;
                painter.rect_filled(screen, 0.0, egui::Color32::WHITE.gamma_multiply(alpha));
            }
        }
        if draw_toast {
            if let Some((msg, at)) = &self.photo.saved_toast {
                let age = at.elapsed().as_secs_f32();
                if age < 3.2 {
                    let fade = (1.0 - ((age - 2.3).max(0.0) / 0.9)).clamp(0.0, 1.0);
                    let g = painter.layout_no_wrap(msg.clone(), body(13.0), EMERALD.gamma_multiply(fade));
                    let at_pos = egui::pos2(screen.center().x - g.size().x * 0.5, screen.bottom() - 18.0 - g.size().y - 8.0);
                    let bg = egui::Rect::from_min_size(at_pos, g.size()).expand2(egui::vec2(12.0, 6.0));
                    painter.rect_filled(bg, 8.0, NIGHT.gamma_multiply(0.76 * fade));
                    painter.rect_stroke(bg, 8.0, egui::Stroke::new(1.0, EMERALD.gamma_multiply(0.55 * fade)), egui::StrokeKind::Inside);
                    painter.galley(at_pos, g, EMERALD.gamma_multiply(fade));
                }
            }
        }
    }

    /// Ensures the authentic 2003 Rayman 3 HUD sprite sheets are decoded & uploaded
    /// whenever Classic HUD mode is active (reloading if original vs rework mode changes).
    fn ensure_classic_hud_textures(&mut self, ctx: &egui::Context, original_mode: bool) {
        let needs_load = match &self.classic_hud_textures {
            Some(t) => t.original_mode != original_mode,
            None => true,
        };
        if needs_load {
            self.classic_hud_textures =
                crate::hud_classic::ClassicHudTextures::load(ctx, &self.archives, &self.assets, original_mode);
        }
    }

    /// Draws the brief top-center badge after toggling Classic ↔ Remastered graphics (`F1`),
    /// animated in sync with the GPU cinematic era transition.
    fn draw_graphics_toast(&self, painter: &egui::Painter, screen: egui::Rect, lang: Language) {
        let Some((classic, at)) = self.graphics_toast else { return };
        let elapsed = at.elapsed().as_secs_f32();
        if elapsed >= 2.2 {
            return;
        }
        let fade_in = (elapsed / 0.22).clamp(0.0, 1.0);
        let fade_in_ease = 1.0 - (1.0 - fade_in).powi(3);
        let fade_out = (1.0 - ((elapsed - 1.50).max(0.0) / 0.70)).clamp(0.0, 1.0);
        let alpha = fade_in_ease * fade_out;
        let slide_y = (1.0 - fade_in_ease) * -10.0;
        let (label, accent) = if classic {
            (
                if self.using_gamepad {
                    t(
                        lang,
                        "Classic Graphics (2003)  ·  D-Pad →",
                        "Graphismes Classiques (2003)  ·  Croix →",
                        "Gráficos Clásicos (2003)  ·  Cruceta →",
                        "Grafica Classica (2003)  ·  Croce →",
                        "Klassische Grafik (2003)  ·  Steuerkreuz →",
                    )
                } else {
                    t(
                        lang,
                        "Classic Graphics (2003)  ·  F1",
                        "Graphismes Classiques (2003)  ·  F1",
                        "Gráficos Clásicos (2003)  ·  F1",
                        "Grafica Classica (2003)  ·  F1",
                        "Klassische Grafik (2003)  ·  F1",
                    )
                },
                egui::Color32::from_rgb(248, 202, 118),
            )
        } else {
            (
                if self.using_gamepad {
                    t(
                        lang,
                        "Remastered Graphics  ·  D-Pad →",
                        "Graphismes Remastered  ·  Croix →",
                        "Gráficos Remastered  ·  Cruceta →",
                        "Grafica Remastered  ·  Croce →",
                        "Remastered-Grafik  ·  Steuerkreuz →",
                    )
                } else {
                    t(
                        lang,
                        "Remastered Graphics  ·  F1",
                        "Graphismes Remastered  ·  F1",
                        "Gráficos Remastered  ·  F1",
                        "Grafica Remastered  ·  F1",
                        "Remastered-Grafik  ·  F1",
                    )
                },
                egui::Color32::from_rgb(132, 228, 255),
            )
        };
        let galley = painter.layout_no_wrap(label.to_owned(), semibold(15.0), accent.gamma_multiply(alpha));
        let pos = egui::pos2(screen.center().x - galley.size().x * 0.5, screen.min.y + 18.0 + slide_y);
        let rect = egui::Rect::from_min_size(pos, galley.size()).expand2(egui::vec2(16.0, 8.0));
        painter.rect_filled(rect, 10.0, NIGHT.gamma_multiply(0.84 * alpha));
        painter.rect_stroke(rect, 10.0, egui::Stroke::new(1.1, accent.gamma_multiply(0.62 * alpha)), egui::StrokeKind::Inside);
        // Subtle luminous transition sweep accent along the pill's bottom rim during the 0.85s morph
        let sweep = (elapsed / 0.85).clamp(0.0, 1.0);
        if sweep < 1.0 {
            let ease_s = sweep * sweep * (3.0 - 2.0 * sweep);
            let bar_w = (rect.width() - 16.0) * ease_s;
            let bar_y = rect.max.y - 2.5;
            let bar_rect = egui::Rect::from_min_max(
                egui::pos2(rect.center().x - bar_w * 0.5, bar_y - 1.0),
                egui::pos2(rect.center().x + bar_w * 0.5, bar_y + 1.0),
            );
            painter.rect_filled(bar_rect, 1.0, accent.gamma_multiply(0.9 * (1.0 - ease_s * 0.45) * alpha));
        }
        painter.galley(pos, galley, accent.gamma_multiply(alpha));
    }

    /// Draws the brief top-center status pill for Quicksave (`F5`) / Quickload (`F9`)
    /// confirmation or unavailability notice.
    fn draw_quicksave_toast(&self, painter: &egui::Painter, screen: egui::Rect) {
        let Some((msg, accent, at)) = &self.quicksave_toast else { return };
        let elapsed = at.elapsed().as_secs_f32();
        if elapsed >= 2.8 {
            return;
        }
        let fade_in = (elapsed / 0.18).clamp(0.0, 1.0);
        let fade_in_ease = 1.0 - (1.0 - fade_in).powi(3);
        let fade_out = (1.0 - ((elapsed - 2.05).max(0.0) / 0.75)).clamp(0.0, 1.0);
        let alpha = fade_in_ease * fade_out;
        let slide_y = (1.0 - fade_in_ease) * -10.0;
        let graphics_visible = self
            .graphics_toast
            .is_some_and(|(_, gt)| gt.elapsed().as_secs_f32() < 2.2);
        let base_y = if graphics_visible { 64.0 } else { 18.0 };
        let galley = painter.layout_no_wrap(msg.clone(), semibold(15.0), accent.gamma_multiply(alpha));
        let pos = egui::pos2(screen.center().x - galley.size().x * 0.5, screen.min.y + base_y + slide_y);
        let rect = egui::Rect::from_min_size(pos, galley.size()).expand2(egui::vec2(16.0, 8.0));
        painter.rect_filled(rect, 10.0, NIGHT.gamma_multiply(0.86 * alpha));
        painter.rect_stroke(
            rect,
            10.0,
            egui::Stroke::new(1.1, accent.gamma_multiply(0.68 * alpha)),
            egui::StrokeKind::Inside,
        );
        painter.galley(pos, galley, accent.gamma_multiply(alpha));
    }

    pub fn scene(&self) -> Option<&LevelScene> {
        match &self.state {
            State::Ready(s) => Some(s),
            _ => None,
        }
    }

    pub fn camera_uniform(&self, aspect: f32) -> CameraUniform {
        let fov_y = if self.photo.active {
            self.photo.fov_deg.to_radians().clamp(0.35, 1.85)
        } else {
            let zoom = self.play.as_ref().map_or(1.0, |pl| pl.fp_zoom());
            (self.camera.fov_y / zoom).clamp(0.18, 1.5)
        };
        let mut cam = FlyCamera { fov_y, ..self.camera };
        // Apply subtle non-destructive view-time camera shake (e.g. `Tower_40`
        // Phase 2 Reflux ground punch) without ever altering `self.camera` or
        // `StdCamer` so the view can never fling upward or get stuck.
        if !self.photo.active {
            if let Some((shake_off, shake_yaw, shake_pitch)) = self
                .scene()
                .and_then(|s| s.world())
                .map(|w| w.camera_shake_offset())
            {
                if shake_off.length_squared() > 0.0 || shake_yaw != 0.0 || shake_pitch != 0.0 {
                    cam.position += shake_off;
                    cam.yaw += shake_yaw;
                    cam.pitch = (cam.pitch + shake_pitch).clamp(-1.55, 1.55);
                }
            }
        }
        let p = cam.position;
        let elapsed = if self.photo.active && self.photo.frozen {
            self.photo.frozen_time
        } else {
            self.shown.elapsed().as_secs_f32()
        };
        let mut u = CameraUniform {
            view_proj: cam.view_proj(aspect).to_cols_array_2d(),
            eye: [p.x, p.y, p.z, 1.0],
            time: [elapsed, 0.0, 0.0, 0.0],
            fog_color: [0.0; 4],
            fog: [0.0; 4],
            background: [0.0, 0.0, 0.0, 1.0],
            clip: [0.0, 0.0, 0.0, -1.0],
            wind: self.wind.as_ref().map_or(WindUniform::CALM, |w| w.uniform()),
            water_boxes: [[0.0; 4]; 4],
            water_zs: [-1.0e9; 4],
            water_mask_rect: [0.0; 4],
        };
        u.set_fog(self.smoothed_fog.or_else(|| self.scene().and_then(|s| s.fog_at(p))));
        u
    }

    /// Camera controls and the overlay. Returns `(action, settings_changed)`.
    pub fn ui(&mut self, ui: &mut egui::Ui, settings: &mut Settings, dlss_available: bool, pad: GamepadFrame, controller_name: Option<&str>) -> (Option<ViewAction>, bool) {
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.1);
        self.last_frame = Some(now);
        self.frame_ms += (dt * 1000.0 - self.frame_ms) * 0.1;
        ui.ctx().request_repaint();

        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        let response = ui.interact(screen, ui.scope_id().with("view"), egui::Sense::click_and_drag());
        let mut action = None;
        let mut settings_changed = false;

        if pad.active_this_frame {
            self.using_gamepad = true;
        } else if ui.input(|i| !i.keys_down.is_empty() || i.pointer.any_down()) {
            self.using_gamepad = false;
        }

        // Keep gameplay camera vertical FOV synchronized with user Display settings
        // (Photo Mode maintains its own temporary FOV slider).
        if !self.photo.active {
            self.camera.fov_y = settings.display.fov_deg.clamp(50.0, 105.0).to_radians();
        }

        let lang = settings.language;

        if matches!(self.state, State::Loading(_)) {
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc || pad.east_pressed {
                return (Some(ViewAction::Close { save: None }), settings_changed);
            }
            let is_dev_playground = self.name.eq_ignore_ascii_case(crate::render::dev_playground::DEV_PLAYGROUND_LEVEL);
            let display_name = localize_stage_title(&self.name, lang);
            let headline = if is_dev_playground {
                "Loading Dev Model Showcase Playground…".to_owned()
            } else {
                format!(
                    "{} {display_name}…",
                    t(lang, "Loading", "Chargement de", "Cargando", "Caricamento di", "Lade")
                )
            };
            let snap = self.load_progress.snapshot();
            let stage_label = snap.stage.label(lang);
            let tip = crate::ui::loading::localized_tip(lang, self.tip_seed);
            self.loading_screen.draw(
                ui,
                &crate::ui::loading::LoadingScreenParams {
                    lang,
                    headline: &headline,
                    stage_label,
                    subtitle: tip,
                    progress: Some(snap.fraction()),
                    elapsed_secs: self.load_started.elapsed().as_secs_f32(),
                    show_cancel_hint: true,
                },
            );
            return (action, settings_changed);
        }

        // Fullscreen Bink (`.bik`) video cutscene playback (Doctor Otto/Roméo/Art Rytus, world FMVs).
        if self.active_video.is_some() {
            if ui.input(|i| settings.keybinds.quicksave.is_pressed(i)) {
                self.set_quicksave_toast(
                    t(
                        lang,
                        "Quicksave is not available during cutscenes",
                        "Sauvegarde rapide indisponible pendant les cinématiques",
                        "Guardado rápido no disponible durante cinemáticas",
                        "Salvataggio rapido non disponibile durante i filmati",
                        "Schnellspeichern in Zwischensequenzen nicht verfügbar",
                    ),
                    BERRY,
                );
            }
            if ui.input(|i| settings.keybinds.quickload.is_pressed(i)) {
                if let Some(ql) = self.attempt_quickload(lang) {
                    return (Some(ql), settings_changed);
                }
            }
            let vid_action = self.video_cutscene_frame(ui, pad, controller_name, lang);
            self.draw_quicksave_toast(&painter, screen);
            return (vid_action, settings_changed);
        }

        // Global in-game Quicksave & Quickload bindings (suppressed while capturing a new keybind).
        if self.rebinding_action.is_none() {
            if ui.input(|i| settings.keybinds.quicksave.is_pressed(i)) {
                self.attempt_quicksave(lang);
            }
            if ui.input(|i| settings.keybinds.quickload.is_pressed(i)) {
                if let Some(ql) = self.attempt_quickload(lang) {
                    return (Some(ql), settings_changed);
                }
            }
        }

        // Global in-game Classic (2003) ↔ Remastered graphics toggle (`F1` / D-Pad Right)
        // works seamlessly in Play mode, Free camera mode, and Photo Mode.
        let pad_graphics = !self.paused && !self.sk8_skip_prompt && pad.dpad_right_pressed;
        if (self.rebinding_action.is_none() && ui.input(|i| i.key_pressed(Key::F1))) || pad_graphics {
            settings.display.classic_graphics = !settings.display.classic_graphics;
            self.graphics_toast = Some((settings.display.classic_graphics, Instant::now()));
            self.ach_events.toggled_classic = true;
            settings_changed = true;
            log::info!(
                "{}: graphics toggled to {}",
                self.name,
                if settings.display.classic_graphics { "Classic (2003)" } else { "Remastered" }
            );
        }

        // Global in-game Classic (2003) ↔ Remastered UI/HUD toggle (`F2`)
        if self.rebinding_action.is_none() && ui.input(|i| i.key_pressed(Key::F2)) {
            let next_classic = !settings.display.effective_classic_hud();
            settings.display.hud_style = if next_classic {
                crate::settings::HudStyle::Classic
            } else {
                crate::settings::HudStyle::Modern
            };
            self.set_quicksave_toast(
                if next_classic {
                    t(
                        lang,
                        "Classic 2003 UI  ·  F2",
                        "Interface Classique 2003  ·  F2",
                        "Interfaz Clásica 2003  ·  F2",
                        "Interfaccia Classica 2003  ·  F2",
                        "Klassische 2003-UI  ·  F2",
                    )
                } else {
                    t(
                        lang,
                        "Remastered UI  ·  F2",
                        "Interface Remastered  ·  F2",
                        "Interfaz Remastered  ·  F2",
                        "Interfaccia Remastered  ·  F2",
                        "Remastered-UI  ·  F2",
                    )
                },
                if next_classic {
                    egui::Color32::from_rgb(248, 202, 118)
                } else {
                    egui::Color32::from_rgb(132, 228, 255)
                },
            );
            settings_changed = true;
            log::info!("{}: HUD style toggled via F2 to {}", self.name, if next_classic { "Classic (2003)" } else { "Remastered" });
        }

        // Global in-game clean UI-free PNG screenshot (`F12`) works in Play Mode,
        // Free Camera, and Photo Mode (`main.rs` captures before `egui` renders).
        if self.is_ready_for_screenshot() && ui.input(|i| i.key_pressed(Key::F12)) {
            self.queue_photo_capture();
        }

        // Global in-game Modern Lighting / RT Global Illumination live A/B toggle (`F4`)
        if self.rebinding_action.is_none() && ui.input(|i| i.key_pressed(Key::F4)) {
            if !settings.display.classic_graphics {
                settings.display.rt_gi = !settings.display.rt_gi;
                let on = settings.display.rt_gi;
                if on {
                    settings.display.modern_lighting = true;
                } else if !settings.display.rt_shadows && !settings.display.rt_reflections {
                    settings.display.modern_lighting = false;
                }
                self.set_quicksave_toast(
                    if on {
                        t(
                            lang,
                            "RT Global Illumination: ON  ·  F4",
                            "Illumination globale RT : ACTIVÉE  ·  F4",
                            "Iluminación global RT: SÍ  ·  F4",
                            "Illuminazione globale RT: ATTIVA  ·  F4",
                            "RT-Globalbeleuchtung: EIN  ·  F4",
                        )
                    } else {
                        t(
                            lang,
                            "RT Global Illumination: OFF  ·  F4",
                            "Illumination globale RT : DÉSACTIVÉE  ·  F4",
                            "Iluminación global RT: NO  ·  F4",
                            "Illuminazione globale RT: DISATTIVA  ·  F4",
                            "RT-Globalbeleuchtung: AUS  ·  F4",
                        )
                    },
                    if on { EMERALD } else { egui::Color32::from_rgb(180, 198, 224) },
                );
                settings_changed = true;
                log::info!("{}: RT Global Illumination toggled {}", self.name, if on { "ON" } else { "OFF" });
            } else {
                self.set_quicksave_toast(
                    t(
                        lang,
                        "Modern lighting is off in Classic 2003 mode (F1)",
                        "L'éclairage moderne est désactivé en Classique 2003 (F1)",
                        "La iluminación moderna está desactivada en Clásico 2003 (F1)",
                        "L'illuminazione moderna è disattiva in Classico 2003 (F1)",
                        "Moderne Beleuchtung ist im Klassisch-2003-Modus aus (F1)",
                    ),
                    egui::Color32::from_rgb(248, 202, 118),
                );
            }
        }

        // Read configurable keyboard bindings + mouse & arrow fallbacks
        let kb = settings.keybinds;
        let keys = ui.input(|i| {
            let right = kb.move_right.is_down(i) || i.key_down(Key::ArrowRight);
            let left = kb.move_left.is_down(i) || i.key_down(Key::ArrowLeft);
            let fwd = kb.move_forward.is_down(i) || i.key_down(Key::ArrowUp);
            let back = kb.move_back.is_down(i) || i.key_down(Key::ArrowDown);
            let crouch_default_ctrl = kb.crouch == BindKey::C
                && kb.strafe != BindKey::Ctrl
                && kb.sneak != BindKey::Ctrl
                && kb.jump != BindKey::Ctrl
                && i.modifiers.ctrl;
            let grimace_default_v = kb.grimace == BindKey::G && i.key_down(Key::V);
            let keys = Keys {
                move_axis: [right as i32 as f32 - left as i32 as f32, fwd as i32 as f32 - back as i32 as f32],
                jump: kb.jump.is_down(i),
                shoot: i.pointer.primary_down() || kb.shoot.is_down(i),
                strafe: i.pointer.secondary_down() || kb.strafe.is_down(i),
                crouch: kb.crouch.is_down(i) || crouch_default_ctrl,
                walk: kb.sneak.is_down(i),
                grimace: kb.grimace.is_down(i) || grimace_default_v,
                look: i.pointer.middle_down() || kb.look.is_down(i),
                confirm: i.key_down(Key::Enter),
                back: i.key_down(Key::Backspace),
            };
            (keys, i.key_pressed(Key::P), i.modifiers.shift)
        });
        let (mut keys, play_key, shift) = (keys.0, keys.1, keys.2);
        if pad.connected {
            let kb_len = keys.move_axis[0].hypot(keys.move_axis[1]);
            let pad_len = pad.left_stick[0].hypot(pad.left_stick[1]);
            if pad_len > kb_len {
                keys.move_axis = pad.left_stick;
            }
            keys.jump |= pad.jump;
            keys.shoot |= pad.shoot;
            keys.strafe |= pad.strafe;
            keys.crouch |= pad.crouch;
            keys.grimace |= pad.grimace;
            keys.look |= pad.look;
            keys.confirm |= pad.south_pressed;
            keys.back |= pad.east_pressed;
        }
        if let Some(stick) = self.held_stick {
            keys.move_axis = stick;
        }
        let shown = self.shown.elapsed().as_secs_f32();
        let tap = shown.fract() < 0.1;
        let [jump, shoot, strafe, crouch, walk, grimace] = self.held_buttons.map(|p| match p {
            Press::Off => false,
            Press::Held => true,
            Press::HeldFrom(t) => shown >= t,
            Press::Tapped => tap,
        });
        keys.jump |= jump;
        keys.shoot |= shoot;
        keys.strafe |= strafe;
        keys.crouch |= crouch;
        keys.walk |= walk;
        keys.grimace |= grimace;
        let photo_key_pressed = self.rebinding_action.is_none() && ui.input(|i| i.key_pressed(Key::F6));
        let pad_photo = !self.paused && pad.select_pressed;
        if matches!(self.state, State::Ready(_)) && (photo_key_pressed || pad_photo || std::mem::take(&mut self.photo.requested)) {
            self.toggle_photo_mode();
        }
        if self.photo.active {
            let (photo_action, photo_display_changed) = self.photo_frame(ui, dt, response, &mut settings.display, pad, settings.controller.camera_sensitivity, lang);
            return (photo_action, settings_changed || photo_display_changed);
        }
        let requested = matches!(self.state, State::Ready(_)) && std::mem::take(&mut self.play_requested);
        let pad_free_cam = !self.paused && !self.sk8_skip_prompt && pad.dpad_left_pressed;
        let toggle_free_cam = play_key || pad_free_cam;
        if (toggle_free_cam || requested) && self.play.is_none() {
            let here = if requested { std::mem::take(&mut self.play_here_requested) } else { shift };
            if !here || self.bring_player_to(self.camera.position) {
                self.start_playing();
                if std::mem::take(&mut self.pause_requested) {
                    self.paused = true;
                }
            }
        } else if toggle_free_cam {
            self.stop_playing(if pad_free_cam { "pressed D-Pad Left" } else { "pressed P" });
        }
        if self.play.is_some() {
            let (play_action, play_settings_changed) = self.play_frame(ui, dt, keys, settings, dlss_available, pad, controller_name);
            let fg = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("screenshot_feedback"),
            ));
            self.draw_screenshot_feedback(&fg, screen, true);
            return (play_action, settings_changed || play_settings_changed);
        }
        let (mut input, fast, wheel, esc, splash_key, gust_key) = ui.input(|i| {
            let axis = |pos: &[Key], neg: &[Key]| {
                let down = |ks: &[Key]| ks.iter().any(|k| i.key_down(*k));
                down(pos) as i32 as f32 - down(neg) as i32 as f32
            };
            let input = Vec3::new(
                axis(&[Key::D, Key::ArrowRight], &[Key::A, Key::ArrowLeft]),
                axis(&[Key::W, Key::ArrowUp], &[Key::S, Key::ArrowDown]),
                axis(&[Key::E, Key::Space], &[Key::Q]),
            );
            (input, i.modifiers.shift, i.smooth_scroll_delta().y, i.key_pressed(Key::Escape), i.key_pressed(Key::F), i.key_pressed(Key::G))
        });
        if pad.connected {
            if input.x == 0.0 {
                input.x = pad.left_stick[0];
            }
            if input.y == 0.0 {
                input.y = pad.left_stick[1];
            }
            if input.z == 0.0 {
                input.z = pad.zoom_in - pad.zoom_out;
            }
            if pad.right_stick != [0.0, 0.0] {
                let sens = 680.0 * settings.controller.camera_sensitivity.clamp(0.4, 2.2) * dt;
                let y_sign = if settings.controller.invert_y { 1.0 } else { -1.0 };
                self.camera.look(pad.right_stick[0] * sens, pad.right_stick[1] * sens * y_sign);
            }
            let dpad_speed = (pad.dpad_up as i8) - (pad.dpad_down as i8);
            if dpad_speed != 0 {
                self.camera.speed = (self.camera.speed * (1.0 + dpad_speed as f32 * 1.6 * dt)).clamp(1.0, 400.0);
            }
        }
        self.camera.fly(input, dt, fast || pad.shoot);
        if let State::Ready(scene) = &mut self.state {
            let splash = std::mem::take(&mut self.splash) || splash_key;
            if let Some(hit) = self.water.update(scene, self.camera.position, self.camera.forward(), dt, splash, self.ambient_ripples, None) {
                scene.trigger_water_splash(hit, Vec3::ZERO, Vec3::Z, 1.15, false);
            }
            for ev in self.water.take_sounds() {
                if let Some(audio) = &mut self.audio {
                    audio.play_water_sound(ev);
                }
            }
        }
        if let Some(wind) = &mut self.wind {
            wind.update(dt, self.camera.position);
            if std::mem::take(&mut self.gust) || gust_key {
                wind.gust_now(self.camera.position);
            }
        }
        if esc || pad.start_pressed || pad.east_pressed {
            let close_save = if let PlaySession::Campaign { slot, .. } = self.session {
                if let State::Ready(scene) = &mut self.state {
                    if let Some(world) = scene.world_mut() {
                        world.sync_live_progress_to_save();
                        Some((slot, world.save_state().clone()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            action = Some(ViewAction::Close { save: close_save });
        }
        if response.dragged() {
            let d = response.drag_delta();
            self.camera.look(d.x, d.y);
        }
        if wheel != 0.0 {
            self.camera.speed = (self.camera.speed * (1.0 + wheel * 0.002)).clamp(1.0, 400.0);
        }

        // overlay
        let is_dev_playground = self.name.eq_ignore_ascii_case(crate::render::dev_playground::DEV_PLAYGROUND_LEVEL);
        let pad_kind = pad.kind;
        let pad = 18.0;
        let display_name = localize_stage_title(&self.name, lang);
        let title = match &self.state {
            State::Loading(_) => {
                if is_dev_playground {
                    "Loading Dev Model Showcase Playground…".to_owned()
                } else {
                    format!(
                        "{} {display_name}…",
                        t(lang, "Loading", "Chargement de", "Cargando", "Caricamento di", "Lade")
                    )
                }
            }
            State::Ready(_) => {
                if is_dev_playground {
                    "Dev Model Showcase Playground".to_owned()
                } else {
                    display_name
                }
            }
            State::Failed(_) => format!(
                "{display_name} {}",
                t(
                    lang,
                    "could not be loaded",
                    "n'a pas pu être chargé",
                    "no se pudo cargar",
                    "non può essere caricato",
                    "konnte nicht geladen werden",
                )
            ),
        };
        let mut lines = Vec::new();
        if let Some((note, at)) = &self.play_note {
            if at.elapsed().as_secs_f32() < 4.0 {
                lines.push(note.clone());
            }
        }
        match &self.state {
            State::Ready(scene) => {
                let p = self.camera.position;
                lines.push(format!(
                    "{} triangles · loaded in {} ms · {:.1} ms a frame",
                    group_digits(scene.triangles()),
                    self.took.as_millis(),
                    self.frame_ms
                ));
                lines.push(format!(
                    "Camera {:.1}, {:.1}, {:.1} · facing {:.0}°, {:.0}° · speed {:.0}",
                    p.x,
                    p.y,
                    p.z,
                    self.camera.yaw.to_degrees().rem_euclid(360.0),
                    self.camera.pitch.to_degrees(),
                    self.camera.speed
                ));
                if let Some(w) = &self.wind {
                    let (angle, strength) = w.describe();
                    lines.push(if w.blows() {
                        format!("Wind from {:.0}° · strength {:.0}% · {} gusts", angle, strength * 100.0, w.gust_count())
                    } else {
                        "No wind here".to_owned()
                    });
                }
                if let Some(world) = scene.world() {
                    let minds = world.actors.iter().filter(|a| a.mind.is_some()).count();
                    lines.push(format!("Scene: {minds} active characters · {} moving objects", scene.mover_count()));
                }
                if !scene.missing().is_empty() {
                    lines.push(format!("{} textures not found", scene.missing().len()));
                }
            }
            State::Failed(e) => lines.push(e.clone()),
            State::Loading(_) => {}
        }
        // text on a dark backdrop, readable over bright skies
        let backdrop = NIGHT.gamma_multiply(0.72);
        let panel = |pos: egui::Pos2, galleys: Vec<(std::sync::Arc<egui::Galley>, f32)>| {
            let height: f32 = galleys.iter().map(|(g, gap)| g.size().y + gap).sum();
            let width = galleys.iter().map(|(g, _)| g.size().x).fold(0.0, f32::max);
            let rect = egui::Rect::from_min_size(pos, egui::vec2(width, height)).expand2(egui::vec2(12.0, 8.0));
            painter.rect_filled(rect, 10.0, backdrop);
            let mut y = pos.y;
            for (g, gap) in galleys {
                let h = g.size().y;
                painter.galley(egui::pos2(pos.x, y), g, MIST);
                y += h + gap;
            }
        };
        let mut top = vec![(painter.layout_no_wrap(title, display(30.0), MIST), 4.0)];
        top.extend(lines.into_iter().map(|l| (painter.layout_no_wrap(l, body(14.0), LILAC), 2.0)));
        panel(screen.left_top() + egui::vec2(pad + 12.0, pad + 8.0), top);
        let hint = if is_dev_playground {
            "Drag to look · WASD move · E/Q up/down · [ / ] prev/next model · M updated models · F1 classic · F2 UI · T spin · F6 photo · Esc back"
        } else if self.using_gamepad {
            let ps = pad_kind == ControllerKind::PlayStation;
            if ps {
                t(
                    lang,
                    "Free Camera · L-Stick move · R-Stick look · R1/L1 up/down · Square fast · D-Pad ↑↓ speed · D-Pad ← play Rayman · D-Pad → graphics · Create photo · Options back",
                    "Caméra libre · Stick G bouger · Stick D vue · R1/L1 haut/bas · Carré rapide · Croix ↑↓ vitesse · ← jouer · → graphismes · Create photo · Options retour",
                    "Cámara libre · Stick I mover · Stick D vista · R1/L1 subir/bajar · Cuadrado rápido · Cruceta ↑↓ vel. · ← jugar · → gráficos · Create foto · Options volver",
                    "Telecamera libera · Stick S muovi · Stick D visuale · R1/L1 su/giù · Quadrato veloce · Croce ↑↓ vel. · ← gioca · → grafica · Create foto · Options indietro",
                    "Freie Kamera · L-Stick bewegen · R-Stick umsehen · R1/L1 hoch/runter · Quadrat schnell · Steuerkreuz ↑↓ Tempo · ← Spielen · → Grafik · Create Foto · Options zurück",
                )
            } else {
                t(
                    lang,
                    "Free Camera · L-Stick move · R-Stick look · RB/LB up/down · X fast · D-Pad ↑↓ speed · D-Pad ← play Rayman · D-Pad → graphics · View photo · Menu back",
                    "Caméra libre · Stick G bouger · Stick D vue · RB/LB haut/bas · X rapide · Croix ↑↓ vitesse · ← jouer · → graphismes · Vue photo · Menu retour",
                    "Cámara libre · Stick I mover · Stick D vista · RB/LB subir/bajar · X rápido · Cruceta ↑↓ vel. · ← jugar · → gráficos · Vista foto · Menú volver",
                    "Telecamera libera · Stick S muovi · Stick D visuale · RB/LB su/giù · X veloce · Croce ↑↓ vel. · ← gioca · → grafica · Visualizza foto · Menu indietro",
                    "Freie Kamera · L-Stick bewegen · R-Stick umsehen · RB/LB hoch/runter · X schnell · Steuerkreuz ↑↓ Tempo · ← Spielen · → Grafik · Ansicht Foto · Menü zurück",
                )
            }
        } else {
            t(
                lang,
                "Drag to look · WASD to move · E and Q up and down · Shift faster · wheel sets speed · F splash · G gust · F1 graphics · F2 UI · F6 photo · P play Rayman · Esc back",
                "Glisser vue · ZQSD/WASD bouger · E/Q haut/bas · Maj rapide · Molette vitesse · F eau · G vent · F1 graphismes · F2 UI · F6 photo · P jouer · Échap retour",
                "Arrastrar vista · WASD mover · E/Q subir/bajar · Mayús rápido · Rueda vel. · F agua · G viento · F1 gráficos · F2 UI · F6 foto · P jugar · Esc volver",
                "Trascina visuale · WASD muovi · E/Q su/giù · Maiusc veloce · Rotella vel. · F acqua · G vento · F1 grafica · F2 UI · F6 foto · P gioca · Esc indietro",
                "Ziehen umsehen · WASD bewegen · E/Q hoch/runter · Shift schnell · Mausrad Tempo · F Wasser · G Wind · F1 Grafik · F2 UI · F6 Foto · P spielen · Esc zurück",
            )
        };
        let hint = painter.layout_no_wrap(hint.to_owned(), body(14.0), LILAC);
        let at = screen.left_bottom() + egui::vec2(pad + 12.0, -pad - 8.0 - hint.size().y);
        panel(at, vec![(hint, 0.0)]);
        if is_dev_playground {
            if self.draw_dev_playground_hud(ui, &painter, screen, settings) {
                settings_changed = true;
            }
        }
        self.draw_graphics_toast(&painter, screen, lang);
        self.draw_quicksave_toast(&painter, screen);
        self.draw_screenshot_feedback(&painter, screen, true);
        if !self.pending_hud_images.is_empty() {
            let ctx = ui.ctx();
            for (ptr, img) in self.pending_hud_images.drain() {
                let color = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let handle = ctx.load_texture(format!("hud_ago_{ptr}"), color, egui::TextureOptions::LINEAR);
                self.hud_textures.insert(ptr, handle);
            }
        }
        let classic_hud_on = settings.display.effective_classic_hud();
        if classic_hud_on {
            self.ensure_classic_hud_textures(ui.ctx(), settings.display.classic_graphics);
        }
        if let State::Ready(scene) = &self.state {
            if let Some(world) = scene.world() {
                let hud = world.hud_snapshot();
                if classic_hud_on {
                    self.classic_hud_anim.step(&hud, (self.frame_ms / 1000.0).clamp(0.001, 0.05));
                }
                let toast = self.last_saved.map_or(0.0, |t| (1.0 - (t.elapsed().as_secs_f32() - 1.5).max(0.0) / 0.8).clamp(0.0, 1.0));
                let aspect = screen.width() / screen.height().max(1.0);
                let vp = self.camera.view_proj(aspect);
                let classic_arg = if classic_hud_on {
                    self.classic_hud_textures.as_ref().map(|t| (t, &self.classic_hud_anim))
                } else {
                    None
                };
                let hud_opts = crate::hud::HudOptions {
                    safe_zone: settings.display.hud_safe_zone,
                    speedrun: None,
                };
                crate::hud::draw(&painter, screen, &hud, false, world.cinemascope, toast, None, None, &self.hud_textures, Some(vp), classic_arg, lang, &hud_opts);
                if !world.cinemascope && !scene.secret_finder_targets().is_empty() {
                    crate::hud::draw_secret_finder_guides(
                        &painter,
                        screen,
                        scene.secret_finder_targets(),
                        self.camera.position,
                        vp,
                        scene.elapsed(),
                        lang,
                    );
                }
                if !self.stat_popups.is_empty() {
                    let safe_frame = crate::hud::hud_safe_rect(screen, settings.display.hud_safe_zone);
                    crate::hud::draw_stat_popups(&painter, safe_frame, &self.stat_popups, &hud, false, world.cinemascope, classic_hud_on, lang);
                    ui.ctx().request_repaint();
                }
            }
        }
        (self.pending_action.take().or(action), settings_changed)
    }

    /// Draws the interactive Model Showcase Inspector HUD and floating pedestal
    /// labels inside the BeamNG-style Dev Test Map. Returns `true` if settings changed.
    fn draw_dev_playground_hud(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        screen: egui::Rect,
        settings: &mut Settings,
    ) -> bool {
        use crate::render::dev_playground::{ShowcaseCategory, UpgradeStatus};

        let mut settings_changed = false;
        let items: Vec<crate::render::dev_playground::DevShowcaseItem> = match &self.state {
            State::Ready(scene) => scene.dev_showcase().to_vec(),
            _ => return false,
        };
        if items.is_empty() {
            return false;
        }

        // Hotkeys: M = toggle Updated Models, T = toggle turntable spin, [ / ] = jump bay
        let (key_m, key_t, key_prev, key_next) = ui.input(|i| {
            (
                i.key_pressed(Key::M),
                i.key_pressed(Key::T),
                i.key_pressed(Key::OpenBracket) || i.key_pressed(Key::PageUp),
                i.key_pressed(Key::CloseBracket) || i.key_pressed(Key::PageDown),
            )
        });
        if key_m {
            settings.display.updated_models = !settings.display.updated_models;
            if settings.display.classic_graphics && settings.display.updated_models {
                settings.display.classic_graphics = false;
            }
            settings_changed = true;
        }
        if key_t {
            self.dev_turntable = !self.dev_turntable;
        }

        let mut jump_to: Option<usize> = None;
        if key_prev {
            jump_to = Some((self.dev_selected_bay + items.len() - 1) % items.len());
        } else if key_next {
            jump_to = Some((self.dev_selected_bay + 1) % items.len());
        }

        // Automatically track whichever pedestal the user flies to across all rows —
        // staying locked on the explicitly jumped bay until the camera actually moves
        // so tall models whose angled `inspect_eye` sits slightly off-center never snap
        // the selection backwards and jam `[` / `]` cycling!
        let cam_moved = self
            .dev_locked_cam_pos
            .map_or(true, |p| self.camera.position.distance_squared(p) > 0.04);
        if jump_to.is_none() && cam_moved {
            self.dev_locked_cam_pos = None;
            if let Some(idx) = crate::render::dev_playground::pick_bay_for_camera(
                self.camera.position,
                self.camera.forward(),
                &items,
            ) {
                self.dev_selected_bay = idx;
            }
        }

        // Floating projected screen-space bay labels above nearby pedestals (keep focus row crisp
        // and show close neighbors without cluttering the view with far-away rows behind walls).
        let active_row = items[self.dev_selected_bay.min(items.len() - 1)].row;
        if self.dev_show_labels {
            let aspect = screen.width() / screen.height().max(1.0);
            let vp = self.camera.view_proj(aspect);
            for (idx, item) in items.iter().enumerate() {
                let d2 = self.camera.position.distance_squared(item.focus);
                let max_d = if item.row == active_row {
                    (item.size.length() * 2.2).clamp(38.0, 150.0)
                } else {
                    24.0
                };
                if d2 > max_d * max_d {
                    continue;
                }
                let world_pt = Vec3::new(item.pad_center.x, item.pad_center.y, (item.top_z + 0.32).max(1.25));
                let clip = vp * world_pt.extend(1.0);
                if clip.w <= 0.1 {
                    continue;
                }
                let ndc = clip.truncate() / clip.w;
                if ndc.x.abs() > 1.05 || ndc.y.abs() > 1.05 || ndc.z < 0.0 || ndc.z > 1.0 {
                    continue;
                }
                let sx = screen.min.x + (ndc.x * 0.5 + 0.5) * screen.width();
                let sy = screen.min.y + (0.5 - ndc.y * 0.5) * screen.height();
                let dot_col = match item.status {
                    UpgradeStatus::BuiltIn => EMERALD,
                    UpgradeStatus::CustomObj => egui::Color32::from_rgb(92, 220, 255),
                    UpgradeStatus::Original2003 => ACCENT,
                };
                let label = format!("#{:02} {}", item.bay, item.title);
                let galley = painter.layout_no_wrap(label, semibold(12.5), MIST);
                let pill_w = galley.size().x + 24.0;
                let pill_h = galley.size().y + 8.0;
                let pill = egui::Rect::from_center_size(egui::pos2(sx, sy), egui::vec2(pill_w, pill_h));
                let active = idx == self.dev_selected_bay;
                painter.rect_filled(pill, 6.0, NIGHT.gamma_multiply(if active { 0.88 } else { 0.68 }));
                painter.rect_stroke(
                    pill,
                    6.0,
                    egui::Stroke::new(if active { 1.5 } else { 1.0 }, if active { dot_col } else { DUSK_HI }),
                    egui::StrokeKind::Inside,
                );
                painter.circle_filled(egui::pos2(pill.min.x + 9.0, pill.center().y), 3.8, dot_col);
                painter.galley(egui::pos2(pill.min.x + 17.0, pill.min.y + 4.0), galley, MIST);
            }
        }

        // Sleek top-center Interactive Model Inspector Card (cleanly over the open studio sky,
        // keeping the entire BeamNG floor measurement grid and bottom hint strip 100% unobstructed!)
        let active_idx = self.dev_selected_bay.min(items.len() - 1);
        let item = &items[active_idx];
        let total_rows = items.iter().map(|i| i.row).max().unwrap_or(1);
        let card_w = (screen.width() - 480.0).clamp(660.0, 1260.0);
        let card_h = 188.0;
        let card_rect = egui::Rect::from_min_size(
            egui::pos2(screen.center().x - card_w * 0.5, screen.min.y + 16.0),
            egui::vec2(card_w, card_h),
        );
        let mut reset_spin = false;
        let mut reset_cam = false;
        let mut overview_cam = false;

        ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
            egui::Frame::NONE
                .fill(NIGHT.gamma_multiply(0.86))
                .stroke(egui::Stroke::new(1.2, DUSK_HI))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.set_width(card_w - 32.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "#{:02} / {:02}  [Row {}/{}]  {}",
                                item.bay,
                                items.len(),
                                item.row,
                                total_rows,
                                item.title
                            ))
                            .font(semibold(16.5))
                            .color(MIST),
                        );
                        let (badge_col, badge_txt) = match item.status {
                            UpgradeStatus::BuiltIn => (EMERALD, item.status.label()),
                            UpgradeStatus::CustomObj => (egui::Color32::from_rgb(92, 220, 255), item.status.label()),
                            UpgradeStatus::Original2003 => (ACCENT, item.status.label()),
                        };
                        egui::Frame::NONE
                            .fill(badge_col.gamma_multiply(0.18))
                            .stroke(egui::Stroke::new(1.0, badge_col.gamma_multiply(0.7)))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(badge_txt).font(semibold(11.5)).color(badge_col));
                            });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{:.2}×{:.2}×{:.2} m",
                                    item.size.x, item.size.y, item.size.z
                                ))
                                .font(semibold(12.5))
                                .color(LILAC),
                            );
                        });
                    });
                    let hash_txt = if item.content_hash != 0 {
                        format!(" · hash {:08x}", item.content_hash)
                    } else {
                        String::new()
                    };
                    let tris_txt = if item.modern_tris != item.orig_tris {
                        format!("{} → {} tris", group_digits(item.orig_tris), group_digits(item.modern_tris))
                    } else {
                        format!("{} tris", group_digits(item.orig_tris))
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} ({}){} · {} · {}",
                            item.subtitle, item.internal_name, item.donor_level, hash_txt, tris_txt, item.usage_note
                        ))
                        .font(body(12.5))
                        .color(LILAC),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("← Prev [").clicked() {
                            jump_to = Some((active_idx + items.len() - 1) % items.len());
                        }
                        if ui.button("Next ] →").clicked() {
                            jump_to = Some((active_idx + 1) % items.len());
                        }
                        ui.separator();
                        for cat in ShowcaseCategory::ALL {
                            if let Some(first_idx) = items.iter().position(|x| x.category == cat) {
                                let active_cat = item.category == cat;
                                let row_num = cat.row_index() + 1;
                                let btn = egui::Button::new(
                                    egui::RichText::new(format!("R{row_num}: {}", cat.label()))
                                        .font(semibold(12.0))
                                        .color(if active_cat { NIGHT } else { MIST }),
                                )
                                .fill(if active_cat { ACCENT } else { DUSK });
                                if ui.add(btn).clicked() {
                                    jump_to = Some(first_idx);
                                }
                            }
                        }
                        if ui.button("Overview").clicked() {
                            overview_cam = true;
                        }
                        ui.separator();
                        let um_on = settings.display.effective_updated_models();
                        let um_btn = egui::Button::new(
                            egui::RichText::new(if um_on { "Modern Models: ON (M)" } else { "Modern Models: OFF (M)" })
                                .font(semibold(12.0))
                                .color(if um_on { NIGHT } else { MIST }),
                        )
                        .fill(if um_on { EMERALD } else { DUSK });
                        if ui.add(um_btn).clicked() {
                            settings.display.updated_models = !settings.display.updated_models;
                            if settings.display.classic_graphics && settings.display.updated_models {
                                settings.display.classic_graphics = false;
                            }
                            settings_changed = true;
                        }
                        let cl_on = settings.display.classic_graphics;
                        let cl_btn = egui::Button::new(
                            egui::RichText::new(if cl_on { "Classic 2003 (F1)" } else { "Remastered (F1)" })
                                .font(semibold(12.0))
                                .color(if cl_on { NIGHT } else { MIST }),
                        )
                        .fill(if cl_on { ACCENT } else { DUSK });
                        if ui.add(cl_btn).clicked() {
                            settings.display.classic_graphics = !settings.display.classic_graphics;
                            self.graphics_toast = Some((settings.display.classic_graphics, Instant::now()));
                            settings_changed = true;
                        }
                        let spin_btn = egui::Button::new(
                            egui::RichText::new(if self.dev_turntable { "Spin: ON (T)" } else { "Spin (T)" })
                                .font(semibold(12.0))
                                .color(if self.dev_turntable { NIGHT } else { MIST }),
                        )
                        .fill(if self.dev_turntable { ACCENT } else { DUSK });
                        if ui.add(spin_btn).clicked() {
                            self.dev_turntable = !self.dev_turntable;
                        }
                        if self.dev_turntable_angle.abs() > 0.01 && ui.button("0°").clicked() {
                            reset_spin = true;
                        }
                        if ui.button(if self.dev_animate { "Anim: ON" } else { "Anim: OFF" }).clicked() {
                            self.dev_animate = !self.dev_animate;
                        }
                        if ui.button(if self.dev_show_labels { "Labels: ON" } else { "Labels: OFF" }).clicked() {
                            self.dev_show_labels = !self.dev_show_labels;
                        }
                        if ui.button("Frame").clicked() {
                            reset_cam = true;
                        }
                    });
                });
        });

        if reset_spin {
            self.dev_turntable = false;
            self.dev_turntable_angle = 0.0;
            if let State::Ready(scene) = &mut self.state {
                scene.set_dev_turntable_yaw(0.0);
            }
        }
        let target_bay = jump_to.or(reset_cam.then_some(active_idx));
        if overview_cam {
            let max_y = items.iter().map(|i| i.pad_center.y).fold(0.0f32, f32::max);
            let max_x = items.iter().map(|i| i.pad_center.x).fold(20.0f32, f32::max);
            let eye = Vec3::new(-18.0, -32.0, 42.0);
            let tgt = Vec3::new(max_x * 0.32, max_y * 0.45, 4.0);
            let dir = (tgt - eye).normalize_or(Vec3::Y);
            self.camera = FlyCamera::new(eye, dir.y.atan2(dir.x), dir.z.clamp(-0.99, 0.99).asin());
            self.dev_locked_cam_pos = Some(eye);
        } else if let Some(idx) = target_bay {
            self.dev_selected_bay = idx;
            let tgt = &items[idx];
            let dir = (tgt.focus - tgt.inspect_eye).normalize_or(Vec3::Y);
            self.camera = FlyCamera::new(tgt.inspect_eye, dir.y.atan2(dir.x), dir.z.clamp(-0.99, 0.99).asin());
            self.dev_locked_cam_pos = Some(tgt.inspect_eye);
        }
        settings_changed
    }

    /// A frame of playing: the keys go to the game, the camera follows Rayman.
    #[allow(clippy::too_many_arguments)]
    fn play_frame(
        &mut self,
        ui: &mut egui::Ui,
        dt: f32,
        keys: Keys,
        settings: &mut Settings,
        dlss_available: bool,
        pad: GamepadFrame,
        controller_name: Option<&str>,
    ) -> (Option<ViewAction>, bool) {
        let (esc, wheel, skip_key, rmb_down, rmb_pressed, cancel_aim_key) = ui.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.smooth_scroll_delta().y,
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab),
                i.pointer.secondary_down(),
                i.pointer.secondary_pressed(),
                i.key_pressed(Key::C),
            )
        });
        let lang = settings.language;
        if self.sk8_skip_prompt {
            return self.sk8_skip_prompt_frame(ui, pad, controller_name, lang);
        }
        if self.paused {
            if esc || pad.start_pressed || pad.east_pressed {
                if self.pause_settings_open {
                    self.pause_settings_open = false;
                    return (self.pending_action.take(), false);
                }
                if self.pause_cheats_open {
                    self.pause_cheats_open = false;
                    return (self.pending_action.take(), false);
                }
                self.paused = false;
                return (self.pending_action.take(), false);
            }
            return self.pause_menu_frame(ui, settings, dlss_available, pad, controller_name);
        }
        if esc || pad.start_pressed {
            self.paused = true;
            self.pause_settings_open = false;
            self.pause_cheats_open = false;
            self.pause_note = None;
            self.cheat_note = None;
            self.pause_focus = 0;
            return (self.pending_action.take(), false);
        }
        if let Some(at) = self.teleport.take() {
            self.bring_player_to(at);
        }
        if self.rebinding_action.is_none() && ui.input(|i| i.key_pressed(Key::F10)) {
            self.toggle_recording();
        }
        if self.recorder.is_none() {
            if let Some(path) = self.pending_record_path.take() {
                let orbit = self
                    .play
                    .as_ref()
                    .map_or((self.camera.yaw, self.camera.pitch, 5.5), |p| p.camera_orbit());
                if let State::Ready(scene) = &mut self.state {
                    if let Some(world) = scene.world_mut() {
                        self.recorder = Some(crate::replay::ReplayRecorder::start(
                            &self.name, path, world, orbit, false,
                        ));
                    }
                }
            }
        }
        let Some(play) = self.play.as_mut() else { return (None, false) };
        play.set_camera_prefs(settings.display.camera_distance, settings.display.camera_auto_center);
        let [mouse_dx, mouse_dy] = play.take_mouse_delta();
        let State::Ready(scene) = &mut self.state else {
            self.play = None;
            return (None, false);
        };
        let Some((position, facing, speed)) = scene.player() else {
            self.play = None;
            return (None, false);
        };
        let is_scripted = scene.world().is_some_and(|w| w.is_camera_scripted());
        let mut is_shock_rocket = scene.world().is_some_and(|w| w.shock_rocket_actor().is_some());
        let can_cancel_rocket_aim = scene.world().is_some_and(|w| w.can_cancel_shock_rocket_aim());
        let razorfly_mode = scene.world().and_then(|w| w.razorfly_mode());
        let can_first_person = scene.world().is_some_and(|w| w.can_first_person_look());
        let skippable_stage = scene.world().and_then(|w| w.skippable_stage());
        let is_skippable = scene.world().is_some_and(|w| w.is_cutscene_skippable());
        let is_credits = self.name.eq_ignore_ascii_case("staff");
        let was_fp = play.is_first_person();
        play.update_look_button(keys.look, dt, facing, can_first_person);
        if play.is_first_person() && (pad.east_pressed || keys.jump || keys.shoot) {
            play.exit_first_person();
        }
        if wheel != 0.0 {
            play.zoom(wheel, can_first_person);
        }
        let dpad_zoom = (pad.dpad_up as i8) - (pad.dpad_down as i8);
        if pad.connected && dpad_zoom != 0 && !is_scripted && !is_shock_rocket && razorfly_mode.is_none() {
            // D-Pad Up zooms closer (seamlessly entering 1st-person past min distance);
            // D-Pad Down pulls the camera back out.
            play.zoom(dpad_zoom as f32 * 520.0 * dt, can_first_person);
        }
        let now_fp = play.is_first_person();
        if pad.connected {
            let cam_sens = settings.controller.camera_sensitivity;
            let inv_y = settings.controller.invert_y;
            if now_fp {
                // First-person Look Mode: both Right Stick and Left Stick look around,
                // and R1/R2 zooms in while L1/L2 zooms out (matching original Rayman 3).
                let lx = (pad.right_stick[0] + pad.left_stick[0]).clamp(-1.0, 1.0);
                let ly = (pad.right_stick[1] + pad.left_stick[1]).clamp(-1.0, 1.0);
                play.stick_look(lx, ly, dt, cam_sens, inv_y);
                let zoom_delta = (pad.zoom_in - pad.zoom_out) * 1.8 * dt;
                if zoom_delta != 0.0 {
                    play.zoom_first_person(zoom_delta);
                }
            } else if !is_scripted {
                // Updated modern 360° Right Stick orbit camera + R3 recenter.
                play.stick_look(pad.right_stick[0], pad.right_stick[1], dt, cam_sens, inv_y);
                if pad.r3_pressed {
                    play.recenter_behind(facing);
                }
            }
        }
        let fp_zoom = play.fp_zoom();
        // When a scripted camera (such as Bégoniax's cauldron camera for Frog
        // Rayman) drives the view, orient movement relative to the live scripted
        // camera yaw so Left/Right smoothly orbits the arena.
        let scripted_yaw = (is_scripted && !now_fp).then_some(self.camera.yaw);
        let mut input = play.input(keys, scripted_yaw);
        if is_shock_rocket {
            // Let `steer_shock_rocket` handle all stick + mouse steering cleanly
            // (zero roll, strictly non-inverted) without `YAM_Poing` double-steering.
            input.stick = [0.0, 0.0];
            input.world_stick = Vec3::ZERO;
        } else if let Some(rf_mode) = razorfly_mode {
            if rf_mode != r3_sim::RazorFlyMode::Bombing {
                // Let `steer_razorfly` drive Upper Spire (`Tower_30`) flight & turret
                // aiming (and `lept_15` rear turret) with crisp non-inverted mouse/stick
                // control without inverted pitch or roll-coupled fighting.
                // In `Bombing` (`lept_15` `NIN_m_SpaceFight.rule[2]`), keep normal stick
                // input flowing so the ship orbits Reflux smoothly via `PadGlobalVector`.
                let sy = (keys.move_axis[1] + pad.right_stick[1]).clamp(-1.0, 1.0);
                let skim_takeoff = rf_mode == r3_sim::RazorFlyMode::Skim && (mouse_dy < -6.0 || sy > 0.35);
                input.stick = [0.0, if skim_takeoff { 1.0 } else { 0.0 }];
                input.world_stick = Vec3::ZERO;
            }
        }
        if is_credits && (keys.confirm || keys.jump) {
            // `staff` checks `JustPressedBut(Button_Start)` (Pad 0 btn 23) to skip credits to `endgame`.
            input.pad_buttons.insert(23);
        }
        let Some(world) = scene.world_mut() else {
            self.play = None;
            return (None, false);
        };
        let mut rec_cancel_rocket_aim = false;
        let mut rec_rocket_steer: Option<[f32; 2]> = None;
        let mut rec_razorfly_steer: Option<[f32; 2]> = None;
        let mut rec_orient_fwd: Option<Vec3> = None;
        let mut rec_skip_stage = false;
        if can_cancel_rocket_aim && (rmb_pressed || cancel_aim_key || pad.east_pressed) && world.cancel_shock_rocket_aim() {
            is_shock_rocket = false;
            rec_cancel_rocket_aim = true;
            play.recenter_behind(facing);
            // Consume the cancel press cleanly so Rayman doesn't also strafe/crouch/grimace on this frame.
            input.mouse_buttons.remove(&1);
            input.pad_buttons.remove(&16);
        }
        world.input = input;
        if is_shock_rocket {
            // Direct steering for Shock Rocket (mouse, Left Stick, Right Stick, or movement keys;
            // respects `controller.invert_y` on gamepad sticks and `mouse.invert_y/x` on mouse).
            let sx = (keys.move_axis[0] + pad.right_stick[0]).clamp(-1.0, 1.0);
            let pad_y_sign = if pad.connected && settings.controller.invert_y { -1.0 } else { 1.0 };
            let sy = (keys.move_axis[1] + pad.right_stick[1]).clamp(-1.0, 1.0) * pad_y_sign;
            let sens = settings.controller.camera_sensitivity.clamp(0.4, 2.2);
            let rocket_dx = mouse_dx + sx * 790.0 * sens * dt;
            let rocket_dy = mouse_dy - sy * 625.0 * sens * dt;
            rec_rocket_steer = Some([rocket_dx, rocket_dy]);
            world.steer_shock_rocket(rocket_dx, rocket_dy);
        } else if razorfly_mode.is_some() {
            // Direct steering for `Tower_30`'s Armaguiddon (`Mic_mRazorFly`).
            let sx = (keys.move_axis[0] + pad.right_stick[0]).clamp(-1.0, 1.0);
            let pad_y_sign = if pad.connected && settings.controller.invert_y { -1.0 } else { 1.0 };
            let sy = (keys.move_axis[1] + pad.right_stick[1]).clamp(-1.0, 1.0) * pad_y_sign;
            let sens = settings.controller.camera_sensitivity.clamp(0.4, 2.2);
            let rf_dx = mouse_dx + sx * 790.0 * sens * dt;
            let rf_dy = mouse_dy - sy * 625.0 * sens * dt;
            rec_razorfly_steer = Some([rf_dx, rf_dy]);
            world.steer_razorfly(rf_dx, rf_dy, dt);
        } else if (rmb_down || pad.strafe) && !now_fp && !is_scripted && world.lock_target_position().is_none() {
            // Holding RMB or R1/R2 (Strafe/Lock-on) without a target orients Rayman
            // along the camera's horizontal aim so navigating narrow ledges is effortless.
            let cam_fwd = Vec3::new(self.camera.yaw.cos(), self.camera.yaw.sin(), 0.0);
            rec_orient_fwd = Some(cam_fwd);
            world.orient_player_to(cam_fwd, dt);
        }
        if now_fp != was_fp {
            self.needs_fp_scene_sync = true;
        }
        if now_fp {
            world.set_first_person_look(Some((self.camera.position, self.camera.forward(), fp_zoom)));
        } else if was_fp || world.camera.fp_view.is_some() {
            world.set_first_person_look(None);
        }
        // Queue tactile dual-motor controller haptics for combat, landings, cages, powerups & rockets.
        if pad.connected && settings.controller.rumble {
            if let Some(world) = scene.world() {
                let mut push_rumble = |low: f32, high: f32, duration_ms: u32| {
                    let replace = self
                        .pending_rumble
                        .is_none_or(|cur| low + high > cur.low + cur.high);
                    if replace {
                        self.pending_rumble = Some(RumblePulse { low, high, duration_ms });
                    }
                };
                let snap = world.hud_snapshot();
                if let Some(prev_hp) = self.rumble_prev_hp {
                    if snap.hp < prev_hp {
                        push_rumble(0.85, 0.45, 220);
                    }
                }
                if let Some(prev_cages) = self.rumble_prev_cages {
                    if snap.cages_total > prev_cages {
                        push_rumble(0.45, 0.72, 165);
                    }
                }
                if let Some(prev_pw) = self.rumble_prev_powerup {
                    if snap.powerup_kind.is_some() && snap.powerup_kind != prev_pw {
                        push_rumble(0.28, 0.65, 145);
                        if let Some(k) = snap.powerup_kind {
                            if self.cheat_equipped_suit != Some(k) {
                                self.ach_events.powerup_kind = Some(k);
                            }
                        }
                    }
                }
                if snap.powerup_kind != self.cheat_equipped_suit {
                    self.cheat_equipped_suit = None;
                }
                if let Some(prev_thp) = self.rumble_prev_target_hp {
                    if snap.target_hp > 0 && snap.target_hp < prev_thp {
                        push_rumble(0.38, 0.55, 110);
                    }
                }
                if self.rumble_prev_vz < -7.5 && speed.z.abs() < 1.2 {
                    let impact = ((-self.rumble_prev_vz - 7.5) / 14.0).clamp(0.22, 0.60);
                    push_rumble(impact, impact * 0.45, 95);
                }
                if self.rumble_prev_rocket && !is_shock_rocket {
                    push_rumble(0.92, 0.62, 260);
                } else if is_shock_rocket && keys.shoot {
                    push_rumble(0.32, 0.24, 80);
                } else if !is_shock_rocket && !keys.shoot && self.rumble_prev_shoot {
                    push_rumble(0.18, 0.34, 65);
                }
                self.rumble_prev_hp = Some(snap.hp);
                self.rumble_prev_cages = Some(snap.cages_total);
                self.rumble_prev_powerup = Some(snap.powerup_kind);
                self.rumble_prev_target_hp = if snap.target_name.is_some() { Some(snap.target_hp) } else { None };
                self.rumble_prev_vz = speed.z;
                self.rumble_prev_shoot = keys.shoot;
                self.rumble_prev_rocket = is_shock_rocket;
            }
        }
        let moving = Vec3::new(speed.x, speed.y, 0.0).length() > 1.0;
        if let Some(stage) = skippable_stage {
            self.skipping_cutscene = false;
            // On IntroFlight (`intro_10`), Cross/A is unused so both Cross/A and Triangle/Y
            // skip immediately; on Teensie Highway & Boat Level, Cross/A is Jump/action so
            // Triangle/Y (or Enter/Tab on keyboard, or Pause Menu) skips cleanly without misfires.
            let pad_skip = match stage {
                r3_sim::SkippableStage::IntroFlight => pad.south_pressed || pad.north_pressed,
                r3_sim::SkippableStage::TeensieHighway { .. } | r3_sim::SkippableStage::BoatLevel { .. } => pad.north_pressed,
            };
            if skip_key || pad_skip {
                if let Some(world) = scene.world_mut() {
                    if let Some((kind, target)) = world.skip_stage_with_full_score() {
                        rec_skip_stage = true;
                        self.ach_events.stage_skipped = true;
                        log::info!("{}: player skipped stage {:?} -> `{target}`", self.name, kind);
                    }
                }
            }
        } else if is_skippable {
            if skip_key || pad.south_pressed {
                self.skipping_cutscene = !self.skipping_cutscene;
                if self.skipping_cutscene {
                    self.ach_events.skipped_cutscene = true;
                }
                log::info!("{}: cutscene skip {}", self.name, if self.skipping_cutscene { "started" } else { "paused" });
            }
        } else {
            self.skipping_cutscene = false;
        }
        let scripted = scene
            .world()
            .filter(|w| w.is_camera_scripted())
            .and_then(|w| w.camera_view())
            .filter(|(p, t, _)| p.distance(*t) > 0.1);
        let now_scripted = scripted.is_some();
        if now_scripted != self.scripted_camera {
            let cam_desc = scene.world().and_then(|w| w.find("StdCamer").map(|a| w.describe(a))).unwrap_or_default();
            if let Some((cam_pos, cam_target, _)) = scripted {
                log::info!("{}: camera switched to scripted StdCamer at {cam_pos:.1} -> {cam_target:.1} ({cam_desc}, Rayman at {position:.1})", self.name);
            } else {
                log::info!("{}: camera returned to orbit around Rayman at {position:.1} ({cam_desc})", self.name);
            }
            self.scripted_camera = now_scripted;
        }
        if let Some((cam_pos, cam_target, _)) = scripted {
            let cam_up = scene.world().map_or(Vec3::Z, |w| w.camera_up());
            let cam = FlyCamera::looking_at_with_up(cam_pos, cam_target, cam_up);
            self.camera = FlyCamera { speed: self.camera.speed, fov_y: self.camera.fov_y, ..cam };
            play.sync_yaw(self.camera.yaw);
        } else {
            let lock_target = scene.world().and_then(|w| w.lock_target_position());
            let camera = play.update(dt, position, facing, moving, lock_target, scene.camera_collision());
            self.camera = FlyCamera { speed: self.camera.speed, fov_y: self.camera.fov_y, ..camera };
            if let Some(world) = scene.world_mut() {
                if now_fp {
                    world.set_first_person_look(Some((self.camera.position, self.camera.forward(), fp_zoom)));
                } else {
                    world.sync_camera(self.camera.position, self.camera.forward());
                }
            }
        }
        if let (Some(rec), Some(world)) = (&mut self.recorder, scene.world()) {
            let frame = crate::replay::ReplayFrame::from_play_input(
                dt,
                &world.input,
                self.camera.position,
                self.camera.forward(),
                now_fp.then_some(fp_zoom),
                rec_rocket_steer,
                rec_razorfly_steer,
                rec_orient_fwd,
                rec_cancel_rocket_aim,
                rec_skip_stage,
            );
            rec.record_frame(frame, world);
        }
        if let Some((prev_player, prev_cam)) = self.last_play_pos {
            let p_jump = prev_player.distance(position);
            let c_jump = prev_cam.distance(self.camera.position);
            if p_jump > 12.0 || c_jump > 12.0 {
                let diag = scene
                    .world()
                    .map(|w| {
                        let main = w.main_actor.map(|a| w.describe(a)).unwrap_or_default();
                        let cam = w.find("StdCamer").map(|a| w.describe(a)).unwrap_or_default();
                        format!("cinemascope={} · {main} · {cam}", w.cinemascope)
                    })
                    .unwrap_or_default();
                log::warn!(
                    "{}: large jump in play mode (player {:.1} -> {:.1} [{p_jump:.1}u], camera {:.1} -> {:.1} [{c_jump:.1}u]) · {diag}",
                    self.name,
                    prev_player,
                    position,
                    prev_cam,
                    self.camera.position
                );
            }
        }
        self.last_play_pos = Some((position, self.camera.position));
        // Rayman footsteps in shallow & deep water, landings, wading wakes, and helicopter downdrafts
        let splash = std::mem::take(&mut self.splash);
        let helicoptering = scene.world().is_some_and(|w| w.is_player_helicoptering());
        let grounded = scene.world().is_some_and(|w| {
            w.main_actor.is_some_and(|a| {
                let m = &w.actors[a].motion;
                m.on_ground || m.report.ground.is_some() || m.report.water.is_some()
            })
        });
        let player_water = crate::water_activity::PlayerWaterState {
            feet: position,
            facing,
            velocity: speed,
            grounded,
            helicoptering,
        };
        if let Some(hit) = self.water.update(scene, self.camera.position, self.camera.forward(), dt, splash, self.ambient_ripples, Some(player_water)) {
            scene.trigger_water_splash(hit, Vec3::ZERO, Vec3::Z, 1.15, false);
        }
        for ev in self.water.take_sounds() {
            if let Some(audio) = &mut self.audio {
                audio.play_water_sound(ev);
            }
        }
        if let Some(wind) = &mut self.wind {
            wind.update(dt, self.camera.position);
        }

        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        if ui.input(|i| i.key_pressed(Key::F3) && i.modifiers.ctrl) {
            self.show_debug_hud = !self.show_debug_hud;
        }
        let cinemascope = scene.world().is_some_and(|w| w.cinemascope);
        if cinemascope {
            let bar_h = screen.height() * 0.10;
            painter.rect_filled(egui::Rect::from_min_max(screen.min, egui::pos2(screen.max.x, screen.min.y + bar_h)), 0.0, egui::Color32::BLACK);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(screen.min.x, screen.max.y - bar_h), screen.max), 0.0, egui::Color32::BLACK);
        }
        if !self.pending_hud_images.is_empty() {
            let ctx = ui.ctx();
            for (ptr, img) in self.pending_hud_images.drain() {
                let color = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let handle = ctx.load_texture(format!("hud_ago_{ptr}"), color, egui::TextureOptions::LINEAR);
                self.hud_textures.insert(ptr, handle);
            }
        }
        let classic_hud_on = settings.display.effective_classic_hud();
        if classic_hud_on {
            crate::hud_classic::ClassicHudTextures::ensure(
                &mut self.classic_hud_textures,
                ui.ctx(),
                &self.archives,
                &self.assets,
                settings.display.classic_graphics,
            );
        }
        if let Some(world) = scene.world() {
            let hud = world.hud_snapshot();
            if classic_hud_on {
                self.classic_hud_anim.step(&hud, (self.frame_ms / 1000.0).clamp(0.001, 0.05));
            }
            let toast = self.last_saved.map_or(0.0, |t| (1.0 - (t.elapsed().as_secs_f32() - 1.5).max(0.0) / 0.8).clamp(0.0, 1.0));
            let skip_hint = if let Some(stage) = skippable_stage {
                let prompt = match stage {
                    r3_sim::SkippableStage::IntroFlight => {
                        if self.using_gamepad {
                            match pad.kind {
                                ControllerKind::PlayStation => t(
                                    lang,
                                    "Cross · Skip Stage",
                                    "Croix · Passer le niveau",
                                    "Cruz · Saltar fase",
                                    "Croce · Salta livello",
                                    "Kreuz · Abschnitt überspringen",
                                ),
                                ControllerKind::Nintendo => t(
                                    lang,
                                    "B · Skip Stage",
                                    "B · Passer le niveau",
                                    "B · Saltar fase",
                                    "B · Salta livello",
                                    "B · Abschnitt überspringen",
                                ),
                                _ => t(
                                    lang,
                                    "A · Skip Stage",
                                    "A · Passer le niveau",
                                    "A · Saltar fase",
                                    "A · Salta livello",
                                    "A · Abschnitt überspringen",
                                ),
                            }
                        } else {
                            t(
                                lang,
                                "Enter / Tab · Skip Stage",
                                "Entrée / Tab · Passer le niveau",
                                "Intro / Tab · Saltar fase",
                                "Invio / Tab · Salta livello",
                                "Enter / Tab · Abschnitt überspringen",
                            )
                        }
                    }
                    r3_sim::SkippableStage::TeensieHighway { .. } | r3_sim::SkippableStage::BoatLevel { .. } => {
                        if self.using_gamepad {
                            match pad.kind {
                                ControllerKind::PlayStation => t(
                                    lang,
                                    "Triangle · Skip Stage (Full Score)",
                                    "Triangle · Passer (Score max)",
                                    "Triángulo · Saltar (Puntos máx.)",
                                    "Triangolo · Salta (Punti max)",
                                    "Dreieck · Überspringen (Volle Punkte)",
                                ),
                                ControllerKind::Nintendo => t(
                                    lang,
                                    "X · Skip Stage (Full Score)",
                                    "X · Passer (Score max)",
                                    "X · Saltar (Puntos máx.)",
                                    "X · Salta (Punti max)",
                                    "X · Überspringen (Volle Punkte)",
                                ),
                                _ => t(
                                    lang,
                                    "Y · Skip Stage (Full Score)",
                                    "Y · Passer (Score max)",
                                    "Y · Saltar (Puntos máx.)",
                                    "Y · Salta (Punti max)",
                                    "Y · Überspringen (Volle Punkte)",
                                ),
                            }
                        } else {
                            t(
                                lang,
                                "Enter / Tab · Skip Stage (Full Score)",
                                "Entrée / Tab · Passer (Score max)",
                                "Intro / Tab · Saltar (Puntos máx.)",
                                "Invio / Tab · Salta (Punti max)",
                                "Enter / Tab · Überspringen (Volle Punkte)",
                            )
                        }
                    }
                };
                Some((false, prompt))
            } else if is_skippable {
                let skip_prompt = if self.using_gamepad {
                    match pad.kind {
                        ControllerKind::PlayStation => t(
                            lang,
                            "Cross · Skip",
                            "Croix · Passer",
                            "Cruz · Saltar",
                            "Croce · Salta",
                            "Kreuz · Überspringen",
                        ),
                        ControllerKind::Nintendo => t(
                            lang,
                            "B · Skip",
                            "B · Passer",
                            "B · Saltar",
                            "B · Salta",
                            "B · Überspringen",
                        ),
                        _ => t(
                            lang,
                            "A · Skip",
                            "A · Passer",
                            "A · Saltar",
                            "A · Salta",
                            "A · Überspringen",
                        ),
                    }
                } else {
                    t(
                        lang,
                        "Enter / Tab · Skip",
                        "Entrée / Tab · Passer",
                        "Intro / Tab · Saltar",
                        "Invio / Tab · Salta",
                        "Enter / Tab · Überspringen",
                    )
                };
                Some((self.skipping_cutscene, skip_prompt))
            } else {
                None
            };
            let aspect = screen.width() / screen.height().max(1.0);
            let vp = self.camera.view_proj(aspect);
            let classic_arg = if classic_hud_on {
                self.classic_hud_textures.as_ref().map(|t| (t, &self.classic_hud_anim))
            } else {
                None
            };
            let hud_opts = crate::hud::HudOptions {
                safe_zone: settings.display.hud_safe_zone,
                speedrun: settings.display.speedrun_hud.then(|| crate::hud::SpeedrunHudInfo {
                    stage_time_secs: self.stage_elapsed_secs,
                    campaign_time_secs: world.save_state().play_time_secs,
                    stage_name: localize_stage_title(&self.name, lang),
                }),
            };
            crate::hud::draw(&painter, screen, &hud, true, cinemascope, toast, skip_hint, now_fp.then_some(fp_zoom), &self.hud_textures, Some(vp), classic_arg, lang, &hud_opts);
            if !cinemascope && !scene.secret_finder_targets().is_empty() {
                crate::hud::draw_secret_finder_guides(
                    &painter,
                    screen,
                    scene.secret_finder_targets(),
                    position,
                    vp,
                    scene.elapsed(),
                    lang,
                );
            }
            if !self.stat_popups.is_empty() {
                let safe_frame = crate::hud::hud_safe_rect(screen, settings.display.hud_safe_zone);
                crate::hud::draw_stat_popups(&painter, safe_frame, &self.stat_popups, &hud, true, cinemascope, classic_hud_on, lang);
                ui.ctx().request_repaint();
            }
        }
        if let Some(rec) = &self.recorder {
            let secs = rec.elapsed_secs();
            let mins = (secs / 60.0) as u32;
            let rem = secs % 60.0;
            let pulse = 0.55 + 0.45 * (secs * 5.0).sin().abs();
            let label = format!("REC  {:02}:{:04.1} · {}f (F10 stop)", mins, rem, rec.frame_count());
            let galley = painter.layout_no_wrap(label, semibold(13.0), MIST);
            let pill_size = egui::vec2(galley.size().x + 34.0, galley.size().y + 12.0);
            let rect = egui::Rect::from_min_size(
                egui::pos2(screen.max.x - pill_size.x - 18.0, screen.min.y + 18.0),
                pill_size,
            );
            let red = egui::Color32::from_rgb(235, 58, 66);
            painter.rect_filled(rect, 9.0, NIGHT.gamma_multiply(0.84));
            painter.rect_stroke(rect, 9.0, egui::Stroke::new(1.1, red.gamma_multiply(0.8)), egui::StrokeKind::Inside);
            painter.circle_filled(egui::pos2(rect.min.x + 13.0, rect.center().y), 4.5, red.gamma_multiply(pulse));
            painter.galley(egui::pos2(rect.min.x + 24.0, rect.center().y - galley.size().y * 0.5), galley, MIST);
            ui.ctx().request_repaint();
        }
        if self.show_debug_hud {
            let pad = 18.0;
            let mut lines = vec![format!("Playing Rayman · at {:.1}, {:.1}, {:.1} · speed {:.1}", position.x, position.y, position.z, Vec3::new(speed.x, speed.y, 0.0).length())];
            if let Some(world) = scene.world() {
                if let Some(a) = world.main_actor {
                    let r = &world.actors[a].motion.report;
                    let touching: Vec<&str> = [(r.ground.is_some(), "ground"), (r.wall.is_some(), "wall"), (r.ceiling.is_some(), "ceiling"), (r.water.is_some(), "water")].iter().filter(|t| t.0).map(|t| t.1).collect();
                    lines.push(if touching.is_empty() { "In the air".to_owned() } else { format!("Touching {}", touching.join(", ")) });
                }
                if now_scripted {
                    lines.push(if is_skippable { "Cutscene camera (cinemascope)" } else { "Scripted gameplay camera" }.to_owned());
                }
            }
            let backdrop = NIGHT.gamma_multiply(0.72);
            let panel = |pos: egui::Pos2, galleys: Vec<(std::sync::Arc<egui::Galley>, f32)>| {
                let height: f32 = galleys.iter().map(|(g, gap)| g.size().y + gap).sum();
                let width = galleys.iter().map(|(g, _)| g.size().x).fold(0.0, f32::max);
                let rect = egui::Rect::from_min_size(pos, egui::vec2(width, height)).expand2(egui::vec2(12.0, 8.0));
                painter.rect_filled(rect, 10.0, backdrop);
                let mut y = pos.y;
                for (g, gap) in galleys {
                    let h = g.size().y;
                    painter.galley(egui::pos2(pos.x, y), g, MIST);
                    y += h + gap;
                }
            };
            let mut top = vec![(painter.layout_no_wrap(self.name.clone(), display(24.0), MIST), 4.0)];
            top.extend(lines.into_iter().map(|l| (painter.layout_no_wrap(l, body(14.0), LILAC), 2.0)));
            panel(screen.left_top() + egui::vec2(pad + 12.0, pad + 64.0), top);
        }
        if let Some(rocket_state) = scene.world().and_then(|w| w.shock_rocket_state()) {
            let can_cancel = scene.world().is_some_and(|w| w.can_cancel_shock_rocket_aim());
            let ps = pad.kind == ControllerKind::PlayStation;
            let btn = if self.using_gamepad {
                if ps {
                    t(lang, "Square", "Carré", "Cuadrado", "Quadrato", "Quadrat")
                } else {
                    "X"
                }
            } else {
                t(lang, "Left Click", "Clic gauche", "Clic izq.", "Clic sx", "Linksklick")
            };
            let cancel_btn = if self.using_gamepad {
                if ps {
                    t(lang, "Circle", "Rond", "Círculo", "Cerchio", "Kreis")
                } else {
                    "B"
                }
            } else {
                t(lang, "Right Click", "Clic droit", "Clic der.", "Clic dx", "Rechtsklick")
            };
            let fire_lbl = t(lang, "Fire", "Tirer", "Disparar", "Fuoco", "Feuern");
            let cancel_lbl = t(lang, "Cancel", "Annuler", "Cancelar", "Annulla", "Abbrechen");
            let hold_lbl = t(lang, "Hold", "Maintenir", "Mantén", "Tieni premuto", "Halten:");
            let boost_hint = t(
                lang,
                "in flight to Boost",
                "en vol pour accélérer",
                "en vuelo para acelerar",
                "in volo per turbo",
                "im Flug für Boost",
            );
            let fly_faster = t(
                lang,
                "to fly faster",
                "pour voler plus vite",
                "para volar más rápido",
                "per volare più veloce",
                "für mehr Tempo",
            );
            let rocket_speed = t(
                lang,
                "1.85× Rocket Speed",
                "Vitesse ×1,85",
                "Velocidad ×1,85",
                "Velocità ×1,85",
                "1,85× Raketentempo",
            );
            let (tag, detail, active) = match rocket_state {
                r3_sim::ShockRocketState::Aiming => (
                    t(lang, "SHOCK ROCKET", "ROQUETTE", "COHETE", "RAZZO", "SCHOCKRAKETE"),
                    if can_cancel {
                        format!("{btn} {fire_lbl}  ·  {cancel_btn} {cancel_lbl}  ·  {hold_lbl} {btn} {boost_hint}")
                    } else {
                        format!("{btn} {fire_lbl}  ·  {hold_lbl} {btn} {boost_hint}")
                    },
                    false,
                ),
                r3_sim::ShockRocketState::Flying { boosting: false } => (
                    t(lang, "ROCKET BOOST", "TURBO ROQUETTE", "TURBO COHETE", "TURBO RAZZO", "RAKETEN-BOOST"),
                    format!("{hold_lbl} {btn} {fly_faster}"),
                    false,
                ),
                r3_sim::ShockRocketState::Flying { boosting: true } => (
                    t(lang, "BOOSTING", "ACCÉLÉRATION", "ACELERANDO", "TURBO ATTIVO", "BOOST AKTIV"),
                    format!("{hold_lbl} {btn}  ·  {rocket_speed}"),
                    true,
                ),
            };
            let tag_g = painter.layout_no_wrap(tag.to_owned(), semibold(15.0), if active { NIGHT } else { ACCENT });
            let det_g = painter.layout_no_wrap(detail, semibold(15.0), if active { NIGHT } else { MIST });
            let tag_size = tag_g.size();
            let det_size = det_g.size();
            let gap = 14.0;
            let total_w = tag_size.x + gap + det_size.x;
            let total_h = tag_size.y.max(det_size.y);
            let center = egui::pos2(screen.center().x, screen.max.y - 72.0);
            let inner = egui::Rect::from_center_size(center, egui::vec2(total_w, total_h));
            let pill = inner.expand2(egui::vec2(18.0, 8.0));
            let fill = if active { ACCENT.gamma_multiply(0.94) } else { NIGHT.gamma_multiply(0.84) };
            let stroke_col = if active { MIST.gamma_multiply(0.90) } else { ACCENT.gamma_multiply(0.82) };
            painter.rect_filled(pill, 10.0, fill);
            painter.rect_stroke(pill, 10.0, egui::Stroke::new(1.5, stroke_col), egui::StrokeKind::Inside);
            painter.galley(egui::pos2(inner.min.x, center.y - tag_size.y * 0.5), tag_g, MIST);
            painter.galley(egui::pos2(inner.min.x + tag_size.x + gap, center.y - det_size.y * 0.5), det_g, MIST);
        }
        if !cinemascope {
            let pad_margin = 14.0;
            let ps = pad.kind == ControllerKind::PlayStation;
            let hint = if self.using_gamepad {
                if is_credits {
                    if ps {
                        t(
                            lang,
                            "End Credits · Cross Finish · Options Pause",
                            "Crédits · Croix Terminer · Options Pause",
                            "Créditos · Cruz Terminar · Options Pausa",
                            "Titoli · Croce Termina · Options Pausa",
                            "Abspann · Kreuz Beenden · Options Pause",
                        )
                    } else {
                        t(
                            lang,
                            "End Credits · A Finish · Start Pause",
                            "Crédits · A Terminer · Start Pause",
                            "Créditos · A Terminar · Start Pausa",
                            "Titoli · A Termina · Start Pausa",
                            "Abspann · A Beenden · Start Pause",
                        )
                    }
                } else if is_shock_rocket {
                    let can_cancel = scene.world().is_some_and(|w| w.can_cancel_shock_rocket_aim());
                    if ps {
                        if can_cancel {
                            t(
                                lang,
                                "Shock Rocket · Stick steer · Square Fire · Circle Cancel · Options Pause",
                                "Roquette · Stick guider · Carré Tirer · Rond Annuler · Options Pause",
                                "Cohete · Stick dirigir · Cuadrado Disparar · Círculo Cancelar · Options Pausa",
                                "Razzo · Stick guida · Quadrato Spara · Cerchio Annulla · Options Pausa",
                                "Schockrakete · Stick steuern · Quadrat Feuern · Kreis Abbrechen · Options Pause",
                            )
                        } else {
                            t(
                                lang,
                                "Shock Rocket · Stick steer · Square Fire / Hold Boost · Options Pause",
                                "Roquette · Stick guider · Carré Tirer / Maintenir Turbo · Options Pause",
                                "Cohete · Stick dirigir · Cuadrado Disparar / Mantén Turbo · Options Pausa",
                                "Razzo · Stick guida · Quadrato Spara / Tieni Turbo · Options Pausa",
                                "Schockrakete · Stick steuern · Quadrat Feuern / Halten Boost · Options Pause",
                            )
                        }
                    } else if can_cancel {
                        t(
                            lang,
                            "Shock Rocket · Stick steer · X Fire · B Cancel · Start Pause",
                            "Roquette · Stick guider · X Tirer · B Annuler · Start Pause",
                            "Cohete · Stick dirigir · X Disparar · B Cancelar · Start Pausa",
                            "Razzo · Stick guida · X Spara · B Annulla · Start Pausa",
                            "Schockrakete · Stick steuern · X Feuern · B Abbrechen · Start Pause",
                        )
                    } else {
                        t(
                            lang,
                            "Shock Rocket · Stick steer · X Fire / Hold Boost · Start Pause",
                            "Roquette · Stick guider · X Tirer / Maintenir Turbo · Start Pause",
                            "Cohete · Stick dirigir · X Disparar / Mantén Turbo · Start Pausa",
                            "Razzo · Stick guida · X Spara / Tieni Turbo · Start Pausa",
                            "Schockrakete · Stick steuern · X Feuern / Halten Boost · Start Pause",
                        )
                    }
                } else if let Some(rf_mode) = razorfly_mode {
                    match (rf_mode, ps) {
                        (r3_sim::RazorFlyMode::Turret, true) => t(
                            lang,
                            "Armaguiddon Turret · Stick aim · Hold Cross / Square Shoot · Options Pause",
                            "Tourelle Armaguiddon · Stick viser · Maintenir Croix / Carré Tirer · Options Pause",
                            "Torreta Armaguiddon · Stick apuntar · Mantén Cruz / Cuadrado Disparar · Options Pausa",
                            "Torretta Armaguiddon · Stick mira · Tieni Croce / Quadrato Spara · Options Pausa",
                            "Armaguiddon-Geschütz · Stick zielen · Kreuz / Quadrat halten Schießen · Options Pause",
                        ),
                        (r3_sim::RazorFlyMode::Turret, false) => t(
                            lang,
                            "Armaguiddon Turret · Stick aim · Hold A / X Shoot · Start Pause",
                            "Tourelle Armaguiddon · Stick viser · Maintenir A / X Tirer · Start Pause",
                            "Torreta Armaguiddon · Stick apuntar · Mantén A / X Disparar · Start Pausa",
                            "Torretta Armaguiddon · Stick mira · Tieni A / X Spara · Start Pausa",
                            "Armaguiddon-Geschütz · Stick zielen · A / X halten Schießen · Start Pause",
                        ),
                        (r3_sim::RazorFlyMode::Bombing, true) => t(
                            lang,
                            "Armaguiddon Bomber · Stick fly · Hold/Release Square Drop Bomb · Options Pause",
                            "Bombardier Armaguiddon · Stick voler · Maintenir/Relâcher Carré Bombe · Options Pause",
                            "Bombardero Armaguiddon · Stick volar · Mantén/Suelta Cuadrado Bomba · Options Pausa",
                            "Bombardiere Armaguiddon · Stick vola · Tieni/Rilascia Quadrato Bomba · Options Pausa",
                            "Armaguiddon-Bomber · Stick fliegen · Quadrat halten/loslassen Bombe · Options Pause",
                        ),
                        (r3_sim::RazorFlyMode::Bombing, false) => t(
                            lang,
                            "Armaguiddon Bomber · Stick fly · Hold/Release X Drop Bomb · Start Pause",
                            "Bombardier Armaguiddon · Stick voler · Maintenir/Relâcher X Bombe · Start Pause",
                            "Bombardero Armaguiddon · Stick volar · Mantén/Suelta X Bomba · Start Pausa",
                            "Bombardiere Armaguiddon · Stick vola · Tieni/Rilascia X Bomba · Start Pausa",
                            "Armaguiddon-Bomber · Stick fliegen · X halten/loslassen Bombe · Start Pause",
                        ),
                        (_, true) => t(
                            lang,
                            "Armaguiddon · Stick steer · Hold Cross Accelerate · Options Pause",
                            "Armaguiddon · Stick piloter · Maintenir Croix Accélérer · Options Pause",
                            "Armaguiddon · Stick pilotar · Mantén Cruz Acelerar · Options Pausa",
                            "Armaguiddon · Stick pilota · Tieni Croce Accelera · Options Pausa",
                            "Armaguiddon · Stick steuern · Kreuz halten Beschleunigen · Options Pause",
                        ),
                        (_, false) => t(
                            lang,
                            "Armaguiddon · Stick steer · Hold A Accelerate · Start Pause",
                            "Armaguiddon · Stick piloter · Maintenir A Accélérer · Start Pause",
                            "Armaguiddon · Stick pilotar · Mantén A Acelerar · Start Pausa",
                            "Armaguiddon · Stick pilota · Tieni A Accelera · Start Pausa",
                            "Armaguiddon · Stick steuern · A halten Beschleunigen · Start Pause",
                        ),
                    }
                } else if now_fp {
                    if ps {
                        t(
                            lang,
                            "Look Mode · Stick look · R1/R2 Zoom in · L1/L2 Zoom out · Triangle/Circle Exit",
                            "Mode Vue · Stick regarder · R1/R2 Zoom + · L1/L2 Zoom - · Triangle/Rond Quitter",
                            "Modo Vista · Stick mirar · R1/R2 Acercar · L1/L2 Alejar · Triángulo/Círculo Salir",
                            "Modalità Visuale · Stick guarda · R1/R2 Zoom + · L1/L2 Zoom - · Triangolo/Cerchio Esci",
                            "Ego-Ansicht · Stick umsehen · R1/R2 Reinzoomen · L1/L2 Rauszoomen · Dreieck/Kreis Zurück",
                        )
                    } else {
                        t(
                            lang,
                            "Look Mode · Stick look · RB/RT Zoom in · LB/LT Zoom out · Y/B Exit",
                            "Mode Vue · Stick regarder · RB/RT Zoom + · LB/LT Zoom - · Y/B Quitter",
                            "Modo Vista · Stick mirar · RB/RT Acercar · LB/LT Alejar · Y/B Salir",
                            "Modalità Visuale · Stick guarda · RB/RT Zoom + · LB/LT Zoom - · Y/B Esci",
                            "Ego-Ansicht · Stick umsehen · RB/RT Reinzoomen · LB/LT Rauszoomen · Y/B Zurück",
                        )
                    }
                } else if ps {
                    t(
                        lang,
                        "L-Stick Move/Sneak · R-Stick Camera · D-Pad ↑↓ Zoom · ← Free Cam · → Graphics · Cross Jump · Square Shoot · R1/R2 Lock · L1/L2 Roll · Circle Grimace · Triangle Look · Create Photo · Options Pause",
                        "Stick G Bouger · Stick D Caméra · Croix ↑↓ Zoom · ← Cam libre · → Graph. · Croix Saut · Carré Tir · R1/R2 Verrou · L1/L2 Roulade · Rond Grimace · Triangle Vue · Create Photo · Options Pause",
                        "Stick I Mover · Stick D Cámara · Cruceta ↑↓ Zoom · ← Cám. libre · → Gráf. · Cruz Saltar · Cuadrado Disparo · R1/R2 Fijar · L1/L2 Rodar · Círculo Mueca · Triángulo Vista · Create Foto · Options Pausa",
                        "Stick S Muovi · Stick D Camera · Croce ↑↓ Zoom · ← Cam libera · → Graf. · Croce Salta · Quadrato Spara · R1/R2 Aggancia · L1/L2 Rotola · Cerchio Smorfia · Triangolo Visuale · Create Foto · Options Pausa",
                        "L-Stick Bewegen · R-Stick Kamera · ↑↓ Zoom · ← Freie Kam. · → Grafik · Kreuz Sprung · Quadrat Schuss · R1/R2 Ziel · L1/L2 Rolle · Kreis Grimasse · Dreieck Sicht · Create Foto · Options Pause",
                    )
                } else {
                    t(
                        lang,
                        "L-Stick Move/Sneak · R-Stick Camera · D-Pad ↑↓ Zoom · ← Free Cam · → Graphics · A Jump · X Shoot · RB/RT Lock · LB/LT Roll · B Grimace · Y Look · View Photo · Menu Pause",
                        "Stick G Bouger · Stick D Caméra · Croix ↑↓ Zoom · ← Cam libre · → Graph. · A Saut · X Tir · RB/RT Verrou · LB/LT Roulade · B Grimace · Y Vue · Vue Photo · Menu Pause",
                        "Stick I Mover · Stick D Cámara · Cruceta ↑↓ Zoom · ← Cám. libre · → Gráf. · A Saltar · X Disparo · RB/RT Fijar · LB/LT Rodar · B Mueca · Y Vista · Vista Foto · Menú Pausa",
                        "Stick S Muovi · Stick D Camera · Croce ↑↓ Zoom · ← Cam libera · → Graf. · A Salta · X Spara · RB/RT Aggancia · LB/LT Rotola · B Smorfia · Y Visuale · Visual. Foto · Menu Pausa",
                        "L-Stick Bewegen · R-Stick Kamera · ↑↓ Zoom · ← Freie Kam. · → Grafik · A Sprung · X Schuss · RB/RT Ziel · LB/LT Rolle · B Grimasse · Y Sicht · Ansicht Foto · Menü Pause",
                    )
                }
            } else if is_credits {
                t(
                    lang,
                    "End Credits · Enter or Space to finish · Esc pause",
                    "Crédits de fin · Entrée ou Espace pour terminer · Échap pause",
                    "Créditos finales · Intro o Espacio para terminar · Esc pausa",
                    "Titoli di coda · Invio o Spazio per terminare · Esc pausa",
                    "Abspann · Enter oder Leertaste zum Beenden · Esc Pause",
                )
            } else if is_shock_rocket {
                if scene.world().is_some_and(|w| w.can_cancel_shock_rocket_aim()) {
                    t(
                        lang,
                        "Shock Rocket · Mouse / WASD steer · LMB fire · RMB / C cancel · F1 graphics · Esc pause",
                        "Roquette · Souris / ZQSD guider · Clic G tirer · Clic D / C annuler · F1 graphismes · Échap pause",
                        "Cohete · Ratón / WASD dirigir · Clic I disparar · Clic D / C cancelar · F1 gráficos · Esc pausa",
                        "Razzo · Mouse / WASD guida · Clic SX spara · Clic DX / C annulla · F1 grafica · Esc pausa",
                        "Schockrakete · Maus / WASD steuern · LMT feuern · RMT / C abbrechen · F1 Grafik · Esc Pause",
                    )
                } else {
                    t(
                        lang,
                        "Shock Rocket · Mouse / WASD steer · LMB fire / hold boost · F1 graphics · Esc pause",
                        "Roquette · Souris / ZQSD guider · Clic G tirer / maintenir turbo · F1 graphismes · Échap pause",
                        "Cohete · Ratón / WASD dirigir · Clic I disparar / mantén turbo · F1 gráficos · Esc pausa",
                        "Razzo · Mouse / WASD guida · Clic SX spara / tieni turbo · F1 grafica · Esc pausa",
                        "Schockrakete · Maus / WASD steuern · LMT feuern / halten Boost · F1 Grafik · Esc Pause",
                    )
                }
            } else if let Some(rf_mode) = razorfly_mode {
                match rf_mode {
                    r3_sim::RazorFlyMode::Turret => t(
                        lang,
                        "Armaguiddon Turret · Mouse / WASD aim · Hold Space / LMB shoot · F1 graphics · Esc pause",
                        "Tourelle Armaguiddon · Souris / ZQSD viser · Maintenir Espace / Clic G tirer · F1 graphismes · Échap pause",
                        "Torreta Armaguiddon · Ratón / WASD apuntar · Mantén Espacio / Clic I disparar · F1 gráficos · Esc pausa",
                        "Torretta Armaguiddon · Mouse / WASD mira · Tieni Spazio / Clic SX spara · F1 grafica · Esc pausa",
                        "Armaguiddon-Geschütz · Maus / WASD zielen · Leertaste / LMT halten schießen · F1 Grafik · Esc Pause",
                    ),
                    r3_sim::RazorFlyMode::Bombing => t(
                        lang,
                        "Armaguiddon Bomber · WASD fly · Hold/Release LMB drop bomb · F1 graphics · Esc pause",
                        "Bombardier Armaguiddon · ZQSD voler · Maintenir/Relâcher Clic G bombe · F1 graphismes · Échap pause",
                        "Bombardero Armaguiddon · WASD volar · Mantén/Suelta Clic I bomba · F1 gráficos · Esc pausa",
                        "Bombardiere Armaguiddon · WASD vola · Tieni/Rilascia Clic SX bomba · F1 grafica · Esc pausa",
                        "Armaguiddon-Bomber · WASD fliegen · LMT halten/loslassen Bombe · F1 Grafik · Esc Pause",
                    ),
                    _ => t(
                        lang,
                        "Armaguiddon · Mouse / WASD steer · Hold Space accelerate · F1 graphics · Esc pause",
                        "Armaguiddon · Souris / ZQSD piloter · Maintenir Espace accélérer · F1 graphismes · Échap pause",
                        "Armaguiddon · Ratón / WASD pilotar · Mantén Espacio acelerar · F1 gráficos · Esc pausa",
                        "Armaguiddon · Mouse / WASD pilota · Tieni Spazio accelera · F1 grafica · Esc pausa",
                        "Armaguiddon · Maus / WASD steuern · Leertaste halten beschleunigen · F1 Grafik · Esc Pause",
                    ),
                }
            } else if now_fp {
                t(
                    lang,
                    "First-person look · Mouse look · Scroll zoom · MClick exit · F1 graphics · Esc pause",
                    "Vue 1re pers. · Souris regarder · Molette zoom · Clic milieu quitter · F1 graphismes · Échap pause",
                    "Vista 1.ª pers. · Ratón mirar · Rueda zoom · Clic central salir · F1 gráficos · Esc pausa",
                    "Visuale 1ª pers. · Mouse guarda · Rotella zoom · Clic centr. esci · F1 grafica · Esc pausa",
                    "Ego-Perspektive · Maus umsehen · Mausrad Zoom · Mittelklick zurück · F1 Grafik · Esc Pause",
                )
            } else {
                t(
                    lang,
                    "WASD move · Alt sneak · Space jump · Click shoot · RMB strafe · C crouch · G grimace · MClick look · F1 graphics · F2 UI · F6 photo · F5/F9 quicksave · Esc pause",
                    "ZQSD/WASD bouger · Alt discret · Espace saut · Clic G tir · Clic D verrou · C roulade · G grimace · Clic M vue · F1 graph. · F2 UI · F6 photo · F5/F9 sauv. · Échap pause",
                    "WASD mover · Alt sigilo · Espacio saltar · Clic I disparo · Clic D fijar · C rodar · G mueca · Clic C vista · F1 gráf. · F2 UI · F6 foto · F5/F9 guard. · Esc pausa",
                    "WASD muovi · Alt furtivo · Spazio salta · Clic SX spara · Clic DX aggancia · C rotola · G smorfia · Clic C visuale · F1 graf. · F2 UI · F6 foto · F5/F9 salva · Esc pausa",
                    "WASD bewegen · Alt schleichen · Leertaste Sprung · LMT Schuss · RMT Ziel · C ducken · G Grimasse · MMT Sicht · F1 Grafik · F2 UI · F6 Foto · F5/F9 Schnells. · Esc Pause",
                )
            };
            let hint = painter.layout_no_wrap(hint.to_owned(), body(13.0), LILAC.gamma_multiply(0.85));
            let at = screen.left_bottom() + egui::vec2(pad_margin + 10.0, -pad_margin - 6.0 - hint.size().y);
            let rect = egui::Rect::from_min_size(at, hint.size()).expand2(egui::vec2(10.0, 5.0));
            painter.rect_filled(rect, 8.0, NIGHT.gamma_multiply(0.55));
            painter.galley(at, hint, MIST);
        }
        self.draw_graphics_toast(&painter, screen, lang);
        self.draw_quicksave_toast(&painter, screen);
        (self.pending_action.take(), false)
    }

    /// Fullscreen Bink (`.bik`) video cutscene overlay: renders the decoded 4:3
    /// frame letterboxed on pure black, allows skipping with keyboard or gamepad
    /// after a brief grace window, and fires the queued level transition on EOF.
    fn video_cutscene_frame(&mut self, ui: &mut egui::Ui, pad: GamepadFrame, controller_name: Option<&str>, lang: Language) -> Option<ViewAction> {
        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0.0, egui::Color32::BLACK);

        let (skip_key, any_key) = ui.input(|i| {
            let skip = i.key_pressed(Key::Escape)
                || i.key_pressed(Key::Enter)
                || i.key_pressed(Key::Space)
                || i.key_pressed(Key::Tab);
            let any = !i.keys_down.is_empty() || i.pointer.any_click();
            (skip, any)
        });
        let skip_pad = pad.start_pressed || pad.south_pressed || pad.east_pressed;

        let mut advance = false;
        if let Some(vid) = self.active_video.as_mut() {
            if any_key || pad.active_this_frame {
                vid.hint_until = Instant::now() + Duration::from_secs(3);
            }
            let can_skip = vid.started.elapsed().as_secs_f32() > 0.45;
            if can_skip && (skip_key || skip_pad) {
                self.ach_events.skipped_cutscene = true;
                log::info!("{}: user skipped video cutscene `{}`", self.name, vid.player.filename);
                advance = true;
            } else if let Some(tex) = vid.player.poll(ui.ctx()) {
                // Rayman 3 PC `.bik` files are stored at 320x400 (anamorphic 4:3);
                // stretch cleanly to 4:3 letterboxed inside the viewport.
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
            } else if vid.player.is_finished() {
                log::info!("{}: video cutscene `{}` finished", self.name, vid.player.filename);
                advance = true;
            }

            // Subtle translucent skip hint in the bottom-right corner.
            let rem = vid.hint_until.saturating_duration_since(Instant::now()).as_secs_f32();
            if rem > 0.0 {
                let alpha = (rem / 0.6).clamp(0.0, 1.0);
                let hint_text = if self.using_gamepad {
                    let ps = controller_name.is_some_and(|n| ControllerKind::from_name(n) == ControllerKind::PlayStation);
                    if ps {
                        t(
                            lang,
                            "Cross / Options — Skip Cutscene",
                            "Croix / Options — Passer la cinématique",
                            "Cruz / Options — Saltar cinemática",
                            "Croce / Options — Salta filmato",
                            "Kreuz / Options — Sequenz überspringen",
                        )
                    } else {
                        t(
                            lang,
                            "A / Start — Skip Cutscene",
                            "A / Start — Passer la cinématique",
                            "A / Start — Saltar cinemática",
                            "A / Start — Salta filmato",
                            "A / Start — Sequenz überspringen",
                        )
                    }
                } else {
                    t(
                        lang,
                        "Enter / Space / Esc — Skip Cutscene",
                        "Entrée / Espace / Échap — Passer la cinématique",
                        "Intro / Espacio / Esc — Saltar cinemática",
                        "Invio / Spazio / Esc — Salta filmato",
                        "Enter / Leertaste / Esc — Sequenz überspringen",
                    )
                };
                let galley = painter.layout_no_wrap(hint_text.to_owned(), semibold(14.0), MIST.gamma_multiply(alpha));
                let pos = screen.right_bottom() - galley.size() - egui::vec2(26.0, 22.0);
                let bg = egui::Rect::from_min_size(pos, galley.size()).expand2(egui::vec2(12.0, 7.0));
                painter.rect_filled(bg, 8.0, NIGHT.gamma_multiply(0.68 * alpha));
                painter.galley(pos, galley, MIST.gamma_multiply(alpha));
            }
        }

        if advance {
            if let Some(mut vid) = self.active_video.take() {
                while let Some(next_req) = vid.queue.pop_front() {
                    if let Some(next_player) = crate::video::VideoPlayer::open(
                        &self.data_dir,
                        &next_req.filename,
                        vid.language_index,
                        vid.master_volume,
                    ) {
                        let now = Instant::now();
                        vid.player = next_player;
                        vid.started = now;
                        vid.hint_until = now + Duration::from_secs(4);
                        self.active_video = Some(vid);
                        return None;
                    }
                }
                return vid.after_action.take();
            }
        }
        None
    }

    /// Modal prompt shown after every 10th Teensie Highway wipeout (`sk8_00`,
    /// `sk8_10`, `sk8_20`), offering to skip ahead with the full highway score
    /// or take 10 more attempts before asking again.
    fn sk8_skip_prompt_frame(
        &mut self,
        ui: &mut egui::Ui,
        pad: GamepadFrame,
        _controller_name: Option<&str>,
        lang: Language,
    ) -> (Option<ViewAction>, bool) {
        let p = current();
        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0.0, p.scrim_color());

        let (fails, full_score) = self
            .scene()
            .and_then(|s| s.world())
            .map(|w| (w.sk8_fails, w.sk8_full_score()))
            .unwrap_or((10, 8000));

        let (kb_up, kb_down, kb_ok, kb_cancel) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::W) || i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::A),
                i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::S) || i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::D),
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Space),
                i.key_pressed(Key::Escape),
            )
        });
        if pad.nav_down || pad.nav_right || kb_down {
            self.sk8_skip_focus = (self.sk8_skip_focus + 1) % 2;
        }
        if pad.nav_up || pad.nav_left || kb_up {
            self.sk8_skip_focus = (self.sk8_skip_focus + 1) % 2;
        }

        // `Some(true)` = Skip with full score; `Some(false)` = Keep trying (10 more attempts).
        let mut decision: Option<bool> = if kb_cancel || pad.east_pressed || pad.start_pressed {
            Some(false)
        } else if pad.south_pressed || kb_ok {
            Some(self.sk8_skip_focus == 1)
        } else {
            None
        };

        let card_inner_w = (440.0f32.min(screen.width() - 84.0)).max(280.0);
        egui::Area::new(egui::Id::unique("sk8_skip_prompt_card"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(p.modal_fill())
                    .stroke(egui::Stroke::new(1.5, p.accent.gamma_multiply(0.75)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        ui.set_width(card_inner_w);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Skip Teensie Highway?",
                                    "Passer la Route des Ptizêtres ?",
                                    "¿Saltar la Autopista Diminuta?",
                                    "Saltare l'Autostrada dei Teens?",
                                    "Kleinling-Highway überspringen?",
                                ))
                                .font(display(34.0))
                                .color(p.ink),
                            );
                            ui.add_space(6.0);
                            let wiped_msg = match lang {
                                Language::English => format!("You've wiped out {fails} times on this highway."),
                                Language::French => format!("Vous avez chuté {fails} fois sur cette route."),
                                Language::Spanish => format!("Has caído {fails} veces en esta autopista."),
                                Language::Italian => format!("Sei caduto {fails} volte su questa autostrada."),
                                Language::German => format!("Du bist {fails}-mal auf diesem Highway gescheitert."),
                            };
                            ui.label(egui::RichText::new(wiped_msg).font(semibold(16.0)).color(p.accent));
                            ui.add_space(6.0);
                            let score_str = group_digits(full_score.max(0) as usize);
                            let desc_msg = match lang {
                                Language::English => format!(
                                    "Skip ahead to the next stage with the full +{score_str} bonus score, or keep trying?"
                                ),
                                Language::French => format!(
                                    "Passer au niveau suivant avec le bonus complet de +{score_str} pts, ou continuer d'essayer ?"
                                ),
                                Language::Spanish => format!(
                                    "¿Saltar a la siguiente fase con la puntuación completa de +{score_str} o seguir intentando?"
                                ),
                                Language::Italian => format!(
                                    "Saltare al livello successivo con il bonus completo di +{score_str} punti, o riprovare?"
                                ),
                                Language::German => format!(
                                    "Mit vollem +{score_str}-Punktebonus zum nächsten Abschnitt springen oder weiter versuchen?"
                                ),
                            };
                            ui.label(egui::RichText::new(desc_msg).font(body(14.0)).color(p.ink_muted));
                            ui.add_space(18.0);

                            let btn_size = egui::vec2(card_inner_w, 42.0);
                            let skip_btn_lbl = match lang {
                                Language::English => format!("Yes — Skip Highway (+{score_str} Full Score)"),
                                Language::French => format!("Oui — Passer (+{score_str} score max)"),
                                Language::Spanish => format!("Sí — Saltar (+{score_str} puntos máx.)"),
                                Language::Italian => format!("Sì — Salta (+{score_str} punti max)"),
                                Language::German => format!("Ja — Überspringen (+{score_str} volle Punkte)"),
                            };
                            let options = [
                                (
                                    false,
                                    t(
                                        lang,
                                        "Ask again later",
                                        "Demander plus tard",
                                        "Preguntar más tarde",
                                        "Chiedi più tardi",
                                        "Später nochmal fragen",
                                    )
                                    .to_owned(),
                                    p.ink,
                                    p.surface,
                                ),
                                (true, skip_btn_lbl, p.on_accent, p.accent),
                            ];
                            for (idx, (is_skip, label, text_col, fill)) in options.into_iter().enumerate() {
                                let focused = idx == self.sk8_skip_focus;
                                let mut btn = egui::Button::new(egui::RichText::new(label).font(semibold(16.0)).color(text_col))
                                    .fill(fill)
                                    .corner_radius(8.0);
                                if focused {
                                    btn = btn.stroke(egui::Stroke::new(2.0, p.ink));
                                } else if is_skip {
                                    btn = btn.stroke(egui::Stroke::NONE);
                                }
                                let resp = ui.add_sized(btn_size, btn);
                                if resp.hovered() {
                                    self.sk8_skip_focus = idx;
                                }
                                if resp.clicked() {
                                    decision = Some(is_skip);
                                }
                                if idx == 0 {
                                    ui.add_space(10.0);
                                }
                            }
                        });
                    });
            });

        match decision {
            Some(false) => {
                self.sk8_skip_prompt = false;
                log::info!("{}: player declined Teensie Highway skip at {fails} fails (+10 more attempts)", self.name);
            }
            Some(true) => {
                self.sk8_skip_prompt = false;
                if let State::Ready(scene) = &mut self.state {
                    if let Some(world) = scene.world_mut() {
                        if let Some(target) = world.skip_teensie_highway_with_full_score() {
                            log::info!(
                                "{}: player skipped Teensie Highway (+{} full score) -> `{target}`",
                                self.name,
                                full_score
                            );
                        }
                    }
                }
            }
            None => {}
        }
        (self.pending_action.take(), false)
    }

    /// In-game Pause Menu overlay (`Esc` / `Start` while playing): freezes simulation,
    /// unlocks mouse cursor, auto-sizes to fit dynamic status notes without
    /// ever overflowing its frame, supports both mouse and controller D-Pad/stick
    /// navigation, and offers Resume, Save Progress, Settings, Skip Cutscene,
    /// Restart Stage, Free Camera, and Save & Return to Menu.
    fn pause_menu_frame(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        dlss_available: bool,
        pad: GamepadFrame,
        controller_name: Option<&str>,
    ) -> (Option<ViewAction>, bool) {
        let p = current();
        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0.0, p.scrim_color());

        let lang = settings.language;
        if self.pause_settings_open {
            let changed = self.pause_settings_frame(ui, screen, settings, dlss_available, pad, controller_name);
            self.draw_graphics_toast(&painter, screen, settings.language);
            return (self.pending_action.take(), changed);
        }
        if self.pause_cheats_open {
            self.pause_cheats_frame(ui, screen, pad, lang);
            self.draw_graphics_toast(&painter, screen, lang);
            return (self.pending_action.take(), false);
        }

        let stage_label = localize_stage_label(&self.name, lang);
        let is_credits = self.name.eq_ignore_ascii_case("staff");
        let is_skippable = self.scene().and_then(|s| s.world()).is_some_and(|w| w.is_cutscene_skippable());
        let (score, cages, play_time) = self
            .scene()
            .and_then(|s| s.world())
            .map(|w| {
                let hud = w.hud_snapshot();
                (hud.score_total, hud.cages_total, w.save_state().play_time_secs)
            })
            .unwrap_or((0, 0, 0.0));

        let skippable_stage = self.scene().and_then(|s| s.world()).and_then(|w| w.skippable_stage());

        let quicksave_block = self
            .scene()
            .and_then(|s| s.world())
            .and_then(|w| w.quicksave_block_reason(&self.name));
        let has_quicksave = crate::save::quicksave_path().is_some_and(|p| p.exists());

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum PauseItem {
            Resume,
            SkipCutscene,
            SkipStage(r3_sim::SkippableStage),
            Quicksave,
            Quickload,
            Save,
            Settings,
            Cheats,
            PhotoMode,
            SkipCredits,
            Restart,
            FreeCam,
            QuitMenu,
        }
        let mut items = vec![PauseItem::Resume];
        if let Some(stage) = skippable_stage {
            items.push(PauseItem::SkipStage(stage));
        } else if is_skippable {
            items.push(PauseItem::SkipCutscene);
        }
        items.push(PauseItem::Quicksave);
        if has_quicksave {
            items.push(PauseItem::Quickload);
        }
        if self.session.campaign_slot().is_some() {
            items.push(PauseItem::Save);
        }
        items.push(PauseItem::Settings);
        items.push(PauseItem::Cheats);
        items.push(PauseItem::PhotoMode);
        if is_credits {
            items.push(PauseItem::SkipCredits);
        }
        items.push(PauseItem::Restart);
        items.push(PauseItem::FreeCam);
        items.push(PauseItem::QuitMenu);

        let count = items.len();
        self.pause_focus = self.pause_focus.min(count.saturating_sub(1));
        if pad.nav_down {
            self.pause_focus = (self.pause_focus + 1) % count;
        }
        if pad.nav_up {
            self.pause_focus = (self.pause_focus + count - 1) % count;
        }
        let mut chosen: Option<PauseItem> = pad.south_pressed.then(|| items[self.pause_focus]);

        let card_inner_w = (360.0f32.min(screen.width() - 92.0)).max(240.0);
        let card_outer_w = card_inner_w + 52.0;
        let mut action = None;

        // Vertical Stage Collection Stats stack positioned cleanly to the left of
        // the centered Pause Menu card whenever playing a campaign stage.
        if let Some((_, world_info, stage_info)) = r3_sim::campaign::find_stage(&self.name) {
            if stage_info.playable {
                let (stage_counts, world_counts) = self
                    .scene()
                    .and_then(|s| s.world())
                    .map(|w| {
                        let st = w.save_state();
                        (st.stage_counts(stage_info.id), st.world_counts(world_info.env))
                    })
                    .unwrap_or_else(|| {
                        (
                            r3_sim::CollectibleCounts {
                                cages_found: 0,
                                cages_total: usize::from(stage_info.cages),
                                matuvus_found: 0,
                                matuvus_total: usize::from(stage_info.matuvus),
                                tribelles_found: 0,
                                tribelles_total: usize::from(stage_info.tribelles),
                                secrets_found: 0,
                                secrets_total: usize::from(stage_info.secrets),
                            },
                            r3_sim::CollectibleCounts::default(),
                        )
                    });
                let gap = 18.0f32;
                let max_left_space = (screen.width() - card_outer_w) * 0.5 - gap - 16.0;
                if max_left_space >= 196.0 {
                    let stats_outer_w = max_left_space.min(248.0);
                    let stats_inner_w = (stats_outer_w - 36.0).max(160.0);
                    let offset_x = -(card_outer_w * 0.5 + gap + stats_outer_w * 0.5);
                    let world_accent = p.adapt_accent(world_info.accent_rgb);
                    let found_sum = stage_counts.found_sum();
                    let total_sum = stage_counts.total_sum();
                    let all_done = stage_counts.is_complete();

                    egui::Area::new(egui::Id::unique("pause_stage_stats_card"))
                        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(offset_x, 0.0))
                        .order(egui::Order::Foreground)
                        .show(ui.ctx(), |ui| {
                            egui::Frame::NONE
                                .fill(p.modal_fill())
                                .stroke(egui::Stroke::new(1.5, p.border))
                                .corner_radius(14.0)
                                .inner_margin(egui::Margin::symmetric(18, 18))
                                .show(ui, |ui| {
                                    ui.set_width(stats_inner_w);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            let (dot_r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                                            ui.painter().circle_filled(dot_r.center(), 4.0, world_accent);
                                            ui.label(
                                                egui::RichText::new(t(
                                                    lang,
                                                    "STAGE STATS",
                                                    "STATS DU NIVEAU",
                                                    "DATOS DE FASE",
                                                    "STAT. LIVELLO",
                                                    "ABSCHNITTSDATEN",
                                                ))
                                                .font(semibold(11.5))
                                                .color(p.ink_muted),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(i18n::stage_title(stage_info.id, stage_info.title, lang))
                                                .font(semibold(16.0))
                                                .color(p.ink),
                                        );
                                        ui.label(
                                            egui::RichText::new(i18n::world_name(world_info.env, lang))
                                                .font(body(12.0))
                                                .color(world_accent),
                                        );
                                        ui.add_space(10.0);

                                        // Overall stage collectibles progress bar
                                        let pct = if total_sum > 0 {
                                            (found_sum as f32 / total_sum as f32).clamp(0.0, 1.0)
                                        } else {
                                            1.0
                                        };
                                        let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(stats_inner_w, 6.0), egui::Sense::hover());
                                        ui.painter().rect_filled(bar_rect, 3.0, p.recessed);
                                        if pct > 0.0 {
                                            let fill_w = (bar_rect.width() * pct).max(4.0).min(bar_rect.width());
                                            let fill_rect = egui::Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, bar_rect.height()));
                                            ui.painter().rect_filled(fill_rect, 3.0, if all_done { p.emerald } else { world_accent });
                                        }
                                        ui.add_space(4.0);
                                        let summary_text = if total_sum == 0 {
                                            t(
                                                lang,
                                                "No collectibles in this stage",
                                                "Aucun objet à trouver ici",
                                                "Sin coleccionables en esta fase",
                                                "Nessun oggetto in questo livello",
                                                "Keine Sammelobjekte hier",
                                            )
                                            .to_owned()
                                        } else if all_done {
                                            match lang {
                                                Language::English => format!("100% · All {total_sum} found ✓"),
                                                Language::French => format!("100% · Tous trouvés ({total_sum}) ✓"),
                                                Language::Spanish => format!("100% · Todos hallados ({total_sum}) ✓"),
                                                Language::Italian => format!("100% · Tutti trovati ({total_sum}) ✓"),
                                                Language::German => format!("100% · Alle {total_sum} gefunden ✓"),
                                            }
                                        } else {
                                            let rem = stage_counts.remaining_sum();
                                            match lang {
                                                Language::English => format!("{found_sum} / {total_sum} collected · {rem} left"),
                                                Language::French => format!("{found_sum} / {total_sum} trouvés · {rem} restants"),
                                                Language::Spanish => format!("{found_sum} / {total_sum} recogidos · {rem} rest."),
                                                Language::Italian => format!("{found_sum} / {total_sum} raccolti · {rem} rim."),
                                                Language::German => format!("{found_sum} / {total_sum} gesammelt · {rem} übrig"),
                                            }
                                        };
                                        ui.label(
                                            egui::RichText::new(summary_text)
                                                .font(body(11.5))
                                                .color(if all_done { p.emerald } else { p.ink_muted }),
                                        );
                                        ui.add_space(10.0);

                                        // Vertical stack of stage collection stat rows
                                        let stat_rows = [
                                            (
                                                t(lang, "Teensie Cages", "Cages Ptizêtres", "Jaulas Diminutos", "Gabbie Teens", "Kleinling-Käfige"),
                                                stage_counts.cages_found,
                                                stage_counts.cages_total,
                                                p.amber,
                                            ),
                                            (
                                                t(lang, "Matuvus", "Matuvus", "Matuvus", "Matuvu", "Matuvus"),
                                                stage_counts.matuvus_found,
                                                stage_counts.matuvus_total,
                                                p.mint,
                                            ),
                                            (
                                                t(lang, "Tribelles", "Tribelles", "Tribelles", "Tribelle", "Tribelles"),
                                                stage_counts.tribelles_found,
                                                stage_counts.tribelles_total,
                                                p.violet,
                                            ),
                                            (
                                                t(lang, "Secrets", "Secrets", "Secretos", "Segreti", "Geheimnisse"),
                                                stage_counts.secrets_found,
                                                stage_counts.secrets_total,
                                                p.amber,
                                            ),
                                        ];
                                        for (row_idx, (label, found, total, col)) in stat_rows.into_iter().enumerate() {
                                            let has_any = total > 0;
                                            let row_done = has_any && found >= total;
                                            let accent = if !has_any {
                                                p.ink_muted.gamma_multiply(0.45)
                                            } else if row_done {
                                                p.emerald
                                            } else {
                                                col
                                            };
                                            let fill = if row_done {
                                                if p.dark { p.recessed.gamma_multiply(0.95) } else { p.surface }
                                            } else if has_any {
                                                if p.dark { p.recessed.gamma_multiply(0.85) } else { p.surface.gamma_multiply(0.7) }
                                            } else if p.dark {
                                                p.recessed.gamma_multiply(0.45)
                                            } else {
                                                p.locked_card
                                            };
                                            let stroke = if row_done {
                                                egui::Stroke::new(1.0, p.emerald.gamma_multiply(0.55))
                                            } else if has_any {
                                                egui::Stroke::new(1.0, p.border.gamma_multiply(0.85))
                                            } else {
                                                egui::Stroke::new(1.0, p.divider)
                                            };
                                            let resp = egui::Frame::NONE
                                                .fill(fill)
                                                .stroke(stroke)
                                                .corner_radius(9.0)
                                                .inner_margin(egui::Margin::symmetric(12, 9))
                                                .show(ui, |ui| {
                                                    ui.set_width((stats_inner_w - 24.0).max(120.0));
                                                    ui.horizontal(|ui| {
                                                        ui.vertical(|ui| {
                                                            ui.label(
                                                                egui::RichText::new(label)
                                                                    .font(semibold(13.0))
                                                                    .color(if has_any { p.ink } else { p.ink_muted.gamma_multiply(0.62) }),
                                                            );
                                                            let sub = if !has_any {
                                                                t(
                                                                    lang,
                                                                    "None in stage",
                                                                    "Aucun ici",
                                                                    "Ninguno aquí",
                                                                    "Nessuno qui",
                                                                    "Keine hier",
                                                                )
                                                                .to_owned()
                                                            } else if row_done {
                                                                t(
                                                                    lang,
                                                                    "Complete ✓",
                                                                    "Complet ✓",
                                                                    "Completo ✓",
                                                                    "Completo ✓",
                                                                    "Vollständig ✓",
                                                                )
                                                                .to_owned()
                                                            } else {
                                                                format!(
                                                                    "{} {}",
                                                                    total - found,
                                                                    t(lang, "remaining", "restants", "restantes", "rimasti", "übrig")
                                                                )
                                                            };
                                                            ui.label(
                                                                egui::RichText::new(sub)
                                                                    .font(body(11.0))
                                                                    .color(if row_done { p.emerald } else { p.ink_muted.gamma_multiply(0.82) }),
                                                            );
                                                        });
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            let val = if has_any {
                                                                format!("{found}/{total}")
                                                            } else {
                                                                "—".to_owned()
                                                            };
                                                            ui.label(
                                                                egui::RichText::new(val)
                                                                    .font(semibold(16.5))
                                                                    .color(accent),
                                                            );
                                                        });
                                                    });
                                                })
                                                .response;
                                            // Crisp colored accent strip on the left edge of each stat tile
                                            let strip = egui::Rect::from_min_size(
                                                egui::pos2(resp.rect.min.x + 1.5, resp.rect.min.y + 6.0),
                                                egui::vec2(3.0, (resp.rect.height() - 12.0).max(8.0)),
                                            );
                                            ui.painter().rect_filled(strip, 1.5, accent);
                                            if row_idx + 1 < 4 {
                                                ui.add_space(7.0);
                                            }
                                        }

                                        if world_counts.total_sum() > 0 {
                                            ui.add_space(10.0);
                                            let sep = ui.allocate_exact_size(egui::vec2(stats_inner_w, 1.0), egui::Sense::hover()).0;
                                            ui.painter().rect_filled(sep, 0.0, p.divider);
                                            ui.add_space(7.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(t(
                                                        lang,
                                                        "World Total",
                                                        "Total du monde",
                                                        "Total del mundo",
                                                        "Totale mondo",
                                                        "Welt-Gesamt",
                                                    ))
                                                    .font(body(11.5))
                                                    .color(p.ink_muted),
                                                );
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    let w_done = world_counts.is_complete();
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} / {}",
                                                            world_counts.found_sum(),
                                                            world_counts.total_sum()
                                                        ))
                                                        .font(semibold(12.5))
                                                        .color(if w_done { p.emerald } else { p.accent }),
                                                    );
                                                });
                                            });
                                        }
                                    });
                                });
                        });
                }
            }
        }

        let active_note = self
            .pause_note
            .as_ref()
            .filter(|(_, at)| at.elapsed().as_secs_f32() < 3.5)
            .map(|(note, _)| note.clone());

        if self.brand_logo.is_none() {
            self.brand_logo = crate::ui::load_brand_logo(ui.ctx());
        }
        let pause_logo = self.brand_logo.clone();

        egui::Area::new(egui::Id::unique("pause_menu_card"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(p.modal_fill())
                    .stroke(egui::Stroke::new(1.5, p.border))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(26, 20))
                    .show(ui, |ui| {
                        ui.set_width(card_inner_w);
                        ui.vertical_centered(|ui| {
                            if let Some(logo) = &pause_logo {
                                let sz = logo.resolution_vec2();
                                let aspect = (sz.x / sz.y.max(1.0)).max(0.5);
                                let lh = 88.0f32;
                                let lw = (lh * aspect).min(card_inner_w * 0.65);
                                let lh = lw / aspect;
                                ui.add(egui::Image::new((logo.id(), egui::vec2(lw, lh))));
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(t(lang, "PAUSED", "PAUSE", "EN PAUSA", "IN PAUSA", "PAUSIERT"))
                                        .font(semibold(13.5))
                                        .color(p.ink_muted),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(t(lang, "Paused", "Pause", "Pausa", "Pausa", "Pausiert"))
                                        .font(display(40.0))
                                        .color(p.ink),
                                );
                            }
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(&stage_label).font(semibold(16.0)).color(p.accent));
                            let meta = match self.session {
                                PlaySession::Campaign { slot, revisit_env } => {
                                    let tag = if revisit_env != 0 {
                                        t(lang, " · Replay", " · Rejouer", " · Repetir", " · Rigioca", " · Wiederh.")
                                    } else {
                                        ""
                                    };
                                    format!(
                                        "{} {}{tag} · {} {} · {} {} · {}",
                                        t(lang, "Slot", "Empl.", "Ranura", "Slot", "Slot"),
                                        slot + 1,
                                        t(lang, "Score", "Score", "Puntos", "Punti", "Punkte"),
                                        group_digits(score.max(0) as usize),
                                        t(lang, "Cages", "Cages", "Jaulas", "Gabbie", "Käfige"),
                                        cages,
                                        crate::save::format_play_time(play_time)
                                    )
                                }
                                PlaySession::Sandbox => t(
                                    lang,
                                    "Free Play · Campaign saves unaffected",
                                    "Jeu libre · Sauvegardes intactes",
                                    "Juego libre · Partidas intactas",
                                    "Gioco libero · Salvataggi intatti",
                                    "Freies Spiel · Kampagnenspielstände sicher",
                                )
                                .to_owned(),
                            };
                            ui.label(egui::RichText::new(meta).font(body(13.0)).color(p.ink_muted));
                            ui.add_space(10.0);

                            if let Some(note) = &active_note {
                                ui.label(egui::RichText::new(note).font(semibold(14.0)).color(p.accent));
                                ui.add_space(8.0);
                            } else {
                                ui.add_space(4.0);
                            }

                            let btn_size = egui::vec2(card_inner_w, 38.0);
                            for (idx, &item) in items.iter().enumerate() {
                                let focused = self.using_gamepad && idx == self.pause_focus;
                                let (label, text_col, fill, font_sz) = match item {
                                    PauseItem::Resume => (
                                        t(lang, "Resume", "Reprendre", "Reanudar", "Riprendi", "Fortsetzen").to_owned(),
                                        p.on_accent,
                                        p.accent,
                                        16.0,
                                    ),
                                    PauseItem::SkipCutscene => (
                                        t(
                                            lang,
                                            "Skip Cutscene",
                                            "Passer la cinématique",
                                            "Saltar cinemática",
                                            "Salta filmato",
                                            "Sequenz überspringen",
                                        )
                                        .to_owned(),
                                        p.ink,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::SkipStage(r3_sim::SkippableStage::IntroFlight) => (
                                        t(
                                            lang,
                                            "Skip Intro Flight",
                                            "Passer le vol d'intro",
                                            "Saltar vuelo inicial",
                                            "Salta volo introduttivo",
                                            "Introflug überspringen",
                                        )
                                        .to_owned(),
                                        p.accent,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::SkipStage(r3_sim::SkippableStage::TeensieHighway { full_score }) => {
                                        let sc = group_digits(full_score.max(0) as usize);
                                        let lbl = match lang {
                                            Language::English => format!("Skip Teensie Highway (+{sc} Full Score)"),
                                            Language::French => format!("Passer la Route (+{sc} pts max)"),
                                            Language::Spanish => format!("Saltar Autopista (+{sc} pts máx.)"),
                                            Language::Italian => format!("Salta Autostrada (+{sc} pti max)"),
                                            Language::German => format!("Highway überspringen (+{sc} Pkt.)"),
                                        };
                                        (lbl, p.accent, p.surface, 15.0)
                                    }
                                    PauseItem::SkipStage(r3_sim::SkippableStage::BoatLevel { full_score }) => {
                                        let sc = group_digits(full_score.max(0) as usize);
                                        let lbl = match lang {
                                            Language::English => format!("Skip Boat Level (+{sc} Full Score)"),
                                            Language::French => format!("Passer le bateau (+{sc} pts max)"),
                                            Language::Spanish => format!("Saltar nivel del barco (+{sc} pts máx.)"),
                                            Language::Italian => format!("Salta livello barca (+{sc} pti max)"),
                                            Language::German => format!("Bootslevel überspringen (+{sc} Pkt.)"),
                                        };
                                        (lbl, p.accent, p.surface, 15.0)
                                    }
                                    PauseItem::Quicksave => {
                                        if quicksave_block.is_some() {
                                            (
                                                t(
                                                    lang,
                                                    "Quicksave (F5 · Unavailable)",
                                                    "Sauvegarde rapide (F5 · Indispo.)",
                                                    "Guardado rápido (F5 · No disp.)",
                                                    "Salvataggio rapido (F5 · Non disp.)",
                                                    "Schnellspeichern (F5 · Gesperrt)",
                                                )
                                                .to_owned(),
                                                p.ink_muted.gamma_multiply(0.68),
                                                p.recessed,
                                                14.5,
                                            )
                                        } else {
                                            (
                                                t(
                                                    lang,
                                                    "Quicksave (F5)",
                                                    "Sauvegarde rapide (F5)",
                                                    "Guardado rápido (F5)",
                                                    "Salvataggio rapido (F5)",
                                                    "Schnellspeichern (F5)",
                                                )
                                                .to_owned(),
                                                p.emerald,
                                                p.surface,
                                                15.0,
                                            )
                                        }
                                    }
                                    PauseItem::Quickload => (
                                        t(
                                            lang,
                                            "Load Last Quicksave (F9)",
                                            "Charger sauvegarde rapide (F9)",
                                            "Cargar guardado rápido (F9)",
                                            "Carica salvataggio rapido (F9)",
                                            "Schnellspeicherung laden (F9)",
                                        )
                                        .to_owned(),
                                        p.cyan,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::Save => {
                                        let slot = self.session.campaign_slot().unwrap_or(0) + 1;
                                        let lbl = match lang {
                                            Language::English => format!("Save Progress (Slot {slot})"),
                                            Language::French => format!("Sauvegarder (Emplacement {slot})"),
                                            Language::Spanish => format!("Guardar progreso (Ranura {slot})"),
                                            Language::Italian => format!("Salva progressi (Slot {slot})"),
                                            Language::German => format!("Fortschritt speichern (Slot {slot})"),
                                        };
                                        (lbl, p.ink, p.surface, 15.0)
                                    }
                                    PauseItem::Settings => (
                                        t(lang, "Settings", "Options", "Opciones", "Opzioni", "Optionen").to_owned(),
                                        p.ink,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::Cheats => {
                                        if !self.are_cheats_unlocked() {
                                            (
                                                t(
                                                    lang,
                                                    "Cheats (Beat Game to Unlock)",
                                                    "Codes (Finir le jeu)",
                                                    "Trucos (Completa el juego)",
                                                    "Trucchi (Completa il gioco)",
                                                    "Cheats (Spiel durchspielen)",
                                                )
                                                .to_owned(),
                                                p.ink_muted.gamma_multiply(0.68),
                                                p.recessed,
                                                14.5,
                                            )
                                        } else {
                                            let active = self.cheats.active_count();
                                            if active > 0 {
                                                let lbl = match lang {
                                                    Language::English => format!("Cheats ({active} active)"),
                                                    Language::French => format!("Codes ({active} actif(s))"),
                                                    Language::Spanish => format!("Trucos ({active} activos)"),
                                                    Language::Italian => format!("Trucchi ({active} attivi)"),
                                                    Language::German => format!("Cheats ({active} aktiv)"),
                                                };
                                                (lbl, p.accent, p.surface, 15.0)
                                            } else {
                                                (
                                                    t(lang, "Cheats", "Codes", "Trucos", "Trucchi", "Cheats").to_owned(),
                                                    p.ink,
                                                    p.surface,
                                                    15.0,
                                                )
                                            }
                                        }
                                    }
                                    PauseItem::PhotoMode => (
                                        t(
                                            lang,
                                            "Photo Mode (F6)",
                                            "Mode Photo (F6)",
                                            "Modo Foto (F6)",
                                            "Modalità Foto (F6)",
                                            "Fotomodus (F6)",
                                        )
                                        .to_owned(),
                                        p.ink,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::SkipCredits => (
                                        t(
                                            lang,
                                            "Finish Credits",
                                            "Quitter les crédits",
                                            "Terminar créditos",
                                            "Termina i titoli",
                                            "Abspann beenden",
                                        )
                                        .to_owned(),
                                        p.ink,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::Restart => (
                                        t(
                                            lang,
                                            "Restart Stage",
                                            "Recommencer le niveau",
                                            "Reiniciar fase",
                                            "Ricomincia livello",
                                            "Abschnitt neu starten",
                                        )
                                        .to_owned(),
                                        p.ink,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::FreeCam => (
                                        t(
                                            lang,
                                            "Free Camera (P)",
                                            "Caméra libre (P)",
                                            "Cámara libre (P)",
                                            "Telecamera libera (P)",
                                            "Freie Kamera (P)",
                                        )
                                        .to_owned(),
                                        p.ink_muted,
                                        p.recessed,
                                        15.0,
                                    ),
                                    PauseItem::QuitMenu => {
                                        let q = if self.session.campaign_slot().is_some() {
                                            t(
                                                lang,
                                                "Save & Return to Menu",
                                                "Sauvegarder et quitter",
                                                "Guardar y volver al menú",
                                                "Salva e torna al menu",
                                                "Speichern & zum Menü",
                                            )
                                        } else {
                                            t(
                                                lang,
                                                "Return to Menu",
                                                "Retour au menu",
                                                "Volver al menú",
                                                "Torna al menu",
                                                "Zurück zum Menü",
                                            )
                                        };
                                        (q.to_owned(), p.berry, p.recessed, 15.0)
                                    }
                                };
                                let mut btn = egui::Button::new(egui::RichText::new(label).font(semibold(font_sz)).color(text_col))
                                    .fill(fill)
                                    .corner_radius(8.0);
                                if focused {
                                    btn = btn.stroke(egui::Stroke::new(2.0, p.ink));
                                } else if item == PauseItem::Resume {
                                    btn = btn.stroke(egui::Stroke::NONE);
                                }
                                let resp = ui.add_sized(btn_size, btn);
                                if resp.hovered() {
                                    self.pause_focus = idx;
                                }
                                if resp.clicked() {
                                    chosen = Some(item);
                                }
                                if idx + 1 < count {
                                    ui.add_space(8.0);
                                }
                            }
                        });
                    });
            });

        match chosen {
            Some(PauseItem::Resume) => {
                self.paused = false;
            }
            Some(PauseItem::SkipCutscene) => {
                self.paused = false;
                self.skipping_cutscene = true;
                self.ach_events.skipped_cutscene = true;
            }
            Some(PauseItem::SkipStage(_)) => {
                self.paused = false;
                if let State::Ready(scene) = &mut self.state {
                    if let Some(world) = scene.world_mut() {
                        if let Some((kind, target)) = world.skip_stage_with_full_score() {
                            log::info!("{}: player skipped stage {:?} from pause menu -> `{target}`", self.name, kind);
                        }
                    }
                }
            }
            Some(PauseItem::Quicksave) => {
                self.attempt_quicksave(lang);
            }
            Some(PauseItem::Quickload) => {
                if let Some(ql) = self.attempt_quickload(lang) {
                    action = Some(ql);
                }
            }
            Some(PauseItem::Settings) => {
                self.pause_settings_open = true;
                self.pause_settings_focus = 0;
                self.pause_settings_focus_visible = self.using_gamepad || pad.connected;
            }
            Some(PauseItem::Cheats) => {
                if self.are_cheats_unlocked() {
                    self.pause_cheats_open = true;
                    self.pause_cheats_focus = 0;
                    self.cheat_note = None;
                } else {
                    self.pause_note = Some((
                        t(
                            lang,
                            "Finish the campaign to unlock Cheats!",
                            "Terminez la campagne pour débloquer les codes !",
                            "¡Completa la campaña para desbloquear los trucos!",
                            "Completa la campagna per sbloccare i trucchi!",
                            "Schließe die Kampagne ab, um Cheats freizuschalten!",
                        )
                        .to_owned(),
                        Instant::now(),
                    ));
                }
            }
            Some(PauseItem::PhotoMode) => {
                self.paused = false;
                self.toggle_photo_mode();
            }
            Some(PauseItem::Save) => {
                if let PlaySession::Campaign { slot, .. } = self.session {
                    if let State::Ready(scene) = &mut self.state {
                        if let Some(world) = scene.world_mut() {
                            let is_revisit = world.game_flow.revisit_env != 0;
                            world.sync_live_progress_to_save();
                            world.game_flow.save.record_stage_entered(&self.name, is_revisit);
                            if crate::save::write_slot_state_merged(slot, &mut world.game_flow.save) {
                                self.last_saved = Some(Instant::now());
                                self.saved_sync = Some((slot, world.game_flow.save.clone()));
                                let saved_msg = match lang {
                                    Language::English => format!("Saved to Slot {}!", slot + 1),
                                    Language::French => format!("Sauvegardé dans l'emplacement {} !", slot + 1),
                                    Language::Spanish => format!("¡Guardado en la ranura {}!", slot + 1),
                                    Language::Italian => format!("Salvato nello Slot {}!", slot + 1),
                                    Language::German => format!("In Slot {} gespeichert!", slot + 1),
                                };
                                self.pause_note = Some((saved_msg, Instant::now()));
                            } else {
                                self.pause_note = Some((
                                    t(
                                        lang,
                                        "Could not write save file.",
                                        "Impossible d'écrire la sauvegarde.",
                                        "No se pudo guardar la partida.",
                                        "Impossibile salvare il file.",
                                        "Spielstand konnte nicht gespeichert werden.",
                                    )
                                    .to_owned(),
                                    Instant::now(),
                                ));
                            }
                        }
                    }
                }
            }
            Some(PauseItem::SkipCredits) => {
                let save = if let State::Ready(scene) = &mut self.state {
                    if let Some(world) = scene.world_mut() {
                        world.sync_live_progress_to_save();
                        if self.session.campaign_slot().is_some() {
                            world.game_flow.save.record_stage_completed("staff", Some("endgame"), false);
                        }
                        world.save_state().clone()
                    } else {
                        SaveState::default()
                    }
                } else {
                    SaveState::default()
                };
                action = Some(ViewAction::Close {
                    save: self.session.campaign_slot().map(|slot| (slot, save)),
                });
            }
            Some(PauseItem::Restart) => {
                let save = if let State::Ready(scene) = &mut self.state {
                    if let Some(world) = scene.world_mut() {
                        world.sync_live_progress_to_save();
                        world.save_state().clone()
                    } else {
                        SaveState::default()
                    }
                } else {
                    SaveState::default()
                };
                action = Some(ViewAction::ChangeLevel {
                    name: self.name.clone(),
                    play: true,
                    save,
                    session: self.session,
                });
            }
            Some(PauseItem::FreeCam) => {
                self.stop_playing("switched to free camera from pause menu");
            }
            Some(PauseItem::QuitMenu) => {
                let close_save = if let PlaySession::Campaign { slot, .. } = self.session {
                    if let State::Ready(scene) = &mut self.state {
                        if let Some(world) = scene.world_mut() {
                            let is_revisit = world.game_flow.revisit_env != 0;
                            world.sync_live_progress_to_save();
                            world.game_flow.save.record_stage_entered(&self.name, is_revisit);
                            Some((slot, world.save_state().clone()))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                action = Some(ViewAction::Close { save: close_save });
            }
            None => {}
        }

        self.draw_graphics_toast(&painter, screen, lang);
        self.draw_quicksave_toast(&painter, screen);
        (self.pending_action.take().or(action), false)
    }

    /// Embedded in-game Settings overlay opened from the Pause Menu (Display, Graphics, Audio, Controls).
    /// Returns `true` when any setting changed so `App` persists and applies it live.
    fn pause_settings_frame(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        settings: &mut Settings,
        dlss_available: bool,
        pad: GamepadFrame,
        controller_name: Option<&str>,
    ) -> bool {
        use crate::ui::{bumper_badge, cycle_option, step_f32, RowNav, SlotFocus};
        let lang = settings.language;
        let menu_sizes: [(&str, f32); 4] = [
            (t(lang, "Small", "Petit", "Pequeño", "Piccolo", "Klein"), 0.85),
            (t(lang, "Normal", "Normal", "Normal", "Normale", "Normal"), 1.0),
            (t(lang, "Large", "Grand", "Grande", "Grande", "Groß"), 1.2),
            (t(lang, "Larger", "Très grand", "Mayor", "Extra", "Sehr groß"), 1.4),
        ];
        let (kb_up, kb_down, kb_left, kb_right, kb_enter, mouse_moved) = if self.rebinding_action.is_none() {
            ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::Enter),
                    i.pointer.delta().length_sq() > 9.0,
                )
            })
        } else {
            (false, false, false, false, false, false)
        };
        if kb_up || kb_down || kb_left || kb_right || kb_enter || pad.nav_up || pad.nav_down || pad.nav_left || pad.nav_right || pad.l1_pressed || pad.r1_pressed || pad.south_pressed {
            self.pause_settings_focus_visible = true;
        } else if mouse_moved && !pad.active_this_frame {
            self.pause_settings_focus_visible = false;
        }
        let mut moved = false;
        if self.rebinding_action.is_none() {
            if pad.l1_pressed {
                self.pause_settings_tab = (self.pause_settings_tab + 3) % 4;
                self.pause_settings_focus = 0;
            }
            if pad.r1_pressed {
                self.pause_settings_tab = (self.pause_settings_tab + 1) % 4;
                self.pause_settings_focus = 0;
            }
            let count = self.pause_settings_item_count.max(1);
            if self.pause_settings_focus >= count {
                self.pause_settings_focus = count - 1;
            }
            if kb_down || pad.nav_down {
                self.pause_settings_focus = (self.pause_settings_focus + 1) % count;
                moved = true;
            }
            if kb_up || pad.nav_up {
                self.pause_settings_focus = (self.pause_settings_focus + count - 1) % count;
                moved = true;
            }
        } else if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.rebinding_action = None;
        } else if let Some(captured) = ui.input(BindKey::capture_from_egui) {
            if let Some(act) = self.rebinding_action.take() {
                act.set(&mut settings.keybinds, captured);
            }
        }
        let mut nav = RowNav::new(
            self.pause_settings_focus,
            (self.using_gamepad || pad.connected || self.pause_settings_focus_visible) && self.rebinding_action.is_none(),
            moved,
            self.rebinding_action.is_none() && (kb_left || pad.nav_left),
            self.rebinding_action.is_none() && (kb_right || pad.nav_right),
            self.rebinding_action.is_none() && (kb_enter || pad.south_pressed),
        );
        let p = current();
        let card_inner_w = (720.0f32.min(screen.width() - 84.0)).max(380.0);
        let body_max_h = (screen.height() - 220.0).clamp(260.0, 480.0);
        let before = settings.clone();
        let mut go_back = false;

        egui::Area::new(egui::Id::unique("pause_settings_card"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(p.modal_fill())
                    .stroke(egui::Stroke::new(1.5, p.border))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(26, 22))
                    .show(ui, |ui| {
                        ui.set_width(card_inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(t(lang, "Settings", "Options", "Opciones", "Opzioni", "Optionen"))
                                    .font(display(34.0))
                                    .color(p.ink),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let back_lbl = if self.using_gamepad {
                                    match pad.kind {
                                        ControllerKind::PlayStation => t(
                                            lang,
                                            "Back (Circle)",
                                            "Retour (Rond)",
                                            "Volver (Círculo)",
                                            "Indietro (Cerchio)",
                                            "Zurück (Kreis)",
                                        ),
                                        ControllerKind::Nintendo => t(
                                            lang,
                                            "Back (A)",
                                            "Retour (A)",
                                            "Volver (A)",
                                            "Indietro (A)",
                                            "Zurück (A)",
                                        ),
                                        _ => t(
                                            lang,
                                            "Back (B)",
                                            "Retour (B)",
                                            "Volver (B)",
                                            "Indietro (B)",
                                            "Zurück (B)",
                                        ),
                                    }
                                } else {
                                    t(
                                        lang,
                                        "Back (Esc)",
                                        "Retour (Échap)",
                                        "Volver (Esc)",
                                        "Indietro (Esc)",
                                        "Zurück (Esc)",
                                    )
                                };
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new(back_lbl).font(semibold(14.0)).color(p.ink))
                                            .fill(p.surface)
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(96.0, 32.0)),
                                    )
                                    .clicked()
                                {
                                    go_back = true;
                                }
                            });
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if pad.connected {
                                let lb = match pad.kind {
                                    ControllerKind::PlayStation => "L1",
                                    ControllerKind::Nintendo => "L",
                                    _ => "LB",
                                };
                                bumper_badge(ui, lb);
                                ui.add_space(4.0);
                            }
                            for i in 0..4 {
                                let label = i18n::options_tab_label(i, lang);
                                let sel = self.pause_settings_tab == i;
                                let text = egui::RichText::new(label)
                                    .font(semibold(17.0))
                                    .color(if sel { p.ink } else { p.ink_muted });
                                let resp = ui.add(egui::Button::new(text).frame(false));
                                if sel {
                                    let r = resp.rect;
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            egui::pos2(r.min.x + 2.0, r.max.y + 1.0),
                                            egui::pos2(r.max.x - 2.0, r.max.y + 4.0),
                                        ),
                                        2.0,
                                        p.accent,
                                    );
                                }
                                if resp.clicked() {
                                    self.pause_settings_tab = i;
                                    self.pause_settings_focus = 0;
                                }
                                ui.add_space(12.0);
                            }
                            if pad.connected {
                                let rb = match pad.kind {
                                    ControllerKind::PlayStation => "R1",
                                    ControllerKind::Nintendo => "R",
                                    _ => "RB",
                                };
                                bumper_badge(ui, rb);
                            }
                        });
                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(8.0);

                        egui::ScrollArea::vertical()
                            .id_salt(("pause_settings_scroll", self.pause_settings_tab))
                            .min_scrolled_height(body_max_h)
                            .max_height(body_max_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                scroll_safe_frame().show(ui, |ui| {
                                let row_w = (card_inner_w - 30.0).max(240.0);
                                ui.set_width(row_w);
                                match self.pause_settings_tab {
                                    0 => {
                                        let lang_note = format!(
                                            "{} ({}).",
                                            t(
                                                lang,
                                                "Subtitles, menus, and spoken voices",
                                                "Sous-titres, menus et voix parlées",
                                                "Subtítulos, menús y voces",
                                                "Sottotitoli, menu e doppiaggio",
                                                "Untertitel, Menüs und Sprachausgabe",
                                            ),
                                            settings.language.label()
                                        );
                                        let langs = [
                                            ("EN", Language::English),
                                            ("FR", Language::French),
                                            ("ES", Language::Spanish),
                                            ("IT", Language::Italian),
                                            ("DE", Language::German),
                                        ];
                                        let f = nav.slot();
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = langs.map(|(_, v)| v);
                                            cycle_option(&mut settings.language, &vals, d);
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Language", "Langue", "Idioma", "Lingua", "Sprache"),
                                            &lang_note,
                                            f,
                                            |ui| {
                                                segmented(ui, &mut settings.language, &langs);
                                            },
                                        );

                                        let themes = [
                                            (i18n::theme_label(ThemeMode::System, lang), ThemeMode::System),
                                            (i18n::theme_label(ThemeMode::Light, lang), ThemeMode::Light),
                                            (i18n::theme_label(ThemeMode::Dark, lang), ThemeMode::Dark),
                                        ];
                                        let f = nav.slot();
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = themes.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.theme, &vals, d);
                                        }
                                        let theme_note = match settings.display.theme {
                                            ThemeMode::System => {
                                                if is_dark() {
                                                    t(
                                                        lang,
                                                        "Follows system theme (currently Dark).",
                                                        "Suit le thème système (actuellement Sombre).",
                                                        "Sigue el tema del sistema (actual: Oscuro).",
                                                        "Segue il tema di sistema (attuale: Scuro).",
                                                        "Folgt dem Systemdesign (aktuell Dunkel).",
                                                    )
                                                } else {
                                                    t(
                                                        lang,
                                                        "Follows system theme (currently Light).",
                                                        "Suit le thème système (actuellement Clair).",
                                                        "Sigue el tema del sistema (actual: Claro).",
                                                        "Segue il tema di sistema (attuale: Chiaro).",
                                                        "Folgt dem Systemdesign (aktuell Hell).",
                                                    )
                                                }
                                            }
                                            ThemeMode::Light => t(
                                                lang,
                                                "Light theme for menus and dialogs.",
                                                "Thème clair pour les menus et fenêtres.",
                                                "Tema claro para menús y diálogos.",
                                                "Tema chiaro per menu e finestre.",
                                                "Helles Design für Menüs und Dialoge.",
                                            ),
                                            ThemeMode::Dark => t(
                                                lang,
                                                "Dark theme for menus and dialogs.",
                                                "Thème sombre pour les menus et fenêtres.",
                                                "Tema oscuro para menús y diálogos.",
                                                "Tema scuro per menu e finestre.",
                                                "Dunkles Design für Menüs und Dialoge.",
                                            ),
                                        };
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "UI theme", "Thème UI", "Tema de interfaz", "Tema interfaccia", "UI-Design"),
                                            theme_note,
                                            f,
                                            |ui| {
                                                segmented(ui, &mut settings.display.theme, &themes);
                                            },
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.fullscreen = !settings.display.fullscreen;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Fullscreen", "Plein écran", "Pantalla completa", "Schermo intero", "Vollbild"),
                                            t(
                                                lang,
                                                "Borderless fullscreen at desktop resolution.",
                                                "Plein écran sans bordure à la résolution du bureau.",
                                                "Pantalla completa sin bordes a resolución nativa.",
                                                "Schermo intero senza bordi alla risoluzione desktop.",
                                                "Randloses Vollbild in Desktop-Auflösung.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.display.fullscreen);
                                            },
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.vsync = !settings.display.vsync;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Vertical sync", "Synchro verticale", "Sincronización vertical", "Sincronia verticale", "Vertikale Sync."),
                                            t(
                                                lang,
                                                "Match display refresh rate to prevent tearing.",
                                                "Adapte au taux de rafraîchissement sans déchirure.",
                                                "Ajusta a la tasa del monitor para evitar tearing.",
                                                "Sincronizza con lo schermo per evitare tearing.",
                                                "Passt an die Bildwiederholrate an (kein Tearing).",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.display.vsync);
                                            },
                                        );

                                        let fps_en = !settings.display.vsync;
                                        let f = if fps_en { nav.slot() } else { SlotFocus::disabled() };
                                        let fps_opts = [
                                            (i18n::fps_cap_label(FpsCap::Off, lang), FpsCap::Off),
                                            (i18n::fps_cap_label(FpsCap::Fps60, lang), FpsCap::Fps60),
                                            (i18n::fps_cap_label(FpsCap::Fps120, lang), FpsCap::Fps120),
                                            (i18n::fps_cap_label(FpsCap::Fps144, lang), FpsCap::Fps144),
                                            (i18n::fps_cap_label(FpsCap::Fps240, lang), FpsCap::Fps240),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = fps_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.fps_cap, &vals, d);
                                        }
                                        ui.add_enabled_ui(fps_en, |ui| {
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "FPS limit", "Limite de FPS", "Límite de FPS", "Limite FPS", "FPS-Limit"),
                                                t(
                                                    lang,
                                                    "Frame-rate cap when VSync is off (menus cap at 120).",
                                                    "Plafond d'images sans VSync (menus limités à 120).",
                                                    "Tope de FPS sin VSync (menús limitados a 120).",
                                                    "Limite fotogrammi senza VSync (menu max 120).",
                                                    "Bildratenlimit ohne VSync (Menüs max. 120).",
                                                ),
                                                f,
                                                |ui| {
                                                    segmented(ui, &mut settings.display.fps_cap, &fps_opts);
                                                },
                                            );
                                        });

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.display.fov_deg, d * 5.0, 50.0, 105.0);
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Field of view", "Champ de vision", "Campo de visión", "Campo visivo", "Sichtfeld (FOV)"),
                                            t(
                                                lang,
                                                "Gameplay vertical camera FOV (default 65°).",
                                                "Champ de vision vertical en jeu (65° par défaut).",
                                                "Campo visual vertical de la cámara (defecto 65°).",
                                                "Campo visivo verticale di gioco (predefinito 65°).",
                                                "Vertikales Spiel-Sichtfeld (Standard 65°).",
                                            ),
                                            f,
                                            |ui| {
                                                ui.add(egui::Slider::new(&mut settings.display.fov_deg, 50.0..=105.0).show_value(false));
                                                ui.add_space(6.0);
                                                ui.label(
                                                    egui::RichText::new(format!("{:>3}°", settings.display.fov_deg.round() as i32))
                                                        .font(semibold(13.0))
                                                        .color(if f.highlight { p.accent } else { p.ink_muted }),
                                                );
                                            },
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.show_fps = !settings.display.show_fps;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Framerate counter", "Compteur de FPS", "Contador de FPS", "Contatore FPS", "FPS-Anzeige"),
                                            t(
                                                lang,
                                                "Show FPS and frame time in the top-right (F3).",
                                                "Affiche les FPS et le temps d'image en haut à droite (F3).",
                                                "Muestra los FPS arriba a la derecha (F3).",
                                                "Mostra FPS e frame time in alto a destra (F3).",
                                                "Zeigt FPS und Frametime oben rechts (F3).",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.display.show_fps);
                                            },
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.show_perf_graph = !settings.display.show_perf_graph;
                                            if settings.display.show_perf_graph {
                                                settings.display.show_fps = true;
                                            }
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Performance graph", "Graphe de perf.", "Gráfico de rend.", "Grafico prestaz.", "Leistungsgraph"),
                                            t(
                                                lang,
                                                "64-frame frametime graph, 1% low & GPU/DLSS readout (Shift+F3).",
                                                "Graphe sur 64 images, 1 % bas et GPU/DLSS (Maj+F3).",
                                                "Gráfico de 64 fotogramas, 1% bajo y GPU/DLSS (Mayús+F3).",
                                                "Grafico 64 frame, 1% low e GPU/DLSS (Maiusc+F3).",
                                                "64-Frame-Frametimegraph, 1%-Low & GPU/DLSS (Shift+F3).",
                                            ),
                                            f,
                                            |ui| {
                                                if toggle(ui, &mut settings.display.show_perf_graph).changed() && settings.display.show_perf_graph {
                                                    settings.display.show_fps = true;
                                                }
                                            },
                                        );

                                        let f = nav.slot();
                                        let sz_opts = [
                                            (i18n::hud_safe_zone_label(HudSafeZone::Edge, lang), HudSafeZone::Edge),
                                            (i18n::hud_safe_zone_label(HudSafeZone::Ultrawide21x9, lang), HudSafeZone::Ultrawide21x9),
                                            (i18n::hud_safe_zone_label(HudSafeZone::Standard16x9, lang), HudSafeZone::Standard16x9),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = sz_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.hud_safe_zone, &vals, d);
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "HUD safe zone", "Zone sûre HUD", "Zona segura HUD", "Area sicura HUD", "HUD-Randzone"),
                                            t(
                                                lang,
                                                "Keep HUD anchored inside 21:9 or 16:9 on ultrawide screens.",
                                                "Centre le HUD en 21:9 ou 16:9 sur écrans ultra-larges.",
                                                "Centra el HUD en 21:9 o 16:9 en pantallas ultrapanorámicas.",
                                                "Centra l'HUD in 21:9 o 16:9 su schermi ultrawide.",
                                                "Hält das HUD auf Ultrawide-Monitoren innerhalb von 21:9 oder 16:9.",
                                            ),
                                            f,
                                            |ui| {
                                                segmented(ui, &mut settings.display.hud_safe_zone, &sz_opts);
                                            },
                                        );

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.display.brightness, d * 0.05, 0.60, 1.50);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Brightness", "Luminosité", "Brillo", "Luminosità", "Helligkeit"),
                                            t(
                                                lang,
                                                "Display gamma calibration (default 100%).",
                                                "Calibrage gamma de l'affichage (100 % par défaut).",
                                                "Calibración gamma de pantalla (100% por defecto).",
                                                "Calibrazione gamma schermo (predefinito 100%).",
                                                "Gamma-Kalibrierung der Anzeige (Standard 100%).",
                                            ),
                                            &mut settings.display.brightness,
                                            0.60..=1.50,
                                            f,
                                        );

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.display.contrast, d * 0.05, 0.75, 1.35);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Contrast", "Contraste", "Contraste", "Contrasto", "Kontrast"),
                                            t(
                                                lang,
                                                "Image contrast calibration (default 100%).",
                                                "Calibrage du contraste de l'image (100 % par défaut).",
                                                "Calibración del contraste de imagen (100% por defecto).",
                                                "Calibrazione del contrasto immagine (predefinito 100%).",
                                                "Kontrastkalibrierung des Bildes (Standard 100%).",
                                            ),
                                            &mut settings.display.contrast,
                                            0.75..=1.35,
                                            f,
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.pause_on_focus_loss = !settings.display.pause_on_focus_loss;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Pause on focus loss", "Pause hors fenêtre", "Pausar al cambiar", "Pausa fuori focus", "Pause bei Fokusverlust"),
                                            t(
                                                lang,
                                                "Automatically pause gameplay when Alt-Tabbing away.",
                                                "Met le jeu en pause automatiquement si la fenêtre perd le focus.",
                                                "Pausa automáticamente la partida al salir de la ventana.",
                                                "Mette in pausa automaticamente cambiando finestra.",
                                                "Pausiert das Spiel automatisch beim Wechseln des Fensters.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.display.pause_on_focus_loss);
                                            },
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.speedrun_hud = !settings.display.speedrun_hud;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Speedrun / Score HUD", "HUD Speedrun / Score", "HUD Speedrun / Puntos", "HUD Speedrun / Punti", "Speedrun- / Punkte-HUD"),
                                            t(
                                                lang,
                                                "Live Stage & Campaign IGT timer plus Combo decay bar.",
                                                "Chrono niveau/campagne et barre de combo en direct.",
                                                "Cronómetro de fase/campaña y barra de combo en vivo.",
                                                "Timer livello/campagna e barra combo dal vivo.",
                                                "Live-Level-/Kampagnenzeit sowie Kombo-Timer-Leiste.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.display.speedrun_hud);
                                            },
                                        );

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.display.camera_distance, d * 0.05, 0.75, 1.45);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Camera distance", "Distance caméra", "Distancia cámara", "Distanza camera", "Kameraabstand"),
                                            t(
                                                lang,
                                                "Third-person follow camera pullback (default 100%).",
                                                "Recul de la caméra à la 3e personne (100 % par défaut).",
                                                "Distancia de la cámara en 3.ª persona (100% defecto).",
                                                "Distanza telecamera in terza persona (100% predefinito).",
                                                "Abstand der Verfolgerkamera (Standard 100%).",
                                            ),
                                            &mut settings.display.camera_distance,
                                            0.75..=1.45,
                                            f,
                                        );

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.camera_auto_center = !settings.display.camera_auto_center;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Camera auto-center", "Recentrage caméra", "Autocentrado cámara", "Centratura camera", "Kamera-Autozentrierung"),
                                            t(
                                                lang,
                                                "Gently swing camera behind Rayman while running.",
                                                "Replace doucement la caméra derrière Rayman en courant.",
                                                "Gira suavemente la cámara tras Rayman al correr.",
                                                "Ruota dolcemente la camera dietro Rayman correndo.",
                                                "Schwenkt die Kamera beim Laufen sanft hinter Rayman.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.display.camera_auto_center);
                                            },
                                        );

                                        let f = nav.slot();
                                        let mut size = menu_sizes
                                            .iter()
                                            .map(|(_, v)| *v)
                                            .min_by(|a, b| (a - settings.display.ui_scale).abs().total_cmp(&(b - settings.display.ui_scale).abs()))
                                            .unwrap_or(1.0);
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = menu_sizes.map(|(_, v)| v);
                                            if cycle_option(&mut size, &vals, d) {
                                                settings.display.ui_scale = size;
                                            }
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Interface scale", "Échelle de l'interface", "Escala de interfaz", "Scala interfaccia", "UI-Skalierung"),
                                            t(
                                                lang,
                                                "Overall size of menus and text.",
                                                "Taille globale des menus et des textes.",
                                                "Tamaño general de los menús y textos.",
                                                "Dimensione generale di menu e testi.",
                                                "Gesamtgröße von Menüs und Texten.",
                                            ),
                                            f,
                                            |ui| {
                                                if segmented(ui, &mut size, &menu_sizes).changed() {
                                                    settings.display.ui_scale = size;
                                                }
                                            },
                                        );
                                    }
                                    1 => {
                                        let f = nav.slot();
                                        let mut classic_flipped = false;
                                        if f.toggled() {
                                            settings.display.classic_graphics = !settings.display.classic_graphics;
                                            classic_flipped = true;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(
                                                lang,
                                                "Classic 2003 graphics",
                                                "Graphismes Classiques 2003",
                                                "Gráficos Clásicos 2003",
                                                "Grafica Classica 2003",
                                                "Klassische 2003-Grafik",
                                            ),
                                            t(
                                                lang,
                                                "Authentic 2003 visuals (F1 / D-Pad → anytime).",
                                                "Rendu authentique de 2003 (F1 / Croix → à tout moment).",
                                                "Aspecto original de 2003 (F1 / Cruceta → en cualquier momento).",
                                                "Grafica originale 2003 (F1 / Croce → in ogni momento).",
                                                "Originale 2003-Optik (jederzeit mit F1 / Steuerkreuz →).",
                                            ),
                                            f,
                                            |ui| {
                                                if toggle(ui, &mut settings.display.classic_graphics).changed() {
                                                    classic_flipped = true;
                                                }
                                            },
                                        );
                                        if classic_flipped {
                                            self.graphics_toast = Some((settings.display.classic_graphics, Instant::now()));
                                            log::info!(
                                                "{}: graphics toggled via Pause Settings to {}",
                                                self.name,
                                                if settings.display.classic_graphics { "Classic (2003)" } else { "Remastered" }
                                            );
                                        }

                                        let f = nav.slot();
                                        let hud_opts = [
                                            (i18n::hud_style_label(crate::settings::HudStyle::Auto, lang), crate::settings::HudStyle::Auto),
                                            (i18n::hud_style_label(crate::settings::HudStyle::Modern, lang), crate::settings::HudStyle::Modern),
                                            (i18n::hud_style_label(crate::settings::HudStyle::Classic, lang), crate::settings::HudStyle::Classic),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = hud_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.hud_style, &vals, d);
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "HUD style", "Style du HUD", "Estilo del HUD", "Stile HUD", "HUD-Stil"),
                                            t(
                                                lang,
                                                "Classic 2003 or Remastered UI (toggle anytime with F2).",
                                                "Interface Classique 2003 ou Remastered (touche F2).",
                                                "Interfaz Clásica 2003 o Remastered (tecla F2).",
                                                "Interfaccia Classica 2003 o Remastered (tasto F2).",
                                                "Klassische 2003- oder Remastered-UI (jederzeit F2).",
                                            ),
                                            f,
                                            |ui| {
                                                segmented(ui, &mut settings.display.hud_style, &hud_opts);
                                            },
                                        );

                                        let dlss_note = if dlss_available {
                                            t(
                                                lang,
                                                "AI upscaling & DLAA anti-aliasing (Off = 4× MSAA).",
                                                "Mise à l'échelle IA & DLAA (Non = MSAA 4×).",
                                                "Escalado IA y antialiasing DLAA (No = MSAA 4×).",
                                                "Upscaling IA e antialiasing DLAA (No = MSAA 4×).",
                                                "KI-Upscaling & DLAA-Kantenglättung (Aus = 4× MSAA).",
                                            )
                                        } else {
                                            t(
                                                lang,
                                                "Not supported on this GPU (using native 4× MSAA).",
                                                "Non pris en charge sur ce GPU (MSAA 4× natif).",
                                                "No compatible con esta GPU (usando MSAA 4× nativo).",
                                                "Non supportato su questa GPU (MSAA 4× nativo).",
                                                "Auf dieser GPU nicht unterstützt (natives 4× MSAA).",
                                            )
                                        };
                                        let dlss_en = dlss_available && !settings.display.classic_graphics;
                                        let f = if dlss_en { nav.slot() } else { SlotFocus::disabled() };
                                        // Concise 6-choice pills so they fit comfortably in the 720px pause card.
                                        let dlss_opts = [
                                            (i18n::dlss_label(DlssMode::Off, lang), DlssMode::Off),
                                            (i18n::dlss_label(DlssMode::Dlaa, lang), DlssMode::Dlaa),
                                            (i18n::dlss_label(DlssMode::Quality, lang), DlssMode::Quality),
                                            (t(lang, "Bal", "Équil.", "Equil.", "Bilanc.", "Ausgew."), DlssMode::Balanced),
                                            (t(lang, "Perf", "Perf.", "Rend.", "Prest.", "Leist."), DlssMode::Performance),
                                            ("Ultra", DlssMode::UltraPerformance),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = dlss_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.dlss, &vals, d);
                                        }
                                        ui.add_enabled_ui(dlss_en, |ui| {
                                            pause_setting_row(ui, row_w, "NVIDIA DLSS", dlss_note, f, |ui| {
                                                segmented(ui, &mut settings.display.dlss, &dlss_opts);
                                            });
                                        });

                                        let dlss_using = dlss_available && !settings.display.classic_graphics && settings.display.dlss.is_enabled();
                                        let rs_en = !dlss_using;
                                        let f = if rs_en { nav.slot() } else { SlotFocus::disabled() };
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.display.render_scale, d * 0.05, 0.50, 1.00);
                                        }
                                        ui.add_enabled_ui(rs_en, |ui| {
                                            pause_range_slider_row(
                                                ui,
                                                row_w,
                                                t(lang, "Render scale", "Échelle de rendu", "Escala de renderizado", "Scala rendering", "Render-Skala"),
                                                t(
                                                    lang,
                                                    "Internal 3D resolution when DLSS is off (lower boosts FPS).",
                                                    "Résolution 3D interne sans DLSS (plus bas = plus de FPS).",
                                                    "Resolución 3D interna sin DLSS (menor sube los FPS).",
                                                    "Risoluzione 3D interna senza DLSS (più bassa = più FPS).",
                                                    "Interne 3D-Auflösung ohne DLSS (niedriger = mehr FPS).",
                                                ),
                                                &mut settings.display.render_scale,
                                                0.50..=1.00,
                                                f,
                                            );
                                        });

                                        let modern_en = !settings.display.classic_graphics;
                                        ui.add_enabled_ui(modern_en, |ui| {
                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            let q_opts = [
                                                (i18n::quality_label(GraphicsQuality::Low, lang), GraphicsQuality::Low),
                                                (i18n::quality_label(GraphicsQuality::Medium, lang), GraphicsQuality::Medium),
                                                (i18n::quality_label(GraphicsQuality::High, lang), GraphicsQuality::High),
                                                (i18n::quality_label(GraphicsQuality::Ultra, lang), GraphicsQuality::Ultra),
                                            ];
                                            let mut q = settings.display.quality;
                                            if let Some(d) = f.cycle_delta() {
                                                let vals = q_opts.map(|(_, v)| v);
                                                if cycle_option(&mut q, &vals, d) {
                                                    q.apply_to(&mut settings.display);
                                                }
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Graphics quality", "Qualité graphique", "Calidad gráfica", "Qualità grafica", "Grafikqualität"),
                                                t(
                                                    lang,
                                                    "Scales AO, reflections, god rays, foliage & shadows.",
                                                    "Ajuste AO, reflets, rayons de lumière, feuillage et ombres.",
                                                    "Ajusta AO, reflejos, rayos de luz, follaje y sombras.",
                                                    "Scala AO, riflessi, raggi di luce, fogliame e ombre.",
                                                    "Regelt AO, Reflexionen, Lichtstrahlen, Laub & Schatten.",
                                                ),
                                                f,
                                                |ui| {
                                                    if segmented(ui, &mut q, &q_opts).changed() {
                                                        q.apply_to(&mut settings.display);
                                                    }
                                                },
                                            );

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.updated_models = !settings.display.updated_models;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Modern models", "Modèles modernes", "Modelos modernos", "Modelli moderni", "Moderne Modelle"),
                                                t(
                                                    lang,
                                                    "Adds some reworked models, characters stay the same.",
                                                    "Ajoute des modèles retravaillés, les personnages restent identiques.",
                                                    "Añade modelos rehechos; los personajes se mantienen iguales.",
                                                    "Aggiunge modelli rifatti, i personaggi restano invariati.",
                                                    "Fügt überarbeitete Modelle hinzu, Charaktere bleiben unverändert.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.updated_models);
                                                },
                                            );

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.updated_textures = !settings.display.updated_textures;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Updated textures", "Textures améliorées", "Texturas actualizadas", "Texture aggiornate", "Aktualisierte Texturen"),
                                                t(
                                                    lang,
                                                    "Changes some textures completely, updates others with more detail, bump, etc.",
                                                    "Remplace certaines textures et ajoute relief, détails et bump aux autres.",
                                                    "Cambia algunas texturas por completo y mejora otras con detalle y relieve.",
                                                    "Sostituisce alcune texture e aggiorna le altre con dettagli e rilievo.",
                                                    "Ersetzt einige Texturen komplett und ergänzt andere um Details, Bump usw.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.updated_textures);
                                                },
                                            );

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.modern_water_glass = !settings.display.modern_water_glass;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Modern water & glass", "Eau et verre modernes", "Agua y cristal modernos", "Acqua e vetro moderni", "Modernes Wasser & Glas"),
                                                t(
                                                    lang,
                                                    "Refractive animated water, mirrors, glass, and crystals.",
                                                    "Eau animée réfractive, miroirs, verre et cristaux.",
                                                    "Agua animada con refracción, espejos, cristal y gemas.",
                                                    "Acqua animata rifrattiva, specchi, vetro e cristalli.",
                                                    "Animiertes Wasser mit Brechung, Spiegel, Glas und Kristalle.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.modern_water_glass);
                                                },
                                            );

                                            if settings.display.modern_water_glass {
                                                let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                                if f.toggled() {
                                                    settings.display.ambient_ripples = !settings.display.ambient_ripples;
                                                }
                                                pause_setting_row(
                                                    ui,
                                                    row_w,
                                                    t(lang, "Water ripples", "Ondulations de l'eau", "Ondas en el agua", "Increspature acqua", "Wasserwellen"),
                                                    t(
                                                        lang,
                                                        "Gentle ambient ripples on modern water surfaces.",
                                                        "Douces ondulations ambiantes sur l'eau modernisée.",
                                                        "Suaves ondas ambientales en las superficies de agua.",
                                                        "Leggere increspature ambientali sulle superfici d'acqua.",
                                                        "Sanfte Wellenbewegungen auf modernen Wasseroberflächen.",
                                                    ),
                                                    f,
                                                    |ui| {
                                                        toggle(ui, &mut settings.display.ambient_ripples);
                                                    },
                                                );
                                            }

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.modern_foliage_cloth = !settings.display.modern_foliage_cloth;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Modern foliage & cloth", "Végétation et tissu modernes", "Follaje y tela modernos", "Fogliame e tessuti moderni", "Moderne Vegetation & Stoff"),
                                                t(
                                                    lang,
                                                    "3D grass, scattered plants, wind sway, cloth physics, and footprints.",
                                                    "Herbe 3D, plantes, vent, physique des tissus et empreintes.",
                                                    "Hierba 3D, plantas, viento, física de tela y huellas.",
                                                    "Erba 3D, piante, vento, fisica dei tessuti e impronte.",
                                                    "3D-Gras, Pflanzen, Windbewegung, Stoffphysik und Fußspuren.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.modern_foliage_cloth);
                                                },
                                            );

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.modern_vfx = !settings.display.modern_vfx;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Modern effects & atmosphere", "Effets et atmosphère modernes", "Efectos y atmósfera modernos", "Effetti e atmosfera moderni", "Moderne Effekte & Atmosphäre"),
                                                t(
                                                    lang,
                                                    "Volumetric flames, god rays, lens flares, shockwaves, rain, and bloom.",
                                                    "Flammes volumétriques, rayons lumineux, reflets, pluie et bloom.",
                                                    "Llamas volumétricas, rayos de luz, destellos, ondas, lluvia y bloom.",
                                                    "Fiamme volumetriche, raggi di luce, riflessi, onde, pioggia e bloom.",
                                                    "Volumetrisches Feuer, Lichtstrahlen, Blendenflecke, Regen und Bloom.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.modern_vfx);
                                                },
                                            );

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.character_shadows = !settings.display.character_shadows;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Character shadows", "Ombres des personnages", "Sombras de personajes", "Ombre personaggi", "Charakterschatten"),
                                                t(
                                                    lang,
                                                    "Soft dynamic shadows cast by characters.",
                                                    "Ombres dynamiques douces projetées par les personnages.",
                                                    "Sombras dinámicas suaves proyectadas por personajes.",
                                                    "Ombre dinamiche morbide proiettate dai personaggi.",
                                                    "Weiche dynamische Schatten von Charakteren.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.character_shadows);
                                                },
                                            );

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.dynamic_lights = !settings.display.dynamic_lights;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Dynamic level lighting", "Éclairage dynamique", "Iluminación dinámica", "Luci dinamiche", "Dynamische Beleuchtung"),
                                                t(
                                                    lang,
                                                    "Real-time per-pixel lighting from level lights.",
                                                    "Éclairage par pixel en temps réel des lumières du niveau.",
                                                    "Iluminación por píxel en tiempo real de las luces.",
                                                    "Illuminazione per-pixel in tempo reale del livello.",
                                                    "Echtzeit-Pixelbeleuchtung durch Level-Lichtquellen.",
                                                ),
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.dynamic_lights);
                                                },
                                            );

                                            if settings.display.dynamic_lights {
                                                let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                                let ls_opts = [
                                                    (i18n::light_shadows_label(LightShadows::Off, lang), LightShadows::Off),
                                                    (i18n::light_shadows_label(LightShadows::Few, lang), LightShadows::Few),
                                                    (i18n::light_shadows_label(LightShadows::Many, lang), LightShadows::Many),
                                                ];
                                                if let Some(d) = f.cycle_delta() {
                                                    let vals = ls_opts.map(|(_, v)| v);
                                                    cycle_option(&mut settings.display.light_shadows, &vals, d);
                                                }
                                                pause_setting_row(
                                                    ui,
                                                    row_w,
                                                    t(lang, "Light shadows", "Ombres des lumières", "Sombras de luces", "Ombre delle luci", "Lichtschatten"),
                                                    t(
                                                        lang,
                                                        "Nearby dynamic lights casting shadows.",
                                                        "Lumières dynamiques proches projetant des ombres.",
                                                        "Luces dinámicas cercanas que proyectan sombras.",
                                                        "Luci dinamiche vicine che proiettano ombre.",
                                                        "Nahe dynamische Lichtquellen werfen Schatten.",
                                                    ),
                                                    f,
                                                    |ui| {
                                                        segmented(ui, &mut settings.display.light_shadows, &ls_opts);
                                                    },
                                                );
                                            }

                                            ui.add_space(8.0);
                                            ui.separator();
                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(t(
                                                    lang,
                                                    "MODERN LIGHTING",
                                                    "ÉCLAIRAGE MODERNE",
                                                    "ILUMINACIÓN MODERNA",
                                                    "ILLUMINAZIONE MODERNA",
                                                    "MODERNE BELEUCHTUNG",
                                                ))
                                                .font(semibold(11.0))
                                                .color(p.ink),
                                            );
                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            let mut ml = settings.display.modern_lighting;
                                            if f.toggled() {
                                                ml = !ml;
                                                settings.display.set_modern_lighting(ml);
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                t(lang, "Modern lighting", "Éclairage moderne", "Iluminación moderna", "Illuminazione moderna", "Moderne Beleuchtung"),
                                                t(
                                                    lang,
                                                    "Real-time ray-traced lighting, shadows, and reflections. Heavy on performance.",
                                                    "Éclairage, ombres et reflets ray-tracés en temps réel. Très gourmand en performances.",
                                                    "Iluminación, sombras y reflejos con ray tracing en tiempo real. Alto impacto en rendimiento.",
                                                    "Illuminazione, ombre e riflessi ray-traced in tempo reale. Molto pesante sulle prestazioni.",
                                                    "Echtzeit-Raytracing für Licht, Schatten und Reflexionen. Sehr leistungsintensiv.",
                                                ),
                                                f,
                                                |ui| {
                                                    if toggle(ui, &mut ml).changed() {
                                                        settings.display.set_modern_lighting(ml);
                                                    }
                                                },
                                            );

                                            if settings.display.modern_lighting {
                                                let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                                if f.toggled() {
                                                    settings.display.rt_gi = !settings.display.rt_gi;
                                                }
                                                pause_setting_row(
                                                    ui,
                                                    row_w,
                                                    t(
                                                        lang,
                                                        "RT Global Illumination",
                                                        "Illumination globale RT",
                                                        "Iluminación global RT",
                                                        "Illuminazione globale RT",
                                                        "RT-Globalbeleuchtung",
                                                    ),
                                                    t(
                                                        lang,
                                                        "Replaces baked ambient with real-time ray-traced multi-bounce lighting (F4).",
                                                        "Remplace l'ambiance précalculée par un éclairage ray-tracé temps réel (F4).",
                                                        "Sustituye la luz ambiental por iluminación ray-traced en tiempo real (F4).",
                                                        "Sostituisce la luce ambiente con illuminazione ray-traced in tempo reale (F4).",
                                                        "Ersetzt vorberechnetes Umgebungslicht durch Echtzeit-Raytracing-GI (F4).",
                                                    ),
                                                    f,
                                                    |ui| {
                                                        toggle(ui, &mut settings.display.rt_gi);
                                                    },
                                                );

                                                let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                                if f.toggled() {
                                                    settings.display.rt_shadows = !settings.display.rt_shadows;
                                                }
                                                pause_setting_row(
                                                    ui,
                                                    row_w,
                                                    t(lang, "RT Shadows", "Ombres RT", "Sombras RT", "Ombre RT", "RT-Schatten"),
                                                    t(
                                                        lang,
                                                        "Real-time ray-traced soft sun & local torch shadows.",
                                                        "Ombres douces ray-tracées du soleil et des torches.",
                                                        "Sombras suaves ray-traced del sol y antorchas locales.",
                                                        "Ombre morbide ray-traced di sole e torce locali.",
                                                        "Echtzeit-Raytracing-Schatten für Sonne & Fackeln.",
                                                    ),
                                                    f,
                                                    |ui| {
                                                        toggle(ui, &mut settings.display.rt_shadows);
                                                    },
                                                );

                                                let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                                if f.toggled() {
                                                    settings.display.rt_reflections = !settings.display.rt_reflections;
                                                }
                                                pause_setting_row(
                                                    ui,
                                                    row_w,
                                                    t(lang, "RT Reflections", "Reflets RT", "Reflejos RT", "Riflessi RT", "RT-Reflexionen"),
                                                    t(
                                                        lang,
                                                        "Hybrid screen-space + world-space ray-traced reflections at all angles.",
                                                        "Reflets hybrides écran + monde ray-tracés sous tous les angles.",
                                                        "Reflejos híbridos ray-traced en pantalla y mundo en todos los ángulos.",
                                                        "Riflessi ibridi ray-traced screen-space e world-space a ogni angolo.",
                                                        "Hybride Bildschirm- & Weltraum-Raytracing-Reflexionen aus jedem Winkel.",
                                                    ),
                                                    f,
                                                    |ui| {
                                                        toggle(ui, &mut settings.display.rt_reflections);
                                                    },
                                                );

                                                if !settings.display.rt_gi && !settings.display.rt_shadows && !settings.display.rt_reflections {
                                                    settings.display.modern_lighting = false;
                                                }
                                            }
                                        });

                                        ui.add_space(6.0);
                                        let f = nav.slot();
                                        let clear_note = self
                                            .shader_cache_note
                                            .as_ref()
                                            .filter(|(_, at)| at.elapsed().as_secs_f32() < 5.0)
                                            .map(|(m, _)| m.as_str())
                                            .unwrap_or_else(|| {
                                                t(
                                                    lang,
                                                    "Remove cached GPU shaders to rebuild cleanly on next launch.",
                                                    "Supprime le cache de shaders GPU pour le reconstruire au prochain lancement.",
                                                    "Elimina la caché de shaders GPU para reconstruirla al reiniciar.",
                                                    "Elimina la cache shader GPU per ricostruirla al prossimo avvio.",
                                                    "Löscht gespeicherte GPU-Shader für einen sauberen Neuaufbau beim nächsten Start.",
                                                )
                                            });
                                        let mut clear_clicked = f.activate;
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Shader cache", "Cache de shaders", "Caché de shaders", "Cache shader", "Shader-Cache"),
                                            clear_note,
                                            f,
                                            |ui| {
                                                let r = ui.button(t(
                                                    lang,
                                                    "Clear Shader Cache",
                                                    "Vider le cache",
                                                    "Limpiar caché",
                                                    "Svuota cache",
                                                    "Shader-Cache leeren",
                                                ));
                                                if r.clicked() {
                                                    clear_clicked = true;
                                                }
                                            },
                                        );
                                        if clear_clicked {
                                            let msg = match crate::render::pipeline_cache::clear_shader_cache() {
                                                Ok(0) => t(
                                                    lang,
                                                    "Shader cache is already empty.",
                                                    "Le cache de shaders est déjà vide.",
                                                    "La caché de shaders ya está vacía.",
                                                    "La cache shader è già vuota.",
                                                    "Shader-Cache ist bereits leer.",
                                                )
                                                .to_owned(),
                                                Ok(n) => match lang {
                                                    Language::English => format!("Cleared {n} shader cache file(s)."),
                                                    Language::French => format!("{n} fichier(s) de cache supprimé(s)."),
                                                    Language::Spanish => format!("{n} archivo(s) de caché eliminados."),
                                                    Language::Italian => format!("{n} file di cache eliminati."),
                                                    Language::German => format!("{n} Shader-Cache-Datei(en) gelöscht."),
                                                },
                                                Err(e) => e,
                                            };
                                            self.shader_cache_note = Some((msg, Instant::now()));
                                        }
                                    }
                                    2 => {
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.audio.muted = !settings.audio.muted;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Mute all", "Tout couper", "Silenciar todo", "Silenzia tutto", "Alles stummschalten"),
                                            t(
                                                lang,
                                                "Silence music, voices and sound effects.",
                                                "Coupe la musique, les voix et les effets sonores.",
                                                "Silencia música, voces y efectos de sonido.",
                                                "Silenzia musica, voci ed effetti sonori.",
                                                "Schaltet Musik, Stimmen und Effekte stumm.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.audio.muted);
                                            },
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.audio.mute_in_background = !settings.audio.mute_in_background;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Mute in background", "Muet en arrière-plan", "Silenciar en segundo plano", "Muto in background", "Im Hintergrund stumm"),
                                            t(
                                                lang,
                                                "Automatically silence game audio while unfocused.",
                                                "Coupe automatiquement le son lorsque la fenêtre perd le focus.",
                                                "Silencia el audio automáticamente al salir de la ventana.",
                                                "Silenzia automaticamente l'audio quando la finestra perde il focus.",
                                                "Schaltet Spielaudio automatisch stumm, wenn das Fenster im Hintergrund ist.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.audio.mute_in_background);
                                            },
                                        );
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.master, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Master volume", "Volume général", "Volumen general", "Volume principale", "Gesamtlautstärke"),
                                            t(lang, "Overall loudness.", "Volume sonore global.", "Volumen general del juego.", "Volume audio complessivo.", "Allgemeine Lautstärke."),
                                            &mut settings.audio.master,
                                            f,
                                        );

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.music, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Music & ambiance", "Musique & ambiance", "Música y ambiente", "Musica e ambiente", "Musik & Atmosphäre"),
                                            t(
                                                lang,
                                                "Background music and environment.",
                                                "Musique de fond et sons d'ambiance.",
                                                "Música de fondo y sonidos ambientales.",
                                                "Musica di sottofondo e suoni ambientali.",
                                                "Hintergrundmusik und Umgebungsgeräusche.",
                                            ),
                                            &mut settings.audio.music,
                                            f,
                                        );

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.sfx, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Sound effects", "Effets sonores", "Efectos de sonido", "Effetti sonori", "Soundeffekte"),
                                            t(
                                                lang,
                                                "Footsteps, punches, jumps and impacts.",
                                                "Bruits de pas, coups, sauts et impacts.",
                                                "Pasos, golpes, saltos e impactos.",
                                                "Passi, pugni, salti e impatti.",
                                                "Schritte, Schläge, Sprünge und Treffer.",
                                            ),
                                            &mut settings.audio.sfx,
                                            f,
                                        );

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.voice, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Voices", "Voix", "Voces", "Voci", "Stimmen"),
                                            t(
                                                lang,
                                                "Character dialogue and Murfy's tips.",
                                                "Dialogues des personnages et conseils de Murfy.",
                                                "Diálogos de personajes y consejos de Murfy.",
                                                "Dialoghi dei personaggi e consigli di Murfy.",
                                                "Charakterdialoge und Murfys Tipps.",
                                            ),
                                            &mut settings.audio.voice,
                                            f,
                                        );
                                    }
                                    _ => {
                                        let detected_kind = controller_name
                                            .map(ControllerKind::from_name)
                                            .filter(|&k| k != ControllerKind::Generic)
                                            .unwrap_or(pad.kind);
                                        if controller_name.is_some() {
                                            let layout = match detected_kind {
                                                ControllerKind::PlayStation => t(
                                                    lang,
                                                    "Controller connected · PlayStation prompts",
                                                    "Manette connectée · Icônes PlayStation",
                                                    "Mando conectado · Iconos PlayStation",
                                                    "Controller connesso · Icone PlayStation",
                                                    "Controller verbunden · PlayStation-Symbole",
                                                ),
                                                ControllerKind::Xbox => t(
                                                    lang,
                                                    "Controller connected · Xbox prompts",
                                                    "Manette connectée · Icônes Xbox",
                                                    "Mando conectado · Iconos Xbox",
                                                    "Controller connesso · Icone Xbox",
                                                    "Controller verbunden · Xbox-Symbole",
                                                ),
                                                ControllerKind::Nintendo => t(
                                                    lang,
                                                    "Controller connected · Nintendo prompts",
                                                    "Manette connectée · Icônes Nintendo",
                                                    "Mando conectado · Iconos Nintendo",
                                                    "Controller connesso · Icone Nintendo",
                                                    "Controller verbunden · Nintendo-Symbole",
                                                ),
                                                ControllerKind::Generic => t(
                                                    lang,
                                                    "Controller connected",
                                                    "Manette connectée",
                                                    "Mando conectado",
                                                    "Controller connesso",
                                                    "Controller verbunden",
                                                ),
                                            };
                                            status_pill(ui, layout, p.emerald);
                                        } else {
                                            status_pill(
                                                ui,
                                                t(
                                                    lang,
                                                    "No controller detected — plug in via USB or Bluetooth",
                                                    "Aucune manette détectée — branchez-la en USB ou Bluetooth",
                                                    "Ningún mando detectado — conéctalo por USB o Bluetooth",
                                                    "Nessun controller rilevato — collegalo via USB o Bluetooth",
                                                    "Kein Controller erkannt — per USB oder Bluetooth verbinden",
                                                ),
                                                p.ink_muted,
                                            );
                                        }
                                        ui.add_space(8.0);
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.mouse.sensitivity, d * 0.10, 0.2, 3.0);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Mouse sensitivity", "Sensibilité souris", "Sensibilidad del ratón", "Sensibilità mouse", "Mausempfindlichkeit"),
                                            t(
                                                lang,
                                                "Orbit camera, Look Mode, and Shock Rocket mouse speed.",
                                                "Vitesse de la caméra, vue 1re pers. et Roquette.",
                                                "Velocidad de cámara, vista y Cohete con ratón.",
                                                "Velocità mouse per camera, visuale e Razzo.",
                                                "Mausgeschwindigkeit für Kamera, Sicht & Schockrakete.",
                                            ),
                                            &mut settings.mouse.sensitivity,
                                            0.2..=3.0,
                                            f,
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.mouse.invert_y = !settings.mouse.invert_y;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Invert mouse Y", "Inverser souris Y", "Invertir ratón Y", "Inverti mouse Y", "Maus Y umkehren"),
                                            t(
                                                lang,
                                                "Invert vertical mouse look and Shock Rocket pitch.",
                                                "Inverse l'axe vertical de la souris et de la Roquette.",
                                                "Invierte el eje vertical del ratón y del Cohete.",
                                                "Inverte l'asse verticale del mouse e del Razzo.",
                                                "Vertikale Maus- und Schockraketen-Steuerung umkehren.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.mouse.invert_y);
                                            },
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.mouse.invert_x = !settings.mouse.invert_x;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Invert mouse X", "Inverser souris X", "Invertir ratón X", "Inverti mouse X", "Maus X umkehren"),
                                            t(
                                                lang,
                                                "Invert horizontal mouse camera orbit.",
                                                "Inverse la rotation horizontale de la caméra.",
                                                "Invierte la rotación horizontal de la cámara.",
                                                "Inverte la rotazione orizzontale della telecamera.",
                                                "Horizontale Kameradrehung per Maus umkehren.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.mouse.invert_x);
                                            },
                                        );
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.controller.camera_sensitivity, d * 0.10, 0.4, 2.2);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Controller look speed", "Sensibilité manette", "Velocidad del mando", "Velocità visuale controller", "Controller-Kameratempo"),
                                            t(
                                                lang,
                                                "Right Stick orbit, Look Mode & Shock Rocket steering.",
                                                "Caméra stick droit, vue 1re pers. et guidage Roquette.",
                                                "Stick derecho para cámara, vista y dirección del Cohete.",
                                                "Stick destro per camera, visuale e guida del Razzo.",
                                                "Rechter Stick für Kamera, Sicht & Schockrakete.",
                                            ),
                                            &mut settings.controller.camera_sensitivity,
                                            0.4..=2.2,
                                            f,
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.controller.invert_y = !settings.controller.invert_y;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Invert controller Y", "Inverser manette Y", "Invertir mando Y", "Inverti controller Y", "Controller Y umkehren"),
                                            t(
                                                lang,
                                                "Invert vertical Right Stick pitch.",
                                                "Inverse l'axe vertical du stick droit.",
                                                "Invierte el eje vertical del stick derecho.",
                                                "Inverte l'asse verticale dello stick destro.",
                                                "Vertikale Achse des rechten Sticks umkehren.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.controller.invert_y);
                                            },
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.controller.invert_x = !settings.controller.invert_x;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Invert controller X", "Inverser manette X", "Invertir mando X", "Inverti controller X", "Controller X umkehren"),
                                            t(
                                                lang,
                                                "Invert horizontal Right Stick camera orbit.",
                                                "Inverse l'axe horizontal du stick droit.",
                                                "Invierte el eje horizontal del stick derecho.",
                                                "Inverte l'asse orizzontale dello stick destro.",
                                                "Horizontale Achse des rechten Sticks umkehren.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.controller.invert_x);
                                            },
                                        );
                                        let f = nav.slot();
                                        let prompt_opts = [
                                            (i18n::prompt_style_label(PromptStyle::Auto, lang), PromptStyle::Auto),
                                            (i18n::prompt_style_label(PromptStyle::Xbox, lang), PromptStyle::Xbox),
                                            ("PS", PromptStyle::PlayStation),
                                            ("Switch", PromptStyle::Nintendo),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = prompt_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.controller.prompt_style, &vals, d);
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Button prompts", "Icônes boutons", "Iconos de botones", "Icone pulsanti", "Tastensymbole"),
                                            t(
                                                lang,
                                                "Override detected controller icon family.",
                                                "Force la famille d'icônes de manette affichée.",
                                                "Anula la familia de iconos del mando detectado.",
                                                "Forza lo stile delle icone del controller.",
                                                "Überschreibt die erkannten Controller-Symbole.",
                                            ),
                                            f,
                                            |ui| {
                                                segmented(ui, &mut settings.controller.prompt_style, &prompt_opts);
                                            },
                                        );
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.controller.deadzone, d * 0.02, 0.05, 0.35);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            t(lang, "Stick deadzone", "Zone morte des sticks", "Zona muerta de sticks", "Zona morta stick", "Stick-Totzone"),
                                            t(
                                                lang,
                                                "Radial deadzone for Left & Right Sticks.",
                                                "Zone morte radiale des sticks gauche et droit.",
                                                "Zona muerta radial para ambos sticks.",
                                                "Zona morta radiale per stick sinistro e destro.",
                                                "Radiale Totzone für linken & rechten Stick.",
                                            ),
                                            &mut settings.controller.deadzone,
                                            0.05..=0.35,
                                            f,
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.controller.rumble = !settings.controller.rumble;
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            t(lang, "Controller rumble", "Vibrations manette", "Vibración del mando", "Vibrazione controller", "Controller-Vibration"),
                                            t(
                                                lang,
                                                "Tactile vibration on hits, punches, landings & boosts.",
                                                "Vibrations lors des coups, sauts, impacts et turbos.",
                                                "Vibración táctil en golpes, impactos y turbos.",
                                                "Vibrazione tattile su colpi, atterraggi e turbo.",
                                                "Vibration bei Treffern, Schlägen, Landungen & Boosts.",
                                            ),
                                            f,
                                            |ui| {
                                                toggle(ui, &mut settings.controller.rumble);
                                            },
                                        );
                                        if settings.controller.rumble {
                                            let f = nav.slot();
                                            if let Some(d) = f.slider_delta() {
                                                step_f32(&mut settings.controller.rumble_strength, d * 0.05, 0.0, 1.0);
                                            }
                                            pause_slider_row(
                                                ui,
                                                row_w,
                                                t(lang, "Rumble strength", "Intensité vibrations", "Fuerza de vibración", "Intensità vibrazione", "Vibrationsstärke"),
                                                t(
                                                    lang,
                                                    "Overall force-feedback motor intensity.",
                                                    "Puissance globale des moteurs de vibration.",
                                                    "Intensidad general de los motores de vibración.",
                                                    "Intensità complessiva della vibrazione.",
                                                    "Gesamtstärke der Vibrationsmotoren.",
                                                ),
                                                &mut settings.controller.rumble_strength,
                                                f,
                                            );
                                        }
                                        ui.add_space(10.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                egui::RichText::new(t(
                                                    lang,
                                                    "Keyboard Bindings",
                                                    "Raccourcis clavier",
                                                    "Controles de teclado",
                                                    "Tasti tastiera",
                                                    "Tastenbelegung",
                                                ))
                                                .font(semibold(15.5))
                                                .color(p.ink),
                                            );
                                            ui.add_space(8.0);
                                            let f_w = nav.slot();
                                            nav.horizontal_step(f_w, false, true);
                                            let r_w = ui.button("WASD");
                                            if f_w.apply_ring(ui, &r_w) || r_w.clicked() {
                                                settings.keybinds = KeyBindings::wasd();
                                                self.rebinding_action = None;
                                            }
                                            let f_a = nav.slot();
                                            nav.horizontal_step(f_a, true, false);
                                            let r_a = ui.button("ZQSD (AZERTY)");
                                            if f_a.apply_ring(ui, &r_a) || r_a.clicked() {
                                                settings.keybinds = KeyBindings::azerty();
                                                self.rebinding_action = None;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        for act in BindAction::ALL {
                                            let f = nav.slot();
                                            let listening = self.rebinding_action == Some(act);
                                            let key_text = if listening {
                                                t(
                                                    lang,
                                                    "Press a key… (Esc cancel)",
                                                    "Appuyez… (Échap annuler)",
                                                    "Pulsa una tecla… (Esc)",
                                                    "Premi un tasto… (Esc)",
                                                    "Taste drücken… (Esc)",
                                                )
                                                .to_owned()
                                            } else {
                                                format!(
                                                    "{}{}",
                                                    act.get(&settings.keybinds).label(),
                                                    i18n::bind_action_mouse_note(act, lang)
                                                )
                                            };
                                            let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(row_w, 34.0));
                                            f.paint_row_bg(ui, row);
                                            ui.painter().line_segment(
                                                [egui::pos2(row.min.x, row.max.y), egui::pos2(row.max.x, row.max.y)],
                                                egui::Stroke::new(1.0, p.divider.gamma_multiply(0.85)),
                                            );
                                            let split = row.min.x + row.width() * 0.52;
                                            ui.scope_builder(
                                                egui::UiBuilder::new()
                                                    .max_rect(egui::Rect::from_min_max(row.min + egui::vec2(8.0, 0.0), egui::pos2(split - 8.0, row.max.y)))
                                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(i18n::bind_action_label(act, lang))
                                                            .font(body(13.5))
                                                            .color(if f.highlight { p.accent } else { p.ink }),
                                                    );
                                                },
                                            );
                                            ui.scope_builder(
                                                egui::UiBuilder::new()
                                                    .max_rect(egui::Rect::from_min_max(egui::pos2(split, row.min.y), row.max))
                                                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                                                |ui| {
                                                    let btn = egui::Button::new(
                                                        egui::RichText::new(key_text)
                                                            .font(semibold(12.5))
                                                            .color(if listening { p.on_accent } else { p.accent }),
                                                    )
                                                    .fill(if listening { p.accent } else if p.dark { p.recessed } else { p.surface })
                                                    .stroke(egui::Stroke::new(if f.highlight { 2.0 } else { 1.0 }, if listening || f.highlight { p.accent } else { p.border }))
                                                    .corner_radius(6.0)
                                                    .min_size(egui::vec2(140.0, 26.0));
                                                    if ui.add(btn).clicked() || f.activate {
                                                        self.rebinding_action = if listening { None } else { Some(act) };
                                                    }
                                                },
                                            );
                                            ui.advance_cursor_after_rect(row);
                                        }
                                        ui.add_space(6.0);
                                        let ps = detected_kind == ControllerKind::PlayStation;
                                        let scroll_lbl = t(lang, "Scroll Wheel", "Molette", "Rueda ratón", "Rotella mouse", "Mausrad");
                                        let auto_drift = t(lang, "Auto-drift", "Auto", "Auto", "Auto", "Automatisch");
                                        let enter_tab = t(lang, "Enter / Tab", "Entrée / Tab", "Intro / Tab", "Invio / Tab", "Enter / Tab");
                                        let esc_lbl = t(lang, "Esc", "Échap", "Esc", "Esc", "Esc");
                                        let dpad_ud = t(lang, "D-Pad ↑ / ↓", "Croix ↑ / ↓", "Cruceta ↑ / ↓", "Croce ↑ / ↓", "Steuerkreuz ↑ / ↓");
                                        let dpad_l = t(lang, "D-Pad ←", "Croix ←", "Cruceta ←", "Croce ←", "Steuerkreuz ←");
                                        let dpad_r = t(lang, "D-Pad →", "Croix →", "Cruceta →", "Croce →", "Steuerkreuz →");
                                        let skip_pad = if ps {
                                            t(lang, "Cross", "Croix", "Cruz", "Croce", "Kreuz")
                                        } else {
                                            t(lang, "A / Cross", "A / Croix", "A / Cruz", "A / Croce", "A / Kreuz")
                                        };
                                        let photo_pad = if ps { "Create / Select" } else { "View / Select" };
                                        let pause_pad = if ps { "Options / Start" } else { "Menu / Start" };
                                        let binds: [(&str, &str, &str); 8] = [
                                            (
                                                t(lang, "Skip Cutscene", "Passer cinématique", "Saltar cinemática", "Salta filmato", "Sequenz überspringen"),
                                                skip_pad,
                                                enter_tab,
                                            ),
                                            (
                                                t(lang, "Camera Distance", "Distance caméra", "Distancia cámara", "Distanza telecamera", "Kameraabstand"),
                                                dpad_ud,
                                                scroll_lbl,
                                            ),
                                            (
                                                t(lang, "Free Camera", "Caméra libre", "Cámara libre", "Telecamera libera", "Freie Kamera"),
                                                dpad_l,
                                                "P",
                                            ),
                                            (
                                                t(lang, "Classic / Remastered", "Classique / Remastered", "Clásico / Remastered", "Classica / Remastered", "Klassisch / Remastered"),
                                                dpad_r,
                                                "F1",
                                            ),
                                            (
                                                t(lang, "Classic / Modern UI", "UI Classique / Moderne", "UI Clásica / Moderna", "UI Classica / Moderna", "Klassische / Moderne UI"),
                                                "—",
                                                "F2",
                                            ),
                                            (
                                                t(lang, "Photo Mode", "Mode Photo", "Modo Foto", "Modalità Foto", "Fotomodus"),
                                                photo_pad,
                                                "F6",
                                            ),
                                            (
                                                t(lang, "Pause Menu", "Menu Pause", "Menú Pausa", "Menu Pausa", "Pausenmenü"),
                                                pause_pad,
                                                esc_lbl,
                                            ),
                                            (
                                                t(lang, "Camera Recenter", "Recentrer caméra", "Centrar cámara", "Centra telecamera", "Kamera zentrieren"),
                                                "R3",
                                                auto_drift,
                                            ),
                                        ];
                                        for (label, pad_bind, kb_bind) in binds {
                                            pause_control_row(ui, row_w, label, pad_bind, kb_bind);
                                        }
                                    }
                                }
                                });
                            });
                        ui.add_space(8.0);
                        let hint = if pad.connected {
                            match pad.kind {
                                ControllerKind::PlayStation => t(
                                    lang,
                                    "L1/R1 Tab · D-Pad ↑↓ Row · ←→ Adjust · Cross Toggle · Circle Back",
                                    "L1/R1 Onglet · Croix ↑↓ Ligne · ←→ Ajuster · Croix Activer · Rond Retour",
                                    "L1/R1 Pestaña · Cruceta ↑↓ Fila · ←→ Ajustar · Cruz Cambiar · Círculo Volver",
                                    "L1/R1 Scheda · Croce ↑↓ Riga · ←→ Regola · Croce Cambia · Cerchio Indietro",
                                    "L1/R1 Tab · Steuerkreuz ↑↓ Zeile · ←→ Ändern · Kreuz Umschalten · Kreis Zurück",
                                ),
                                ControllerKind::Nintendo => t(
                                    lang,
                                    "L/R Tab · D-Pad ↑↓ Row · ←→ Adjust · B Toggle · A Back",
                                    "L/R Onglet · Croix ↑↓ Ligne · ←→ Ajuster · B Activer · A Retour",
                                    "L/R Pestaña · Cruceta ↑↓ Fila · ←→ Ajustar · B Cambiar · A Volver",
                                    "L/R Scheda · Croce ↑↓ Riga · ←→ Regola · B Cambia · A Indietro",
                                    "L/R Tab · Steuerkreuz ↑↓ Zeile · ←→ Ändern · B Umschalten · A Zurück",
                                ),
                                _ => t(
                                    lang,
                                    "LB/RB Tab · D-Pad ↑↓ Row · ←→ Adjust · A Toggle · B Back",
                                    "LB/RB Onglet · Croix ↑↓ Ligne · ←→ Ajuster · A Activer · B Retour",
                                    "LB/RB Pestaña · Cruceta ↑↓ Fila · ←→ Ajustar · A Cambiar · B Volver",
                                    "LB/RB Scheda · Croce ↑↓ Riga · ←→ Regola · A Cambia · B Indietro",
                                    "LB/RB Tab · Steuerkreuz ↑↓ Zeile · ←→ Ändern · A Umschalten · B Zurück",
                                ),
                            }
                        } else {
                            t(
                                lang,
                                "↑↓ Select · ←→ Adjust · Enter Toggle · Esc Back",
                                "↑↓ Choisir · ←→ Ajuster · Entrée Activer · Échap Retour",
                                "↑↓ Elegir · ←→ Ajustar · Intro Cambiar · Esc Volver",
                                "↑↓ Scegli · ←→ Regola · Invio Cambia · Esc Indietro",
                                "↑↓ Wählen · ←→ Ändern · Enter Umschalten · Esc Zurück",
                            )
                        };
                        ui.label(egui::RichText::new(hint).font(body(12.0)).color(p.ink_muted.gamma_multiply(0.85)));
                    });
            });

        self.pause_settings_item_count = nav.count.max(1);
        if nav.apply_horizontal_jump(&mut self.pause_settings_focus, self.pause_settings_item_count) {
            ui.ctx().request_repaint();
        }
        if self.pause_settings_focus >= self.pause_settings_item_count {
            self.pause_settings_focus = self.pause_settings_item_count - 1;
        }
        if go_back {
            self.pause_settings_open = false;
            self.rebinding_action = None;
        }
        *settings != before
    }

    /// Embedded in-game Cheats overlay opened from the Pause Menu:
    /// toggles (God Mode, One-Hit Kill, Infinite Suit Time, Super Jump, Infinite
    /// Helicopter, Super Speed, Always Max Charge Fist, Infinite Combo Timer,
    /// Secret Finder), Powerup Suit quick-equip, and instant refill/unlock actions.
    fn pause_cheats_frame(&mut self, ui: &mut egui::Ui, screen: egui::Rect, pad: GamepadFrame, lang: Language) {
        // 9 toggles + 1 suit selector row + 3 instant action buttons = 13 focus slots
        const TOGGLE_COUNT: usize = 9;
        const ROW_COUNT: usize = TOGGLE_COUNT + 4;
        if pad.nav_down {
            self.pause_cheats_focus = (self.pause_cheats_focus + 1) % ROW_COUNT;
        }
        if pad.nav_up {
            self.pause_cheats_focus = (self.pause_cheats_focus + ROW_COUNT - 1) % ROW_COUNT;
        }

        let card_inner_w = (720.0f32.min(screen.width() - 84.0)).max(380.0);
        let body_max_h = (screen.height() - 205.0).clamp(300.0, 560.0);
        let mut go_back = false;
        let mut cheats = self.cheats;

        let (active_suit, grimace_unlocked) = self
            .scene()
            .and_then(|s| s.world())
            .map(|w| (w.active_suit(), w.is_grimace_unlocked()))
            .unwrap_or((None, false));

        // Controller activation on focused toggle/action row.
        let pad_toggle = pad.south_pressed || pad.nav_left || pad.nav_right;
        let mut pending_suit: Option<Option<u8>> = None;
        let mut do_max_hp = false;
        let mut do_grimace = false;
        let mut do_score = false;
        if self.using_gamepad {
            match self.pause_cheats_focus {
                0 if pad_toggle => cheats.god_mode = !cheats.god_mode,
                1 if pad_toggle => cheats.one_hit_kill = !cheats.one_hit_kill,
                2 if pad_toggle => cheats.infinite_suit_time = !cheats.infinite_suit_time,
                3 if pad_toggle => cheats.super_jump = !cheats.super_jump,
                4 if pad_toggle => cheats.infinite_helicopter = !cheats.infinite_helicopter,
                5 if pad_toggle => cheats.super_speed = !cheats.super_speed,
                6 if pad_toggle => cheats.instant_charge_fist = !cheats.instant_charge_fist,
                7 if pad_toggle => cheats.infinite_combo = !cheats.infinite_combo,
                8 if pad_toggle => cheats.secret_finder = !cheats.secret_finder,
                9 if pad.nav_left || pad.nav_right || pad.south_pressed => {
                    // Match CPA `global.Int_0`: 4=Heavy Metal, 1=Throttle, 2=LockJaw, 3=Shock Rocket, 0=Vortex.
                    let order: [Option<u8>; 6] = [Some(4), Some(1), Some(2), Some(3), Some(0), None];
                    let cur = order.iter().position(|&s| s == active_suit).unwrap_or(0);
                    let next = if pad.nav_left {
                        (cur + order.len() - 1) % order.len()
                    } else {
                        (cur + 1) % order.len()
                    };
                    pending_suit = Some(order[next]);
                }
                10 if pad.south_pressed => do_max_hp = true,
                11 if pad.south_pressed => do_grimace = true,
                12 if pad.south_pressed => do_score = true,
                _ => {}
            }
        }

        let active_note = self
            .cheat_note
            .as_ref()
            .filter(|(_, at)| at.elapsed().as_secs_f32() < 3.0)
            .map(|(note, _)| note.clone());

        let p = current();
        egui::Area::new(egui::Id::unique("pause_cheats_card"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(p.modal_fill())
                    .stroke(egui::Stroke::new(1.5, p.border))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(26, 22))
                    .show(ui, |ui| {
                        ui.set_width(card_inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(t(lang, "Cheats", "Codes", "Trucos", "Trucchi", "Cheats"))
                                    .font(display(34.0))
                                    .color(p.ink),
                            );
                            let active = cheats.active_count();
                            if active > 0 {
                                ui.add_space(10.0);
                                let active_lbl = match lang {
                                    Language::English => format!("{active} Active"),
                                    Language::French => format!("{active} actif(s)"),
                                    Language::Spanish => format!("{active} activos"),
                                    Language::Italian => format!("{active} attivi"),
                                    Language::German => format!("{active} aktiv"),
                                };
                                egui::Frame::NONE
                                    .fill(p.surface)
                                    .corner_radius(8.0)
                                    .inner_margin(egui::Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.label(egui::RichText::new(active_lbl).font(semibold(13.0)).color(p.accent));
                                    });
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let back_lbl = if self.using_gamepad {
                                    match pad.kind {
                                        ControllerKind::PlayStation => t(lang, "Back (Circle)", "Retour (Rond)", "Volver (Círculo)", "Indietro (Cerchio)", "Zurück (Kreis)"),
                                        ControllerKind::Nintendo => t(lang, "Back (A)", "Retour (A)", "Volver (A)", "Indietro (A)", "Zurück (A)"),
                                        _ => t(lang, "Back (B)", "Retour (B)", "Volver (B)", "Indietro (B)", "Zurück (B)"),
                                    }
                                } else {
                                    t(lang, "Back (Esc)", "Retour (Échap)", "Volver (Esc)", "Indietro (Esc)", "Zurück (Esc)")
                                };
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new(back_lbl).font(semibold(14.0)).color(p.ink))
                                            .fill(p.surface)
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(96.0, 32.0)),
                                    )
                                    .clicked()
                                {
                                    go_back = true;
                                }
                                if active > 0 {
                                    ui.add_space(8.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(t(
                                                    lang,
                                                    "Disable All",
                                                    "Tout désactiver",
                                                    "Desactivar todo",
                                                    "Disattiva tutto",
                                                    "Alle deaktivieren",
                                                ))
                                                .font(semibold(13.5))
                                                .color(p.berry),
                                            )
                                            .fill(p.recessed)
                                            .stroke(egui::Stroke::new(1.0, p.border))
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(96.0, 32.0)),
                                        )
                                        .clicked()
                                    {
                                        cheats = r3_sim::Cheats::default();
                                        self.cheat_note = Some((
                                            t(
                                                lang,
                                                "All cheats disabled.",
                                                "Tous les codes désactivés.",
                                                "Todos los trucos desactivados.",
                                                "Tutti i trucchi disattivati.",
                                                "Alle Cheats deaktiviert.",
                                            )
                                            .to_owned(),
                                            Instant::now(),
                                        ));
                                    }
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Toggles persist across stages; suits still reset on collecting a new one, death, or new level.",
                                    "Les options restent actives entre les niveaux ; les tenues changent si vous en prenez une autre, mourez ou changez de niveau.",
                                    "Los ajustes persisten entre fases; los trajes se reinician al coger otro, morir o cambiar de nivel.",
                                    "Le opzioni restano attive tra i livelli; i costumi si azzerano cambiandoli, morendo o cambiando livello.",
                                    "Optionen bleiben über Abschnitte erhalten; Anzüge werden bei neuem Anzug, Tod oder Levelwechsel zurückgesetzt.",
                                ))
                                .font(body(12.5))
                                .color(p.ink_muted),
                            );
                        });
                        if let Some(note) = &active_note {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(note).font(semibold(13.5)).color(p.accent));
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        egui::ScrollArea::vertical()
                            .id_salt("pause_cheats_scroll")
                            .min_scrolled_height(body_max_h)
                            .max_height(body_max_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                scroll_safe_frame().show(ui, |ui| {
                                let row_w = (card_inner_w - 30.0).max(240.0);
                                ui.set_width(row_w);
                                let rows: [(&str, &str, &mut bool); TOGGLE_COUNT] = [
                                    (
                                        t(lang, "God Mode", "Invincibilité", "Modo Dios", "Invincibilità", "Unverwundbarkeit"),
                                        t(
                                            lang,
                                            "Invincible to enemy damage, hazards, and HP loss.",
                                            "Invincible aux ennemis, pièges et pertes de vie.",
                                            "Invencible ante enemigos, peligros y pérdida de salud.",
                                            "Invincibile ai danni nemici, trappole e perdita di vita.",
                                            "Unverwundbar gegen Gegner, Gefahren und LP-Verlust.",
                                        ),
                                        &mut cheats.god_mode,
                                    ),
                                    (
                                        t(lang, "One-Hit Kill", "KO en un coup", "Muerte de un golpe", "KO in un colpo", "Ein-Treffer-KO"),
                                        t(
                                            lang,
                                            "Any attack defeats enemies, bosses, and cages in one hit.",
                                            "Toute attaque vainc ennemis, boss et cages en un coup.",
                                            "Cualquier ataque derrota enemigos, jefes y jaulas de un golpe.",
                                            "Ogni attacco sconfigge nemici, boss e gabbie in un colpo.",
                                            "Jeder Angriff besiegt Gegner, Bosse und Käfige mit einem Treffer.",
                                        ),
                                        &mut cheats.one_hit_kill,
                                    ),
                                    (
                                        t(lang, "Infinite Suit Time", "Tenue infinie", "Traje infinito", "Costume infinito", "Unendliche Anzugdauer"),
                                        t(
                                            lang,
                                            "Current powerup suit never times out (until swapped, death, or new level).",
                                            "La tenue active n'expire jamais (jusqu'au changement, mort ou nouveau niveau).",
                                            "El traje actual nunca se agota (hasta cambiarlo, morir o pasar de nivel).",
                                            "Il costume attivo non scade mai (finché non cambia, muori o cambi livello).",
                                            "Der aktive Power-up-Anzug läuft nie ab (bis Wechsel, Tod oder neues Level).",
                                        ),
                                        &mut cheats.infinite_suit_time,
                                    ),
                                    (
                                        t(lang, "Super Jump", "Super saut", "Super salto", "Super salto", "Supersprung"),
                                        t(
                                            lang,
                                            "Boosts Rayman's vertical jump impulse by ~1.65x.",
                                            "Augmente l'impulsion de saut vertical de Rayman d'environ ×1,65.",
                                            "Aumenta el impulso de salto vertical de Rayman en ~1,65×.",
                                            "Aumenta la spinta di salto verticale di Rayman di circa 1,65×.",
                                            "Verstärkt Raymans vertikale Sprungkraft um ca. 1,65×.",
                                        ),
                                        &mut cheats.super_jump,
                                    ),
                                    (
                                        t(lang, "Infinite Helicopter", "Hélicoptère infini", "Helicóptero infinito", "Elicottero infinito", "Unendlicher Helikopter"),
                                        t(
                                            lang,
                                            "Hold Jump while gliding to hover and fly upward indefinitely.",
                                            "Maintenez Sauter en planant pour voler vers le haut indéfiniment.",
                                            "Mantén Saltar al planear para flotar y ascender sin límite.",
                                            "Tieni premuto Salta planando per volare verso l'alto all'infinito.",
                                            "Springen beim Gleiten halten, um unbegrenzt aufzusteigen.",
                                        ),
                                        &mut cheats.infinite_helicopter,
                                    ),
                                    (
                                        t(lang, "Super Speed", "Super vitesse", "Super velocidad", "Super velocità", "Supertempo"),
                                        t(
                                            lang,
                                            "Increases running and air movement speed by ~1.55x.",
                                            "Augmente la vitesse de course et de déplacement aérien d'environ ×1,55.",
                                            "Aumenta la velocidad al correr y en el aire en ~1,55×.",
                                            "Aumenta la velocità di corsa e in volo di circa 1,55×.",
                                            "Erhöht Lauf- und Luftgeschwindigkeit um ca. 1,55×.",
                                        ),
                                        &mut cheats.super_speed,
                                    ),
                                    (
                                        t(lang, "Always Max Charge Fist", "Poing chargé au max", "Puño siempre al máximo", "Pugno sempre al massimo", "Immer volle Faustladung"),
                                        t(
                                            lang,
                                            "Every punch fires at full golden max charge immediately.",
                                            "Chaque coup part immédiatement à charge dorée maximale.",
                                            "Cada golpe sale inmediatamente con carga dorada máxima.",
                                            "Ogni pugno parte subito alla massima carica dorata.",
                                            "Jeder Schlag wird sofort mit voller goldener Maximalladung abgefeuert.",
                                        ),
                                        &mut cheats.instant_charge_fist,
                                    ),
                                    (
                                        t(lang, "Infinite Combo Timer", "Chrono combo infini", "Temporizador de combo infinito", "Timer combo infinito", "Unendlicher Kombo-Timer"),
                                        t(
                                            lang,
                                            "Active combo gauge never runs out while chaining points.",
                                            "La jauge de combo ne s'épuise jamais en enchaînant les points.",
                                            "La barra de combo nunca se agota al encadenar puntos.",
                                            "La barra combo non si esaurisce mai concatenando punti.",
                                            "Die aktive Kombo-Anzeige läuft beim Punktesammeln nie ab.",
                                        ),
                                        &mut cheats.infinite_combo,
                                    ),
                                    (
                                        t(lang, "Secret Finder", "Détecteur de secrets", "Buscador de secretos", "Trova segreti", "Geheimnis-Finder"),
                                        t(
                                            lang,
                                            "Renders glowing outlines around uncollected Matuvus, Tribelles, Teensie Cages, and secrets.",
                                            "Affiche un contour lumineux autour des Matuvus, Tribelles, cages et secrets manquants.",
                                            "Muestra contornos brillantes en Matuvus, Tribelles, jaulas y secretos pendientes.",
                                            "Evidenzia con contorni luminosi Matuvu, Tribelle, gabbie e segreti mancanti.",
                                            "Zeigt leuchtende Umrisse um unentdeckte Matuvus, Tribelles, Käfige und Geheimnisse.",
                                        ),
                                        &mut cheats.secret_finder,
                                    ),
                                ];
                                for (idx, (label, note, val)) in rows.into_iter().enumerate() {
                                    let focused = self.using_gamepad && self.pause_cheats_focus == idx;
                                    if pause_cheat_toggle_row(ui, row_w, label, note, val, focused, lang) {
                                        self.pause_cheats_focus = idx;
                                    }
                                }

                                ui.add_space(10.0);
                                let suit_focused = self.using_gamepad && self.pause_cheats_focus == 9;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(t(
                                            lang,
                                            "Equip Laser-Washing Powder Suit",
                                            "Équiper une tenue Lessive Laser",
                                            "Equipar traje de Detergente Láser",
                                            "Equipaggia costume Detersivo Laser",
                                            "Laser-Waschpulver-Anzug ausrüsten",
                                        ))
                                        .font(semibold(15.0))
                                        .color(if suit_focused { p.accent } else { p.ink }),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(t(
                                            lang,
                                            "Instantly equips a suit on Rayman",
                                            "Équipe instantanément une tenue sur Rayman",
                                            "Equipa al instante un traje en Rayman",
                                            "Equipaggia subito un costume su Rayman",
                                            "Rüstet sofort einen Anzug bei Rayman aus",
                                        ))
                                        .font(body(12.5))
                                        .color(p.ink_muted),
                                    );
                                });
                                ui.add_space(6.0);
                                let suits: [(&str, Option<u8>); 6] = [
                                    (t(lang, "Heavy Metal", "Poing de Fer", "Puño Hierro", "Pugno Ferro", "Eisenfaust"), Some(4)),
                                    (t(lang, "Throttle", "Hélice", "Helicóptero", "Elicottero", "Helikopter"), Some(1)),
                                    (t(lang, "LockJaw", "Grappin", "Garra", "Chela", "Klammerfaust"), Some(2)),
                                    (t(lang, "Shock Rocket", "Roquette", "Cohete", "Razzo", "Schockrakete"), Some(3)),
                                    (t(lang, "Vortex", "Tourbillon", "Torbellino", "Vortice", "Wirbelwind"), Some(0)),
                                    (t(lang, "Clear", "Retirer", "Quitar", "Rimuovi", "Entfernen"), None),
                                ];
                                ui.horizontal_wrapped(|ui| {
                                    for (s_label, s_kind) in suits {
                                        let is_cur = active_suit == s_kind && s_kind.is_some();
                                        let fill = if is_cur { p.accent } else { p.surface };
                                        let fg = if is_cur { p.on_accent } else { p.ink };
                                        let mut btn = egui::Button::new(egui::RichText::new(s_label).font(semibold(13.0)).color(fg))
                                            .fill(fill)
                                            .corner_radius(7.0)
                                            .min_size(egui::vec2(88.0, 32.0));
                                        if suit_focused && is_cur {
                                            btn = btn.stroke(egui::Stroke::new(2.0, p.ink));
                                        } else if is_cur {
                                            btn = btn.stroke(egui::Stroke::NONE);
                                        }
                                        let r = ui.add(btn);
                                        if r.hovered() {
                                            self.pause_cheats_focus = 9;
                                        }
                                        if r.clicked() {
                                            pending_suit = Some(s_kind);
                                        }
                                    }
                                });

                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new(t(
                                        lang,
                                        "Instant Actions",
                                        "Actions instantanées",
                                        "Acciones instantáneas",
                                        "Azioni istantanee",
                                        "Sofortaktionen",
                                    ))
                                    .font(semibold(15.0))
                                    .color(p.ink),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    let actions: [(usize, String, bool); 3] = [
                                        (
                                            10,
                                            t(
                                                lang,
                                                "Full & Max Health",
                                                "Santé pleine et max",
                                                "Salud completa y máx.",
                                                "Salute piena e max",
                                                "Volle & max. Gesundheit",
                                            )
                                            .to_owned(),
                                            false,
                                        ),
                                        (
                                            11,
                                            if grimace_unlocked {
                                                t(
                                                    lang,
                                                    "Grimace Unlocked",
                                                    "Grimace débloquée",
                                                    "Mueca desbloqueada",
                                                    "Smorfia sbloccata",
                                                    "Grimasse freigeschaltet",
                                                )
                                                .to_owned()
                                            } else {
                                                t(
                                                    lang,
                                                    "Unlock Grimace",
                                                    "Débloquer Grimace",
                                                    "Desbloquear Mueca",
                                                    "Sblocca Smorfia",
                                                    "Grimasse freischalten",
                                                )
                                                .to_owned()
                                            },
                                            grimace_unlocked,
                                        ),
                                        (
                                            12,
                                            t(
                                                lang,
                                                "+10,000 Score",
                                                "+10 000 Score",
                                                "+10 000 Puntos",
                                                "+10.000 Punti",
                                                "+10.000 Punkte",
                                            )
                                            .to_owned(),
                                            false,
                                        ),
                                    ];
                                    for (idx, lbl, done) in actions {
                                        let focused = self.using_gamepad && self.pause_cheats_focus == idx;
                                        let mut btn = egui::Button::new(
                                            egui::RichText::new(lbl)
                                                .font(semibold(13.5))
                                                .color(if done { p.accent } else { p.ink }),
                                        )
                                        .fill(if done { p.recessed } else { p.surface })
                                        .corner_radius(8.0)
                                        .min_size(egui::vec2(160.0, 34.0));
                                        if focused {
                                            btn = btn.stroke(egui::Stroke::new(2.0, p.ink));
                                        } else if done {
                                            btn = btn.stroke(egui::Stroke::new(1.0, p.accent));
                                        }
                                        let r = ui.add(btn);
                                        if r.hovered() {
                                            self.pause_cheats_focus = idx;
                                        }
                                        if r.clicked() {
                                            match idx {
                                                10 => do_max_hp = true,
                                                11 => do_grimace = true,
                                                12 => do_score = true,
                                                _ => {}
                                            }
                                        }
                                    }
                                });
                                });
                            });
                    });
            });

        if cheats != self.cheats {
            self.set_cheats(cheats);
            if cheats != r3_sim::Cheats::default() {
                self.ach_events.cheats_used = true;
            }
        }
        if let Some(suit_choice) = pending_suit {
            if suit_choice.is_some() {
                self.ach_events.cheats_used = true;
            }
            self.cheat_equipped_suit = suit_choice;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.equip_suit(suit_choice);
                }
            }
            let msg = if suit_choice.is_some() {
                let sname = i18n::suit_name(cpa_suit_to_i18n_code(suit_choice), lang);
                match lang {
                    Language::English => format!("Equipped {sname}!"),
                    Language::French => format!("{sname} équipé !"),
                    Language::Spanish => format!("¡{sname} equipado!"),
                    Language::Italian => format!("{sname} equipaggiato!"),
                    Language::German => format!("{sname} ausgerüstet!"),
                }
            } else {
                t(
                    lang,
                    "Cleared active suit.",
                    "Tenue active retirée.",
                    "Traje activo retirado.",
                    "Costume attivo rimosso.",
                    "Aktiven Anzug entfernt.",
                )
                .to_owned()
            };
            self.cheat_note = Some((msg, Instant::now()));
        }
        if do_max_hp {
            self.ach_events.cheats_used = true;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.refill_and_max_health();
                }
            }
            self.cheat_note = Some((
                t(
                    lang,
                    "Health restored and maximized!",
                    "Santé restaurée et maximisée !",
                    "¡Salud restaurada y maximizada!",
                    "Salute ripristinata e massimizzata!",
                    "Gesundheit wiederhergestellt & maximiert!",
                )
                .to_owned(),
                Instant::now(),
            ));
        }
        if do_grimace {
            self.ach_events.cheats_used = true;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.unlock_grimace();
                }
            }
            self.cheat_note = Some((
                t(
                    lang,
                    "Grimace unlocked!",
                    "Grimace débloquée !",
                    "¡Mueca desbloqueada!",
                    "Smorfia sbloccata!",
                    "Grimasse freigeschaltet!",
                )
                .to_owned(),
                Instant::now(),
            ));
        }
        if do_score {
            self.ach_events.cheats_used = true;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.add_cheat_score(10_000);
                }
            }
            self.cheat_note = Some((
                t(
                    lang,
                    "Added +10,000 bonus score!",
                    "+10 000 points bonus ajoutés !",
                    "¡+10 000 puntos extra añadidos!",
                    "+10.000 punti bonus aggiunti!",
                    "+10.000 Bonuspunkte hinzugefügt!",
                )
                .to_owned(),
                Instant::now(),
            ));
        }
        if go_back {
            self.pause_cheats_open = false;
        }
    }

    /// A frame of interactive Photo Mode (`F6` / `Select`): free-fly camera, frozen sim,
    /// live FOV / Bokeh DoF / Sun Angle / Classic graphics controls, `H` hide HUD, `F12` save PNG.
    fn photo_frame(
        &mut self,
        ui: &mut egui::Ui,
        dt: f32,
        response: egui::Response,
        display: &mut Display,
        pad: GamepadFrame,
        cam_sens: f32,
        lang: Language,
    ) -> (Option<ViewAction>, bool) {
        let mut display_changed = false;
        let egui_wants_kb = ui.ctx().egui_wants_keyboard_input();
        let (mut input, fast, wheel, esc, hide_key, freeze_key, shot_key) = ui.input(|i| {
            let axis = |pos: &[Key], neg: &[Key]| {
                let down = |ks: &[Key]| ks.iter().any(|k| i.key_down(*k));
                down(pos) as i32 as f32 - down(neg) as i32 as f32
            };
            let input = Vec3::new(
                axis(&[Key::D, Key::ArrowRight], &[Key::A, Key::ArrowLeft]),
                axis(&[Key::W, Key::ArrowUp], &[Key::S, Key::ArrowDown]),
                axis(&[Key::E], &[Key::Q]),
            );
            let enter_snap = (self.photo.hide_hud || !egui_wants_kb) && i.key_pressed(Key::Enter);
            (
                input,
                i.modifiers.shift,
                i.smooth_scroll_delta().y,
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::H),
                i.key_pressed(Key::Space),
                i.key_pressed(Key::F12) || enter_snap,
            )
        });
        if esc || pad.east_pressed || pad.start_pressed {
            self.toggle_photo_mode();
            return (None, display_changed);
        }
        if hide_key || pad.west_pressed {
            self.photo.hide_hud = !self.photo.hide_hud;
        }
        if freeze_key || pad.south_pressed {
            self.photo.frozen = !self.photo.frozen;
            if self.photo.frozen {
                self.photo.frozen_time = self.shown.elapsed().as_secs_f32();
            }
        }
        if shot_key || pad.north_pressed {
            self.queue_photo_capture();
        }
        if pad.connected {
            if input.x == 0.0 {
                input.x = pad.left_stick[0];
            }
            if input.y == 0.0 {
                input.y = pad.left_stick[1];
            }
            if input.z == 0.0 {
                input.z = pad.zoom_in - pad.zoom_out;
            }
            if pad.right_stick != [0.0, 0.0] {
                let sens = 680.0 * cam_sens.clamp(0.4, 2.2) * dt;
                self.camera.look(pad.right_stick[0] * sens, -pad.right_stick[1] * sens);
            }
        }
        self.camera.fly(input, dt, fast || pad.strafe);
        if response.dragged() && !ui.ctx().is_pointer_over_egui() {
            let d = response.drag_delta();
            self.camera.look(d.x, d.y);
        }
        if wheel != 0.0 && !ui.ctx().is_pointer_over_egui() {
            self.camera.speed = (self.camera.speed * (1.0 + wheel * 0.002)).clamp(1.0, 200.0);
        }

        let screen = ui.max_rect();
        let pad_px = 18.0;
        let painter = ui.painter().clone();

        // Always draw subtle non-captured shutter flash & saved-screenshot confirmation
        // even when `hide_hud` is active (`main.rs` captures the pure 3D scene BEFORE
        // `egui` renders, so neither the flash nor toast can ever appear in a PNG!).
        let show_toast_here = self.photo.hide_hud;
        self.draw_screenshot_feedback(&painter, screen, show_toast_here);

        // Keep the hidden-HUD state clean (no Photo Mode panel or hint bar).
        if self.photo.hide_hud || self.photo.pending_capture.is_some() {
            return (None, display_changed);
        }

        let p = current();
        let ctx = ui.ctx().clone();
        let mut capture_now = false;
        let mut exit_now = false;
        let frame = egui::Frame::window(ui.style())
            .fill(p.modal_fill())
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(10.0)
            .inner_margin(12.0);
        egui::Window::new(t(lang, "Photo Mode", "Mode Photo", "Modo Foto", "Modalità Foto", "Fotomodus"))
            .id(egui::Id::unique("photo_mode_window"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-pad_px, pad_px))
            .resizable(false)
            .collapsible(false)
            .default_width(305.0)
            .frame(frame)
            .show(&ctx, |ui| {
                ui.checkbox(
                    &mut self.photo.frozen,
                    t(
                        lang,
                        "Freeze simulation (Space)",
                        "Figer la simulation (Espace)",
                        "Pausar simulación (Espacio)",
                        "Blocca simulazione (Spazio)",
                        "Simulation einfrieren (Leertaste)",
                    ),
                );
                if ui
                    .checkbox(
                        &mut display.classic_graphics,
                        t(
                            lang,
                            "Classic 2003 graphics (F1)",
                            "Graphismes Classiques 2003 (F1)",
                            "Gráficos Clásicos 2003 (F1)",
                            "Grafica Classica 2003 (F1)",
                            "Klassische 2003-Grafik (F1)",
                        ),
                    )
                    .changed()
                {
                    self.graphics_toast = Some((display.classic_graphics, Instant::now()));
                    display_changed = true;
                    log::info!(
                        "{}: graphics toggled via Photo Mode to {}",
                        self.name,
                        if display.classic_graphics { "Classic (2003)" } else { "Remastered" }
                    );
                }
                ui.add(
                    egui::Slider::new(&mut self.photo.fov_deg, 25.0..=100.0)
                        .text(t(lang, "FOV (°)", "Champ (°)", "FOV (°)", "FOV (°)", "FOV (°)")),
                );
                ui.separator();
                ui.checkbox(
                    &mut self.photo.dof_enabled,
                    t(
                        lang,
                        "Bokeh Depth of Field",
                        "Profondeur de champ (Bokeh)",
                        "Profundidad de campo (Bokeh)",
                        "Profondità di campo (Bokeh)",
                        "Bokeh-Tiefenschärfe",
                    ),
                );
                if self.photo.dof_enabled {
                    ui.add(
                        egui::Slider::new(&mut self.photo.dof_focus, 0.0..=55.0).text(t(
                            lang,
                            "Focus (0=Auto)",
                            "Mise au point (0=Auto)",
                            "Enfoque (0=Auto)",
                            "Fuoco (0=Auto)",
                            "Fokus (0=Auto)",
                        )),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.photo.dof_aperture, 0.0..=1.6)
                            .text(t(lang, "Aperture", "Ouverture", "Apertura", "Apertura", "Blende")),
                    );
                }
                ui.separator();
                ui.checkbox(
                    &mut self.photo.sun_override,
                    t(
                        lang,
                        "Custom Sun Angle",
                        "Angle du soleil personnalisé",
                        "Ángulo solar personalizado",
                        "Angolo solare personalizzato",
                        "Eigener Sonnenwinkel",
                    ),
                );
                if self.photo.sun_override {
                    ui.add(
                        egui::Slider::new(&mut self.photo.sun_azimuth_deg, 0.0..=360.0)
                            .text(t(lang, "Azimuth °", "Azimut °", "Acimut °", "Azimut °", "Azimut °")),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.photo.sun_elevation_deg, 10.0..=85.0)
                            .text(t(lang, "Elevation °", "Élévation °", "Elevación °", "Elevazione °", "Höhe °")),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .button(t(lang, "Save PNG (F12)", "PNG (F12)", "PNG (F12)", "Salva PNG (F12)", "PNG (F12)"))
                        .clicked()
                    {
                        capture_now = true;
                    }
                    if ui
                        .button(t(lang, "Hide UI (H)", "Masquer (H)", "Ocultar (H)", "Nascondi (H)", "UI aus (H)"))
                        .clicked()
                    {
                        self.photo.hide_hud = true;
                    }
                    if ui
                        .button(t(lang, "Exit (F6)", "Quitter (F6)", "Salir (F6)", "Esci (F6)", "Beenden (F6)"))
                        .clicked()
                    {
                        exit_now = true;
                    }
                });
                if let Some((msg, at)) = &self.photo.saved_toast {
                    if at.elapsed().as_secs_f32() < 4.0 {
                        ui.label(egui::RichText::new(msg).color(p.ink_muted).size(12.0));
                    }
                }
            });
        if capture_now {
            self.queue_photo_capture();
        }
        if exit_now {
            self.toggle_photo_mode();
        }

        self.draw_graphics_toast(&painter, screen, lang);
        self.draw_quicksave_toast(&painter, screen);
        let hint_text = if self.using_gamepad {
            if pad.kind == ControllerKind::PlayStation {
                t(
                    lang,
                    "Photo Mode · L-Stick move · R-Stick look · Cross freeze · Square hide UI · Triangle save PNG · Circle exit",
                    "Mode Photo · Stick G bouger · Stick D vue · Croix figer · Carré masquer · Triangle PNG · Rond quitter",
                    "Modo Foto · Stick I mover · Stick D vista · Cruz pausar · Cuadrado ocultar · Triángulo PNG · Círculo salir",
                    "Modalità Foto · Stick S muovi · Stick D visuale · Croce blocca · Quadrato nascondi · Triangolo PNG · Cerchio esci",
                    "Fotomodus · L-Stick bewegen · R-Stick umsehen · Kreuz einfrieren · Quadrat UI aus · Dreieck PNG · Kreis beenden",
                )
            } else {
                t(
                    lang,
                    "Photo Mode · L-Stick move · R-Stick look · A freeze · X hide UI · Y save PNG · B exit",
                    "Mode Photo · Stick G bouger · Stick D vue · A figer · X masquer · Y PNG · B quitter",
                    "Modo Foto · Stick I mover · Stick D vista · A pausar · X ocultar · Y PNG · B salir",
                    "Modalità Foto · Stick S muovi · Stick D visuale · A blocca · X nascondi · Y PNG · B esci",
                    "Fotomodus · L-Stick bewegen · R-Stick umsehen · A einfrieren · X UI aus · Y PNG · B beenden",
                )
            }
        } else {
            t(
                lang,
                "Photo Mode · Drag look · WASD/E/Q move · Space freeze · F1 graphics · H hide UI · F12/Enter save PNG · F6/Esc exit",
                "Mode Photo · Glisser vue · ZQSD/E/Q bouger · Espace figer · F1 graphismes · H masquer · F12/Entrée PNG · F6/Échap quitter",
                "Modo Foto · Arrastrar vista · WASD/E/Q mover · Espacio pausar · F1 gráficos · H ocultar · F12/Intro PNG · F6/Esc salir",
                "Modalità Foto · Trascina visuale · WASD/E/Q muovi · Spazio blocca · F1 grafica · H nascondi · F12/Invio PNG · F6/Esc esci",
                "Fotomodus · Ziehen umsehen · WASD/E/Q bewegen · Leertaste einfrieren · F1 Grafik · H UI aus · F12/Enter PNG · F6/Esc beenden",
            )
        };
        let hint = painter.layout_no_wrap(
            hint_text.to_owned(),
            body(13.0),
            LILAC.gamma_multiply(0.9),
        );
        let at = screen.left_bottom() + egui::vec2(pad_px + 10.0, -pad_px - 6.0 - hint.size().y);
        let rect = egui::Rect::from_min_size(at, hint.size()).expand2(egui::vec2(10.0, 5.0));
        painter.rect_filled(rect, 8.0, NIGHT.gamma_multiply(0.65));
        painter.galley(at, hint, MIST);
        (None, display_changed)
    }
}

/// How a developer option presses a button while playing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Press {
    Off,
    Held,
    /// Held from this many seconds after the level shows.
    HeldFrom(f32),
    /// For a tenth of every second.
    Tapped,
}

/// Reads the level, builds its geometry and decodes its textures.
pub(crate) fn load(
    dir: &std::path::Path,
    name: &str,
    archives: &[(String, Arc<CntArchive>)],
    assets: &Assets,
    language: Language,
) -> Result<(LevelSceneData, HashMap<r3_data::level::memory::Ptr, crate::hud::HudSpriteImage>, FlyCamera, Option<(SoundBank, AudioArchives)>), String> {
    load_with_progress(dir, name, archives, None, assets, language, true, None)
}

/// Multi-stage parallel level loader with cached texture index, concurrent audio
/// bank loading (`FIXE.HXC` shared cache), optional lazy RT-GI surfel building,
/// and live atomic stage updates for the branded loading screen.
#[allow(clippy::too_many_arguments)]
pub(crate) fn load_with_progress(
    dir: &std::path::Path,
    name: &str,
    archives: &[(String, Arc<CntArchive>)],
    cached_index: Option<&HashMap<String, (usize, usize)>>,
    assets: &Assets,
    language: Language,
    build_gi: bool,
    progress: Option<&LevelLoadProgress>,
) -> Result<(LevelSceneData, HashMap<r3_data::level::memory::Ptr, crate::hud::HudSpriteImage>, FlyCamera, Option<(SoundBank, AudioArchives)>), String> {
    let owned_index;
    let index = match cached_index {
        Some(idx) => idx,
        None => {
            owned_index = texture_index(archives);
            &owned_index
        }
    };
    let mut resolve = |path: &str| match index.get(path) {
        Some(&(a, e)) => {
            let (archive_name, archive) = &archives[a];
            match assets.texture(archive_name, archive, e, false) {
                Ok(t) => TextureLookup { source: Some((a, e)), images: Some(t.mips) },
                Err(err) => {
                    log::warn!("{path}: {err}");
                    TextureLookup { source: Some((a, e)), images: None }
                }
            }
        }
        None => TextureLookup { source: None, images: None },
    };
    if let Some(p) = progress {
        p.set(0, LevelLoadStage::ReadingLevel);
    }
    let modern = ModernMaterials::load(&assets.rework.materials_file());
    let mesh_rework = crate::rework_mesh::MeshReworkIndex::scan(&assets.rework.meshes_dir());
    if name.eq_ignore_ascii_case(crate::render::dev_playground::DEV_PLAYGROUND_LEVEL) {
        if let Some(p) = progress {
            p.set(2, LevelLoadStage::GeometryAndTextures);
        }
        let (mut data, camera) = crate::render::dev_playground::build_dev_playground(dir, &modern, &mesh_rework, &mut resolve)?;
        if let Some(p) = progress {
            p.set(4, LevelLoadStage::BuildingLighting);
        }
        data.prepare_for_upload_with_gi(build_gi);
        if let Some(p) = progress {
            p.set(5, LevelLoadStage::UploadingGpu);
        }
        return Ok((data, HashMap::new(), camera, None));
    }

    // Load the level's sound bank (using the shared `FIXE.HXC` cache) and audio
    // archives concurrently with level parsing, geometry, characters, and AI.
    std::thread::scope(|s| {
        let sound_handle = s.spawn(move || {
            match (crate::audio::load_sound_bank_cached(dir, name), AudioArchives::open(dir)) {
                (Ok(bank), Ok(archives)) => Some((bank, archives)),
                (Err(e), _) | (_, Err(e)) => {
                    log::warn!("{name}: audio unavailable ({e})");
                    None
                }
            }
        });

        let level = Level::load(dir, name).map_err(|e| e.to_string())?;
        if let Some(p) = progress {
            p.set(1, LevelLoadStage::GeometryAndTextures);
        }
        let geo = StaticGeometry::read(&level).map_err(|e| e.to_string())?;
        if !mesh_rework.is_empty() {
            log::info!("{}: loaded {} reworked mesh override(s) from {}", level.name, mesh_rework.len(), assets.rework.meshes_dir().display());
        }
        let mut data = LevelSceneData::build_with_rework(&level, &geo, &modern, &mesh_rework, &mut resolve);
        // Free raw CPA static geometry before reading characters & AI scripts to lower peak load RAM.
        drop(geo);

        if let Some(p) = progress {
            p.set(2, LevelLoadStage::CharactersAndAi);
        }
        // Parse character geometries/skeletons and AI script graphs in parallel.
        let level_ref = &level;
        let (characters_res, ai_res) = std::thread::scope(|inner| {
            let h_ai = inner.spawn(move || Ai::read(level_ref));
            let ch = Characters::read(level_ref);
            let ai = h_ai.join().expect("AI reader worker panicked");
            (ch, ai)
        });
        let characters = characters_res.map_err(|e| e.to_string())?;
        // the scripts that drive the characters; without them the characters just play their animations
        data.world = match ai_res {
            Ok(ai) => Some(World::new_with_language(&level, Arc::new(ai), &characters, language.fix_name())),
            Err(e) => {
                log::warn!("{}: the characters' scripts can't be read: {e}", level.name);
                None
            }
        };
        data.rebuild_camera_collision();
        // the materials the scripts' effects draw with (the trails of Rayman's fist)
        let mut effect_materials: Vec<_> = data.world.as_ref().map(|w| w.ai().references().visual_materials.into_iter().collect()).unwrap_or_default();
        effect_materials.sort();
        for at in effect_materials {
            match Material::read(&level.memory, at) {
                Ok(m) => {
                    let index = data.add_material(&level, Some(&m), None, &modern, &mut resolve);
                    data.effect_materials.insert(at, index);
                }
                Err(e) => log::debug!("{}: visual material {at:?}: {e}", level.name),
            }
        }
        let mut hud_images = HashMap::new();
        for (&at, &mat_idx) in &data.effect_materials {
            let mat = &data.materials[mat_idx];
            let Some(layer) = mat.layers.first() else { continue };
            let tex = &data.textures[layer.texture];
            let Some(mip0) = tex.data.mips.first() else { continue };
            if tex.data.width == 0 || tex.data.height == 0 || mip0.len() != (tex.data.width * tex.data.height * 4) as usize {
                continue;
            }
            let mut rgba = mip0.clone();
            // Additive / light UI sprites often carry an opaque black background with
            // alpha = 255; derive smooth alpha from luminance so black edges stay transparent.
            if (mat.additive || tex.light) && tex.data.alpha == crate::render::texture::AlphaUse::None {
                for px in rgba.chunks_exact_mut(4) {
                    let luma = px[0].max(px[1]).max(px[2]);
                    px[3] = luma;
                }
            }
            hud_images.insert(at, crate::hud::HudSpriteImage {
                width: tex.data.width as usize,
                height: tex.data.height as usize,
                rgba,
            });
        }
        let characters = CharacterSceneData::build_with_rework(&level, characters, &mut data, &modern, &mesh_rework, &mut resolve);
        data.characters = characters;

        if let Some(p) = progress {
            p.set(3, LevelLoadStage::BuildingLighting);
        }
        let sectors = Sector::read_all(&level.memory, &level.scene).map_err(|e| e.to_string())?;
        data.environment = Environment::new(&sectors);
        data.characters.set_lighting(Lighting::new(&sectors));
        data.lights = LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);
        // Pre-build packed GPU vertices, 2D water tris, and (only when RT is on)
        // static RT-GI surfels off the main thread so `LevelScene::upload` has near-zero CPU stall.
        data.prepare_for_upload_with_gi(build_gi);
        let camera = start_camera(&level, &data);

        if let Some(p) = progress {
            p.set(4, LevelLoadStage::LoadingAudio);
        }
        let sound = sound_handle.join().unwrap_or(None);

        if let Some(p) = progress {
            p.set(5, LevelLoadStage::UploadingGpu);
        }
        Ok((data, hud_images, camera, sound))
    })
}

/// Texture paths (lower case) to archive and entry index.
fn texture_index(archives: &[(String, Arc<CntArchive>)]) -> HashMap<String, (usize, usize)> {
    let mut index = HashMap::new();
    for (a, (_, archive)) in archives.iter().enumerate() {
        for (e, entry) in archive.entries().iter().enumerate() {
            index.entry(entry.path.to_ascii_lowercase()).or_insert((a, e));
        }
    }
    index
}

/// Chest/head height above Rayman's feet used as the raycast anchor for `start_camera`.
const START_CAM_ANCHOR_Z: f32 = 1.6;
/// Preferred horizontal pullback distance behind Rayman (matches classic default when clear).
const START_CAM_DIST: f32 = 3.0;
/// Preferred initial eye height above Rayman's feet (matches classic default when clear).
const START_CAM_EYE_Z: f32 = 2.0;
/// Margin kept between the camera eye and any blocking wall along the ray.
const START_CAM_WALL_MARGIN: f32 = 0.45;
/// Minimum unobstructed clearance behind Rayman before rotating around to find open space.
const START_CAM_MIN_PREFERRED_CLEAR: f32 = 0.95;
/// Lateral clearance checked on `±right` so the near plane never clips adjacent cave/corridor walls.
const START_CAM_SIDE_MARGIN: f32 = 0.62;
/// Minimum vertical clearance above solid floors / below solid ceilings.
const START_CAM_FLOOR_CLEAR: f32 = 0.55;
const START_CAM_CEIL_CLEAR: f32 = 0.50;
/// Frustum-corner sightline offsets checked from `anchor` to `eye`.
const START_CAM_FRUSTUM_SIDE: f32 = 0.48;
const START_CAM_FRUSTUM_UP: f32 = 0.30;
const START_CAM_FRUSTUM_DOWN: f32 = 0.32;
/// Candidate horizontal yaw offsets (degrees around `-facing`) probed when behind-Rayman is cramped.
const START_CAM_YAW_OFFSETS_DEG: [f32; 6] = [0.0, 35.0, -35.0, 70.0, -70.0, 180.0];

struct StartCamCandidate {
    eye: Vec3,
    yaw_offset_deg: f32,
    dist: f32,
    side_clear: f32,
    frustum_clear: bool,
    los_clear: bool,
}

/// Returns Rayman's chest/head raycast anchor (`pos + Z*1.6`), clamped below any
/// low ceiling and lifted clear if a floor slab cuts right through chest height.
fn safe_rayman_anchor(pos: Vec3, collision: &CollisionWorld) -> Vec3 {
    let mut anchor = pos + Vec3::Z * START_CAM_ANCHOR_Z;
    let chest_lo = pos + Vec3::Z * 0.5;
    let ceil = collision.ray(chest_lo, anchor + Vec3::Z * 0.35, true);
    if let Some(c) = ceil {
        let max_z = (c.point.z - 0.25).max(chest_lo.z);
        if anchor.z > max_z {
            anchor.z = max_z;
        }
    }
    let probe_top_z = match ceil {
        Some(c) => (c.point.z - 0.02).min(anchor.z + 0.35),
        None => anchor.z + 0.35,
    };
    let probe_bot_z = anchor.z - 0.35;
    if probe_top_z > probe_bot_z + 0.01 {
        if let Some(floor) = collision
            .ray(
                Vec3::new(anchor.x, anchor.y, probe_top_z),
                Vec3::new(anchor.x, anchor.y, probe_bot_z),
                true,
            )
            .filter(|h| h.normal.z > 0.35)
        {
            let lifted_z = floor.point.z + 0.45;
            anchor.z = match ceil {
                Some(c) => lifted_z.min((c.point.z - 0.20).max(anchor.z)),
                None => lifted_z,
            };
        }
    }
    anchor
}

/// Keeps `eye` clear of floor slabs (`+0.55u` above) and low ceilings (`-0.50u` below)
/// without breaking line-of-sight to `anchor` or teleporting across thin ceilings/overhangs.
fn adjust_eye_vertical(anchor: Vec3, mut eye: Vec3, collision: &CollisionWorld) -> Vec3 {
    let ceil_close = collision.ray(eye, eye + Vec3::Z * START_CAM_CEIL_CLEAR, true);
    let probe_top_z = match ceil_close {
        Some(c) => (c.point.z - 0.02).min(eye.z + 0.35),
        None => eye.z + 0.35,
    };
    let probe_bot_z = eye.z - START_CAM_FLOOR_CLEAR;
    let floor_hit = if probe_top_z > probe_bot_z + 0.01 {
        collision
            .ray(
                Vec3::new(eye.x, eye.y, probe_top_z),
                Vec3::new(eye.x, eye.y, probe_bot_z),
                true,
            )
            .filter(|h| h.normal.z > 0.35)
    } else {
        None
    };

    if let Some(floor) = floor_hit {
        let want_z = floor.point.z + START_CAM_FLOOR_CLEAR;
        if want_z > eye.z {
            let ceil_above = collision.ray(
                Vec3::new(eye.x, eye.y, floor.point.z + 0.05),
                Vec3::new(eye.x, eye.y, want_z + START_CAM_CEIL_CLEAR),
                true,
            );
            let target_z = match ceil_above {
                Some(c) => {
                    let max_z = c.point.z - START_CAM_CEIL_CLEAR;
                    if want_z <= max_z {
                        want_z
                    } else {
                        ((floor.point.z + c.point.z) * 0.5).max(floor.point.z + 0.15)
                    }
                }
                None => want_z,
            };
            let candidate = Vec3::new(eye.x, eye.y, target_z);
            if collision.ray(anchor, candidate, false).is_none() {
                eye = candidate;
            } else if floor.point.z > eye.z {
                // Lifting over this upward-facing slab breaks LOS to `anchor`, so it is an
                // overhead balcony/floor above `eye`; drop cleanly beneath it instead.
                let under_z = floor.point.z - START_CAM_CEIL_CLEAR;
                let floor_below = collision
                    .ray(eye, Vec3::new(eye.x, eye.y, under_z - START_CAM_FLOOR_CLEAR), true)
                    .filter(|h| h.normal.z > 0.35);
                let safe_under = match floor_below {
                    Some(fb) => under_z.max((fb.point.z + floor.point.z) * 0.5),
                    None => under_z,
                };
                let under = Vec3::new(eye.x, eye.y, safe_under);
                if collision.ray(anchor, under, false).is_none() {
                    eye = under;
                }
            }
        }
    } else if let Some(ceil) = ceil_close {
        let want_z = ceil.point.z - START_CAM_CEIL_CLEAR;
        if want_z < eye.z {
            let floor_below = collision
                .ray(eye, Vec3::new(eye.x, eye.y, want_z - START_CAM_FLOOR_CLEAR), true)
                .filter(|h| h.normal.z > 0.35);
            let target_z = match floor_below {
                Some(fb) => {
                    let min_z = fb.point.z + START_CAM_FLOOR_CLEAR;
                    if want_z >= min_z {
                        want_z
                    } else {
                        ((fb.point.z + ceil.point.z) * 0.5).min(ceil.point.z - 0.15)
                    }
                }
                None => want_z,
            };
            let candidate = Vec3::new(eye.x, eye.y, target_z);
            if collision.ray(anchor, candidate, false).is_none() {
                eye = candidate;
            }
        }
    }
    eye
}

/// Checks `±right * START_CAM_SIDE_MARGIN` around `eye` and nudges away from close side walls
/// (e.g. narrow cave tunnels like `Knaar_30`) without pushing into an opposite wall or breaking LOS.
fn adjust_eye_lateral(anchor: Vec3, eye: Vec3, right: Vec3, collision: &CollisionWorld) -> (Vec3, f32) {
    let d_r = collision
        .ray(eye, eye + right * START_CAM_SIDE_MARGIN, false)
        .map_or(START_CAM_SIDE_MARGIN, |h| h.distance);
    let d_l = collision
        .ray(eye, eye - right * START_CAM_SIDE_MARGIN, false)
        .map_or(START_CAM_SIDE_MARGIN, |h| h.distance);

    if d_r >= START_CAM_SIDE_MARGIN && d_l >= START_CAM_SIDE_MARGIN {
        return (eye, START_CAM_SIDE_MARGIN);
    }

    let shift = if d_l < START_CAM_SIDE_MARGIN && d_r >= START_CAM_SIDE_MARGIN {
        let need = START_CAM_SIDE_MARGIN - d_l;
        let room_r = collision
            .ray(eye, eye + right * (START_CAM_SIDE_MARGIN + need), false)
            .map_or(START_CAM_SIDE_MARGIN + need, |h| h.distance);
        let avail_r = (room_r - START_CAM_SIDE_MARGIN).max(0.0);
        if avail_r >= need {
            need
        } else {
            ((room_r - d_l) * 0.5).max(0.0)
        }
    } else if d_r < START_CAM_SIDE_MARGIN && d_l >= START_CAM_SIDE_MARGIN {
        let need = START_CAM_SIDE_MARGIN - d_r;
        let room_l = collision
            .ray(eye, eye - right * (START_CAM_SIDE_MARGIN + need), false)
            .map_or(START_CAM_SIDE_MARGIN + need, |h| h.distance);
        let avail_l = (room_l - START_CAM_SIDE_MARGIN).max(0.0);
        if avail_l >= need {
            -need
        } else {
            -((room_l - d_r) * 0.5).max(0.0)
        }
    } else {
        (d_r - d_l) * 0.5
    };

    if shift.abs() > 1e-3 {
        let nudged = eye + right * shift;
        if collision.ray(eye, nudged, false).is_none() && collision.ray(anchor, nudged, false).is_none() {
            let settled = adjust_eye_vertical(anchor, nudged, collision);
            let new_r = collision
                .ray(settled, settled + right * START_CAM_SIDE_MARGIN, false)
                .map_or(START_CAM_SIDE_MARGIN, |h| h.distance);
            let new_l = collision
                .ray(settled, settled - right * START_CAM_SIDE_MARGIN, false)
                .map_or(START_CAM_SIDE_MARGIN, |h| h.distance);
            return (settled, new_r.min(new_l));
        }
    }

    (eye, d_r.min(d_l))
}

/// Tests four frustum-edge sightline rays (`±right`, `+Z`, `-Z` around `eye`) from `anchor`,
/// returning the earliest hit fraction if a doorway jamb, curving cave wall, or floor lip clips the lens.
fn check_frustum_clear(anchor: Vec3, eye: Vec3, right: Vec3, collision: &CollisionWorld) -> Option<f32> {
    let offsets = [
        right * START_CAM_FRUSTUM_SIDE,
        -right * START_CAM_FRUSTUM_SIDE,
        Vec3::Z * START_CAM_FRUSTUM_UP,
        -Vec3::Z * START_CAM_FRUSTUM_DOWN,
    ];
    let mut min_frac: Option<f32> = None;
    for off in offsets {
        let end = eye + off;
        let len = (end - anchor).length();
        if len < 1e-4 {
            continue;
        }
        if let Some(hit) = collision.ray(anchor, end, false) {
            let frac = (hit.distance / len).clamp(0.0, 1.0);
            if frac < 0.995 {
                min_frac = Some(min_frac.map_or(frac, |m| m.min(frac)));
            }
        }
    }
    min_frac
}

fn evaluate_start_cam_candidate(
    anchor: Vec3,
    dir_xy: Vec3,
    yaw_offset_deg: f32,
    collision: &CollisionWorld,
) -> StartCamCandidate {
    let dz = START_CAM_EYE_Z - START_CAM_ANCHOR_Z;
    let desired_eye = anchor + dir_xy * START_CAM_DIST + Vec3::Z * dz;
    let ray_vec = desired_eye - anchor;
    let full_len = ray_vec.length();
    let ray_dir = ray_vec / full_len.max(1e-5);

    let initial_eye = match collision.ray(anchor, desired_eye, false) {
        None => desired_eye,
        Some(hit) => {
            let safe = if hit.distance > START_CAM_WALL_MARGIN {
                (hit.distance - START_CAM_WALL_MARGIN).min(full_len)
            } else {
                (hit.distance * 0.5).max(0.05)
            };
            anchor + ray_dir * safe
        }
    };

    let vert_eye = adjust_eye_vertical(anchor, initial_eye, collision);
    let fwd_xy = Vec3::new(anchor.x - vert_eye.x, anchor.y - vert_eye.y, 0.0).normalize_or(-dir_xy);
    let right = fwd_xy.cross(Vec3::Z).normalize_or(Vec3::Y);
    let (mut eye, mut side_clear) = adjust_eye_lateral(anchor, vert_eye, right, collision);

    let mut frustum_clear = true;
    if let Some(min_frac) = check_frustum_clear(anchor, eye, right, collision) {
        let cur_vec = eye - anchor;
        let cur_len = cur_vec.length();
        if cur_len > 0.1 {
            let pull_len = (cur_len * min_frac - 0.25).max(0.35).min(cur_len);
            let pulled = anchor + (cur_vec / cur_len) * pull_len;
            let pulled = adjust_eye_vertical(anchor, pulled, collision);
            let (pulled, pulled_side) = adjust_eye_lateral(anchor, pulled, right, collision);
            if collision.ray(anchor, pulled, false).is_none() {
                eye = pulled;
                side_clear = pulled_side;
            }
        }
        frustum_clear = check_frustum_clear(anchor, eye, right, collision).is_none();
    }

    let los_clear = collision.ray(anchor, eye, false).is_none();
    let dist = eye.distance(anchor);
    StartCamCandidate { eye, yaw_offset_deg, dist, side_clear, frustum_clear, los_clear }
}

fn score_start_cam_candidate(c: &StartCamCandidate) -> f32 {
    let los_bonus = if c.los_clear { 10.0 } else { 0.0 };
    let frustum_bonus = if c.frustum_clear { 2.0 } else { 0.0 };
    let side_bonus = (c.side_clear / START_CAM_SIDE_MARGIN).clamp(0.0, 1.0);
    let yaw_penalty = (c.yaw_offset_deg.abs() / 180.0) * 1.40;
    los_bonus + frustum_bonus + side_bonus + c.dist.min(START_CAM_DIST) - yaw_penalty
}

/// Places the initial viewer camera around Rayman (`pos`, horizontal `facing`), guarding against
/// walls, floor slabs, low ceilings, and near-plane side-wall clips via static `CollisionWorld` rays.
fn place_start_camera(pos: Vec3, facing: Vec3, collision: &CollisionWorld) -> FlyCamera {
    let facing = Vec3::new(facing.x, facing.y, 0.0).normalize_or(Vec3::X);
    let back = -facing;
    let anchor = safe_rayman_anchor(pos, collision);

    let preferred = evaluate_start_cam_candidate(anchor, back, 0.0, collision);
    let best = if preferred.los_clear && preferred.dist >= START_CAM_MIN_PREFERRED_CLEAR {
        preferred
    } else {
        let mut best = preferred;
        let mut best_score = score_start_cam_candidate(&best);
        for &yaw_deg in &START_CAM_YAW_OFFSETS_DEG[1..] {
            let (s, c) = yaw_deg.to_radians().sin_cos();
            let dir_xy = Vec3::new(back.x * c - back.y * s, back.x * s + back.y * c, 0.0);
            let cand = evaluate_start_cam_candidate(anchor, dir_xy, yaw_deg, collision);
            let score = score_start_cam_candidate(&cand);
            if score > best_score {
                best = cand;
                best_score = score;
            }
        }
        best
    };

    let upper_body = pos + Vec3::Z * 1.4;
    let raw_target = if best.yaw_offset_deg.abs() <= 45.0 {
        let nominal = pos + facing * 12.0 + Vec3::Z * 1.0;
        if best.yaw_offset_deg == 0.0
            && (best.eye - (pos + back * START_CAM_DIST + Vec3::Z * START_CAM_EYE_Z)).length() < 0.05
        {
            nominal
        } else {
            let forward_target = match collision.ray(anchor, nominal, false) {
                Some(hit) if hit.distance < 2.5 => upper_body,
                Some(hit) => {
                    let dir = (nominal - anchor).normalize_or(facing);
                    anchor + dir * (hit.distance - 0.35).max(0.5)
                }
                None => nominal,
            };
            if collision
                .ray(best.eye, forward_target, false)
                .is_some_and(|h| h.distance < best.eye.distance(anchor) + 1.0)
            {
                upper_body
            } else {
                forward_target
            }
        }
    } else {
        upper_body
    };
    let target = if (raw_target - best.eye).length_squared() < 0.04 {
        best.eye + facing
    } else {
        raw_target
    };
    FlyCamera::looking_at(best.eye, target)
}

/// Behind and above where Rayman starts, guarded against wall/floor/ceiling
/// clipping, or overlooking the level when no Rayman placement exists.
fn start_camera(level: &Level, data: &LevelSceneData) -> FlyCamera {
    // On `ship_map` ("Special Invaders"), Ubisoft parked `Rayman` off-stage outside
    // the station over empty space; anchor the opening view on the playable shuttle inside the bay.
    if data.level_name.eq_ignore_ascii_case("ship_map") {
        if let Some(world) = data.world.as_ref() {
            if let Some(shuttle) = world.find("FHF_Mic_mFabShuttle") {
                let a = &world.actors[shuttle];
                let pos = a.position();
                let facing = a.sighting();
                return place_start_camera(pos, facing, &data.camera_collision);
            }
        }
    }
    let is_rayman = |at| level.scene.nodes.iter().any(|n| n.at == at && n.title().eq_ignore_ascii_case("rayman"));
    if let Some((_, t)) = level.header.fix_character_placements.iter().find(|(at, _)| is_rayman(*at)) {
        let pos = Vec3::from(t.position());
        // characters face along their -Y axis
        let facing = -Vec3::new(t.columns[1][0], t.columns[1][1], 0.0).normalize_or(Vec3::X);
        // Check if Rayman's static staging placement is trapped inside a closed boiler/archway
        // (e.g. `Tower_40` / `fact_34` where the level's tick-0 script warps Rayman into the arena)
        // and fall back to `StdCamer` when its initial view is cleanly in open space.
        let cam = place_start_camera(pos, facing, &data.camera_collision);
        let anchor = pos + Vec3::Z * START_CAM_ANCHOR_Z;
        let world_blocked_eye = data.world.as_ref().is_some_and(|w| {
            w.collision.ray(anchor, cam.position, false).is_some()
                || w.collision.ray(cam.position, cam.position + cam.forward() * 1.5, false).is_some()
        });
        let static_blocked_fwd = data
            .camera_collision
            .ray(cam.position, cam.position + cam.forward() * 1.8, false)
            .is_some();
        if world_blocked_eye || static_blocked_fwd {
            if let Some(world) = data.world.as_ref() {
                if let Some((sc_pos, sc_tgt, _)) = world.camera_view() {
                    if sc_pos.is_finite()
                        && sc_tgt.is_finite()
                        && sc_pos.distance(sc_tgt) > 0.5
                        && data.camera_collision.ray(sc_pos, sc_pos + (sc_tgt - sc_pos).normalize_or(Vec3::X) * 1.2, false).is_none()
                    {
                        return FlyCamera::looking_at(sc_pos, sc_tgt);
                    }
                }
            }
            // Otherwise retry against the physics `CollisionWorld` (which includes SPO walls like boilers).
            if let Some(world) = data.world.as_ref() {
                return place_start_camera(pos, facing, &world.collision);
            }
        }
        return cam;
    }
    match data.bounds {
        Some((lo, hi)) => {
            let center = (lo + hi) * 0.5;
            let size = (hi - lo).max_element().max(1.0);
            FlyCamera::looking_at(center + Vec3::new(-0.4, -0.4, 0.3) * size, center)
        }
        None => FlyCamera::new(Vec3::ZERO, 0.0, 0.0),
    }
}

/// Reloads the textures whose rework PNG (or text entry) changed.
fn reload_changed(
    scene: &mut LevelScene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    assets: &Assets,
    older: &Assets,
    archives: &[(String, Arc<CntArchive>)],
) {
    let changes = assets.changes_since(older);
    let texts_changed = changes.fonts || changes.texts;
    let changed: Vec<_> = scene
        .texture_sources()
        .filter(|&(_, _, (a, e))| {
            let (archive_name, archive) = &archives[a];
            let path = &archive.entries()[e].path;
            changes.files.contains(&assets.rework.path_for(archive_name, path)) || (texts_changed && assets.texts.get(path).is_some())
        })
        .map(|(slot, _, source)| (slot, source))
        .collect();
    for (slot, (a, e)) in changed {
        let (archive_name, archive) = &archives[a];
        match assets.texture(archive_name, archive, e, false) {
            Ok(t) => {
                log::info!("reloaded {}", archive.entries()[e].path);
                scene.replace_texture(device, queue, renderer, slot, t.mips);
            }
            Err(err) => log::warn!("{}: {err}", archive.entries()[e].path),
        }
    }
}

fn pause_cheat_toggle_row(
    ui: &mut egui::Ui,
    row_w: f32,
    label: &str,
    note: &str,
    value: &mut bool,
    focused: bool,
    lang: Language,
) -> bool {
    let p = current();
    let pad_x = 8.0;
    let pad_y = 8.0;
    let text_gap = 3.0;
    let ctrl_w = 112.0;
    let text_col_w = (row_w - ctrl_w - pad_x - 14.0).max(110.0);
    let label_col = if *value || focused { p.accent } else { p.ink };
    let label_galley = ui
        .painter()
        .layout(label.to_owned(), semibold(14.5), label_col, text_col_w);
    let note_galley = ui
        .painter()
        .layout(note.to_owned(), body(11.5), p.ink_muted, text_col_w);
    let text_h = label_galley.size().y + text_gap + note_galley.size().y;
    let row_h = (text_h + pad_y * 2.0).max(46.0);
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(row_w, row_h));
    if focused {
        ui.painter().rect_filled(row.shrink2(egui::vec2(0.0, 2.0)), 6.0, p.surface_hi.gamma_multiply(0.55));
    }
    ui.painter().line_segment(
        [egui::pos2(row.min.x, row.max.y), egui::pos2(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, p.divider),
    );
    let text_top = row.center().y - text_h * 0.5;
    let label_h = label_galley.size().y;
    ui.painter().galley(egui::pos2(row.min.x + pad_x, text_top), label_galley, label_col);
    ui.painter().galley(
        egui::pos2(row.min.x + pad_x, text_top + label_h + text_gap),
        note_galley,
        p.ink_muted,
    );
    let split = row.max.x - ctrl_w;
    let ctrl = egui::Rect::from_min_max(egui::pos2(split, row.min.y), row.max - egui::vec2(4.0, 0.0));
    let mut hovered = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(ctrl).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        let on_btn = egui::Button::new(
            egui::RichText::new(i18n::on_off(*value, lang))
                .font(semibold(13.0))
                .color(if *value { p.on_accent } else { p.ink_muted }),
        )
        .fill(if *value { p.accent } else { p.recessed })
        .stroke(egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { p.ink } else { p.border }))
        .corner_radius(7.0)
        .min_size(egui::vec2(86.0, 28.0));
        let resp = ui.add(on_btn);
        hovered = resp.hovered();
        if resp.clicked() {
            *value = !*value;
        }
    });
    ui.advance_cursor_after_rect(row);
    ui.add_space(2.0);
    hovered
}

fn pause_setting_row(
    ui: &mut egui::Ui,
    row_w: f32,
    label: &str,
    note: &str,
    focus: crate::ui::SlotFocus,
    control: impl FnOnce(&mut egui::Ui),
) {
    crate::ui::dynamic_setting_row(ui, row_w, 0.46, label, 15.0, note, 12.5, 56.0, focus, control);
}

fn pause_slider_row(ui: &mut egui::Ui, row_w: f32, label: &str, note: &str, value: &mut f32, focus: crate::ui::SlotFocus) {
    pause_range_slider_row(ui, row_w, label, note, value, 0.0..=1.0, focus);
}

fn pause_range_slider_row(
    ui: &mut egui::Ui,
    row_w: f32,
    label: &str,
    note: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    focus: crate::ui::SlotFocus,
) {
    let p = current();
    pause_setting_row(ui, row_w, label, note, focus, |ui| {
        ui.add(egui::Slider::new(value, range).show_value(false));
        ui.add_space(8.0);
        let pct = (*value * 100.0).round() as i32;
        ui.label(
            egui::RichText::new(format!("{pct:>3}%"))
                .font(semibold(13.0))
                .color(if focus.highlight { p.accent } else { p.ink_muted }),
        );
    });
}

fn pause_control_row(ui: &mut egui::Ui, row_w: f32, label: &str, pad_binding: &str, kb_binding: &str) {
    let p = current();
    let c1_w = (row_w * 0.40 - 12.0).max(90.0);
    let c2_w = (row_w * 0.32 - 20.0).max(80.0);
    let c3_w = (row_w * 0.28 - 20.0).max(70.0);
    let g_lbl = ui.painter().layout(label.to_owned(), body(13.5), p.ink, c1_w);
    let g_pad = ui.painter().layout(pad_binding.to_owned(), semibold(12.5), p.accent, c2_w);
    let g_kb = ui.painter().layout(kb_binding.to_owned(), semibold(12.5), p.ink_muted, c3_w);
    let row_h = g_lbl.size().y
        .max(g_pad.size().y + 8.0)
        .max(g_kb.size().y + 8.0)
        .max(24.0)
        + 10.0;
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(row_w, row_h));
    ui.painter().line_segment(
        [egui::pos2(row.min.x, row.max.y), egui::pos2(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, p.divider.gamma_multiply(0.85)),
    );
    let col1 = row.min.x + row.width() * 0.40;
    let col2 = row.min.x + row.width() * 0.72;
    ui.painter().galley(
        egui::pos2(row.min.x + 4.0, row.center().y - g_lbl.size().y * 0.5),
        g_lbl,
        p.ink,
    );
    if pad_binding == "—" {
        ui.painter().text(
            egui::pos2(col1, row.center().y),
            egui::Align2::LEFT_CENTER,
            "—",
            body(13.0),
            p.ink_muted.gamma_multiply(0.55),
        );
    } else {
        let pill_sz = g_pad.size() + egui::vec2(16.0, 6.0);
        let pill_r = egui::Rect::from_min_size(
            egui::pos2(col1, row.center().y - pill_sz.y * 0.5),
            pill_sz,
        );
        ui.painter().rect_filled(pill_r, 6.0, p.surface);
        if !p.dark {
            ui.painter().rect_stroke(pill_r, 6.0, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
        }
        ui.painter().galley(pill_r.min + egui::vec2(8.0, 3.0), g_pad, p.accent);
    }
    let kb_sz = g_kb.size() + egui::vec2(16.0, 6.0);
    let kb_r = egui::Rect::from_min_size(
        egui::pos2((row.max.x - 4.0 - kb_sz.x).max(col2), row.center().y - kb_sz.y * 0.5),
        kb_sz,
    );
    ui.painter().rect_filled(kb_r, 6.0, if p.dark { p.recessed } else { p.card });
    ui.painter().rect_stroke(kb_r, 6.0, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    ui.painter().galley(kb_r.min + egui::vec2(8.0, 3.0), g_kb, p.ink_muted);
    ui.advance_cursor_after_rect(row);
    ui.add_space(2.0);
}

fn localize_stage_label(name: &str, lang: Language) -> String {
    if let Some((_, world, stage)) = r3_sim::campaign::find_stage(name) {
        format!(
            "{} · {}",
            i18n::world_name(world.env, lang),
            i18n::stage_title(stage.id, stage.title, lang)
        )
    } else {
        name.to_owned()
    }
}

fn localize_stage_title(name: &str, lang: Language) -> String {
    if let Some((_, _, stage)) = r3_sim::campaign::find_stage(name) {
        i18n::stage_title(stage.id, stage.title, lang).to_owned()
    } else {
        name.to_owned()
    }
}

/// Maps CPA `global.Int_0` suit kind (`0=Vortex, 1=Throttle, 2=LockJaw, 3=Shock Rocket, 4=Heavy Metal`)
/// to `crate::i18n::suit_name` code (`0=None, 1=Vortex, 2=Heavy Metal, 3=LockJaw, 4=Shock Rocket, 5=Throttle`).
fn cpa_suit_to_i18n_code(suit_choice: Option<u8>) -> u8 {
    match suit_choice {
        Some(0) => 1,
        Some(4) => 2,
        Some(2) => 3,
        Some(3) => 4,
        Some(1) => 5,
        _ => 0,
    }
}

fn localize_quicksave_block_reason(reason: &'static str, lang: Language) -> &'static str {
    if lang == Language::English {
        return reason;
    }
    match reason {
        "Quicksave is not available here" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible ici",
            "Guardado rápido no disponible aquí",
            "Salvataggio rapido non disponibile qui",
            "Schnellspeichern ist hier nicht verfügbar",
        ),
        "Quicksave is not available right now" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible pour le moment",
            "Guardado rápido no disponible ahora mismo",
            "Salvataggio rapido non disponibile al momento",
            "Schnellspeichern ist momentan nicht verfügbar",
        ),
        "Quicksave is not available during cutscenes" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible pendant les cinématiques",
            "Guardado rápido no disponible durante cinemáticas",
            "Salvataggio rapido non disponibile durante i filmati",
            "Schnellspeichern in Zwischensequenzen nicht verfügbar",
        ),
        "Quicksave is not available during vehicle sections" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible en véhicule",
            "Guardado rápido no disponible en vehículos",
            "Salvataggio rapido non disponibile sui veicoli",
            "Schnellspeichern in Fahrzeugabschnitten nicht verfügbar",
        ),
        "Quicksave is not available while guiding a Shock Rocket" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible en guidant une Roquette",
            "Guardado rápido no disponible guiando un Cohete",
            "Salvataggio rapido non disponibile guidando un Razzo",
            "Schnellspeichern beim Steuern einer Schockrakete nicht verfügbar",
        ),
        "Quicksave is not available while grappling" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible pendant le grappin",
            "Guardado rápido no disponible usando la Garra",
            "Salvataggio rapido non disponibile con la Chela",
            "Schnellspeichern beim Greifen nicht verfügbar",
        ),
        "Quicksave is not available while swimming up the waterfall" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible dans la cascade",
            "Guardado rápido no disponible en la cascada",
            "Salvataggio rapido non disponibile nella cascata",
            "Schnellspeichern im Wasserfall nicht verfügbar",
        ),
        "Quicksave is not available during special gameplay" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible dans cette séquence",
            "Guardado rápido no disponible en esta secuencia",
            "Salvataggio rapido non disponibile in questa sequenza",
            "Schnellspeichern in diesem Spezialabschnitt nicht verfügbar",
        ),
        "Cannot quicksave in mid-air" => t(
            lang,
            reason,
            "Impossible de sauvegarder en plein air",
            "No se puede guardar en el aire",
            "Impossibile salvare a mezz'aria",
            "Schnellspeichern in der Luft nicht möglich",
        ),
        "Quicksave is not available while taking damage" => t(
            lang,
            reason,
            "Sauvegarde rapide indisponible en subissant des dégâts",
            "Guardado rápido no disponible al recibir daño",
            "Salvataggio rapido non disponibile mentre subisci danni",
            "Schnellspeichern bei Schaden nicht verfügbar",
        ),
        "Cannot quicksave while climbing or hanging" => t(
            lang,
            reason,
            "Impossible de sauvegarder en grimpant ou suspendu",
            "No se puede guardar trepando o colgado",
            "Impossibile salvare arrampicandosi o appesi",
            "Schnellspeichern beim Klettern oder Hängen nicht möglich",
        ),
        "Cannot quicksave while sliding" => t(
            lang,
            reason,
            "Impossible de sauvegarder en glissant",
            "No se puede guardar deslizando",
            "Impossibile salvare scivolando",
            "Schnellspeichern beim Rutschen nicht möglich",
        ),
        "Cannot quicksave while swimming" => t(
            lang,
            reason,
            "Impossible de sauvegarder en nageant",
            "No se puede guardar nadando",
            "Impossibile salvare nuotando",
            "Schnellspeichern beim Schwimmen nicht möglich",
        ),
        "Cannot quicksave on hazardous ground" => t(
            lang,
            reason,
            "Impossible de sauvegarder sur un sol dangereux",
            "No se puede guardar en suelo peligroso",
            "Impossibile salvare su terreno pericoloso",
            "Schnellspeichern auf gefährlichem Untergrund nicht möglich",
        ),
        _ => reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3_sim::collide::Surface;

    fn add_quad(world: &mut CollisionWorld, a: Vec3, b: Vec3, c: Vec3, d: Vec3, normal: Vec3) {
        for (p, q, r) in [(a, b, c), (a, c, d)] {
            world.add(Surface { a: p, b: q, c: r, normal, flags: 0, ai_type: 0, spo: None });
        }
    }

    #[test]
    fn start_camera_clamps_wall_rotates_from_tight_back_wall_lifts_above_floor_and_clears_side_wall() {
        let anchor = Vec3::new(0.0, 0.0, START_CAM_ANCHOR_Z);

        // 1. Open space: sits at preferred behind-Rayman position looking along +X.
        let empty = CollisionWorld::default();
        let open = place_start_camera(Vec3::ZERO, Vec3::X, &empty);
        assert!((open.position - Vec3::new(-START_CAM_DIST, 0.0, START_CAM_EYE_Z)).length() < 1e-3);
        assert!(open.forward().x > 0.98, "expected forward look along +X, got {:?}", open.forward());

        // 2. Wall between anchor and desired_eye at x = -2.0: pulls forward by WALL_MARGIN.
        let mut mid_wall = CollisionWorld::default();
        add_quad(
            &mut mid_wall,
            Vec3::new(-2.0, -8.0, -4.0),
            Vec3::new(-2.0, 8.0, -4.0),
            Vec3::new(-2.0, 8.0, 8.0),
            Vec3::new(-2.0, -8.0, 8.0),
            Vec3::X,
        );
        let pulled = place_start_camera(Vec3::ZERO, Vec3::X, &mid_wall);
        assert!(
            pulled.position.x > -2.0 + START_CAM_WALL_MARGIN - 0.02 && pulled.position.x < -1.0,
            "camera must stop WALL_MARGIN in front of wall at x=-2.0, got {:?}",
            pulled.position
        );
        assert!(pulled.position.y.abs() < 0.05, "camera should stay behind Rayman, got {:?}", pulled.position);
        assert!(pulled.forward().x > 0.95, "camera should still look forward, got {:?}", pulled.forward());
        assert!(mid_wall.ray(anchor, pulled.position, false).is_none());

        // 3. Wall immediately behind Rayman (0.5u behind): rotates to an unobstructed open angle
        //    and aims cleanly at Rayman's upper body instead of staring into the wall.
        let mut tight_wall = CollisionWorld::default();
        add_quad(
            &mut tight_wall,
            Vec3::new(-0.5, -10.0, -4.0),
            Vec3::new(-0.5, 10.0, -4.0),
            Vec3::new(-0.5, 10.0, 8.0),
            Vec3::new(-0.5, -10.0, 8.0),
            Vec3::X,
        );
        let rotated = place_start_camera(Vec3::ZERO, Vec3::X, &tight_wall);
        assert!(
            rotated.position.x > 0.0 && rotated.position.distance(anchor) > 2.5,
            "camera must rotate out into open space when wall is 0.5u behind, got {:?}",
            rotated.position
        );
        assert!(tight_wall.ray(anchor, rotated.position, false).is_none());
        let to_rayman = (Vec3::new(0.0, 0.0, 1.4) - rotated.position).normalize();
        assert!(
            to_rayman.dot(rotated.forward()) > 0.95,
            "rotated camera must aim at Rayman's upper body, got fwd={:?} vs to_rayman={:?}",
            rotated.forward(),
            to_rayman
        );

        // 4a. Floor slab at z = 1.55 behind Rayman (within floor clearance of eye.z = 1.80): lifts clear.
        let mut low_slab = CollisionWorld::default();
        add_quad(
            &mut low_slab,
            Vec3::new(-6.0, -6.0, 1.55),
            Vec3::new(-1.0, -6.0, 1.55),
            Vec3::new(-1.0, 6.0, 1.55),
            Vec3::new(-6.0, 6.0, 1.55),
            Vec3::Z,
        );
        let lifted_low = place_start_camera(Vec3::ZERO, Vec3::X, &low_slab);
        assert!(
            lifted_low.position.z >= 1.55 + START_CAM_FLOOR_CLEAR - 0.02,
            "camera must lift clear of z=1.55 floor slab, got {:?}",
            lifted_low.position
        );
        assert!(low_slab.ray(anchor, lifted_low.position, false).is_none());

        // 4b. Floor slab at z = START_CAM_EYE_Z + 0.10 behind Rayman (raw desired_eye spawns embedded inside):
        //     lifts clear above slab_z + START_CAM_FLOOR_CLEAR while preserving unobstructed LOS.
        let high_slab_z = START_CAM_EYE_Z + 0.10;
        let mut high_slab = CollisionWorld::default();
        add_quad(
            &mut high_slab,
            Vec3::new(-6.0, -6.0, high_slab_z),
            Vec3::new(-2.4, -6.0, high_slab_z),
            Vec3::new(-2.4, 6.0, high_slab_z),
            Vec3::new(-6.0, 6.0, high_slab_z),
            Vec3::Z,
        );
        let lifted_high = place_start_camera(Vec3::ZERO, Vec3::X, &high_slab);
        assert!(
            lifted_high.position.z >= high_slab_z + START_CAM_FLOOR_CLEAR - 0.02,
            "camera must lift out of embedded z={high_slab_z} floor slab, got {:?}",
            lifted_high.position
        );
        assert!(high_slab.ray(anchor, lifted_high.position, false).is_none());

        // 5. Close left cave wall (y = +0.20): nudges right to maintain START_CAM_SIDE_MARGIN clearance.
        let mut side_wall = CollisionWorld::default();
        add_quad(
            &mut side_wall,
            Vec3::new(-6.0, 0.20, -4.0),
            Vec3::new(2.0, 0.20, -4.0),
            Vec3::new(2.0, 0.20, 8.0),
            Vec3::new(-6.0, 0.20, 8.0),
            Vec3::NEG_Y,
        );
        let nudged = place_start_camera(Vec3::ZERO, Vec3::X, &side_wall);
        assert!(
            nudged.position.y <= 0.20 - START_CAM_SIDE_MARGIN + 0.02,
            "camera must nudge away from close left wall at y=0.20, got {:?}",
            nudged.position
        );
        assert!(side_wall.ray(anchor, nudged.position, false).is_none());
    }
}
