//! Locating and validating an existing Rayman 3: Hoodlum Havoc installation.
//!
//! Remaster Havoc ships with no original game assets and strictly requires a
//! pre-installed copy of Rayman 3 (`Gamedatabin` holding `fix.lvl` and the
//! texture archives).

use std::fmt;
use std::path::{Path, PathBuf};

/// Core archives required inside `Gamedatabin` for a valid Rayman 3 PC install.
pub const REQUIRED_DATA_FILES: [&str; 4] = ["fix.lvl", "tex32_1.cnt", "tex32_2.cnt", "vignette.cnt"];

/// Result of validating a candidate Rayman 3 installation directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// Directory does not exist or does not contain `fix.lvl` / `Gamedatabin`.
    NotFound(PathBuf),
    /// `Gamedatabin` was found, but one or more required game archives are missing.
    Incomplete { data_dir: PathBuf, missing: Vec<&'static str> },
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(p) => write!(
                f,
                "No Rayman 3 installation found in {}. Select your Rayman 3 game folder (containing Gamedatabin) or install the game first.",
                p.display()
            ),
            Self::Incomplete { data_dir, missing } => write!(
                f,
                "Incomplete Rayman 3 installation in {} (missing {}). Verify or reinstall Rayman 3.",
                data_dir.display(),
                missing.join(", ")
            ),
        }
    }
}

impl std::error::Error for InstallError {}

/// Language detected from Rayman 3's `ubi.ini` or the host OS locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetectedLanguage {
    English,
    French,
    Spanish,
    Italian,
    German,
}

impl DetectedLanguage {
    /// Name as stored in `fix.lvl`'s language table (`Fix::languages`).
    pub const fn as_fix_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::French => "French",
            Self::Spanish => "Spanish",
            Self::Italian => "Italian",
            Self::German => "German",
        }
    }
}

/// Parsed Rayman 3 settings extracted from a Ubisoft `ubi.ini` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UbiIniInfo {
    pub language: Option<DetectedLanguage>,
    pub directory: Option<PathBuf>,
    pub source: PathBuf,
}

/// Parses a Rayman 3 language name or POSIX / BCP-47 locale tag into a
/// supported [`DetectedLanguage`].
///
/// Accepts English names (`"German"`), localized spellings (`"Français"`,
/// `"Francais"`, `"Español"`, `"Espanol"`, `"Italiano"`, `"Deutsch"`), and
/// ISO / POSIX / BCP-47 locale codes (`"fr_FR.UTF-8"`, `"de_AT@euro"`,
/// `"es-419"`, `"en-GB"`). Surrounding quotes and inline `#` / `;` comments
/// are stripped cleanly.
pub fn parse_language_str(raw: &str) -> Option<DetectedLanguage> {
    let without_bom = raw.trim_start_matches('\u{feff}');
    let without_comment = without_bom.split(['#', ';']).next().unwrap_or("");
    let trimmed = without_comment
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip POSIX encoding (`.UTF-8`) and modifier (`@euro`) suffixes.
    let base = trimmed.split(['.', '@']).next().unwrap_or("").trim();
    if base.is_empty() {
        return None;
    }
    let lower = base.to_lowercase();
    let primary = lower.split(['_', '-']).next().unwrap_or("");
    match primary {
        "english" | "en" | "eng" => Some(DetectedLanguage::English),
        "french" | "français" | "francais" | "fr" | "fra" | "fre" => Some(DetectedLanguage::French),
        "spanish" | "español" | "espanol" | "es" | "spa" => Some(DetectedLanguage::Spanish),
        "italian" | "italiano" | "it" | "ita" => Some(DetectedLanguage::Italian),
        "german" | "deutsch" | "de" | "deu" | "ger" => Some(DetectedLanguage::German),
        _ => None,
    }
}

/// Parses a colon-separated POSIX locale preference list (such as `LANGUAGE`,
/// e.g. `"C:fr_FR.UTF-8:en_US"`), skipping `"C"`, `"POSIX"`, and empty entries.
pub fn parse_posix_locale_list(raw: &str) -> Option<DetectedLanguage> {
    for part in raw.split(':') {
        let trimmed = part.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("c")
            || trimmed.eq_ignore_ascii_case("posix")
            || trimmed.starts_with("C.")
            || trimmed.starts_with("c.")
            || trimmed.starts_with("POSIX.")
            || trimmed.starts_with("posix.")
        {
            continue;
        }
        if let Some(lang) = parse_language_str(trimmed) {
            return Some(lang);
        }
    }
    None
}

/// Windows-1252 mapping for bytes `0x80..=0x9F`. Bytes `0xA0..=0xFF` match
/// Unicode `U+00A0..=U+00FF` directly (including `0xE7` = `ç`, `0xF1` = `ñ`).
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

fn decode_cp1252(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let ch = match b {
            0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
            other => other as char,
        };
        out.push(ch);
    }
    out
}

