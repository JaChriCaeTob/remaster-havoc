//! Opt-in integration with RecompLauncher (https://recomplauncher.com).
//!
//! When Remaster Havoc is started normally (without `--data-dir` or the
//! `RECOMPLAUNCHER*` environment variables), every helper here returns
//! `false` / `None` and standalone behavior is 100% unchanged.
//!
//! When started by RecompLauncher:
//! - `RECOMPLAUNCHER=1` turns off every in-app self-update check, download,
//!   binary replacement, and `.old` cleanup path because RecompLauncher owns
//!   updates and rollbacks.
//! - `--data-dir <path>` or `RECOMPLAUNCHER_DATA` routes ALL writable files
//!   (`settings.toml`, `saves/`, `logs/`, `rework/` mods, `cache/`,
//!   `screenshots/`, and managed FFmpeg tools) strictly inside `{data}`,
//!   winning over any adjacent portable folder.
//! - `RECOMPLAUNCHER_MODE=bigpicture` defaults first-run display mode to
//!   borderless fullscreen when no `settings.toml` exists yet.
//! - `RECOMPLAUNCHER_PAD` supplies the default button-prompt glyph family
//!   (`xbox` / `playstation` / `nintendo`) before a specific controller name
//!   overrides it.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::gamepad::ControllerKind;

static CLI_DATA_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Parses `--data-dir <path>` / `--data-dir=<path>` from CLI arguments.
/// Must be called at the very start of `main()` before logging or settings init.
pub fn init_from_args(args: &[String]) {
    let dir = extract_path_arg(args, &["--data-dir"]);
    let _ = CLI_DATA_DIR.set(dir);
}

/// Extracts the last non-empty path value passed to any flag in `names`,
/// supporting both `--flag <path>` and `--flag=<path>` forms.
pub fn extract_path_arg(args: &[String], names: &[&str]) -> Option<PathBuf> {
    let mut found: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let mut matched = false;
        for &name in names {
            if arg == name {
                if let Some(val) = args.get(i + 1) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        found = Some(PathBuf::from(trimmed));
                    }
                    i += 1;
                }
                matched = true;
                break;
            }
            if let Some(rest) = arg.strip_prefix(name).and_then(|s| s.strip_prefix('=')) {
                let trimmed = rest.trim();
                if !trimmed.is_empty() {
                    found = Some(PathBuf::from(trimmed));
                }
                matched = true;
                break;
            }
        }
        let _ = matched;
        i += 1;
    }
    found
}

fn parse_managed(val: Option<&str>) -> bool {
    val.map(str::trim).is_some_and(|v| {
        v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
    })
}

/// True when launched by RecompLauncher (`RECOMPLAUNCHER=1`).
pub fn is_managed() -> bool {
    parse_managed(std::env::var("RECOMPLAUNCHER").ok().as_deref())
}

/// Writable per-game data root when `--data-dir` or `RECOMPLAUNCHER_DATA` is set.
/// Explicit `--data-dir` takes precedence over `RECOMPLAUNCHER_DATA`.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(Some(p)) = CLI_DATA_DIR.get() {
        return Some(p.clone());
    }
    std::env::var_os("RECOMPLAUNCHER_DATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// True when launched from RecompLauncher Big Picture / TV mode.
pub fn is_big_picture() -> bool {
    std::env::var("RECOMPLAUNCHER_MODE")
        .ok()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("bigpicture"))
}

fn parse_pad_hint(val: Option<&str>) -> Option<ControllerKind> {
    let v = val?.trim().to_ascii_lowercase();
    if v.is_empty() || v == "none" {
        return None;
    }
    if v.contains("playstation") || v.contains("dualsense") || v.contains("dualshock") || v == "ps" || v == "ps4" || v == "ps5" {
        Some(ControllerKind::PlayStation)
    } else if v.contains("xbox") || v.contains("xinput") {
        Some(ControllerKind::Xbox)
    } else if v.contains("nintendo") || v.contains("switch") {
        Some(ControllerKind::Nintendo)
    } else {
        None
    }
}

/// Optional controller glyph family hint passed via `RECOMPLAUNCHER_PAD`.
pub fn pad_hint() -> Option<ControllerKind> {
    parse_pad_hint(std::env::var("RECOMPLAUNCHER_PAD").ok().as_deref())
}

/// Settings file inside `{data}` (`{data}/settings.toml`).
pub fn settings_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("settings.toml"))
}

/// Saves directory inside `{data}` (`{data}/saves`).
pub fn saves_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("saves"))
}

/// Logs directory inside `{data}` (`{data}/logs`).
pub fn logs_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("logs"))
}

/// Rework / mods directory inside `{data}` (`{data}/rework`).
pub fn rework_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("rework"))
}

/// Cache directory inside `{data}` (`{data}/cache`) — excluded from cloud saves & backups.
pub fn cache_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("cache"))
}

/// Photo Mode screenshots directory inside `{data}` (`{data}/screenshots`).
pub fn screenshots_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("screenshots"))
}

/// Managed FFmpeg tools directory inside `{data}` (`{data}/tools/ffmpeg`).
pub fn ffmpeg_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("tools").join("ffmpeg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_path_arg_handles_space_and_equals_forms() {
        let args = vec![
            "--game".to_owned(),
            "/games/r3".to_owned(),
            "--data-dir=/tmp/rl-data".to_owned(),
        ];
        assert_eq!(extract_path_arg(&args, &["--game-dir", "--game"]), Some(PathBuf::from("/games/r3")));
        assert_eq!(extract_path_arg(&args, &["--data-dir"]), Some(PathBuf::from("/tmp/rl-data")));

        let override_args = vec![
            "--game=/old/path".to_owned(),
            "--game-dir".to_owned(),
            "/new/path".to_owned(),
        ];
        assert_eq!(
            extract_path_arg(&override_args, &["--game-dir", "--game"]),
            Some(PathBuf::from("/new/path"))
        );

        let empty: Vec<String> = vec!["--game=".to_owned(), "--data-dir".to_owned(), "  ".to_owned()];
        assert_eq!(extract_path_arg(&empty, &["--game-dir", "--game"]), None);
        assert_eq!(extract_path_arg(&empty, &["--data-dir"]), None);
    }

    #[test]
    fn managed_and_pad_hint_parsing_match_recomplauncher_values() {
        assert!(parse_managed(Some("1")));
        assert!(parse_managed(Some("true")));
        assert!(parse_managed(Some("YES")));
        assert!(!parse_managed(Some("0")));
        assert!(!parse_managed(Some("")));
        assert!(!parse_managed(None));

        assert_eq!(parse_pad_hint(Some("playstation")), Some(ControllerKind::PlayStation));
        assert_eq!(parse_pad_hint(Some("xbox")), Some(ControllerKind::Xbox));
        assert_eq!(parse_pad_hint(Some("nintendo")), Some(ControllerKind::Nintendo));
        assert_eq!(parse_pad_hint(Some("none")), None);
        assert_eq!(parse_pad_hint(Some("")), None);
        assert_eq!(parse_pad_hint(None), None);
    }
}
