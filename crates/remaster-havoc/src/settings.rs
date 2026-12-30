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

    /// Converts a language detected by `r3-data` (from `ubi.ini` or OS locale).
    pub const fn from_detected(d: r3_data::install::DetectedLanguage) -> Self {
        match d {
            r3_data::install::DetectedLanguage::English => Self::English,
            r3_data::install::DetectedLanguage::French => Self::French,
            r3_data::install::DetectedLanguage::Spanish => Self::Spanish,
            r3_data::install::DetectedLanguage::Italian => Self::Italian,
            r3_data::install::DetectedLanguage::German => Self::German,
        }
    }
}

fn serialize_portable_path<S>(path: &Option<PathBuf>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    match path {
        Some(p) => {
            // Always serialize with forward slashes so TOML emits standard double-quoted
            // strings (`"C:/..."`) instead of single-quoted literal strings (`'C:\...'`),
            // keeping full compatibility with external launchers (e.g. RecompLauncher) that
            // patch `game_dir` in-place.
            let normalized = p.to_string_lossy().replace('\\', "/");
            serializer.serialize_some(&normalized)
        }
        None => serializer.serialize_none(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The game's data folder (`Gamedatabin`), or the game folder containing it.
    #[serde(serialize_with = "serialize_portable_path")]
    pub game_dir: Option<PathBuf>,
    /// Folder with reworked textures; unset means the default
    /// (`~/.local/share/remaster-havoc/rework` on Linux).
    #[serde(serialize_with = "serialize_portable_path")]
    pub rework_dir: Option<PathBuf>,
    pub language: Language,
    pub display: Display,
    pub audio: AudioSettings,
    pub mouse: MouseSettings,
    pub controller: ControllerSettings,
    pub keybinds: KeyBindings,
    pub updates: UpdateSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    /// Mouse camera / Look Mode / Shock Rocket sensitivity multiplier (`0.2..=3.0`).
    pub sensitivity: f32,
    /// Invert vertical mouse look & flight pitch.
    pub invert_y: bool,
    /// Invert horizontal mouse orbit yaw.
    pub invert_x: bool,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self { sensitivity: 1.0, invert_y: false, invert_x: false }
    }
}

/// Rebindable keyboard key covering printable keys, navigation, function keys, and modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BindKey {
    A, B, C, D, E, F, G, H, I, J, K, L, M,
    N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    #[serde(alias = "0")]
    Num0,
    #[serde(alias = "1")]
    Num1,
    #[serde(alias = "2")]
    Num2,
    #[serde(alias = "3")]
    Num3,
    #[serde(alias = "4")]
    Num4,
    #[serde(alias = "5")]
    Num5,
    #[serde(alias = "6")]
    Num6,
    #[serde(alias = "7")]
    Num7,
    #[serde(alias = "8")]
    Num8,
    #[serde(alias = "9")]
    Num9,
    #[serde(alias = "Spacebar")]
    Space,
    Tab,
    #[serde(alias = "Return")]
    Enter,
    Backspace,
    Shift,
    #[serde(alias = "Control")]
    Ctrl,
    Alt,
    #[serde(alias = "Up")]
    ArrowUp,
    #[serde(alias = "Down")]
    ArrowDown,
    #[serde(alias = "Left")]
    ArrowLeft,
    #[serde(alias = "Right")]
    ArrowRight,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    #[serde(alias = "-")]
    Minus,
    #[serde(alias = "=")]
    Equals,
    #[serde(alias = ",")]
    Comma,
    #[serde(alias = ".")]
    Period,
    #[serde(alias = "/")]
    Slash,
    #[serde(alias = ";")]
    Semicolon,
    #[serde(alias = "[")]
    OpenBracket,
    #[serde(alias = "]")]
    CloseBracket,
}

