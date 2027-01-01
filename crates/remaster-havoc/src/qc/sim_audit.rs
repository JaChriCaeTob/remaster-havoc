//! Layer 1 automated headless CPU quality-control audit (`r3-sim` + `r3-data`).
//!
//! Sweeps one or more Rayman 3 levels without creating a window or GPU device,
//! verifying load/parse integrity, player spawn & void bounds, collectible and
//! secret triggers, boss placements, actor & channel-override transform sanity,
//! climbable collision surfaces, and DARE `.HXC` audio bank / spam health.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{Mat4, Vec3};
use r3_data::level::ai::Ai;
use r3_data::level::character::Characters;
use r3_data::level::collision::{flags as col_flags, Collision};
use r3_data::level::fix::Fix;
use r3_data::level::geometry::StaticGeometry;
use r3_data::level::Level;
use r3_data::sound::{EventAction, SoundBank};
use r3_sim::campaign;
use r3_sim::game_flow::boss_display_name;
use r3_sim::{Actor, ActorId, ChannelOverride, SoundCommand, Value, World};
use serde::{Deserialize, Serialize};

use crate::data::GameData;

/// Fixed simulation timestep (60 Hz) used across all headless QC sweeps.
const SIM_DT: f32 = 1.0 / 60.0;
/// Single-tick non-cutscene player teleport threshold (in game units).
const TELEPORT_WARN_DIST: f32 = 60.0;
/// Margin below static world minimum Z considered a void fall.
const VOID_DROP_MARGIN: f32 = 35.0;
/// Generous world-AABB margin for verifying physical collectibles / bosses.
const COLLECTIBLE_BOUNDS_MARGIN: f32 = 120.0;
/// Generous world-AABB margin for invisible controller / jingle actors.
const CONTROLLER_BOUNDS_MARGIN: f32 = 500.0;
/// Absolute coordinate sanity ceiling above which a position is treated as corrupt.
const ABSURD_COORD_LIMIT: f32 = 100_000.0;
/// Maximum basis scale length before flagging a non-VFX actor as stretched.
const MAX_ACTOR_SCALE: f32 = 50.0;
/// Maximum basis scale aspect ratio (`max / min`) before flagging stretch.
const MAX_ACTOR_ASPECT: f32 = 8.0;
/// Maximum normalized basis pair dot product before flagging severe shear.
const MAX_BASIS_SHEAR_DOT: f32 = 0.85;
/// Audio spam threshold: plays by one `(actor, event_id)` inside any 5-second window.
const AUDIO_SPAM_5S_COUNT: usize = 25;
/// Audio spam sustained rate threshold (plays per second).
const AUDIO_SPAM_SUSTAINED_RATE: f64 = 6.0;
/// Minimum sustained plays / duration before applying the sustained rate check.
const AUDIO_SPAM_MIN_SUSTAINED_PLAYS: usize = 12;
const AUDIO_SPAM_MIN_SUSTAINED_SECS: f64 = 1.5;
/// Periodic tick stride for mid-sweep skinning/matrix sampling.
const MATRIX_AUDIT_STRIDE: usize = 30;
/// Pure simulation step warning threshold (microseconds per 60 Hz tick).
const PERF_SIM_WARN_US: f64 = 8_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QcFinding {
    pub severity: Severity,
    pub category: String, // "load" | "physics" | "trigger" | "secret" | "skinning" | "audio" | "climbing" | "boss" | "perf" | "visual" | "replay"
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimPoi {
    pub tag: String, // e.g. "secret", "cage", "boss", "matuvu", "climb"
    pub label: String,
    pub pos: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimLevelReport {
    pub level: String,
    pub load_ms: f64,
    pub step_ms_total: f64,
    pub pure_sim_us: f64,
    pub ticks: usize,
    pub actors_total: usize,
    pub actors_active: usize,
    pub main_actor_name: Option<String>,
    pub spawn_pos: Option<[f32; 3]>,
    pub final_pos: Option<[f32; 3]>,
    pub fell_into_void: bool,
    pub nan_actors: usize,
    pub stretched_actors: usize,
    pub expected_cages: usize,
    pub found_cages: usize,
    pub expected_matuvus: usize,
    pub found_matuvus: usize,
    pub expected_tribelles: usize,
    pub found_tribelles: usize,
    pub expected_secrets: usize,
    pub found_secrets: usize,
    pub climb_surfaces: usize,
    pub degenerate_climb_surfaces: usize,
    pub sound_commands_total: usize,
    pub sound_spam_events: Vec<String>,
    pub missing_sound_banks: Vec<String>,
    pub unresolved_sound_events: usize,
    pub changemap_triggered: Option<String>,
    pub pois: Vec<SimPoi>,
    pub findings: Vec<QcFinding>,
}

/// Resolves a CLI level selector (`"all"`, `""`, or comma-separated level names
/// like `"tower_40,menu_20,wood_10"`) against the levels available in `data`.
///
/// For `"all"` / empty input, emits all campaign stages in canonical play order
/// (`r3_sim::campaign::all_stages()` intersected with `data.levels`), followed
/// by any remaining playable/bonus entries in `data.levels` (case-insensitively
/// deduplicated, skipping `fix` / non-level sentinel entries).
#[allow(dead_code)]
pub fn resolve_level_list(data: &GameData, spec: &str) -> Vec<String> {
    let trimmed = spec.trim();
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
        // 1. Canonical campaign order first.
        for stage in campaign::all_stages() {
            if let Some(actual) = data
                .levels
                .iter()
                .find(|l| !is_non_level_entry(l) && l.eq_ignore_ascii_case(stage.id))
            {
                let key = actual.to_ascii_lowercase();
                if seen.insert(key) {
                    out.push(actual.clone());
                }
            }
        }
        // 2. Remaining playable/bonus levels in `data.levels` order.
        for level in &data.levels {
            if is_non_level_entry(level) {
                continue;
            }
            let key = level.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(level.clone());
            }
        }
        return out;
    }

    for token in trimmed.split(',') {
        let item = token.trim();
        if item.is_empty() {
            continue;
        }
        let key = item.to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        if let Some(actual) = data.levels.iter().find(|l| l.eq_ignore_ascii_case(item)) {
            out.push(actual.clone());
        } else {
            out.push(item.to_owned());
        }
    }
    out
}

/// Runs the full headless CPU simulation audit on `level_name` for `ticks`
/// fixed 60 Hz steps, reusing the global cached `FIXE.HXC` bank.
#[allow(dead_code)]
pub fn audit_level_sim(
    data: &GameData,
    level_name: &str,
    ticks: usize,
) -> Result<SimLevelReport, String> {
    audit_level_sim_with_fix(data, None, None, level_name, ticks)
}

