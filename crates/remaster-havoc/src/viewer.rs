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
use r3_sim::{MenuRequest, SaveState, VideoRequest, World};
use r3_data::level::sector::Sector;
use r3_data::level::Level;

use crate::assets::Assets;
use crate::audio::{AudioEngine, AudioEnvironment};
use crate::climate::Climates;
use crate::data::GameData;
use crate::gamepad::{ControllerKind, GamepadFrame, RumblePulse};
use crate::modern::ModernMaterials;
use crate::render::water::WaterInput;
use crate::render::lighting::Lighting;
use crate::render::lights::LevelLights;
use crate::render::wind::{self, Wind, WindUniform};
use crate::settings::{
    AudioSettings, BindAction, BindKey, Display, DlssMode, FpsCap, GraphicsQuality, KeyBindings, Language, LightShadows, MouseSettings,
    Settings, ThemeMode,
};
use crate::play::{Keys, Play};
use crate::water_activity::WaterActivity;
use crate::render::characters::CharacterSceneData;
use crate::render::environment::Environment;
use crate::render::level::TextureLookup;
use crate::render::post::PostOverrides;
use crate::render::{CameraUniform, FlyCamera, LevelScene, LevelSceneData, Renderer};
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
}

impl LevelView {
    pub fn open_session(
        name: &str,
        data: &GameData,
        assets: Arc<Assets>,
        mut save: SaveState,
        session: PlaySession,
        language: Language,
    ) -> LevelView {
        let (tx, rx) = channel();
        let dir = data.dir.clone();
        let data_dir = dir.clone();
        let available_levels: Vec<String> = data.levels.clone();
        if let PlaySession::Campaign { revisit_env, .. } = session {
            save.record_stage_entered(name, revisit_env != 0);
        }
        let archives: Vec<_> = data.archives.iter().filter(|(n, _)| n.starts_with("tex32")).cloned().collect();
        let level_name = name.to_owned();
        let worker_archives = archives.clone();
        let worker_assets = assets.clone();
        std::thread::spawn(move || {
            let start = Instant::now();
            let result = load(&dir, &level_name, &worker_archives, &worker_assets, language)
                .map(|(data, hud_images, camera, sound)| Loaded { data, hud_images, camera, sound, took: start.elapsed() });
            let _ = tx.send(result);
        });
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
        }
    }

    /// Opens the level recorded in `qs` and restores the exact full-state
    /// quicksave snapshot as soon as the level finishes loading.
    pub fn open_quicksave(
        qs: crate::save::QuicksaveFile,
        data: &GameData,
        assets: Arc<Assets>,
        language: Language,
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
    fn attempt_quicksave(&mut self) {
        if self.active_video.is_some() || self.sk8_skip_prompt {
            self.set_quicksave_toast("Quicksave is not available during cutscenes", BERRY);
            return;
        }
        if self.photo.active {
            self.set_quicksave_toast("Exit Photo Mode to quicksave", BERRY);
            return;
        }
        if self.play.is_none() {
            self.set_quicksave_toast("Quicksave is only available while playing Rayman", BERRY);
            return;
        }
        let cam_orbit = self
            .play
            .as_ref()
            .map_or((self.camera.yaw, self.camera.pitch, 5.5), |p| p.camera_orbit());
        let level_name = self.name.clone();
        let session = self.session;
        let State::Ready(scene) = &mut self.state else {
            self.set_quicksave_toast("Quicksave is not available while loading", BERRY);
            return;
        };
        let Some(world) = scene.world_mut() else {
            self.set_quicksave_toast("Quicksave is not available right now", BERRY);
            return;
        };
        if let Some(reason) = world.quicksave_block_reason(&level_name) {
            self.set_quicksave_toast(reason, BERRY);
            if self.paused {
                self.pause_note = Some((reason.to_owned(), Instant::now()));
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
            let msg = format!("Quicksaved  ·  {}", meta.saved_time_display);
            self.quicksave_sync = Some(meta);
            self.set_quicksave_toast(msg.clone(), EMERALD);
            if self.paused {
                self.pause_note = Some((msg, Instant::now()));
            }
        } else {
            self.set_quicksave_toast("Could not write quicksave file", BERRY);
            if self.paused {
                self.pause_note = Some(("Could not write quicksave file".to_owned(), Instant::now()));
            }
        }
    }

    /// Attempts to load the latest full-state quicksave (`F9`). Restores
    /// instantaneously in-place when already inside the same level, or returns
    /// `Some(ViewAction::LoadQuicksave)` to seamlessly load the saved level.
    fn attempt_quickload(&mut self) -> Option<ViewAction> {
        let Some(qs) = crate::save::load_quicksave() else {
            self.set_quicksave_toast("No quicksave found  ·  Press F5 to quicksave", BERRY);
            if self.paused {
                self.pause_note = Some(("No quicksave found (press F5 first)".to_owned(), Instant::now()));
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
                let msg = format!("Quicksave Loaded  ·  {}", qs.meta.stage_title());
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
                self.set_quicksave_toast("Failed to load quicksave", BERRY);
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
        let now = Instant::now();
        self.photo.saved_toast = Some((msg, now));
        self.photo.shutter_flash = Some(now);
    }

    /// Starts playing Rayman once the level is shown (developer option);
    /// `here` first puts him on the ground under the camera.
    pub fn request_play(&mut self, here: bool) {
        self.play_requested = true;
        self.play_here_requested = here;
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
            self.pause_note = Some(("Saved to Slot 1!".to_owned(), Instant::now()));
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
            self.play_note = Some(("No ground under the camera to put Rayman on".to_owned(), Instant::now()));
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
            };
        }
        let Some(scene) = self.scene() else {
            return PostOverrides::default();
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
            };
        }
        PostOverrides {
            music_beat,
            music_bass,
            music_fx,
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
            None => self.play_note = Some(("Playing needs Character scripts on (Options) and a level with Rayman".to_owned(), Instant::now())),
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
        self.ambient_ripples = display.ambient_ripples;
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
            scene.set_modern(device, queue, renderer, display.effective_modern());
            scene.set_updated_models(device, queue, renderer, display.effective_updated_models());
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
                if matches!(self.session, PlaySession::Campaign { .. }) && self.play.is_some() && sim_dt > 0.0 {
                    world.game_flow.save.play_time_secs += sim_dt as f64;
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
                    let mut scene = LevelScene::upload(device, queue, renderer, loaded.data);
                    scene.set_modern(device, queue, renderer, display.effective_modern());
            scene.set_updated_models(device, queue, renderer, display.effective_updated_models());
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
                    self.audio = loaded.sound.map(|(bank, archives)| AudioEngine::start(&self.data_dir, bank, archives, audio_settings, self.language.lang_tag()));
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
                                    let msg = format!(
                                        "Quicksave Loaded  ·  {} ({})",
                                        qs.meta.stage_title(),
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
                                    self.set_quicksave_toast("Could not restore quicksave", BERRY);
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
        self.ambient_ripples = display.ambient_ripples;
        let State::Ready(scene) = &mut self.state else { return };
        scene.set_modern(device, queue, renderer, display.effective_modern());
            scene.set_updated_models(device, queue, renderer, display.effective_updated_models());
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
    fn draw_graphics_toast(&self, painter: &egui::Painter, screen: egui::Rect) {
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
                if self.using_gamepad { "Classic Graphics (2003)  ·  D-Pad →" } else { "Classic Graphics (2003)  ·  F1" },
                egui::Color32::from_rgb(248, 202, 118),
            )
        } else {
            (
                if self.using_gamepad { "Remastered Graphics  ·  D-Pad →" } else { "Remastered Graphics  ·  F1" },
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

        // Fullscreen Bink (`.bik`) video cutscene playback (Doctor Otto/Roméo/Art Rytus, world FMVs).
        if self.active_video.is_some() {
            if ui.input(|i| settings.keybinds.quicksave.is_pressed(i)) {
                self.set_quicksave_toast("Quicksave is not available during cutscenes", BERRY);
            }
            if ui.input(|i| settings.keybinds.quickload.is_pressed(i)) {
                if let Some(ql) = self.attempt_quickload() {
                    return (Some(ql), settings_changed);
                }
            }
            let vid_action = self.video_cutscene_frame(ui, pad, controller_name);
            self.draw_quicksave_toast(&painter, screen);
            return (vid_action, settings_changed);
        }

        // Global in-game Quicksave & Quickload bindings (suppressed while capturing a new keybind).
        if self.rebinding_action.is_none() {
            if ui.input(|i| settings.keybinds.quicksave.is_pressed(i)) {
                self.attempt_quicksave();
            }
            if ui.input(|i| settings.keybinds.quickload.is_pressed(i)) {
                if let Some(ql) = self.attempt_quickload() {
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
                    "Classic 2003 UI  ·  F2"
                } else {
                    "Remastered UI  ·  F2"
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

        // Global in-game Experimental RT Global Illumination live A/B toggle (`F4`)
        if self.rebinding_action.is_none() && ui.input(|i| i.key_pressed(Key::F4)) {
            if settings.display.effective_modern() {
                settings.display.rt_gi = !settings.display.rt_gi;
                let on = settings.display.rt_gi;
                self.set_quicksave_toast(
                    if on {
                        "RT Global Illumination: ON  ·  F4"
                    } else {
                        "RT Global Illumination: OFF  ·  F4"
                    },
                    if on { EMERALD } else { egui::Color32::from_rgb(180, 198, 224) },
                );
                settings_changed = true;
                log::info!("{}: RT Global Illumination toggled {}", self.name, if on { "ON" } else { "OFF" });
            } else {
                self.set_quicksave_toast(
                    "Ray Tracing requires Remastered mode (F1)",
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
            let (photo_action, photo_display_changed) = self.photo_frame(ui, dt, response, &mut settings.display, pad, settings.controller.camera_sensitivity);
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
        let title = match &self.state {
            State::Loading(_) => {
                if is_dev_playground {
                    "Loading Dev Model Showcase Playground…".to_owned()
                } else {
                    format!("Loading {}…", self.name)
                }
            }
            State::Ready(_) => {
                if is_dev_playground {
                    "Dev Model Showcase Playground".to_owned()
                } else {
                    self.name.clone()
                }
            }
            State::Failed(_) => format!("{} could not be loaded", self.name),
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
                "Free Camera · L-Stick move · R-Stick look · R1/L1 up/down · Square fast · D-Pad ↑↓ speed · D-Pad ← play Rayman · D-Pad → graphics · Create photo · Options back"
            } else {
                "Free Camera · L-Stick move · R-Stick look · RB/LB up/down · X fast · D-Pad ↑↓ speed · D-Pad ← play Rayman · D-Pad → graphics · View photo · Menu back"
            }
        } else {
            "Drag to look · WASD to move · E and Q up and down · Shift faster · wheel sets speed · F splash · G gust · F1 graphics · F2 UI · F6 photo · P play Rayman · Esc back"
        };
        let hint = painter.layout_no_wrap(hint.to_owned(), body(14.0), LILAC);
        let at = screen.left_bottom() + egui::vec2(pad + 12.0, -pad - 8.0 - hint.size().y);
        panel(at, vec![(hint, 0.0)]);
        if is_dev_playground {
            if self.draw_dev_playground_hud(ui, &painter, screen, settings) {
                settings_changed = true;
            }
        }
        self.draw_graphics_toast(&painter, screen);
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
                crate::hud::draw(&painter, screen, &hud, false, world.cinemascope, toast, None, None, &self.hud_textures, Some(vp), classic_arg);
                if !world.cinemascope && !scene.secret_finder_targets().is_empty() {
                    crate::hud::draw_secret_finder_guides(
                        &painter,
                        screen,
                        scene.secret_finder_targets(),
                        self.camera.position,
                        vp,
                        scene.elapsed(),
                    );
                }
                if !self.stat_popups.is_empty() {
                    crate::hud::draw_stat_popups(&painter, screen, &self.stat_popups, &hud, false, world.cinemascope, classic_hud_on);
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
                            egui::RichText::new(if um_on { "Updated Models: ON (M)" } else { "Updated Models: OFF (M)" })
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
        if self.sk8_skip_prompt {
            return self.sk8_skip_prompt_frame(ui, pad, controller_name);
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
        let Some(play) = self.play.as_mut() else { return (None, false) };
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
        if can_cancel_rocket_aim && (rmb_pressed || cancel_aim_key || pad.east_pressed) && world.cancel_shock_rocket_aim() {
            is_shock_rocket = false;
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
            world.steer_shock_rocket(rocket_dx, rocket_dy);
        } else if razorfly_mode.is_some() {
            // Direct steering for `Tower_30`'s Armaguiddon (`Mic_mRazorFly`).
            let sx = (keys.move_axis[0] + pad.right_stick[0]).clamp(-1.0, 1.0);
            let pad_y_sign = if pad.connected && settings.controller.invert_y { -1.0 } else { 1.0 };
            let sy = (keys.move_axis[1] + pad.right_stick[1]).clamp(-1.0, 1.0) * pad_y_sign;
            let sens = settings.controller.camera_sensitivity.clamp(0.4, 2.2);
            let rf_dx = mouse_dx + sx * 790.0 * sens * dt;
            let rf_dy = mouse_dy - sy * 625.0 * sens * dt;
            world.steer_razorfly(rf_dx, rf_dy, dt);
        } else if (rmb_down || pad.strafe) && !now_fp && !is_scripted && world.lock_target_position().is_none() {
            // Holding RMB or R1/R2 (Strafe/Lock-on) without a target orients Rayman
            // along the camera's horizontal aim so navigating narrow ledges is effortless.
            let cam_fwd = Vec3::new(self.camera.yaw.cos(), self.camera.yaw.sin(), 0.0);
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
        if ui.input(|i| i.key_pressed(Key::F3) && i.modifiers.shift) {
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
                                ControllerKind::PlayStation => "Cross · Skip Stage",
                                ControllerKind::Nintendo => "B · Skip Stage",
                                _ => "A · Skip Stage",
                            }
                        } else {
                            "Enter / Tab · Skip Stage"
                        }
                    }
                    r3_sim::SkippableStage::TeensieHighway { .. } | r3_sim::SkippableStage::BoatLevel { .. } => {
                        if self.using_gamepad {
                            match pad.kind {
                                ControllerKind::PlayStation => "Triangle · Skip Stage (Full Score)",
                                ControllerKind::Nintendo => "X · Skip Stage (Full Score)",
                                _ => "Y · Skip Stage (Full Score)",
                            }
                        } else {
                            "Enter / Tab · Skip Stage (Full Score)"
                        }
                    }
                };
                Some((false, prompt))
            } else if is_skippable {
                let skip_prompt = if self.using_gamepad {
                    match pad.kind {
                        ControllerKind::PlayStation => "Cross · Skip",
                        ControllerKind::Nintendo => "B · Skip",
                        _ => "A · Skip",
                    }
                } else {
                    "Enter / Tab · Skip"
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
            crate::hud::draw(&painter, screen, &hud, true, cinemascope, toast, skip_hint, now_fp.then_some(fp_zoom), &self.hud_textures, Some(vp), classic_arg);
            if !cinemascope && !scene.secret_finder_targets().is_empty() {
                crate::hud::draw_secret_finder_guides(
                    &painter,
                    screen,
                    scene.secret_finder_targets(),
                    position,
                    vp,
                    scene.elapsed(),
                );
            }
            if !self.stat_popups.is_empty() {
                crate::hud::draw_stat_popups(&painter, screen, &self.stat_popups, &hud, true, cinemascope, classic_hud_on);
                ui.ctx().request_repaint();
            }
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
                if ps { "Square" } else { "X" }
            } else {
                "Left Click"
            };
            let cancel_btn = if self.using_gamepad {
                if ps { "Circle" } else { "B" }
            } else {
                "Right Click"
            };
            let (tag, detail, active) = match rocket_state {
                r3_sim::ShockRocketState::Aiming => (
                    "SHOCK ROCKET",
                    if can_cancel {
                        format!("{btn} Fire  ·  {cancel_btn} Cancel  ·  Hold {btn} in flight to Boost")
                    } else {
                        format!("{btn} Fire  ·  Hold {btn} in flight to Boost")
                    },
                    false,
                ),
                r3_sim::ShockRocketState::Flying { boosting: false } => (
                    "ROCKET BOOST",
                    format!("Hold {btn} to fly faster"),
                    false,
                ),
                r3_sim::ShockRocketState::Flying { boosting: true } => (
                    "BOOSTING",
                    format!("Hold {btn}  ·  1.85× Rocket Speed"),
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
                        "End Credits · Cross Finish · Options Pause"
                    } else {
                        "End Credits · A Finish · Start Pause"
                    }
                } else if is_shock_rocket {
                    let can_cancel = scene.world().is_some_and(|w| w.can_cancel_shock_rocket_aim());
                    if ps {
                        if can_cancel {
                            "Shock Rocket · Stick steer · Square Fire · Circle Cancel · Options Pause"
                        } else {
                            "Shock Rocket · Stick steer · Square Fire / Hold Boost · Options Pause"
                        }
                    } else if can_cancel {
                        "Shock Rocket · Stick steer · X Fire · B Cancel · Start Pause"
                    } else {
                        "Shock Rocket · Stick steer · X Fire / Hold Boost · Start Pause"
                    }
                } else if let Some(rf_mode) = razorfly_mode {
                    match (rf_mode, ps) {
                        (r3_sim::RazorFlyMode::Turret, true) => "Armaguiddon Turret · Stick aim · Hold Cross / Square Shoot · Options Pause",
                        (r3_sim::RazorFlyMode::Turret, false) => "Armaguiddon Turret · Stick aim · Hold A / X Shoot · Start Pause",
                        (r3_sim::RazorFlyMode::Bombing, true) => "Armaguiddon Bomber · Stick fly · Hold/Release Square Drop Bomb · Options Pause",
                        (r3_sim::RazorFlyMode::Bombing, false) => "Armaguiddon Bomber · Stick fly · Hold/Release X Drop Bomb · Start Pause",
                        (_, true) => "Armaguiddon · Stick steer · Hold Cross Accelerate · Options Pause",
                        (_, false) => "Armaguiddon · Stick steer · Hold A Accelerate · Start Pause",
                    }
                } else if now_fp {
                    if ps {
                        "Look Mode · Stick look · R1/R2 Zoom in · L1/L2 Zoom out · Triangle/Circle Exit"
                    } else {
                        "Look Mode · Stick look · RB/RT Zoom in · LB/LT Zoom out · Y/B Exit"
                    }
                } else if ps {
                    "L-Stick Move/Sneak · R-Stick Camera · D-Pad ↑↓ Zoom · ← Free Cam · → Graphics · Cross Jump · Square Shoot · R1/R2 Lock · L1/L2 Roll · Circle Grimace · Triangle Look · Create Photo · Options Pause"
                } else {
                    "L-Stick Move/Sneak · R-Stick Camera · D-Pad ↑↓ Zoom · ← Free Cam · → Graphics · A Jump · X Shoot · RB/RT Lock · LB/LT Roll · B Grimace · Y Look · View Photo · Menu Pause"
                }
            } else if is_credits {
                "End Credits · Enter or Space to finish · Esc pause"
            } else if is_shock_rocket {
                if scene.world().is_some_and(|w| w.can_cancel_shock_rocket_aim()) {
                    "Shock Rocket · Mouse / WASD steer · LMB fire · RMB / C cancel · F1 graphics · Esc pause"
                } else {
                    "Shock Rocket · Mouse / WASD steer · LMB fire / hold boost · F1 graphics · Esc pause"
                }
            } else if let Some(rf_mode) = razorfly_mode {
                match rf_mode {
                    r3_sim::RazorFlyMode::Turret => {
                        "Armaguiddon Turret · Mouse / WASD aim · Hold Space / LMB shoot · F1 graphics · Esc pause"
                    }
                    r3_sim::RazorFlyMode::Bombing => {
                        "Armaguiddon Bomber · WASD fly · Hold/Release LMB drop bomb · F1 graphics · Esc pause"
                    }
                    _ => "Armaguiddon · Mouse / WASD steer · Hold Space accelerate · F1 graphics · Esc pause",
                }
            } else if now_fp {
                "First-person look · Mouse look · Scroll zoom · MClick exit · F1 graphics · Esc pause"
            } else {
                "WASD move · Alt sneak · Space jump · Click shoot · RMB strafe · C crouch · G grimace · MClick look · F1 graphics · F2 UI · F6 photo · F5/F9 quicksave · Esc pause"
            };
            let hint = painter.layout_no_wrap(hint.to_owned(), body(13.0), LILAC.gamma_multiply(0.85));
            let at = screen.left_bottom() + egui::vec2(pad_margin + 10.0, -pad_margin - 6.0 - hint.size().y);
            let rect = egui::Rect::from_min_size(at, hint.size()).expand2(egui::vec2(10.0, 5.0));
            painter.rect_filled(rect, 8.0, NIGHT.gamma_multiply(0.55));
            painter.galley(at, hint, MIST);
        }
        self.draw_graphics_toast(&painter, screen);
        self.draw_quicksave_toast(&painter, screen);
        (self.pending_action.take(), false)
    }

    /// Fullscreen Bink (`.bik`) video cutscene overlay: renders the decoded 4:3
    /// frame letterboxed on pure black, allows skipping with keyboard or gamepad
    /// after a brief grace window, and fires the queued level transition on EOF.
    fn video_cutscene_frame(&mut self, ui: &mut egui::Ui, pad: GamepadFrame, controller_name: Option<&str>) -> Option<ViewAction> {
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
                    if ps { "Cross / Options — Skip Cutscene" } else { "A / Start — Skip Cutscene" }
                } else {
                    "Enter / Space / Esc — Skip Cutscene"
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
                            ui.label(egui::RichText::new("Skip Teensie Highway?").font(display(34.0)).color(p.ink));
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!("You've wiped out {fails} times on this highway."))
                                    .font(semibold(16.0))
                                    .color(p.accent),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Skip ahead to the next stage with the full +{} bonus score, or keep trying?",
                                    group_digits(full_score.max(0) as usize)
                                ))
                                .font(body(14.0))
                                .color(p.ink_muted),
                            );
                            ui.add_space(18.0);

                            let btn_size = egui::vec2(card_inner_w, 42.0);
                            let options = [
                                (false, "Ask again later".to_owned(), p.ink, p.surface),
                                (
                                    true,
                                    format!("Yes — Skip Highway (+{} Full Score)", group_digits(full_score.max(0) as usize)),
                                    p.on_accent,
                                    p.accent,
                                ),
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

        if self.pause_settings_open {
            let changed = self.pause_settings_frame(ui, screen, settings, dlss_available, pad, controller_name);
            self.draw_graphics_toast(&painter, screen);
            return (self.pending_action.take(), changed);
        }
        if self.pause_cheats_open {
            self.pause_cheats_frame(ui, screen, pad);
            self.draw_graphics_toast(&painter, screen);
            return (self.pending_action.take(), false);
        }

        let stage_label = r3_sim::campaign::display_stage_label(&self.name);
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
                                                egui::RichText::new("STAGE STATS")
                                                    .font(semibold(11.5))
                                                    .color(p.ink_muted),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(stage_info.title)
                                                .font(semibold(16.0))
                                                .color(p.ink),
                                        );
                                        ui.label(
                                            egui::RichText::new(world_info.name)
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
                                            "No collectibles in this stage".to_owned()
                                        } else if all_done {
                                            format!("100% · All {total_sum} found ✓")
                                        } else {
                                            let rem = stage_counts.remaining_sum();
                                            format!("{found_sum} / {total_sum} collected · {rem} left")
                                        };
                                        ui.label(
                                            egui::RichText::new(summary_text)
                                                .font(body(11.5))
                                                .color(if all_done { p.emerald } else { p.ink_muted }),
                                        );
                                        ui.add_space(10.0);

                                        // Vertical stack of stage collection stat rows
                                        let stat_rows = [
                                            ("Teensie Cages", stage_counts.cages_found, stage_counts.cages_total, p.amber),
                                            ("Matuvus", stage_counts.matuvus_found, stage_counts.matuvus_total, p.mint),
                                            ("Tribelles", stage_counts.tribelles_found, stage_counts.tribelles_total, p.violet),
                                            ("Secrets", stage_counts.secrets_found, stage_counts.secrets_total, p.amber),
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
                                                                "None in stage".to_owned()
                                                            } else if row_done {
                                                                "Complete ✓".to_owned()
                                                            } else {
                                                                format!("{} remaining", total - found)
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
                                                    egui::RichText::new("World Total")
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
                                ui.label(egui::RichText::new("PAUSED").font(semibold(13.5)).color(p.ink_muted));
                            } else {
                                ui.label(egui::RichText::new("Paused").font(display(40.0)).color(p.ink));
                            }
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(&stage_label).font(semibold(16.0)).color(p.accent));
                            let meta = match self.session {
                                PlaySession::Campaign { slot, revisit_env } => {
                                    let tag = if revisit_env != 0 { " · Replay" } else { "" };
                                    format!(
                                        "Slot {}{tag} · Score {} · Cages {} · {}",
                                        slot + 1,
                                        group_digits(score.max(0) as usize),
                                        cages,
                                        crate::save::format_play_time(play_time)
                                    )
                                }
                                PlaySession::Sandbox => "Free Play · Campaign saves unaffected".to_owned(),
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
                                    PauseItem::Resume => ("Resume".to_owned(), p.on_accent, p.accent, 16.0),
                                    PauseItem::SkipCutscene => ("Skip Cutscene".to_owned(), p.ink, p.surface, 15.0),
                                    PauseItem::SkipStage(r3_sim::SkippableStage::IntroFlight) => {
                                        ("Skip Intro Flight".to_owned(), p.accent, p.surface, 15.0)
                                    }
                                    PauseItem::SkipStage(r3_sim::SkippableStage::TeensieHighway { full_score }) => (
                                        format!("Skip Teensie Highway (+{} Full Score)", group_digits(full_score.max(0) as usize)),
                                        p.accent,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::SkipStage(r3_sim::SkippableStage::BoatLevel { full_score }) => (
                                        format!("Skip Boat Level (+{} Full Score)", group_digits(full_score.max(0) as usize)),
                                        p.accent,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::Quicksave => {
                                        if quicksave_block.is_some() {
                                            ("Quicksave (F5 · Unavailable)".to_owned(), p.ink_muted.gamma_multiply(0.68), p.recessed, 14.5)
                                        } else {
                                            ("Quicksave (F5)".to_owned(), p.emerald, p.surface, 15.0)
                                        }
                                    }
                                    PauseItem::Quickload => (
                                        "Load Last Quicksave (F9)".to_owned(),
                                        p.cyan,
                                        p.surface,
                                        15.0,
                                    ),
                                    PauseItem::Save => {
                                        let slot = self.session.campaign_slot().unwrap_or(0);
                                        (format!("Save Progress (Slot {})", slot + 1), p.ink, p.surface, 15.0)
                                    }
                                    PauseItem::Settings => ("Settings".to_owned(), p.ink, p.surface, 15.0),
                                    PauseItem::Cheats => {
                                        if !self.are_cheats_unlocked() {
                                            ("Cheats (Beat Game to Unlock)".to_owned(), p.ink_muted.gamma_multiply(0.68), p.recessed, 14.5)
                                        } else {
                                            let active = self.cheats.active_count();
                                            if active > 0 {
                                                (format!("Cheats ({active} active)"), p.accent, p.surface, 15.0)
                                            } else {
                                                ("Cheats".to_owned(), p.ink, p.surface, 15.0)
                                            }
                                        }
                                    }
                                    PauseItem::PhotoMode => ("Photo Mode (F6)".to_owned(), p.ink, p.surface, 15.0),
                                    PauseItem::SkipCredits => ("Finish Credits".to_owned(), p.ink, p.surface, 15.0),
                                    PauseItem::Restart => ("Restart Stage".to_owned(), p.ink, p.surface, 15.0),
                                    PauseItem::FreeCam => ("Free Camera (P)".to_owned(), p.ink_muted, p.recessed, 15.0),
                                    PauseItem::QuitMenu => {
                                        let q = if self.session.campaign_slot().is_some() {
                                            "Save & Return to Menu"
                                        } else {
                                            "Return to Menu"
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
                self.attempt_quicksave();
            }
            Some(PauseItem::Quickload) => {
                if let Some(ql) = self.attempt_quickload() {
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
                    self.pause_note = Some(("Finish the campaign to unlock Cheats!".to_owned(), Instant::now()));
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
                                self.pause_note = Some((format!("Saved to Slot {}!", slot + 1), Instant::now()));
                            } else {
                                self.pause_note = Some(("Could not write save file.".to_owned(), Instant::now()));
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

        self.draw_graphics_toast(&painter, screen);
        self.draw_quicksave_toast(&painter, screen);
        (self.pending_action.take().or(action), false)
    }

    /// Embedded in-game Settings overlay opened from the Pause Menu (Display, Audio, Controls).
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
        const MENU_SIZES: [(&str, f32); 4] = [("Small", 0.85), ("Normal", 1.0), ("Large", 1.2), ("Larger", 1.4)];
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
                            ui.label(egui::RichText::new("Settings").font(display(34.0)).color(p.ink));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let back_lbl = if self.using_gamepad {
                                    match pad.kind {
                                        ControllerKind::PlayStation => "Back (Circle)",
                                        ControllerKind::Nintendo => "Back (A)",
                                        _ => "Back (B)",
                                    }
                                } else {
                                    "Back (Esc)"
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
                            for (i, label) in ["Display", "Graphics", "Audio", "Controls"].iter().enumerate() {
                                let sel = self.pause_settings_tab == i;
                                let text = egui::RichText::new(*label)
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
                                let row_w = (card_inner_w - 14.0).max(260.0);
                                ui.set_width(row_w);
                                match self.pause_settings_tab {
                                    0 => {
                                        let lang_note = format!("Subtitles, menus, and spoken voices ({}).", settings.language.label());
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
                                        pause_setting_row(ui, row_w, "Language", &lang_note, f, |ui| {
                                            segmented(ui, &mut settings.language, &langs);
                                        });

                                        let themes = [
                                            (ThemeMode::System.label(), ThemeMode::System),
                                            (ThemeMode::Light.label(), ThemeMode::Light),
                                            (ThemeMode::Dark.label(), ThemeMode::Dark),
                                        ];
                                        let f = nav.slot();
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = themes.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.theme, &vals, d);
                                        }
                                        let theme_note = match settings.display.theme {
                                            ThemeMode::System => {
                                                if is_dark() {
                                                    "Follows system theme (currently Dark)."
                                                } else {
                                                    "Follows system theme (currently Light)."
                                                }
                                            }
                                            ThemeMode::Light => "Light theme for menus and dialogs.",
                                            ThemeMode::Dark => "Dark theme for menus and dialogs.",
                                        };
                                        pause_setting_row(ui, row_w, "UI theme", theme_note, f, |ui| {
                                            segmented(ui, &mut settings.display.theme, &themes);
                                        });

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.fullscreen = !settings.display.fullscreen;
                                        }
                                        pause_setting_row(ui, row_w, "Fullscreen", "Borderless fullscreen at desktop resolution.", f, |ui| {
                                            toggle(ui, &mut settings.display.fullscreen);
                                        });

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.vsync = !settings.display.vsync;
                                        }
                                        pause_setting_row(ui, row_w, "Vertical sync", "Match display refresh rate to prevent tearing.", f, |ui| {
                                            toggle(ui, &mut settings.display.vsync);
                                        });

                                        let fps_en = !settings.display.vsync;
                                        let f = if fps_en { nav.slot() } else { SlotFocus::disabled() };
                                        let fps_opts = [
                                            ("Off", FpsCap::Off),
                                            ("60", FpsCap::Fps60),
                                            ("120", FpsCap::Fps120),
                                            ("144", FpsCap::Fps144),
                                            ("240", FpsCap::Fps240),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = fps_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.fps_cap, &vals, d);
                                        }
                                        ui.add_enabled_ui(fps_en, |ui| {
                                            pause_setting_row(ui, row_w, "FPS limit", "Frame-rate cap when VSync is off (menus cap at 120).", f, |ui| {
                                                segmented(ui, &mut settings.display.fps_cap, &fps_opts);
                                            });
                                        });

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.display.fov_deg, d * 5.0, 50.0, 105.0);
                                        }
                                        pause_setting_row(ui, row_w, "Field of view", "Gameplay vertical camera FOV (default 65°).", f, |ui| {
                                            ui.add(egui::Slider::new(&mut settings.display.fov_deg, 50.0..=105.0).show_value(false));
                                            ui.add_space(6.0);
                                            ui.label(
                                                egui::RichText::new(format!("{:>3}°", settings.display.fov_deg.round() as i32))
                                                    .font(semibold(13.0))
                                                    .color(if f.highlight { p.accent } else { p.ink_muted }),
                                            );
                                        });

                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.display.show_fps = !settings.display.show_fps;
                                        }
                                        pause_setting_row(ui, row_w, "Framerate counter", "Show FPS and frame time in the top-right (F3).", f, |ui| {
                                            toggle(ui, &mut settings.display.show_fps);
                                        });

                                        let f = nav.slot();
                                        let mut size = MENU_SIZES
                                            .iter()
                                            .map(|(_, v)| *v)
                                            .min_by(|a, b| (a - settings.display.ui_scale).abs().total_cmp(&(b - settings.display.ui_scale).abs()))
                                            .unwrap_or(1.0);
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = MENU_SIZES.map(|(_, v)| v);
                                            if cycle_option(&mut size, &vals, d) {
                                                settings.display.ui_scale = size;
                                            }
                                        }
                                        pause_setting_row(ui, row_w, "Interface scale", "Overall size of menus and text.", f, |ui| {
                                            if segmented(ui, &mut size, &MENU_SIZES).changed() {
                                                settings.display.ui_scale = size;
                                            }
                                        });
                                    }
                                    1 => {
                                        let f = nav.slot();
                                        let mut classic_flipped = false;
                                        if f.toggled() {
                                            settings.display.classic_graphics = !settings.display.classic_graphics;
                                            classic_flipped = true;
                                        }
                                        pause_setting_row(ui, row_w, "Classic 2003 graphics", "Authentic 2003 visuals (F1 / D-Pad → anytime).", f, |ui| {
                                            if toggle(ui, &mut settings.display.classic_graphics).changed() {
                                                classic_flipped = true;
                                            }
                                        });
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
                                            ("Auto", crate::settings::HudStyle::Auto),
                                            ("Modern", crate::settings::HudStyle::Modern),
                                            ("Classic", crate::settings::HudStyle::Classic),
                                        ];
                                        if let Some(d) = f.cycle_delta() {
                                            let vals = hud_opts.map(|(_, v)| v);
                                            cycle_option(&mut settings.display.hud_style, &vals, d);
                                        }
                                        pause_setting_row(
                                            ui,
                                            row_w,
                                            "HUD style",
                                            "Classic 2003 or Remastered UI (toggle anytime with F2).",
                                            f,
                                            |ui| {
                                                segmented(ui, &mut settings.display.hud_style, &hud_opts);
                                            },
                                        );

                                        let dlss_note = if dlss_available {
                                            "AI upscaling & DLAA anti-aliasing (Off = 4× MSAA)."
                                        } else {
                                            "Not supported on this GPU (using native 4× MSAA)."
                                        };
                                        let dlss_en = dlss_available && !settings.display.classic_graphics;
                                        let f = if dlss_en { nav.slot() } else { SlotFocus::disabled() };
                                        let dlss_opts = [
                                            ("Off", DlssMode::Off),
                                            ("DLAA", DlssMode::Dlaa),
                                            ("Quality", DlssMode::Quality),
                                            ("Bal", DlssMode::Balanced),
                                            ("Perf", DlssMode::Performance),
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
                                                "Render scale",
                                                "Internal 3D resolution when DLSS is off (lower boosts FPS).",
                                                &mut settings.display.render_scale,
                                                0.50..=1.00,
                                                f,
                                            );
                                        });

                                        let modern_en = !settings.display.classic_graphics;
                                        ui.add_enabled_ui(modern_en, |ui| {
                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            let q_opts = [
                                                ("Low", GraphicsQuality::Low),
                                                ("Med", GraphicsQuality::Medium),
                                                ("High", GraphicsQuality::High),
                                                ("Ultra", GraphicsQuality::Ultra),
                                            ];
                                            let mut q = settings.display.quality;
                                            if let Some(d) = f.cycle_delta() {
                                                let vals = q_opts.map(|(_, v)| v);
                                                if cycle_option(&mut q, &vals, d) {
                                                    q.apply_to(&mut settings.display);
                                                }
                                            }
                                            pause_setting_row(ui, row_w, "Graphics quality", "Scales AO, reflections, god rays, foliage & shadows.", f, |ui| {
                                                if segmented(ui, &mut q, &q_opts).changed() {
                                                    q.apply_to(&mut settings.display);
                                                }
                                            });

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.modern_materials = !settings.display.modern_materials;
                                            }
                                            pause_setting_row(ui, row_w, "Remastered materials", "Refractive water, swaying foliage, cloth, parallax & PBR.", f, |ui| {
                                                toggle(ui, &mut settings.display.modern_materials);
                                            });

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.updated_models = !settings.display.updated_models;
                                            }
                                            pause_setting_row(ui, row_w, "Updated models", "Redesigned 3D props, powerups, gems & custom .obj overrides.", f, |ui| {
                                                toggle(ui, &mut settings.display.updated_models);
                                            });

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.character_shadows = !settings.display.character_shadows;
                                            }
                                            pause_setting_row(ui, row_w, "Character shadows", "Soft dynamic shadows cast by characters.", f, |ui| {
                                                toggle(ui, &mut settings.display.character_shadows);
                                            });

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.dynamic_lights = !settings.display.dynamic_lights;
                                            }
                                            pause_setting_row(ui, row_w, "Dynamic level lighting", "Real-time per-pixel lighting from level lights.", f, |ui| {
                                                toggle(ui, &mut settings.display.dynamic_lights);
                                            });

                                            if settings.display.dynamic_lights {
                                                let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                                let ls_opts = [("Off", LightShadows::Off), ("Few", LightShadows::Few), ("Many", LightShadows::Many)];
                                                if let Some(d) = f.cycle_delta() {
                                                    let vals = ls_opts.map(|(_, v)| v);
                                                    cycle_option(&mut settings.display.light_shadows, &vals, d);
                                                }
                                                pause_setting_row(ui, row_w, "Light shadows", "Nearby dynamic lights casting shadows.", f, |ui| {
                                                    segmented(ui, &mut settings.display.light_shadows, &ls_opts);
                                                });
                                            }

                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.ambient_ripples = !settings.display.ambient_ripples;
                                            }
                                            pause_setting_row(ui, row_w, "Water ripples", "Gentle ambient ripples on modern water surfaces.", f, |ui| {
                                                toggle(ui, &mut settings.display.ambient_ripples);
                                            });

                                            ui.add_space(8.0);
                                            ui.separator();
                                            ui.add_space(4.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("RAY TRACING")
                                                        .font(semibold(11.0))
                                                        .color(p.ink),
                                                );
                                                ui.label(
                                                    egui::RichText::new("EXPERIMENTAL")
                                                        .font(semibold(10.0))
                                                        .color(p.accent),
                                                );
                                            });
                                            let f = if modern_en { nav.slot() } else { SlotFocus::disabled() };
                                            if f.toggled() {
                                                settings.display.rt_gi = !settings.display.rt_gi;
                                            }
                                            pause_setting_row(
                                                ui,
                                                row_w,
                                                "RT Global Illumination",
                                                "Replaces baked ambient with real-time ray-traced multi-bounce lighting (F4).",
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
                                                "RT Shadows",
                                                "Real-time ray-traced soft sun & local torch shadows.",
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
                                                "RT Reflections",
                                                "Hybrid screen-space + world-space ray-traced reflections at all angles.",
                                                f,
                                                |ui| {
                                                    toggle(ui, &mut settings.display.rt_reflections);
                                                },
                                            );
                                        });
                                    }
                                    2 => {
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.audio.muted = !settings.audio.muted;
                                        }
                                        pause_setting_row(ui, row_w, "Mute all", "Silence music, voices and sound effects.", f, |ui| {
                                            toggle(ui, &mut settings.audio.muted);
                                        });
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.master, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(ui, row_w, "Master volume", "Overall loudness.", &mut settings.audio.master, f);

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.music, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(ui, row_w, "Music & ambiance", "Background music and environment.", &mut settings.audio.music, f);

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.sfx, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(ui, row_w, "Sound effects", "Footsteps, punches, jumps and impacts.", &mut settings.audio.sfx, f);

                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.audio.voice, d * 0.05, 0.0, 1.0);
                                        }
                                        pause_slider_row(ui, row_w, "Voices", "Character dialogue and Murfy's tips.", &mut settings.audio.voice, f);
                                    }
                                    _ => {
                                        let detected_kind = controller_name
                                            .map(ControllerKind::from_name)
                                            .filter(|&k| k != ControllerKind::Generic)
                                            .unwrap_or(pad.kind);
                                        if controller_name.is_some() {
                                            let layout = match detected_kind {
                                                ControllerKind::PlayStation => "Controller connected · PlayStation prompts",
                                                ControllerKind::Xbox => "Controller connected · Xbox prompts",
                                                ControllerKind::Nintendo => "Controller connected · Nintendo prompts",
                                                ControllerKind::Generic => "Controller connected",
                                            };
                                            status_pill(ui, layout, p.emerald);
                                        } else {
                                            status_pill(ui, "No controller detected — plug in via USB or Bluetooth", p.ink_muted);
                                        }
                                        ui.add_space(8.0);
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.mouse.sensitivity, d * 0.10, 0.2, 3.0);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            "Mouse sensitivity",
                                            "Orbit camera, Look Mode, and Shock Rocket mouse speed.",
                                            &mut settings.mouse.sensitivity,
                                            0.2..=3.0,
                                            f,
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.mouse.invert_y = !settings.mouse.invert_y;
                                        }
                                        pause_setting_row(ui, row_w, "Invert mouse Y", "Invert vertical mouse look and Shock Rocket pitch.", f, |ui| {
                                            toggle(ui, &mut settings.mouse.invert_y);
                                        });
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.mouse.invert_x = !settings.mouse.invert_x;
                                        }
                                        pause_setting_row(ui, row_w, "Invert mouse X", "Invert horizontal mouse camera orbit.", f, |ui| {
                                            toggle(ui, &mut settings.mouse.invert_x);
                                        });
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.controller.camera_sensitivity, d * 0.10, 0.4, 2.2);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            "Controller look speed",
                                            "Right Stick orbit, Look Mode & Shock Rocket steering.",
                                            &mut settings.controller.camera_sensitivity,
                                            0.4..=2.2,
                                            f,
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.controller.invert_y = !settings.controller.invert_y;
                                        }
                                        pause_setting_row(ui, row_w, "Invert controller Y", "Invert vertical Right Stick pitch.", f, |ui| {
                                            toggle(ui, &mut settings.controller.invert_y);
                                        });
                                        let f = nav.slot();
                                        if let Some(d) = f.slider_delta() {
                                            step_f32(&mut settings.controller.deadzone, d * 0.02, 0.05, 0.35);
                                        }
                                        pause_range_slider_row(
                                            ui,
                                            row_w,
                                            "Stick deadzone",
                                            "Radial deadzone for Left & Right Sticks.",
                                            &mut settings.controller.deadzone,
                                            0.05..=0.35,
                                            f,
                                        );
                                        let f = nav.slot();
                                        if f.toggled() {
                                            settings.controller.rumble = !settings.controller.rumble;
                                        }
                                        pause_setting_row(ui, row_w, "Controller rumble", "Tactile vibration on hits, punches, landings & boosts.", f, |ui| {
                                            toggle(ui, &mut settings.controller.rumble);
                                        });
                                        if settings.controller.rumble {
                                            let f = nav.slot();
                                            if let Some(d) = f.slider_delta() {
                                                step_f32(&mut settings.controller.rumble_strength, d * 0.05, 0.0, 1.0);
                                            }
                                            pause_slider_row(
                                                ui,
                                                row_w,
                                                "Rumble strength",
                                                "Overall force-feedback motor intensity.",
                                                &mut settings.controller.rumble_strength,
                                                f,
                                            );
                                        }
                                        ui.add_space(10.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(egui::RichText::new("Keyboard Bindings").font(semibold(15.5)).color(p.ink));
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
                                                "Press a key… (Esc cancel)".to_owned()
                                            } else {
                                                format!("{}{}", act.get(&settings.keybinds).label(), act.mouse_note())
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
                                                    ui.label(egui::RichText::new(act.label()).font(body(13.5)).color(if f.highlight { p.accent } else { p.ink }));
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
                                        let binds: [(&str, &str, &str); 8] = if ps {
                                            [
                                                ("Skip Cutscene", "Cross", "Enter / Tab"),
                                                ("Camera Distance", "D-Pad ↑ / ↓", "Scroll Wheel"),
                                                ("Free Camera", "D-Pad ←", "P"),
                                                ("Classic / Remastered", "D-Pad →", "F1"),
                                                ("Classic / Modern UI", "—", "F2"),
                                                ("Photo Mode", "Create / Select", "F6"),
                                                ("Pause Menu", "Options / Start", "Esc"),
                                                ("Camera Recenter", "R3", "Auto-drift"),
                                            ]
                                        } else {
                                            [
                                                ("Skip Cutscene", "A / Cross", "Enter / Tab"),
                                                ("Camera Distance", "D-Pad ↑ / ↓", "Scroll Wheel"),
                                                ("Free Camera", "D-Pad ←", "P"),
                                                ("Classic / Remastered", "D-Pad →", "F1"),
                                                ("Classic / Modern UI", "—", "F2"),
                                                ("Photo Mode", "View / Select", "F6"),
                                                ("Pause Menu", "Menu / Start", "Esc"),
                                                ("Camera Recenter", "R3", "Auto-drift"),
                                            ]
                                        };
                                        for (label, pad_bind, kb_bind) in binds {
                                            pause_control_row(ui, row_w, label, pad_bind, kb_bind);
                                        }
                                    }
                                }
                            });
                        ui.add_space(8.0);
                        let hint = if pad.connected {
                            match pad.kind {
                                ControllerKind::PlayStation => "L1/R1 Tab · D-Pad ↑↓ Row · ←→ Adjust · Cross Toggle · Circle Back",
                                ControllerKind::Nintendo => "L/R Tab · D-Pad ↑↓ Row · ←→ Adjust · B Toggle · A Back",
                                _ => "LB/RB Tab · D-Pad ↑↓ Row · ←→ Adjust · A Toggle · B Back",
                            }
                        } else {
                            "↑↓ Select · ←→ Adjust · Enter Toggle · Esc Back"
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
    fn pause_cheats_frame(&mut self, ui: &mut egui::Ui, screen: egui::Rect, pad: GamepadFrame) {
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
                            ui.label(egui::RichText::new("Cheats").font(display(34.0)).color(p.ink));
                            let active = cheats.active_count();
                            if active > 0 {
                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(p.surface)
                                    .corner_radius(8.0)
                                    .inner_margin(egui::Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.label(egui::RichText::new(format!("{active} Active")).font(semibold(13.0)).color(p.accent));
                                    });
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new("Back (Esc)").font(semibold(14.0)).color(p.ink))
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
                                            egui::Button::new(egui::RichText::new("Disable All").font(semibold(13.5)).color(p.berry))
                                                .fill(p.recessed)
                                                .stroke(egui::Stroke::new(1.0, p.border))
                                                .corner_radius(8.0)
                                                .min_size(egui::vec2(96.0, 32.0)),
                                        )
                                        .clicked()
                                    {
                                        cheats = r3_sim::Cheats::default();
                                        self.cheat_note = Some(("All cheats disabled.".to_owned(), Instant::now()));
                                    }
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(
                                    "Toggles persist across stages; suits still reset on collecting a new one, death, or new level.",
                                )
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
                                let row_w = (card_inner_w - 14.0).max(260.0);
                                ui.set_width(row_w);
                                let rows: [(&str, &str, &mut bool); TOGGLE_COUNT] = [
                                    (
                                        "God Mode",
                                        "Invincible to enemy damage, hazards, and HP loss.",
                                        &mut cheats.god_mode,
                                    ),
                                    (
                                        "One-Hit Kill",
                                        "Any attack defeats enemies, bosses, and cages in one hit.",
                                        &mut cheats.one_hit_kill,
                                    ),
                                    (
                                        "Infinite Suit Time",
                                        "Current powerup suit never times out (until swapped, death, or new level).",
                                        &mut cheats.infinite_suit_time,
                                    ),
                                    (
                                        "Super Jump",
                                        "Boosts Rayman's vertical jump impulse by ~1.65x.",
                                        &mut cheats.super_jump,
                                    ),
                                    (
                                        "Infinite Helicopter",
                                        "Hold Jump while gliding to hover and fly upward indefinitely.",
                                        &mut cheats.infinite_helicopter,
                                    ),
                                    (
                                        "Super Speed",
                                        "Increases running and air movement speed by ~1.55x.",
                                        &mut cheats.super_speed,
                                    ),
                                    (
                                        "Always Max Charge Fist",
                                        "Every punch fires at full golden max charge immediately.",
                                        &mut cheats.instant_charge_fist,
                                    ),
                                    (
                                        "Infinite Combo Timer",
                                        "Active combo gauge never runs out while chaining points.",
                                        &mut cheats.infinite_combo,
                                    ),
                                    (
                                        "Secret Finder",
                                        "Renders glowing outlines around uncollected Matuvus, Tribelles, Teensie Cages, and secrets.",
                                        &mut cheats.secret_finder,
                                    ),
                                ];
                                for (idx, (label, note, val)) in rows.into_iter().enumerate() {
                                    let focused = self.using_gamepad && self.pause_cheats_focus == idx;
                                    if pause_cheat_toggle_row(ui, row_w, label, note, val, focused) {
                                        self.pause_cheats_focus = idx;
                                    }
                                }

                                ui.add_space(10.0);
                                let suit_focused = self.using_gamepad && self.pause_cheats_focus == 9;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Equip Laser-Washing Powder Suit")
                                            .font(semibold(15.0))
                                            .color(if suit_focused { p.accent } else { p.ink }),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Instantly equips a suit on Rayman")
                                            .font(body(12.5))
                                            .color(p.ink_muted),
                                    );
                                });
                                ui.add_space(6.0);
                                let suits: [(&str, Option<u8>); 6] = [
                                    ("Heavy Metal", Some(4)),
                                    ("Throttle", Some(1)),
                                    ("LockJaw", Some(2)),
                                    ("Shock Rocket", Some(3)),
                                    ("Vortex", Some(0)),
                                    ("Clear", None),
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
                                ui.label(egui::RichText::new("Instant Actions").font(semibold(15.0)).color(p.ink));
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    let actions: [(usize, String, bool); 3] = [
                                        (10, "Full & Max Health".to_owned(), false),
                                        (
                                            11,
                                            if grimace_unlocked {
                                                "Grimace Unlocked".to_owned()
                                            } else {
                                                "Unlock Grimace".to_owned()
                                            },
                                            grimace_unlocked,
                                        ),
                                        (12, "+10,000 Score".to_owned(), false),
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
            let msg = match suit_choice {
                Some(4) => "Equipped Heavy Metal Fist!",
                Some(1) => "Equipped Throttle Copter!",
                Some(2) => "Equipped LockJaw!",
                Some(3) => "Equipped Shock Rocket!",
                Some(0) => "Equipped Vortex!",
                _ => "Cleared active suit.",
            };
            self.cheat_note = Some((msg.to_owned(), Instant::now()));
        }
        if do_max_hp {
            self.ach_events.cheats_used = true;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.refill_and_max_health();
                }
            }
            self.cheat_note = Some(("Health restored and maximized!".to_owned(), Instant::now()));
        }
        if do_grimace {
            self.ach_events.cheats_used = true;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.unlock_grimace();
                }
            }
            self.cheat_note = Some(("Grimace unlocked!".to_owned(), Instant::now()));
        }
        if do_score {
            self.ach_events.cheats_used = true;
            if let State::Ready(scene) = &mut self.state {
                if let Some(world) = scene.world_mut() {
                    world.add_cheat_score(10_000);
                }
            }
            self.cheat_note = Some(("Added +10,000 bonus score!".to_owned(), Instant::now()));
        }
        if go_back {
            self.pause_cheats_open = false;
        }
    }

    /// A frame of interactive Photo Mode (`F2` / `Select`): free-fly camera, frozen sim,
    /// live FOV / Bokeh DoF / Sun Angle / Classic graphics controls, `H` hide HUD, `F12` save PNG.
    fn photo_frame(
        &mut self,
        ui: &mut egui::Ui,
        dt: f32,
        response: egui::Response,
        display: &mut Display,
        pad: GamepadFrame,
        cam_sens: f32,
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
        egui::Window::new("Photo Mode")
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-pad_px, pad_px))
            .resizable(false)
            .collapsible(false)
            .default_width(275.0)
            .frame(frame)
            .show(&ctx, |ui| {
                ui.checkbox(&mut self.photo.frozen, "Freeze simulation (Space)");
                if ui.checkbox(&mut display.classic_graphics, "Classic 2003 graphics (F1)").changed() {
                    self.graphics_toast = Some((display.classic_graphics, Instant::now()));
                    display_changed = true;
                    log::info!(
                        "{}: graphics toggled via Photo Mode to {}",
                        self.name,
                        if display.classic_graphics { "Classic (2003)" } else { "Remastered" }
                    );
                }
                ui.add(egui::Slider::new(&mut self.photo.fov_deg, 25.0..=100.0).text("FOV (°)"));
                ui.separator();
                ui.checkbox(&mut self.photo.dof_enabled, "Bokeh Depth of Field");
                if self.photo.dof_enabled {
                    ui.add(
                        egui::Slider::new(&mut self.photo.dof_focus, 0.0..=55.0)
                            .text("Focus (0=Auto)"),
                    );
                    ui.add(egui::Slider::new(&mut self.photo.dof_aperture, 0.0..=1.6).text("Aperture"));
                }
                ui.separator();
                ui.checkbox(&mut self.photo.sun_override, "Custom Sun Angle");
                if self.photo.sun_override {
                    ui.add(egui::Slider::new(&mut self.photo.sun_azimuth_deg, 0.0..=360.0).text("Azimuth °"));
                    ui.add(egui::Slider::new(&mut self.photo.sun_elevation_deg, 10.0..=85.0).text("Elevation °"));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Save PNG (F12)").clicked() {
                        capture_now = true;
                    }
                    if ui.button("Hide UI (H)").clicked() {
                        self.photo.hide_hud = true;
                    }
                    if ui.button("Exit (F6)").clicked() {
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

        self.draw_graphics_toast(&painter, screen);
        self.draw_quicksave_toast(&painter, screen);
        let hint_text = if self.using_gamepad {
            if pad.kind == ControllerKind::PlayStation {
                "Photo Mode · L-Stick move · R-Stick look · Cross freeze · Square hide UI · Triangle save PNG · Circle exit"
            } else {
                "Photo Mode · L-Stick move · R-Stick look · A freeze · X hide UI · Y save PNG · B exit"
            }
        } else {
            "Photo Mode · Drag look · WASD/E/Q move · Space freeze · F1 graphics · H hide UI · F12/Enter save PNG · F6/Esc exit"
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
    let index = texture_index(archives);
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
    let modern = ModernMaterials::load(&assets.rework.materials_file());
    let mesh_rework = crate::rework_mesh::MeshReworkIndex::scan(&assets.rework.meshes_dir());
    if name.eq_ignore_ascii_case(crate::render::dev_playground::DEV_PLAYGROUND_LEVEL) {
        let (data, camera) = crate::render::dev_playground::build_dev_playground(dir, &modern, &mesh_rework, &mut resolve)?;
        return Ok((data, HashMap::new(), camera, None));
    }
    let level = Level::load(dir, name).map_err(|e| e.to_string())?;
    let geo = StaticGeometry::read(&level).map_err(|e| e.to_string())?;
    if !mesh_rework.is_empty() {
        log::info!("{}: loaded {} reworked mesh override(s) from {}", level.name, mesh_rework.len(), assets.rework.meshes_dir().display());
    }
    let mut data = LevelSceneData::build_with_rework(&level, &geo, &modern, &mesh_rework, &mut resolve);
    // Free raw CPA static geometry before reading characters & AI scripts to lower peak load RAM.
    drop(geo);
    let characters = Characters::read(&level).map_err(|e| e.to_string())?;
    // the scripts that drive the characters; without them the characters just play their animations
    data.world = match Ai::read(&level) {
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
    let sectors = Sector::read_all(&level.memory, &level.scene).map_err(|e| e.to_string())?;
    data.environment = Environment::new(&sectors);
    data.characters.set_lighting(Lighting::new(&sectors));
    data.lights = LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);
    // Pre-build packed GPU vertices, 2D water tris, and RT-GI surfels right here on the
    // background loader thread so main-thread `LevelScene::upload` has near-zero CPU stall.
    data.prepare_for_upload();
    let camera = start_camera(&level, &data);
    let sound = match (SoundBank::load_for_level(dir, name), AudioArchives::open(dir)) {
        (Ok(bank), Ok(archives)) => Some((bank, archives)),
        (Err(e), _) | (_, Err(e)) => {
            log::warn!("{}: audio unavailable ({e})", level.name);
            None
        }
    };
    Ok((data, hud_images, camera, sound))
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

/// Behind and above where Rayman starts, or overlooking the level.
fn start_camera(level: &Level, data: &LevelSceneData) -> FlyCamera {
    let is_rayman = |at| level.scene.nodes.iter().any(|n| n.at == at && n.title().eq_ignore_ascii_case("rayman"));
    if let Some((_, t)) = level.header.fix_character_placements.iter().find(|(at, _)| is_rayman(*at)) {
        let pos = Vec3::from(t.position());
        // characters face along their -Y axis
        let facing = -Vec3::new(t.columns[1][0], t.columns[1][1], 0.0).normalize_or(Vec3::X);
        let eye = pos - facing * 3.0 + Vec3::Z * 2.0;
        return FlyCamera::looking_at(eye, pos + facing * 12.0 + Vec3::Z * 1.0);
    }
    match data.bounds {
        Some((lo, hi)) => {
            let center = (lo + hi) * 0.5;
            let size = (hi - lo).max_element();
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
) -> bool {
    let p = current();
    let row_h = 43.0;
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(row_w, row_h));
    if focused {
        ui.painter().rect_filled(row.shrink2(egui::vec2(0.0, 2.0)), 6.0, p.surface_hi.gamma_multiply(0.55));
    }
    ui.painter().line_segment(
        [egui::pos2(row.min.x, row.max.y), egui::pos2(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, p.divider),
    );
    let split = row.max.x - 110.0;
    let text = egui::Rect::from_min_max(row.min + egui::vec2(6.0, 0.0), egui::pos2(split - 10.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        ui.add_space(3.0);
        ui.label(
            egui::RichText::new(label)
                .font(semibold(14.5))
                .color(if *value || focused { p.accent } else { p.ink }),
        );
        ui.label(egui::RichText::new(note).font(body(11.5)).color(p.ink_muted));
    });
    let ctrl = egui::Rect::from_min_max(egui::pos2(split, row.min.y), row.max - egui::vec2(4.0, 0.0));
    let mut hovered = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(ctrl).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        let on_btn = egui::Button::new(
            egui::RichText::new(if *value { "ON" } else { "OFF" })
                .font(semibold(13.0))
                .color(if *value { p.on_accent } else { p.ink_muted }),
        )
        .fill(if *value { p.accent } else { p.recessed })
        .stroke(egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { p.ink } else { p.border }))
        .corner_radius(7.0)
        .min_size(egui::vec2(74.0, 28.0));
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
    let p = current();
    let row_h = 54.0;
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(row_w, row_h));
    focus.paint_row_bg(ui, row);
    let split = row.min.x + row.width() * 0.46;
    ui.painter().line_segment(
        [egui::pos2(row.min.x, row.max.y), egui::pos2(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, p.divider),
    );
    let text = egui::Rect::from_min_max(row.min + egui::vec2(10.0, 0.0), egui::pos2(split - 14.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(label).font(semibold(15.0)).color(if focus.highlight { p.accent } else { p.ink }));
        ui.label(egui::RichText::new(note).font(body(12.5)).color(p.ink_muted));
    });
    let ctrl = egui::Rect::from_min_max(egui::pos2(split, row.min.y), row.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(ctrl).layout(egui::Layout::left_to_right(egui::Align::Center)), control);
    ui.advance_cursor_after_rect(row);
    ui.add_space(6.0);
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
    let row_h = 34.0;
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(row_w, row_h));
    ui.painter().line_segment(
        [egui::pos2(row.min.x, row.max.y), egui::pos2(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, p.divider.gamma_multiply(0.85)),
    );
    let col1 = row.min.x + row.width() * 0.42;
    let col2 = row.min.x + row.width() * 0.72;
    let left = egui::Rect::from_min_max(row.min, egui::pos2(col1 - 8.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.label(egui::RichText::new(label).font(body(13.5)).color(p.ink));
    });
    let mid = egui::Rect::from_min_max(egui::pos2(col1, row.min.y), egui::pos2(col2 - 8.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(mid).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        if pad_binding == "—" {
            ui.label(egui::RichText::new("—").font(body(13.0)).color(p.ink_muted.gamma_multiply(0.55)));
        } else {
            egui::Frame::NONE
                .fill(p.surface)
                .stroke(if p.dark { egui::Stroke::NONE } else { egui::Stroke::new(1.0, p.border) })
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(pad_binding).font(semibold(12.5)).color(p.accent));
                });
        }
    });
    let right = egui::Rect::from_min_max(egui::pos2(col2, row.min.y), row.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        egui::Frame::NONE
            .fill(if p.dark { p.recessed } else { p.card })
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(kb_binding).font(semibold(12.5)).color(p.ink_muted));
            });
    });
    ui.advance_cursor_after_rect(row);
    ui.add_space(2.0);
}
