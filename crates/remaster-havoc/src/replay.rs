//! Layer 4 QC pipeline: deterministic gameplay input recorder & headless replayer (`.r3rec`).
//!
//! Live gameplay can be recorded either from launch (`--record clip.r3rec`) or toggled
//! anytime mid-level, optionally capturing an exact [`r3_sim::World::capture_quicksave_bytes`]
//! snapshot so a 10–30 second clip starts right before a boss fight, secret, cage, or exit.
//!
//! [`run_replay_clip`] and [`run_replay_path`] replay `.r3rec` clips headlessly against
//! pure `r3-sim` (no GPU, textures, or audio) at hundreds of times real-time speed,
//! asserting triggers, collectibles, boss damage, level transitions, and physics stability.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Current `.r3rec` schema version.
pub const REPLAY_FORMAT_VERSION: u32 = 1;

/// Default fixed simulation tick step (60 Hz), matching `LevelScene::simulate`.
pub const DEFAULT_FIXED_DT: f32 = 1.0 / 60.0;

/// Maximum fixed simulation substeps executed for a single recorded render frame,
/// matching `render::level::MAX_SIM_STEPS`.
const MAX_SIM_STEPS_PER_FRAME: usize = 6;

/// Depth below the lowest placed level actor & clip start Z treated as a void fall.
const VOID_FALL_MARGIN: f32 = 80.0;

/// Absolute Z below which the player is unconditionally considered in the void.
const VOID_FALL_HARD_Z: f32 = -5000.0;

fn default_fixed_dt() -> f32 {
    DEFAULT_FIXED_DT
}

fn default_true() -> bool {
    true
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_default_dt(dt: &f32) -> bool {
    (*dt - DEFAULT_FIXED_DT).abs() < 1e-6
}

fn is_zero_vec2(v: &[f32; 2]) -> bool {
    v[0] == 0.0 && v[1] == 0.0
}

fn is_zero_vec3(v: &[f32; 3]) -> bool {
    v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sanitize_stem(s: &str) -> String {
    let clean: String = s
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "level".to_owned()
    } else {
        clean
    }
}

fn suit_label(kind: u8) -> &'static str {
    match kind {
        0 => "Vortex",
        1 => "Throttle Copter",
        2 => "LockJaw",
        3 => "Shock Rocket",
        4 => "Heavy Metal Fist",
        _ => "Unknown Suit",
    }
}

/// Complete serialized `.r3rec` gameplay clip (JSON, versioned `format: 1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayClip {
    pub format: u32,
    pub name: String,
    pub level: String,
    pub game_version: String,
    pub recorded_unix: u64,
    #[serde(default = "default_fixed_dt")]
    pub fixed_dt: f32,
    #[serde(default)]
    pub start_pos: [f32; 3],
    /// Initial orbit camera `[yaw, pitch, distance]`.
    #[serde(default)]
    pub start_orbit: [f32; 3],
    /// Optional base64-encoded `World::capture_quicksave_bytes()` snapshot so a clip
    /// started mid-level restores that exact simulation state before frame 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_quicksave_b64: Option<String>,
    /// Whether any gameplay cheats were active during capture (default `false`).
    #[serde(default)]
    pub cheats_active: bool,
    #[serde(default)]
    pub frames: Vec<ReplayFrame>,
    #[serde(default)]
    pub recorded: ReplayMilestones,
    #[serde(default)]
    pub assertions: ReplayAssertions,
}

/// All play-loop inputs and camera/vehicle steering actions fed into `r3_sim::World` on one tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayFrame {
    /// Exact frame delta in seconds (defaults to `1.0 / 60.0` when omitted in JSON).
    #[serde(default = "default_fixed_dt", skip_serializing_if = "is_default_dt")]
    pub dt: f32,
    #[serde(default, skip_serializing_if = "is_zero_vec2")]
    pub stick: [f32; 2],
    #[serde(default, skip_serializing_if = "is_zero_vec3")]
    pub world_stick: [f32; 3],
    /// Sorted DirectInput scan codes from `r3_sim::Input::keys`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<u16>,
    /// Sorted CPA pad button indices from `r3_sim::Input::pad_buttons`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pad_buttons: Vec<u16>,
    /// Sorted mouse button indices from `r3_sim::Input::mouse_buttons`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mouse_buttons: Vec<u16>,
    #[serde(default, skip_serializing_if = "is_zero_vec3")]
    pub cam_pos: [f32; 3],
    #[serde(default, skip_serializing_if = "is_zero_vec3")]
    pub cam_fwd: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_person_zoom: Option<f32>,
    /// Exact `(rocket_dx, rocket_dy)` passed to `World::steer_shock_rocket`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rocket_steer: Option<[f32; 2]>,
    /// Exact `(rf_dx, rf_dy)` passed to `World::steer_razorfly`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub razorfly_steer: Option<[f32; 2]>,
    /// Horizontal camera forward passed to `World::orient_player_to` when strafing without lock-on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orient_fwd: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub cancel_rocket_aim: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub skip_stage: bool,
}

impl Default for ReplayFrame {
    fn default() -> Self {
        Self {
            dt: DEFAULT_FIXED_DT,
            stick: [0.0, 0.0],
            world_stick: [0.0, 0.0, 0.0],
            keys: Vec::new(),
            pad_buttons: Vec::new(),
            mouse_buttons: Vec::new(),
            cam_pos: [0.0, 0.0, 0.0],
            cam_fwd: [0.0, 0.0, 0.0],
            first_person_zoom: None,
            rocket_steer: None,
            razorfly_steer: None,
            orient_fwd: None,
            cancel_rocket_aim: false,
            skip_stage: false,
        }
    }
}

impl ReplayFrame {
    /// Captures one play-loop tick from the live `r3_sim::Input` and camera/steering actions.
    #[allow(dead_code, clippy::too_many_arguments)]
    pub fn from_play_input(
        dt: f32,
        input: &r3_sim::Input,
        cam_pos: Vec3,
        cam_fwd: Vec3,
        first_person_zoom: Option<f32>,
        rocket_steer: Option<[f32; 2]>,
        razorfly_steer: Option<[f32; 2]>,
        orient_fwd: Option<Vec3>,
        cancel_rocket_aim: bool,
        skip_stage: bool,
    ) -> Self {
        let mut keys: Vec<u16> = input.keys.iter().copied().collect();
        keys.sort_unstable();
        let mut pad_buttons: Vec<u16> = input.pad_buttons.iter().copied().collect();
        pad_buttons.sort_unstable();
        let mut mouse_buttons: Vec<u16> = input.mouse_buttons.iter().copied().collect();
        mouse_buttons.sort_unstable();
        let clean_dt = if dt.is_finite() && dt > 0.0 {
            dt.clamp(1.0 / 1000.0, 0.1)
        } else {
            DEFAULT_FIXED_DT
        };
        Self {
            dt: clean_dt,
            stick: input.stick,
            world_stick: input.world_stick.to_array(),
            keys,
            pad_buttons,
            mouse_buttons,
            cam_pos: cam_pos.to_array(),
            cam_fwd: cam_fwd.to_array(),
            first_person_zoom,
            rocket_steer,
            razorfly_steer,
            orient_fwd: orient_fwd.map(|v| v.to_array()),
            cancel_rocket_aim,
            skip_stage,
        }
    }