/// Runs the full headless CPU simulation audit on `level_name`, optionally
/// cross-checking against a pre-loaded [`Fix`] and cloning a pre-parsed
/// `FIXE.HXC` [`SoundBank`] so sweeping all 50 levels parses `FIXE.HXC` once.
#[allow(dead_code)]
pub fn audit_level_sim_with_fix(
    data: &GameData,
    fix: Option<&Fix>,
    fixe_bank: Option<&SoundBank>,
    level_name: &str,
    ticks: usize,
) -> Result<SimLevelReport, String> {
    let mut findings: Vec<QcFinding> = Vec::new();
    let mut missing_sound_banks: Vec<String> = Vec::new();

    // -----------------------------------------------------------------------
    // 1. Load & Parse Integrity
    // -----------------------------------------------------------------------
    let load_t0 = Instant::now();
    let level = Level::load(&data.dir, level_name)
        .map_err(|e| format!("{level_name}: Level::load failed: {e}"))?;

    if let Some(cached_fix) = fix {
        if cached_fix.textures.len() != level.fix.textures.len()
            || cached_fix.levels.len() != level.fix.levels.len()
        {
            findings.push(QcFinding {
                severity: Severity::Warn,
                category: "load".to_owned(),
                message: format!(
                    "Cached fix.lvl mismatch: textures {} vs {}, levels {} vs {}",
                    cached_fix.textures.len(),
                    level.fix.textures.len(),
                    cached_fix.levels.len(),
                    level.fix.levels.len(),
                ),
                pos: None,
            });
        }
    }

    let geo = StaticGeometry::read(&level)
        .map_err(|e| format!("{level_name}: StaticGeometry::read failed: {e}"))?;
    let collision_data = Collision::read(&level)
        .map_err(|e| format!("{level_name}: Collision::read failed: {e}"))?;
    let ai = Arc::new(
        Ai::read(&level).map_err(|e| format!("{level_name}: Ai::read failed: {e}"))?,
    );
    let characters = Characters::read(&level)
        .map_err(|e| format!("{level_name}: Characters::read failed: {e}"))?;
    let mut world = World::new(&level, ai, &characters);

    if geo.instances.is_empty() {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "load".to_owned(),
            message: "StaticGeometry contains 0 instances".to_owned(),
            pos: None,
        });
    }
    if world.actors.is_empty() {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: "load".to_owned(),
            message: "World initialized with 0 actors".to_owned(),
            pos: None,
        });
    }

    // Load DARE sound bank (`FIXE.HXC` cached + `<level_name>.HXC` + `trans/<level_name>.HXC`).
    let mut sound_bank = load_level_sound_bank(
        &data.dir,
        level_name,
        fixe_bank,
        &mut missing_sound_banks,
        &mut findings,
    );
    let had_non_fixe_bank = sound_bank
        .loaded_files
        .iter()
        .any(|f| !f.eq_ignore_ascii_case("FIXE.HXC"));
    sync_sound_bank_info(&mut world, &sound_bank);

    let load_ms = load_t0.elapsed().as_secs_f64() * 1000.0;

    // -----------------------------------------------------------------------
    // 2. World Bounds & Collision / Climbing Surface Audit
    // -----------------------------------------------------------------------
    let (world_bounds, nonfinite_geo_verts) = compute_world_bounds(&geo, &collision_data);
    if nonfinite_geo_verts > 0 {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: "physics".to_owned(),
            message: format!(
                "Found {nonfinite_geo_verts} non-finite vertex position(s) in static/collision geometry"
            ),
            pos: None,
        });
    }

    let stage_info = campaign::find_stage(level_name);
    let canonical_stage_id = stage_info.map_or(level_name, |(_, _, st)| st.id);
    let is_playable_campaign = stage_info.is_some_and(|(_, _, st)| st.playable);
    let is_non_rayman_map = campaign::is_return_to_menu_map(level_name)
        || stage_info.is_some_and(|(_, _, st)| !st.playable);

    if is_playable_campaign && world.collision.triangle_count() == 0 {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: "physics".to_owned(),
            message: "CollisionWorld has 0 triangles in playable campaign stage".to_owned(),
            pos: None,
        });
    }

    let climb_audit = audit_climb_surfaces(&collision_data);
    if let Some(finding) = classify_climb_audit(&climb_audit) {
        findings.push(finding);
    }

    // -----------------------------------------------------------------------
    // 3. Initial Collectible, Secret & Boss Inventory
    // -----------------------------------------------------------------------
    let expected_cages = stage_info.map_or(0, |(_, _, st)| usize::from(st.cages));
    let expected_matuvus = stage_info.map_or(0, |(_, _, st)| usize::from(st.matuvus));
    let expected_tribelles = stage_info.map_or(0, |(_, _, st)| usize::from(st.tribelles));
    let expected_secrets = stage_info.map_or(0, |(_, _, st)| usize::from(st.secrets));
    let stage_expects_cages = stage_info.map(|(_, _, st)| st.cages > 0);

    let mut cage_ids: Vec<ActorId> = Vec::new();
    let mut matuvu_ids: Vec<ActorId> = Vec::new();
    let mut tribelle_ids: Vec<ActorId> = Vec::new();
    let mut secret_triggers: Vec<(&'static str, ActorId)> = Vec::new();
    let mut secret_keys: HashSet<&'static str> = HashSet::new();
    let mut boss_ids: Vec<(&'static str, ActorId)> = Vec::new();

    collect_level_entities(
        &world,
        canonical_stage_id,
        stage_expects_cages,
        &mut cage_ids,
        &mut matuvu_ids,
        &mut tribelle_ids,
        &mut secret_triggers,
        &mut secret_keys,
        &mut boss_ids,
    );

    // -----------------------------------------------------------------------
    // 4. Simulation Sweep + Audio Drain + Teleport / Void / Skinning Checks
    // -----------------------------------------------------------------------
    let mut spawn_pos: Option<[f32; 3]> = None;
    let mut prev_main_pos: Option<Vec3> = None;
    let mut fell_into_void = false;
    let mut reported_main_nan = false;
    let mut teleport_warnings = 0usize;
    let mut changemap_triggered: Option<String> = None;

    if let Some(mid) = world.main_actor {
        let p = world.actors[mid].position();
        if p.is_finite() {
            spawn_pos = Some(p.to_array());
            prev_main_pos = Some(p);
        } else {
            reported_main_nan = true;
            findings.push(QcFinding {
                severity: Severity::Fail,
                category: "physics".to_owned(),
                message: format!(
                    "Main actor '{}' spawned at non-finite position {:?}",
                    world.actors[mid].name,
                    p.to_array()
                ),
                pos: None,
            });
        }
    }

    let mut sound_commands_total = 0usize;
    let mut play_ticks_by_key: HashMap<(Option<ActorId>, u32), Vec<usize>> = HashMap::new();
    let mut unresolved_event_ids: BTreeSet<u32> = BTreeSet::new();

    let mut nan_actor_ids: HashSet<ActorId> = HashSet::new();
    let mut stretched_actor_ids: HashSet<ActorId> = HashSet::new();

    let mut step_duration = Duration::ZERO;

    if ticks == 0 {
        audit_actor_transforms(
            &world,
            0,
            &mut nan_actor_ids,
            &mut stretched_actor_ids,
            &mut findings,
        );
    }

    for tick in 0..ticks {
        let was_scripted = world.cinemascope || world.is_camera_scripted();
        let prev_main = world.main_actor;

        let step_t0 = Instant::now();
        world.step(SIM_DT);
        step_duration += step_t0.elapsed();

        if changemap_triggered.is_none() {
            if let Some(ref target) = world.game_flow.pending_map {
                changemap_triggered = Some(target.clone());
            }
        }

        // Drain audio commands every tick so audio spam and dynamic LoadBank calls are observed.
        let cmds = world.take_sound_commands();
        sound_commands_total += cmds.len();
        for cmd in cmds {
            match cmd {
                SoundCommand::LoadBank(bank_name) => {
                    let stem = strip_hxc_suffix(&bank_name);
                    let target_label = format!("{stem}.HXC");
                    let already_loaded = sound_bank
                        .loaded_files
                        .iter()
                        .any(|f| f.eq_ignore_ascii_case(&target_label));
                    if !already_loaded {
                        match sound_bank.merge_named_bank(&data.dir, stem) {
                            Ok(n) if n > 0 => {
                                sync_sound_bank_info(&mut world, &sound_bank);
                            }
                            Ok(_) => {
                                push_unique_ci(&mut missing_sound_banks, bank_name.clone());
                                findings.push(QcFinding {
                                    severity: Severity::Warn,
                                    category: "audio".to_owned(),
                                    message: format!(
                                        "Script requested missing sound bank '{bank_name}' at tick {tick}"
                                    ),
                                    pos: None,
                                });
                            }
                            Err(e) => {
                                push_unique_ci(&mut missing_sound_banks, bank_name.clone());
                                findings.push(QcFinding {
                                    severity: Severity::Fail,
                                    category: "audio".to_owned(),
                                    message: format!(
                                        "Failed to parse dynamic sound bank '{bank_name}': {e}"
                                    ),
                                    pos: None,
                                });
                            }
                        }
                    }
                }
                SoundCommand::Play { event_id, actor, .. } => {
                    let ev_info = sound_bank.event(event_id);
                    if ev_info.is_none() {
                        unresolved_event_ids.insert(event_id);
                    }
                    let is_stop = ev_info.is_some_and(|e| e.action == EventAction::Stop);
                    if !is_stop {
                        play_ticks_by_key.entry((actor, event_id)).or_default().push(tick);
                    }
                }
                _ => {}
            }
        }

        // Track main actor bounds, NaN safety, void drops, and unexpected teleports.
        if let Some(mid) = world.main_actor {
            let actor = &world.actors[mid];
            let pos = actor.position();
            if !pos.is_finite() {
                if !reported_main_nan {
                    reported_main_nan = true;
                    findings.push(QcFinding {
                        severity: Severity::Fail,
                        category: "physics".to_owned(),
                        message: format!(
                            "Main actor '{}' became non-finite at tick {tick}: {:?}",
                            actor.name,
                            pos.to_array()
                        ),
                        pos: None,
                    });
                }
            } else {
                if spawn_pos.is_none() {
                    spawn_pos = Some(pos.to_array());
                }
                let is_scripted_now = world.cinemascope || world.is_camera_scripted();
                if prev_main == Some(mid)
                    && tick > 1
                    && !was_scripted
                    && !is_scripted_now
                {
                    if let Some(prev) = prev_main_pos {
                        let jump = pos.distance(prev);
                        if jump > TELEPORT_WARN_DIST && teleport_warnings < 5 {
                            teleport_warnings += 1;
                            findings.push(QcFinding {
                                severity: Severity::Warn,
                                category: "physics".to_owned(),
                                message: format!(
                                    "Main actor '{}' teleported {jump:.1}u in a single non-cutscene tick ({tick}): [{:.1}, {:.1}, {:.1}] -> [{:.1}, {:.1}, {:.1}]",
                                    actor.name, prev.x, prev.y, prev.z, pos.x, pos.y, pos.z
                                ),
                                pos: Some(pos.to_array()),
                            });
                        }
                    }
                }
                prev_main_pos = Some(pos);

                if !world.cinemascope && should_check_main_actor_void(&world, mid) {
                    if let Some((wmin, _)) = world_bounds {
                        if pos.z < wmin.z - VOID_DROP_MARGIN {
                            fell_into_void = true;
                        }
                    }
                }
            }
        }

        // Periodic + final-tick transform & channel-override sanity sampling.
        if (tick + 1) % MATRIX_AUDIT_STRIDE == 0 || tick + 1 == ticks {
            audit_actor_transforms(
                &world,
                tick + 1,
                &mut nan_actor_ids,
                &mut stretched_actor_ids,
                &mut findings,
            );
        }
    }

    let step_ms_total = step_duration.as_secs_f64() * 1000.0;
    let pure_sim_us = if ticks > 0 {
        (step_duration.as_secs_f64() * 1_000_000.0) / (ticks as f64)
    } else {
        0.0
    };

    if pure_sim_us > PERF_SIM_WARN_US {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "perf".to_owned(),
            message: format!(
                "Slow headless simulation: {pure_sim_us:.1} us/tick (threshold {PERF_SIM_WARN_US:.0} us)"
            ),
            pos: None,
        });
    }

    // -----------------------------------------------------------------------
    // 5. Post-Step Main Actor, Void & Bounds Verification
    // -----------------------------------------------------------------------
    let main_actor_name = world
        .main_actor
        .and_then(|id| world.actors.get(id))
        .map(|a| a.name.clone());

    let final_pos = world.main_actor.and_then(|id| {
        let p = world.actors[id].position();
        p.is_finite().then_some(p.to_array())
    });

    if world.main_actor.is_none() && spawn_pos.is_none() {
        if is_playable_campaign && !is_non_rayman_map {
            findings.push(QcFinding {
                severity: Severity::Fail,
                category: "physics".to_owned(),
                message: "No main_actor found in playable campaign stage".to_owned(),
                pos: None,
            });
        } else {
            findings.push(QcFinding {
                severity: Severity::Info,
                category: "physics".to_owned(),
                message: "Map has no main_actor (menu/credits/non-Rayman map)".to_owned(),
                pos: None,
            });
        }
    }

    if fell_into_void {
        let main_active = world
            .main_actor
            .is_some_and(|id| should_check_main_actor_void(&world, id));
        let min_z_text = world_bounds
            .map(|(lo, _)| format!("{:.1}", lo.z - VOID_DROP_MARGIN))
            .unwrap_or_else(|| "N/A".to_owned());
        findings.push(QcFinding {
            severity: if main_active { Severity::Fail } else { Severity::Warn },
            category: "physics".to_owned(),
            message: format!(
                "Main actor dropped below void threshold z < {min_z_text} (final_pos={final_pos:?})"
            ),
            pos: final_pos,
        });
    }

    // -----------------------------------------------------------------------
    // 6. Collectible, Secret & Boss Counts + Bounds + POI Extraction
    // -----------------------------------------------------------------------
    // Re-check for any actors that activated during the sim sweep.
    collect_level_entities(
        &world,
        canonical_stage_id,
        stage_expects_cages,
        &mut cage_ids,
        &mut matuvu_ids,
        &mut tribelle_ids,
        &mut secret_triggers,
        &mut secret_keys,
        &mut boss_ids,
    );

    let found_cages = cage_ids.len();
    let found_matuvus = matuvu_ids.len();
    let found_tribelles = tribelle_ids.len();
    let found_secrets = secret_keys.len();

    check_expected_count(
        "trigger",
        "cages",
        expected_cages,
        found_cages,
        &mut findings,
    );
    check_expected_count(
        "trigger",
        "matuvus",
        expected_matuvus,
        found_matuvus,
        &mut findings,
    );
    check_expected_count(
        "trigger",
        "tribelles",
        expected_tribelles,
        found_tribelles,
        &mut findings,
    );
    check_expected_count(
        "secret",
        "secrets",
        expected_secrets,
        found_secrets,
        &mut findings,
    );

    for &aid in &cage_ids {
        verify_entity_bounds(&world.actors[aid], "trigger", "cage", world_bounds, false, &mut findings);
    }
    for &aid in &matuvu_ids {
        verify_entity_bounds(&world.actors[aid], "trigger", "matuvu", world_bounds, false, &mut findings);
    }
    for &aid in &tribelle_ids {
        verify_entity_bounds(&world.actors[aid], "trigger", "tribelle", world_bounds, false, &mut findings);
    }
    for &(skey, aid) in &secret_triggers {
        let actor = &world.actors[aid];
        let is_ctrl = is_invisible_secret_controller(actor.model.as_deref().unwrap_or(""));
        verify_entity_bounds(actor, "secret", skey, world_bounds, is_ctrl, &mut findings);
    }
    for &(bname, aid) in &boss_ids {
        verify_entity_bounds(&world.actors[aid], "boss", bname, world_bounds, false, &mut findings);
    }

    let pois = build_pois(
        &world,
        &secret_triggers,
        &cage_ids,
        &boss_ids,
        &matuvu_ids,
        &tribelle_ids,
        climb_audit.poi_pos,
    );

    // -----------------------------------------------------------------------
    // 7. Audio Spam & Unresolved Events Summary
    // -----------------------------------------------------------------------
    let mut sound_spam_events = Vec::new();
    let mut spam_entries: Vec<((Option<ActorId>, u32), Vec<usize>)> =
        play_ticks_by_key.into_iter().collect();
    spam_entries.sort_by_key(|((actor, ev), _)| (*ev, *actor));

    for ((actor_id, event_id), play_ticks) in spam_entries {
        if let Some((max_in_5s, rate_per_sec)) = detect_audio_spam(&play_ticks, ticks, SIM_DT) {
            let ev_name = sound_bank
                .event(event_id)
                .map(|e| e.name.as_str())
                .unwrap_or("<unresolved>");
            let (actor_label, actor_pos) = match actor_id.and_then(|id| world.actors.get(id)) {
                Some(a) => {
                    let p = a.position();
                    (a.name.as_str(), p.is_finite().then_some(p.to_array()))
                }
                None => ("global", None),
            };
            let entry = format!(
                "{ev_name} ({event_id:#010x}) on {actor_label}: {} plays ({rate_per_sec:.1}/s, max {max_in_5s}/5s)",
                play_ticks.len()
            );
            findings.push(QcFinding {
                severity: Severity::Warn,
                category: "audio".to_owned(),
                message: format!("Runaway audio spam: {entry}"),
                pos: actor_pos,
            });
            sound_spam_events.push(entry);
        }
    }

    // Re-filter unresolved events against the final bank in case a dynamic LoadBank merged later.
    unresolved_event_ids.retain(|id| sound_bank.event(*id).is_none());
    let unresolved_sound_events = unresolved_event_ids.len();

    let has_any_non_fixe_bank = had_non_fixe_bank
        || sound_bank
            .loaded_files
            .iter()
            .any(|f| !f.eq_ignore_ascii_case("FIXE.HXC"));
    if !has_any_non_fixe_bank && unresolved_sound_events > 0 && is_playable_campaign {
        push_unique_ci(&mut missing_sound_banks, format!("{level_name}.HXC"));
    }

    if unresolved_sound_events > 0 {
        let sample: Vec<String> = unresolved_event_ids
            .iter()
            .take(8)
            .map(|id| format!("{id:#010x}"))
            .collect();
        let suffix = if unresolved_sound_events > sample.len() {
            format!(" (+{} more)", unresolved_sound_events - sample.len())
        } else {
            String::new()
        };
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "audio".to_owned(),
            message: format!(
                "{unresolved_sound_events} played sound event ID(s) not found in loaded HXC banks: {}{suffix}",
                sample.join(", ")
            ),
            pos: None,
        });
    }

    missing_sound_banks.sort();

    let actors_total = world.actors.len();
    let actors_active = world
        .actors
        .iter()
        .filter(|a| a.active && !a.template)
        .count();

    Ok(SimLevelReport {
        level: level.name,
        load_ms,
        step_ms_total,
        pure_sim_us,
        ticks,
        actors_total,
        actors_active,
        main_actor_name,
        spawn_pos,
        final_pos,
        fell_into_void,
        nan_actors: nan_actor_ids.len(),
        stretched_actors: stretched_actor_ids.len(),
        expected_cages,
        found_cages,
        expected_matuvus,
        found_matuvus,
        expected_tribelles,
        found_tribelles,
        expected_secrets,
        found_secrets,
        climb_surfaces: climb_audit.total,
        degenerate_climb_surfaces: climb_audit.degenerate,
        sound_commands_total,
        sound_spam_events,
        missing_sound_banks,
        unresolved_sound_events,
        changemap_triggered,
        pois,
        findings,
    })
}

