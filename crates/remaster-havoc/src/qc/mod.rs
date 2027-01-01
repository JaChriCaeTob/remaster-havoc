//! Unified Quality Control (`--qc`) orchestrator combining:
//! - Layer 1 (`sim_audit`): headless CPU simulation, script, progression & audio checks
//! - Layer 2 (`gpu_audit`): single-process headless Vulkan GPU perf, auto-POI captures & pixel health
//! - Layer 4 (`crate::replay`): deterministic `.r3rec` gameplay replay verification
//!
//! Writes a structured JSON report (`<out_dir>/qc_report.json`) consumed by
//! `tools/qc_sweep.py` and prints a concise terminal summary table.

pub mod gpu_audit;
pub mod sim_audit;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

pub use gpu_audit::GpuLevelReport;
pub use sim_audit::{QcFinding, Severity, SimLevelReport, SimPoi};

/// CLI / programmatic configuration for a unified QC sweep.
#[derive(Debug, Clone)]
pub struct QcOptions {
    /// `"all"` or comma-separated level names (e.g. `"tower_40,wood_10"`).
    pub levels_spec: String,
    pub run_sim: bool,
    pub run_gpu: bool,
    /// Directory receiving `qc_report.json` and `shots/*.png` (default `"qc-report"`).
    pub out_dir: PathBuf,
    /// Headless simulation ticks per level for Layer 1 (default `300`).
    pub sim_ticks: usize,
    /// Steady-state measured GPU frames per level for Layer 2 (default `20`).
    pub gpu_frames: usize,
    /// Offscreen render resolution `(width, height)` for Layer 2 (default `(1280, 720)`).
    pub size: (u32, u32),
    /// Also capture `<level>_spawn_classic.png` in Classic 2003 mode for A/B comparison.
    pub capture_classic: bool,
    pub dlss_mode: crate::settings::DlssMode,
    /// Optional path to a `.r3rec` file or directory containing `.r3rec` gameplay clips.
    pub replays_dir: Option<PathBuf>,
}

impl Default for QcOptions {
    fn default() -> Self {
        Self {
            levels_spec: "all".to_owned(),
            run_sim: true,
            run_gpu: true,
            out_dir: PathBuf::from("qc-report"),
            sim_ticks: 300,
            gpu_frames: 20,
            size: (1280, 720),
            capture_classic: false,
            dlss_mode: crate::settings::DlssMode::Off,
            replays_dir: None,
        }
    }
}

/// Top-level JSON report written to `<out_dir>/qc_report.json`.
#[derive(Debug, Serialize)]
pub struct QcReport {
    pub format: u32,
    pub version: String,
    pub generated_unix: u64,
    pub gpu_name: Option<String>,
    pub gpu_backend: Option<String>,
    pub resolution: [u32; 2],
    pub levels: Vec<QcLevelReport>,
    pub replays: Vec<crate::replay::ReplayReport>,
    pub summary: QcSummary,
}

/// Combined Layer 1 + Layer 2 audit record for a single level.
#[derive(Debug, Serialize)]
pub struct QcLevelReport {
    pub level: String,
    pub title: String,
    pub world: Option<String>,
    /// `"pass"`, `"warn"`, or `"fail"`.
    pub status: String,
    pub sim: Option<SimLevelReport>,
    pub gpu: Option<GpuLevelReport>,
    pub findings: Vec<QcFinding>,
}

/// Aggregate pass/warn/fail counts across levels, findings, and replays.
#[derive(Debug, Serialize)]
pub struct QcSummary {
    pub total_levels: usize,
    pub passed: usize,
    pub warned: usize,
    pub failed: usize,
    pub total_findings_fail: usize,
    pub total_findings_warn: usize,
    pub replays_total: usize,
    pub replays_passed: usize,
    pub replays_failed: usize,
    pub elapsed_secs: f64,
}