    /// Reconstructs an [`r3_sim::Input`] for headless replay.
    pub fn to_sim_input(&self) -> r3_sim::Input {
        r3_sim::Input {
            stick: self.stick,
            world_stick: Vec3::from(self.world_stick),
            keys: self.keys.iter().copied().collect(),
            pad_buttons: self.pad_buttons.iter().copied().collect(),
            mouse_buttons: self.mouse_buttons.iter().copied().collect(),
        }
    }
}

/// Observable gameplay milestones recorded during capture or headless replay.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayMilestones {
    pub cages_delta: i32,
    pub secrets_found: Vec<String>,
    pub matuvus_delta: usize,
    pub tribelles_delta: usize,
    pub score_delta: i32,
    pub powerups_equipped: Vec<u8>,
    pub boss_damage_dealt: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changemap_to: Option<String>,
    pub end_pos: [f32; 3],
    pub min_hp: i32,
}

/// Regression assertions evaluated during headless replay (auto-populated on save and human-editable).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayAssertions {
    #[serde(default = "default_true")]
    pub no_nan: bool,
    #[serde(default = "default_true")]
    pub no_void_fall: bool,
    pub min_cages_delta: i32,
    pub min_secrets_delta: usize,
    pub min_matuvus_delta: usize,
    pub min_tribelles_delta: usize,
    pub min_score_delta: i32,
    pub min_boss_damage: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expect_changemap: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub expect_powerups: Vec<u8>,
    /// Optional soft end-position drift tolerance (`None` by default so minor physics
    /// tuning doesn't cause brittle false positives; drift is still logged as a note).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_end_pos_drift: Option<f32>,
}

impl Default for ReplayAssertions {
    fn default() -> Self {
        Self {
            no_nan: true,
            no_void_fall: true,
            min_cages_delta: 0,
            min_secrets_delta: 0,
            min_matuvus_delta: 0,
            min_tribelles_delta: 0,
            min_score_delta: 0,
            min_boss_damage: 0,
            expect_changemap: None,
            expect_powerups: Vec::new(),
            max_end_pos_drift: None,
        }
    }
}

impl ReplayAssertions {
    /// Builds default regression assertions from the milestones observed during recording.
    pub fn from_milestones(m: &ReplayMilestones) -> Self {
        Self {
            no_nan: true,
            no_void_fall: true,
            min_cages_delta: m.cages_delta.max(0),
            min_secrets_delta: m.secrets_found.len(),
            min_matuvus_delta: m.matuvus_delta,
            min_tribelles_delta: m.tribelles_delta,
            min_score_delta: m.score_delta.max(0),
            min_boss_damage: m.boss_damage_dealt.max(0),
            expect_changemap: m.changemap_to.clone(),
            expect_powerups: m.powerups_equipped.clone(),
            max_end_pos_drift: None,
        }
    }
}

/// Summary produced by headless replay of a single `.r3rec` clip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayReport {
    pub clip_path: String,
    pub level: String,
    pub passed: bool,
    pub frames_run: usize,
    pub elapsed_ms: f64,
    pub assertions_passed: usize,
    pub assertions_failed: usize,
    pub failures: Vec<String>,
    pub notes: Vec<String>,
}

/// Shared milestone tracker used identically by both live recording and headless replay.
#[derive(Debug, Clone)]
struct MilestoneTracker {
    stage_key: String,
    initial_cages_total: i32,
    initial_run_cages: BTreeSet<String>,
    initial_stage_cages: BTreeSet<String>,
    cages_freed: BTreeSet<String>,
    max_cages_delta: i32,
    initial_run_secrets: BTreeSet<String>,
    initial_stage_secrets: BTreeSet<String>,
    secrets_found: BTreeSet<String>,
    initial_matuvus: usize,
    max_matuvus_delta: usize,
    initial_tribelles: usize,
    max_tribelles_delta: usize,
    initial_score_level: i32,
    initial_score_total: i32,
    max_score_delta: i32,
    prev_suit: Option<u8>,
    powerups_equipped: Vec<u8>,
    last_boss_hp: HashMap<String, i32>,
    active_boss_name: Option<String>,
    boss_damage_dealt: i32,
    last_target: Option<(String, i32)>,
    target_damage_dealt: i32,
    changemap_to: Option<String>,
    end_pos: [f32; 3],
    min_hp: Option<i32>,
}

impl MilestoneTracker {
    fn capture_initial(level: &str, world: &r3_sim::World) -> Self {
        let stage_key = r3_sim::campaign::find_stage(level)
            .map_or_else(|| level.trim().to_ascii_lowercase(), |(_, _, st)| st.id.to_owned());
        let hud = world.hud_snapshot();
        let save = world.save_state();
        let stage_prog = save.stage_progress.get(&stage_key);
        let initial_stage_cages = stage_prog.map(|p| p.cages.clone()).unwrap_or_default();
        let initial_stage_secrets = stage_prog.map(|p| p.secrets.clone()).unwrap_or_default();
        let initial_matuvus: usize = save.stage_progress.values().map(|p| p.matuvus.len()).sum();
        let initial_tribelles: usize = save.stage_progress.values().map(|p| p.tribelles.len()).sum();
        let prev_suit = world.active_suit().or(hud.powerup_kind);
        let mut last_boss_hp = HashMap::new();
        let active_boss_name = hud.boss_name.clone();
        if let Some(ref bname) = hud.boss_name {
            last_boss_hp.insert(bname.clone(), hud.boss_hp);
        }
        let last_target = hud.target_name.clone().map(|name| (name, hud.target_hp));
        let end_pos = world
            .main_actor
            .map_or([0.0; 3], |id| world.actors[id].position().to_array());
        let min_hp = (hud.hp_max > 0 || hud.hp > 0).then_some(hud.hp);

        Self {
            stage_key,
            initial_cages_total: hud.cages_total,
            initial_run_cages: world.game_flow.run_cages.clone(),
            initial_stage_cages,
            cages_freed: BTreeSet::new(),
            max_cages_delta: 0,
            initial_run_secrets: world.game_flow.run_secrets.clone(),
            initial_stage_secrets,
            secrets_found: BTreeSet::new(),
            initial_matuvus,
            max_matuvus_delta: 0,
            initial_tribelles,
            max_tribelles_delta: 0,
            initial_score_level: hud.score_level,
            initial_score_total: hud.score_total,
            max_score_delta: 0,
            prev_suit,
            powerups_equipped: Vec::new(),
            last_boss_hp,
            active_boss_name,
            boss_damage_dealt: 0,
            last_target,
            target_damage_dealt: 0,
            changemap_to: world.game_flow.pending_map.clone(),
            end_pos,
            min_hp,
        }
    }

