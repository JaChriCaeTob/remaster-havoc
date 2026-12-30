//! Look of the menus: adaptive Light (Fairy Council daylight) and Dark (night)
//! palettes with automatic OS theme detection (defaulting to Light when the OS
//! does not specify a dark theme). Fonts come from the font roles (see
//! `crate::fonts`): built in are Lilita One for titles and Inter for text
//! (both SIL Open Font License, see assets/fonts).

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "linux")]
use std::sync::OnceLock;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, StrokeKind};
use egui_wgpu::wgpu;
use egui_winit::winit::window::Theme as WinitTheme;

use crate::fonts::{FontSet, Role};
use crate::settings::ThemeMode;

/// Canonical Dark / HUD-overlay palette constants.
///
/// Kept available for 3D in-game HUD overlays (`crate::hud`, in-game 3D toasts)
/// that sit directly over bright 3D scenes (sky, snow, sand) and therefore
/// always use high-contrast dark translucent backdrops.
pub const NIGHT: Color32 = Color32::from_rgb(0x1e, 0x14, 0x33); // dark background
pub const NIGHT_DEEP: Color32 = Color32::from_rgb(0x13, 0x0c, 0x22); // dark background, bottom
pub const DUSK: Color32 = Color32::from_rgb(0x2e, 0x21, 0x50); // dark surfaces
pub const DUSK_HI: Color32 = Color32::from_rgb(0x3b, 0x2c, 0x63); // dark hovered surface
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0xc8, 0x45); // dark selection, primary actions
pub const EMERALD: Color32 = Color32::from_rgb(0x63, 0xd4, 0x9b); // dark ready, complete
pub const MIST: Color32 = Color32::from_rgb(0xec, 0xe6, 0xf7); // dark primary text
pub const LILAC: Color32 = Color32::from_rgb(0x9c, 0x92, 0xb8); // dark secondary text
pub const BERRY: Color32 = Color32::from_rgb(0xf2, 0x54, 0x5b); // dark errors, destructive

/// Semantic UI palette shared by all menu screens, dialogs, and pause overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiPalette {
    pub dark: bool,
    /// Primary window canvas (top of menu gradient) & modal panel base.
    pub bg: Color32,
    /// Secondary canvas (bottom of menu gradient).
    pub bg_deep: Color32,
    /// Elevated card surface (hero cards, world cards, detail panes).
    pub card: Color32,
    /// Hovered / active elevated card fill.
    pub card_hi: Color32,
    /// Subtle hovered card state.
    pub card_hover: Color32,
    /// Interactive control surface (buttons, segmented track, status pills).
    pub surface: Color32,
    /// Hovered control surface & focused row backdrop tint.
    pub surface_hi: Color32,
    /// Recessed tracks, inset badges, secondary sunken chips.
    pub recessed: Color32,
    /// Text-entry field fill.
    pub input_bg: Color32,
    /// Subtle border for cards, controls, and pills.
    pub border: Color32,
    /// Hairline divider between rows.
    pub divider: Color32,
    /// Primary accent (primary action buttons, active selection, links, underlines).
    pub accent: Color32,
    /// High-contrast foreground text on `accent`-filled buttons/badges.
    pub on_accent: Color32,
    /// Ready / complete / unlocked accent.
    pub emerald: Color32,
    /// High-contrast foreground text on `emerald`-filled buttons.
    pub on_emerald: Color32,
    /// Primary readable heading and body text.
    pub ink: Color32,
    /// Secondary / muted descriptive text.
    pub ink_muted: Color32,
    /// Error / destructive accent.
    pub berry: Color32,
    /// High-contrast foreground text on `berry`-filled buttons.
    pub on_berry: Color32,
    /// Cool cyan/cerulean accent (Quicksave, Bonus achievements, Improved notes).
    pub cyan: Color32,
    /// High-contrast foreground text on `cyan`-filled buttons.
    pub on_cyan: Color32,
    /// Warm gold/amber accent (Warnings, Cages, Trophies, Fixed notes).
    pub amber: Color32,
    /// Mint/jade accent (Matuvus).
    pub mint: Color32,
    /// Orchid/violet accent (Tribelles).
    pub violet: Color32,
    /// Update-available warning banner fill.
    pub warn_bg: Color32,
    /// Subtle top-right ambient radial glow color (`[r, g, b, a]` unmultiplied).
    pub glow_rgba: [u8; 4],
    /// Translucent backdrop scrim behind pause/modal overlays over 3D gameplay (`[r, g, b, a]` unmultiplied).
    pub scrim_rgba: [u8; 4],
    /// Muted card fill for locked worlds / unavailable quicksave panels.
    pub locked_card: Color32,
    /// Highlighted row fill for the player's current campaign stage.
    pub current_row: Color32,
    /// Unchecked toggle switch track color.
    pub toggle_track_off: Color32,
    /// Unchecked toggle switch thumb color.
    pub toggle_knob_off: Color32,
    /// Checked toggle switch thumb color.
    pub toggle_knob_on: Color32,
    /// Specular inner highlight inside the active menu `glow_dot`.
    pub glow_core: Color32,
}

