//! Persistent campaign save file (`~/.local/share/remaster-havoc/save.toml`,
//! overridable via `RH_SAVE_FILE`).
//!
//! Bridges `r3_sim::SaveState` (`SAV2_*` variables, `R3SetScore`, `R3SetNbCage`,
//! and the last visited level) to TOML on disk.

use std::collections::BTreeMap;
use std::path::PathBuf;

use r3_sim::SaveState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SaveFile {
    last_level: Option<String>,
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
            dirty: false,
        };
        for (dst, src) in s.scores.iter_mut().zip(f.scores.into_iter()) {
            *dst = src;
        }
        for (dst, src) in s.cages.iter_mut().zip(f.cages.into_iter()) {
            *dst = src;
        }
        s
    }
}

pub fn save_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RH_SAVE_FILE") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    dirs::data_local_dir().map(|d| d.join("remaster-havoc").join("save.toml"))
}

pub fn has_progress(s: &SaveState) -> bool {
    s.last_level.is_some() || s.total_score() > 0 || s.total_cages() > 0 || !s.scalars.is_empty() || !s.arrays.is_empty()
}

pub fn load() -> SaveState {
    let Some(path) = save_path() else { return SaveState::default() };
    match std::fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<SaveFile>(&text) {
            Ok(file) => SaveState::from(file),
            Err(e) => {
                log::warn!("save: failed to parse {}: {e}; starting fresh", path.display());
                SaveState::default()
            }
        },
        Err(_) => SaveState::default(),
    }
}

pub fn save(state: &SaveState) -> bool {
    let Some(path) = save_path() else { return false };
    let file = SaveFile::from(state);
    let Ok(toml_str) = toml::to_string_pretty(&file) else { return false };
    let res = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, toml_str));
    match res {
        Ok(()) => {
            log::info!("save: wrote {} (level={:?}, score={}, cages={})", path.display(), state.last_level, state.total_score(), state.total_cages());
            true
        }
        Err(e) => {
            log::warn!("save: could not write {}: {e}", path.display());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_state_round_trips_through_toml() {
        let mut s = SaveState::default();
        s.last_level = Some("wood_10".into());
        s.current_env = 2;
        s.scores[2] = 4250;
        s.cages[2] = 3;
        s.scalars.insert("save current life".into(), 32);
        s.arrays.insert("global save".into(), vec![1, 0, 1, 1]);

        let text = toml::to_string_pretty(&SaveFile::from(&s)).unwrap();
        let back: SaveState = toml::from_str::<SaveFile>(&text).unwrap().into();
        assert_eq!(back.last_level.as_deref(), Some("wood_10"));
        assert_eq!(back.current_env, 2);
        assert_eq!(back.scores[2], 4250);
        assert_eq!(back.cages[2], 3);
        assert_eq!(back.scalars.get("save current life"), Some(&32));
        assert_eq!(back.arrays.get("global save").map(Vec::as_slice), Some(&[1, 0, 1, 1][..]));
    }
}