fn decode_ubi_ini_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        return char::decode_utf16(units)
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units = rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
        return char::decode_utf16(units)
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(body) {
        Ok(s) => s.to_owned(),
        Err(_) => decode_cp1252(body),
    }
}

fn clean_ini_dir_value(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].trim();
        }
        return rest.trim();
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return rest[..end].trim();
        }
        return rest.trim();
    }
    trimmed
}

/// Parses raw `ubi.ini` bytes (UTF-8 with/without BOM, UTF-16 LE/BE with BOM,
/// or Windows-1252 / Latin-1) and extracts `Language=` and `Directory=` from
/// the `[Rayman3]` or `[Rayman 3]` section.
pub fn parse_ubi_ini_bytes(bytes: &[u8]) -> (Option<DetectedLanguage>, Option<String>) {
    let text = decode_ubi_ini_bytes(bytes);
    let mut in_rayman3 = false;
    let mut language = None;
    let mut directory = None;

    for raw_line in text.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            if let Some(end) = line.find(']') {
                let section = line[1..end].trim();
                in_rayman3 = section.eq_ignore_ascii_case("rayman3")
                    || section.eq_ignore_ascii_case("rayman 3");
            } else {
                in_rayman3 = false;
            }
            continue;
        }
        if !in_rayman3 {
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if key.eq_ignore_ascii_case("language") {
            if let Some(parsed) = parse_language_str(raw_val) {
                language = Some(parsed);
            }
        } else if key.eq_ignore_ascii_case("directory") {
            let val = clean_ini_dir_value(raw_val);
            if !val.is_empty() {
                directory = Some(val.to_owned());
            }
        }
    }

    (language, directory)
}

/// Finds a file inside `dir` matching `name` case-insensitively.
pub fn find_file_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

/// Finds a subdirectory inside `dir` matching `name` case-insensitively.
fn find_dir_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_dir() {
        return Some(direct);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

fn find_ancestor_drive_c(path: &Path) -> Option<&Path> {
    path.ancestors().find(|ancestor| {
        ancestor
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("drive_c"))
    })
}

fn find_ubi_ini_in_drive_c(drive_c: &Path) -> Option<PathBuf> {
    let windows = find_dir_ci(drive_c, "windows")?;
    let ubisoft = find_dir_ci(&windows, "Ubisoft")?;
    find_file_ci(&ubisoft, "ubi.ini")
}

#[cfg(not(target_os = "windows"))]
fn join_rel_ci(base: &Path, rel: &str) -> PathBuf {
    let mut cur = base.to_path_buf();
    for part in rel.split(['\\', '/']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            cur.pop();
            continue;
        }
        let direct = cur.join(part);
        if direct.exists() {
            cur = direct;
            continue;
        }
        if let Some(matched) = std::fs::read_dir(&cur).ok().and_then(|entries| {
            entries.flatten().map(|e| e.path()).find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(part))
            })
        }) {
            cur = matched;
        } else {
            cur.push(part);
        }
    }
    cur
}

/// Resolves a `Directory=` value from `ubi.ini` to a host filesystem path.
///
/// On Windows, the path is used directly. On Unix (Wine/Lutris/Heroic/Bottles/
/// CrossOver/Whisky), Windows drive paths such as `C:\Custom Games\Rayman 3`
/// are mapped into the enclosing prefix's `drive_c/` (resolving existing path
/// components case-insensitively).
pub fn resolve_ubi_directory(raw_dir: &str, ubi_ini_path: &Path) -> Option<PathBuf> {
    let cleaned = clean_ini_dir_value(raw_dir);
    if cleaned.is_empty() {
        return None;
    }

    #[cfg(target_os = "windows")]
    {
        let _ = ubi_ini_path;
        Some(PathBuf::from(cleaned))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let bytes = cleaned.as_bytes();
        if bytes.len() >= 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/')
        {
            let drive = bytes[0].to_ascii_lowercase();
            let rest = cleaned[2..].trim_start_matches(['\\', '/']);
            if drive == b'c' {
                let drive_c = find_ancestor_drive_c(ubi_ini_path)?;
                return Some(join_rel_ci(drive_c, rest));
            }
            if drive == b'z' {
                return Some(join_rel_ci(Path::new("/"), rest));
            }
            if let Some(prefix) = find_ancestor_drive_c(ubi_ini_path).and_then(|dc| dc.parent()) {
                let dosdev = prefix.join("dosdevices").join(format!("{}:", drive as char));
                if dosdev.exists() {
                    return Some(join_rel_ci(&dosdev, rest));
                }
            }
            return None;
        }
        if cleaned.starts_with('/') {
            return Some(PathBuf::from(cleaned));
        }
        ubi_ini_path.parent().map(|parent| join_rel_ci(parent, cleaned))
    }
}

fn push_unique(out: &mut Vec<PathBuf>, path: PathBuf) {
    if !out.iter().any(|existing| existing == &path) {
        out.push(path);
    }
}