/// Dark night theme (original Remaster Havoc palette).
pub const DARK: UiPalette = UiPalette {
    dark: true,
    bg: NIGHT,
    bg_deep: NIGHT_DEEP,
    card: DUSK,
    card_hi: DUSK_HI,
    card_hover: Color32::from_rgb(0x2f, 0x24, 0x4a),
    surface: DUSK,
    surface_hi: DUSK_HI,
    recessed: NIGHT_DEEP,
    input_bg: NIGHT_DEEP,
    border: DUSK_HI,
    divider: DUSK,
    accent: ACCENT,
    on_accent: NIGHT,
    emerald: EMERALD,
    on_emerald: NIGHT,
    ink: MIST,
    ink_muted: LILAC,
    berry: Color32::from_rgb(0xff, 0x66, 0x6d),
    on_berry: NIGHT,
    cyan: Color32::from_rgb(0x84, 0xe4, 0xff),
    on_cyan: NIGHT,
    amber: Color32::from_rgb(0xff, 0xa8, 0x38),
    mint: Color32::from_rgb(0x4c, 0xe0, 0xb3),
    violet: Color32::from_rgb(0xd8, 0x84, 0xff),
    warn_bg: Color32::from_rgb(0x3a, 0x25, 0x45),
    glow_rgba: [0x6b, 0x4f, 0xa8, 3],
    scrim_rgba: [0x13, 0x0c, 0x22, 160],
    locked_card: Color32::from_rgb(0x1a, 0x18, 0x24),
    current_row: Color32::from_rgb(0x30, 0x26, 0x4c),
    toggle_track_off: DUSK_HI,
    toggle_knob_off: LILAC,
    toggle_knob_on: NIGHT,
    glow_core: Color32::from_rgb(0xff, 0xf3, 0xc8),
};

/// Light Fairy Council daylight theme (default when OS is Light or unspecified).
pub const LIGHT: UiPalette = UiPalette {
    dark: false,
    bg: Color32::from_rgb(0xf6, 0xf3, 0xec),
    bg_deep: Color32::from_rgb(0xea, 0xe4, 0xf6),
    card: Color32::from_rgb(0xff, 0xff, 0xff),
    card_hi: Color32::from_rgb(0xf2, 0xed, 0xfc),
    card_hover: Color32::from_rgb(0xf7, 0xf4, 0xfd),
    surface: Color32::from_rgb(0xee, 0xe9, 0xf7),
    surface_hi: Color32::from_rgb(0xe0, 0xd8, 0xf0),
    recessed: Color32::from_rgb(0xe6, 0xe0, 0xf0),
    input_bg: Color32::from_rgb(0xff, 0xff, 0xff),
    border: Color32::from_rgb(0xcf, 0xc6, 0xe2),
    divider: Color32::from_rgb(0xdf, 0xd8, 0xec),
    accent: Color32::from_rgb(0x62, 0x36, 0xc4),
    on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
    emerald: Color32::from_rgb(0x13, 0x7a, 0x4b),
    on_emerald: Color32::from_rgb(0xff, 0xff, 0xff),
    ink: Color32::from_rgb(0x1e, 0x16, 0x30),
    ink_muted: Color32::from_rgb(0x56, 0x4c, 0x6e),
    berry: Color32::from_rgb(0xc4, 0x25, 0x33),
    on_berry: Color32::from_rgb(0xff, 0xff, 0xff),
    cyan: Color32::from_rgb(0x0d, 0x6c, 0x8a),
    on_cyan: Color32::from_rgb(0xff, 0xff, 0xff),
    amber: Color32::from_rgb(0xa8, 0x58, 0x00),
    mint: Color32::from_rgb(0x0f, 0x76, 0x5b),
    violet: Color32::from_rgb(0x7a, 0x2e, 0xb5),
    warn_bg: Color32::from_rgb(0xff, 0xf6, 0xe8),
    glow_rgba: [0xc8, 0xb4, 0xf2, 5],
    scrim_rgba: [0x18, 0x12, 0x28, 130],
    locked_card: Color32::from_rgb(0xee, 0xeb, 0xf4),
    current_row: Color32::from_rgb(0xf0, 0xe9, 0xfc),
    toggle_track_off: Color32::from_rgb(0xc8, 0xbe, 0xdc),
    toggle_knob_off: Color32::from_rgb(0xff, 0xff, 0xff),
    toggle_knob_on: Color32::from_rgb(0xff, 0xff, 0xff),
    glow_core: Color32::from_rgb(0xff, 0xf8, 0xe8),
};

impl UiPalette {
    /// Adapts a bright per-world accent RGB (authored for dark UI) so it retains
    /// strong contrast on light surfaces while preserving its original hue.
    pub fn adapt_accent(self, rgb: [u8; 3]) -> Color32 {
        let base = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        if self.dark {
            return base;
        }
        let lum = relative_luminance(base);
        if lum <= 0.20 {
            return base;
        }
        // Darken bright pastels cleanly for crisp text & border legibility on light cards.
        let scale = (0.20 / lum).sqrt().clamp(0.45, 0.72);
        Color32::from_rgb(
            (rgb[0] as f32 * scale).round() as u8,
            (rgb[1] as f32 * scale).round() as u8,
            (rgb[2] as f32 * scale).round() as u8,
        )
    }

