//! Multi-slot persistent campaign save manager
//! (`~/.local/share/remaster-havoc/saves/slot_{1..3}.toml`, overridable via
//! `RH_SAVE_FILE`).
//!
//! Bridges `r3_sim::SaveState` (`SAV2_*` variables, `R3SetScore`, `R3SetNbCage`,
//! and canonical 9-world campaign progression) to TOML on disk with atomic
//! writes and seamless migration from legacy single-file `save.toml`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use r3_sim::SaveState;
use serde::{Deserialize, Serialize};

/// Number of campaign save slots available to the player.
pub const SLOT_COUNT: usize = 3;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SaveFile {
    last_level: Option<String>,
    furthest_level: Option<String>,
    completed_levels: BTreeSet<String>,
    unlocked_levels: BTreeSet<String>,
    play_time_secs: f64,
    updated_epoch_secs: u64,
    current_env: i32,
    cine_open: i32,
    bonus_open: i32,
    end_of_game: bool,
    auto_save_enabled: bool,
    scores: Vec<i32>,
    cages: Vec<i32>,
    scalars: BTreeMap<String, i32>,
    arrays: BTreeMap<String, Vec<i32>>,
}

impl From<&SaveState> for SaveFile {
    fn from(s: &SaveState) -> Self {
        Self {
            last_level: s.last_level.clone(),
            furthest_level: s.furthest_level.clone(),
            completed_levels: s.completed_levels.clone(),
            unlocked_levels: s.unlocked_levels.clone(),
            play_time_secs: s.play_time_secs,
            updated_epoch_secs: s.updated_epoch_secs,
            current_env: s.current_env,
            cine_open: s.cine_open,
            bonus_open: s.bonus_open,
            end_of_game: s.end_of_game,
            auto_save_enabled: s.auto_save_enabled,
            scores: s.scores.to_vec(),
            cages: s.cages.to_vec(),
            scalars: s.scalars.clone(),
            arrays: s.arrays.clone(),
        }
    }
}

impl From<SaveFile> for SaveState {
    fn from(f: SaveFile) -> Self {
        let mut s = SaveState {
            scalars: f.scalars,
            arrays: f.arrays,
            scores: [0; 16],
            cages: [0; 16],
            current_env: if f.current_env > 0 { f.current_env } else { 1 },
            cine_open: f.cine_open,
            bonus_open: f.bonus_open,
            end_of_game: f.end_of_game,
            auto_save_enabled: f.auto_save_enabled,
            last_level: f.last_level,
            furthest_level: f.furthest_level,
            completed_levels: f.completed_levels,
            unlocked_levels: f.unlocked_levels,
            play_time_secs: f.play_time_secs.max(0.0),
            updated_epoch_secs: f.updated_epoch_secs,
            dirty: false,
        };
        for (dst, src) in s.scores.iter_mut().zip(f.scores.into_iter()) {
            *dst = src;
        }
        for (dst, src) in s.cages.iter_mut().zip(f.cages.into_iter()) {
            *dst = src;
        }
        s.normalize_progression();
        s
    }
}

/// All 3 campaign save slots plus the currently selected slot index.
#[derive(Debug, Clone)]
pub struct SaveBank {
    pub slots: [Option<SaveState>; SLOT_COUNT],
    pub active_slot: usize,
}

impl Default for SaveBank {
    fn default() -> Self {
        Self { slots: [None, None, None], active_slot: 0 }
    }
}

impl SaveBank {
    /// Loads all 3 save slots from disk, automatically migrating any legacy
    /// `save.toml` into Slot 1 if `slot_1.toml` does not exist yet.
    pub fn load() -> Self {
        Self::load_from_paths(slot_paths(), active_slot_path(), legacy_save_path())
    }