fn push_drive_c_ubi_ini(out: &mut Vec<PathBuf>, drive_c: &Path) {
    if let Some(found) = find_ubi_ini_in_drive_c(drive_c) {
        push_unique(out, found);
    } else {
        push_unique(out, drive_c.join("windows").join("Ubisoft").join("ubi.ini"));
    }
}

fn push_portable_ubi_ini(out: &mut Vec<PathBuf>, root: &Path) {
    if let Some(found) = find_file_ci(root, "ubi.ini") {
        push_unique(out, found);
    } else {
        push_unique(out, root.join("ubi.ini"));
    }
    if let Some(ubisoft) = find_dir_ci(root, "Ubisoft") {
        if let Some(found) = find_file_ci(&ubisoft, "ubi.ini") {
            push_unique(out, found);
        } else {
            push_unique(out, ubisoft.join("ubi.ini"));
        }
    } else {
        push_unique(out, root.join("Ubisoft").join("ubi.ini"));
    }
}

/// Lists candidate `ubi.ini` paths in priority order (never creates or modifies files).
///
/// When `game_dir_hint` is supplied, its enclosing Wine/Lutris/Heroic/Bottles/
/// CrossOver/Whisky `drive_c` prefix and portable `<game_root>/ubi.ini` paths
/// are checked first, followed by standard platform `ubi.ini` locations.
pub fn ubi_ini_candidates(game_dir_hint: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();

    if let Some(hint) = game_dir_hint {
        // 1. Enclosing Wine / Proton / Lutris / Heroic / Bottles / CrossOver / Whisky `drive_c`.
        if let Some(drive_c) = find_ancestor_drive_c(hint) {
            push_drive_c_ubi_ini(&mut out, drive_c);
        } else if hint.is_relative() {
            if let Ok(canon) = std::fs::canonicalize(hint) {
                if let Some(drive_c) = find_ancestor_drive_c(&canon) {
                    push_drive_c_ubi_ini(&mut out, drive_c);
                }
            }
        }

        // 2. Portable / Better Rayman 3 `ubi.ini` inside `<game_root>` (and parent if hint is `Gamedatabin`).
        let is_data_subdir = hint
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("gamedatabin"))
            || find_file_ci(hint, "fix.lvl").is_some();
        if is_data_subdir {
            if let Some(parent) = hint.parent() {
                push_portable_ubi_ini(&mut out, parent);
            }
        }
        push_portable_ubi_ini(&mut out, hint);
    }

    #[cfg(target_os = "windows")]
    {
        let windir = std::env::var_os("WINDIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        push_unique(&mut out, windir.join("Ubisoft").join("ubi.ini"));

        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            push_unique(
                &mut out,
                PathBuf::from(local_app_data)
                    .join("VirtualStore")
                    .join("Windows")
                    .join("Ubisoft")
                    .join("ubi.ini"),
            );
        }

        let program_data = std::env::var_os("PROGRAMDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        push_unique(&mut out, program_data.join("Ubisoft").join("ubi.ini"));
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(prefix) = std::env::var_os("WINEPREFIX").filter(|v| !v.is_empty()) {
            let prefix = PathBuf::from(prefix);
            let drive_c = find_dir_ci(&prefix, "drive_c").unwrap_or_else(|| prefix.join("drive_c"));
            push_drive_c_ubi_ini(&mut out, &drive_c);
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let direct_prefixes = [
                "Games/Heroic/Prefixes/default/Rayman 3/drive_c",
                ".wine/drive_c",
            ];
            for rel in direct_prefixes {
                push_drive_c_ubi_ini(&mut out, &home.join(rel));
            }

            let bottle_roots = [
                home.join("Library/Application Support/CrossOver/Bottles"),
                home.join("Library/Containers/com.isaacmarovitz.Whisky/Bottles"),
            ];
            for root in bottle_roots {
                if let Ok(entries) = std::fs::read_dir(&root) {
                    let mut bottles: Vec<PathBuf> =
                        entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                    bottles.sort();
                    for bottle in bottles {
                        if let Some(drive_c) = find_dir_ci(&bottle, "drive_c") {
                            push_drive_c_ubi_ini(&mut out, &drive_c);
                        }
                    }
                }
            }
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(prefix) = std::env::var_os("WINEPREFIX").filter(|v| !v.is_empty()) {
            let prefix = PathBuf::from(prefix);
            let drive_c = find_dir_ci(&prefix, "drive_c").unwrap_or_else(|| prefix.join("drive_c"));
            push_drive_c_ubi_ini(&mut out, &drive_c);
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let direct_prefixes = [
                "Games/gog/rayman-3-hoodlum-havoc/drive_c",
                "Games/rayman-3-hoodlum-havoc/drive_c",
                "Games/Heroic/Prefixes/default/Rayman 3/drive_c",
                ".var/app/com.heroicgameslauncher.hgl/config/heroic/Prefixes/default/Rayman 3/drive_c",
                ".wine/drive_c",
            ];
            for rel in direct_prefixes {
                push_drive_c_ubi_ini(&mut out, &home.join(rel));
            }

            let bottles_roots = [
                home.join(".local/share/bottles/bottles"),
                home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
            ];
            for root in bottles_roots {
                if let Ok(entries) = std::fs::read_dir(&root) {
                    let mut bottles: Vec<PathBuf> =
                        entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                    bottles.sort();
                    for bottle in bottles {
                        if let Some(drive_c) = find_dir_ci(&bottle, "drive_c") {
                            push_drive_c_ubi_ini(&mut out, &drive_c);
                        }
                    }
                }
            }
        }
    }

    out
}

/// Reads the first valid `ubi.ini` containing a `[Rayman3]` / `[Rayman 3]`
/// section with at least a recognized `Language=` or resolvable `Directory=`.
/// Never creates or modifies `ubi.ini`.
pub fn read_ubi_ini(game_dir_hint: Option<&Path>) -> Option<UbiIniInfo> {
    for candidate in ubi_ini_candidates(game_dir_hint) {
        let Ok(bytes) = std::fs::read(&candidate) else {
            continue;
        };
        let (language, raw_dir) = parse_ubi_ini_bytes(&bytes);
        let directory = raw_dir
            .as_deref()
            .and_then(|dir| resolve_ubi_directory(dir, &candidate));
        if language.is_some() || directory.is_some() {
            return Some(UbiIniInfo { language, directory, source: candidate });
        }
    }
    None
}

fn ubi_ini_directory_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for candidate in ubi_ini_candidates(None) {
        let Ok(bytes) = std::fs::read(&candidate) else {
            continue;
        };
        let (_, raw_dir) = parse_ubi_ini_bytes(&bytes);
        if let Some(resolved) = raw_dir
            .as_deref()
            .and_then(|dir| resolve_ubi_directory(dir, &candidate))
        {
            push_unique(&mut out, resolved);
        }
    }
    out
}