    /// Subtle translucent tint fill of `color` appropriate for pills/chips in this theme.
    pub fn tint_fill(self, color: Color32) -> Color32 {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), if self.dark { 40 } else { 26 })
    }

    /// Returns `self.card` with slight translucency in Dark Mode and crisp opacity in Light Mode.
    pub fn card_fill(self) -> Color32 {
        if self.dark {
            self.card.gamma_multiply(0.92)
        } else {
            self.card
        }
    }

    /// Translucent modal card fill over 3D gameplay (Pause Menu, Cheats, Settings).
    pub fn modal_fill(self) -> Color32 {
        let base = if self.dark { self.bg } else { self.card };
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), if self.dark { 244 } else { 248 })
    }

    /// Subtle top-right ambient radial glow color.
    #[allow(dead_code)]
    pub fn glow_color(self) -> Color32 {
        let [r, g, b, a] = self.glow_rgba;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    /// Translucent backdrop scrim behind pause/modal overlays over 3D gameplay.
    pub fn scrim_color(self) -> Color32 {
        let [r, g, b, a] = self.scrim_rgba;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

static ACTIVE_DARK: AtomicBool = AtomicBool::new(false);

/// Returns `true` when Dark Mode is currently active.
pub fn is_dark() -> bool {
    ACTIVE_DARK.load(Ordering::Relaxed)
}

/// Returns the pure `UiPalette` for the given mode.
pub const fn palette(dark: bool) -> UiPalette {
    if dark { DARK } else { LIGHT }
}

/// Returns the currently active `UiPalette`.
pub fn current() -> UiPalette {
    palette(is_dark())
}

/// Window swapchain clear color matching the active UI backdrop (no black flash on Light Mode).
pub fn clear_color(dark: bool, is_srgb_surface: bool) -> wgpu::Color {
    let c = palette(dark).bg;
    let to_chan = |u: u8| {
        let s = f64::from(u) / 255.0;
        if is_srgb_surface {
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        } else {
            s
        }
    };
    wgpu::Color {
        r: to_chan(c.r()),
        g: to_chan(c.g()),
        b: to_chan(c.b()),
        a: 1.0,
    }
}

/// Computes WCAG 2.1 relative luminance (`0.0` black .. `1.0` white) for an sRGB color.
pub fn relative_luminance(c: Color32) -> f32 {
    let lin = |u: u8| {
        let s = f32::from(u) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// Computes the WCAG 2.1 contrast ratio (`1.0..=21.0`) between two opaque sRGB colors.
#[cfg(test)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Resolves whether the UI should render in Dark Mode (`true`) or Light Mode (`false`).
pub fn resolve_dark_mode(mode: ThemeMode, winit_theme: Option<WinitTheme>) -> bool {
    match mode {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => detect_system_dark_mode(winit_theme),
    }
}

/// Detects whether the host OS/desktop is explicitly configured for Dark Mode.
///
/// Precedence:
/// 1. `RH_THEME=light|dark` environment variable (testing/screenshot override).
/// 2. `winit::window::Window::theme()` (and live `WindowEvent::ThemeChanged`).
/// 3. On Linux when `winit` returns `None`, one-shot cached desktop probing:
///    - `GTK_THEME` environment variable (`:dark`/`-dark` vs `:light`/`-light`)
///    - `gsettings` `org.gnome.desktop.interface color-scheme` & `gtk-theme` (bounded timeout)
///    - GTK `settings.ini` (`gtk-3.0` / `gtk-4.0`)
///    - KDE `~/.config/kdeglobals` (`[Colors:Window] BackgroundNormal` or `ColorScheme`)
///    - XDG Desktop Portal `org.freedesktop.appearance color-scheme` via `dbus-send`
/// 4. Fallback when unspecified / no preference / minimal Xvfb container: `false` (Light Mode).
pub fn detect_system_dark_mode(winit_theme: Option<WinitTheme>) -> bool {
    if let Some(forced) = std::env::var("RH_THEME").ok().as_deref().and_then(parse_env_theme) {
        return forced;
    }
    match winit_theme {
        Some(WinitTheme::Dark) => return true,
        Some(WinitTheme::Light) => return false,
        None => {}
    }
    #[cfg(target_os = "linux")]
    {
        static LINUX_DARK: OnceLock<bool> = OnceLock::new();
        *LINUX_DARK.get_or_init(probe_linux_dark_mode)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn parse_env_theme(val: &str) -> Option<bool> {
    match val.trim().to_ascii_lowercase().as_str() {
        "dark" | "1" | "true" => Some(true),
        "light" | "0" | "false" => Some(false),
        _ => None,
    }
}

/// Parses a `GTK_THEME` value or GTK theme name for an explicit dark/light variant.
#[cfg(any(target_os = "linux", test))]
fn parse_gtk_theme_dark(raw: &str) -> Option<bool> {
    let s = raw.trim().trim_matches('\'').trim_matches('"').to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if s == "dark" || s.contains(":dark") || s.ends_with("-dark") || s.contains("-dark:") || s.ends_with("_dark") {
        return Some(true);
    }
    if s == "light" || s.contains(":light") || s.ends_with("-light") || s.contains("-light:") || s.ends_with("_light") {
        return Some(false);
    }
    None
}

/// Parses `gsettings get org.gnome.desktop.interface color-scheme` output.
/// Returns `None` for `'default'` so KDE/portal/GTK fallbacks can still report an explicit preference.
#[cfg(any(target_os = "linux", test))]
fn parse_gsettings_color_scheme(raw: &str) -> Option<bool> {
    let s = raw.trim().trim_matches('\'').trim_matches('"').to_ascii_lowercase();
    match s.as_str() {
        "prefer-dark" => Some(true),
        "prefer-light" => Some(false),
        _ => None,
    }
}

/// Parses `~/.config/gtk-3.0/settings.ini` or `gtk-4.0/settings.ini`.
#[cfg(any(target_os = "linux", test))]
fn parse_gtk_settings_ini(content: &str) -> Option<bool> {
    let mut theme_name: Option<bool> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else { continue };
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("gtk-application-prefer-dark-theme") {
            match val.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => return Some(true),
                "0" | "false" | "no" => return Some(false),
                _ => {}
            }
        } else if key.eq_ignore_ascii_case("gtk-theme-name") {
            theme_name = parse_gtk_theme_dark(val);
        }
    }
    theme_name
}

/// Parses KDE `~/.config/kdeglobals` for `[Colors:Window] BackgroundNormal` luminance
/// or `[General] ColorScheme` dark/light naming.
#[cfg(any(target_os = "linux", test))]
fn parse_kdeglobals_dark(content: &str) -> Option<bool> {
    let mut section = "";
    let mut window_bg_dark: Option<bool> = None;
    let mut color_scheme_dark: Option<bool> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = rest.trim();
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else { continue };
        let key = k.trim();
        let val = v.trim();
        if section.eq_ignore_ascii_case("Colors:Window") && key.eq_ignore_ascii_case("BackgroundNormal") {
            let nums: Vec<u16> = val.split(',').filter_map(|p| p.trim().parse::<u16>().ok()).collect();
            if nums.len() >= 3 {
                // ITU-R BT.601 perceived brightness (0..255); < 128 indicates a dark window surface.
                let luma = (299 * u32::from(nums[0].min(255))
                    + 587 * u32::from(nums[1].min(255))
                    + 114 * u32::from(nums[2].min(255)))
                    / 1000;
                window_bg_dark = Some(luma < 128);
            }
        } else if key.eq_ignore_ascii_case("ColorScheme") {
            let low = val.to_ascii_lowercase();
            if low.contains("dark") {
                color_scheme_dark = Some(true);
            } else if low.contains("light") {
                color_scheme_dark = Some(false);
            }
        }
    }
    window_bg_dark.or(color_scheme_dark)
}

/// Parses XDG Desktop Portal `org.freedesktop.appearance color-scheme` output from `dbus-send`.
/// Spec: `1` = prefer dark, `2` = prefer light, `0` = no preference.
#[cfg(any(target_os = "linux", test))]
fn parse_portal_color_scheme(raw: &str) -> Option<bool> {
    let mut tokens = raw.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok == "uint32" {
            if let Some(val) = tokens.next() {
                return match val {
                    "1" => Some(true),
                    "2" => Some(false),
                    _ => None,
                };
            }
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn resolve_linux_probes(
    winit_theme: Option<WinitTheme>,
    gtk_theme_env: Option<&str>,
    gsettings_scheme: Option<&str>,
    gsettings_gtk_theme: Option<&str>,
    gtk_ini: Option<&str>,
    kdeglobals: Option<&str>,
    portal_output: Option<&str>,
) -> bool {
    if let Some(t) = winit_theme {
        return matches!(t, WinitTheme::Dark);
    }
    if let Some(d) = gtk_theme_env.and_then(parse_gtk_theme_dark) {
        return d;
    }
    if let Some(d) = gsettings_scheme.and_then(parse_gsettings_color_scheme) {
        return d;
    }
    if let Some(d) = gsettings_gtk_theme.and_then(parse_gtk_theme_dark) {
        return d;
    }
    if let Some(d) = gtk_ini.and_then(parse_gtk_settings_ini) {
        return d;
    }
    if let Some(d) = kdeglobals.and_then(parse_kdeglobals_dark) {
        return d;
    }
    if let Some(d) = portal_output.and_then(parse_portal_color_scheme) {
        return d;
    }
    // Unspecified / minimal Xvfb / no preference -> crisp Light Mode by default.
    false
}

#[cfg(target_os = "linux")]
fn probe_linux_dark_mode() -> bool {
    let gtk_env = std::env::var("GTK_THEME").ok();
    if let Some(d) = gtk_env.as_deref().and_then(parse_gtk_theme_dark) {
        return d;
    }

    // Fast bounded subprocess helper (never blocks startup if dconf/dbus is missing or stalled).
    let gsettings_scheme = run_cmd_timeout(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "color-scheme"],
        std::time::Duration::from_millis(35),
    );
    if let Some(d) = gsettings_scheme.as_deref().and_then(parse_gsettings_color_scheme) {
        return d;
    }

    let gsettings_gtk = run_cmd_timeout(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "gtk-theme"],
        std::time::Duration::from_millis(35),
    );
    if let Some(d) = gsettings_gtk.as_deref().and_then(parse_gtk_theme_dark) {
        return d;
    }

    if let Some(cfg_dir) = dirs::config_dir() {
        for sub in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
            if let Ok(ini) = std::fs::read_to_string(cfg_dir.join(sub)) {
                if let Some(d) = parse_gtk_settings_ini(&ini) {
                    return d;
                }
            }
        }
        if let Ok(kde) = std::fs::read_to_string(cfg_dir.join("kdeglobals")) {
            if let Some(d) = parse_kdeglobals_dark(&kde) {
                return d;
            }
        }
    }

    // Query XDG Desktop Portal only if a session D-Bus address is present (avoids spawn/timeout in Xvfb containers).
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty()) {
        let portal = run_cmd_timeout(
            "dbus-send",
            &[
                "--session",
                "--print-reply=literal",
                "--reply-timeout=40",
                "--dest=org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Settings.Read",
                "string:org.freedesktop.appearance",
                "string:color-scheme",
            ],
            std::time::Duration::from_millis(45),
        );
        if let Some(d) = portal.as_deref().and_then(parse_portal_color_scheme) {
            return d;
        }
    }

    false
}

#[cfg(target_os = "linux")]
fn run_cmd_timeout(program: &str, args: &[&str], timeout: std::time::Duration) -> Option<String> {
    use std::io::Read as _;
    use std::process::{Command, Stdio};

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                return Some(out);
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Err(_) => return None,
        }
    }
}

