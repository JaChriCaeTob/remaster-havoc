//! Player settings, stored as TOML in the user's config folder
//! (`~/.config/remaster-havoc/settings.toml` on Linux).

use std::path::PathBuf;

use r3_data::sound::{LANG_DE, LANG_EN, LANG_ES, LANG_FR, LANG_IT, LangTag};
use serde::{Deserialize, Serialize};

use crate::rework::Rework;

/// Game language for menus, subtitles, in-game texts, and spoken voice lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    English,
    French,
    Spanish,
    Italian,
    German,
}

impl Language {
    #[allow(dead_code)]
    pub const ALL: [Language; 5] = [
        Language::English,
        Language::French,
        Language::Spanish,
        Language::Italian,
        Language::German,
    ];

    /// Native display name shown in Options.
    pub fn label(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::French => "Français",
            Language::Spanish => "Español",
            Language::Italian => "Italiano",
            Language::German => "Deutsch",
        }
    }

    /// Name as stored in `fix.lvl`'s language table (`Fix::languages`).
    pub fn fix_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::French => "French",
            Language::Spanish => "Spanish",
            Language::Italian => "Italian",
            Language::German => "German",
        }
    }

    /// 4-byte DARE `.HXC` localization tag for spoken voice streams.
    pub fn lang_tag(self) -> LangTag {
        match self {
            Language::English => LANG_EN,
            Language::French => LANG_FR,
            Language::Spanish => LANG_ES,
            Language::Italian => LANG_IT,
            Language::German => LANG_DE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The game's data folder (`Gamedatabin`), or the game folder containing it.
    pub game_dir: Option<PathBuf>,
    /// Folder with reworked textures; unset means the default
    /// (`~/.local/share/remaster-havoc/rework` on Linux).
    pub rework_dir: Option<PathBuf>,
    pub language: Language,
    pub display: Display,
    pub audio: AudioSettings,
    pub controller: ControllerSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControllerSettings {
    /// Right-stick camera and Shock Rocket look sensitivity multiplier (`0.4..=2.2`).
    pub camera_sensitivity: f32,
    /// Radial stick deadzone (`0.05..=0.35`).
    pub deadzone: f32,
}

impl Default for ControllerSettings {
    fn default() -> Self {
        Self { camera_sensitivity: 1.0, deadzone: 0.15 }
    }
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
    /// Classic 2003 graphics preset: switches off all modern shaders,
    /// dynamic point lights, character shadow maps, tessellation, and post-FX
    /// at once (toggled anytime in-game with `F1`) without forgetting the
    /// individual modern preferences below.
    pub classic_graphics: bool,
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
        Self {
            game_dir: None,
            rework_dir: None,
            language: Language::default(),
            display: Display::default(),
            audio: AudioSettings::default(),
            controller: ControllerSettings::default(),
        }
    }
}

impl Display {
    /// Whether modern shaders, water, grass shells, tessellation, and post-FX are active.
    pub fn effective_modern(&self) -> bool {
        !self.classic_graphics && self.modern_materials
    }

    /// Whether real-time character drop shadows are active.
    /// Original 2003 Rayman 3 rendered real-time character shadows (`DynamicShadows`),
    /// while the modern static world/foliage sun cascade stays gated on `effective_modern()`.
    pub fn effective_character_shadows(&self) -> bool {
        self.classic_graphics || self.character_shadows
    }

    /// Whether real-time diffuse level point lights are active.
    /// Classic 2003 mode uses lightweight unshadowed diffuse sector lights (`effective_light_shadow_slots() == 0`)
    /// so moving SPOs and lamp-lit rooms retain 3D shading without modern shadow cubes or PBR specular.
    pub fn effective_dynamic_lights(&self) -> bool {
        self.classic_graphics || self.dynamic_lights
    }

    /// Active point-light shadow cube slots (zero in Classic 2003 mode or when lights are off).
    pub fn effective_light_shadow_slots(&self) -> usize {
        if !self.classic_graphics && self.effective_dynamic_lights() {
            self.light_shadows.slots()
        } else {
            0
        }
    }
}

impl Default for Display {
    fn default() -> Self {
        Self {
            fullscreen: false,
            vsync: true,
            ui_scale: 1.0,
            classic_graphics: false,
            modern_materials: true,
            ambient_ripples: true,
            character_shadows: true,
            dynamic_lights: true,
            light_shadows: LightShadows::default(),
            character_ai: true,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_languages_map_to_distinct_fix_names_and_hxc_tags() {
        let mut names = std::collections::HashSet::new();
        let mut tags = std::collections::HashSet::new();
        for lang in Language::ALL {
            assert!(!lang.label().is_empty());
            assert!(names.insert(lang.fix_name()));
            assert!(tags.insert(lang.lang_tag()));
        }
        assert_eq!(names.len(), 5);
        assert_eq!(tags.len(), 5);
    }

    #[test]
    fn classic_graphics_overrides_modern_pillars_without_losing_preferences() {
        let mut d = Display::default();
        assert!(!d.classic_graphics);
        assert!(d.effective_modern());
        assert!(d.effective_character_shadows());
        assert!(d.effective_dynamic_lights());
        assert!(d.effective_light_shadow_slots() > 0);

        d.classic_graphics = true;
        assert!(!d.effective_modern());
        assert!(d.effective_character_shadows(), "Classic 2003 mode keeps authentic character drop shadows");
        assert!(d.effective_dynamic_lights(), "Classic 2003 mode keeps unshadowed diffuse sector lights");
        assert_eq!(d.effective_light_shadow_slots(), 0, "Classic 2003 mode disables modern point-light shadow cubes");

        // Switching back restores every configured modern preference intact.
        d.classic_graphics = false;
        assert!(d.effective_modern());
        assert!(d.effective_character_shadows());
        assert!(d.effective_dynamic_lights());
        assert_eq!(d.effective_light_shadow_slots(), d.light_shadows.slots());
    }
}