#[cfg(target_os = "windows")]
mod win32 {
    use core::ffi::c_void;
    use std::path::PathBuf;

    type HKEY = *mut c_void;

    // `#define HKEY_LOCAL_MACHINE ((HKEY)(ULONG_PTR)((LONG)0x80000002))`
    // Sign-extending through `i32 -> isize` produces `0xFFFFFFFF80000002` on 64-bit Windows
    // and `0x80000002` on 32-bit Windows, matching the Win32 SDK macro exactly.
    const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002_u32 as i32 as isize as HKEY;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const ERROR_SUCCESS: i32 = 0;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: HKEY,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }

    fn wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(core::iter::once(0)).collect()
    }

    fn reg_get_sz(subkey: &str, value_name: &str) -> Option<String> {
        let sub_w = wide_nul(subkey);
        let val_w = wide_nul(value_name);
        let mut byte_len: u32 = 0;
        // SAFETY: `sub_w` and `val_w` are NUL-terminated UTF-16 buffers and `pv_data` is null for size query.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sub_w.as_ptr(),
                val_w.as_ptr(),
                RRF_RT_REG_SZ,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                &mut byte_len,
            )
        };
        if status != ERROR_SUCCESS || byte_len == 0 || byte_len > 65_536 {
            return None;
        }
        let mut buf = vec![0u16; (byte_len as usize + 1) / 2];
        let mut actual_bytes = (buf.len() * 2) as u32;
        // SAFETY: `buf` is writable for `actual_bytes` bytes.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sub_w.as_ptr(),
                val_w.as_ptr(),
                RRF_RT_REG_SZ,
                core::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut actual_bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let count = (actual_bytes as usize / 2).min(buf.len());
        let slice = buf[..count].split(|&c| c == 0).next().unwrap_or(&[]);
        let decoded = String::from_utf16_lossy(slice);
        let trimmed = super::clean_ini_dir_value(&decoded);
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    pub fn registry_install_candidates() -> Vec<PathBuf> {
        const QUERIES: [(&str, &str); 4] = [
            (r"SOFTWARE\WOW6432Node\Ubi Soft\RAYMAN 3", "InstallDir"),
            (r"SOFTWARE\Ubi Soft\RAYMAN 3", "InstallDir"),
            (r"SOFTWARE\WOW6432Node\GOG.com\Games\1207658930", "path"),
            (r"SOFTWARE\GOG.com\Games\1207658930", "path"),
        ];
        let mut out = Vec::new();
        for (subkey, value) in QUERIES {
            if let Some(dir) = reg_get_sz(subkey, value) {
                super::push_unique(&mut out, PathBuf::from(dir));
            }
        }
        out
    }

    pub fn user_default_locale_name() -> Option<String> {
        // LOCALE_NAME_MAX_LENGTH is 85 UTF-16 code units including NUL.
        let mut buf = [0u16; 85];
        // SAFETY: `buf` has space for `buf.len() as i32` UTF-16 code units.
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 1 {
            return None;
        }
        let count = (len as usize).min(buf.len());
        let slice = buf[..count].split(|&c| c == 0).next().unwrap_or(&[]);
        let decoded = String::from_utf16_lossy(slice);
        let trimmed = decoded.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos_apple_languages(stdout: &str) -> Option<DetectedLanguage> {
    let inner = stdout.trim();
    let inner = inner.strip_prefix('(').unwrap_or(inner);
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    for entry in inner.split(',') {
        let token = entry.trim().trim_matches('"').trim();
        if token.is_empty() {
            continue;
        }
        if let Some(lang) = parse_language_str(token) {
            return Some(lang);
        }
    }
    None
}

/// Detects the host OS user locale mapped to a supported Rayman 3 language.
pub fn detect_os_locale_language() -> Option<DetectedLanguage> {
    #[cfg(target_os = "windows")]
    {
        win32::user_default_locale_name().and_then(|name| parse_language_str(&name))
    }

    #[cfg(unix)]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                if let Some(lang) = parse_posix_locale_list(&val) {
                    return Some(lang);
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLanguages"])
                .output()
            {
                if out.status.success() {
                    let text = String::from_utf8_lossy(&out.stdout);
                    if let Some(lang) = parse_macos_apple_languages(&text) {
                        return Some(lang);
                    }
                }
            }
        }
        None
    }

    #[cfg(all(not(target_os = "windows"), not(unix)))]
    {
        None
    }
}