    fn note_changemap(&mut self, target: &str) {
        let trimmed = target.trim();
        if !trimmed.is_empty() && self.changemap_to.is_none() {
            self.changemap_to = Some(trimmed.to_owned());
        }
    }

    fn observe(&mut self, world: &r3_sim::World) {
        let hud = world.hud_snapshot();
        let save = world.save_state();

        // Player position & minimum HP.
        if let Some(id) = world.main_actor {
            let p = world.actors[id].position();
            if p.is_finite() {
                self.end_pos = p.to_array();
            }
        }
        if hud.hp_max > 0 || hud.hp > 0 {
            self.min_hp = Some(self.min_hp.map_or(hud.hp, |m| m.min(hud.hp)));
        }

        // Cages (handles first-time campaign cages AND replays via `run_cages`).
        for cage in &world.game_flow.run_cages {
            if !self.initial_run_cages.contains(cage) {
                self.cages_freed.insert(cage.clone());
            }
        }
        if let Some(prog) = save.stage_progress.get(&self.stage_key) {
            for cage in &prog.cages {
                if !self.initial_stage_cages.contains(cage) {
                    self.cages_freed.insert(cage.clone());
                }
            }
            for secret in &prog.secrets {
                if !self.initial_stage_secrets.contains(secret) {
                    self.secrets_found.insert(secret.clone());
                }
            }
        }
        let hud_cages_delta = (hud.cages_total - self.initial_cages_total).max(0);
        self.max_cages_delta = self
            .max_cages_delta
            .max(hud_cages_delta)
            .max(self.cages_freed.len() as i32);

        // Secrets (handles both first-time discovery and replays via `run_secrets`).
        for secret in &world.game_flow.run_secrets {
            if !self.initial_run_secrets.contains(secret) {
                self.secrets_found.insert(secret.clone());
            }
        }

        // Matuvus & Tribelles.
        let cur_matuvus: usize = save.stage_progress.values().map(|p| p.matuvus.len()).sum();
        let cur_tribelles: usize = save.stage_progress.values().map(|p| p.tribelles.len()).sum();
        self.max_matuvus_delta = self
            .max_matuvus_delta
            .max(cur_matuvus.saturating_sub(self.initial_matuvus));
        self.max_tribelles_delta = self
            .max_tribelles_delta
            .max(cur_tribelles.saturating_sub(self.initial_tribelles));

        // Score (tracks both level score for replays and total score for campaign runs).
        let score_level_delta = (hud.score_level - self.initial_score_level).max(0);
        let score_total_delta = (hud.score_total - self.initial_score_total).max(0);
        self.max_score_delta = self.max_score_delta.max(score_level_delta).max(score_total_delta);

        // Newly equipped Laser-Washing Powder suits (preserves first-seen order).
        let cur_suit = world.active_suit().or(hud.powerup_kind);
        if let Some(suit) = cur_suit {
            if self.prev_suit != Some(suit) && !self.powerups_equipped.contains(&suit) {
                self.powerups_equipped.push(suit);
            }
        }
        self.prev_suit = cur_suit;

        // Boss HP drops (including killing blows where `active_boss_hud` hides on defeat).
        if let Some(ref bname) = hud.boss_name {
            if let Some(&prev_hp) = self.last_boss_hp.get(bname) {
                if hud.boss_hp < prev_hp {
                    self.boss_damage_dealt += prev_hp - hud.boss_hp;
                }
            }
            self.last_boss_hp.insert(bname.clone(), hud.boss_hp);
            self.active_boss_name = Some(bname.clone());
        } else {
            if let Some(prev_name) = self.active_boss_name.take() {
                if let Some(&prev_hp) = self.last_boss_hp.get(&prev_name) {
                    if prev_hp > 0 && boss_is_defeated(world, &prev_name) {
                        self.boss_damage_dealt += prev_hp;
                        self.last_boss_hp.insert(prev_name, 0);
                    }
                }
            }
            // Non-boss combat target damage fallback when no boss bar is active.
            if let Some(ref tname) = hud.target_name {
                if let Some((ref prev_name, prev_hp)) = self.last_target {
                    if prev_name == tname && hud.target_hp < prev_hp {
                        self.target_damage_dealt += prev_hp - hud.target_hp;
                    }
                }
                self.last_target = Some((tname.clone(), hud.target_hp));
            } else {
                self.last_target = None;
            }
        }

        // Scripted level transition (`ChangeMap`).
        if let Some(ref target) = world.game_flow.pending_map {
            self.note_changemap(target);
        }
    }

    fn finalize(mut self, world: &r3_sim::World) -> ReplayMilestones {
        self.observe(world);
        let boss_damage_dealt = if self.boss_damage_dealt > 0 {
            self.boss_damage_dealt
        } else {
            self.target_damage_dealt
        };
        ReplayMilestones {
            cages_delta: self.max_cages_delta,
            secrets_found: self.secrets_found.into_iter().collect(),
            matuvus_delta: self.max_matuvus_delta,
            tribelles_delta: self.max_tribelles_delta,
            score_delta: self.max_score_delta,
            powerups_equipped: self.powerups_equipped,
            boss_damage_dealt,
            changemap_to: self.changemap_to,
            end_pos: self.end_pos,
            min_hp: self.min_hp.unwrap_or(0),
        }
    }
}