// ===========================================================================
// Internal Helpers
// ===========================================================================

fn is_non_level_entry(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("fix")
        || trimmed.eq_ignore_ascii_case("fixe")
        || trimmed.eq_ignore_ascii_case("transit")
        || trimmed.starts_with("__")
        || trimmed.contains('/')
        || trimmed.contains('\\')
}

fn strip_hxc_suffix(name: &str) -> &str {
    let trimmed = name.trim();
    if trimmed.len() > 4 && trimmed.as_bytes()[trimmed.len() - 4..].eq_ignore_ascii_case(b".hxc") {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    }
}

fn push_unique_ci(list: &mut Vec<String>, item: String) {
    if !list.iter().any(|existing| existing.eq_ignore_ascii_case(&item)) {
        list.push(item);
    }
}

fn load_level_sound_bank(
    data_dir: &std::path::Path,
    level_name: &str,
    fixe_bank: Option<&SoundBank>,
    missing_sound_banks: &mut Vec<String>,
    findings: &mut Vec<QcFinding>,
) -> SoundBank {
    if let Some(base) = fixe_bank {
        let mut bank = base.clone();
        if !level_name.eq_ignore_ascii_case("fix") && !level_name.eq_ignore_ascii_case("fixe") {
            if let Err(e) = bank.merge_named_bank(data_dir, level_name) {
                push_unique_ci(missing_sound_banks, format!("{level_name}.HXC"));
                findings.push(QcFinding {
                    severity: Severity::Fail,
                    category: "audio".to_owned(),
                    message: format!("Failed to parse sound bank for {level_name}: {e}"),
                    pos: None,
                });
            }
        }
        return bank;
    }

    match crate::audio::load_sound_bank_cached(data_dir, level_name) {
        Ok(bank) => bank,
        Err(e) => {
            push_unique_ci(missing_sound_banks, format!("{level_name}.HXC"));
            findings.push(QcFinding {
                severity: Severity::Warn,
                category: "audio".to_owned(),
                message: format!("Sound bank load error for {level_name}: {e}"),
                pos: None,
            });
            SoundBank::default()
        }
    }
}

