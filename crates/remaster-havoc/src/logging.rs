//! Standard session logging to both stderr and a file in the app's data
//! directory (`~/.local/share/remaster-havoc/logs/latest.log` on Linux).
//!
//! Each launch rotates the prior `latest.log` to `previous.log` so the last
//! two sessions are always on disk for bug reports, and flushes every record
//! immediately so crashes and panics are preserved.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use log::{Log, Metadata, Record};

const DEFAULT_FILTER: &str = "info,wgpu_core=warn,wgpu_hal=warn,naga=warn";

/// Default log file path (`<data_local_dir>/remaster-havoc/logs/latest.log`),
/// overridable via `RH_LOG_FILE`.
pub fn default_log_path() -> PathBuf {
    if let Ok(p) = std::env::var("RH_LOG_FILE") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("remaster-havoc").join("logs").join("latest.log")
}

/// Rotates an existing `latest.log` to `previous.log` beside it and creates a
/// fresh log file.
fn open_rotated(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if path.exists() {
        let prev = path.with_file_name("previous.log");
        let _ = fs::rename(path, prev);
    }
    File::create(path)
}

struct DualLogger {
    filter: env_logger::Logger,
    file: Option<Mutex<File>>,
    started: Instant,
}

impl DualLogger {
    fn format_line(&self, record: &Record<'_>) -> String {
        let secs = self.started.elapsed().as_secs_f64();
        format!("[{secs:8.3}s {:5} {}] {}\n", record.level(), record.target(), record.args())
    }
}

impl Log for DualLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.filter.enabled(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if !self.filter.matches(record) {
            return;
        }
        let line = self.format_line(record);
        let _ = io::stderr().write_all(line.as_bytes());
        if let Some(file) = &self.file {
            if let Ok(mut f) = file.lock() {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
        }
    }

    fn flush(&self) {
        let _ = io::stderr().flush();
        if let Some(file) = &self.file {
            if let Ok(mut f) = file.lock() {
                let _ = f.flush();
            }
        }
    }
}

/// Initializes stderr + file logging and installs a panic hook that writes
/// panics into the log file before delegating to the default handler.
/// Returns the active log file path if opening it succeeded.
pub fn init() -> Option<PathBuf> {
    let filter = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(DEFAULT_FILTER)).build();
    let max_level = filter.filter();
    let path = default_log_path();
    let (file, opened_path) = match open_rotated(&path) {
        Ok(f) => (Some(Mutex::new(f)), Some(path)),
        Err(e) => {
            eprintln!("could not open log file {}: {e}", path.display());
            (None, None)
        }
    };
    let logger = DualLogger { filter, file, started: Instant::now() };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(max_level);
    }
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("PANIC: {info}");
        log::logger().flush();
        prev_hook(info);
    }));
    if let Some(p) = &opened_path {
        log::info!("Remaster Havoc {} · log file: {}", env!("CARGO_PKG_VERSION"), p.display());
    }
    opened_path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_rotated_keeps_previous_session_log() {
        let dir = std::env::temp_dir().join(format!("remaster-havoc-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let latest = dir.join("latest.log");
        let previous = dir.join("previous.log");

        {
            let mut f = open_rotated(&latest).unwrap();
            writeln!(f, "session 1").unwrap();
        }
        assert!(latest.exists());
        assert!(!previous.exists());

        {
            let mut f = open_rotated(&latest).unwrap();
            writeln!(f, "session 2").unwrap();
        }
        assert_eq!(fs::read_to_string(&previous).unwrap().trim(), "session 1");
        assert_eq!(fs::read_to_string(&latest).unwrap().trim(), "session 2");

        let _ = fs::remove_dir_all(&dir);
    }
}