/// Returns `true` when all actors matching `boss_name` in `world` are defeated/inactive.
fn boss_is_defeated(world: &r3_sim::World, boss_name: &str) -> bool {
    let mut matched_any = false;
    for a in &world.actors {
        if a.template {
            continue;
        }
        let Some(model) = a.model.as_deref() else { continue };
        let Some(display) = r3_sim::game_flow::boss_display_name(model, &a.name) else {
            continue;
        };
        if display != boss_name {
            continue;
        }
        matched_any = true;
        if !a.active {
            continue;
        }
        if model.eq_ignore_ascii_case("YAM_mRefluxTow40") {
            let hp = a
                .mind
                .as_ref()
                .and_then(|m| m.vars.get(32))
                .map_or(0, r3_sim::Value::int);
            if hp > 0 {
                return false;
            }
        } else if model.eq_ignore_ascii_case("SET_mTwinBF") {
            if (a.custom_bits & (1u64 << 33)) == 0 {
                let hp = a
                    .mind
                    .as_ref()
                    .and_then(|m| m.vars.get(15))
                    .map_or(0, r3_sim::Value::int);
                if hp > 0 {
                    return false;
                }
            }
        } else if model.eq_ignore_ascii_case("NIN_m_RefluxLept15") {
            let in_death = a
                .mind
                .as_ref()
                .and_then(|m| m.rule)
                .and_then(|r| world.ai().behavior_ref(r))
                .is_some_and(|b| !b.reflex && matches!(b.index, 10 | 11 | 12));
            if !in_death && a.hit_points > 0 {
                return false;
            }
        } else if model.eq_ignore_ascii_case("LAU_mMastercagSnipe") {
            let defeated_rule = a
                .mind
                .as_ref()
                .and_then(|m| m.rule)
                .and_then(|r| world.ai().behavior_ref(r))
                .is_some_and(|b| !b.reflex && matches!(b.index, 15 | 18..=27 | 34));
            if !defeated_rule && a.hit_points > 0 {
                return false;
            }
        } else if a.hit_points > 0 {
            return false;
        }
    }
    matched_any
}

/// Live in-game gameplay recorder producing `.r3rec` regression clips.
pub struct ReplayRecorder {
    level: String,
    name: String,
    out_path: PathBuf,
    recorded_unix: u64,
    start_pos: [f32; 3],
    start_orbit: [f32; 3],
    initial_quicksave_b64: Option<String>,
    snapshot_block_reason: Option<&'static str>,
    cheats_active: bool,
    elapsed_secs: f32,
    frames: Vec<ReplayFrame>,
    tracker: MilestoneTracker,
}

impl ReplayRecorder {
    /// Starts recording a live gameplay clip on `level`.
    ///
    /// When `capture_snapshot` is `true` and [`r3_sim::World::quicksave_block_reason`]
    /// returns `None`, captures an exact binary quicksave snapshot so mid-level clips
    /// replay deterministically from this exact point.
    pub fn start(
        level: &str,
        out_path: PathBuf,
        world: &mut r3_sim::World,
        orbit: (f32, f32, f32),
        capture_snapshot: bool,
    ) -> Self {
        let recorded_unix = now_unix_secs();
        let name = out_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{}_{}", sanitize_stem(level), recorded_unix));
        let start_pos = world
            .main_actor
            .map_or([0.0; 3], |id| world.actors[id].position().to_array());
        let start_orbit = [orbit.0, orbit.1, orbit.2];
        let snapshot_block_reason = if capture_snapshot {
            world.quicksave_block_reason(level)
        } else {
            None
        };
        let initial_quicksave_b64 = if capture_snapshot && snapshot_block_reason.is_none() {
            let bytes = world.capture_quicksave_bytes();
            Some(base64_encode(&bytes))
        } else {
            None
        };
        let cheats_active = world.cheats.any_active();
        let tracker = MilestoneTracker::capture_initial(level, world);

        Self {
            level: level.to_owned(),
            name,
            out_path,
            recorded_unix,
            start_pos,
            start_orbit,
            initial_quicksave_b64,
            snapshot_block_reason,
            cheats_active,
            elapsed_secs: 0.0,
            frames: Vec::with_capacity(60 * 20),
            tracker,
        }
    }

    /// Appends one recorded play-loop frame and updates live milestone tracking.
    pub fn record_frame(&mut self, frame: ReplayFrame, world: &r3_sim::World) {
        let dt = if frame.dt.is_finite() && frame.dt > 0.0 {
            frame.dt
        } else {
            DEFAULT_FIXED_DT
        };
        self.elapsed_secs += dt;
        self.cheats_active |= world.cheats.any_active();
        self.frames.push(frame);
        self.tracker.observe(world);
    }

    /// Records a script `ChangeMap` target captured by the viewer before `take_pending_map()` clears it.
    #[allow(dead_code)]
    pub fn note_changemap(&mut self, target: &str) {
        self.tracker.note_changemap(target);
    }

    /// True if this recording captured an embedded mid-level quicksave snapshot.
    #[allow(dead_code)]
    pub fn has_snapshot(&self) -> bool {
        self.initial_quicksave_b64.is_some()
    }

    /// If snapshot capture was requested but blocked by [`r3_sim::World::quicksave_block_reason`],
    /// returns that reason.
    #[allow(dead_code)]
    pub fn snapshot_block_reason(&self) -> Option<&'static str> {
        self.snapshot_block_reason
    }

    /// Total recorded gameplay duration in seconds.
    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed_secs
    }

    /// Number of recorded play-loop frames so far.
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Destination `.r3rec` file path for this recording.
    pub fn path(&self) -> &Path {
        &self.out_path
    }

    /// Finalizes milestones, auto-populates assertions, writes the `.r3rec` JSON atomically,
    /// and returns `(saved_path, clip)`.
    pub fn finish_and_save(mut self, world: &r3_sim::World) -> Result<(PathBuf, ReplayClip), String> {
        self.cheats_active |= world.cheats.any_active();
        let recorded = self.tracker.finalize(world);
        let assertions = ReplayAssertions::from_milestones(&recorded);
        let clip = ReplayClip {
            format: REPLAY_FORMAT_VERSION,
            name: self.name,
            level: self.level,
            game_version: env!("CARGO_PKG_VERSION").to_owned(),
            recorded_unix: self.recorded_unix,
            fixed_dt: DEFAULT_FIXED_DT,
            start_pos: self.start_pos,
            start_orbit: self.start_orbit,
            initial_quicksave_b64: self.initial_quicksave_b64,
            cheats_active: self.cheats_active,
            frames: self.frames,
            recorded,
            assertions,
        };
        let json = serde_json::to_string_pretty(&clip)
            .map_err(|e| format!("failed to serialize replay clip: {e}"))?;
        write_atomic_text(&self.out_path, &json)?;
        Ok((self.out_path, clip))
    }

    /// Returns the default output path `qc/replays/<level>_<unix>.r3rec` when running in a
    /// repo/dev checkout, or `<saves_dir>/replays/<level>_<unix>.r3rec` in a packaged build.
    pub fn default_clip_path(level: &str) -> PathBuf {
        let filename = format!("{}_{}.r3rec", sanitize_stem(level), now_unix_secs());
        if Path::new("Cargo.toml").is_file() || Path::new("qc").is_dir() {
            return PathBuf::from("qc").join("replays").join(filename);
        }
        if let Some(saves) = crate::launcher::saves_dir() {
            return saves.join("replays").join(filename);
        }
        if let Some(local) = dirs::data_local_dir() {
            return local
                .join("remaster-havoc")
                .join("replays")
                .join(filename);
        }
        PathBuf::from("qc").join("replays").join(filename)
    }
}