fn sync_sound_bank_info(world: &mut World, bank: &SoundBank) {
    world.set_sound_bank_info(
        bank.stop_event_ids(),
        bank.ambiance_event_ids(),
        bank.jingle_event_ids(),
        bank.dialogue_event_ids(),
    );
}

fn compute_world_bounds(
    geo: &StaticGeometry,
    collision: &Collision,
) -> (Option<(Vec3, Vec3)>, usize) {
    let mut bounds: Option<(Vec3, Vec3)> = None;
    let mut nonfinite = 0usize;

    let mut expand = |p: Vec3| {
        if p.is_finite() {
            let (lo, hi) = bounds.get_or_insert((p, p));
            *lo = lo.min(p);
            *hi = hi.max(p);
        } else {
            nonfinite += 1;
        }
    };

    if let Some((lo, hi)) = geo.bounds() {
        expand(Vec3::from(lo));
        expand(Vec3::from(hi));
    }

    for inst in &collision.instances {
        let Some(mesh) = collision.meshes.get(&inst.mesh) else {
            continue;
        };
        let m = Mat4::from_cols_array_2d(&inst.transform);
        if !mat4_is_finite(&m) {
            for _ in 0..mesh.vertices.len().max(1) {
                expand(Vec3::NAN);
            }
            continue;
        }
        for &v in &mesh.vertices {
            expand(m.transform_point3(Vec3::from(v)));
        }
    }

    (bounds, nonfinite)
}

struct ClimbAudit {
    total: usize,
    degenerate: usize,
    nan_triangles: usize,
    first_bad_pos: Option<[f32; 3]>,
    poi_pos: Option<[f32; 3]>,
}

/// Returns true when a `main_actor` is physically active and visible on stage
/// (as opposed to an off-stage parked/hidden/frozen actor such as Rayman during
/// non-Rayman bonus minigames), so void-fall auditing only flags real falls.
fn is_void_check_eligible(
    active: bool,
    visible: bool,
    parked_hidden: bool,
    dynamics_enabled: bool,
) -> bool {
    active && visible && !parked_hidden && dynamics_enabled
}

fn should_check_main_actor_void(world: &World, id: ActorId) -> bool {
    let Some(actor) = world.actors.get(id) else {
        return false;
    };
    is_void_check_eligible(
        actor.active,
        actor.visible(),
        actor.is_parked_hidden(),
        world.dynamics_enabled(id),
    )
}

fn classify_climb_audit(climb_audit: &ClimbAudit) -> Option<QcFinding> {
    if climb_audit.nan_triangles > 0 {
        Some(QcFinding {
            severity: Severity::Fail,
            category: "climbing".to_owned(),
            message: format!(
                "{} climbable triangle(s) contain NaN/Inf vertices or normals (of {} total)",
                climb_audit.nan_triangles, climb_audit.total
            ),
            pos: climb_audit.first_bad_pos,
        })
    } else if climb_audit.degenerate > 0 {
        let all_degenerate = climb_audit.degenerate == climb_audit.total;
        let severity = if all_degenerate {
            Severity::Fail
        } else {
            Severity::Info
        };
        let message = if all_degenerate {
            format!(
                "{} degenerate zero-normal climbable triangle(s) (of {} total)",
                climb_audit.degenerate, climb_audit.total
            )
        } else {
            format!(
                "{} degenerate zero-normal climbable triangle(s) (of {} total; safely filtered by CollisionWorld::new)",
                climb_audit.degenerate, climb_audit.total
            )
        };
        Some(QcFinding {
            severity,
            category: "climbing".to_owned(),
            message,
            pos: climb_audit.first_bad_pos,
        })
    } else {
        None
    }
}

