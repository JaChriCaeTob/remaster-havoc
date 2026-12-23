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
    /// How modern opaque stone/brick/wood surfaces render 3D depth relief:
    /// physical 3D vertex displacement + normal shading, or stabilized Parallax Occlusion Mapping.
    pub surface_relief: SurfaceRelief,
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
    /// Lightweight top-right framerate & frame-time HUD counter (`F3` anytime).
    pub show_fps: bool,
    /// NVIDIA DLSS Super Resolution / DLAA mode (auto-falls back to native 4× MSAA + FXAA if unavailable).
    pub dlss: DlssMode,
}

/// NVIDIA DLSS Super Resolution / DLAA quality preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssMode {
    /// Native resolution 4× MSAA + FXAA (no temporal upscaling).
    Off,
    /// Native resolution NVIDIA DLAA (AI anti-aliasing, highest clarity).
    Dlaa,
    /// 67% render scale (1.5× upscale) — crispest upscaled image quality.
    #[default]
    Quality,
    /// 58% render scale (1.72× upscale) — balanced clarity and speed.
    Balanced,
    /// 50% render scale (2.0× upscale) — high performance.
    Performance,
    /// 33% render scale (3.0× upscale) — maximum performance.
    UltraPerformance,
}

impl DlssMode {
    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "0" => Some(Self::Off),
            "dlaa" | "native" => Some(Self::Dlaa),
            "quality" | "q" => Some(Self::Quality),
            "balanced" | "bal" | "b" => Some(Self::Balanced),
            "performance" | "perf" | "p" => Some(Self::Performance),
            "ultra" | "ultraperformance" | "ultra_performance" | "ultra-performance" | "up" => {
                Some(Self::UltraPerformance)
            }
            _ => None,
        }
    }

    pub fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dlaa => "DLAA",
            Self::Quality => "Quality",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
            Self::UltraPerformance => "Ultra Perf",
        }
    }

    /// Standard DLSS render scale factor relative to display resolution.
    pub fn scale(self) -> f32 {
        match self {
            Self::Off | Self::Dlaa => 1.0,
            Self::Quality => 2.0 / 3.0,
            Self::Balanced => 0.58,
            Self::Performance => 0.5,
            Self::UltraPerformance => 1.0 / 3.0,
        }
    }

    /// NGX `NVSDK_NGX_PerfQuality_Value` enum integer.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn ngx_perf_quality(self) -> i32 {
        match self {
            Self::Off | Self::Dlaa => 5,          // NVSDK_NGX_PerfQuality_Value_DLAA
            Self::Quality => 2,                    // NVSDK_NGX_PerfQuality_Value_MaxQuality
            Self::Balanced => 1,                   // NVSDK_NGX_PerfQuality_Value_Balanced
            Self::Performance => 0,                // NVSDK_NGX_PerfQuality_Value_MaxPerf
            Self::UltraPerformance => 3,           // NVSDK_NGX_PerfQuality_Value_UltraPerformance
        }
    }

    /// Recommended DLSS 4 Transformer render preset (`NVSDK_NGX_DLSS_Hint_Render_Preset`).
    /// Preset K for DLAA/Quality/Balanced, Preset M for Performance, Preset L for Ultra Performance.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn ngx_preset(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Dlaa | Self::Quality | Self::Balanced => 11, // Preset K (Transformer)
            Self::Performance => 13,                            // Preset M (Transformer Perf)
            Self::UltraPerformance => 12,                       // Preset L (Transformer Ultra Perf)
        }
    }

    /// Fallback render dimensions (even dimensions, minimum 32×32) if NGX optimal-settings query isn't used.
    pub fn fallback_render_size(self, output: (u32, u32)) -> (u32, u32) {
        if !self.is_enabled() || matches!(self, Self::Dlaa) {
            return (output.0.max(1), output.1.max(1));
        }
        let s = self.scale();
        let rw = (((output.0 as f32 * s).round() as u32) & !1).clamp(32, output.0.max(32));
        let rh = (((output.1 as f32 * s).round() as u32) & !1).clamp(32, output.1.max(32));
        (rw, rh)
    }
}

/// How modern opaque stone, brick, rock, and wood surfaces render 3D relief.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceRelief {
    /// Real 3D vertex normal displacement + view-invariant world-space normal/cavity shading (zero angle swimming).
    #[default]
    Displacement,
    /// World-space stabilized Parallax Occlusion Mapping (mid-plane centered, offset-limited, binary-refined).
    Parallax,
}