impl BindKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A", Self::B => "B", Self::C => "C", Self::D => "D",
            Self::E => "E", Self::F => "F", Self::G => "G", Self::H => "H",
            Self::I => "I", Self::J => "J", Self::K => "K", Self::L => "L",
            Self::M => "M", Self::N => "N", Self::O => "O", Self::P => "P",
            Self::Q => "Q", Self::R => "R", Self::S => "S", Self::T => "T",
            Self::U => "U", Self::V => "V", Self::W => "W", Self::X => "X",
            Self::Y => "Y", Self::Z => "Z",
            Self::Num0 => "0", Self::Num1 => "1", Self::Num2 => "2", Self::Num3 => "3",
            Self::Num4 => "4", Self::Num5 => "5", Self::Num6 => "6", Self::Num7 => "7",
            Self::Num8 => "8", Self::Num9 => "9",
            Self::Space => "Space", Self::Tab => "Tab", Self::Enter => "Enter", Self::Backspace => "Backspace",
            Self::Shift => "Shift", Self::Ctrl => "Ctrl", Self::Alt => "Alt",
            Self::ArrowUp => "Up", Self::ArrowDown => "Down", Self::ArrowLeft => "Left", Self::ArrowRight => "Right",
            Self::F1 => "F1", Self::F2 => "F2", Self::F3 => "F3", Self::F4 => "F4",
            Self::F5 => "F5", Self::F6 => "F6", Self::F7 => "F7", Self::F8 => "F8",
            Self::F9 => "F9", Self::F10 => "F10", Self::F11 => "F11", Self::F12 => "F12",
            Self::Minus => "-", Self::Equals => "=", Self::Comma => ",", Self::Period => ".",
            Self::Slash => "/", Self::Semicolon => ";", Self::OpenBracket => "[", Self::CloseBracket => "]",
        }
    }

    pub fn to_egui_key(self) -> Option<egui::Key> {
        use egui::Key;
        Some(match self {
            Self::A => Key::A, Self::B => Key::B, Self::C => Key::C, Self::D => Key::D,
            Self::E => Key::E, Self::F => Key::F, Self::G => Key::G, Self::H => Key::H,
            Self::I => Key::I, Self::J => Key::J, Self::K => Key::K, Self::L => Key::L,
            Self::M => Key::M, Self::N => Key::N, Self::O => Key::O, Self::P => Key::P,
            Self::Q => Key::Q, Self::R => Key::R, Self::S => Key::S, Self::T => Key::T,
            Self::U => Key::U, Self::V => Key::V, Self::W => Key::W, Self::X => Key::X,
            Self::Y => Key::Y, Self::Z => Key::Z,
            Self::Num0 => Key::Num0, Self::Num1 => Key::Num1, Self::Num2 => Key::Num2, Self::Num3 => Key::Num3,
            Self::Num4 => Key::Num4, Self::Num5 => Key::Num5, Self::Num6 => Key::Num6, Self::Num7 => Key::Num7,
            Self::Num8 => Key::Num8, Self::Num9 => Key::Num9,
            Self::Space => Key::Space, Self::Tab => Key::Tab, Self::Enter => Key::Enter, Self::Backspace => Key::Backspace,
            Self::Shift | Self::Ctrl | Self::Alt => return None,
            Self::ArrowUp => Key::ArrowUp, Self::ArrowDown => Key::ArrowDown,
            Self::ArrowLeft => Key::ArrowLeft, Self::ArrowRight => Key::ArrowRight,
            Self::F1 => Key::F1, Self::F2 => Key::F2, Self::F3 => Key::F3, Self::F4 => Key::F4,
            Self::F5 => Key::F5, Self::F6 => Key::F6, Self::F7 => Key::F7, Self::F8 => Key::F8,
            Self::F9 => Key::F9, Self::F10 => Key::F10, Self::F11 => Key::F11, Self::F12 => Key::F12,
            Self::Minus => Key::Minus, Self::Equals => Key::Equals, Self::Comma => Key::Comma,
            Self::Period => Key::Period, Self::Slash => Key::Slash, Self::Semicolon => Key::Semicolon,
            Self::OpenBracket => Key::OpenBracket, Self::CloseBracket => Key::CloseBracket,
        })
    }

    pub fn from_egui_key(key: egui::Key) -> Option<Self> {
        use egui::Key;
        Some(match key {
            Key::A => Self::A, Key::B => Self::B, Key::C => Self::C, Key::D => Self::D,
            Key::E => Self::E, Key::F => Self::F, Key::G => Self::G, Key::H => Self::H,
            Key::I => Self::I, Key::J => Self::J, Key::K => Self::K, Key::L => Self::L,
            Key::M => Self::M, Key::N => Self::N, Key::O => Self::O, Key::P => Self::P,
            Key::Q => Self::Q, Key::R => Self::R, Key::S => Self::S, Key::T => Self::T,
            Key::U => Self::U, Key::V => Self::V, Key::W => Self::W, Key::X => Self::X,
            Key::Y => Self::Y, Key::Z => Self::Z,
            Key::Num0 => Self::Num0, Key::Num1 => Self::Num1, Key::Num2 => Self::Num2, Key::Num3 => Self::Num3,
            Key::Num4 => Self::Num4, Key::Num5 => Self::Num5, Key::Num6 => Self::Num6, Key::Num7 => Self::Num7,
            Key::Num8 => Self::Num8, Key::Num9 => Self::Num9,
            Key::Space => Self::Space, Key::Tab => Self::Tab, Key::Enter => Self::Enter, Key::Backspace => Self::Backspace,
            Key::ArrowUp => Self::ArrowUp, Key::ArrowDown => Self::ArrowDown,
            Key::ArrowLeft => Self::ArrowLeft, Key::ArrowRight => Self::ArrowRight,
            Key::F1 => Self::F1, Key::F2 => Self::F2, Key::F3 => Self::F3, Key::F4 => Self::F4,
            Key::F5 => Self::F5, Key::F6 => Self::F6, Key::F7 => Self::F7, Key::F8 => Self::F8,
            Key::F9 => Self::F9, Key::F10 => Self::F10, Key::F11 => Self::F11, Key::F12 => Self::F12,
            Key::Minus => Self::Minus, Key::Equals => Self::Equals, Key::Comma => Self::Comma,
            Key::Period => Self::Period, Key::Slash => Self::Slash, Key::Semicolon => Self::Semicolon,
            Key::OpenBracket => Self::OpenBracket, Key::CloseBracket => Self::CloseBracket,
            _ => return None,
        })
    }

    pub fn is_down(self, i: &egui::InputState) -> bool {
        match self {
            Self::Shift => i.modifiers.shift,
            Self::Ctrl => i.modifiers.ctrl,
            Self::Alt => i.modifiers.alt,
            other => other.to_egui_key().is_some_and(|k| i.key_down(k)),
        }
    }

    pub fn is_pressed(self, i: &egui::InputState) -> bool {
        match self {
            Self::Shift => i.modifiers.shift,
            Self::Ctrl => i.modifiers.ctrl,
            Self::Alt => i.modifiers.alt,
            other => other.to_egui_key().is_some_and(|k| i.key_pressed(k)),
        }
    }

    /// Captures the first newly pressed rebindable key (or Shift/Ctrl/Alt) from an `egui::InputState`.
    pub fn capture_from_egui(i: &egui::InputState) -> Option<Self> {
        for ev in &i.events {
            if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                if *key == egui::Key::Escape {
                    return None;
                }
                if let Some(bk) = Self::from_egui_key(*key) {
                    return Some(bk);
                }
            }
        }
        if i.modifiers.shift {
            return Some(Self::Shift);
        }
        if i.modifiers.ctrl {
            return Some(Self::Ctrl);
        }
        if i.modifiers.alt {
            return Some(Self::Alt);
        }
        None
    }
}

/// Identifies one rebindable keyboard action shown in Controls settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindAction {
    MoveForward,
    MoveBack,
    MoveLeft,
    MoveRight,
    Jump,
    Shoot,
    Strafe,
    Crouch,
    Sneak,
    Grimace,
    Look,
    Quicksave,
    Quickload,
}