/// The font of a role at a size.
pub fn role_font(role: Role, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(role.key().into()))
}

pub fn display(size: f32) -> FontId {
    role_font(Role::MenuTitle, size)
}

pub fn semibold(size: f32) -> FontId {
    role_font(Role::MenuTextBold, size)
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Safe inner margin (in logical pixels) applied inside scrollable containers so
/// focus rings (which stroke ~5 px outside widget bounds) and card borders never
/// clip against a `ScrollArea` viewport edge.
pub const SCROLL_SAFE_PAD: i8 = 8;

/// Returns a transparent frame providing [`SCROLL_SAFE_PAD`] padding on all four
/// sides inside a `ScrollArea`.
pub fn scroll_safe_frame() -> egui::Frame {
    egui::Frame::NONE.inner_margin(egui::Margin::same(SCROLL_SAFE_PAD))
}

/// Paints smooth alpha-gradient fade-outs along the left and/or right edges of a
/// horizontally scrollable strip, with subtle directional chevrons when overflow
/// exists on that side.
pub fn paint_horizontal_scroll_fades(
    painter: &egui::Painter,
    rect: egui::Rect,
    bg: Color32,
    fade_left: bool,
    fade_right: bool,
    fade_w: f32,
) {
    let w = fade_w.min(rect.width() * 0.35).max(8.0);
    let opaque = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 245);
    let transparent = Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 0);
    let chev_col = current().ink_muted.gamma_multiply(0.75);

    if fade_left {
        let r = egui::Rect::from_min_max(rect.min, egui::pos2(rect.min.x + w, rect.max.y));
        let mut m = egui::Mesh::default();
        m.colored_vertex(r.left_top(), opaque);
        m.colored_vertex(r.right_top(), transparent);
        m.colored_vertex(r.right_bottom(), transparent);
        m.colored_vertex(r.left_bottom(), opaque);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(m));

        let cx = r.min.x + (w * 0.30).min(10.0);
        let cy = r.center().y;
        let s = Stroke::new(1.8, chev_col);
        painter.line_segment([egui::pos2(cx + 3.0, cy - 4.5), egui::pos2(cx - 2.0, cy)], s);
        painter.line_segment([egui::pos2(cx - 2.0, cy), egui::pos2(cx + 3.0, cy + 4.5)], s);
    }

    if fade_right {
        let r = egui::Rect::from_min_max(egui::pos2(rect.max.x - w, rect.min.y), rect.max);
        let mut m = egui::Mesh::default();
        m.colored_vertex(r.left_top(), transparent);
        m.colored_vertex(r.right_top(), opaque);
        m.colored_vertex(r.right_bottom(), opaque);
        m.colored_vertex(r.left_bottom(), transparent);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(m));

        let cx = r.max.x - (w * 0.30).min(10.0);
        let cy = r.center().y;
        let s = Stroke::new(1.8, chev_col);
        painter.line_segment([egui::pos2(cx - 3.0, cy - 4.5), egui::pos2(cx + 2.0, cy)], s);
        painter.line_segment([egui::pos2(cx + 2.0, cy), egui::pos2(cx - 3.0, cy + 4.5)], s);
    }
}

