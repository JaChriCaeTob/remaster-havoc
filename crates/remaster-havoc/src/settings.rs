//! Player settings, stored as TOML in the user's config folder
//! (`~/.config/remaster-havoc/settings.toml` on Linux).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::rework::Rework;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The game's data folder (`Gamedatabin`), or the game folder containing it.
    pub game_dir: Option<PathBuf>,
    /// Folder with reworked textures; unset means the default
    /// (`~/.local/share/remaster-havoc/rework` on Linux).
    pub rework_dir: Option<PathBuf>,
    pub display: Display,
    pub audio: AudioSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub voice: f32,
    pub muted: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { master: 1.0, music: 0.8, sfx: 1.0, voice: 1.0, muted: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    pub fullscreen: bool,
    pub vsync: bool,
    /// Size of menus and text relative to the default.
    pub ui_scale: f32,
    /// Modern looks for the materials listed in `materials.toml` (water, plants and cloth in the wind);
    /// off draws every material as the original did.
    pub modern_materials: bool,
    /// Small ripples now and then on modern water, as from insects or drips.
    pub ambient_ripples: bool,
    /// Characters cast shadows on the level.
    pub character_shadows: bool,
    /// The levels' lights shine on the level for real, per pixel.
    pub dynamic_lights: bool,
    /// How many of the nearest lights cast shadows.
    pub light_shadows: LightShadows,
    /// Characters follow their scripts (their AI) instead of just playing one animation.
    pub character_ai: bool,
}

/// How many lights cast shadows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LightShadows {
    Off,
    #[default]
    Few,
    Many,
}

impl LightShadows {
    /// Lights with a shadow map at once.
    pub fn slots(self) -> usize {
        match self {
            LightShadows::Off => 0,
            LightShadows::Few => 3,
            LightShadows::Many => crate::render::lights::MAX_SLOTS,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { game_dir: None, rework_dir: None, display: Display::default(), audio: AudioSettings::default() }
    }
}

impl Default for Display {
    fn default() -> Self {
        Self { fullscreen: false, vsync: true, ui_scale: 1.0, modern_materials: true, ambient_ripples: true, character_shadows: true, dynamic_lights: true, light_shadows: LightShadows::default(), character_ai: true }
    }
}

fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("remaster-havoc").join("settings.toml"))
}

impl Settings {
    pub fn rework(&self) -> Rework {
        Rework::new(self.rework_dir.clone().unwrap_or_else(Rework::default_root))
    }

    pub fn load() -> Self {
        let Some(path) = path() else { return Self::default() };
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                log::warn!("{}: {e}; using defaults", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, toml::to_string_pretty(self).unwrap_or_default()));
        if let Err(e) = result {
            log::warn!("could not save {}: {e}", path.display());
        }
    }
}