impl BindAction {
    pub const ALL: [BindAction; 13] = [
        Self::MoveForward,
        Self::MoveBack,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Jump,
        Self::Shoot,
        Self::Strafe,
        Self::Crouch,
        Self::Sneak,
        Self::Grimace,
        Self::Look,
        Self::Quicksave,
        Self::Quickload,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::MoveForward => "Move Forward",
            Self::MoveBack => "Move Back",
            Self::MoveLeft => "Move Left",
            Self::MoveRight => "Move Right",
            Self::Jump => "Jump / Helicopter",
            Self::Shoot => "Shoot / Charge Fist",
            Self::Strafe => "Strafe / Lock-on",
            Self::Crouch => "Crouch / Roll / Dive",
            Self::Sneak => "Sneak / Tiptoe",
            Self::Grimace => "Grimace (Black Lums)",
            Self::Look => "First-Person Look",
            Self::Quicksave => "Quicksave",
            Self::Quickload => "Quickload",
        }
    }

    #[allow(dead_code)]
    pub fn mouse_note(self) -> &'static str {
        match self {
            Self::Shoot => " + Left Click",
            Self::Strafe => " + Right Click",
            Self::Look => " + Middle Click",
            _ => "",
        }
    }

    pub fn get(self, kb: &KeyBindings) -> BindKey {
        match self {
            Self::MoveForward => kb.move_forward,
            Self::MoveBack => kb.move_back,
            Self::MoveLeft => kb.move_left,
            Self::MoveRight => kb.move_right,
            Self::Jump => kb.jump,
            Self::Shoot => kb.shoot,
            Self::Strafe => kb.strafe,
            Self::Crouch => kb.crouch,
            Self::Sneak => kb.sneak,
            Self::Grimace => kb.grimace,
            Self::Look => kb.look,
            Self::Quicksave => kb.quicksave,
            Self::Quickload => kb.quickload,
        }
    }

    pub fn set(self, kb: &mut KeyBindings, key: BindKey) {
        match self {
            Self::MoveForward => kb.move_forward = key,
            Self::MoveBack => kb.move_back = key,
            Self::MoveLeft => kb.move_left = key,
            Self::MoveRight => kb.move_right = key,
            Self::Jump => kb.jump = key,
            Self::Shoot => kb.shoot = key,
            Self::Strafe => kb.strafe = key,
            Self::Crouch => kb.crouch = key,
            Self::Sneak => kb.sneak = key,
            Self::Grimace => kb.grimace = key,
            Self::Look => kb.look = key,
            Self::Quicksave => kb.quicksave = key,
            Self::Quickload => kb.quickload = key,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyBindings {
    pub move_forward: BindKey,
    pub move_back: BindKey,
    pub move_left: BindKey,
    pub move_right: BindKey,
    pub jump: BindKey,
    pub shoot: BindKey,
    pub strafe: BindKey,
    pub crouch: BindKey,
    pub sneak: BindKey,
    pub grimace: BindKey,
    pub look: BindKey,
    pub quicksave: BindKey,
    pub quickload: BindKey,
}

impl KeyBindings {
    pub fn wasd() -> Self {
        Self {
            move_forward: BindKey::W,
            move_back: BindKey::S,
            move_left: BindKey::A,
            move_right: BindKey::D,
            jump: BindKey::Space,
            shoot: BindKey::K,
            strafe: BindKey::Shift,
            crouch: BindKey::C,
            sneak: BindKey::Alt,
            grimace: BindKey::G,
            look: BindKey::F,
            quicksave: BindKey::F5,
            quickload: BindKey::F9,
        }
    }

    /// Standard French AZERTY movement preset (`Z Q S D`).
    pub fn azerty() -> Self {
        Self {
            move_forward: BindKey::Z,
            move_left: BindKey::Q,
            ..Self::wasd()
        }
    }
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self::wasd()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Automatically check GitHub for newer Remaster Havoc releases on startup.
    pub check_on_startup: bool,
    /// When a newer release with a matching platform package is found, automatically
    /// download and install it in the background so it is ready on next restart.
    pub auto_update: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { check_on_startup: true, auto_update: false }
    }
}

/// Manual button-prompt icon style override for gamepads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptStyle {
    /// Detect automatically from controller USB/BT device name.
    #[default]
    Auto,
    Xbox,
    PlayStation,
    Nintendo,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControllerSettings {
    /// Right-stick camera and Shock Rocket look sensitivity multiplier (`0.4..=2.2`).
    pub camera_sensitivity: f32,
    /// Radial stick deadzone (`0.05..=0.35`).
    pub deadzone: f32,
    /// Invert vertical Right Stick camera & Shock Rocket pitch.
    pub invert_y: bool,
    /// Invert horizontal Right Stick camera orbit yaw.
    pub invert_x: bool,
    /// Button prompt icon style (`auto`, `xbox`, `playstation`, `nintendo`).
    pub prompt_style: PromptStyle,
    /// Enable controller force-feedback rumble on punches, hits, landings, and boosts.
    pub rumble: bool,
    /// Controller rumble intensity (`0.0..=1.0`).
    pub rumble_strength: f32,
}

impl Default for ControllerSettings {
    fn default() -> Self {
        Self {
            camera_sensitivity: 1.0,
            deadzone: 0.15,
            invert_y: false,
            invert_x: false,
            prompt_style: PromptStyle::Auto,
            rumble: true,
            rumble_strength: 0.75,
        }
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
    /// Automatically mute audio while the game window is unfocused in the background.
    pub mute_in_background: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master: 1.0,
            music: 0.8,
            sfx: 1.0,
            voice: 1.0,
            muted: false,
            mute_in_background: true,
        }
    }
}

/// Ultrawide HUD horizontal safe-zone framing for 21:9 & 32:9 displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HudSafeZone {
    /// Anchor HUD elements across the full display width.
    #[default]
    Edge,
    /// Constrain HUD elements inside a centered 21:9 frame on super-ultrawide displays.
    #[serde(alias = "21:9")]
    Ultrawide21x9,
    /// Constrain HUD elements inside a centered 16:9 frame on ultrawide displays.
    #[serde(alias = "16:9")]
    Standard16x9,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "DisplayRaw")]
pub struct Display {
    pub fullscreen: bool,
    pub vsync: bool,
    /// Size of menus and text relative to the default.
    pub ui_scale: f32,
    /// UI color theme (`system`, `light`, or `dark`). `system` follows OS dark mode
    /// and defaults to Light when the OS does not specify a dark preference.
    pub theme: ThemeMode,
    /// Classic 2003 graphics preset: switches off all modern shaders,
    /// models, textures, ray tracing, dynamic point light shadows, and post-FX
    /// at once (toggled anytime in-game with `F1`) without forgetting the
    /// individual modern preferences below.
    pub classic_graphics: bool,
    /// Gameplay HUD & Pause frame presentation: `Auto` uses the authentic
    /// 2003 Rayman 3 HUD whenever Classic 2003 graphics are active and the
    /// Remastered HUD otherwise; `Classic` keeps the 2003 HUD even with
    /// Remastered graphics.
    pub hud_style: HudStyle,
    /// Modern models: adds reworked 3D props, weapons, powerup cans, Shock Rocket,
    /// faceted gems, vehicles, and custom `rework/meshes/` overrides; characters stay the same.
    pub updated_models: bool,
    /// Updated textures: replaces select textures (cobwebs, metals, character/prop PBR)
    /// and enhances original textures with extra surface detail, bump/POM, micro-grain,
    /// wetness, and sparkle.
    pub updated_textures: bool,
    /// Modern water & glass: refractive animated water, ocean waves, ripples,
    /// planar mirrors, glass, crystals, and soap/arcane bubbles.
    pub modern_water_glass: bool,
    /// Modern foliage & cloth: 3D grass/moss shells, scattered plants & pebbles,
    /// wind-swaying trees, cloth physics, and snow/sand footprints.
    pub modern_foliage_cloth: bool,
    /// Modern effects & atmosphere: 3D volumetric flames & smoke, god rays, lens flares,
    /// heat haze, 3D vortex cyclone, refraction shockwaves, rain, atmospheric particles,
    /// and HDR bloom.
    pub modern_vfx: bool,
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
    /// Gameplay vertical field of view in degrees (`50..=105`, default `65`).
    pub fov_deg: f32,
    /// Optional frame rate cap (Main Menu also caps gently at 120 FPS when VSync is off).
    pub fps_cap: FpsCap,
    /// Overall Remastered visual quality preset (`Low`, `Medium`, `High`, `Ultra`).
    pub quality: GraphicsQuality,
    /// Internal render resolution scale (`0.50..=1.00`, used when DLSS is off/unavailable).
    pub render_scale: f32,
    /// Modern lighting (Ray Tracing master switch): enables real-time ray-traced
    /// global illumination, shadows, and reflections — even with original 2003
    /// textures, models, and environment. Heavy on performance.
    pub modern_lighting: bool,
    /// Real-time ray-traced multi-bounce Global Illumination (`F4` live toggle).
    pub rt_gi: bool,
    /// Real-time ray-traced soft sun & local torch shadows across world and characters.
    pub rt_shadows: bool,
    /// Hybrid screen-space + world-space ray-traced reflections at any angle.
    pub rt_reflections: bool,
    /// Ultrawide HUD safe-zone margin (`edge`, `ultrawide21x9`, `standard16x9`).
    pub hud_safe_zone: HudSafeZone,
    /// Display brightness / gamma multiplier (`0.60..=1.50`, default `1.0`).
    pub brightness: f32,
    /// Display contrast multiplier (`0.75..=1.35`, default `1.0`).
    pub contrast: f32,
    /// Automatically pause active gameplay when the window loses focus (Alt+Tab).
    pub pause_on_focus_loss: bool,
    /// Third-person orbit camera pullback multiplier (`0.75..=1.45`, default `1.0`).
    pub camera_distance: f32,
    /// Gently re-center the orbit camera behind Rayman while running.
    pub camera_auto_center: bool,
    /// Optional Score-Attack / Speedrun HUD showing Combo Timer bar, Stage Score/Rank & IGT.
    pub speedrun_hud: bool,
    /// Expanded performance HUD with rolling 64-frame frametime graph & GPU/DLSS info (`Shift+F3`).
    pub show_perf_graph: bool,
}