impl SurfaceRelief {
    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "displacement" | "disp" | "3d" | "normal" => Some(Self::Displacement),
            "parallax" | "pom" => Some(Self::Parallax),
            _ => None,
        }
    }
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
            surface_relief: SurfaceRelief::default(),
            ambient_ripples: true,
            character_shadows: true,
            dynamic_lights: true,
            light_shadows: LightShadows::default(),
            character_ai: true,
            show_fps: true,
            dlss: DlssMode::default(),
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

    pub fn sanitize(&mut self) {
        let clamp_finite = |v: f32, default: f32, lo: f32, hi: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { default }
        };
        self.display.ui_scale = clamp_finite(self.display.ui_scale, 1.0, 0.75, 2.0);
        self.audio.master = clamp_finite(self.audio.master, 1.0, 0.0, 1.0);
        self.audio.music = clamp_finite(self.audio.music, 0.8, 0.0, 1.0);
        self.audio.sfx = clamp_finite(self.audio.sfx, 1.0, 0.0, 1.0);
        self.audio.voice = clamp_finite(self.audio.voice, 1.0, 0.0, 1.0);
        self.controller.camera_sensitivity = clamp_finite(self.controller.camera_sensitivity, 1.0, 0.4, 2.2);
        self.controller.deadzone = clamp_finite(self.controller.deadzone, 0.15, 0.05, 0.35);
    }

    pub fn load() -> Self {
        let Some(path) = path() else { return Self::default() };
        let mut settings = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                log::warn!("{}: {e}; using defaults", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        settings.sanitize();
        settings
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        let Ok(text) = toml::to_string_pretty(self) else {
            log::warn!("could not serialize settings to TOML");
            return;
        };
        let tmp = path.with_extension("toml.tmp");
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&tmp, text))
            .and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&tmp);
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

    #[test]
    fn dlss_modes_parse_and_scale_sensibly() {
        assert_eq!(DlssMode::from_cli("off"), Some(DlssMode::Off));
        assert_eq!(DlssMode::from_cli("dlaa"), Some(DlssMode::Dlaa));
        assert_eq!(DlssMode::from_cli("quality"), Some(DlssMode::Quality));
        assert_eq!(DlssMode::from_cli("balanced"), Some(DlssMode::Balanced));
        assert_eq!(DlssMode::from_cli("perf"), Some(DlssMode::Performance));
        assert_eq!(DlssMode::from_cli("ultra"), Some(DlssMode::UltraPerformance));
        assert_eq!(DlssMode::from_cli("bogus"), None);

        assert_eq!(DlssMode::Dlaa.fallback_render_size((2560, 1440)), (2560, 1440));
        assert_eq!(DlssMode::Quality.fallback_render_size((2560, 1440)), (1706, 960));
        assert_eq!(DlssMode::Performance.fallback_render_size((2560, 1440)), (1280, 720));
    }

    #[test]
    fn sanitize_clamps_corrupt_and_nan_settings() {
        let mut s = Settings::default();
        s.display.ui_scale = f32::NAN;
        s.audio.master = 9.0;
        s.audio.music = -3.0;
        s.audio.sfx = f32::INFINITY;
        s.controller.camera_sensitivity = 0.0;
        s.controller.deadzone = f32::NEG_INFINITY;
        s.sanitize();
        assert_eq!(s.display.ui_scale, 1.0);
        assert_eq!(s.audio.master, 1.0);
        assert_eq!(s.audio.music, 0.0);
        assert_eq!(s.audio.sfx, 1.0);
        assert_eq!(s.controller.camera_sensitivity, 0.4);
        assert_eq!(s.controller.deadzone, 0.15);
    }

    #[test]
    fn surface_relief_modes_parse_and_default_to_displacement() {
        assert_eq!(Display::default().surface_relief, SurfaceRelief::Displacement);
        assert_eq!(SurfaceRelief::from_cli("displacement"), Some(SurfaceRelief::Displacement));
        assert_eq!(SurfaceRelief::from_cli("3d"), Some(SurfaceRelief::Displacement));
        assert_eq!(SurfaceRelief::from_cli("parallax"), Some(SurfaceRelief::Parallax));
        assert_eq!(SurfaceRelief::from_cli("pom"), Some(SurfaceRelief::Parallax));
        assert_eq!(SurfaceRelief::from_cli("invalid"), None);
    }
}