/// Builds the [`FontDefinitions`] for all UI roles plus guaranteed fallbacks for
/// both `Proportional` and `Monospace` (since `egui 0.38` omits built-in default
/// fonts unless explicitly opted in).
pub fn build_font_definitions(set: &FontSet) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let prop_fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mono_fallback = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    for role in Role::ALL {
        let name = format!("role-{}", role.key());
        let bytes = set.get(role).bytes.as_ref().clone();
        fonts.font_data.insert(name.clone(), FontData::from_owned(bytes).into());
        let family: Vec<String> = std::iter::once(name.clone()).chain(prop_fallback.iter().cloned()).collect();
        if role == Role::MenuText {
            fonts.families.insert(FontFamily::Proportional, family.clone());
        }
        fonts.families.insert(FontFamily::Name(role.key().into()), family);
    }
    // Always register bundled UI fonts in `FontFamily::Monospace` so `FontId::monospace`
    // (used for timestamps, filenames, and the Shift+F3 performance HUD) never renders tofu.
    let mut mono_family = Vec::with_capacity(2 + mono_fallback.len());
    mono_family.extend(mono_fallback);
    mono_family.push(format!("role-{}", Role::MenuText.key()));
    mono_family.push(format!("role-{}", Role::MenuTextBold.key()));
    fonts.families.insert(FontFamily::Monospace, mono_family);
    fonts
}