/// Backward-compatible TOML deserializer for [`Display`] that seamlessly migrates
/// legacy `modern_materials` and `experimental_gi` / standalone `rt_*` settings.
#[derive(Deserialize)]
#[serde(default)]
struct DisplayRaw {
    fullscreen: bool,
    vsync: bool,
    ui_scale: f32,
    theme: ThemeMode,
    classic_graphics: bool,
    hud_style: HudStyle,
    modern_materials: Option<bool>,
    updated_models: bool,
    updated_textures: Option<bool>,
    modern_water_glass: Option<bool>,
    modern_foliage_cloth: Option<bool>,
    modern_vfx: Option<bool>,
    ambient_ripples: bool,
    character_shadows: bool,
    dynamic_lights: bool,
    light_shadows: LightShadows,
    character_ai: bool,
    show_fps: bool,
    dlss: DlssMode,
    fov_deg: f32,
    fps_cap: FpsCap,
    quality: GraphicsQuality,
    render_scale: f32,
    modern_lighting: Option<bool>,
    #[serde(alias = "experimental_gi")]
    rt_gi: bool,
    rt_shadows: bool,
    rt_reflections: bool,
    hud_safe_zone: HudSafeZone,
    brightness: f32,
    contrast: f32,
    pause_on_focus_loss: bool,
    camera_distance: f32,
    camera_auto_center: bool,
    speedrun_hud: bool,
    show_perf_graph: bool,
}

impl Default for DisplayRaw {
    fn default() -> Self {
        let d = Display::default();
        Self {
            fullscreen: d.fullscreen,
            vsync: d.vsync,
            ui_scale: d.ui_scale,
            theme: d.theme,
            classic_graphics: d.classic_graphics,
            hud_style: d.hud_style,
            modern_materials: None,
            updated_models: d.updated_models,
            updated_textures: None,
            modern_water_glass: None,
            modern_foliage_cloth: None,
            modern_vfx: None,
            ambient_ripples: d.ambient_ripples,
            character_shadows: d.character_shadows,
            dynamic_lights: d.dynamic_lights,
            light_shadows: d.light_shadows,
            character_ai: d.character_ai,
            show_fps: d.show_fps,
            dlss: d.dlss,
            fov_deg: d.fov_deg,
            fps_cap: d.fps_cap,
            quality: d.quality,
            render_scale: d.render_scale,
            modern_lighting: None,
            rt_gi: d.rt_gi,
            rt_shadows: d.rt_shadows,
            rt_reflections: d.rt_reflections,
            hud_safe_zone: d.hud_safe_zone,
            brightness: d.brightness,
            contrast: d.contrast,
            pause_on_focus_loss: d.pause_on_focus_loss,
            camera_distance: d.camera_distance,
            camera_auto_center: d.camera_auto_center,
            speedrun_hud: d.speedrun_hud,
            show_perf_graph: d.show_perf_graph,
        }
    }
}

impl From<DisplayRaw> for Display {
    fn from(raw: DisplayRaw) -> Self {
        let legacy_mm = raw.modern_materials.unwrap_or(true);
        let any_rt = raw.rt_gi || raw.rt_shadows || raw.rt_reflections;
        Self {
            fullscreen: raw.fullscreen,
            vsync: raw.vsync,
            ui_scale: raw.ui_scale,
            theme: raw.theme,
            classic_graphics: raw.classic_graphics,
            hud_style: raw.hud_style,
            updated_models: raw.updated_models,
            updated_textures: raw.updated_textures.unwrap_or(legacy_mm),
            modern_water_glass: raw.modern_water_glass.unwrap_or(legacy_mm),
            modern_foliage_cloth: raw.modern_foliage_cloth.unwrap_or(legacy_mm),
            modern_vfx: raw.modern_vfx.unwrap_or(legacy_mm),
            ambient_ripples: raw.ambient_ripples,
            character_shadows: raw.character_shadows,
            dynamic_lights: raw.dynamic_lights,
            light_shadows: raw.light_shadows,
            character_ai: raw.character_ai,
            show_fps: raw.show_fps,
            dlss: raw.dlss,
            fov_deg: raw.fov_deg,
            fps_cap: raw.fps_cap,
            quality: raw.quality,
            render_scale: raw.render_scale,
            modern_lighting: raw.modern_lighting.unwrap_or(any_rt),
            rt_gi: raw.rt_gi,
            rt_shadows: raw.rt_shadows,
            rt_reflections: raw.rt_reflections,
            hud_safe_zone: raw.hud_safe_zone,
            brightness: raw.brightness,
            contrast: raw.contrast,
            pause_on_focus_loss: raw.pause_on_focus_loss,
            camera_distance: raw.camera_distance,
            camera_auto_center: raw.camera_auto_center,
            speedrun_hud: raw.speedrun_hud,
            show_perf_graph: raw.show_perf_graph,
        }
    }
}

/// User interface color theme mode for menus and dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the OS/desktop preference; defaults to Light when unspecified.
    #[default]
    System,
    /// Light theme.
    Light,
    /// Dark theme.
    Dark,
}

impl ThemeMode {
    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "system" | "auto" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// Active per-feature experimental Ray Tracing toggles (all off in Classic 2003 mode).
/// Active modular modern rendering feature flags resolved from [`Display`]
/// (all forced `false` in Classic 2003 mode). Each pillar is completely independent
/// so players can mix original 2003 textures/environment with Modern lighting (RT),
/// Modern models, Modern water & glass, etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderFeatures {
    /// Reworked 3D props, weapons, powerups, gems, vehicles, and fur (characters stay original).
    pub modern_models: bool,
    /// Replaced/procedural textures (cobwebs, metals, character/prop PBR) + POM, bump,
    /// micro-grain, wetness, and snow sparkle.
    pub updated_textures: bool,
    /// Refractive animated water, ocean waves, ripples, planar mirrors, glass, crystals, and bubbles.
    pub modern_water_glass: bool,
    /// 3D grass/moss shells, scattered plants & pebbles, wind sway, cloth physics, and footprints.
    pub modern_foliage_cloth: bool,
    /// Volumetric flames/smoke, god rays, lens flares, heat haze, 3D vortex, shockwaves,
    /// rain, atmospheric particles, and HDR bloom.
    pub modern_vfx: bool,
}

impl RenderFeatures {
    pub const CLASSIC: Self = Self {
        modern_models: false,
        updated_textures: false,
        modern_water_glass: false,
        modern_foliage_cloth: false,
        modern_vfx: false,
    };