    fn load_from_paths(
        paths: [Option<PathBuf>; SLOT_COUNT],
        active_path: Option<PathBuf>,
        legacy_path: Option<PathBuf>,
    ) -> Self {
        // Migrate legacy single-file `save.toml` into Slot 1 once if Slot 1 is empty.
        if let (Some(slot1), Some(legacy)) = (&paths[0], &legacy_path) {
            if !slot1.exists() && legacy.exists() {
                if let Some(migrated) = read_save_file(legacy) {
                    if has_progress(&migrated) && write_save_file(slot1, &migrated) {
                        log::info!(
                            "save: migrated legacy {} into Slot 1 ({})",
                            legacy.display(),
                            slot1.display()
                        );
                    }
                }
            }
        }

        let mut slots: [Option<SaveState>; SLOT_COUNT] = [None, None, None];
        for (i, path) in paths.iter().enumerate() {
            if let Some(p) = path {
                if let Some(state) = read_save_file(p) {
                    if has_progress(&state) {
                        slots[i] = Some(state);
                    }
                }
            }
        }

        let mut active_slot = active_path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&i| i < SLOT_COUNT)
            .unwrap_or(0);

        // If the persisted active slot is empty but another slot has progress,
        // keep the user's explicit selection if active_path existed; otherwise pick the first occupied slot.
        if active_path.as_deref().is_none_or(|p| !p.exists()) && slots[active_slot].is_none() {
            if let Some(first_used) = slots.iter().position(Option::is_some) {
                active_slot = first_used;
            }
        }

        Self { slots, active_slot }
    }

    pub fn active(&self) -> Option<&SaveState> {
        self.slots.get(self.active_slot)?.as_ref()
    }

    pub fn slot(&self, idx: usize) -> Option<&SaveState> {
        self.slots.get(idx)?.as_ref()
    }

    pub fn select_slot(&mut self, slot: usize) {
        if slot >= SLOT_COUNT {
            return;
        }
        self.active_slot = slot;
        if let Some(path) = active_slot_path() {
            let _ = write_atomic(&path, &slot.to_string());
        }
    }

    /// Saves `state` into `slot` (updating timestamp and writing atomically to disk).
    pub fn save_slot(&mut self, slot: usize, mut state: SaveState) -> bool {
        if slot >= SLOT_COUNT {
            return false;
        }
        state.normalize_progression();
        state.touch_timestamp();
        state.dirty = false;
        let ok = write_slot_state(slot, &state);
        self.slots[slot] = Some(state);
        self.select_slot(slot);
        ok
    }

    /// Starts a brand-new campaign in `slot` at `intro_10` and saves immediately.
    pub fn start_new_campaign(&mut self, slot: usize) -> SaveState {
        let fresh = SaveState::new_campaign();
        self.save_slot(slot, fresh.clone());
        fresh
    }

    /// Deletes a save slot both in memory and on disk.
    pub fn delete_slot(&mut self, slot: usize) -> bool {
        if slot >= SLOT_COUNT {
            return false;
        }
        self.slots[slot] = None;
        if let Some(path) = slot_path(slot) {
            if path.exists() {
                if let Err(e) = std::fs::remove_file(&path) {
                    log::warn!("save: could not delete {}: {e}", path.display());
                    return false;
                }
                log::info!("save: deleted slot {} ({})", slot + 1, path.display());
            }
        }
        true
    }
}

/// Legacy single-file path (`~/.local/share/remaster-havoc/save.toml`), used
/// only for automatic one-time migration into Slot 1 when `RH_SAVE_FILE` is unset.
fn legacy_save_path() -> Option<PathBuf> {
    if std::env::var_os("RH_SAVE_FILE").is_some_and(|p| !p.is_empty()) {
        return None;
    }
    dirs::data_local_dir().map(|d| d.join("remaster-havoc").join("save.toml"))
}