/// Makes the role fonts available to the menus (again, after they changed).
pub fn install_fonts(ctx: &egui::Context, set: &FontSet) {
    ctx.set_fonts(build_font_definitions(set));
}

/// Installs the active Light or Dark UI theme into `ctx` and updates the active palette.
pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    ACTIVE_DARK.store(dark, Ordering::Relaxed);
    let p = palette(dark);
    ctx.all_styles_mut(|style| {
        use egui::TextStyle;
        style.text_styles.insert(TextStyle::Body, body(17.0));
        style.text_styles.insert(TextStyle::Button, semibold(16.5));
        style.text_styles.insert(TextStyle::Small, body(14.0));
        style.text_styles.insert(TextStyle::Heading, display(34.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.5));
        style.spacing.item_spacing = egui::vec2(12.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 8.0);
        style.spacing.interact_size.y = 34.0;
        style.spacing.slider_width = 230.0;

        let v = &mut style.visuals;
        *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = Some(p.ink);
        v.panel_fill = p.bg;
        v.window_fill = p.card;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.extreme_bg_color = p.input_bg;
        v.faint_bg_color = p.surface;
        v.selection.bg_fill = if dark { p.accent.gamma_multiply(0.85) } else { p.accent };
        v.selection.stroke.color = p.on_accent;
        v.hyperlink_color = p.accent;
        v.slider_trailing_fill = true;

        let radius = egui::CornerRadius::same(10);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = radius;
            w.bg_stroke = if dark { Stroke::NONE } else { Stroke::new(1.0, p.border) };
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
        v.widgets.noninteractive.fg_stroke.color = p.ink;
        v.widgets.inactive.weak_bg_fill = p.surface;
        v.widgets.inactive.bg_fill = p.surface;
        v.widgets.hovered.weak_bg_fill = p.surface_hi;
        v.widgets.hovered.bg_fill = p.surface_hi;
        if !dark {
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent.gamma_multiply(0.65));
        }
        v.widgets.active.weak_bg_fill = p.surface_hi;
        v.widgets.active.bg_fill = p.accent;
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.inactive.fg_stroke.color = p.ink;
        v.widgets.hovered.fg_stroke.color = p.ink;
        v.widgets.active.fg_stroke.color = p.on_accent;
    });
}

/// Applies the currently active UI style (defaults to Light Mode until `apply_theme` is called).
#[allow(dead_code)]
pub fn install_style(ctx: &egui::Context) {
    apply_theme(ctx, is_dark());
}

/// A filled button in the accent colour, for the main action of a page.
pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let p = current();
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(p.on_accent).font(semibold(16.5)))
            .fill(p.accent)
            .stroke(Stroke::NONE),
    )
}

/// Compact pill with a coloured status dot.
pub fn status_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    let p = current();
    let fill = if p.dark {
        p.surface.gamma_multiply(0.9)
    } else {
        p.card
    };
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, color.gamma_multiply(if p.dark { 0.45 } else { 0.55 })))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(egui::RichText::new(text).font(semibold(13.0)).color(color));
            });
        });
}

/// On/off switch.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let p = current();
    let size = egui::vec2(50.0, 26.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let mut track = lerp_color(p.toggle_track_off, p.accent, t);
    if resp.hovered() {
        track = if p.dark {
            track.gamma_multiply(1.15)
        } else {
            lerp_color(track, p.ink, 0.08)
        };
    }
    ui.painter().rect_filled(rect, 13.0, track);
    if !p.dark && !*on {
        ui.painter().rect_stroke(rect, 13.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    let r = 9.5;
    let x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), r, lerp_color(p.toggle_knob_off, p.toggle_knob_on, t));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, ""));
    resp
}