    pub const ALL: Self = Self {
        modern_models: true,
        updated_textures: true,
        modern_water_glass: true,
        modern_foliage_cloth: true,
        modern_vfx: true,
    };

    pub const fn any(self) -> bool {
        self.modern_models
            || self.updated_textures
            || self.modern_water_glass
            || self.modern_foliage_cloth
            || self.modern_vfx
    }
}

/// Active Modern Lighting (Ray Tracing) feature toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RayTracingConfig {
    pub gi: bool,
    pub shadows: bool,
    pub reflections: bool,
}

impl RayTracingConfig {
    pub const OFF: Self = Self { gi: false, shadows: false, reflections: false };

    pub fn any(self) -> bool {
        self.gi || self.shadows || self.reflections
    }
}

/// Gameplay HUD presentation style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudStyle {
    /// Automatically matches Graphics Mode (Classic 2003 HUD in Classic mode, Remastered HUD otherwise).
    #[default]
    Auto,
    /// Clean modern widescreen HUD regardless of Graphics Mode.
    Modern,
    /// Authentic 2003 Rayman 3 HUD (mechanical score odometer, Rayman eyes lifebar, rainbow superpower wheel).
    Classic,
}

impl HudStyle {
    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "modern" | "remastered" => Some(Self::Modern),
            "classic" | "2003" | "original" => Some(Self::Classic),
            _ => None,
        }
    }
}

/// Optional frame-rate ceiling when VSync is disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FpsCap {
    #[default]
    Off,
    Fps60,
    Fps120,
    Fps144,
    Fps240,
}

impl FpsCap {
    pub fn limit_hz(self) -> Option<u32> {
        match self {
            Self::Off => None,
            Self::Fps60 => Some(60),
            Self::Fps120 => Some(120),
            Self::Fps144 => Some(144),
            Self::Fps240 => Some(240),
        }
    }
}

/// Remastered visual quality preset scaling AO/SSR, god rays, shell grass layers, and scatter distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsQuality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl GraphicsQuality {
    pub fn godrays_enabled(self) -> bool {
        matches!(self, Self::High | Self::Ultra)
    }

    pub fn ssr_multiplier(self) -> f32 {
        match self {
            Self::Low => 0.0,
            Self::Medium => 0.45,
            Self::High => 1.0,
            Self::Ultra => 1.15,
        }
    }

    pub fn scatter_distance_scale(self) -> f32 {
        match self {
            Self::Low => 0.45,
            Self::Medium => 0.72,
            Self::High => 1.0,
            Self::Ultra => 1.35,
        }
    }

    pub fn shell_layer_fraction(self) -> f32 {
        match self {
            Self::Low => 0.35,
            Self::Medium => 0.65,
            Self::High => 1.0,
            Self::Ultra => 1.0,
        }
    }

    /// Applies recommended per-feature defaults when the player clicks a quality preset.
    pub fn apply_to(self, d: &mut Display) {
        d.quality = self;
        match self {
            Self::Low => {
                d.light_shadows = LightShadows::Off;
                d.ambient_ripples = false;
            }
            Self::Medium => {
                d.light_shadows = LightShadows::Few;
                d.ambient_ripples = true;
            }
            Self::High => {
                d.light_shadows = LightShadows::Few;
                d.ambient_ripples = true;
            }
            Self::Ultra => {
                d.light_shadows = LightShadows::Many;
                d.ambient_ripples = true;
            }
        }
    }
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
    #[cfg_attr(not(any(target_os = "linux", target_os = "windows")), allow(dead_code))]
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
    #[cfg_attr(not(any(target_os = "linux", target_os = "windows")), allow(dead_code))]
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
            LightShadows::Few => 6,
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
            mouse: MouseSettings::default(),
            controller: ControllerSettings::default(),
            keybinds: KeyBindings::default(),
            updates: UpdateSettings::default(),
        }
    }
}

impl Display {
    /// Active independent visual feature toggles (all off when Classic 2003 Graphics is enabled).
    pub fn effective_features(&self) -> RenderFeatures {
        if self.classic_graphics {
            RenderFeatures::CLASSIC
        } else {
            RenderFeatures {
                modern_models: self.updated_models,
                updated_textures: self.updated_textures,
                modern_water_glass: self.modern_water_glass,
                modern_foliage_cloth: self.modern_foliage_cloth,
                modern_vfx: self.modern_vfx,
            }
        }
    }

    /// Whether the modern HDR rendering pipeline (any visual upgrade OR Modern lighting RT)
    /// is active. Allows Ray Tracing to run cleanly even on 100% original 2003 textures,
    /// models, and environment!
    pub fn effective_modern(&self) -> bool {
        !self.classic_graphics && (self.effective_features().any() || self.effective_ray_tracing().any())
    }

    /// Whether redesigned built-in & custom `.obj` models are active.
    pub fn effective_updated_models(&self) -> bool {
        self.effective_features().modern_models
    }