/// Runs the configured QC layers, writes `<out_dir>/qc_report.json`, and prints
/// a terminal summary table.
pub fn run(
    settings: &crate::settings::Settings,
    data: &crate::data::GameData,
    opts: &QcOptions,
) -> Result<QcReport, String> {
    let t0 = Instant::now();
    let levels = sim_audit::resolve_level_list(data, &opts.levels_spec);
    if levels.is_empty() {
        return Err(format!("no levels matched '{}'", opts.levels_spec));
    }

    std::fs::create_dir_all(&opts.out_dir)
        .map_err(|e| format!("failed to create QC output dir {}: {e}", opts.out_dir.display()))?;

    // 1. Layer 1: CPU simulation, script, progression & audio audit (load Fix & FIXE.HXC once).
    let mut sim_results: HashMap<String, Result<SimLevelReport, String>> = HashMap::new();
    if opts.run_sim {
        println!(
            "[qc] Layer 1 (sim): auditing {} level(s) ({} ticks each)...",
            levels.len(),
            opts.sim_ticks
        );
        let fix = r3_data::level::memory::Memory::load(&data.dir, None)
            .and_then(|mem| r3_data::level::fix::Fix::read(&mem))
            .ok();
        let fixe_bank = r3_data::sound::SoundBank::load_for_level(&data.dir, "FIXE").ok();

        let total = levels.len();
        for (idx, level_name) in levels.iter().enumerate() {
            let res = sim_audit::audit_level_sim_with_fix(
                data,
                fix.as_ref(),
                fixe_bank.as_ref(),
                level_name,
                opts.sim_ticks,
            );
            match &res {
                Ok(rep) => {
                    let n_fail = count_severity(&rep.findings, Severity::Fail);
                    let n_warn = count_severity(&rep.findings, Severity::Warn);
                    println!(
                        "[qc] [sim {}/{}] {:12} | pois={} | {}f/{}w",
                        idx + 1,
                        total,
                        level_name,
                        rep.pois.len(),
                        n_fail,
                        n_warn
                    );
                }
                Err(err) => {
                    eprintln!("[qc] [sim {}/{}] {:12} | ERROR: {err}", idx + 1, total, level_name);
                }
            }
            sim_results.insert(level_name.clone(), res);
        }
    }

    // 2. Layer 2: Single-process headless Vulkan GPU perf, auto-POI captures & pixel health.
    let mut gpu_name = None;
    let mut gpu_backend = None;
    let mut gpu_results: HashMap<String, Result<GpuLevelReport, String>> = HashMap::new();
    if opts.run_gpu {
        println!(
            "[qc] Layer 2 (gpu): auditing {} level(s) @ {}x{} ({} measured frames)...",
            levels.len(),
            opts.size.0,
            opts.size.1,
            opts.gpu_frames.max(1)
        );
        let sim_pois: HashMap<&str, &[SimPoi]> = sim_results
            .iter()
            .filter_map(|(name, res)| res.as_ref().ok().map(|rep| (name.as_str(), rep.pois.as_slice())))
            .collect();
        let sweep = gpu_audit::run_gpu_sweep(settings, data, &levels, &sim_pois, opts)?;
        gpu_name = Some(sweep.gpu_name);
        gpu_backend = Some(sweep.gpu_backend);
        gpu_results = sweep.reports;
    }

    // 3. Layer 4: Deterministic gameplay replay suite (if directory exists and contains `.r3rec` clips).
    let mut replays = Vec::new();
    if let Some(ref replay_path) = opts.replays_dir {
        if replay_path.exists() && path_has_r3rec(replay_path) {
            println!("[qc] Layer 4 (replays): running clips under {}...", replay_path.display());
            match crate::replay::run_replay_path(data, replay_path) {
                Ok(reps) => {
                    for r in &reps {
                        let tag = if r.passed { "PASS" } else { "FAIL" };
                        println!(
                            "[qc] [replay] {:4} | {:12} | {} ({} frames, {:.1} ms, {}/{} assertions)",
                            tag,
                            r.level,
                            r.clip_path,
                            r.frames_run,
                            r.elapsed_ms,
                            r.assertions_passed,
                            r.assertions_passed + r.assertions_failed
                        );
                    }
                    replays = reps;
                }
                Err(err) => {
                    eprintln!("[qc] Layer 4 (replays) error: {err}");
                    replays.push(crate::replay::ReplayReport {
                        clip_path: replay_path.display().to_string(),
                        level: String::new(),
                        passed: false,
                        frames_run: 0,
                        elapsed_ms: 0.0,
                        assertions_passed: 0,
                        assertions_failed: 1,
                        failures: vec![err],
                        notes: Vec::new(),
                    });
                }
            }
        }
    }

    // 4. Assemble per-level combined reports & summary.
    let mut level_reports = Vec::with_capacity(levels.len());
    let mut passed = 0usize;
    let mut warned = 0usize;
    let mut failed = 0usize;
    let mut total_findings_fail = 0usize;
    let mut total_findings_warn = 0usize;

    for level_name in &levels {
        let title = r3_sim::campaign::display_stage_label(level_name);
        let world = r3_sim::campaign::find_stage(level_name).map(|(_, w, _)| w.name.to_owned());
        let mut findings = Vec::new();

        let sim = match sim_results.remove(level_name) {
            Some(Ok(rep)) => {
                for f in &rep.findings {
                    findings.push(copy_finding(f));
                }
                Some(rep)
            }
            Some(Err(err)) => {
                findings.push(QcFinding {
                    severity: Severity::Fail,
                    category: "sim_load".to_owned(),
                    message: err,
                    pos: None,
                });
                None
            }
            None => None,
        };

        let gpu = match gpu_results.remove(level_name) {
            Some(Ok(rep)) => {
                for f in &rep.findings {
                    findings.push(copy_finding(f));
                }
                Some(rep)
            }
            Some(Err(err)) => {
                findings.push(QcFinding {
                    severity: Severity::Fail,
                    category: "gpu_load".to_owned(),
                    message: err,
                    pos: None,
                });
                None
            }
            None => None,
        };

        let n_fail = count_severity(&findings, Severity::Fail);
        let n_warn = count_severity(&findings, Severity::Warn);
        total_findings_fail += n_fail;
        total_findings_warn += n_warn;

        let status = if n_fail > 0 {
            failed += 1;
            "fail"
        } else if n_warn > 0 {
            warned += 1;
            "warn"
        } else {
            passed += 1;
            "pass"
        };

        level_reports.push(QcLevelReport {
            level: level_name.clone(),
            title,
            world,
            status: status.to_owned(),
            sim,
            gpu,
            findings,
        });
    }

    let replays_total = replays.len();
    let replays_passed = replays.iter().filter(|r| r.passed).count();
    let replays_failed = replays_total.saturating_sub(replays_passed);
    let elapsed_secs = t0.elapsed().as_secs_f64();

    let generated_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    let report = QcReport {
        format: 1,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        generated_unix,
        gpu_name,
        gpu_backend,
        resolution: [opts.size.0, opts.size.1],
        levels: level_reports,
        replays,
        summary: QcSummary {
            total_levels: levels.len(),
            passed,
            warned,
            failed,
            total_findings_fail,
            total_findings_warn,
            replays_total,
            replays_passed,
            replays_failed,
            elapsed_secs,
        },
    };

    // 5. Write pretty JSON & print terminal summary table.
    let report_path = opts.out_dir.join("qc_report.json");
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("failed to serialize QC report: {e}"))?;
    std::fs::write(&report_path, json)
        .map_err(|e| format!("failed to write {}: {e}", report_path.display()))?;

    print_summary_table(&report, &report_path);

    Ok(report)
}