fn audit_climb_surfaces(collision: &Collision) -> ClimbAudit {
    let mut total = 0usize;
    let mut degenerate = 0usize;
    let mut nan_triangles = 0usize;
    let mut first_bad_pos: Option<[f32; 3]> = None;
    let mut best_poi: Option<(f32, Vec3)> = None;

    for inst in &collision.instances {
        let Some(mesh) = collision.meshes.get(&inst.mesh) else {
            continue;
        };
        let m = Mat4::from_cols_array_2d(&inst.transform);
        let m_finite = mat4_is_finite(&m);
        for group in &mesh.triangles {
            let Some(mat) = group.material.and_then(|p| collision.materials.get(&p)) else {
                continue;
            };
            let flags = mat.flags();
            if flags & col_flags::CLIMBABLE_WALL == 0 || flags & col_flags::NO_COLLISION != 0 {
                continue;
            }
            for (tri_idx, tri) in group.triangles.iter().enumerate() {
                total += 1;
                if !m_finite {
                    degenerate += 1;
                    nan_triangles += 1;
                    continue;
                }
                let (Some(&va), Some(&vb), Some(&vc)) = (
                    mesh.vertices.get(tri[0] as usize),
                    mesh.vertices.get(tri[1] as usize),
                    mesh.vertices.get(tri[2] as usize),
                ) else {
                    degenerate += 1;
                    continue;
                };
                let a = m.transform_point3(Vec3::from(va));
                let b = m.transform_point3(Vec3::from(vb));
                let c = m.transform_point3(Vec3::from(vc));
                let stored_norm_bad = group
                    .normals
                    .get(tri_idx)
                    .is_some_and(|n| !Vec3::from(*n).is_finite());
                if !a.is_finite() || !b.is_finite() || !c.is_finite() || stored_norm_bad {
                    degenerate += 1;
                    nan_triangles += 1;
                    if first_bad_pos.is_none() {
                        first_bad_pos = [a, b, c]
                            .into_iter()
                            .find(|v| v.is_finite())
                            .map(|v| v.to_array());
                    }
                    continue;
                }
                let cross = (b - a).cross(c - a);
                let double_area = cross.length();
                if !double_area.is_finite() || double_area < 1e-6 {
                    degenerate += 1;
                    if first_bad_pos.is_none() {
                        first_bad_pos = Some(((a + b + c) / 3.0).to_array());
                    }
                    continue;
                }
                let normal = cross / double_area;
                let center = (a + b + c) / 3.0;
                // Prefer valid vertical/angled climbable walls (`|n.z| < 0.92`) with largest area.
                let score = if normal.z.abs() < 0.92 {
                    double_area * 0.5
                } else {
                    double_area * 0.05
                };
                if best_poi.is_none_or(|(best_s, _)| score > best_s) {
                    best_poi = Some((score, center));
                }
            }
        }
    }

    ClimbAudit {
        total,
        degenerate,
        nan_triangles,
        first_bad_pos,
        poi_pos: best_poi.map(|(_, p)| p.to_array()),
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_level_entities(
    world: &World,
    stage_id: &str,
    stage_expects_cages: Option<bool>,
    cage_ids: &mut Vec<ActorId>,
    matuvu_ids: &mut Vec<ActorId>,
    tribelle_ids: &mut Vec<ActorId>,
    secret_triggers: &mut Vec<(&'static str, ActorId)>,
    secret_keys: &mut HashSet<&'static str>,
    boss_ids: &mut Vec<(&'static str, ActorId)>,
) {
    for (aid, actor) in world.actors.iter().enumerate() {
        if !actor.active || actor.template || actor.slot.is_some() {
            continue;
        }
        let model = actor.model.as_deref().unwrap_or("");

        if is_collectible_cage(actor, stage_expects_cages) && !cage_ids.contains(&aid) {
            cage_ids.push(aid);
        }
        if model.eq_ignore_ascii_case("NIK_mChameleon") && !matuvu_ids.contains(&aid) {
            matuvu_ids.push(aid);
        }
        if model.eq_ignore_ascii_case("NIK_mTribelle") && !tribelle_ids.contains(&aid) {
            tribelle_ids.push(aid);
        }
        if let Some(skey) = campaign::secret_key_for_trigger(stage_id, &actor.name) {
            secret_keys.insert(skey);
            if !secret_triggers.iter().any(|&(_, id)| id == aid) {
                secret_triggers.push((skey, aid));
            }
        }
        if let Some(bname) = boss_display_name(model, &actor.name) {
            if !boss_ids.iter().any(|&(_, id)| id == aid) {
                boss_ids.push((bname, aid));
            }
        }
    }
}

fn is_collectible_cage(actor: &Actor, stage_expects_cages: Option<bool>) -> bool {
    let Some(model) = actor.model.as_deref() else {
        return false;
    };
    if !campaign::is_cage_model(model) {
        return false;
    }
    if stage_expects_cages == Some(false)
        && matches!(model, "SET_mTeensy" | "SET_mTeensyGhost")
    {
        return false;
    }
    if model == "SET_mTeensyGhost" {
        let is_caged = actor
            .mind
            .as_ref()
            .and_then(|m| m.vars.first())
            .is_some_and(Value::truthy);
        if !is_caged {
            return false;
        }
    }
    true
}

fn is_invisible_secret_controller(model: &str) -> bool {
    model.eq_ignore_ascii_case("NIK_mGenSoundJingle")
        || model.eq_ignore_ascii_case("YAM_GenGratPonctuel")
        || model.eq_ignore_ascii_case("ODA_GenCamera")
        || model.eq_ignore_ascii_case("YAM_GenInterrupteurBox")
        || model.eq_ignore_ascii_case("NIK_mSpoAnimate")
}

fn check_expected_count(
    category: &str,
    label: &str,
    expected: usize,
    found: usize,
    findings: &mut Vec<QcFinding>,
) {
    if found < expected {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: category.to_owned(),
            message: format!("Expected {expected} {label}, found only {found}"),
            pos: None,
        });
    } else if expected > 0 && found > expected {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: category.to_owned(),
            message: format!("Expected {expected} {label}, found {found}"),
            pos: None,
        });
    }
}

fn verify_entity_bounds(
    actor: &Actor,
    category: &str,
    kind_label: &str,
    world_bounds: Option<(Vec3, Vec3)>,
    is_controller: bool,
    findings: &mut Vec<QcFinding>,
) {
    let pos = actor.position();
    if !pos.is_finite() {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: category.to_owned(),
            message: format!(
                "{kind_label} '{}' has non-finite position {:?}",
                actor.name,
                pos.to_array()
            ),
            pos: None,
        });
        return;
    }
    if pos.abs().max_element() > ABSURD_COORD_LIMIT {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: category.to_owned(),
            message: format!(
                "{kind_label} '{}' has extreme/phantom coordinates [{:.1}, {:.1}, {:.1}]",
                actor.name, pos.x, pos.y, pos.z
            ),
            pos: Some(pos.to_array()),
        });
        return;
    }
    if let Some((wmin, wmax)) = world_bounds {
        let margin = if is_controller {
            CONTROLLER_BOUNDS_MARGIN
        } else {
            COLLECTIBLE_BOUNDS_MARGIN
        };
        let lo = wmin - Vec3::splat(margin);
        let hi = wmax + Vec3::splat(margin);
        if pos.x < lo.x
            || pos.y < lo.y
            || pos.z < lo.z
            || pos.x > hi.x
            || pos.y > hi.y
            || pos.z > hi.z
        {
            findings.push(QcFinding {
                severity: Severity::Warn,
                category: category.to_owned(),
                message: format!(
                    "{kind_label} '{}' at [{:.1}, {:.1}, {:.1}] is outside world bounds [{:.1}..{:.1}, {:.1}..{:.1}, {:.1}..{:.1}] (+{margin:.0}u)",
                    actor.name, pos.x, pos.y, pos.z, wmin.x, wmax.x, wmin.y, wmax.y, wmin.z, wmax.z
                ),
                pos: Some(pos.to_array()),
            });
        }
    }
}

