//! Modern looks for the game's materials (`assets/materials.toml`, then
//! `rework/materials.toml`), matched by the texture on a material's first
//! layer. Each entry names a kind of modern surface and its parameters.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

const BUILTIN: &str = include_str!("../assets/materials.toml");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterLook {
    /// How far one sees into the water, in game units.
    pub clarity: f32,
    /// Wave strength, 0..1.
    pub waves: f32,
    /// The water's colour (gamma space); `None` takes the original texture's.
    pub color: Option<[f32; 3]>,
}

/// A plant that moves in the wind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoliageLook {
    /// How far it bends in the wind: 0 stands still, 1 is a bush or grass,
    /// less for big stiff things such as fir trees.
    pub sway: f32,
    /// How much the leaves shake in the wind (rustling), 0 to 2.
    pub flutter: f32,
    /// Hangs from above (roots, vines): bends from its top, not its base.
    pub hanging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModernLook {
    Water(WaterLook),
    Foliage(FoliageLook),
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    material: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    texture: String,
    kind: String,
    clarity: Option<f32>,
    waves: Option<f32>,
    color: Option<String>,
    sway: Option<f32>,
    flutter: Option<f32>,
    hanging: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct ModernMaterials {
    by_texture: HashMap<String, ModernLook>,
}

impl ModernMaterials {
    /// The built-in table, with the rework folder's file on top (missing is
    /// fine; a broken file is reported and skipped).
    pub fn load(user_file: &Path) -> ModernMaterials {
        let mut out = ModernMaterials::default();
        out.add(BUILTIN, "built-in materials.toml");
        if let Ok(text) = std::fs::read_to_string(user_file) {
            out.add(&text, &user_file.display().to_string());
        }
        out
    }

    fn add(&mut self, text: &str, source: &str) {
        let file: File = match toml::from_str(text) {
            Ok(f) => f,
            Err(e) => {
                log::warn!("{source}: {e}");
                return;
            }
        };
        for e in file.material {
            let look = match e.kind.as_str() {
                "water" => ModernLook::Water(WaterLook {
                    clarity: e.clarity.unwrap_or(3.0).max(0.05),
                    waves: e.waves.unwrap_or(0.5).clamp(0.0, 1.0),
                    color: e.color.as_deref().and_then(parse_color),
                }),
                "foliage" => ModernLook::Foliage(FoliageLook {
                    sway: e.sway.unwrap_or(0.6).clamp(0.0, 2.0),
                    flutter: e.flutter.unwrap_or(0.8).clamp(0.0, 2.0),
                    hanging: e.hanging.unwrap_or(false),
                }),
                other => {
                    log::warn!("{source}: {}: unknown kind {other:?}", e.texture);
                    continue;
                }
            };
            self.by_texture.insert(e.texture.to_ascii_lowercase().replace('\\', "/"), look);
        }
    }

    /// The modern look for a texture path (`maraisbego/mar_eau2.gf`).
    pub fn get(&self, texture: &str) -> Option<ModernLook> {
        self.by_texture.get(texture).copied()
    }
}

fn parse_color(s: &str) -> Option<[f32; 3]> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8].map(|c| c as f32 / 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_table_parses() {
        let m = ModernMaterials::load(Path::new("/nonexistent"));
        assert!(matches!(m.get("maraisbego/mar_eau2.gf"), Some(ModernLook::Water(_))));
    }

    #[test]
    fn foliage_entries_parse() {
        let mut m = ModernMaterials::default();
        m.add("[[material]]\ntexture = 'wood\\wood_veg02.gf'\nkind = 'foliage'\nsway = 0.3\n", "test");
        let Some(ModernLook::Foliage(f)) = m.get("wood/wood_veg02.gf") else { panic!() };
        assert_eq!((f.sway, f.flutter), (0.3, 0.8));
        let builtin = ModernMaterials::load(Path::new("/nonexistent"));
        assert!(matches!(builtin.get("wood/wood_veg02.gf"), Some(ModernLook::Foliage(_))));
    }

    /// Every texture the built-in table names exists in the game (skipped
    /// without an install), so a misspelt path doesn't silently do nothing.
    #[test]
    fn builtin_textures_exist() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else {
            eprintln!("no installed game found, skipping");
            return;
        };
        let mut paths = std::collections::HashSet::new();
        for archive in ["tex32_1.cnt", "tex32_2.cnt"] {
            let a = r3_data::cnt::CntArchive::open(dir.join(archive)).unwrap();
            paths.extend(a.entries().iter().map(|e| e.path.to_ascii_lowercase()));
        }
        let table = ModernMaterials::load(Path::new("/nonexistent"));
        let missing: Vec<_> = table.by_texture.keys().filter(|k| !paths.contains(*k)).collect();
        assert!(missing.is_empty(), "textures not in the game: {missing:?}");
    }

    #[test]
    fn user_entries_replace_builtin_ones() {
        let mut m = ModernMaterials::default();
        m.add(BUILTIN, "built-in");
        m.add("[[material]]\ntexture = 'MaraisBego\\mar_eau2.gf'\nkind = 'water'\nclarity = 9\ncolor = '#ff8000'\n", "user");
        let Some(ModernLook::Water(w)) = m.get("maraisbego/mar_eau2.gf") else { panic!() };
        assert_eq!(w.clarity, 9.0);
        assert_eq!(w.color, Some([1.0, 128.0 / 255.0, 0.0]));
    }
}