/// Disk path for save slot `0..SLOT_COUNT`.
pub fn slot_path(slot: usize) -> Option<PathBuf> {
    if slot >= SLOT_COUNT {
        return None;
    }
    if let Some(p) = std::env::var_os("RH_SAVE_FILE") {
        if !p.is_empty() {
            let base = PathBuf::from(p);
            if slot == 0 {
                return Some(base);
            }
            let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("save");
            let ext = base.extension().and_then(|s| s.to_str()).unwrap_or("toml");
            return Some(base.with_file_name(format!("{stem}_{}.{ext}", slot + 1)));
        }
    }
    dirs::data_local_dir().map(|d| {
        d.join("remaster-havoc")
            .join("saves")
            .join(format!("slot_{}.toml", slot + 1))
    })
}

fn slot_paths() -> [Option<PathBuf>; SLOT_COUNT] {
    [slot_path(0), slot_path(1), slot_path(2)]
}

fn active_slot_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RH_SAVE_FILE") {
        if !p.is_empty() {
            let base = PathBuf::from(p);
            let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("save");
            return Some(base.with_file_name(format!("{stem}_active.txt")));
        }
    }
    dirs::data_local_dir().map(|d| d.join("remaster-havoc").join("saves").join("active.txt"))
}

pub fn has_progress(s: &SaveState) -> bool {
    s.last_level.is_some()
        || s.furthest_level.is_some()
        || !s.unlocked_levels.is_empty()
        || !s.completed_levels.is_empty()
        || s.total_score() > 0
        || s.total_cages() > 0
        || s.end_of_game
        || !s.scalars.is_empty()
        || !s.arrays.is_empty()
}

fn read_save_file(path: &Path) -> Option<SaveState> {
    let text = std::fs::read_to_string(path).ok()?;
    match toml::from_str::<SaveFile>(&text) {
        Ok(file) => Some(SaveState::from(file)),
        Err(e) => {
            log::warn!("save: failed to parse {}: {e}", path.display());
            None
        }
    }
}

fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

fn write_save_file(path: &Path, state: &SaveState) -> bool {
    let file = SaveFile::from(state);
    let Ok(toml_str) = toml::to_string_pretty(&file) else { return false };
    match write_atomic(path, &toml_str) {
        Ok(()) => {
            log::info!(
                "save: wrote {} (level={:?}, furthest={:?}, score={}, cages={}, done={})",
                path.display(),
                state.last_level,
                state.furthest_level,
                state.total_score(),
                state.total_cages(),
                state.completed_levels.len()
            );
            true
        }
        Err(e) => {
            log::warn!("save: could not write {}: {e}", path.display());
            false
        }
    }
}

/// Writes `state` directly to `slot` (`0..SLOT_COUNT`) on disk atomically.
pub fn write_slot_state(slot: usize, state: &SaveState) -> bool {
    let Some(path) = slot_path(slot) else { return false };
    let mut stamped = state.clone();
    stamped.normalize_progression();
    stamped.touch_timestamp();
    write_save_file(&path, &stamped)
}

/// Formats accumulated campaign playtime concisely (e.g. `"1h 24m"`, `"12m"`, `"45s"`).
pub fn format_play_time(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let rem = total % 60;
    if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else if mins > 0 {
        format!("{mins}m {rem:02}s")
    } else {
        format!("{rem}s")
    }
}