fn build_pois(
    world: &World,
    secret_triggers: &[(&'static str, ActorId)],
    cage_ids: &[ActorId],
    boss_ids: &[(&'static str, ActorId)],
    matuvu_ids: &[ActorId],
    tribelle_ids: &[ActorId],
    climb_poi: Option<[f32; 3]>,
) -> Vec<SimPoi> {
    let mut pois = Vec::new();

    // 1. First secret (prefer a visible physical actor over an invisible jingle controller).
    let chosen_secret = secret_triggers
        .iter()
        .copied()
        .find(|&(_, aid)| {
            let a = &world.actors[aid];
            a.position().is_finite()
                && a.visible()
                && !is_invisible_secret_controller(a.model.as_deref().unwrap_or(""))
        })
        .or_else(|| {
            secret_triggers
                .iter()
                .copied()
                .find(|&(_, aid)| world.actors[aid].position().is_finite())
        });
    if let Some((skey, aid)) = chosen_secret {
        let a = &world.actors[aid];
        pois.push(SimPoi {
            tag: "secret".to_owned(),
            label: format!("{skey} ({})", a.name),
            pos: a.position().to_array(),
        });
    }

    // 2. First cage (prefer visible).
    if let Some(&aid) = cage_ids
        .iter()
        .find(|&&id| world.actors[id].visible() && world.actors[id].position().is_finite())
        .or_else(|| cage_ids.iter().find(|&&id| world.actors[id].position().is_finite()))
    {
        let a = &world.actors[aid];
        pois.push(SimPoi {
            tag: "cage".to_owned(),
            label: a.name.clone(),
            pos: a.position().to_array(),
        });
    }

    // 3. First boss (prefer visible).
    if let Some(&(bname, aid)) = boss_ids
        .iter()
        .find(|&&(_, id)| world.actors[id].visible() && world.actors[id].position().is_finite())
        .or_else(|| boss_ids.iter().find(|&&(_, id)| world.actors[id].position().is_finite()))
    {
        let a = &world.actors[aid];
        pois.push(SimPoi {
            tag: "boss".to_owned(),
            label: format!("{bname} ({})", a.name),
            pos: a.position().to_array(),
        });
    }

    // 4. First Matuvu.
    if let Some(&aid) = matuvu_ids
        .iter()
        .find(|&&id| world.actors[id].visible() && world.actors[id].position().is_finite())
        .or_else(|| matuvu_ids.iter().find(|&&id| world.actors[id].position().is_finite()))
    {
        let a = &world.actors[aid];
        pois.push(SimPoi {
            tag: "matuvu".to_owned(),
            label: a.name.clone(),
            pos: a.position().to_array(),
        });
    }

    // 5. First Tribelle.
    if let Some(&aid) = tribelle_ids
        .iter()
        .find(|&&id| world.actors[id].visible() && world.actors[id].position().is_finite())
        .or_else(|| tribelle_ids.iter().find(|&&id| world.actors[id].position().is_finite()))
    {
        let a = &world.actors[aid];
        pois.push(SimPoi {
            tag: "tribelle".to_owned(),
            label: a.name.clone(),
            pos: a.position().to_array(),
        });
    }

    // 6. Largest valid climbable wall center.
    if let Some(pos) = climb_poi {
        pois.push(SimPoi {
            tag: "climb".to_owned(),
            label: "climbable_wall".to_owned(),
            pos,
        });
    }

    pois
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum MatrixIssue {
    NonFinite,
    ExtremeScale { max_scale: f32 },
    ExtremeAspect { min_scale: f32, max_scale: f32, ratio: f32 },
    ExtremeShear { max_dot: f32 },
}

fn mat4_is_finite(m: &Mat4) -> bool {
    m.x_axis.is_finite()
        && m.y_axis.is_finite()
        && m.z_axis.is_finite()
        && m.w_axis.is_finite()
}

fn inspect_matrix(m: &Mat4, check_stretch: bool) -> Option<MatrixIssue> {
    if !mat4_is_finite(m) {
        return Some(MatrixIssue::NonFinite);
    }
    if !check_stretch {
        return None;
    }
    let cx = m.x_axis.truncate();
    let cy = m.y_axis.truncate();
    let cz = m.z_axis.truncate();
    let sx = cx.length();
    let sy = cy.length();
    let sz = cz.length();
    let max_scale = sx.max(sy).max(sz);
    let min_scale = sx.min(sy).min(sz);
    if max_scale < 1e-4 {
        return None;
    }
    if max_scale > MAX_ACTOR_SCALE {
        return Some(MatrixIssue::ExtremeScale { max_scale });
    }
    if min_scale > 1e-6 {
        let ratio = max_scale / min_scale;
        if ratio > MAX_ACTOR_ASPECT {
            return Some(MatrixIssue::ExtremeAspect {
                min_scale,
                max_scale,
                ratio,
            });
        }
        let ux = cx / sx;
        let uy = cy / sy;
        let uz = cz / sz;
        let max_dot = ux
            .dot(uy)
            .abs()
            .max(uy.dot(uz).abs())
            .max(uz.dot(ux).abs());
        if max_dot > MAX_BASIS_SHEAR_DOT {
            return Some(MatrixIssue::ExtremeShear { max_dot });
        }
    }
    None
}

fn channel_override_is_finite(ov: &ChannelOverride) -> bool {
    ov.world_position.is_none_or(|p| p.is_finite())
        && ov.local_offset.is_finite()
        && ov.world_rotation.is_none_or(|r| {
            r.x_axis.is_finite() && r.y_axis.is_finite() && r.z_axis.is_finite()
        })
        && ov.extra_rotation.x_axis.is_finite()
        && ov.extra_rotation.y_axis.is_finite()
        && ov.extra_rotation.z_axis.is_finite()
        && ov.scale.is_none_or(|s| s.is_finite())
}

fn contains_any_ci(haystack: &str, needles: &[&str]) -> bool {
    let lower = haystack.to_ascii_lowercase();
    needles.iter().any(|n| lower.contains(n))
}

fn is_vfx_or_skybox_actor(actor: &Actor) -> bool {
    const PATTERNS: &[&str] = &[
        "skybox",
        "_sky",
        "sky_",
        "ciel",
        "cloud",
        "nuage",
        "fog",
        "brume",
        "water",
        "cascade",
        "waterfall",
        "shadow",
        "ombre",
        "vfx",
        "_fx",
        "fx_",
        "particle",
        "particule",
        "halo",
        "glow",
        "flare",
        "glare",
        "corona",
        "godray",
        "rayon",
        "laser",
        "beam",
        "shockwave",
        "lightning",
        "eclair",
        "foudre",
        "flame",
        "flamme",
        "smoke",
        "fumee",
        "steam",
        "vapeur",
        "explo",
        "splash",
        "ripple",
        "bubble",
        "bulle",
        "billboard",
        "sprite",
        "decal",
        "camera",
        "stdcamer",
        "director",
        "globalactormodel",
        "gensound",
        "gengrat",
        "gencamera",
        "genarrival",
        "interrupteurbox",
        "trigchrono",
        "bonusinterface",
        "refblob",
    ];
    if contains_any_ci(&actor.name, PATTERNS) {
        return true;
    }
    if actor
        .model
        .as_deref()
        .is_some_and(|m| contains_any_ci(m, PATTERNS))
    {
        return true;
    }
    if actor
        .family
        .as_deref()
        .is_some_and(|f| contains_any_ci(f, PATTERNS))
    {
        return true;
    }
    false
}

fn audit_actor_transforms(
    world: &World,
    tick: usize,
    nan_actor_ids: &mut HashSet<ActorId>,
    stretched_actor_ids: &mut HashSet<ActorId>,
    findings: &mut Vec<QcFinding>,
) {
    for (aid, actor) in world.actors.iter().enumerate() {
        if !actor.active || actor.template {
            continue;
        }
        let visible = actor.visible();
        let check_stretch = visible && !is_vfx_or_skybox_actor(actor);
        let rt = actor.render_transform();

        if let Some(issue) = inspect_matrix(&rt, check_stretch) {
            record_matrix_issue(
                aid,
                actor,
                tick,
                None,
                issue,
                nan_actor_ids,
                stretched_actor_ids,
                findings,
            );
        }

        if visible && !actor.channel_overrides.is_empty() {
            let mut channels: Vec<i16> = actor.channel_overrides.keys().copied().collect();
            channels.sort_unstable();
            for ch in channels {
                if let Some(ov) = actor.channel_overrides.get(&ch) {
                    if !channel_override_is_finite(ov) {
                        record_matrix_issue(
                            aid,
                            actor,
                            tick,
                            Some(ch),
                            MatrixIssue::NonFinite,
                            nan_actor_ids,
                            stretched_actor_ids,
                            findings,
                        );
                        continue;
                    }
                }
                if let Some(ch_mat) = world.channel_transform(aid, ch) {
                    if let Some(issue) = inspect_matrix(&ch_mat, check_stretch) {
                        record_matrix_issue(
                            aid,
                            actor,
                            tick,
                            Some(ch),
                            issue,
                            nan_actor_ids,
                            stretched_actor_ids,
                            findings,
                        );
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn record_matrix_issue(
    aid: ActorId,
    actor: &Actor,
    tick: usize,
    channel: Option<i16>,
    issue: MatrixIssue,
    nan_actor_ids: &mut HashSet<ActorId>,
    stretched_actor_ids: &mut HashSet<ActorId>,
    findings: &mut Vec<QcFinding>,
) {
    let target_label = match channel {
        Some(ch) => format!("actor '{}' channel {ch}", actor.name),
        None => format!("actor '{}'", actor.name),
    };
    let pos = actor.position();
    let pos_opt = pos.is_finite().then_some(pos.to_array());

    match issue {
        MatrixIssue::NonFinite => {
            if nan_actor_ids.insert(aid) {
                findings.push(QcFinding {
                    severity: Severity::Fail,
                    category: "skinning".to_owned(),
                    message: format!("Non-finite transform matrix on {target_label} at tick {tick}"),
                    pos: pos_opt,
                });
            }
        }
        MatrixIssue::ExtremeScale { max_scale } => {
            if stretched_actor_ids.insert(aid) {
                findings.push(QcFinding {
                    severity: Severity::Warn,
                    category: "skinning".to_owned(),
                    message: format!(
                        "Extreme scale ({max_scale:.2}x > {MAX_ACTOR_SCALE:.0}x) on {target_label} at tick {tick}"
                    ),
                    pos: pos_opt,
                });
            }
        }
        MatrixIssue::ExtremeAspect {
            min_scale,
            max_scale,
            ratio,
        } => {
            if stretched_actor_ids.insert(aid) {
                findings.push(QcFinding {
                    severity: Severity::Warn,
                    category: "skinning".to_owned(),
                    message: format!(
                        "Extreme stretch aspect ratio ({ratio:.2}x; min={min_scale:.3}, max={max_scale:.3}) on {target_label} at tick {tick}"
                    ),
                    pos: pos_opt,
                });
            }
        }
        MatrixIssue::ExtremeShear { max_dot } => {
            if stretched_actor_ids.insert(aid) {
                findings.push(QcFinding {
                    severity: Severity::Warn,
                    category: "skinning".to_owned(),
                    message: format!(
                        "Extreme basis shear (max |dot|={max_dot:.3} > {MAX_BASIS_SHEAR_DOT:.2}) on {target_label} at tick {tick}"
                    ),
                    pos: pos_opt,
                });
            }
        }
    }
}

/// Detects runaway audio spam from sorted play-tick indices.
///
/// Returns `Some((max_in_5s_window, sustained_rate_per_sec))` when either:
/// - `>= 25` plays occur inside any 5-second sliding window, or
/// - `>= 6.0` plays/sec are sustained across at least 1.5 seconds and 12 plays.
fn detect_audio_spam(
    play_ticks: &[usize],
    total_ticks: usize,
    dt: f32,
) -> Option<(usize, f64)> {
    if play_ticks.is_empty() || total_ticks == 0 || dt <= 0.0 {
        return None;
    }
    let window_ticks = ((5.0 / dt).round() as usize).max(1);
    let mut left = 0usize;
    let mut max_in_5s = 0usize;
    for right in 0..play_ticks.len() {
        while play_ticks[right].saturating_sub(play_ticks[left]) >= window_ticks {
            left += 1;
        }
        max_in_5s = max_in_5s.max(right - left + 1);
    }

    let sim_secs = (total_ticks as f64) * (dt as f64);
    let rate_per_sec = if sim_secs > 0.0 {
        (play_ticks.len() as f64) / sim_secs
    } else {
        0.0
    };

    let burst_spam = max_in_5s >= AUDIO_SPAM_5S_COUNT;
    let sustained_spam = play_ticks.len() >= AUDIO_SPAM_MIN_SUSTAINED_PLAYS
        && sim_secs + 1e-5 >= AUDIO_SPAM_MIN_SUSTAINED_SECS
        && rate_per_sec + 1e-5 >= AUDIO_SPAM_SUSTAINED_RATE;

    if burst_spam || sustained_spam {
        Some((max_in_5s, rate_per_sec))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn synthetic_game_data(levels: Vec<&str>) -> GameData {
        GameData {
            dir: PathBuf::from("/nonexistent"),
            archives: Vec::new(),
            tex32_archives: Vec::new(),
            tex32_index: Arc::new(HashMap::new()),
            levels: levels.into_iter().map(str::to_owned).collect(),
        }
    }

    #[test]
    fn severity_ordering_and_lowercase_serde() {
        assert!(Severity::Info < Severity::Warn);
        assert!(Severity::Warn < Severity::Fail);
        assert!(Severity::Info < Severity::Fail);

        assert_eq!(serde_json::to_string(&Severity::Info).unwrap(), "\"info\"");
        assert_eq!(serde_json::to_string(&Severity::Warn).unwrap(), "\"warn\"");
        assert_eq!(serde_json::to_string(&Severity::Fail).unwrap(), "\"fail\"");

        assert_eq!(
            serde_json::from_str::<Severity>("\"info\"").unwrap(),
            Severity::Info
        );
        assert_eq!(
            serde_json::from_str::<Severity>("\"warn\"").unwrap(),
            Severity::Warn
        );
        assert_eq!(
            serde_json::from_str::<Severity>("\"fail\"").unwrap(),
            Severity::Fail
        );
    }

    #[test]
    fn sim_level_report_and_finding_json_roundtrip() {
        let report = SimLevelReport {
            level: "Tower_40".to_owned(),
            load_ms: 42.5,
            step_ms_total: 18.25,
            pure_sim_us: 60.83,
            ticks: 300,
            actors_total: 145,
            actors_active: 88,
            main_actor_name: Some("Rayman".to_owned()),
            spawn_pos: Some([10.0, -20.5, 4.25]),
            final_pos: Some([10.0, -20.5, 4.25]),
            fell_into_void: false,
            nan_actors: 0,
            stretched_actors: 1,
            expected_cages: 0,
            found_cages: 0,
            expected_matuvus: 1,
            found_matuvus: 1,
            expected_tribelles: 0,
            found_tribelles: 0,
            expected_secrets: 1,
            found_secrets: 1,
            climb_surfaces: 12,
            degenerate_climb_surfaces: 0,
            sound_commands_total: 19,
            sound_spam_events: vec!["Play_Test (0x00010002) on Foo: 30 plays (6.0/s, max 30/5s)".to_owned()],
            missing_sound_banks: vec!["BONUS.HXC".to_owned()],
            unresolved_sound_events: 1,
            changemap_triggered: Some("lept_15".to_owned()),
            pois: vec![SimPoi {
                tag: "boss".to_owned(),
                label: "Reflux (YAM_mRefluxTow40_I1)".to_owned(),
                pos: [100.0, 200.0, 30.0],
            }],
            findings: vec![
                QcFinding {
                    severity: Severity::Warn,
                    category: "audio".to_owned(),
                    message: "Runaway audio spam".to_owned(),
                    pos: None,
                },
                QcFinding {
                    severity: Severity::Fail,
                    category: "skinning".to_owned(),
                    message: "Non-finite matrix".to_owned(),
                    pos: Some([1.0, 2.0, 3.0]),
                },
            ],
        };

        let json = serde_json::to_string(&report).expect("serialize SimLevelReport");
        // Verify `skip_serializing_if = "Option::is_none"` omits `"pos"` on the first finding.
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse generic JSON");
        assert!(value["findings"][0].get("pos").is_none());
        assert!(value["findings"][1].get("pos").is_some());

        let decoded: SimLevelReport =
            serde_json::from_str(&json).expect("deserialize SimLevelReport");
        assert_eq!(decoded.level, "Tower_40");
        assert_eq!(decoded.ticks, 300);
        assert_eq!(decoded.main_actor_name.as_deref(), Some("Rayman"));
        assert_eq!(decoded.spawn_pos, Some([10.0, -20.5, 4.25]));
        assert_eq!(decoded.changemap_triggered.as_deref(), Some("lept_15"));
        assert_eq!(decoded.pois.len(), 1);
        assert_eq!(decoded.pois[0].tag, "boss");
        assert_eq!(decoded.findings.len(), 2);
        assert_eq!(decoded.findings[0].severity, Severity::Warn);
        assert_eq!(decoded.findings[0].pos, None);
        assert_eq!(decoded.findings[1].severity, Severity::Fail);
        assert_eq!(decoded.findings[1].pos, Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn audio_spam_threshold_logic() {
        // 24 plays over 5s (300 ticks @ 60 Hz) -> below both 25/5s and 6/s thresholds.
        let ok_ticks: Vec<usize> = (0..24).map(|i| i * 12).collect();
        assert_eq!(detect_audio_spam(&ok_ticks, 300, SIM_DT), None);

        // Exactly 25 plays within 5s -> triggers 25-in-5s threshold.
        let burst_25: Vec<usize> = (0..25).map(|i| i * 11).collect();
        let res = detect_audio_spam(&burst_25, 300, SIM_DT).expect("25 in 5s must flag spam");
        assert_eq!(res.0, 25);

        // 25 plays clustered in a 5s window inside a longer 10s sweep -> still caught!
        let clustered: Vec<usize> = (0..25).map(|i| 100 + i * 10).collect();
        let res = detect_audio_spam(&clustered, 600, SIM_DT)
            .expect("25 plays inside 5s window of 10s run must flag spam");
        assert_eq!(res.0, 25);

        // 18 plays in 3s (180 ticks) = 6.0/sec sustained -> triggers sustained rate check.
        let sustained: Vec<usize> = (0..18).map(|i| i * 10).collect();
        let res = detect_audio_spam(&sustained, 180, SIM_DT)
            .expect("6.0/s sustained over 3s must flag spam");
        assert!((res.1 - 6.0).abs() < 1e-6);

        // Short 0.5s run with 5 plays -> too short for sustained rate and < 25 burst.
        let short_burst: Vec<usize> = vec![0, 5, 10, 15, 20];
        assert_eq!(detect_audio_spam(&short_burst, 30, SIM_DT), None);
    }

    #[test]
    fn resolve_level_list_all_canonical_order_and_csv() {
        let data = synthetic_game_data(vec![
            "fix",
            "FIXE",
            "",
            "__dev_playground",
            "snipe_00",
            "Tower_40",
            "WOOD_10",
            "wood_10",
            "intro_10",
            "ballmap",
            "transit",
        ]);

        // "all" and "" emit campaign stages in canonical order first, then bonus levels,
        // skipping non-level entries and deduplicating case-insensitively.
        let all = resolve_level_list(&data, "all");
        assert_eq!(
            all,
            vec!["intro_10", "WOOD_10", "Tower_40", "snipe_00", "ballmap"]
        );
        assert_eq!(resolve_level_list(&data, "  "), all);

        // Comma-separated list preserves order, canonicalizes matching names,
        // deduplicates case-insensitively, and passes explicit unknown names through.
        let csv = resolve_level_list(&data, "tower_40, menu_20, wood_10, TOWER_40, ");
        assert_eq!(csv, vec!["Tower_40", "menu_20", "WOOD_10"]);
    }

    #[test]
    fn matrix_sanity_detects_nan_stretch_and_shear() {
        let normal = Mat4::from_scale(Vec3::new(1.5, 1.5, 1.5));
        assert_eq!(inspect_matrix(&normal, true), None);

        let collapsed = Mat4::from_scale(Vec3::ZERO);
        assert_eq!(inspect_matrix(&collapsed, true), None);

        let nan_mat = Mat4::from_translation(Vec3::new(f32::NAN, 0.0, 0.0));
        assert_eq!(inspect_matrix(&nan_mat, false), Some(MatrixIssue::NonFinite));

        let huge_scale = Mat4::from_scale(Vec3::splat(60.0));
        assert!(matches!(
            inspect_matrix(&huge_scale, true),
            Some(MatrixIssue::ExtremeScale { .. })
        ));
        // VFX/skybox skips stretch check.
        assert_eq!(inspect_matrix(&huge_scale, false), None);

        let stretched = Mat4::from_scale(Vec3::new(10.0, 1.0, 1.0));
        assert!(matches!(
            inspect_matrix(&stretched, true),
            Some(MatrixIssue::ExtremeAspect { .. })
        ));

        let sheared = Mat4::from_cols(
            glam::Vec4::new(1.0, 0.0, 0.0, 0.0),
            glam::Vec4::new(0.95, 0.31225, 0.0, 0.0),
            glam::Vec4::new(0.0, 0.0, 1.0, 0.0),
            glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
        );
        assert!(matches!(
            inspect_matrix(&sheared, true),
            Some(MatrixIssue::ExtremeShear { .. })
        ));
    }

    #[test]
    fn climb_audit_severity_distinguishes_nan_all_degenerate_and_filtered_zero_area() {
        let clean = ClimbAudit {
            total: 24,
            degenerate: 0,
            nan_triangles: 0,
            first_bad_pos: None,
            poi_pos: Some([1.0, 2.0, 3.0]),
        };
        assert!(classify_climb_audit(&clean).is_none());

        // Original Ubisoft zero-area authoring triangles (e.g. Wood_19 6/24, Knaar_30 1/74)
        // are safely discarded by `CollisionWorld::new` -> Info, never Warn/Fail.
        let filtered = ClimbAudit {
            total: 24,
            degenerate: 6,
            nan_triangles: 0,
            first_bad_pos: Some([10.0, 20.0, 30.0]),
            poi_pos: Some([1.0, 2.0, 3.0]),
        };
        let info = classify_climb_audit(&filtered).expect("partial zero-area finding");
        assert_eq!(info.severity, Severity::Info);
        assert_eq!(info.category, "climbing");
        assert!(info.message.contains("CollisionWorld::new"));

        // 100% degenerate climbable triangles leave zero usable surfaces -> Fail.
        let all_bad = ClimbAudit {
            total: 4,
            degenerate: 4,
            nan_triangles: 0,
            first_bad_pos: Some([1.0, 1.0, 1.0]),
            poi_pos: None,
        };
        let all_fail = classify_climb_audit(&all_bad).expect("all-degenerate finding");
        assert_eq!(all_fail.severity, Severity::Fail);

        // NaN/Inf geometry corruption must always remain Fail.
        let nan_bad = ClimbAudit {
            total: 24,
            degenerate: 1,
            nan_triangles: 1,
            first_bad_pos: Some([0.0, 0.0, 0.0]),
            poi_pos: None,
        };
        let nan_fail = classify_climb_audit(&nan_bad).expect("nan finding");
        assert_eq!(nan_fail.severity, Severity::Fail);
    }

    #[test]
    fn void_check_skips_parked_hidden_or_dynamics_disabled_main_actor() {
        assert!(is_void_check_eligible(true, true, false, true));
        assert!(!is_void_check_eligible(false, true, false, true));
        assert!(!is_void_check_eligible(true, false, false, true));
        assert!(!is_void_check_eligible(true, true, true, true));
        assert!(!is_void_check_eligible(true, true, false, false));
    }
}