/// Atomically writes UTF-8 text to `path`, creating parent directories as needed.
fn write_atomic_text(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("clip.r3rec");
    let tmp_name = format!(".{file_name}.{}.tmp", std::process::id());
    let tmp_path = path.with_file_name(tmp_name);
    if let Err(e) = std::fs::write(&tmp_path, content.as_bytes()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to write temp replay {}: {e}", tmp_path.display()));
    }
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        // On Windows `rename` fails if the destination already exists; remove and retry.
        if path.exists() {
            let _ = std::fs::remove_file(path);
            if std::fs::rename(&tmp_path, path).is_ok() {
                return Ok(());
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to commit replay {}: {e}", path.display()));
    }
    Ok(())
}

/// Loads and validates a `.r3rec` clip from disk.
pub fn load_clip(path: &Path) -> Result<ReplayClip, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: failed to read replay clip: {e}", path.display()))?;
    let clip: ReplayClip = serde_json::from_str(&raw)
        .map_err(|e| format!("{}: failed to parse replay JSON: {e}", path.display()))?;
    if clip.format == 0 || clip.format > REPLAY_FORMAT_VERSION {
        return Err(format!(
            "{}: unsupported replay format version {} (supported: 1..={REPLAY_FORMAT_VERSION})",
            path.display(),
            clip.format
        ));
    }
    if clip.level.trim().is_empty() {
        return Err(format!("{}: replay clip has empty level name", path.display()));
    }
    Ok(clip)
}

/// Replays a single `.r3rec` clip headlessly against pure `r3-sim` and evaluates its assertions.
pub fn run_replay_clip(
    data: &crate::data::GameData,
    fix: Option<&r3_data::level::fix::Fix>,
    clip_path: &Path,
) -> Result<ReplayReport, String> {
    let t0 = Instant::now();
    let clip = load_clip(clip_path)?;

    let canonical_level = fix
        .and_then(|f| f.levels.iter().find(|l| l.eq_ignore_ascii_case(&clip.level)))
        .or_else(|| data.levels.iter().find(|l| l.eq_ignore_ascii_case(&clip.level)))
        .cloned()
        .unwrap_or_else(|| clip.level.clone());

    let level = r3_data::level::Level::load(&data.dir, &canonical_level)
        .map_err(|e| format!("{}: Level::load failed: {e}", canonical_level))?;
    let (characters_res, ai_res) = std::thread::scope(|s| {
        let h_ai = s.spawn(|| r3_data::level::ai::Ai::read(&level));
        let ch = r3_data::level::character::Characters::read(&level);
        let ai = h_ai.join().expect("AI reader worker panicked");
        (ch, ai)
    });
    let characters = characters_res
        .map_err(|e| format!("{}: Characters::read failed: {e}", canonical_level))?;
    let ai = Arc::new(
        ai_res.map_err(|e| format!("{}: Ai::read failed: {e}", canonical_level))?,
    );
    let mut world = r3_sim::World::new(&level, ai, &characters);

    let mut notes = Vec::new();
    if let Some(ref b64) = clip.initial_quicksave_b64 {
        let bytes = base64_decode(b64)
            .map_err(|e| format!("{}: invalid initial_quicksave_b64: {e}", clip_path.display()))?;
        world
            .restore_quicksave_bytes(&bytes)
            .map_err(|e| format!("{}: restore_quicksave_bytes failed: {e}", clip_path.display()))?;
        notes.push(format!(
            "restored mid-level quicksave snapshot ({} bytes)",
            bytes.len()
        ));
    } else {
        notes.push("started from fresh level init (no quicksave snapshot)".to_owned());
    }
    if clip.cheats_active {
        notes.push("clip was recorded with gameplay cheats active".to_owned());
    }

    let fixed_dt = if clip.fixed_dt.is_finite() && clip.fixed_dt > 0.0 {
        clip.fixed_dt.clamp(1.0 / 240.0, 1.0 / 15.0)
    } else {
        DEFAULT_FIXED_DT
    };
    let void_z_floor = compute_void_z_floor(&world, clip.start_pos[2]);

    let mut tracker = MilestoneTracker::capture_initial(&canonical_level, &world);
    let mut nan_error: Option<String> = None;
    let mut void_fall_error: Option<String> = None;
    let mut sim_time = 0.0f32;
    let mut frames_run = 0usize;
    let mut steps_run = 0usize;

    for (frame_idx, frame) in clip.frames.iter().enumerate() {
        let frame_dt = sanitize_frame_dt(frame.dt, fixed_dt);
        apply_frame_to_world(&mut world, frame, frame_dt);

        sim_time += frame_dt;
        let mut steps = 0usize;
        while sim_time + 1e-6 >= fixed_dt && steps < MAX_SIM_STEPS_PER_FRAME {
            world.step(fixed_dt);
            sim_time = (sim_time - fixed_dt).max(0.0);
            steps += 1;
            steps_run += 1;
            tracker.observe(&world);
            check_world_stability(
                &world,
                frame_idx,
                void_z_floor,
                &mut nan_error,
                &mut void_fall_error,
            );
            if world.game_flow.pending_map.is_some() {
                break;
            }
        }
        if steps == MAX_SIM_STEPS_PER_FRAME {
            sim_time = 0.0;
        }
        if steps == 0 && (frame.skip_stage || world.game_flow.pending_map.is_some()) {
            tracker.observe(&world);
        }
        frames_run += 1;
        if world.game_flow.pending_map.is_some() {
            break;
        }
    }

    if steps_run == 0 && !clip.frames.is_empty() && world.game_flow.pending_map.is_none() {
        world.step(fixed_dt);
        tracker.observe(&world);
        check_world_stability(
            &world,
            frames_run.saturating_sub(1),
            void_z_floor,
            &mut nan_error,
            &mut void_fall_error,
        );
    }

    let actual = tracker.finalize(&world);
    let eval = evaluate_assertions(&clip, &actual, nan_error, void_fall_error, &mut notes);

    Ok(ReplayReport {
        clip_path: clip_path.display().to_string(),
        level: canonical_level,
        passed: eval.assertions_failed == 0,
        frames_run,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        assertions_passed: eval.assertions_passed,
        assertions_failed: eval.assertions_failed,
        failures: eval.failures,
        notes,
    })
}