/// A compact row of choices, one of them selected. Wraps cleanly onto multiple
/// lines inside its frame whenever the available width is tighter than the
/// single-line pill width (e.g. under long translations or Large UI scale).
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, choices: &[(&str, T)]) -> egui::Response {
    let p = current();
    let mut changed = false;

    // Estimate single-line width so we stay compact when everything fits, and wrap
    // gracefully inside the container when space is tight.
    let single_line_w: f32 = {
        let painter = ui.painter();
        let mut sum = 6.0f32; // frame inner_margin (3px left + 3px right)
        for (i, (label, _)) in choices.iter().enumerate() {
            if i > 0 {
                sum += 3.0;
            }
            let w = painter
                .layout_no_wrap((*label).to_owned(), semibold(13.0), p.ink)
                .size()
                .x;
            sum += w + 16.0; // button_padding.x * 2
        }
        sum
    };
    let avail_w = ui.available_width();
    let needs_wrap = avail_w > 60.0 && single_line_w > avail_w + 1.0;

    // Lower `interact_size.y` inside the pill (global theme uses `34.0`) and wrap
    // in a vertical centering scope so single-line pills stay strictly 30px tall
    // (24px buttons + 3px top/bottom margin) and never touch row borders.
    let inner = ui.vertical(|ui| {
        if !needs_wrap {
            let pill_h = 30.0;
            let avail_h = ui.available_height();
            if avail_h > pill_h + 1.0 && avail_h < 200.0 {
                ui.add_space(((avail_h - pill_h) * 0.5).floor());
            }
        }
        let frame = egui::Frame::new()
            .fill(p.surface)
            .stroke(if p.dark { Stroke::NONE } else { Stroke::new(1.0, p.border) })
            .corner_radius(9.0)
            .inner_margin(egui::Margin::same(3));
        frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            ui.spacing_mut().interact_size.y = 24.0;
            ui.spacing_mut().button_padding = egui::vec2(8.0, 2.0);
            let render_buttons = |ui: &mut egui::Ui| {
                for (label, v) in choices {
                    let sel = *value == *v;
                    let text = egui::RichText::new(*label)
                        .font(semibold(13.0))
                        .color(if sel { p.on_accent } else { p.ink });
                    let button = egui::Button::new(text)
                        .fill(if sel { p.accent } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(6.0)
                        .min_size(egui::vec2(0.0, 24.0));
                    if ui.add(button).clicked() && !sel {
                        *value = *v;
                        changed = true;
                    }
                }
            };
            if needs_wrap {
                ui.set_max_width((avail_w - 6.0).max(80.0));
                ui.horizontal_wrapped(render_buttons);
            } else {
                ui.horizontal(render_buttons);
            }
        })
    });
    let mut resp = inner.inner.response;
    if changed {
        resp.mark_changed();
    }
    resp
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Soft glowing dot that marks the active menu entry.
pub fn glow_dot(painter: &egui::Painter, center: egui::Pos2, radius: f32, pulse: f32) {
    let p = current();
    for i in (1..=10).rev() {
        let t = i as f32 / 10.0;
        let alpha = if p.dark { 0.05 * (1.0 - t) + 0.01 } else { 0.06 * (1.0 - t) + 0.012 };
        painter.circle_filled(center, radius * (1.0 + 2.6 * t) * pulse, p.accent.gamma_multiply(alpha));
    }
    painter.circle_filled(center, radius, p.accent);
    painter.circle_filled(
        center + egui::vec2(-radius * 0.3, -radius * 0.3),
        radius * 0.35,
        p.glow_core,
    );
}

