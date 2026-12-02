//! Finding the game's data folder (`Gamedatabin`, which holds `fix.lvl` and the
//! texture archives) in an installed copy.

use std::path::{Path, PathBuf};

/// The data folder inside a game folder, or the folder itself if it already is one.
pub fn data_dir(game_or_data: &Path) -> Option<PathBuf> {
    let is_data = |p: &Path| p.join("fix.lvl").is_file();
    if is_data(game_or_data) {
        return Some(game_or_data.to_path_buf());
    }
    // the folder name's case differs between releases
    let entries = std::fs::read_dir(game_or_data).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("gamedatabin")) && is_data(p))
}

/// Common install locations (Wine/Proton prefixes on Linux), checked in order.
pub fn guess() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let candidates = [
        "Games/gog/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3",
        ".wine/drive_c/GOG Games/Rayman 3",
        "Games/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3",
    ];
    candidates.iter().find_map(|c| data_dir(&home.join(c)))
}