    /// Whether ambient ripples are active on modern water surfaces.
    pub fn effective_ambient_ripples(&self) -> bool {
        self.effective_features().modern_water_glass && self.ambient_ripples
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

    /// Whether the authentic 2003 Rayman 3 in-game HUD and classic pause frame are active.
    pub fn effective_classic_hud(&self) -> bool {
        match self.hud_style {
            HudStyle::Auto => self.classic_graphics,
            HudStyle::Modern => false,
            HudStyle::Classic => true,
        }
    }

    /// Effective Modern Lighting (Ray Tracing) toggles — independent of `updated_textures`,
    /// `updated_models`, and environment toggles, disabled only in Classic 2003 mode (`F1`).
    pub fn effective_ray_tracing(&self) -> RayTracingConfig {
        if !self.classic_graphics && self.modern_lighting {
            RayTracingConfig {
                gi: self.rt_gi,
                shadows: self.rt_shadows,
                reflections: self.rt_reflections,
            }
        } else {
            RayTracingConfig::OFF
        }
    }

    /// Toggles the master Modern Lighting (Ray Tracing) switch. Enabling it for the first time
    /// when all sub-toggles are off automatically activates RT GI, RT Shadows, and RT Reflections.
    pub fn set_modern_lighting(&mut self, on: bool) {
        self.modern_lighting = on;
        if on && !self.rt_gi && !self.rt_shadows && !self.rt_reflections {
            self.rt_gi = true;
            self.rt_shadows = true;
            self.rt_reflections = true;
        }
    }
}

impl Default for Display {
    fn default() -> Self {
        Self {
            fullscreen: false,
            vsync: true,
            ui_scale: 1.0,
            theme: ThemeMode::default(),
            classic_graphics: false,
            hud_style: HudStyle::Auto,
            updated_models: true,
            updated_textures: true,
            modern_water_glass: true,
            modern_foliage_cloth: true,
            modern_vfx: true,
            ambient_ripples: true,
            character_shadows: true,
            dynamic_lights: true,
            light_shadows: LightShadows::default(),
            character_ai: true,
            show_fps: true,
            dlss: DlssMode::default(),
            fov_deg: 65.0,
            fps_cap: FpsCap::default(),
            quality: GraphicsQuality::default(),
            render_scale: 1.0,
            modern_lighting: false,
            rt_gi: false,
            rt_shadows: false,
            rt_reflections: false,
            hud_safe_zone: HudSafeZone::Edge,
            brightness: 1.0,
            contrast: 1.0,
            pause_on_focus_loss: true,
            camera_distance: 1.0,
            camera_auto_center: true,
            speedrun_hud: false,
            show_perf_graph: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    if let Some(p) = crate::launcher::settings_path() {
        return Some(p);
    }
    dirs::config_dir().map(|d| d.join("remaster-havoc").join("settings.toml"))
}

fn toml_has_language_key(text: &str) -> bool {
    toml::from_str::<toml::Value>(text)
        .ok()
        .and_then(|v| v.as_table().map(|t| t.contains_key("language")))
        .unwrap_or(false)
}

/// Repairs a single mangled path assignment line such as RecompLauncher's in-place
/// overwrite of a single-quoted Windows path with spaces:
/// `game_dir = "C:/Program Files (x86)/.../Rayman 3" Files (x86)/...\Gamedatabin'`
/// -> `game_dir = "C:/Program Files (x86)/.../Rayman 3"`.
fn repair_mangled_path_line(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let key = if trimmed.starts_with("game_dir") {
        "game_dir"
    } else if trimmed.starts_with("rework_dir") {
        "rework_dir"
    } else {
        return None;
    };
    let rest = trimmed[key.len()..].trim_start();
    let after_eq = rest.strip_prefix('=')?.trim_start();
    if !after_eq.starts_with('"') {
        return None;
    }
    let bytes = after_eq.as_bytes();
    let mut i = 1usize;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            let tail = after_eq[i + 1..].trim();
            if !tail.is_empty() && !tail.starts_with('#') {
                return Some(format!("{key} = {}", &after_eq[..=i]));
            }
            return None;
        }
        i += 1;
    }
    None
}

/// Attempts to recover a corrupted `settings.toml` without wiping unrelated user settings.
/// First repairs mangled `game_dir`/`rework_dir` lines; if parsing still fails, drops
/// only the individual offending key line(s) (never `[section]` headers) up to 4 times.
fn recover_corrupted_toml(text: &str) -> Option<(Settings, String)> {
    let mut lines: Vec<String> = text.lines().map(ToOwned::to_owned).collect();
    let mut changed = false;
    for line in &mut lines {
        if let Some(fixed) = repair_mangled_path_line(line) {
            *line = fixed;
            changed = true;
        }
    }
    if changed {
        let candidate = lines.join("\n");
        if let Ok(parsed) = toml::from_str::<Settings>(&candidate) {
            return Some((parsed, candidate));
        }
    }
    for _ in 0..4 {
        let candidate = lines.join("\n");
        let Err(err) = toml::from_str::<Settings>(&candidate) else {
            return Some((toml::from_str::<Settings>(&candidate).ok()?, candidate));
        };
        let Some(span) = err.span() else { break };
        let mut offset = 0usize;
        let mut bad_idx = None;
        for (idx, l) in lines.iter().enumerate() {
            let next = offset + l.len() + 1;
            if span.start <= next {
                bad_idx = Some(idx);
                break;
            }
            offset = next;
        }
        let Some(idx) = bad_idx else { break };
        let t = lines[idx].trim();
        if t.is_empty() || t.starts_with('[') {
            break;
        }
        lines[idx].clear();
    }
    let final_text = lines.join("\n");
    toml::from_str::<Settings>(&final_text).ok().map(|s| (s, final_text))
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
        self.display.fov_deg = clamp_finite(self.display.fov_deg, 65.0, 50.0, 105.0);
        self.display.render_scale = clamp_finite(self.display.render_scale, 1.0, 0.50, 1.0);
        self.display.brightness = clamp_finite(self.display.brightness, 1.0, 0.60, 1.50);
        self.display.contrast = clamp_finite(self.display.contrast, 1.0, 0.75, 1.35);
        self.display.camera_distance = clamp_finite(self.display.camera_distance, 1.0, 0.75, 1.45);
        self.audio.master = clamp_finite(self.audio.master, 1.0, 0.0, 1.0);
        self.audio.music = clamp_finite(self.audio.music, 0.8, 0.0, 1.0);
        self.audio.sfx = clamp_finite(self.audio.sfx, 1.0, 0.0, 1.0);
        self.audio.voice = clamp_finite(self.audio.voice, 1.0, 0.0, 1.0);
        self.mouse.sensitivity = clamp_finite(self.mouse.sensitivity, 1.0, 0.2, 3.0);
        self.controller.camera_sensitivity = clamp_finite(self.controller.camera_sensitivity, 1.0, 0.4, 2.2);
        self.controller.deadzone = clamp_finite(self.controller.deadzone, 0.15, 0.05, 0.35);
        self.controller.rumble_strength = clamp_finite(self.controller.rumble_strength, 0.75, 0.0, 1.0);
    }

    #[allow(dead_code)]
    pub fn load() -> Self {
        Self::load_with_game_dir_hint(None)
    }

    pub fn load_with_game_dir_hint(game_dir_hint: Option<&std::path::Path>) -> Self {
        let p = path();
        Self::load_from_path_with_hint(p.as_deref(), game_dir_hint)
    }