pub fn group_digits(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_fonts_registers_non_empty_monospace_and_proportional_families() {
        let dir = std::env::temp_dir().join(format!("rh-theme-fonts-{}", std::process::id()));
        let set = crate::fonts::FontSet::load(&dir);
        let defs = build_font_definitions(&set);
        let prop = defs.families.get(&FontFamily::Proportional).expect("proportional family");
        let mono = defs.families.get(&FontFamily::Monospace).expect("monospace family");
        assert!(!prop.is_empty(), "Proportional family must not be empty");
        assert!(!mono.is_empty(), "Monospace family must not be empty (prevents tofu glyphs)");
        for name in prop.iter().chain(mono.iter()) {
            assert!(defs.font_data.contains_key(name), "font `{name}` must exist in font_data");
        }
        // Verify egui can lay out monospace digits without panic and with positive advance width.
        let ctx = egui::Context::default();
        install_fonts(&ctx, &set);
        let mut width = 0.0f32;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let g = ui.painter().layout_no_wrap("02:45".to_owned(), FontId::monospace(13.0), Color32::WHITE);
                width = g.size().x;
            });
        });
        out.textures_delta.clear();
        assert!(width > 20.0, "monospace timestamp should lay out with real glyph advances, got {width}");
    }

    #[test]
    fn segmented_pill_fits_strictly_inside_settings_row_borders() {
        for dark in [false, true] {
            let ctx = egui::Context::default();
            apply_theme(&ctx, dark);
            for row_h in [54.0f32, 60.0f32] {
                let mut val = 0u8;
                let choices = [("EN", 0u8), ("FR", 1), ("ES", 2), ("IT", 3), ("DE", 4)];
                let mut pill_rect = egui::Rect::NOTHING;
                let row = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, row_h));
                let bg = row.shrink2(egui::vec2(0.0, 2.0));
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let ctrl = egui::Rect::from_min_max(egui::pos2(row.min.x + row.width() * 0.46, row.min.y), row.max);
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(ctrl).layout(egui::Layout::left_to_right(egui::Align::Center)),
                            |ui| {
                                pill_rect = segmented(ui, &mut val, &choices).rect;
                            },
                        );
                    });
                });
                out.textures_delta.clear();
                assert!(
                    pill_rect.height() <= 32.0,
                    "dark={dark} row_h={row_h}: segmented pill height {} exceeds 32px",
                    pill_rect.height()
                );
                assert!(
                    pill_rect.min.y >= bg.min.y + 6.0 && pill_rect.max.y <= bg.max.y - 6.0,
                    "dark={dark} row_h={row_h}: pill y=({:.1}..{:.1}) must stay strictly inside focus border y=({:.1}..{:.1})",
                    pill_rect.min.y,
                    pill_rect.max.y,
                    bg.min.y,
                    bg.max.y
                );
            }
        }
    }

    #[test]
    fn light_and_dark_palettes_meet_luminance_and_wcag_contrast_targets() {
        let light_bg_l = relative_luminance(LIGHT.bg);
        let light_ink_l = relative_luminance(LIGHT.ink);
        let dark_bg_l = relative_luminance(DARK.bg);
        let dark_ink_l = relative_luminance(DARK.ink);

        assert!(light_bg_l > 0.85, "light bg luminance {light_bg_l:.3} must exceed 0.85");
        assert!(light_ink_l < 0.20, "light ink luminance {light_ink_l:.3} must be under 0.20");
        assert!(dark_bg_l < 0.15, "dark bg luminance {dark_bg_l:.3} must be under 0.15");
        assert!(dark_ink_l > 0.80, "dark ink luminance {dark_ink_l:.3} must exceed 0.80");

        for (name, p) in [("light", LIGHT), ("dark", DARK)] {
            assert!(contrast_ratio(p.ink, p.bg) >= 10.0, "{name}: ink vs bg contrast {:.2} < 10.0", contrast_ratio(p.ink, p.bg));
            assert!(contrast_ratio(p.ink, p.card) >= 10.0, "{name}: ink vs card contrast {:.2} < 10.0", contrast_ratio(p.ink, p.card));
            assert!(contrast_ratio(p.ink_muted, p.card) >= 4.5, "{name}: ink_muted vs card contrast {:.2} < 4.5", contrast_ratio(p.ink_muted, p.card));
            assert!(contrast_ratio(p.accent, p.card) >= 4.5, "{name}: accent vs card contrast {:.2} < 4.5", contrast_ratio(p.accent, p.card));
            assert!(contrast_ratio(p.on_accent, p.accent) >= 4.5, "{name}: on_accent vs accent contrast {:.2} < 4.5", contrast_ratio(p.on_accent, p.accent));
            assert!(contrast_ratio(p.emerald, p.card) >= 4.5, "{name}: emerald vs card contrast {:.2} < 4.5", contrast_ratio(p.emerald, p.card));
            assert!(contrast_ratio(p.berry, p.card) >= 4.5, "{name}: berry vs card contrast {:.2} < 4.5", contrast_ratio(p.berry, p.card));
        }
    }

    #[test]
    fn system_theme_defaults_to_light_when_unspecified_and_honors_probes() {
        // Minimal Xvfb / no preference -> Light Mode (`false`)!
        assert!(!resolve_linux_probes(None, None, None, None, None, None, None));
        assert!(!resolve_linux_probes(None, None, Some("'default'\n"), Some("'Adwaita'\n"), None, None, Some("variant variant uint32 0")));

        // Winit theme wins when provided.
        assert!(resolve_linux_probes(Some(WinitTheme::Dark), Some("Adwaita:light"), Some("'prefer-light'"), None, None, None, None));
        assert!(!resolve_linux_probes(Some(WinitTheme::Light), Some("Adwaita:dark"), Some("'prefer-dark'"), None, None, None, None));

        // GTK_THEME env var.
        assert!(resolve_linux_probes(None, Some("Adwaita:dark"), None, None, None, None, None));
        assert!(resolve_linux_probes(None, Some("Yaru-dark"), None, None, None, None, None));
        assert!(!resolve_linux_probes(None, Some("Adwaita:light"), Some("'prefer-dark'"), None, None, None, None));

        // gsettings color-scheme & gtk-theme.
        assert!(resolve_linux_probes(None, None, Some("'prefer-dark'\n"), None, None, None, None));
        assert!(!resolve_linux_probes(None, None, Some("'prefer-light'\n"), Some("'Adwaita-dark'"), None, None, None));
        assert!(resolve_linux_probes(None, None, Some("'default'\n"), Some("'Yaru-dark'\n"), None, None, None));

        // GTK settings.ini.
        assert!(resolve_linux_probes(None, None, None, None, Some("[Settings]\ngtk-application-prefer-dark-theme=1\n"), None, None));
        assert!(!resolve_linux_probes(None, None, None, None, Some("[Settings]\ngtk-application-prefer-dark-theme=0\n"), None, None));

        // KDE kdeglobals (ignores ColorSchemeHash, honors BackgroundNormal & ColorScheme).
        let kde_dark = "[Colors:Window]\nBackgroundNormal=32,35,38\n[General]\nColorSchemeHash=abc123\n";
        let kde_light = "[Colors:Window]\nBackgroundNormal=239,240,241\n[General]\nColorScheme=BreezeLight\n";
        let kde_name_only = "[General]\nColorScheme=BreezeDark\n";
        assert!(resolve_linux_probes(None, None, Some("'default'"), Some("'Adwaita'"), None, Some(kde_dark), None));
        assert!(!resolve_linux_probes(None, None, None, None, None, Some(kde_light), None));
        assert!(resolve_linux_probes(None, None, None, None, None, Some(kde_name_only), None));

        // XDG Desktop Portal output via dbus-send.
        assert!(resolve_linux_probes(None, None, None, None, None, None, Some("   variant       variant          uint32 1\n")));
        assert!(!resolve_linux_probes(None, None, None, None, None, None, Some("   variant       variant          uint32 2\n")));

        // Explicit ThemeMode overrides.
        assert!(!resolve_dark_mode(ThemeMode::Light, Some(WinitTheme::Dark)));
        assert!(resolve_dark_mode(ThemeMode::Dark, Some(WinitTheme::Light)));
    }
}