/// Detects the preferred initial Rayman 3 language without writing or modifying `ubi.ini`.
///
/// Priority order:
/// 1. `Language=` in `[Rayman3]` / `[Rayman 3]` of `ubi.ini` (returns `"ubi.ini"`).
/// 2. Host OS locale (returns `"os-locale"`).
pub fn detect_preferred_language(game_dir_hint: Option<&Path>) -> Option<(DetectedLanguage, &'static str)> {
    if let Some(lang) = read_ubi_ini(game_dir_hint).and_then(|info| info.language) {
        return Some((lang, "ubi.ini"));
    }
    if let Some(lang) = detect_os_locale_language() {
        return Some((lang, "os-locale"));
    }
    None
}

/// The `Gamedatabin` folder inside a game folder, or the folder itself if it
/// already contains `fix.lvl` (case-insensitive).
pub fn data_dir(game_or_data: &Path) -> Option<PathBuf> {
    if find_file_ci(game_or_data, "fix.lvl").is_some() {
        return Some(game_or_data.to_path_buf());
    }
    // The folder's capitalization varies across retail, GOG, and Ubisoft releases.
    let entries = std::fs::read_dir(game_or_data).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("gamedatabin"))
                && find_file_ci(p, "fix.lvl").is_some()
        })
}

/// Validates that `game_or_data` points to a complete pre-installed copy of
/// Rayman 3 containing all required core files (`fix.lvl`, `tex32_1.cnt`,
/// `tex32_2.cnt`, `vignette.cnt`), returning the resolved `Gamedatabin` path.
pub fn validate_install(game_or_data: &Path) -> Result<PathBuf, InstallError> {
    let Some(dir) = data_dir(game_or_data) else {
        return Err(InstallError::NotFound(game_or_data.to_path_buf()));
    };
    let missing: Vec<&'static str> = REQUIRED_DATA_FILES
        .iter()
        .copied()
        .filter(|name| find_file_ci(&dir, name).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(InstallError::Incomplete { data_dir: dir, missing });
    }
    Ok(dir)
}

/// Checks whether a complete Rayman 3 installation lives alongside the running
/// executable (the primary layout when installed directly over Rayman 3).
pub fn adjacent_to_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent();
    // Check up to 4 levels up so layouts like `Rayman 3/`, `Rayman 3/RemasterHavoc/`,
    // and macOS `Rayman 3/Remaster Havoc.app/Contents/MacOS/remaster-havoc` all auto-detect.
    for _ in 0..4 {
        let Some(candidate) = dir else { break };
        if let Ok(valid) = validate_install(candidate) {
            return Some(valid);
        }
        dir = candidate.parent();
    }
    None
}

