//! The player's installed game data, opened once and shared.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use r3_data::cnt::CntArchive;

/// Texture archives shown in the viewer. The `tex16_*` archives are 16-bit
/// copies of the `tex32_*` ones and are left out.
const ARCHIVES: [&str; 3] = ["tex32_1.cnt", "tex32_2.cnt", "vignette.cnt"];

#[derive(Clone)]
pub struct GameData {
    pub dir: PathBuf,
    pub archives: Vec<(String, Arc<CntArchive>)>,
    /// Filtered `tex32_*.cnt` texture archives shared across level loads.
    pub tex32_archives: Vec<(String, Arc<CntArchive>)>,
    /// Pre-built lowercase texture path -> `(archive_index_in_tex32_archives, entry_index)`
    /// lookup map built once in [`GameData::open`] so level loads never rebuild it.
    pub tex32_index: Arc<HashMap<String, (usize, usize)>>,
    /// The game's level list, in its order (from the fix).
    pub levels: Vec<String>,
}

impl GameData {
    pub fn open(path: &Path) -> Result<Self, String> {
        let dir = r3_data::install::validate_install(path).map_err(|e| e.to_string())?;
        let mut archives = Vec::new();
        for name in ARCHIVES {
            let file = r3_data::install::find_file_ci(&dir, name)
                .ok_or_else(|| format!("Missing required game archive {name} in {}", dir.display()))?;
            let archive = CntArchive::open(file).map_err(|e| format!("{name}: {e}"))?;
            archives.push((name.to_owned(), Arc::new(archive)));
        }
        let tex32_archives: Vec<(String, Arc<CntArchive>)> = archives
            .iter()
            .filter(|(n, _)| n.starts_with("tex32"))
            .cloned()
            .collect();
        let index_cap: usize = tex32_archives.iter().map(|(_, a)| a.entries().len()).sum();
        let mut index = HashMap::with_capacity(index_cap);
        for (a, (_, archive)) in tex32_archives.iter().enumerate() {
            for (e, entry) in archive.entries().iter().enumerate() {
                index.entry(entry.path.to_ascii_lowercase()).or_insert((a, e));
            }
        }
        let tex32_index = Arc::new(index);
        let levels = r3_data::level::level_names(&dir).map_err(|e| format!("fix.lvl: {e}"))?;
        Ok(Self { dir, archives, tex32_archives, tex32_index, levels })
    }

    pub fn texture_count(&self) -> usize {
        self.archives.iter().map(|(_, a)| a.entries().len()).sum()
    }
}