fn copy_finding(f: &QcFinding) -> QcFinding {
    let severity = match f.severity {
        Severity::Info => Severity::Info,
        Severity::Warn => Severity::Warn,
        Severity::Fail => Severity::Fail,
    };
    QcFinding {
        severity,
        category: f.category.clone(),
        message: f.message.clone(),
        pos: f.pos,
    }
}

fn count_severity(findings: &[QcFinding], target: Severity) -> usize {
    findings
        .iter()
        .filter(|f| {
            matches!(
                (&f.severity, &target),
                (Severity::Info, Severity::Info)
                    | (Severity::Warn, Severity::Warn)
                    | (Severity::Fail, Severity::Fail)
            )
        })
        .count()
}

fn path_has_r3rec(path: &Path) -> bool {
    if path.is_file() {
        return path.extension().is_some_and(|e| e.eq_ignore_ascii_case("r3rec"));
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("r3rec")) {
            return true;
        }
        if p.is_dir() && path_has_r3rec(&p) {
            return true;
        }
    }
    false
}

fn fmt_commas(n: usize) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn print_summary_table(report: &QcReport, report_path: &Path) {
    println!();
    println!("============================================================================================");
    println!(
        "{:<12} | {:<6} | {:>9} | {:>7} | {:>15} | {}",
        "LEVEL", "STATUS", "TRIS", "LOAD", "GPU p50/p95", "FINDINGS"
    );
    println!("--------------------------------------------------------------------------------------------");
    for lvl in &report.levels {
        let status = lvl.status.to_ascii_uppercase();
        let (tris_str, load_str, gpu_str) = match &lvl.gpu {
            Some(g) => (
                fmt_commas(g.triangles),
                format!("{:.0}ms", g.load_ms),
                format!("{:5.2} / {:5.2}ms", g.gpu_p50_ms, g.gpu_p95_ms),
            ),
            None => ("-".to_owned(), "-".to_owned(), "-".to_owned()),
        };
        let n_fail = count_severity(&lvl.findings, Severity::Fail);
        let n_warn = count_severity(&lvl.findings, Severity::Warn);
        let findings_str = if n_fail == 0 && n_warn == 0 {
            "clean".to_owned()
        } else {
            format!("{n_fail} fail, {n_warn} warn")
        };
        println!(
            "{:<12} | {:<6} | {:>9} | {:>7} | {:>15} | {}",
            lvl.level, status, tris_str, load_str, gpu_str, findings_str
        );
    }
    println!("============================================================================================");

    // Highlight every failure and up to 3 warnings per level so CLI runs are immediately actionable.
    for lvl in &report.levels {
        let fails: Vec<&QcFinding> = lvl
            .findings
            .iter()
            .filter(|f| matches!(f.severity, Severity::Fail))
            .collect();
        let warns: Vec<&QcFinding> = lvl
            .findings
            .iter()
            .filter(|f| matches!(f.severity, Severity::Warn))
            .collect();
        if !fails.is_empty() || !warns.is_empty() {
            println!("  {} ({}):", lvl.level, lvl.title);
            for f in fails {
                println!("    [FAIL][{}] {}", f.category, f.message);
            }
            for w in warns.iter().take(3) {
                println!("    [WARN][{}] {}", w.category, w.message);
            }
            if warns.len() > 3 {
                println!("    ... and {} more warning(s) in JSON report", warns.len() - 3);
            }
        }
    }

    let s = &report.summary;
    let replay_part = if s.replays_total > 0 {
        format!(" | Replays: {}/{} pass", s.replays_passed, s.replays_total)
    } else {
        String::new()
    };
    println!(
        "QC SUMMARY: {} levels ({} pass, {} warn, {} fail) | Findings: {} fail, {} warn{} | {:.1}s",
        s.total_levels,
        s.passed,
        s.warned,
        s.failed,
        s.total_findings_fail,
        s.total_findings_warn,
        replay_part,
        s.elapsed_secs
    );
    println!("Report written to {}", report_path.display());
}