/// Replays either a single `.r3rec` file or every `*.r3rec` file found under a directory
/// (sorted deterministically by filename), loading `fix.lvl` once for the entire batch.
pub fn run_replay_path(
    data: &crate::data::GameData,
    path: &Path,
) -> Result<Vec<ReplayReport>, String> {
    if !path.exists() {
        return Err(format!("replay path does not exist: {}", path.display()));
    }
    let fix_mem = r3_data::level::memory::Memory::load(&data.dir, None)
        .map_err(|e| format!("failed to load fix.lvl from {}: {e}", data.dir.display()))?;
    let fix = r3_data::level::fix::Fix::read(&fix_mem)
        .map_err(|e| format!("failed to parse fix.lvl: {e}"))?;

    if path.is_file() {
        let report = run_replay_clip(data, Some(&fix), path)?;
        return Ok(vec![report]);
    }

    let mut clip_paths = Vec::new();
    collect_r3rec_files(path, &mut clip_paths)?;
    clip_paths.sort_by(|a, b| {
        let an = a.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let bn = b.file_name().and_then(|s| s.to_str()).unwrap_or("");
        an.cmp(bn).then_with(|| a.cmp(b))
    });

    let mut reports = Vec::with_capacity(clip_paths.len());
    for clip_path in clip_paths {
        match run_replay_clip(data, Some(&fix), &clip_path) {
            Ok(rep) => reports.push(rep),
            Err(err) => reports.push(ReplayReport {
                clip_path: clip_path.display().to_string(),
                level: String::new(),
                passed: false,
                frames_run: 0,
                elapsed_ms: 0.0,
                assertions_passed: 0,
                assertions_failed: 1,
                failures: vec![err],
                notes: Vec::new(),
            }),
        }
    }
    Ok(reports)
}

fn collect_r3rec_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("failed to read replay directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|e| format!("failed to inspect entry in {}: {e}", dir.display()))?;
        let p = entry.path();
        if p.is_dir() {
            collect_r3rec_files(&p, out)?;
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("r3rec"))
        {
            out.push(p);
        }
    }
    Ok(())
}

fn sanitize_frame_dt(dt: f32, fixed_dt: f32) -> f32 {
    if dt.is_finite() && dt > 0.0 {
        dt.clamp(1.0 / 1000.0, 0.1)
    } else {
        fixed_dt
    }
}

/// Applies one recorded [`ReplayFrame`] onto `world` in the exact order of `viewer::play_frame`.
fn apply_frame_to_world(world: &mut r3_sim::World, frame: &ReplayFrame, frame_dt: f32) {
    if frame.cancel_rocket_aim {
        let _ = world.cancel_shock_rocket_aim();
    }
    world.input = frame.to_sim_input();
    if let Some([dx, dy]) = frame.rocket_steer {
        let _ = world.steer_shock_rocket(dx, dy);
    } else if let Some([dx, dy]) = frame.razorfly_steer {
        let _ = world.steer_razorfly(dx, dy, frame_dt);
    } else if let Some(fwd) = frame.orient_fwd {
        world.orient_player_to(Vec3::from(fwd), frame_dt);
    }
    let cam_pos = Vec3::from(frame.cam_pos);
    let cam_fwd = Vec3::from(frame.cam_fwd);
    if let Some(zoom) = frame.first_person_zoom {
        world.set_first_person_look(Some((cam_pos, cam_fwd, zoom)));
    } else {
        if world.camera.fp_view.is_some() {
            world.set_first_person_look(None);
        }
        if !world.is_camera_scripted() && cam_fwd.length_squared() > 1e-6 {
            world.sync_camera(cam_pos, cam_fwd);
        }
    }
    if frame.skip_stage {
        let _ = world.skip_stage_with_full_score();
    }
}

fn compute_void_z_floor(world: &r3_sim::World, clip_start_z: f32) -> f32 {
    let player_z = world
        .main_actor
        .map(|id| world.actors[id].position().z)
        .filter(|z| z.is_finite())
        .unwrap_or(0.0);
    let mut min_z = if clip_start_z.is_finite() {
        player_z.min(clip_start_z)
    } else {
        player_z
    };
    for a in &world.actors {
        if a.template {
            continue;
        }
        let p = a.position();
        if p.is_finite() && p.length_squared() < 1e9 && p.z > VOID_FALL_HARD_Z {
            min_z = min_z.min(p.z);
        }
    }
    (min_z - VOID_FALL_MARGIN).max(VOID_FALL_HARD_Z)
}

