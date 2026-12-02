//! The player's installed game data, opened once and shared.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use r3_data::cnt::CntArchive;

/// Texture archives shown in the viewer. The `tex16_*` archives are 16-bit
/// copies of the `tex32_*` ones and are left out.
const ARCHIVES: [&str; 3] = ["tex32_1.cnt", "tex32_2.cnt", "vignette.cnt"];

pub struct GameData {
    pub dir: PathBuf,
    pub archives: Vec<(String, Arc<CntArchive>)>,
    /// Level folders (those holding `<name>.lvl`).
    pub levels: Vec<String>,
}

impl GameData {
    pub fn open(path: &Path) -> Result<Self, String> {
        let dir = r3_data::install::data_dir(path)
            .ok_or_else(|| format!("No game data in {} (looking for fix.lvl)", path.display()))?;
        let mut archives = Vec::new();
        for name in ARCHIVES {
            let archive = CntArchive::open(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
            archives.push((name.to_owned(), Arc::new(archive)));
        }
        let mut levels: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                e.path().join(format!("{name}.lvl")).is_file().then_some(name)
            })
            .collect();
        levels.sort();
        Ok(Self { dir, archives, levels })
    }

    pub fn texture_count(&self) -> usize {
        self.archives.iter().map(|(_, a)| a.entries().len()).sum()
    }
}