/// Formats a Unix epoch timestamp into a concise relative string (`"Just now"`, `"5m ago"`, etc.).
pub fn format_saved_age(epoch_secs: u64) -> String {
    if epoch_secs == 0 {
        return String::new();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let delta = now.saturating_sub(epoch_secs);
    if delta < 60 {
        "Just now".to_owned()
    } else if delta < 3600 {
        format!("{}m ago", delta / 60)
    } else if delta < 86400 {
        format!("{}h ago", delta / 3600)
    } else {
        format!("{}d ago", delta / 86400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_state_round_trips_through_toml() {
        let mut s = SaveState::new_campaign();
        s.record_stage_completed("intro_10", Some("intro_15"), false);
        s.record_stage_completed("intro_15", Some("wood_11"), false);
        s.scores[2] = 4250;
        s.cages[2] = 3;
        s.play_time_secs = 742.5;
        s.scalars.insert("save current life".into(), 32);
        s.arrays.insert("global save".into(), vec![1, 0, 1, 1]);

        let text = toml::to_string_pretty(&SaveFile::from(&s)).unwrap();
        let back: SaveState = toml::from_str::<SaveFile>(&text).unwrap().into();
        assert_eq!(back.last_level.as_deref(), Some("wood_11"));
        assert_eq!(back.furthest_level.as_deref(), Some("wood_11"));
        assert_eq!(back.current_env, 2);
        assert_eq!(back.scores[2], 4250);
        assert_eq!(back.cages[2], 3);
        assert!(back.is_stage_unlocked("intro_10"));
        assert!(back.is_stage_unlocked("menu_00"));
        assert!(back.is_stage_unlocked("wood_11"));
        assert!(!back.is_stage_unlocked("wood_50"));
        assert!((back.play_time_secs - 742.5).abs() < 0.01);
        assert_eq!(back.scalars.get("save current life"), Some(&32));
        assert_eq!(back.arrays.get("global save").map(Vec::as_slice), Some(&[1, 0, 1, 1][..]));
    }

    #[test]
    fn legacy_save_migrates_to_slot_1_and_unlocks_campaign_prefix() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp_dir = std::env::temp_dir().join(format!("rh_save_test_{unique}"));
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let legacy = tmp_dir.join("save.toml");
        let s1 = tmp_dir.join("slot_1.toml");
        let s2 = tmp_dir.join("slot_2.toml");
        let s3 = tmp_dir.join("slot_3.toml");
        let active = tmp_dir.join("active.txt");

        // Write an old-format save.toml without furthest_level / unlocked_levels / completed_levels.
        std::fs::write(
            &legacy,
            r#"
last_level = "wood_50"
current_env = 2
scores = [9000, 5000, 4000]
cages = [5, 3, 2]
"#,
        )
        .unwrap();

        let bank = SaveBank::load_from_paths(
            [Some(s1.clone()), Some(s2.clone()), Some(s3.clone())],
            Some(active.clone()),
            Some(legacy.clone()),
        );
        assert!(s1.exists(), "legacy save.toml should migrate to slot_1.toml");
        let migrated = bank.slot(0).expect("slot 1 should be populated");
        assert_eq!(migrated.last_level.as_deref(), Some("wood_50"));
        assert_eq!(migrated.furthest_level.as_deref(), Some("wood_50"));
        assert!(migrated.is_world_unlocked(1));
        assert!(migrated.is_world_unlocked(2));
        assert!(!migrated.is_world_unlocked(3));
        assert!(migrated.completed_levels.contains("intro_10"));
        assert!(migrated.completed_levels.contains("menu_00"));
        assert!(migrated.completed_levels.contains("wood_19"));

        // Replaying an earlier stage must NOT regress furthest_level or last_level!
        let mut replaying = migrated.clone();
        replaying.record_stage_entered("intro_15", true);
        replaying.record_stage_completed("intro_15", Some("intro_17"), true);
        assert_eq!(replaying.last_level.as_deref(), Some("wood_50"));
        assert_eq!(replaying.furthest_level.as_deref(), Some("wood_50"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn menu_intermissions_are_not_treated_as_menu_exits() {
        assert!(!r3_sim::campaign::is_return_to_menu_map("menu_00"));
        assert!(!r3_sim::campaign::is_return_to_menu_map("Menu_10"));
        assert!(!r3_sim::campaign::is_return_to_menu_map("menu_20"));
        assert!(!r3_sim::campaign::is_return_to_menu_map("menu_30"));
        assert!(r3_sim::campaign::is_return_to_menu_map("menumap"));
        assert!(r3_sim::campaign::is_return_to_menu_map("MenuMap"));
        assert!(r3_sim::campaign::is_return_to_menu_map("menu_40"));
    }
}