    fn load_from_path_with_hint(
        path: Option<&std::path::Path>,
        game_dir_hint: Option<&std::path::Path>,
    ) -> Self {
        let apply_initial_language = |settings: &mut Self, hint: Option<&std::path::Path>| {
            if let Some((detected, source)) = r3_data::install::detect_preferred_language(hint) {
                let lang = Language::from_detected(detected);
                log::info!("Auto-detected initial language {:?} from {}", lang, source);
                settings.language = lang;
            }
        };

        let mut settings = match path.and_then(|p| std::fs::read_to_string(p).ok().map(|text| (p, text))) {
            Some((p, text)) => match toml::from_str::<Self>(&text) {
                Ok(mut parsed) => {
                    if !toml_has_language_key(&text) {
                        let effective_game_dir = parsed
                            .game_dir
                            .as_deref()
                            .filter(|d| d.exists() || game_dir_hint.is_none())
                            .or(game_dir_hint)
                            .map(std::path::Path::to_path_buf);
                        apply_initial_language(&mut parsed, effective_game_dir.as_deref());
                    }
                    parsed
                }
                Err(e) => {
                    if let Some((mut recovered, clean_text)) = recover_corrupted_toml(&text) {
                        log::warn!(
                            "{}: recovered settings after TOML parse error ({e}); re-saving cleanly",
                            p.display()
                        );
                        if !toml_has_language_key(&clean_text) {
                            let effective_game_dir = recovered
                                .game_dir
                                .as_deref()
                                .filter(|d| d.exists() || game_dir_hint.is_none())
                                .or(game_dir_hint)
                                .map(std::path::Path::to_path_buf);
                            apply_initial_language(&mut recovered, effective_game_dir.as_deref());
                        }
                        recovered.sanitize();
                        if let Ok(rewritten) = toml::to_string_pretty(&recovered) {
                            let _ = crate::save::write_atomic(p, &rewritten);
                        }
                        recovered
                    } else {
                        log::warn!("{}: {e}; using defaults", p.display());
                        let mut defaults = Self::default();
                        apply_initial_language(&mut defaults, game_dir_hint);
                        defaults
                    }
                }
            },
            None => {
                let mut defaults = Self::default();
                if crate::launcher::is_big_picture() {
                    defaults.display.fullscreen = true;
                }
                apply_initial_language(&mut defaults, game_dir_hint);
                defaults
            }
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
        if let Err(e) = crate::save::write_atomic(&path, &text) {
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
    fn partial_recomplauncher_toml_parses_with_defaults() {
        let sample = r#"
game_dir = "C:/Games/Rayman 3"
language = "german"

[display]
fullscreen = true
vsync = false
fps_cap = "fps144"
fov_deg = 75.0
ui_scale = 1.25
show_fps = false
classic_graphics = false
quality = "ultra"
updated_models = true
dlss = "ultra_performance"
render_scale = 0.85
light_shadows = "many"
rt_gi = true
rt_shadows = true
rt_reflections = false

[audio]
muted = false
master = 0.75
music = 0.60
sfx = 0.90
voice = 1.00

[mouse]
sensitivity = 1.5
invert_y = true

[controller]
camera_sensitivity = 1.3
deadzone = 0.12
invert_y = true
rumble = true
rumble_strength = 0.50
"#;
        let parsed: Settings = toml::from_str(sample).expect("partial RecompLauncher TOML must parse");
        assert_eq!(parsed.game_dir, Some(PathBuf::from("C:/Games/Rayman 3")));
        assert_eq!(parsed.language, Language::German);
        assert!(parsed.display.fullscreen);
        assert!(!parsed.display.vsync);
        assert_eq!(parsed.display.fps_cap, FpsCap::Fps144);
        assert!((parsed.display.fov_deg - 75.0).abs() < 1e-4);
        assert!((parsed.display.ui_scale - 1.25).abs() < 1e-4);
        assert!(!parsed.display.show_fps);
        assert_eq!(parsed.display.quality, GraphicsQuality::Ultra);
        assert_eq!(parsed.display.dlss, DlssMode::UltraPerformance);
        assert!((parsed.display.render_scale - 0.85).abs() < 1e-4);
        assert_eq!(parsed.display.light_shadows, LightShadows::Many);
        assert!(parsed.display.modern_lighting);
        assert!(parsed.display.rt_gi && parsed.display.rt_shadows && !parsed.display.rt_reflections);
        assert!((parsed.audio.master - 0.75).abs() < 1e-4);
        assert!((parsed.mouse.sensitivity - 1.5).abs() < 1e-4);
        assert!(parsed.mouse.invert_y);
        assert!((parsed.controller.deadzone - 0.12).abs() < 1e-4);
        assert_eq!(parsed.keybinds, KeyBindings::default());
        assert_eq!(parsed.updates, UpdateSettings::default());
    }

    #[test]
    fn classic_graphics_overrides_modern_pillars_without_losing_preferences() {
        let mut d = Display::default();
        assert!(!d.classic_graphics);
        assert!(d.effective_modern());
        assert!(d.effective_updated_models());
        assert!(d.effective_character_shadows());
        assert!(d.effective_dynamic_lights());
        assert!(d.effective_light_shadow_slots() > 0);

        d.classic_graphics = true;
        assert!(!d.effective_modern());
        assert!(d.effective_classic_hud(), "Auto HUD style must switch to Classic 2003 HUD in Classic graphics mode");
        d.hud_style = HudStyle::Modern;
        assert!(!d.effective_classic_hud());
        d.classic_graphics = false;
        d.hud_style = HudStyle::Classic;
        assert!(d.effective_classic_hud(), "Classic HUD style must remain active even in Remastered graphics");
        d.hud_style = HudStyle::Auto;
        d.classic_graphics = true;
        assert!(!d.effective_updated_models());
        assert!(d.effective_character_shadows(), "Classic 2003 mode keeps authentic character drop shadows");
        assert!(d.effective_dynamic_lights(), "Classic 2003 mode keeps unshadowed diffuse sector lights");
        assert_eq!(d.effective_light_shadow_slots(), 0, "Classic 2003 mode disables modern point-light shadow cubes");

        // Switching back restores every configured modern preference intact.
        d.classic_graphics = false;
        assert!(d.effective_modern());
        assert!(d.effective_updated_models());
        d.updated_models = false;
        assert!(d.effective_modern());
        assert!(!d.effective_updated_models());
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
    fn legacy_surface_relief_key_in_settings_toml_is_ignored_cleanly() {
        let raw = r#"
[display]
fullscreen = true
modern_materials = true
surface_relief = "displacement"
dlss = "dlaa"
"#;
        let parsed: Settings = toml::from_str(raw).expect("old settings.toml with surface_relief must still parse");
        assert!(parsed.display.fullscreen);
        assert!(parsed.display.updated_textures);
        assert!(parsed.display.modern_water_glass);
        assert!(parsed.display.modern_foliage_cloth);
        assert!(parsed.display.modern_vfx);
        assert_eq!(parsed.display.dlss, DlssMode::Dlaa);
        assert_eq!(parsed.display.fov_deg, 65.0);
        assert_eq!(parsed.display.quality, GraphicsQuality::High);
        assert_eq!(parsed.display.render_scale, 1.0);
        assert_eq!(parsed.display.fps_cap, FpsCap::Off);
        assert_eq!(parsed.mouse.sensitivity, 1.0);
        assert!(parsed.controller.rumble);
        assert_eq!(parsed.keybinds, KeyBindings::wasd());
    }

    #[test]
    fn keybinds_presets_and_new_display_controls_round_trip() {
        let mut s = Settings::default();
        s.keybinds = KeyBindings::azerty();
        assert_eq!(s.keybinds.move_forward, BindKey::Z);
        assert_eq!(s.keybinds.move_left, BindKey::Q);
        s.display.fov_deg = 85.0;
        s.display.fps_cap = FpsCap::Fps144;
        s.display.render_scale = 0.75;
        s.display.set_modern_lighting(true);
        let rt_on = s.display.effective_ray_tracing();
        assert!(rt_on.gi && rt_on.shadows && rt_on.reflections && rt_on.any());
        // Original 2003 textures, models, and environment + Modern lighting (RT) ONLY must stay active!
        s.display.updated_models = false;
        s.display.updated_textures = false;
        s.display.modern_water_glass = false;
        s.display.modern_foliage_cloth = false;
        s.display.modern_vfx = false;
        assert!(!s.display.effective_features().any());
        assert!(s.display.effective_ray_tracing().any());
        assert!(s.display.effective_modern());
        // Classic 2003 F1 preset overrides everything cleanly without losing preferences.
        s.display.classic_graphics = true;
        assert!(!s.display.effective_ray_tracing().any());
        assert!(!s.display.effective_modern());
        s.display.classic_graphics = false;
        s.display.updated_models = true;
        s.display.updated_textures = true;
        s.display.modern_water_glass = true;
        s.display.modern_foliage_cloth = true;
        s.display.modern_vfx = true;
        GraphicsQuality::Low.apply_to(&mut s.display);
        assert_eq!(s.display.light_shadows, LightShadows::Off);
        assert!(!s.display.ambient_ripples);
        s.mouse.sensitivity = 1.6;
        s.mouse.invert_y = true;
        s.controller.invert_y = true;
        s.controller.rumble_strength = 0.5;

        let encoded = toml::to_string_pretty(&s).unwrap();
        let mut decoded: Settings = toml::from_str(&encoded).unwrap();
        decoded.sanitize();
        assert_eq!(decoded, s);

        // Out-of-bounds values clamp cleanly on sanitize.
        decoded.display.fov_deg = 200.0;
        decoded.display.render_scale = 0.10;
        decoded.mouse.sensitivity = 99.0;
        decoded.controller.rumble_strength = -5.0;
        decoded.sanitize();
        assert_eq!(decoded.display.fov_deg, 105.0);
        assert_eq!(decoded.display.render_scale, 0.50);
        assert_eq!(decoded.mouse.sensitivity, 3.0);
        assert_eq!(decoded.controller.rumble_strength, 0.0);
    }

    #[test]
    fn theme_mode_defaults_to_system_and_round_trips_toml() {
        let def = Settings::default();
        assert_eq!(def.display.theme, ThemeMode::System);

        // Existing settings.toml without `theme` must load cleanly as `System`.
        let legacy = "[display]\nfullscreen = false\nvsync = true\n";
        let parsed: Settings = toml::from_str(legacy).expect("legacy settings.toml without theme must load");
        assert_eq!(parsed.display.theme, ThemeMode::System);

        for (mode, expected_toml) in [
            (ThemeMode::System, "theme = \"system\""),
            (ThemeMode::Light, "theme = \"light\""),
            (ThemeMode::Dark, "theme = \"dark\""),
        ] {
            let mut s = Settings::default();
            s.display.theme = mode;
            let encoded = toml::to_string_pretty(&s).unwrap();
            assert!(encoded.contains(expected_toml), "expected {expected_toml} in:\n{encoded}");
            let decoded: Settings = toml::from_str(&encoded).unwrap();
            assert_eq!(decoded.display.theme, mode);
        }

        assert_eq!(ThemeMode::from_cli("system"), Some(ThemeMode::System));
        assert_eq!(ThemeMode::from_cli("auto"), Some(ThemeMode::System));
        assert_eq!(ThemeMode::from_cli("light"), Some(ThemeMode::Light));
        assert_eq!(ThemeMode::from_cli("dark"), Some(ThemeMode::Dark));
        assert_eq!(ThemeMode::from_cli("invalid"), None);
    }

    fn temp_settings_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rh-settings-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup_wine_prefix_with_ubi_ini(root: &std::path::Path, language_value: &str) -> PathBuf {
        let drive_c = root.join("drive_c");
        let ubi_dir = drive_c.join("windows").join("Ubisoft");
        let game_dir = drive_c.join("GOG Games").join("Rayman 3");
        std::fs::create_dir_all(&ubi_dir).unwrap();
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(
            ubi_dir.join("ubi.ini"),
            format!("[Rayman3]\r\nLanguage={language_value}\r\n"),
        )
        .unwrap();
        game_dir
    }

    #[test]
    fn first_launch_auto_detects_language_from_wine_prefix_ubi_ini() {
        let root = temp_settings_dir("first-launch-ubi");
        let game_dir = setup_wine_prefix_with_ubi_ini(&root.join("pfx"), "French");
        let missing_toml = root.join("settings.toml");

        let loaded = Settings::load_from_path_with_hint(Some(&missing_toml), Some(&game_dir));
        assert_eq!(loaded.language, Language::French);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn saved_language_strictly_overrides_ubi_ini() {
        let root = temp_settings_dir("manual-override");
        let game_dir = setup_wine_prefix_with_ubi_ini(&root.join("pfx"), "German");
        let settings_toml = root.join("settings.toml");
        std::fs::write(&settings_toml, "language = \"english\"\n").unwrap();

        let loaded = Settings::load_from_path_with_hint(Some(&settings_toml), Some(&game_dir));
        assert_eq!(loaded.language, Language::English);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn partial_settings_without_language_key_auto_detects_from_saved_game_dir() {
        let root = temp_settings_dir("partial-settings");
        let game_dir = setup_wine_prefix_with_ubi_ini(&root.join("pfx"), "Spanish");
        let settings_toml = root.join("settings.toml");
        let escaped = game_dir.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(&settings_toml, format!("game_dir = \"{escaped}\"\n")).unwrap();

        let loaded = Settings::load_from_path_with_hint(Some(&settings_toml), None);
        assert_eq!(loaded.game_dir, Some(game_dir));
        assert_eq!(loaded.language, Language::Spanish);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn windows_paths_serialize_with_forward_slashes_and_double_quotes() {
        let mut s = Settings::default();
        s.game_dir = Some(PathBuf::from(
            r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games\Rayman 3 Hoodlum Havoc\Gamedatabin",
        ));
        s.rework_dir = Some(PathBuf::from(r"D:\RECOMP-LAUNCHER\remaster-havoc\rework"));
        let toml_text = toml::to_string_pretty(&s).expect("serialize");
        assert!(
            toml_text.contains(
                "game_dir = \"C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3 Hoodlum Havoc/Gamedatabin\""
            ),
            "expected double-quoted forward-slash game_dir, got:\n{toml_text}"
        );
        assert!(
            toml_text.contains("rework_dir = \"D:/RECOMP-LAUNCHER/remaster-havoc/rework\""),
            "expected double-quoted forward-slash rework_dir, got:\n{toml_text}"
        );
        assert!(!toml_text.contains("game_dir = '"), "must never emit single-quoted TOML literal path");
        let parsed: Settings = toml::from_str(&toml_text).expect("round-trip");
        assert_eq!(
            parsed.game_dir.as_deref().and_then(|p| p.to_str()),
            Some("C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3 Hoodlum Havoc/Gamedatabin")
        );
    }

    #[test]
    fn corrupted_recomplauncher_game_dir_line_recovers_all_settings() {
        let mangled = r#"game_dir = "C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3 Hoodlum Havoc" Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3 Hoodlum Havoc\Gamedatabin'
language = "spanish"

[display]
fullscreen = true
fov_deg = 82.0
dlss = "dlaa"

[audio]
master = 0.65
"#;
        let root = temp_settings_dir("recover-recomplauncher");
        let file = root.join("settings.toml");
        std::fs::write(&file, mangled).expect("write mangled settings");

        let loaded = Settings::load_from_path_with_hint(Some(&file), None);
        assert_eq!(
            loaded.game_dir.as_deref().and_then(|p| p.to_str()),
            Some("C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3 Hoodlum Havoc")
        );
        assert_eq!(loaded.language, Language::Spanish);
        assert!(loaded.display.fullscreen);
        assert!((loaded.display.fov_deg - 82.0).abs() < 1e-4);
        assert_eq!(loaded.display.dlss, DlssMode::Dlaa);
        assert!((loaded.audio.master - 0.65).abs() < 1e-4);

        let healed = std::fs::read_to_string(&file).expect("read healed settings");
        let reparsed: Settings = toml::from_str(&healed).expect("healed settings must parse cleanly");
        assert_eq!(reparsed.language, Language::Spanish);
        assert!(reparsed.display.fullscreen);
        let _ = std::fs::remove_dir_all(&root);
    }
}