fn check_world_stability(
    world: &r3_sim::World,
    frame_idx: usize,
    void_z_floor: f32,
    nan_error: &mut Option<String>,
    void_fall_error: &mut Option<String>,
) {
    if nan_error.is_none() {
        if let Some(id) = world.main_actor {
            let a = &world.actors[id];
            if !a.transform.is_finite() || !a.speed.is_finite() {
                *nan_error = Some(format!(
                    "frame {frame_idx}: non-finite player state (pos={:?}, speed={:?})",
                    a.position(),
                    a.speed
                ));
            }
        }
        if nan_error.is_none()
            && (!world.camera.position.is_finite() || !world.camera.target.is_finite())
        {
            *nan_error = Some(format!(
                "frame {frame_idx}: non-finite camera state (pos={:?}, target={:?})",
                world.camera.position, world.camera.target
            ));
        }
    }
    if void_fall_error.is_none() {
        if let Some(id) = world.main_actor {
            let pos = world.actors[id].position();
            if pos.is_finite() && (pos.z < void_z_floor || pos.z < VOID_FALL_HARD_Z) {
                *void_fall_error = Some(format!(
                    "frame {frame_idx}: player fell into void (z={:.2} < floor {:.2}, pos=[{:.1}, {:.1}, {:.1}])",
                    pos.z, void_z_floor, pos.x, pos.y, pos.z
                ));
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
struct EvalSummary {
    assertions_passed: usize,
    assertions_failed: usize,
    failures: Vec<String>,
}

fn evaluate_assertions(
    clip: &ReplayClip,
    actual: &ReplayMilestones,
    nan_error: Option<String>,
    void_fall_error: Option<String>,
    notes: &mut Vec<String>,
) -> EvalSummary {
    let mut out = EvalSummary::default();
    let a = &clip.assertions;

    if a.no_nan {
        if let Some(err) = nan_error {
            out.assertions_failed += 1;
            out.failures.push(format!("no_nan: {err}"));
        } else {
            out.assertions_passed += 1;
        }
    }

    if a.no_void_fall {
        if let Some(err) = void_fall_error {
            out.assertions_failed += 1;
            out.failures.push(format!("no_void_fall: {err}"));
        } else {
            out.assertions_passed += 1;
        }
    }

    if a.min_cages_delta > 0 {
        if actual.cages_delta >= a.min_cages_delta {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "cages_delta {} < required {}",
                actual.cages_delta, a.min_cages_delta
            ));
        }
    }

    if a.min_secrets_delta > 0 {
        if actual.secrets_found.len() >= a.min_secrets_delta {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "secrets_found {} < required {} (found: {:?})",
                actual.secrets_found.len(),
                a.min_secrets_delta,
                actual.secrets_found
            ));
        }
    }

    if a.min_matuvus_delta > 0 {
        if actual.matuvus_delta >= a.min_matuvus_delta {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "matuvus_delta {} < required {}",
                actual.matuvus_delta, a.min_matuvus_delta
            ));
        }
    }

    if a.min_tribelles_delta > 0 {
        if actual.tribelles_delta >= a.min_tribelles_delta {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "tribelles_delta {} < required {}",
                actual.tribelles_delta, a.min_tribelles_delta
            ));
        }
    }

    if a.min_score_delta > 0 {
        if actual.score_delta >= a.min_score_delta {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "score_delta {} < required {}",
                actual.score_delta, a.min_score_delta
            ));
        }
    }

    if a.min_boss_damage > 0 {
        if actual.boss_damage_dealt >= a.min_boss_damage {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "boss_damage_dealt {} < required {}",
                actual.boss_damage_dealt, a.min_boss_damage
            ));
        }
    }

    if let Some(ref expected_map) = a.expect_changemap {
        let matched = actual
            .changemap_to
            .as_deref()
            .is_some_and(|got| got.eq_ignore_ascii_case(expected_map));
        if matched {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "expect_changemap `{expected_map}`, got {:?}",
                actual.changemap_to
            ));
        }
    }

    for &suit in &a.expect_powerups {
        if actual.powerups_equipped.contains(&suit) {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "expected powerup {} ({}) was not equipped (equipped: {:?})",
                suit,
                suit_label(suit),
                actual.powerups_equipped
            ));
        }
    }

    let drift = Vec3::from(actual.end_pos).distance(Vec3::from(clip.recorded.end_pos));
    if let Some(max_drift) = a.max_end_pos_drift {
        if drift.is_finite() && drift <= max_drift {
            out.assertions_passed += 1;
        } else {
            out.assertions_failed += 1;
            out.failures.push(format!(
                "end_pos drift {drift:.2}u > max {max_drift:.2}u (recorded {:?}, actual {:?})",
                clip.recorded.end_pos, actual.end_pos
            ));
        }
    }

    notes.push(format!(
        "end_pos drift: {drift:.2}u (actual [{:.2}, {:.2}, {:.2}])",
        actual.end_pos[0], actual.end_pos[1], actual.end_pos[2]
    ));
    notes.push(format!(
        "milestones: cages=+{} secrets={} matuvus=+{} tribelles=+{} score=+{} boss_dmg={} powerups={:?} changemap={:?} min_hp={}",
        actual.cages_delta,
        actual.secrets_found.len(),
        actual.matuvus_delta,
        actual.tribelles_delta,
        actual.score_delta,
        actual.boss_damage_dealt,
        actual.powerups_equipped,
        actual.changemap_to,
        actual.min_hp
    ));

    out
}