/// Detects an existing Rayman 3 installation in priority order:
/// 1. `R3_DATA` environment variable (if set)
/// 2. Adjacent to the executable (installed directly over Rayman 3)
/// 3. Current working directory
/// 4. Windows Registry install keys (Windows only)
/// 5. `ubi.ini` `[Rayman3]` `Directory=` paths across discovered prefixes/locations
/// 6. Standard OS / storefront install paths (GOG, Ubisoft Connect, Steam, Retail, Lutris/Heroic/Wine)
pub fn guess() -> Option<PathBuf> {
    if let Some(env_dir) = std::env::var_os("R3_DATA") {
        if !env_dir.is_empty() {
            if let Ok(valid) = validate_install(Path::new(&env_dir)) {
                return Some(valid);
            }
        }
    }

    if let Some(local) = adjacent_to_exe() {
        return Some(local);
    }

    if let Ok(cwd) = std::env::current_dir() {
        if let Ok(valid) = validate_install(&cwd) {
            return Some(valid);
        }
    }

    #[cfg(target_os = "windows")]
    for candidate in win32::registry_install_candidates() {
        if let Ok(valid) = validate_install(&candidate) {
            return Some(valid);
        }
    }

    for candidate in ubi_ini_directory_candidates() {
        if let Ok(valid) = validate_install(&candidate) {
            return Some(valid);
        }
    }

    for candidate in platform_candidates() {
        if let Ok(valid) = validate_install(&candidate) {
            return Some(valid);
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn platform_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let rel_paths = [
        r"GOG Games\Rayman 3",
        r"GOG Galaxy\Games\Rayman 3",
        r"Ubisoft\Ubisoft Game Launcher\games\Rayman 3",
        r"Ubisoft\Rayman 3",
        r"Ubi Soft\Rayman3",
        r"Steam\steamapps\common\Rayman 3",
        r"SteamLibrary\steamapps\common\Rayman 3",
        r"Games\Rayman 3",
        r"Rayman 3",
    ];

    for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(env_key) {
            let base = PathBuf::from(base);
            for rel in &rel_paths {
                out.push(base.join(rel));
            }
        }
    }

    // Check root folders across mounted drive letters (C: through Z:).
    for letter in b'C'..=b'Z' {
        let drive = PathBuf::from(format!("{}:\\", letter as char));
        if drive.exists() {
            for rel in &rel_paths {
                out.push(drive.join(rel));
            }
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn platform_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    out.push(PathBuf::from("/Applications/Rayman 3"));

    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return out;
    };
    let direct = [
        "GOG Games/Rayman 3",
        "Games/Rayman 3",
        "Games/Heroic/Rayman 3",
        "Games/Heroic/Prefixes/default/Rayman 3/drive_c/GOG Games/Rayman 3",
        "Applications/Rayman 3",
        ".wine/drive_c/GOG Games/Rayman 3",
        ".wine/drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3",
        ".wine/drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3",
        ".wine/drive_c/Program Files (x86)/Ubi Soft/Rayman3",
    ];
    for rel in direct {
        out.push(home.join(rel));
    }

    // Scan CrossOver and Whisky bottles dynamically.
    let bottle_roots = [
        home.join("Library/Application Support/CrossOver/Bottles"),
        home.join("Library/Containers/com.isaacmarovitz.Whisky/Bottles"),
    ];
    let wine_subpaths = [
        "drive_c/GOG Games/Rayman 3",
        "drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3",
        "drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3",
        "drive_c/Program Files (x86)/Ubi Soft/Rayman3",
    ];
    for root in bottle_roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let bottle = entry.path();
                if bottle.is_dir() {
                    for sub in wine_subpaths {
                        out.push(bottle.join(sub));
                    }
                }
            }
        }
    }
    out
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn platform_candidates() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let rel_paths = [
        "Games/gog/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3",
        "Games/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3",
        "Games/Heroic/Rayman 3",
        "Games/Heroic/Prefixes/default/Rayman 3/drive_c/GOG Games/Rayman 3",
        ".var/app/com.heroicgameslauncher.hgl/config/heroic/Prefixes/default/Rayman 3/drive_c/GOG Games/Rayman 3",
        ".wine/drive_c/GOG Games/Rayman 3",
        ".wine/drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3",
        ".wine/drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3",
        ".wine/drive_c/Program Files (x86)/Ubi Soft/Rayman3",
        ".local/share/Steam/steamapps/common/Rayman 3",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Rayman 3",
        "GOG Games/Rayman 3",
    ];
    let mut out: Vec<PathBuf> = rel_paths.into_iter().map(|r| home.join(r)).collect();

    // Also scan native & Flatpak Bottles prefixes.
    let bottles_roots = [
        home.join(".local/share/bottles/bottles"),
        home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
    ];
    let wine_subpaths = [
        "drive_c/GOG Games/Rayman 3",
        "drive_c/Program Files (x86)/GOG Galaxy/Games/Rayman 3",
        "drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Rayman 3",
        "drive_c/Program Files (x86)/Ubi Soft/Rayman3",
    ];
    for root in bottles_roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let bottle = entry.path();
                if bottle.is_dir() {
                    for sub in wine_subpaths {
                        out.push(bottle.join(sub));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rh-install-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validate_install_requires_all_core_files_and_handles_mixed_case() {
        let root = temp_dir("validate");
        assert!(matches!(validate_install(&root), Err(InstallError::NotFound(_))));

        let data = root.join("GameDataBin");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("Fix.LVL"), b"stub").unwrap();
        match validate_install(&root) {
            Err(InstallError::Incomplete { missing, .. }) => {
                assert_eq!(missing, vec!["tex32_1.cnt", "tex32_2.cnt", "vignette.cnt"]);
            }
            other => panic!("expected Incomplete, got {other:?}"),
        }

        std::fs::write(data.join("Tex32_1.cnt"), b"stub").unwrap();
        std::fs::write(data.join("tex32_2.cnt"), b"stub").unwrap();
        std::fs::write(data.join("VIGNETTE.CNT"), b"stub").unwrap();

        assert_eq!(validate_install(&root), Ok(data.clone()));
        assert_eq!(validate_install(&data), Ok(data));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_language_str_handles_all_five_languages_locales_and_comments() {
        // English names & localized spellings
        assert_eq!(parse_language_str("English"), Some(DetectedLanguage::English));
        assert_eq!(parse_language_str("english"), Some(DetectedLanguage::English));
        assert_eq!(parse_language_str("French"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("Français"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("FRANÇAIS"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("Francais"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("Spanish"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_language_str("Español"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_language_str("Espanol"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_language_str("Italian"), Some(DetectedLanguage::Italian));
        assert_eq!(parse_language_str("Italiano"), Some(DetectedLanguage::Italian));
        assert_eq!(parse_language_str("German"), Some(DetectedLanguage::German));
        assert_eq!(parse_language_str("Deutsch"), Some(DetectedLanguage::German));

        // ISO / POSIX / BCP-47 tags & suffixes
        assert_eq!(parse_language_str("en"), Some(DetectedLanguage::English));
        assert_eq!(parse_language_str("en_US"), Some(DetectedLanguage::English));
        assert_eq!(parse_language_str("en-GB"), Some(DetectedLanguage::English));
        assert_eq!(parse_language_str("fr"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("fr_FR.UTF-8"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("fr-CA"), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("es"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_language_str("es_ES"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_language_str("es-419"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_language_str("it"), Some(DetectedLanguage::Italian));
        assert_eq!(parse_language_str("it_IT.UTF-8"), Some(DetectedLanguage::Italian));
        assert_eq!(parse_language_str("de"), Some(DetectedLanguage::German));
        assert_eq!(parse_language_str("de_DE"), Some(DetectedLanguage::German));
        assert_eq!(parse_language_str("de_AT@euro"), Some(DetectedLanguage::German));
        assert_eq!(parse_language_str("de-CH"), Some(DetectedLanguage::German));

        // Quotes & inline comments
        assert_eq!(parse_language_str("  \"Français\" ; retail setup  "), Some(DetectedLanguage::French));
        assert_eq!(parse_language_str("'Deutsch' # inline"), Some(DetectedLanguage::German));

        // Unknown / empty / C / POSIX
        assert_eq!(parse_language_str(""), None);
        assert_eq!(parse_language_str("   "), None);
        assert_eq!(parse_language_str("C"), None);
        assert_eq!(parse_language_str("C.UTF-8"), None);
        assert_eq!(parse_language_str("POSIX"), None);
        assert_eq!(parse_language_str("ja_JP.UTF-8"), None);
        assert_eq!(parse_language_str("nl_NL"), None);
        assert_eq!(parse_language_str("Klingon"), None);

        // `as_fix_name` sanity check
        assert_eq!(DetectedLanguage::English.as_fix_name(), "English");
        assert_eq!(DetectedLanguage::French.as_fix_name(), "French");
        assert_eq!(DetectedLanguage::Spanish.as_fix_name(), "Spanish");
        assert_eq!(DetectedLanguage::Italian.as_fix_name(), "Italian");
        assert_eq!(DetectedLanguage::German.as_fix_name(), "German");
    }

    #[test]
    fn parse_ubi_ini_bytes_handles_gog_layout_encodings_and_section_isolation() {
        // Real GOG-style ubi.ini with multiple sections
        let gog = b"\
[OSD]\r\n\
Valid = TRUE\r\n\
\r\n\
[Rayman Arena]\r\n\
Language=English\r\n\
Directory=C:\\GOG Games\\Rayman Arena\r\n\
\r\n\
[Rayman3]\r\n\
GLI_Dll=DirectX8\r\n\
Language=German\r\n\
Directory=C:\\GOG Games\\Rayman 3\r\n\
\r\n\
[BetterRayman3]\r\n\
Language=French\r\n";
        let (lang, dir) = parse_ubi_ini_bytes(gog);
        assert_eq!(lang, Some(DetectedLanguage::German));
        assert_eq!(dir.as_deref(), Some(r"C:\GOG Games\Rayman 3"));

        // Spaced `[Rayman 3]` header + CP1252 `Français` (`0xE7`) + quoted Directory
        let cp1252 = b"[Rayman 3]\r\nDirectory=\"C:\\Custom\\Rayman 3\"\r\nLanguage=Fran\xe7ais\r\n";
        let (lang, dir) = parse_ubi_ini_bytes(cp1252);
        assert_eq!(lang, Some(DetectedLanguage::French));
        assert_eq!(dir.as_deref(), Some(r"C:\Custom\Rayman 3"));

        // UTF-8 `Español` with UTF-8 BOM
        let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
        utf8_bom.extend_from_slice("[Rayman3]\nLanguage=Español\n".as_bytes());
        let (lang, dir) = parse_ubi_ini_bytes(&utf8_bom);
        assert_eq!(lang, Some(DetectedLanguage::Spanish));
        assert_eq!(dir, None);

        // UTF-16 LE with BOM
        let utf16_text = "[Rayman 3]\r\nLanguage=Italiano\r\nDirectory=D:\\Games\\R3\r\n";
        let mut utf16_le = vec![0xFF, 0xFE];
        for unit in utf16_text.encode_utf16() {
            utf16_le.extend_from_slice(&unit.to_le_bytes());
        }
        let (lang, dir) = parse_ubi_ini_bytes(&utf16_le);
        assert_eq!(lang, Some(DetectedLanguage::Italian));
        assert_eq!(dir.as_deref(), Some(r"D:\Games\R3"));

        // Ignores `Language=` in `[Rayman Arena]` when `[Rayman3]` has none
        let other_only = b"[Rayman Arena]\nLanguage=French\n[Rayman3]\nGLI_Dll=DirectX8\n";
        let (lang, dir) = parse_ubi_ini_bytes(other_only);
        assert_eq!(lang, None);
        assert_eq!(dir, None);
    }

    #[test]
    fn read_ubi_ini_discovers_case_insensitive_wine_prefix_from_game_dir_hint() {
        let root = temp_dir("wine-ubi-ini");
        let drive_c = root.join("prefix").join("drive_c");
        let ubisoft_dir = drive_c.join("Windows").join("UBISOFT");
        let data_dir = drive_c.join("GOG Games").join("Rayman 3").join("Gamedatabin");
        std::fs::create_dir_all(&ubisoft_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();

        let ini_path = ubisoft_dir.join("UBI.INI");
        std::fs::write(
            &ini_path,
            b"[Rayman3]\r\nLanguage=Fran\xe7ais\r\nDirectory=C:\\GOG Games\\Rayman 3\r\n",
        )
        .unwrap();

        let info = read_ubi_ini(Some(&data_dir)).expect("must discover prefix UBI.INI");
        assert_eq!(info.language, Some(DetectedLanguage::French));
        // Use canonicalize so case-insensitive filesystems (Windows NTFS, macOS APFS)
        // match `drive_c/windows/Ubisoft/ubi.ini` with `drive_c/Windows/UBISOFT/UBI.INI`.
        assert_eq!(
            std::fs::canonicalize(&info.source).unwrap(),
            std::fs::canonicalize(&ini_path).unwrap(),
        );
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            std::fs::canonicalize(info.directory.as_ref().unwrap()).unwrap(),
            std::fs::canonicalize(drive_c.join("GOG Games").join("Rayman 3")).unwrap(),
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_ubi_directory_maps_wine_drive_c_and_validates_install() {
        let root = temp_dir("resolve-dir");
        let drive_c = root.join("pfx").join("drive_c");
        let ini_path = drive_c.join("windows").join("Ubisoft").join("ubi.ini");
        let game_root = drive_c.join("Custom Games").join("Rayman 3");
        let data = game_root.join("Gamedatabin");
        std::fs::create_dir_all(ini_path.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        for f in REQUIRED_DATA_FILES {
            std::fs::write(data.join(f), b"stub").unwrap();
        }

        #[cfg(not(target_os = "windows"))]
        {
            // Mixed-case Windows path must resolve case-insensitively inside `drive_c` and validate.
            let resolved = resolve_ubi_directory(r"C:\CUSTOM GAMES\rayman 3\", &ini_path)
                .expect("C:\\ path inside Wine prefix must resolve");
            assert_eq!(
                std::fs::canonicalize(&resolved).unwrap(),
                std::fs::canonicalize(&game_root).unwrap(),
            );
            assert_eq!(
                std::fs::canonicalize(validate_install(&resolved).unwrap()).unwrap(),
                std::fs::canonicalize(&data).unwrap(),
            );
        }
        #[cfg(target_os = "windows")]
        {
            let resolved = resolve_ubi_directory(&game_root.to_string_lossy(), &ini_path)
                .expect("Windows path must resolve directly");
            assert_eq!(
                std::fs::canonicalize(&resolved).unwrap(),
                std::fs::canonicalize(&game_root).unwrap(),
            );
            assert_eq!(
                std::fs::canonicalize(validate_install(&resolved).unwrap()).unwrap(),
                std::fs::canonicalize(&data).unwrap(),
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_posix_locale_list_and_macos_apple_languages() {
        assert_eq!(parse_posix_locale_list("C:fr_FR.UTF-8:en_US"), Some(DetectedLanguage::French));
        assert_eq!(parse_posix_locale_list("POSIX:C.UTF-8:de_AT@euro"), Some(DetectedLanguage::German));
        assert_eq!(parse_posix_locale_list("ja_JP:es-419:en_US"), Some(DetectedLanguage::Spanish));
        assert_eq!(parse_posix_locale_list("C:POSIX:"), None);

        let apple_plist = "(\n    \"ja-JP\",\n    \"de-DE\",\n    \"en-US\"\n)\n";
        assert_eq!(parse_macos_apple_languages(apple_plist), Some(DetectedLanguage::German));
        assert_eq!(parse_macos_apple_languages("(\n    fr,\n    en\n)"), Some(DetectedLanguage::French));
    }
}