// ---------------------------------------------------------------------------
// Zero-dependency RFC 4648 standard base64 codec (used for embedded quicksaves)
// ---------------------------------------------------------------------------

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes raw bytes to standard padded base64.
pub fn base64_encode(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[(n & 0x3F) as usize] as char);
    }
    match chunks.remainder() {
        [b0] => {
            let n = (*b0 as u32) << 16;
            out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [b0, b1] => {
            let n = ((*b0 as u32) << 16) | ((*b1 as u32) << 8);
            out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
            out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes standard padded base64 (ignoring ASCII whitespace).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    if !clean.len().is_multiple_of(4) {
        return Err(format!(
            "invalid base64 length {} (must be a multiple of 4)",
            clean.len()
        ));
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    let total_quads = clean.len() / 4;
    for (q_idx, quad) in clean.chunks_exact(4).enumerate() {
        let is_last = q_idx + 1 == total_quads;
        let pad = match (quad[2] == b'=', quad[3] == b'=') {
            (true, true) => 2,
            (false, true) => 1,
            (false, false) => 0,
            (true, false) => return Err("invalid base64 padding sequence".to_owned()),
        };
        if pad > 0 && !is_last {
            return Err("unexpected '=' base64 padding before final block".to_owned());
        }
        let v0 = b64_val(quad[0])
            .ok_or_else(|| format!("invalid base64 byte 0x{:02x}", quad[0]))?;
        let v1 = b64_val(quad[1])
            .ok_or_else(|| format!("invalid base64 byte 0x{:02x}", quad[1]))?;
        let v2 = if pad >= 2 {
            0
        } else {
            b64_val(quad[2]).ok_or_else(|| format!("invalid base64 byte 0x{:02x}", quad[2]))?
        };
        let v3 = if pad >= 1 {
            0
        } else {
            b64_val(quad[3]).ok_or_else(|| format!("invalid base64 byte 0x{:02x}", quad[3]))?
        };
        let n = ((v0 as u32) << 18)
            | ((v1 as u32) << 12)
            | ((v2 as u32) << 6)
            | (v3 as u32);
        out.push(((n >> 16) & 0xFF) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad == 0 {
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_clip() -> ReplayClip {
        let recorded = ReplayMilestones {
            cages_delta: 2,
            secrets_found: vec!["wood_11_secret_0".to_owned()],
            matuvus_delta: 1,
            tribelles_delta: 1,
            score_delta: 1450,
            powerups_equipped: vec![3, 4],
            boss_damage_dealt: 35,
            changemap_to: Some("wood_19".to_owned()),
            end_pos: [12.5, -4.25, 3.0],
            min_hp: 30,
        };
        let assertions = ReplayAssertions::from_milestones(&recorded);
        ReplayClip {
            format: REPLAY_FORMAT_VERSION,
            name: "wood_11_boss_and_secret".to_owned(),
            level: "wood_11".to_owned(),
            game_version: "1.15.1".to_owned(),
            recorded_unix: 1_735_000_000,
            fixed_dt: DEFAULT_FIXED_DT,
            start_pos: [1.0, 2.0, 3.0],
            start_orbit: [0.5, -0.25, 5.5],
            initial_quicksave_b64: Some(base64_encode(b"R3W1\x02\x00\x00\x00demo-snapshot")),
            cheats_active: false,
            frames: vec![
                ReplayFrame::default(),
                ReplayFrame {
                    dt: 1.0 / 120.0,
                    stick: [0.25, 1.0],
                    world_stick: [0.0, 1.0, 0.0],
                    keys: vec![46, 57],
                    pad_buttons: vec![14, 15],
                    mouse_buttons: vec![0],
                    cam_pos: [1.0, -3.0, 4.5],
                    cam_fwd: [0.0, 1.0, -0.1],
                    first_person_zoom: Some(2.5),
                    rocket_steer: Some([4.0, -1.5]),
                    razorfly_steer: None,
                    orient_fwd: Some([0.0, 1.0, 0.0]),
                    cancel_rocket_aim: true,
                    skip_stage: false,
                },
            ],
            recorded,
            assertions,
        }
    }

    #[test]
    fn base64_roundtrip_edge_lengths_and_validation() {
        for len in [0usize, 1, 2, 3, 4, 5, 6, 257] {
            let payload: Vec<u8> = (0..len).map(|i| ((i * 37 + 13) & 0xFF) as u8).collect();
            let enc = base64_encode(&payload);
            let dec = base64_decode(&enc).expect("valid base64 must decode");
            assert_eq!(dec, payload, "roundtrip mismatch for length {len}");
        }
        // Known RFC 4648 vectors.
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        // Whitespace tolerance.
        assert_eq!(base64_decode("Zm9v\n YmFy\r\n").unwrap(), b"foobar");
        // Invalid inputs fail cleanly.
        assert!(base64_decode("abc").is_err());
        assert!(base64_decode("ab=c").is_err());
        assert!(base64_decode("ab==cd==").is_err());
        assert!(base64_decode("ab$d").is_err());
    }

    #[test]
    fn replay_clip_json_roundtrip_and_compact_idle_frames() {
        let clip = sample_clip();
        let json = serde_json::to_string_pretty(&clip).expect("serialize clip");
        let parsed: ReplayClip = serde_json::from_str(&json).expect("deserialize clip");

        assert_eq!(parsed.format, REPLAY_FORMAT_VERSION);
        assert_eq!(parsed.name, clip.name);
        assert_eq!(parsed.level, clip.level);
        assert_eq!(parsed.initial_quicksave_b64, clip.initial_quicksave_b64);
        assert_eq!(parsed.frames.len(), 2);
        assert_eq!(parsed.frames[0], ReplayFrame::default());
        assert_eq!(parsed.frames[1], clip.frames[1]);
        assert_eq!(parsed.recorded, clip.recorded);
        assert_eq!(parsed.assertions, clip.assertions);
        assert_eq!(parsed.assertions.max_end_pos_drift, None);

        // Idle default frame serializes to an empty `{}` object.
        let idle_json = serde_json::to_string(&ReplayFrame::default()).unwrap();
        assert_eq!(idle_json, "{}");
        let idle_back: ReplayFrame = serde_json::from_str(&idle_json).unwrap();
        assert_eq!(idle_back, ReplayFrame::default());
    }

    #[test]
    fn atomic_save_and_load_clip_roundtrip() {
        let clip = sample_clip();
        let path = std::env::temp_dir().join(format!(
            "remaster_havoc_replay_test_{}_{}.r3rec",
            std::process::id(),
            now_unix_secs()
        ));
        let json = serde_json::to_string_pretty(&clip).unwrap();
        write_atomic_text(&path, &json).expect("atomic write");
        let loaded = load_clip(&path).expect("load clip");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.level, "wood_11");
        assert_eq!(loaded.recorded, clip.recorded);
        assert_eq!(loaded.assertions, clip.assertions);
    }

    #[test]
    fn evaluator_passes_when_all_milestones_and_stability_match() {
        let clip = sample_clip();
        let mut actual = clip.recorded.clone();
        // Case-insensitive changemap match & minor end_pos drift (advisory only when None).
        actual.changemap_to = Some("WOOD_19".to_owned());
        actual.end_pos = [13.0, -4.25, 3.0];
        let mut notes = Vec::new();
        let eval = evaluate_assertions(&clip, &actual, None, None, &mut notes);
        assert_eq!(eval.assertions_failed, 0, "failures: {:?}", eval.failures);
        // no_nan + no_void_fall + cages + secrets + matuvus + tribelles + score + boss_dmg + changemap + 2 powerups = 11
        assert_eq!(eval.assertions_passed, 11);
        assert!(notes.iter().any(|n| n.contains("end_pos drift: 0.50u")));
    }

    #[test]
    fn evaluator_reports_missed_milestones() {
        let clip = sample_clip();
        let actual = ReplayMilestones {
            cages_delta: 1,
            secrets_found: Vec::new(),
            matuvus_delta: 0,
            tribelles_delta: 0,
            score_delta: 500,
            powerups_equipped: vec![3],
            boss_damage_dealt: 10,
            changemap_to: Some("wrong_map".to_owned()),
            end_pos: clip.recorded.end_pos,
            min_hp: 20,
        };
        let mut notes = Vec::new();
        let eval = evaluate_assertions(&clip, &actual, None, None, &mut notes);
        assert_eq!(eval.assertions_passed, 3); // no_nan, no_void_fall, powerup 3
        assert_eq!(eval.assertions_failed, 8); // cages, secrets, matuvus, tribelles, score, boss_dmg, changemap, powerup 4
        assert!(eval.failures.iter().any(|f| f.contains("cages_delta")));
        assert!(eval.failures.iter().any(|f| f.contains("secrets_found")));
        assert!(eval.failures.iter().any(|f| f.contains("boss_damage_dealt")));
        assert!(eval.failures.iter().any(|f| f.contains("expect_changemap")));
        assert!(eval.failures.iter().any(|f| f.contains("Heavy Metal Fist")));
    }

    #[test]
    fn evaluator_reports_void_fall_nan_and_optional_end_pos_drift() {
        let mut clip = sample_clip();
        clip.assertions = ReplayAssertions {
            no_nan: true,
            no_void_fall: true,
            max_end_pos_drift: Some(1.0),
            ..Default::default()
        };
        let mut actual = clip.recorded.clone();
        actual.end_pos = [20.0, -4.25, 3.0];

        let mut notes = Vec::new();
        let eval = evaluate_assertions(
            &clip,
            &actual,
            Some("frame 12: non-finite player state".to_owned()),
            Some("frame 44: player fell into void".to_owned()),
            &mut notes,
        );
        assert_eq!(eval.assertions_passed, 0);
        assert_eq!(eval.assertions_failed, 3);
        assert!(eval.failures.iter().any(|f| f.starts_with("no_nan:")));
        assert!(eval.failures.iter().any(|f| f.starts_with("no_void_fall:")));
        assert!(eval.failures.iter().any(|f| f.contains("end_pos drift")));
    }
}
