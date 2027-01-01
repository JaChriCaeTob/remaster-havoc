#!/usr/bin/env python3
"""Remaster Havoc — Layer 3 QC Orchestrator, Baseline Diff, Perceptual Image Diff & Dashboard.

Runs `remaster-havoc --qc|--qc-sim|--qc-gpu` (or re-analyzes an existing `qc_report.json`
with `--skip-run`), compares performance/poly/VRAM/load budgets and findings against a
saved baseline, computes perceptual image diffs + amplified heatmaps for every screenshot,
and renders a self-contained offline HTML triage dashboard (`index.html`) plus a compact
Markdown summary (`summary.md`).
"""

from __future__ import annotations

import argparse
import datetime as dt
import html
import json
import math
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

try:
    from PIL import Image, ImageChops, ImageMath, ImageStat

    HAS_PIL = True
except ImportError:
    HAS_PIL = False

try:
    import numpy as np  # type: ignore

    HAS_NUMPY = True
except ImportError:
    HAS_NUMPY = False


# ---------------------------------------------------------------------------
# Regression & Perceptual Diff Thresholds
# ---------------------------------------------------------------------------

TRIANGLES_WARN_PCT = 15.0
TRIANGLES_FAIL_PCT = 35.0

GPU_P95_WARN_MS = 1.5
GPU_P95_WARN_PCT = 18.0
GPU_P95_FAIL_MS = 3.5
GPU_P95_FAIL_PCT = 35.0

LOAD_WARN_MS = 600.0
LOAD_WARN_PCT = 35.0

VRAM_WARN_MB = 80.0
VRAM_WARN_PCT = 20.0

VISUAL_WARN_RMSE_PCT = 2.0
VISUAL_WARN_SSIM = 0.96
VISUAL_WARN_P99_DIFF = 18.0  # 0..255 scale on 4x4 local max-channel diff

VISUAL_FAIL_RMSE_PCT = 15.0
VISUAL_FAIL_SSIM = 0.70

REPO_ROOT = Path(__file__).resolve().parent.parent

STAGE_COLORS = [
    "#38bdf8",  # tess+deform
    "#818cf8",  # particles+rain_sim
    "#f59e0b",  # sun_shadows
    "#fb923c",  # point_shadows
    "#22d3ee",  # water_sim
    "#2dd4bf",  # reflection
    "#34d399",  # opaque+shells+scatter
    "#a78bfa",  # ao+ssgi+ssr
    "#f472b6",  # mirrors+crystal
    "#60a5fa",  # blended+water+fx
    "#facc15",  # godrays
    "#c084fc",  # dlss
    "#fb7185",  # post+bloom+fxaa
]


# ---------------------------------------------------------------------------
# Utility Helpers
# ---------------------------------------------------------------------------

def _as_float(val: Any, default: float = 0.0) -> float:
    if val is None:
        return default
    try:
        f = float(val)
        return f if math.isfinite(f) else default
    except (TypeError, ValueError):
        return default


def _as_int(val: Any, default: int = 0) -> int:
    if val is None:
        return default
    try:
        return int(val)
    except (TypeError, ValueError):
        return default


def _as_str(val: Any, default: str = "") -> str:
    if val is None:
        return default
    return str(val)


def _norm_severity(val: Any) -> str:
    s = _as_str(val, "info").strip().lower()
    if s in ("fail", "failed", "error", "critical", "fatal"):
        return "fail"
    if s in ("warn", "warning"):
        return "warn"
    if s in ("pass", "ok"):
        return "pass"
    return "info"


def _norm_status(val: Any) -> str:
    s = _as_str(val, "pass").strip().lower()
    if s in ("fail", "failed", "error"):
        return "fail"
    if s in ("warn", "warning"):
        return "warn"
    return "pass"


def _max_status(*statuses: str) -> str:
    rank = {"pass": 0, "info": 0, "warn": 1, "fail": 2}
    best = "pass"
    best_r = 0
    for st in statuses:
        ns = _norm_status(st)
        r = rank.get(ns, 0)
        if r > best_r:
            best = ns
            best_r = r
    return best


def _pct_delta(cur: float, base: float) -> float | None:
    if base <= 1e-9:
        return None
    return ((cur - base) / base) * 100.0


def _fmt_unix(ts: Any) -> str:
    try:
        t = int(ts)
        if t <= 0:
            return "unknown"
        return dt.datetime.fromtimestamp(t, tz=dt.timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")
    except (TypeError, ValueError, OSError):
        return "unknown"


def _img_flat_data(img: "Image.Image") -> Any:
    if hasattr(img, "get_flattened_data"):
        return img.get_flattened_data()
    return img.getdata()


def _img_mul_f(a: "Image.Image", b: "Image.Image") -> "Image.Image":
    if hasattr(ImageMath, "lambda_eval"):
        return ImageMath.lambda_eval(lambda d: d["a"] * d["b"], a=a, b=b)
    return ImageMath.eval("a * b", a=a, b=b)  # type: ignore[attr-defined]


def _color(text: str, code: str) -> str:
    if sys.stdout.isatty() and not os.environ.get("NO_COLOR"):
        return f"\033[{code}m{text}\033[0m"
    return text


# ---------------------------------------------------------------------------
# Binary Discovery & Execution
# ---------------------------------------------------------------------------

def find_binary(explicit: str | None) -> Path | None:
    if explicit:
        p = Path(explicit).expanduser()
        return p if p.is_file() else None

    exe = ".exe" if os.name == "nt" else ""
    candidates = [
        Path.cwd() / "target" / "release" / f"remaster-havoc{exe}",
        REPO_ROOT / "target" / "release" / f"remaster-havoc{exe}",
        Path.cwd() / "target" / "debug" / f"remaster-havoc{exe}",
        REPO_ROOT / "target" / "debug" / f"remaster-havoc{exe}",
    ]
    for c in candidates:
        if c.is_file():
            return c
    found = shutil.which(f"remaster-havoc{exe}")
    return Path(found) if found else None


def build_engine_command(args: argparse.Namespace, bin_path: Path, out_dir: Path) -> list[str]:
    mode_flag = {
        "full": "--qc",
        "sim": "--qc-sim",
        "gpu": "--qc-gpu",
    }[args.mode]

    cmd: list[str] = [str(bin_path), mode_flag, args.levels, "--qc-out", str(out_dir)]

    if args.game_dir:
        cmd.extend(["--game-dir", str(args.game_dir)])

    if args.mode in ("full", "gpu"):
        cmd.extend(["--size", args.size])
        cmd.extend(["--qc-frames", str(args.frames)])
        if args.classic:
            cmd.append("--qc-classic")

    if args.mode in ("full", "sim"):
        cmd.extend(["--qc-ticks", str(args.ticks)])

    replays_dir = Path(args.replays)
    if args.replays_explicit or replays_dir.is_dir():
        cmd.extend(["--qc-replays", str(replays_dir)])

    # Wrap GPU/full runs in heavy-run when available and not disabled
    heavy_bin = shutil.which("heavy-run")
    want_heavy = False
    if args.no_heavy_run:
        want_heavy = False
    elif args.use_heavy_run:
        if heavy_bin:
            want_heavy = True
        else:
            print(
                _color("[warn] --use-heavy-run requested but `heavy-run` not found in PATH; running directly.", "33"),
                file=sys.stderr,
            )
    elif heavy_bin and args.mode in ("full", "gpu"):
        want_heavy = True

    if want_heavy and heavy_bin:
        heavy_class = "gpu" if args.mode in ("full", "gpu") else "medium"
        label = f"remaster-havoc QC ({args.mode}: {args.levels})"
        cmd = [heavy_bin, "--class", heavy_class, "--label", label, "--"] + cmd

    return cmd


def run_engine(args: argparse.Namespace, out_dir: Path) -> int:
    bin_path = find_binary(args.bin)
    if not bin_path:
        print(
            _color(
                "[error] Could not find `remaster-havoc` binary. Build with `cargo build --release` "
                "or pass `--bin <path>`.",
                "31",
            ),
            file=sys.stderr,
        )
        return 127

    out_dir.mkdir(parents=True, exist_ok=True)
    cmd = build_engine_command(args, bin_path, out_dir)
    print(_color(f"[qc] Running: {' '.join(cmd)}", "36"))
    t0 = time.monotonic()
    proc = subprocess.run(cmd, check=False)
    elapsed = time.monotonic() - t0
    print(_color(f"[qc] Engine exited with code {proc.returncode} in {elapsed:.1f}s", "36"))
    return proc.returncode


# ---------------------------------------------------------------------------
# Perceptual Visual Diff Engine (NumPy + Fast Pure-Pillow Fallback)
# ---------------------------------------------------------------------------

def _build_heatmap_luts() -> tuple[list[int], list[int], list[int], list[int], list[int]]:
    """Build 256-entry RGB + alpha + dimmed-background LUTs for amplified diff heatmaps."""
    lut_r = [0] * 256
    lut_g = [0] * 256
    lut_b = [0] * 256
    lut_a = [0] * 256
    lut_dim = [int(i * 0.36) for i in range(256)]

    for d in range(256):
        if d <= 3:
            lut_r[d] = 0
            lut_g[d] = 0
            lut_b[d] = 0
            lut_a[d] = 0
            continue
        # Amplify delta so small-but-real visual changes pop clearly
        t = min(1.0, ((d - 3) * 4.2) / 255.0)
        if t < 0.55:
            u = t / 0.55
            # Deep violet -> glowing hot magenta
            r = int(160 + (255 - 160) * u)
            g = int(20 + (45 - 20) * u)
            b = int(225 + (210 - 225) * u)
        else:
            u = (t - 0.55) / 0.45
            # Glowing hot magenta -> electric yellow
            r = 255
            g = int(45 + (248 - 45) * u)
            b = int(210 * (1.0 - u) + 60 * u)
        a = int(min(255, round((0.40 + 0.60 * math.sqrt(t)) * 255.0)))
        lut_r[d] = max(0, min(255, r))
        lut_g[d] = max(0, min(255, g))
        lut_b[d] = max(0, min(255, b))
        lut_a[d] = max(0, min(255, a))

    return lut_r, lut_g, lut_b, lut_a, lut_dim


_HEATMAP_LUTS: tuple[list[int], list[int], list[int], list[int], list[int]] | None = None


def _get_heatmap_luts() -> tuple[list[int], list[int], list[int], list[int], list[int]]:
    global _HEATMAP_LUTS
    if _HEATMAP_LUTS is None:
        _HEATMAP_LUTS = _build_heatmap_luts()
    return _HEATMAP_LUTS


def _make_heatmap_pillow(cur_rgb: "Image.Image", diff_max: "Image.Image") -> "Image.Image":
    lut_r, lut_g, lut_b, lut_a, lut_dim = _get_heatmap_luts()
    bg_l = cur_rgb.convert("L").point(lut_dim)
    bg_rgb = Image.merge("RGB", (bg_l, bg_l, bg_l))
    glow = Image.merge(
        "RGB",
        (diff_max.point(lut_r), diff_max.point(lut_g), diff_max.point(lut_b)),
    )
    alpha = diff_max.point(lut_a)
    return Image.composite(glow, bg_rgb, alpha)


def _compute_metrics_numpy(base_rgb: "Image.Image", cur_rgb: "Image.Image") -> tuple[dict[str, float], "Image.Image"]:
    a = np.asarray(base_rgb, dtype=np.float32)
    b = np.asarray(cur_rgb, dtype=np.float32)
    diff = np.abs(a - b)

    mae_pct = float(np.mean(diff) / 255.0 * 100.0)
    rmse_pct = float(math.sqrt(float(np.mean(diff * diff))) / 255.0 * 100.0)

    # Per-pixel max-channel diff (0..255) -> 4x4 local block mean -> 99th percentile
    diff_max_arr = np.max(diff, axis=2)
    h, w = diff_max_arr.shape
    if w >= 16 and h >= 16:
        bh4, bw4 = h // 4, w // 4
        local_4x4 = diff_max_arr[: bh4 * 4, : bw4 * 4].reshape(bh4, 4, bw4, 4).mean(axis=(1, 3))
        p99_diff = float(np.percentile(local_4x4, 99.0))
    else:
        p99_diff = float(np.percentile(diff_max_arr, 99.0))

    # Simplified 8x8 block SSIM on grayscale luma
    al = np.asarray(base_rgb.convert("L"), dtype=np.float32)
    bl = np.asarray(cur_rgb.convert("L"), dtype=np.float32)
    bh8, bw8 = h // 8, w // 8
    if bw8 >= 1 and bh8 >= 1:
        ax = al[: bh8 * 8, : bw8 * 8].reshape(bh8, 8, bw8, 8)
        bx = bl[: bh8 * 8, : bw8 * 8].reshape(bh8, 8, bw8, 8)
        mu_x = ax.mean(axis=(1, 3))
        mu_y = bx.mean(axis=(1, 3))
        ex2 = (ax * ax).mean(axis=(1, 3))
        ey2 = (bx * bx).mean(axis=(1, 3))
        exy = (ax * bx).mean(axis=(1, 3))
        vx = np.maximum(0.0, ex2 - mu_x * mu_x)
        vy = np.maximum(0.0, ey2 - mu_y * mu_y)
        vxy = exy - mu_x * mu_y
        c1, c2 = 6.5025, 58.5225
        num = (2.0 * mu_x * mu_y + c1) * (2.0 * vxy + c2)
        den = (mu_x * mu_x + mu_y * mu_y + c1) * (vx + vy + c2)
        ssim = float(np.mean(num / den))
    else:
        ssim = max(0.0, 1.0 - rmse_pct / 100.0)
    ssim = max(0.0, min(1.0, ssim))

    diff_max_img = Image.fromarray(np.clip(diff_max_arr, 0, 255).astype(np.uint8), mode="L")
    return {
        "mae_pct": round(mae_pct, 4),
        "rmse_pct": round(rmse_pct, 4),
        "ssim": round(ssim, 5),
        "p99_diff": round(p99_diff, 2),
    }, diff_max_img


def _percentile_from_hist(hist: list[int], pct: float) -> float:
    total = sum(hist)
    if total <= 0:
        return 0.0
    target = (pct / 100.0) * total
    acc = 0
    for val, count in enumerate(hist):
        acc += count
        if acc >= target:
            return float(val)
    return 255.0


def _compute_metrics_pillow(base_rgb: "Image.Image", cur_rgb: "Image.Image") -> tuple[dict[str, float], "Image.Image"]:
    diff_rgb = ImageChops.difference(base_rgb, cur_rgb)
    stat = ImageStat.Stat(diff_rgb)
    mae_pct = (sum(stat.mean) / 3.0) / 255.0 * 100.0
    rms_sq = sum(r * r for r in stat.rms) / 3.0
    rmse_pct = math.sqrt(rms_sq) / 255.0 * 100.0

    # Per-pixel max-channel diff (0..255)
    r_ch, g_ch, b_ch = diff_rgb.split()
    diff_max = ImageChops.lighter(ImageChops.lighter(r_ch, g_ch), b_ch)

    w, h = cur_rgb.size
    if w >= 16 and h >= 16:
        local_4x4 = diff_max.resize((w // 4, h // 4), Image.Resampling.BOX)
        p99_diff = _percentile_from_hist(local_4x4.histogram(), 99.0)
    else:
        p99_diff = _percentile_from_hist(diff_max.histogram(), 99.0)

    # Simplified 8x8 block SSIM in pure Pillow (C-speed BOX resize on float "F" bands)
    bw, bh = w // 8, h // 8
    if bw >= 1 and bh >= 1:
        box = (0, 0, bw * 8, bh * 8)
        ax = base_rgb.crop(box).convert("L").convert("F")
        bx = cur_rgb.crop(box).convert("L").convert("F")
        ax2 = _img_mul_f(ax, ax)
        bx2 = _img_mul_f(bx, bx)
        ab = _img_mul_f(ax, bx)

        mu_x = _img_flat_data(ax.resize((bw, bh), Image.Resampling.BOX))
        mu_y = _img_flat_data(bx.resize((bw, bh), Image.Resampling.BOX))
        ex2 = _img_flat_data(ax2.resize((bw, bh), Image.Resampling.BOX))
        ey2 = _img_flat_data(bx2.resize((bw, bh), Image.Resampling.BOX))
        exy = _img_flat_data(ab.resize((bw, bh), Image.Resampling.BOX))

        c1, c2 = 6.5025, 58.5225
        ssim_sum = 0.0
        n_blocks = bw * bh
        for mx, my, x2, y2, xy in zip(mu_x, mu_y, ex2, ey2, exy):
            vx = x2 - mx * mx
            if vx < 0.0:
                vx = 0.0
            vy = y2 - my * my
            if vy < 0.0:
                vy = 0.0
            vxy = xy - mx * my
            ssim_sum += ((2.0 * mx * my + c1) * (2.0 * vxy + c2)) / (
                (mx * mx + my * my + c1) * (vx + vy + c2)
            )
        ssim = ssim_sum / n_blocks
    else:
        ssim = max(0.0, 1.0 - rmse_pct / 100.0)
    ssim = max(0.0, min(1.0, ssim))

    return {
        "mae_pct": round(mae_pct, 4),
        "rmse_pct": round(rmse_pct, 4),
        "ssim": round(ssim, 5),
        "p99_diff": round(p99_diff, 2),
    }, diff_max


def compute_image_diff(
    baseline_img_path: Path,
    current_img_path: Path,
    diff_out_path: Path,
) -> dict[str, Any]:
    """Compare baseline vs current image and write amplified heatmap if visual threshold exceeded."""
    if not HAS_PIL:
        return {
            "compared": False,
            "error": "Pillow not installed",
            "visual_changed": False,
            "visual_severity": "pass",
        }

    with Image.open(baseline_img_path) as b_raw, Image.open(current_img_path) as c_raw:
        base_rgb = b_raw.convert("RGB")
        cur_rgb = c_raw.convert("RGB")
        size_mismatch = base_rgb.size != cur_rgb.size
        if size_mismatch:
            base_rgb = base_rgb.resize(cur_rgb.size, Image.Resampling.BILINEAR)

        if HAS_NUMPY:
            metrics, diff_max = _compute_metrics_numpy(base_rgb, cur_rgb)
        else:
            metrics, diff_max = _compute_metrics_pillow(base_rgb, cur_rgb)

        rmse_pct = metrics["rmse_pct"]
        ssim = metrics["ssim"]
        p99_diff = metrics["p99_diff"]

        visual_changed = (
            rmse_pct > VISUAL_WARN_RMSE_PCT
            or ssim < VISUAL_WARN_SSIM
            or p99_diff > VISUAL_WARN_P99_DIFF
        )
        visual_fail = rmse_pct > VISUAL_FAIL_RMSE_PCT or ssim < VISUAL_FAIL_SSIM
        visual_severity = "fail" if visual_fail else ("warn" if visual_changed else "pass")

        heatmap_written = False
        if visual_changed:
            diff_out_path.parent.mkdir(parents=True, exist_ok=True)
            heatmap = _make_heatmap_pillow(cur_rgb, diff_max)
            heatmap.save(diff_out_path, format="PNG", optimize=True, compress_level=6)
            heatmap_written = True

        return {
            "compared": True,
            "size_mismatch": size_mismatch,
            "mae_pct": metrics["mae_pct"],
            "rmse_pct": rmse_pct,
            "ssim": ssim,
            "p99_diff": p99_diff,
            "visual_changed": visual_changed,
            "visual_severity": visual_severity,
            "heatmap_written": heatmap_written,
            "engine": "numpy" if HAS_NUMPY else "pillow",
        }


def find_baseline_shot(baseline_shots_dir: Path, filename: str) -> Path | None:
    if not baseline_shots_dir.is_dir():
        return None
    exact = baseline_shots_dir / filename
    if exact.is_file():
        return exact
    stem = Path(filename).stem
    for ext in (".png", ".jpg", ".jpeg", ".webp"):
        cand = baseline_shots_dir / f"{stem}{ext}"
        if cand.is_file():
            return cand
    return None


def resolve_shot_file(out_dir: Path, raw_path: str) -> Path | None:
    if not raw_path:
        return None
    p = Path(raw_path)
    if p.is_absolute() and p.is_file():
        return p
    cand = out_dir / p
    if cand.is_file():
        return cand
    alt = out_dir / "shots" / p.name
    if alt.is_file():
        return alt
    return None


# ---------------------------------------------------------------------------
# Baseline Perf, Findings & Visual Diff Analysis Engine
# ---------------------------------------------------------------------------

def _collect_level_findings(lvl: dict[str, Any]) -> list[dict[str, Any]]:
    """Merge & deduplicate findings across level, sim, and gpu objects."""
    merged: list[dict[str, Any]] = []
    seen: set[tuple[str, str, str]] = set()

    def _add(items: Any, default_source: str) -> None:
        if not isinstance(items, list):
            return
        for item in items:
            if not isinstance(item, dict):
                continue
            sev = _norm_severity(item.get("severity"))
            cat = _as_str(item.get("category"), default_source).strip() or default_source
            msg = _as_str(item.get("message")).strip()
            if not msg:
                continue
            key = (sev, cat.lower(), msg)
            if key in seen:
                continue
            seen.add(key)
            pos = item.get("pos")
            if isinstance(pos, list) and len(pos) == 3:
                pos_clean: list[float] | None = [round(_as_float(v), 2) for v in pos]
            else:
                pos_clean = None
            merged.append(
                {
                    "severity": sev,
                    "category": cat,
                    "message": msg,
                    "pos": pos_clean,
                }
            )

    _add(lvl.get("findings"), "general")
    sim = lvl.get("sim")
    if isinstance(sim, dict):
        _add(sim.get("findings"), "sim")
    gpu = lvl.get("gpu")
    if isinstance(gpu, dict):
        _add(gpu.get("findings"), "gpu")
    return merged


def _extract_load_ms(lvl: dict[str, Any]) -> tuple[float | None, str]:
    gpu = lvl.get("gpu")
    if isinstance(gpu, dict) and gpu.get("load_ms") is not None:
        return _as_float(gpu.get("load_ms")), "gpu"
    sim = lvl.get("sim")
    if isinstance(sim, dict) and sim.get("load_ms") is not None:
        return _as_float(sim.get("load_ms")), "sim"
    return None, "none"


def _normalize_stages(gpu: dict[str, Any]) -> list[dict[str, Any]]:
    raw = gpu.get("gpu_stages_us")
    if not isinstance(raw, list):
        return []
    stages: list[dict[str, Any]] = []
    mean_sum = 0.0
    for st in raw:
        if not isinstance(st, dict):
            continue
        m = _as_float(st.get("mean_us"))
        mean_sum += max(0.0, m)
        stages.append(
            {
                "name": _as_str(st.get("name"), "unknown"),
                "mean_us": round(m, 2),
                "p95_us": round(_as_float(st.get("p95_us"), m), 2),
                "pct": st.get("pct"),
            }
        )
    for st in stages:
        if st["pct"] is None:
            st["pct"] = round((st["mean_us"] / mean_sum * 100.0) if mean_sum > 1e-6 else 0.0, 2)
        else:
            st["pct"] = round(_as_float(st["pct"]), 2)
    return stages


def _make_delta(cur: float | None, base: float | None) -> dict[str, Any] | None:
    if cur is None or base is None:
        return None
    diff = cur - base
    pct = _pct_delta(cur, base)
    return {
        "baseline": round(base, 3),
        "current": round(cur, 3),
        "delta": round(diff, 3),
        "pct": round(pct, 2) if pct is not None else None,
    }


def analyze_report(
    report: dict[str, Any],
    baseline: dict[str, Any] | None,
    out_dir: Path,
    baseline_dir: Path,
) -> dict[str, Any]:
    """Run baseline perf diff, findings diff, and perceptual image diff across all levels."""
    base_levels: dict[str, dict[str, Any]] = {}
    if isinstance(baseline, dict):
        for bl in baseline.get("levels") or []:
            if isinstance(bl, dict) and bl.get("level"):
                base_levels[_as_str(bl["level"])] = bl

    baseline_shots_dir = baseline_dir / "shots"
    baseline_ref_dir = out_dir / "baseline_ref"
    diffs_dir = out_dir / "diffs"

    analyzed_levels: list[dict[str, Any]] = []
    all_perf_regressions: list[dict[str, Any]] = []
    all_visual_changes: list[dict[str, Any]] = []

    total_shots = 0
    compared_shots = 0
    changed_shots = 0
    visual_fail_shots = 0
    new_findings_count = 0
    resolved_findings_count = 0
    engine_fail_findings = 0
    engine_warn_findings = 0
    perf_fail_count = 0
    perf_warn_count = 0

    for raw_lvl in report.get("levels") or []:
        if not isinstance(raw_lvl, dict):
            continue
        code = _as_str(raw_lvl.get("level"), "unknown")
        title = _as_str(raw_lvl.get("title"), code)
        world = _as_str(raw_lvl.get("world"), "")
        engine_status = _norm_status(raw_lvl.get("status"))
        sim = raw_lvl.get("sim") if isinstance(raw_lvl.get("sim"), dict) else None
        gpu = raw_lvl.get("gpu") if isinstance(raw_lvl.get("gpu"), dict) else None
        base_lvl = base_levels.get(code)
        base_gpu = base_lvl.get("gpu") if (isinstance(base_lvl, dict) and isinstance(base_lvl.get("gpu"), dict)) else None

        # 1. Findings + [NEW] / [ESCALATED] / [FIXED] comparison
        cur_findings = _collect_level_findings(raw_lvl)
        base_findings = _collect_level_findings(base_lvl) if base_lvl else []
        base_by_cm: dict[tuple[str, str], str] = {}
        sev_rank = {"info": 0, "pass": 0, "warn": 1, "fail": 2}
        for bf in base_findings:
            k = (bf["category"].lower(), bf["message"])
            prev = base_by_cm.get(k)
            if prev is None or sev_rank.get(bf["severity"], 0) > sev_rank.get(prev, 0):
                base_by_cm[k] = bf["severity"]

        cur_cm_keys: set[tuple[str, str]] = set()
        lvl_new_findings = 0
        for f in cur_findings:
            k = (f["category"].lower(), f["message"])
            cur_cm_keys.add(k)
            if f["severity"] == "fail":
                engine_fail_findings += 1
            elif f["severity"] == "warn":
                engine_warn_findings += 1

            if base_lvl is not None:
                prev_sev = base_by_cm.get(k)
                if prev_sev is None:
                    f["is_new"] = True
                    f["escalated"] = False
                    lvl_new_findings += 1
                    new_findings_count += 1
                elif sev_rank.get(f["severity"], 0) > sev_rank.get(prev_sev, 0):
                    f["is_new"] = True
                    f["escalated"] = True
                    f["prev_severity"] = prev_sev
                    lvl_new_findings += 1
                    new_findings_count += 1
                else:
                    f["is_new"] = False
                    f["escalated"] = False
            else:
                f["is_new"] = False
                f["escalated"] = False

        resolved_findings: list[dict[str, Any]] = []
        if base_lvl is not None:
            for bf in base_findings:
                k = (bf["category"].lower(), bf["message"])
                if k not in cur_cm_keys:
                    resolved_findings.append(bf)
                    resolved_findings_count += 1

        # 2. Baseline Performance & Poly Budget Diff
        perf_regressions: list[dict[str, Any]] = []
        deltas: dict[str, Any] = {}

        if gpu is not None:
            cur_tris = _as_int(gpu.get("triangles"))
            cur_p95 = _as_float(gpu.get("gpu_p95_ms"))
            cur_vram = _as_float(gpu.get("vram_mb"))
            if base_gpu is not None:
                base_tris = _as_int(base_gpu.get("triangles"))
                base_p95 = _as_float(base_gpu.get("gpu_p95_ms"))
                base_vram = _as_float(base_gpu.get("vram_mb"))

                deltas["triangles"] = _make_delta(float(cur_tris), float(base_tris))
                deltas["gpu_p95_ms"] = _make_delta(cur_p95, base_p95)
                deltas["vram_mb"] = _make_delta(cur_vram, base_vram)

                # Triangles budget
                tri_pct = _pct_delta(float(cur_tris), float(base_tris))
                if tri_pct is not None and tri_pct > TRIANGLES_WARN_PCT:
                    sev = "fail" if tri_pct > TRIANGLES_FAIL_PCT else "warn"
                    reg = {
                        "level": code,
                        "title": title,
                        "metric": "Triangles",
                        "unit": "tris",
                        "baseline": base_tris,
                        "current": cur_tris,
                        "delta": cur_tris - base_tris,
                        "pct": round(tri_pct, 1),
                        "severity": sev,
                        "message": f"Triangles +{cur_tris - base_tris:,} (+{tri_pct:.1f}% vs {base_tris:,})",
                    }
                    perf_regressions.append(reg)

                # GPU p95 frame time budget
                p95_delta = cur_p95 - base_p95
                p95_pct = _pct_delta(cur_p95, base_p95)
                if p95_pct is not None:
                    if p95_delta > GPU_P95_FAIL_MS and p95_pct > GPU_P95_FAIL_PCT:
                        sev = "fail"
                    elif p95_delta > GPU_P95_WARN_MS and p95_pct > GPU_P95_WARN_PCT:
                        sev = "warn"
                    else:
                        sev = ""
                    if sev:
                        perf_regressions.append(
                            {
                                "level": code,
                                "title": title,
                                "metric": "GPU p95",
                                "unit": "ms",
                                "baseline": round(base_p95, 2),
                                "current": round(cur_p95, 2),
                                "delta": round(p95_delta, 2),
                                "pct": round(p95_pct, 1),
                                "severity": sev,
                                "message": f"GPU p95 +{p95_delta:.2f} ms (+{p95_pct:.1f}% vs {base_p95:.2f} ms)",
                            }
                        )

                # VRAM budget
                vram_delta = cur_vram - base_vram
                vram_pct = _pct_delta(cur_vram, base_vram)
                if vram_pct is not None and vram_delta > VRAM_WARN_MB and vram_pct > VRAM_WARN_PCT:
                    perf_regressions.append(
                        {
                            "level": code,
                            "title": title,
                            "metric": "VRAM",
                            "unit": "MB",
                            "baseline": round(base_vram, 1),
                            "current": round(cur_vram, 1),
                            "delta": round(vram_delta, 1),
                            "pct": round(vram_pct, 1),
                            "severity": "warn",
                            "message": f"VRAM +{vram_delta:.1f} MB (+{vram_pct:.1f}% vs {base_vram:.1f} MB)",
                        }
                    )

        # Load time comparison (match gpu-to-gpu or sim-to-sim)
        cur_load, cur_load_src = _extract_load_ms(raw_lvl)
        if base_lvl is not None and cur_load is not None:
            base_load: float | None = None
            if cur_load_src == "gpu" and isinstance(base_gpu, dict) and base_gpu.get("load_ms") is not None:
                base_load = _as_float(base_gpu.get("load_ms"))
            elif cur_load_src == "sim" and isinstance(base_lvl.get("sim"), dict) and base_lvl["sim"].get("load_ms") is not None:
                base_load = _as_float(base_lvl["sim"].get("load_ms"))
            if base_load is not None:
                deltas["load_ms"] = _make_delta(cur_load, base_load)
                load_delta = cur_load - base_load
                load_pct = _pct_delta(cur_load, base_load)
                if load_pct is not None and load_delta > LOAD_WARN_MS and load_pct > LOAD_WARN_PCT:
                    perf_regressions.append(
                        {
                            "level": code,
                            "title": title,
                            "metric": "Load Time",
                            "unit": "ms",
                            "baseline": round(base_load, 1),
                            "current": round(cur_load, 1),
                            "delta": round(load_delta, 1),
                            "pct": round(load_pct, 1),
                            "severity": "warn",
                            "message": f"Load time +{load_delta:.0f} ms (+{load_pct:.1f}% vs {base_load:.0f} ms)",
                        }
                    )

        for reg in perf_regressions:
            all_perf_regressions.append(reg)
            if reg["severity"] == "fail":
                perf_fail_count += 1
            else:
                perf_warn_count += 1

        # 3. Screenshots & Perceptual Visual Diff
        analyzed_shots: list[dict[str, Any]] = []
        lvl_visual_changes = 0
        lvl_visual_fail = False
        raw_shots = gpu.get("shots") if (gpu and isinstance(gpu.get("shots"), list)) else []

        for shot in raw_shots:
            if not isinstance(shot, dict):
                continue
            total_shots += 1
            tag = _as_str(shot.get("tag"), "shot")
            label = _as_str(shot.get("label"), tag)
            mode = _as_str(shot.get("mode"), "modern")
            raw_path = _as_str(shot.get("path"))
            cur_file = resolve_shot_file(out_dir, raw_path)

            if cur_file is not None:
                try:
                    rel_cur = cur_file.relative_to(out_dir).as_posix()
                except ValueError:
                    rel_cur = raw_path or cur_file.name
                shot_filename = cur_file.name
            else:
                rel_cur = raw_path
                shot_filename = Path(raw_path).name if raw_path else f"{code}_{tag}_{mode}.png"

            diff_info: dict[str, Any] = {
                "compared": False,
                "visual_changed": False,
                "visual_severity": "pass",
            }
            rel_base: str | None = None
            rel_diff: str | None = None

            base_shot_file = find_baseline_shot(baseline_shots_dir, shot_filename)
            if cur_file is not None and base_shot_file is not None:
                compared_shots += 1
                diff_out = diffs_dir / f"{Path(shot_filename).stem}.png"
                try:
                    diff_info = compute_image_diff(base_shot_file, cur_file, diff_out)
                except Exception as exc:  # noqa: BLE001
                    diff_info = {
                        "compared": False,
                        "error": str(exc),
                        "visual_changed": False,
                        "visual_severity": "pass",
                    }

                # Copy baseline reference into <out>/baseline_ref/ so HTML report is 100% self-contained
                # and remains valid even after `--update-baseline` overwrites `<baseline>/shots/`.
                try:
                    baseline_ref_dir.mkdir(parents=True, exist_ok=True)
                    ref_dst = baseline_ref_dir / base_shot_file.name
                    shutil.copy2(base_shot_file, ref_dst)
                    rel_base = f"baseline_ref/{base_shot_file.name}"
                except OSError:
                    rel_base = os.path.relpath(base_shot_file, out_dir).replace("\\", "/")

                if diff_info.get("heatmap_written"):
                    rel_diff = f"diffs/{diff_out.name}"

                if diff_info.get("visual_changed"):
                    changed_shots += 1
                    lvl_visual_changes += 1
                    if diff_info.get("visual_severity") == "fail":
                        visual_fail_shots += 1
                        lvl_visual_fail = True

            health_raw = shot.get("health") if isinstance(shot.get("health"), dict) else {}
            health = {
                "mean_luma": round(_as_float(health_raw.get("mean_luma")), 3),
                "median_luma": round(_as_float(health_raw.get("median_luma")), 3),
                "p05_luma": round(_as_float(health_raw.get("p05_luma")), 3),
                "p95_luma": round(_as_float(health_raw.get("p95_luma")), 3),
                "pure_black_pct": round(_as_float(health_raw.get("pure_black_pct")), 2),
                "largest_black_patch_pct": round(_as_float(health_raw.get("largest_black_patch_pct")), 2),
                "overexposed_pct": round(_as_float(health_raw.get("overexposed_pct")), 2),
                "luma_stddev": round(_as_float(health_raw.get("luma_stddev")), 3),
            } if health_raw else None

            cam_raw = shot.get("camera")
            cam = [round(_as_float(c), 2) for c in cam_raw] if isinstance(cam_raw, list) else None

            shot_entry = {
                "level": code,
                "title": title,
                "tag": tag,
                "label": label,
                "mode": mode,
                "path": rel_cur,
                "exists": cur_file is not None,
                "baseline_path": rel_base,
                "diff_path": rel_diff,
                "camera": cam,
                "health": health,
                "diff": diff_info,
            }
            analyzed_shots.append(shot_entry)
            if diff_info.get("visual_changed"):
                all_visual_changes.append(shot_entry)

        # Effective status combines engine status, findings, perf regressions, and visual diff
        finding_status = "pass"
        for f in cur_findings:
            finding_status = _max_status(finding_status, f["severity"])
        perf_status = "pass"
        for r in perf_regressions:
            perf_status = _max_status(perf_status, r["severity"])
        vis_status = "fail" if lvl_visual_fail else ("warn" if lvl_visual_changes > 0 else "pass")
        effective_status = _max_status(engine_status, finding_status, perf_status, vis_status)

        gpu_clean: dict[str, Any] | None = None
        if gpu is not None:
            gpu_clean = {
                "load_ms": round(_as_float(gpu.get("load_ms")), 1),
                "upload_ms": round(_as_float(gpu.get("upload_ms")), 1),
                "triangles": _as_int(gpu.get("triangles")),
                "draws": _as_int(gpu.get("draws")),
                "characters": _as_int(gpu.get("characters")),
                "vram_mb": round(_as_float(gpu.get("vram_mb")), 1),
                "cpu_update_ms": round(_as_float(gpu.get("cpu_update_ms")), 2),
                "cpu_encode_ms": round(_as_float(gpu.get("cpu_encode_ms")), 2),
                "gpu_mean_ms": round(_as_float(gpu.get("gpu_mean_ms")), 2),
                "gpu_p50_ms": round(_as_float(gpu.get("gpu_p50_ms")), 2),
                "gpu_p95_ms": round(_as_float(gpu.get("gpu_p95_ms")), 2),
                "uncapped_fps": round(_as_float(gpu.get("uncapped_fps")), 1),
                "gpu_stages_us": _normalize_stages(gpu),
            }

        sim_clean: dict[str, Any] | None = None
        if sim is not None:
            sim_clean = {
                "load_ms": round(_as_float(sim.get("load_ms")), 1),
                "step_ms_total": round(_as_float(sim.get("step_ms_total")), 2),
                "pure_sim_us": round(_as_float(sim.get("pure_sim_us")), 2),
                "ticks": _as_int(sim.get("ticks")),
                "actors_total": _as_int(sim.get("actors_total")),
                "actors_active": _as_int(sim.get("actors_active")),
                "main_actor_name": _as_str(sim.get("main_actor_name"), "—"),
                "spawn_pos": [round(_as_float(v), 2) for v in (sim.get("spawn_pos") or [])],
                "final_pos": [round(_as_float(v), 2) for v in (sim.get("final_pos") or [])],
                "fell_into_void": bool(sim.get("fell_into_void", False)),
                "nan_actors": _as_int(sim.get("nan_actors")),
                "stretched_actors": _as_int(sim.get("stretched_actors")),
                "expected_cages": _as_int(sim.get("expected_cages")),
                "found_cages": _as_int(sim.get("found_cages")),
                "expected_matuvus": _as_int(sim.get("expected_matuvus")),
                "found_matuvus": _as_int(sim.get("found_matuvus")),
                "expected_tribelles": _as_int(sim.get("expected_tribelles")),
                "found_tribelles": _as_int(sim.get("found_tribelles")),
                "expected_secrets": _as_int(sim.get("expected_secrets")),
                "found_secrets": _as_int(sim.get("found_secrets")),
                "climb_surfaces": _as_int(sim.get("climb_surfaces")),
                "degenerate_climb_surfaces": _as_int(sim.get("degenerate_climb_surfaces")),
                "sound_commands_total": _as_int(sim.get("sound_commands_total")),
                "sound_spam_events": list(sim.get("sound_spam_events") or []),
                "missing_sound_banks": list(sim.get("missing_sound_banks") or []),
                "unresolved_sound_events": _as_int(sim.get("unresolved_sound_events")),
                "changemap_triggered": sim.get("changemap_triggered"),
                "pois": list(sim.get("pois") or []),
            }

        analyzed_levels.append(
            {
                "level": code,
                "title": title,
                "world": world,
                "engine_status": engine_status,
                "effective_status": effective_status,
                "perf_status": perf_status,
                "visual_status": vis_status,
                "sim": sim_clean,
                "gpu": gpu_clean,
                "load_ms": round(cur_load, 1) if cur_load is not None else None,
                "deltas": deltas,
                "findings": cur_findings,
                "resolved_findings": resolved_findings,
                "new_findings_count": lvl_new_findings,
                "perf_regressions": perf_regressions,
                "shots": analyzed_shots,
                "visual_changes_count": lvl_visual_changes,
            }
        )

    # Replays
    analyzed_replays: list[dict[str, Any]] = []
    replays_passed = 0
    replays_failed = 0
    for rp in report.get("replays") or []:
        if not isinstance(rp, dict):
            continue
        passed = bool(rp.get("passed", False))
        if passed:
            replays_passed += 1
        else:
            replays_failed += 1
        analyzed_replays.append(
            {
                "clip_path": _as_str(rp.get("clip_path"), "unknown.r3rec"),
                "level": _as_str(rp.get("level"), "unknown"),
                "passed": passed,
                "frames_run": _as_int(rp.get("frames_run")),
                "elapsed_ms": round(_as_float(rp.get("elapsed_ms")), 2),
                "assertions_passed": _as_int(rp.get("assertions_passed")),
                "assertions_failed": _as_int(rp.get("assertions_failed")),
                "failures": [str(x) for x in (rp.get("failures") or [])],
                "notes": [str(x) for x in (rp.get("notes") or [])],
            }
        )

    # Sort visual changes worst-first (FAIL first, then highest RMSE)
    all_visual_changes.sort(
        key=lambda s: (
            0 if s["diff"].get("visual_severity") == "fail" else 1,
            -_as_float(s["diff"].get("rmse_pct")),
            -_as_float(s["diff"].get("p99_diff")),
        )
    )
    all_perf_regressions.sort(
        key=lambda r: (0 if r["severity"] == "fail" else 1, -_as_float(r.get("pct")))
    )

    eff_passed = sum(1 for l in analyzed_levels if l["effective_status"] == "pass")
    eff_warned = sum(1 for l in analyzed_levels if l["effective_status"] == "warn")
    eff_failed = sum(1 for l in analyzed_levels if l["effective_status"] == "fail")

    raw_summary = report.get("summary") if isinstance(report.get("summary"), dict) else {}
    res_raw = report.get("resolution")
    if isinstance(res_raw, list) and len(res_raw) == 2:
        resolution = [_as_int(res_raw[0]), _as_int(res_raw[1])]
    else:
        resolution = [0, 0]

    has_hard_fail = (
        eff_failed > 0
        or engine_fail_findings > 0
        or perf_fail_count > 0
        or visual_fail_shots > 0
        or replays_failed > 0
    )
    has_warn = (
        eff_warned > 0
        or engine_warn_findings > 0
        or perf_warn_count > 0
        or changed_shots > 0
    )

    return {
        "meta": {
            "format": _as_int(report.get("format"), 1),
            "version": _as_str(report.get("version"), "unknown"),
            "generated_unix": _as_int(report.get("generated_unix"), int(time.time())),
            "generated_iso": _fmt_unix(report.get("generated_unix", int(time.time()))),
            "gpu_name": _as_str(report.get("gpu_name"), "N/A (Sim-Only)"),
            "gpu_backend": _as_str(report.get("gpu_backend"), "N/A"),
            "resolution": resolution,
            "elapsed_secs": round(_as_float(raw_summary.get("elapsed_secs")), 2),
            "has_baseline": baseline is not None,
            "baseline_version": _as_str(baseline.get("version"), "") if isinstance(baseline, dict) else "",
            "baseline_generated_iso": _fmt_unix(baseline.get("generated_unix")) if isinstance(baseline, dict) else "",
            "diff_engine": "numpy+pillow" if (HAS_PIL and HAS_NUMPY) else ("pillow" if HAS_PIL else "disabled"),
        },
        "summary": {
            "total_levels": len(analyzed_levels),
            "passed": eff_passed,
            "warned": eff_warned,
            "failed": eff_failed,
            "engine_findings_fail": engine_fail_findings,
            "engine_findings_warn": engine_warn_findings,
            "new_findings": new_findings_count,
            "resolved_findings": resolved_findings_count,
            "perf_regressions_fail": perf_fail_count,
            "perf_regressions_warn": perf_warn_count,
            "shots_total": total_shots,
            "shots_compared": compared_shots,
            "shots_changed": changed_shots,
            "shots_visual_fail": visual_fail_shots,
            "replays_total": len(analyzed_replays),
            "replays_passed": replays_passed,
            "replays_failed": replays_failed,
            "has_hard_fail": has_hard_fail,
            "has_warn": has_warn,
        },
        "thresholds": {
            "triangles_warn_pct": TRIANGLES_WARN_PCT,
            "triangles_fail_pct": TRIANGLES_FAIL_PCT,
            "gpu_p95_warn_ms": GPU_P95_WARN_MS,
            "gpu_p95_warn_pct": GPU_P95_WARN_PCT,
            "gpu_p95_fail_ms": GPU_P95_FAIL_MS,
            "gpu_p95_fail_pct": GPU_P95_FAIL_PCT,
            "load_warn_ms": LOAD_WARN_MS,
            "load_warn_pct": LOAD_WARN_PCT,
            "vram_warn_mb": VRAM_WARN_MB,
            "vram_warn_pct": VRAM_WARN_PCT,
            "visual_warn_rmse_pct": VISUAL_WARN_RMSE_PCT,
            "visual_warn_ssim": VISUAL_WARN_SSIM,
            "visual_warn_p99_diff": VISUAL_WARN_P99_DIFF,
            "visual_fail_rmse_pct": VISUAL_FAIL_RMSE_PCT,
            "visual_fail_ssim": VISUAL_FAIL_SSIM,
        },
        "triage": {
            "perf_regressions": all_perf_regressions,
            "visual_changes": all_visual_changes,
            "failed_replays": [r for r in analyzed_replays if not r["passed"]],
            "flagged_levels": [
                l for l in analyzed_levels if l["effective_status"] in ("fail", "warn")
            ],
        },
        "levels": analyzed_levels,
        "replays": analyzed_replays,
    }


# ---------------------------------------------------------------------------
# Baseline Update
# ---------------------------------------------------------------------------

def update_baseline(
    report_path: Path,
    report: dict[str, Any],
    out_dir: Path,
    baseline_dir: Path,
    baseline_format: str = "png",
) -> tuple[Path, int]:
    """Save current `qc_report.json` as `<baseline>/baseline.json` and store compressed shots."""
    baseline_dir.mkdir(parents=True, exist_ok=True)
    shots_dst = baseline_dir / "shots"
    shots_dst.mkdir(parents=True, exist_ok=True)

    baseline_json = baseline_dir / "baseline.json"
    shutil.copy2(report_path, baseline_json)

    copied = 0
    seen_files: set[Path] = set()

    # Collect screenshots referenced in qc_report.json
    for lvl in report.get("levels") or []:
        if not isinstance(lvl, dict):
            continue
        gpu = lvl.get("gpu")
        if not isinstance(gpu, dict):
            continue
        for shot in gpu.get("shots") or []:
            if not isinstance(shot, dict):
                continue
            src = resolve_shot_file(out_dir, _as_str(shot.get("path")))
            if src is not None and src.is_file():
                seen_files.add(src.resolve())

    # Also include any stray PNGs in <out>/shots/
    out_shots = out_dir / "shots"
    if out_shots.is_dir():
        for p in out_shots.iterdir():
            if p.is_file() and p.suffix.lower() in (".png", ".jpg", ".jpeg", ".webp"):
                seen_files.add(p.resolve())

    for src in sorted(seen_files):
        if HAS_PIL:
            with Image.open(src) as img:
                if baseline_format == "jpg":
                    dst = shots_dst / f"{src.stem}.jpg"
                    img.convert("RGB").save(dst, format="JPEG", quality=92, optimize=True, subsampling=0)
                    # Remove stale PNG with same stem if format changed
                    stale_png = shots_dst / f"{src.stem}.png"
                    if stale_png.is_file() and stale_png != dst:
                        stale_png.unlink()
                else:
                    dst = shots_dst / f"{src.stem}.png"
                    img.convert("RGB").save(dst, format="PNG", optimize=True, compress_level=9)
                    stale_jpg = shots_dst / f"{src.stem}.jpg"
                    if stale_jpg.is_file() and stale_jpg != dst:
                        stale_jpg.unlink()
        else:
            dst = shots_dst / src.name
            shutil.copy2(src, dst)
        copied += 1

    return baseline_json, copied


# ---------------------------------------------------------------------------
# Markdown Summary Generator
# ---------------------------------------------------------------------------

def _md_esc(s: str) -> str:
    return s.replace("|", "\\|").replace("\n", " ").strip()


def render_markdown_summary(data: dict[str, Any]) -> str:
    meta = data["meta"]
    sm = data["summary"]
    triage = data["triage"]
    levels = data["levels"]
    replays = data["replays"]

    res_str = f"{meta['resolution'][0]}×{meta['resolution'][1]}" if meta["resolution"][0] else "N/A"
    verdict = "FAIL" if sm["has_hard_fail"] else ("WARN" if sm["has_warn"] else "PASS")
    verdict_icon = {"PASS": "✅", "WARN": "⚠️", "FAIL": "❌"}[verdict]

    lines: list[str] = [
        f"# Remaster Havoc QC Summary — {verdict_icon} {verdict}",
        "",
        f"- **Version:** `v{meta['version']}` | **Generated:** `{meta['generated_iso']}` | **Elapsed:** `{meta['elapsed_secs']:.1f}s`",
        f"- **GPU:** `{meta['gpu_name']}` ({meta['gpu_backend']}) | **Resolution:** `{res_str}` | **Image Diff:** `{meta['diff_engine']}`",
    ]
    if meta["has_baseline"]:
        lines.append(
            f"- **Baseline:** `v{meta['baseline_version']}` (`{meta['baseline_generated_iso']}`)"
        )
    else:
        lines.append("- **Baseline:** _None (run with `--update-baseline` to establish one)_")

    lines.extend(
        [
            "",
            "## Overview",
            "",
            "| Metric | Value |",
            "| :--- | :--- |",
            f"| Levels | **{sm['total_levels']}** (`{sm['passed']}` pass · `{sm['warned']}` warn · `{sm['failed']}` fail) |",
            f"| Engine Findings | `{sm['engine_findings_fail']}` fail · `{sm['engine_findings_warn']}` warn (`+{sm['new_findings']}` new · `-{sm['resolved_findings']}` fixed) |",
            f"| Perf Regressions | `{sm['perf_regressions_fail']}` fail · `{sm['perf_regressions_warn']}` warn |",
            f"| Visual Diffs | `{sm['shots_changed']}` changed / `{sm['shots_compared']}` compared (`{sm['shots_visual_fail']}` severe · `{sm['shots_total']}` captured) |",
            f"| Gameplay Replays | `{sm['replays_passed']}` / `{sm['replays_total']}` passed (`{sm['replays_failed']}` failed) |",
            "",
        ]
    )

    # Triage section
    has_triage = bool(
        triage["flagged_levels"]
        or triage["perf_regressions"]
        or triage["visual_changes"]
        or triage["failed_replays"]
    )
    lines.append("## Needs Your Eyes First")
    lines.append("")
    if not has_triage:
        lines.append("✅ **All clear** — zero level failures, zero performance regressions, zero visual changes, and zero replay failures.")
        lines.append("")
    else:
        if triage["perf_regressions"]:
            lines.extend(
                [
                    "### Performance & Poly Budget Regressions",
                    "",
                    "| Sev | Level | Metric | Baseline | Current | Delta |",
                    "| :---: | :--- | :--- | ---: | ---: | ---: |",
                ]
            )
            for r in triage["perf_regressions"]:
                icon = "❌ FAIL" if r["severity"] == "fail" else "⚠️ WARN"
                sign = "+" if r["delta"] >= 0 else ""
                lines.append(
                    f"| {icon} | `{r['level']}` ({_md_esc(r['title'])}) | {r['metric']} | "
                    f"{r['baseline']} {r['unit']} | {r['current']} {r['unit']} | "
                    f"{sign}{r['delta']} {r['unit']} ({sign}{r['pct']:.1f}%) |"
                )
            lines.append("")

        if triage["visual_changes"]:
            lines.extend(
                [
                    "### Visually Changed Screenshots",
                    "",
                    "| Sev | Level | Shot | Mode | RMSE % | MAE % | SSIM | p99 Local | Diff Heatmap |",
                    "| :---: | :--- | :--- | :---: | ---: | ---: | ---: | ---: | :--- |",
                ]
            )
            for s in triage["visual_changes"]:
                d = s["diff"]
                icon = "❌ FAIL" if d.get("visual_severity") == "fail" else "🟣 CHANGED"
                lines.append(
                    f"| {icon} | `{s['level']}` | {_md_esc(s['label'])} (`{s['tag']}`) | `{s['mode']}` | "
                    f"{d.get('rmse_pct', 0):.2f}% | {d.get('mae_pct', 0):.2f}% | "
                    f"{d.get('ssim', 1):.4f} | {d.get('p99_diff', 0):.1f} | `{s.get('diff_path') or '—'}` |"
                )
            lines.append("")

        if triage["failed_replays"]:
            lines.extend(
                [
                    "### Failed Gameplay Replays",
                    "",
                    "| Clip | Level | Frames | Assertions | Failures |",
                    "| :--- | :--- | ---: | :---: | :--- |",
                ]
            )
            for rp in triage["failed_replays"]:
                fail_txt = "; ".join(_md_esc(x) for x in rp["failures"]) or "Assertion failed"
                lines.append(
                    f"| `{rp['clip_path']}` | `{rp['level']}` | {rp['frames_run']} | "
                    f"{rp['assertions_passed']} pass / {rp['assertions_failed']} fail | {fail_txt} |"
                )
            lines.append("")

        flagged_with_findings = [l for l in triage["flagged_levels"] if l["findings"]]
        if flagged_with_findings:
            lines.append("### Engine Findings (Warn / Fail)")
            lines.append("")
            for l in flagged_with_findings:
                lines.append(f"- **`{l['level']}` — {_md_esc(l['title'])}** (`{l['effective_status'].upper()}`)")
                for f in l["findings"]:
                    tag = ""
                    if f.get("escalated"):
                        tag = " `[NEW/ESCALATED]`"
                    elif f.get("is_new"):
                        tag = " `[NEW]`"
                    pos_s = f" @ `{f['pos']}`" if f.get("pos") else ""
                    lines.append(
                        f"  - `{f['severity'].upper()}` `{f['category']}`{tag}: {_md_esc(f['message'])}{pos_s}"
                    )
            lines.append("")

    # Top-5 Heaviest Levels
    gpu_levels = [l for l in levels if l.get("gpu")]
    if gpu_levels:
        top_p95 = sorted(gpu_levels, key=lambda l: -l["gpu"]["gpu_p95_ms"])[:5]
        top_tri = sorted(gpu_levels, key=lambda l: -l["gpu"]["triangles"])[:5]
        lines.extend(
            [
                "## Heaviest Levels",
                "",
                "### Top 5 by GPU p95 Frame Time",
                "",
                "| Level | Title | GPU p95 | GPU Mean | Uncapped FPS | Triangles | Draws | VRAM |",
                "| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |",
            ]
        )
        for l in top_p95:
            g = l["gpu"]
            lines.append(
                f"| `{l['level']}` | {_md_esc(l['title'])} | {g['gpu_p95_ms']:.2f} ms | "
                f"{g['gpu_mean_ms']:.2f} ms | {g['uncapped_fps']:.0f} | {g['triangles']:,} | "
                f"{g['draws']} | {g['vram_mb']:.1f} MB |"
            )
        lines.extend(
            [
                "",
                "### Top 5 by Triangle Count",
                "",
                "| Level | Title | Triangles | Draws | GPU p95 | VRAM |",
                "| :--- | :--- | ---: | ---: | ---: | ---: |",
            ]
        )
        for l in top_tri:
            g = l["gpu"]
            lines.append(
                f"| `{l['level']}` | {_md_esc(l['title'])} | {g['triangles']:,} | "
                f"{g['draws']} | {g['gpu_p95_ms']:.2f} ms | {g['vram_mb']:.1f} MB |"
            )
        lines.append("")
    else:
        sim_levels = [l for l in levels if l.get("sim")]
        if sim_levels:
            top_sim = sorted(sim_levels, key=lambda l: -l["sim"]["pure_sim_us"])[:5]
            lines.extend(
                [
                    "## Heaviest Levels (Sim-Only)",
                    "",
                    "| Level | Title | Pure Sim µs/tick | Step Total | Actors (Active/Total) | Load |",
                    "| :--- | :--- | ---: | ---: | ---: | ---: |",
                ]
            )
            for l in top_sim:
                s = l["sim"]
                lines.append(
                    f"| `{l['level']}` | {_md_esc(l['title'])} | {s['pure_sim_us']:.1f} µs | "
                    f"{s['step_ms_total']:.1f} ms | {s['actors_active']} / {s['actors_total']} | "
                    f"{s['load_ms']:.0f} ms |"
                )
            lines.append("")

    # Replays summary table if any ran
    if replays:
        lines.extend(
            [
                "## Gameplay Replays",
                "",
                "| Status | Clip | Level | Frames | Time | Assertions |",
                "| :---: | :--- | :--- | ---: | ---: | :---: |",
            ]
        )
        for rp in replays:
            st = "✅ PASS" if rp["passed"] else "❌ FAIL"
            lines.append(
                f"| {st} | `{rp['clip_path']}` | `{rp['level']}` | {rp['frames_run']} | "
                f"{rp['elapsed_ms']:.1f} ms | {rp['assertions_passed']} / {rp['assertions_passed'] + rp['assertions_failed']} |"
            )
        lines.append("")

    # All-levels matrix
    if levels:
        lines.extend(
            [
                "## All Levels Matrix",
                "",
                "| Status | Level | Title | GPU p95 | FPS | Triangles | VRAM | Load | Sim µs | Findings | Vis Diff |",
                "| :---: | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | :---: | :---: |",
            ]
        )
        for l in levels:
            st = {"pass": "✅", "warn": "⚠️", "fail": "❌"}.get(l["effective_status"], "•")
            g = l.get("gpu")
            s = l.get("sim")
            p95_s = f"{g['gpu_p95_ms']:.2f} ms" if g else "—"
            fps_s = f"{g['uncapped_fps']:.0f}" if g else "—"
            tri_s = f"{g['triangles']:,}" if g else "—"
            vram_s = f"{g['vram_mb']:.0f} MB" if g else "—"
            load_s = f"{l['load_ms']:.0f} ms" if l.get("load_ms") is not None else "—"
            sim_s = f"{s['pure_sim_us']:.1f} µs" if s else "—"
            fc = sum(1 for f in l["findings"] if f["severity"] == "fail")
            wc = sum(1 for f in l["findings"] if f["severity"] == "warn")
            find_s = f"{fc}F / {wc}W" if (fc or wc) else "0"
            vis_s = f"{l['visual_changes_count']} chg" if l["visual_changes_count"] else "ok"
            lines.append(
                f"| {st} | `{l['level']}` | {_md_esc(l['title'])} | {p95_s} | {fps_s} | {tri_s} | "
                f"{vram_s} | {load_s} | {sim_s} | {find_s} | {vis_s} |"
            )
        lines.append("")

    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Self-Contained Offline HTML Dashboard Generator
# ---------------------------------------------------------------------------

def render_html_dashboard(data: dict[str, Any]) -> str:
    """Render a zero-dependency, offline-capable dark triage HTML dashboard."""
    meta = data["meta"]
    title_str = f"Remaster Havoc QC — v{html.escape(meta['version'])}"
    # Escape `</` inside JSON script tag so arbitrary strings cannot close `<script>`
    json_payload = json.dumps(data, ensure_ascii=False).replace("</", "<\\/")
    stage_colors_json = json.dumps(STAGE_COLORS)

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title_str}</title>
<style>
:root {{
  --bg: #0b0f17;
  --bg-elev: #111827;
  --card: #151e2e;
  --card-2: #1b263b;
  --border: #27344f;
  --border-hi: #384c72;
  --text: #e6edf7;
  --muted: #8fa3bf;
  --dim: #647894;
  --pass: #22c55e;
  --pass-bg: rgba(34, 197, 94, 0.14);
  --warn: #f59e0b;
  --warn-bg: rgba(245, 158, 11, 0.15);
  --fail: #ef4444;
  --fail-bg: rgba(239, 68, 68, 0.16);
  --vis: #e879f9;
  --vis-bg: rgba(232, 121, 249, 0.15);
  --accent: #38bdf8;
  --accent-bg: rgba(56, 189, 248, 0.14);
  --mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace;
  --sans: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Inter, Helvetica, Arial, sans-serif;
  --radius: 10px;
}}
* {{ box-sizing: border-box; }}
html, body {{
  margin: 0; padding: 0;
  background: var(--bg); color: var(--text);
  font-family: var(--sans); font-size: 14px; line-height: 1.5;
  -webkit-font-smoothing: antialiased;
}}
a {{ color: var(--accent); text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
code, .mono {{ font-family: var(--mono); font-size: 0.9em; }}

.wrap {{ max-width: 1520px; margin: 0 auto; padding: 20px 24px 64px; }}

/* Header */
.header {{
  display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-start;
  gap: 16px; padding-bottom: 18px; border-bottom: 1px solid var(--border); margin-bottom: 20px;
}}
.brand h1 {{
  margin: 0 0 6px; font-size: 22px; font-weight: 700; letter-spacing: -0.02em;
  display: flex; align-items: center; gap: 10px; flex-wrap: wrap;
}}
.meta-row {{
  display: flex; flex-wrap: wrap; gap: 8px 16px; color: var(--muted); font-size: 12.5px;
}}
.meta-row span {{ display: inline-flex; align-items: center; gap: 5px; }}
.meta-row b {{ color: var(--text); font-weight: 600; }}
.verdict-pill {{
  display: inline-flex; align-items: center; gap: 6px;
  padding: 4px 12px; border-radius: 999px; font-size: 12px; font-weight: 700;
  letter-spacing: 0.05em; text-transform: uppercase;
}}
.verdict-pass {{ background: var(--pass-bg); color: var(--pass); border: 1px solid rgba(34,197,94,0.35); }}
.verdict-warn {{ background: var(--warn-bg); color: var(--warn); border: 1px solid rgba(245,158,11,0.35); }}
.verdict-fail {{ background: var(--fail-bg); color: var(--fail); border: 1px solid rgba(239,68,68,0.4); }}

/* KPI Grid */
.kpi-grid {{
  display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 12px; margin-bottom: 24px;
}}
.kpi {{
  background: var(--card); border: 1px solid var(--border); border-radius: var(--radius);
  padding: 14px 16px; display: flex; flex-direction: column; gap: 6px;
}}
.kpi-label {{ color: var(--muted); font-size: 11.5px; text-transform: uppercase; letter-spacing: 0.06em; font-weight: 600; }}
.kpi-val {{ font-size: 26px; font-weight: 700; letter-spacing: -0.02em; font-family: var(--mono); }}
.kpi-sub {{ display: flex; flex-wrap: wrap; gap: 6px; font-size: 12px; color: var(--muted); }}

/* Badges & Pills */
.pill {{
  display: inline-flex; align-items: center; gap: 4px;
  padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 600;
  line-height: 1.4; white-space: nowrap;
}}
.p-pass {{ background: var(--pass-bg); color: var(--pass); }}
.p-warn {{ background: var(--warn-bg); color: var(--warn); }}
.p-fail {{ background: var(--fail-bg); color: var(--fail); }}
.p-vis  {{ background: var(--vis-bg); color: var(--vis); }}
.p-info {{ background: var(--accent-bg); color: var(--accent); }}
.p-dim  {{ background: rgba(143,163,191,0.12); color: var(--muted); }}
.p-new  {{ background: #7f1d1d; color: #fecaca; border: 1px solid #ef4444; }}
.p-fix  {{ background: #14532d; color: #bbf7d0; border: 1px solid #22c55e; }}

/* Sections */
.section {{
  background: var(--card); border: 1px solid var(--border); border-radius: var(--radius);
  padding: 18px 20px; margin-bottom: 22px;
}}
.section-head {{
  display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
  gap: 10px; margin-bottom: 14px;
}}
.section-head h2 {{ margin: 0; font-size: 16px; font-weight: 700; display: flex; align-items: center; gap: 8px; }}
.section-sub {{ color: var(--muted); font-size: 12.5px; }}
.all-clear {{
  background: linear-gradient(135deg, rgba(34,197,94,0.12), rgba(56,189,248,0.08));
  border: 1px solid rgba(34,197,94,0.35); border-radius: 8px;
  padding: 16px 18px; color: #bbf7d0; font-weight: 500;
  display: flex; align-items: center; gap: 10px;
}}

/* Triage Sub-blocks */
.triage-block {{ margin-top: 16px; }}
.triage-block:first-of-type {{ margin-top: 0; }}
.triage-block h3 {{
  margin: 0 0 10px; font-size: 13.5px; text-transform: uppercase; letter-spacing: 0.05em;
  color: var(--muted); display: flex; align-items: center; gap: 8px;
}}

/* Visual 3-Column Diff Cards */
.vis-card {{
  background: var(--bg-elev); border: 1px solid var(--border); border-radius: 8px;
  padding: 14px; margin-bottom: 14px;
}}
.vis-card.vis-fail {{ border-color: rgba(239,68,68,0.55); }}
.vis-head {{
  display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
  gap: 8px; margin-bottom: 10px;
}}
.vis-title {{ font-weight: 600; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }}
.vis-metrics {{ display: flex; flex-wrap: wrap; gap: 6px; font-family: var(--mono); font-size: 11.5px; }}
.vis-grid {{
  display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px;
}}
@media (max-width: 900px) {{ .vis-grid {{ grid-template-columns: 1fr; }} }}
.vis-slot {{
  background: #070a10; border: 1px solid var(--border); border-radius: 6px;
  overflow: hidden; cursor: zoom-in; transition: border-color 0.15s;
}}
.vis-slot:hover {{ border-color: var(--accent); }}
.vis-slot .cap {{
  display: flex; justify-content: space-between; padding: 5px 9px;
  background: #101725; font-size: 11.5px; color: var(--muted); font-weight: 600;
}}
.vis-slot img {{
  display: block; width: 100%; height: auto; aspect-ratio: 16 / 9; object-fit: contain; background: #000;
}}

/* Top-10 Charts */
.charts-grid {{
  display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; margin-bottom: 22px;
}}
@media (max-width: 960px) {{ .charts-grid {{ grid-template-columns: 1fr; }} }}
.chart-card {{
  background: var(--card); border: 1px solid var(--border); border-radius: var(--radius);
  padding: 16px 18px;
}}
.chart-card h2 {{ margin: 0 0 12px; font-size: 15px; font-weight: 700; display: flex; justify-content: space-between; align-items: center; }}
.bar-list {{ display: flex; flex-direction: column; gap: 7px; }}
.bar-row {{
  display: grid; grid-template-columns: 118px 1fr 112px; align-items: center; gap: 10px;
  cursor: pointer; padding: 2px 4px; border-radius: 5px;
}}
.bar-row:hover {{ background: rgba(56,189,248,0.08); }}
.bar-lbl {{ font-family: var(--mono); font-size: 12px; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.bar-track {{
  height: 16px; background: #0b111d; border: 1px solid var(--border); border-radius: 4px;
  overflow: hidden; position: relative;
}}
.bar-ref-line {{
  position: absolute; top: 0; bottom: 0; width: 1px; background: rgba(239,68,68,0.55);
  pointer-events: none;
}}
.bar-fill {{ height: 100%; border-radius: 3px; transition: width 0.25s; }}
.bar-val {{ font-family: var(--mono); font-size: 12px; text-align: right; color: var(--text); white-space: nowrap; }}

/* Tables */
.controls {{
  display: flex; flex-wrap: wrap; gap: 10px; align-items: center; justify-content: space-between;
  margin-bottom: 12px;
}}
.search-input {{
  background: var(--bg-elev); color: var(--text); border: 1px solid var(--border);
  border-radius: 7px; padding: 7px 12px; min-width: 240px; font-size: 13px; outline: none;
}}
.search-input:focus {{ border-color: var(--accent); }}
.filter-bar {{ display: flex; flex-wrap: wrap; gap: 6px; }}
.fbtn {{
  background: var(--bg-elev); color: var(--muted); border: 1px solid var(--border);
  border-radius: 999px; padding: 5px 11px; font-size: 12px; font-weight: 600;
  cursor: pointer; transition: all 0.12s;
}}
.fbtn:hover {{ border-color: var(--border-hi); color: var(--text); }}
.fbtn.active {{ background: var(--accent-bg); color: var(--accent); border-color: rgba(56,189,248,0.5); }}

.tbl-wrap {{ overflow-x: auto; }}
table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
th, td {{ padding: 9px 10px; text-align: left; border-bottom: 1px solid var(--border); }}
th {{
  color: var(--muted); font-size: 11.5px; text-transform: uppercase; letter-spacing: 0.05em;
  font-weight: 600; user-select: none; white-space: nowrap; background: var(--bg-elev);
}}
th.sortable {{ cursor: pointer; }}
th.sortable:hover {{ color: var(--text); }}
th .sort-ind {{ margin-left: 4px; opacity: 0.65; }}
td.num, th.num {{ text-align: right; font-family: var(--mono); white-space: nowrap; }}
tr.lvl-row {{ cursor: pointer; transition: background 0.1s; }}
tr.lvl-row:hover {{ background: rgba(56, 189, 248, 0.06); }}
tr.lvl-row.expanded {{ background: rgba(56, 189, 248, 0.09); }}
.lvl-code {{ font-family: var(--mono); font-weight: 700; color: var(--text); }}
.lvl-sub {{ font-size: 11.5px; color: var(--muted); }}
.delta-pos-bad {{ color: #fca5a5; font-size: 11px; display: block; }}
.delta-pos-warn {{ color: #fcd34d; font-size: 11px; display: block; }}
.delta-neg-good {{ color: #86efac; font-size: 11px; display: block; }}
.delta-flat {{ color: var(--dim); font-size: 11px; display: block; }}

/* Expanded Row Detail Panel */
tr.detail-row > td {{ padding: 0; background: #0e1421; border-bottom: 2px solid var(--border-hi); }}
.detail-box {{ padding: 16px 18px; display: flex; flex-direction: column; gap: 16px; }}
.detail-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 14px; }}
.sub-card {{
  background: var(--card); border: 1px solid var(--border); border-radius: 8px; padding: 13px 15px;
}}
.sub-card h4 {{
  margin: 0 0 10px; font-size: 12.5px; text-transform: uppercase; letter-spacing: 0.05em;
  color: var(--accent); display: flex; justify-content: space-between; align-items: center;
}}
.kv-grid {{
  display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 12px; font-size: 12.5px;
}}
.kv-item {{ display: flex; justify-content: space-between; gap: 8px; border-bottom: 1px dashed rgba(39,52,79,0.6); padding: 3px 0; }}
.kv-k {{ color: var(--muted); }}
.kv-v {{ font-family: var(--mono); color: var(--text); text-align: right; }}
.kv-bad {{ color: var(--fail); font-weight: 700; }}
.kv-ok {{ color: var(--pass); }}
.kv-warn {{ color: var(--warn); font-weight: 600; }}

/* Stacked GPU Stage Bar */
.stage-stack {{
  display: flex; height: 18px; border-radius: 5px; overflow: hidden;
  border: 1px solid var(--border); background: #070b12; margin-bottom: 10px;
}}
.stage-seg {{ height: 100%; min-width: 2px; }}
.stage-table {{ width: 100%; font-size: 12px; }}
.stage-table td {{ padding: 4px 6px; border-bottom: 1px solid rgba(39,52,79,0.5); }}
.swatch {{ display: inline-block; width: 9px; height: 9px; border-radius: 2px; margin-right: 6px; vertical-align: middle; }}
.mini-bar-wrap {{ width: 90px; height: 8px; background: #090e17; border-radius: 3px; overflow: hidden; display: inline-block; vertical-align: middle; }}
.mini-bar {{ height: 100%; }}

/* Findings list */
.finding-list {{ list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }}
.finding-item {{
  background: var(--bg-elev); border-left: 3px solid var(--border);
  border-radius: 5px; padding: 7px 10px; font-size: 12.5px;
  display: flex; flex-wrap: wrap; gap: 6px; align-items: baseline;
}}
.finding-item.f-fail {{ border-left-color: var(--fail); }}
.finding-item.f-warn {{ border-left-color: var(--warn); }}
.finding-item.f-fix  {{ border-left-color: var(--pass); opacity: 0.85; }}

/* Shot Gallery inside Expanded Row */
.shot-gallery {{
  display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 12px;
}}
.shot-card {{
  background: var(--bg-elev); border: 1px solid var(--border); border-radius: 8px; overflow: hidden;
}}
.shot-card.shot-changed {{ border-color: rgba(232,121,249,0.6); }}
.shot-card.shot-fail {{ border-color: rgba(239,68,68,0.7); }}
.shot-thumb-wrap {{ position: relative; background: #000; cursor: zoom-in; }}
.shot-thumb-wrap img {{ display: block; width: 100%; aspect-ratio: 16 / 9; object-fit: contain; }}
.shot-meta {{ padding: 8px 10px; font-size: 12px; display: flex; flex-direction: column; gap: 5px; }}
.shot-head {{ display: flex; justify-content: space-between; align-items: center; gap: 6px; font-weight: 600; }}
.shot-chips {{ display: flex; flex-wrap: wrap; gap: 4px; font-family: var(--mono); font-size: 11px; color: var(--muted); }}
.chip {{ background: #131c2e; border: 1px solid var(--border); border-radius: 4px; padding: 1px 5px; }}

/* Lightbox Modal */
.lb-backdrop {{
  position: fixed; inset: 0; background: rgba(4, 7, 13, 0.92);
  display: none; flex-direction: column; z-index: 9999; padding: 18px 24px;
}}
.lb-backdrop.open {{ display: flex; }}
.lb-top {{
  display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
  gap: 10px; margin-bottom: 12px;
}}
.lb-title {{ font-weight: 700; font-size: 15px; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }}
.lb-tabs {{ display: flex; gap: 6px; flex-wrap: wrap; }}
.lb-btn {{
  background: var(--card); color: var(--text); border: 1px solid var(--border);
  border-radius: 6px; padding: 6px 12px; font-size: 12.5px; font-weight: 600; cursor: pointer;
}}
.lb-btn:hover {{ border-color: var(--accent); }}
.lb-btn.active {{ background: var(--accent-bg); color: var(--accent); border-color: var(--accent); }}
.lb-stage {{
  flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center;
  position: relative; overflow: hidden;
}}
.lb-stage img.lb-single {{
  max-width: 100%; max-height: 100%; object-fit: contain; border-radius: 6px;
  border: 1px solid var(--border); background: #000;
}}
.lb-swipe {{
  position: relative; display: inline-block; max-width: 100%; max-height: 100%;
  border: 1px solid var(--border); border-radius: 6px; overflow: hidden; user-select: none;
  background: #000;
}}
.lb-swipe img {{ display: block; max-width: 90vw; max-height: 76vh; object-fit: contain; pointer-events: none; }}
.lb-swipe-overlay {{
  position: absolute; inset: 0; overflow: hidden;
}}
.lb-swipe-line {{
  position: absolute; top: 0; bottom: 0; width: 2px; background: var(--accent);
  box-shadow: 0 0 8px rgba(56,189,248,0.9); pointer-events: none;
}}
.lb-swipe-ctrl {{
  margin-top: 8px; display: flex; align-items: center; justify-content: center; gap: 12px;
  color: var(--muted); font-size: 12px;
}}
.lb-swipe-ctrl input[type="range"] {{ width: 320px; max-width: 65vw; accent-color: var(--accent); }}
.lb-foot {{
  margin-top: 10px; display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
  gap: 8px; color: var(--muted); font-size: 12px;
}}
.empty-note {{ color: var(--muted); font-size: 13px; padding: 8px 0; }}
</style>
</head>
<body>
<div class="wrap" id="app"></div>

<div class="lb-backdrop" id="lightbox" role="dialog" aria-modal="true">
  <div class="lb-top">
    <div class="lb-title" id="lb-title"></div>
    <div class="lb-tabs" id="lb-tabs"></div>
    <div class="lb-tabs">
      <button class="lb-btn" id="lb-prev" title="Previous (Left Arrow)">&larr; Prev</button>
      <button class="lb-btn" id="lb-next" title="Next (Right Arrow)">Next &rarr;</button>
      <button class="lb-btn" id="lb-close" title="Close (Esc)">Close &times;</button>
    </div>
  </div>
  <div class="lb-stage" id="lb-stage"></div>
  <div class="lb-swipe-ctrl" id="lb-swipe-ctrl" style="display:none">
    <span>Baseline</span>
    <input type="range" id="lb-slider" min="0" max="100" value="50">
    <span>Current</span>
  </div>
  <div class="lb-foot" id="lb-foot"></div>
</div>

<script type="application/json" id="qc-data">{json_payload}</script>
<script>
(() => {{
  const DATA = JSON.parse(document.getElementById("qc-data").textContent);
  const STAGE_COLORS = {stage_colors_json};
  const META = DATA.meta || {{}};
  const SM = DATA.summary || {{}};
  const TRIAGE = DATA.triage || {{}};
  const LEVELS = DATA.levels || [];
  const REPLAYS = DATA.replays || [];

  const esc = (s) => String(s ?? "")
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");

  const fmtInt = (n) => (n == null || Number.isNaN(n)) ? "—" : Number(n).toLocaleString("en-US");
  const fmtF = (n, d = 2) => (n == null || Number.isNaN(n)) ? "—" : Number(n).toFixed(d);

  function statusPill(st, label) {{
    const s = (st || "pass").toLowerCase();
    const cls = s === "fail" ? "p-fail" : (s === "warn" ? "p-warn" : "p-pass");
    return `<span class="pill ${{cls}}">${{esc((label || s).toUpperCase())}}</span>`;
  }}

  function deltaHtml(deltaObj, unit, warnPct, failPct, lowerIsBetter = true) {{
    if (!deltaObj) return "";
    const d = deltaObj.delta;
    const p = deltaObj.pct;
    if (d == null || Math.abs(d) < 1e-6) return `<span class="delta-flat">±0</span>`;
    const sign = d > 0 ? "+" : "";
    const valStr = unit === "tris" ? `${{sign}}${{fmtInt(Math.round(d))}}` : `${{sign}}${{fmtF(d, unit === "ms" && Math.abs(d) < 100 ? 2 : 0)}} ${{unit}}`;
    const pctStr = p != null ? ` (${{sign}}${{fmtF(p, 1)}}%)` : "";
    let cls = "delta-flat";
    if (lowerIsBetter) {{
      if (p != null && failPct != null && p > failPct) cls = "delta-pos-bad";
      else if (p != null && warnPct != null && p > warnPct) cls = "delta-pos-warn";
      else if (p != null && p < -5) cls = "delta-neg-good";
    }}
    return `<span class="${{cls}}">${{esc(valStr + pctStr)}}</span>`;
  }}

  // Collect all viewable shot groups for lightbox navigation
  const SHOT_LIST = [];
  const SHOT_INDEX_MAP = new Map();
  function registerShot(shot) {{
    const key = `${{shot.level}}|${{shot.tag}}|${{shot.mode}}`;
    if (SHOT_INDEX_MAP.has(key)) return SHOT_INDEX_MAP.get(key);
    const idx = SHOT_LIST.length;
    SHOT_LIST.push(shot);
    SHOT_INDEX_MAP.set(key, idx);
    return idx;
  }}
  LEVELS.forEach(l => (l.shots || []).forEach(registerShot));

  // State for All-Levels Matrix
  const state = {{
    search: "",
    filter: "all",
    sortCol: "status",
    sortAsc: false,
    expanded: new Set(),
  }};

  // -------------------------------------------------------------------------
  // Render Top Header & KPIs
  // -------------------------------------------------------------------------
  function renderHeader() {{
    const verdict = SM.has_hard_fail ? "fail" : (SM.has_warn ? "warn" : "pass");
    const verdictText = verdict === "fail" ? "FAIL — Action Required" : (verdict === "warn" ? "WARN — Review Recommended" : "PASS — All Clear");
    const resStr = (META.resolution && META.resolution[0]) ? `${{META.resolution[0]}}×${{META.resolution[1]}}` : "Sim-Only";
    const baseTag = META.has_baseline
      ? `<span class="pill p-info">vs Baseline v${{esc(META.baseline_version)}}</span>`
      : `<span class="pill p-dim">No Baseline</span>`;

    return `
      <div class="header">
        <div class="brand">
          <h1>
            Remaster Havoc QC Dashboard
            <span class="verdict-pill verdict-${{verdict}}">${{verdictText}}</span>
            ${{baseTag}}
          </h1>
          <div class="meta-row">
            <span>Version: <b>v${{esc(META.version)}}</b></span>
            <span>GPU: <b>${{esc(META.gpu_name)}}</b> (${{esc(META.gpu_backend)}})</span>
            <span>Resolution: <b>${{esc(resStr)}}</b></span>
            <span>Elapsed: <b>${{fmtF(META.elapsed_secs, 1)}}s</b></span>
            <span>Generated: <b>${{esc(META.generated_iso)}}</b></span>
            <span>Diff Engine: <b>${{esc(META.diff_engine)}}</b></span>
          </div>
        </div>
      </div>

      <div class="kpi-grid">
        <div class="kpi">
          <div class="kpi-label">Levels Audited</div>
          <div class="kpi-val">${{fmtInt(SM.total_levels)}}</div>
          <div class="kpi-sub">
            <span class="pill p-pass">${{SM.passed}} Pass</span>
            <span class="pill p-warn">${{SM.warned}} Warn</span>
            <span class="pill p-fail">${{SM.failed}} Fail</span>
          </div>
        </div>

        <div class="kpi">
          <div class="kpi-label">Engine Findings</div>
          <div class="kpi-val">${{fmtInt((SM.engine_findings_fail || 0) + (SM.engine_findings_warn || 0))}}</div>
          <div class="kpi-sub">
            <span class="pill p-fail">${{SM.engine_findings_fail}} Fail</span>
            <span class="pill p-warn">${{SM.engine_findings_warn}} Warn</span>
            ${{META.has_baseline ? `<span class="pill p-new">+${{SM.new_findings}} New</span><span class="pill p-fix">-${{SM.resolved_findings}} Fixed</span>` : ""}}
          </div>
        </div>

        <div class="kpi">
          <div class="kpi-label">Perf &amp; Poly Regressions</div>
          <div class="kpi-val">${{fmtInt((SM.perf_regressions_fail || 0) + (SM.perf_regressions_warn || 0))}}</div>
          <div class="kpi-sub">
            <span class="pill p-fail">${{SM.perf_regressions_fail}} Fail</span>
            <span class="pill p-warn">${{SM.perf_regressions_warn}} Warn</span>
            ${{!META.has_baseline ? `<span class="pill p-dim">Needs baseline</span>` : ""}}
          </div>
        </div>

        <div class="kpi">
          <div class="kpi-label">Visual Changes</div>
          <div class="kpi-val">${{fmtInt(SM.shots_changed)}} <span style="font-size:14px;color:var(--muted)">/ ${{fmtInt(SM.shots_compared)}}</span></div>
          <div class="kpi-sub">
            ${{SM.shots_visual_fail ? `<span class="pill p-fail">${{SM.shots_visual_fail}} Severe</span>` : ""}}
            <span class="pill p-vis">${{SM.shots_changed}} Changed</span>
            <span class="pill p-dim">${{SM.shots_total}} Captured</span>
          </div>
        </div>

        <div class="kpi">
          <div class="kpi-label">Gameplay Replays</div>
          <div class="kpi-val">${{SM.replays_total ? `${{SM.replays_passed}} / ${{SM.replays_total}}` : "0"}}</div>
          <div class="kpi-sub">
            ${{SM.replays_total
              ? `<span class="pill p-pass">${{SM.replays_passed}} Pass</span><span class="pill ${{SM.replays_failed ? 'p-fail' : 'p-dim'}}">${{SM.replays_failed}} Fail</span>`
              : `<span class="pill p-dim">No .r3rec clips</span>`}}
          </div>
        </div>
      </div>
    `;
  }}

  // -------------------------------------------------------------------------
  // Render Top-Priority Triage Section ("Needs Your Eyes First")
  // -------------------------------------------------------------------------
  function renderTriage() {{
    const flagged = TRIAGE.flagged_levels || [];
    const perfRegs = TRIAGE.perf_regressions || [];
    const visChanges = TRIAGE.visual_changes || [];
    const failedReplays = TRIAGE.failed_replays || [];
    const flaggedFindings = flagged.filter(l => (l.findings || []).length > 0);

    const anyIssues = flagged.length || perfRegs.length || visChanges.length || failedReplays.length;
    if (!anyIssues) {{
      return `
        <div class="section">
          <div class="section-head">
            <h2>Needs Your Eyes First</h2>
            <span class="section-sub">High-signal triage queue</span>
          </div>
          <div class="all-clear">
            <span style="font-size:18px">&#10004;</span>
            <span>All clear! Zero failed/warned levels, zero perf regressions, zero visually changed screenshots, and zero replay failures.</span>
          </div>
        </div>
      `;
    }}

    let blocks = "";

    // 1. Failed / Warned Engine Findings
    if (flaggedFindings.length) {{
      const items = flaggedFindings.map(l => {{
        const fHtml = (l.findings || []).map(f => {{
          const cls = f.severity === "fail" ? "f-fail" : "f-warn";
          const newBadge = f.escalated
            ? `<span class="pill p-new">NEW/ESCALATED</span>`
            : (f.is_new ? `<span class="pill p-new">NEW</span>` : "");
          const posBadge = f.pos ? `<span class="chip">@ (${{f.pos.join(", ")}})</span>` : "";
          return `
            <li class="finding-item ${{cls}}">
              ${{statusPill(f.severity)}}
              <span class="pill p-dim">${{esc(f.category)}}</span>
              ${{newBadge}}
              <span>${{esc(f.message)}}</span>
              ${{posBadge}}
            </li>
          `;
        }}).join("");
        return `
          <div style="margin-bottom:10px">
            <div style="display:flex;align-items:center;gap:8px;margin-bottom:6px">
              <a href="#lvl-${{esc(l.level)}}" class="lvl-code" data-jump="${{esc(l.level)}}">${{esc(l.level)}}</a>
              <span>${{esc(l.title)}}</span>
              <span class="lvl-sub">${{esc(l.world)}}</span>
              ${{statusPill(l.effective_status)}}
            </div>
            <ul class="finding-list">${{fHtml}}</ul>
          </div>
        `;
      }}).join("");
      blocks += `
        <div class="triage-block">
          <h3>Flagged Engine Findings <span class="pill p-warn">${{flaggedFindings.length}} level(s)</span></h3>
          ${{items}}
        </div>
      `;
    }}

    // 2. Perf & Poly Budget Regressions
    if (perfRegs.length) {{
      const rows = perfRegs.map(r => {{
        const sign = r.delta >= 0 ? "+" : "";
        return `
          <tr>
            <td>${{statusPill(r.severity)}}</td>
            <td><a href="#lvl-${{esc(r.level)}}" class="lvl-code" data-jump="${{esc(r.level)}}">${{esc(r.level)}}</a> <span class="lvl-sub">${{esc(r.title)}}</span></td>
            <td><b>${{esc(r.metric)}}</b></td>
            <td class="num">${{esc(r.baseline)}} ${{esc(r.unit)}}</td>
            <td class="num">${{esc(r.current)}} ${{esc(r.unit)}}</td>
            <td class="num" style="color:${{r.severity === 'fail' ? 'var(--fail)' : 'var(--warn)'}};font-weight:700">
              ${{sign}}${{esc(r.delta)}} ${{esc(r.unit)}} (${{sign}}${{fmtF(r.pct, 1)}}%)
            </td>
          </tr>
        `;
      }}).join("");
      blocks += `
        <div class="triage-block">
          <h3>Performance &amp; Poly Budget Regressions <span class="pill p-fail">${{perfRegs.length}}</span></h3>
          <div class="tbl-wrap">
            <table>
              <thead>
                <tr><th>Sev</th><th>Level</th><th>Metric</th><th class="num">Baseline</th><th class="num">Current</th><th class="num">Delta</th></tr>
              </thead>
              <tbody>${{rows}}</tbody>
            </table>
          </div>
        </div>
      `;
    }}

    // 3. Failed Replays
    if (failedReplays.length) {{
      const rows = failedReplays.map(rp => `
        <tr>
          <td>${{statusPill("fail")}}</td>
          <td class="mono">${{esc(rp.clip_path)}}</td>
          <td class="mono">${{esc(rp.level)}}</td>
          <td class="num">${{fmtInt(rp.frames_run)}}</td>
          <td class="num">${{rp.assertions_passed}} pass / ${{rp.assertions_failed}} fail</td>
          <td style="color:#fca5a5">${{esc((rp.failures || []).join("; ") || "Assertion failed")}}</td>
        </tr>
      `).join("");
      blocks += `
        <div class="triage-block">
          <h3>Failed Gameplay Replays <span class="pill p-fail">${{failedReplays.length}}</span></h3>
          <div class="tbl-wrap">
            <table>
              <thead>
                <tr><th>Status</th><th>Clip</th><th>Level</th><th class="num">Frames</th><th class="num">Assertions</th><th>Failure Details</th></tr>
              </thead>
              <tbody>${{rows}}</tbody>
            </table>
          </div>
        </div>
      `;
    }}

    // 4. Visually Changed Screenshots (3-Column Baseline | Current | Diff Heatmap)
    if (visChanges.length) {{
      const cards = visChanges.map(s => {{
        const d = s.diff || {{}};
        const idx = registerShot(s);
        const isFail = d.visual_severity === "fail";
        const sevPill = isFail ? `<span class="pill p-fail">VISUAL FAIL</span>` : `<span class="pill p-vis">VISUAL CHANGED</span>`;
        return `
          <div class="vis-card ${{isFail ? 'vis-fail' : ''}}">
            <div class="vis-head">
              <div class="vis-title">
                ${{sevPill}}
                <a href="#lvl-${{esc(s.level)}}" class="lvl-code" data-jump="${{esc(s.level)}}">${{esc(s.level)}}</a>
                <span>${{esc(s.label)}}</span>
                <span class="pill p-dim">${{esc(s.tag)}} &middot; ${{esc(s.mode)}}</span>
              </div>
              <div class="vis-metrics">
                <span class="chip" style="color:${{d.rmse_pct > 2 ? 'var(--warn)' : 'var(--text)'}}">RMSE ${{fmtF(d.rmse_pct, 2)}}%</span>
                <span class="chip">MAE ${{fmtF(d.mae_pct, 2)}}%</span>
                <span class="chip" style="color:${{d.ssim < 0.96 ? 'var(--warn)' : 'var(--text)'}}">SSIM ${{fmtF(d.ssim, 4)}}</span>
                <span class="chip" style="color:${{d.p99_diff > 18 ? 'var(--vis)' : 'var(--text)'}}">p99 ${{fmtF(d.p99_diff, 1)}}/255</span>
              </div>
            </div>
            <div class="vis-grid">
              <div class="vis-slot" data-lb="${{idx}}" data-lb-tab="baseline">
                <div class="cap"><span>1. Baseline</span><span>Click to zoom</span></div>
                ${{s.baseline_path ? `<img src="${{esc(s.baseline_path)}}" loading="lazy" alt="Baseline">` : `<div style="padding:32px;text-align:center;color:var(--dim)">Missing baseline</div>`}}
              </div>
              <div class="vis-slot" data-lb="${{idx}}" data-lb-tab="current">
                <div class="cap"><span>2. Current</span><span>Click to zoom</span></div>
                ${{s.path ? `<img src="${{esc(s.path)}}" loading="lazy" alt="Current">` : `<div style="padding:32px;text-align:center;color:var(--dim)">Missing current</div>`}}
              </div>
              <div class="vis-slot" data-lb="${{idx}}" data-lb-tab="diff">
                <div class="cap"><span>3. Amplified Diff Heatmap</span><span>Click to zoom / swipe</span></div>
                ${{s.diff_path ? `<img src="${{esc(s.diff_path)}}" loading="lazy" alt="Diff Heatmap">` : `<div style="padding:32px;text-align:center;color:var(--dim)">No heatmap</div>`}}
              </div>
            </div>
          </div>
        `;
      }}).join("");

      blocks += `
        <div class="triage-block">
          <h3>Visually Changed Screenshots <span class="pill p-vis">${{visChanges.length}} shot(s)</span></h3>
          ${{cards}}
        </div>
      `;
    }}

    return `
      <div class="section">
        <div class="section-head">
          <h2>Needs Your Eyes First</h2>
          <span class="section-sub">Only failures, warnings, perf regressions, and visually changed shots appear here</span>
        </div>
        ${{blocks}}
      </div>
    `;
  }}

  // -------------------------------------------------------------------------
  // Render Top-10 Heaviest Levels Charts
  // -------------------------------------------------------------------------
  function renderCharts() {{
    const gpuLevels = LEVELS.filter(l => l.gpu);
    if (gpuLevels.length) {{
      const topP95 = [...gpuLevels].sort((a, b) => b.gpu.gpu_p95_ms - a.gpu.gpu_p95_ms).slice(0, 10);
      const maxP95 = Math.max(16.67, ...topP95.map(l => l.gpu.gpu_p95_ms));

      const topTri = [...gpuLevels].sort((a, b) => b.gpu.triangles - a.gpu.triangles).slice(0, 10);
      const maxTri = Math.max(1, ...topTri.map(l => l.gpu.triangles));

      const ref60Pct = Math.min(100, (16.67 / maxP95) * 100);
      const p95Rows = topP95.map(l => {{
        const v = l.gpu.gpu_p95_ms;
        const pct = Math.min(100, (v / maxP95) * 100);
        const col = v >= 16.67 ? "#ef4444" : (v >= 11.0 ? "#f59e0b" : "#38bdf8");
        const dp = l.deltas && l.deltas.gpu_p95_ms && l.deltas.gpu_p95_ms.pct != null
          ? ` (${{l.deltas.gpu_p95_ms.pct >= 0 ? "+" : ""}}${{fmtF(l.deltas.gpu_p95_ms.pct, 0)}}%)` : "";
        return `
          <div class="bar-row" data-jump="${{esc(l.level)}}" title="${{esc(l.title)}} — GPU mean ${{fmtF(l.gpu.gpu_mean_ms, 2)}} ms, p95 ${{fmtF(v, 2)}} ms${{dp}}">
            <div class="bar-lbl">${{esc(l.level)}}</div>
            <div class="bar-track">
              <div class="bar-fill" style="width:${{pct.toFixed(1)}}%;background:${{col}}"></div>
              <div class="bar-ref-line" style="left:${{ref60Pct.toFixed(1)}}%" title="16.67 ms (60 FPS budget)"></div>
            </div>
            <div class="bar-val">${{fmtF(v, 2)}} ms</div>
          </div>
        `;
      }}).join("");

      const triRows = topTri.map(l => {{
        const v = l.gpu.triangles;
        const pct = Math.min(100, (v / maxTri) * 100);
        const col = v >= 500000 ? "#f59e0b" : "#a78bfa";
        return `
          <div class="bar-row" data-jump="${{esc(l.level)}}" title="${{esc(l.title)}} — ${{fmtInt(v)}} tris, ${{l.gpu.draws}} draws">
            <div class="bar-lbl">${{esc(l.level)}}</div>
            <div class="bar-track"><div class="bar-fill" style="width:${{pct.toFixed(1)}}%;background:${{col}}"></div></div>
            <div class="bar-val">${{fmtInt(v)}}</div>
          </div>
        `;
      }}).join("");

      return `
        <div class="charts-grid">
          <div class="chart-card">
            <h2>Top 10 Heaviest — GPU p95 Frame Time <span class="section-sub">click bar to inspect</span></h2>
            <div class="bar-list">${{p95Rows}}</div>
          </div>
          <div class="chart-card">
            <h2>Top 10 Heaviest — Triangle Count <span class="section-sub">click bar to inspect</span></h2>
            <div class="bar-list">${{triRows}}</div>
          </div>
        </div>
      `;
    }}

    // Fallback charts for --qc-sim mode (no GPU data)
    const simLevels = LEVELS.filter(l => l.sim);
    if (!simLevels.length) return "";
    const topSim = [...simLevels].sort((a, b) => b.sim.pure_sim_us - a.sim.pure_sim_us).slice(0, 10);
    const maxSim = Math.max(1, ...topSim.map(l => l.sim.pure_sim_us));
    const topAct = [...simLevels].sort((a, b) => b.sim.actors_total - a.sim.actors_total).slice(0, 10);
    const maxAct = Math.max(1, ...topAct.map(l => l.sim.actors_total));

    const simRows = topSim.map(l => `
      <div class="bar-row" data-jump="${{esc(l.level)}}">
        <div class="bar-lbl">${{esc(l.level)}}</div>
        <div class="bar-track"><div class="bar-fill" style="width:${{((l.sim.pure_sim_us / maxSim) * 100).toFixed(1)}}%;background:#38bdf8"></div></div>
        <div class="bar-val">${{fmtF(l.sim.pure_sim_us, 1)}} &micro;s</div>
      </div>
    `).join("");

    const actRows = topAct.map(l => `
      <div class="bar-row" data-jump="${{esc(l.level)}}">
        <div class="bar-lbl">${{esc(l.level)}}</div>
        <div class="bar-track"><div class="bar-fill" style="width:${{((l.sim.actors_total / maxAct) * 100).toFixed(1)}}%;background:#34d399"></div></div>
        <div class="bar-val">${{fmtInt(l.sim.actors_total)}} actors</div>
      </div>
    `).join("");

    return `
      <div class="charts-grid">
        <div class="chart-card">
          <h2>Top 10 Heaviest — Pure Sim Time (&micro;s/tick)</h2>
          <div class="bar-list">${{simRows}}</div>
        </div>
        <div class="chart-card">
          <h2>Top 10 Heaviest — Total Actors</h2>
          <div class="bar-list">${{actRows}}</div>
        </div>
      </div>
    `;
  }}

  // -------------------------------------------------------------------------
  // Render Expanded Level Detail Panel
  // -------------------------------------------------------------------------
  function renderLevelDetail(l) {{
    const s = l.sim;
    const g = l.gpu;

    // 1. Sim Audit Card
    let simCard = "";
    if (s) {{
      const checkVal = (bad, txt) => `<span class="kv-v ${{bad ? 'kv-bad' : 'kv-ok'}}">${{esc(txt)}}</span>`;
      const collRow = (name, found, exp) => {{
        const mismatch = exp > 0 && found < exp;
        return `<div class="kv-item"><span class="kv-k">${{name}}</span><span class="kv-v ${{mismatch ? 'kv-warn' : ''}}">${{found}} / ${{exp}}</span></div>`;
      }};
      const spamStr = (s.sound_spam_events || []).length ? s.sound_spam_events.map(x => typeof x === "object" ? JSON.stringify(x) : String(x)).join(", ") : "None";
      const bankStr = (s.missing_sound_banks || []).length ? s.missing_sound_banks.join(", ") : "None";
      simCard = `
        <div class="sub-card">
          <h4>Sim Trigger, Audio &amp; Skinning Audit <span class="pill p-dim">${{s.ticks}} ticks</span></h4>
          <div class="kv-grid">
            <div class="kv-item"><span class="kv-k">Main Actor</span><span class="kv-v">${{esc(s.main_actor_name)}}</span></div>
            <div class="kv-item"><span class="kv-k">Actors (Active / Total)</span><span class="kv-v">${{s.actors_active}} / ${{s.actors_total}}</span></div>
            <div class="kv-item"><span class="kv-k">Pure Sim / Tick</span><span class="kv-v">${{fmtF(s.pure_sim_us, 1)}} &micro;s</span></div>
            <div class="kv-item"><span class="kv-k">Step Total / Load</span><span class="kv-v">${{fmtF(s.step_ms_total, 1)}} ms / ${{fmtF(s.load_ms, 0)}} ms</span></div>
            <div class="kv-item"><span class="kv-k">Fell Into Void</span>${{checkVal(s.fell_into_void, s.fell_into_void ? "YES" : "No")}}</div>
            <div class="kv-item"><span class="kv-k">NaN / Stretched Actors</span>${{checkVal(s.nan_actors > 0 || s.stretched_actors > 0, `${{s.nan_actors}} / ${{s.stretched_actors}}`)}}</div>
            <div class="kv-item"><span class="kv-k">Climb Surfaces (Degen)</span>${{checkVal(s.degenerate_climb_surfaces > 0, `${{s.climb_surfaces}} (${{s.degenerate_climb_surfaces}})`)}}</div>
            <div class="kv-item"><span class="kv-k">Changemap Triggered</span><span class="kv-v">${{esc(s.changemap_triggered || "None")}}</span></div>
            ${{collRow("Cages", s.found_cages, s.expected_cages)}}
            ${{collRow("Matuvus", s.found_matuvus, s.expected_matuvus)}}
            ${{collRow("Tribelles", s.found_tribelles, s.expected_tribelles)}}
            ${{collRow("Secrets", s.found_secrets, s.expected_secrets)}}
            <div class="kv-item"><span class="kv-k">Sound Cmds / Unresolved</span>${{checkVal(s.unresolved_sound_events > 0, `${{s.sound_commands_total}} / ${{s.unresolved_sound_events}}`)}}</div>
            <div class="kv-item"><span class="kv-k">Discovered POIs</span><span class="kv-v">${{(s.pois || []).length}}</span></div>
            <div class="kv-item" style="grid-column:span 2"><span class="kv-k">Spawn &rarr; Final</span><span class="kv-v" style="font-size:11px">[${{(s.spawn_pos||[]).join(",")}}] &rarr; [${{(s.final_pos||[]).join(",")}}]</span></div>
          </div>
          ${{((s.sound_spam_events||[]).length || (s.missing_sound_banks||[]).length) ? `
            <div style="margin-top:8px;font-size:12px;color:var(--warn)">
              ${{(s.sound_spam_events||[]).length ? `<div><b>Sound spam:</b> ${{esc(spamStr)}}</div>` : ""}}
              ${{(s.missing_sound_banks||[]).length ? `<div><b>Missing sound banks:</b> ${{esc(bankStr)}}</div>` : ""}}
            </div>
          ` : ""}}
        </div>
      `;
    }}

    // 2. GPU 13-Stage Breakdown Card
    let gpuCard = "";
    if (g) {{
      const stages = g.gpu_stages_us || [];
      const stackSegs = stages.map((st, i) => {{
        const col = STAGE_COLORS[i % STAGE_COLORS.length];
        return `<div class="stage-seg" style="width:${{Math.max(0, st.pct)}}%;background:${{col}}" title="${{esc(st.name)}}: ${{fmtF(st.mean_us, 0)}} µs mean / ${{fmtF(st.p95_us, 0)}} µs p95 (${{fmtF(st.pct, 1)}}%)"></div>`;
      }}).join("");

      const maxPct = Math.max(1, ...stages.map(st => st.pct || 0));
      const stageRows = stages.map((st, i) => {{
        const col = STAGE_COLORS[i % STAGE_COLORS.length];
        const w = Math.min(100, (st.pct / maxPct) * 100);
        return `
          <tr>
            <td><span class="swatch" style="background:${{col}}"></span><span class="mono">${{esc(st.name)}}</span></td>
            <td class="num">${{fmtF(st.mean_us, 0)}} &micro;s</td>
            <td class="num">${{fmtF(st.p95_us, 0)}} &micro;s</td>
            <td class="num">${{fmtF(st.pct, 1)}}%</td>
            <td><div class="mini-bar-wrap"><div class="mini-bar" style="width:${{w.toFixed(1)}}%;background:${{col}}"></div></div></td>
          </tr>
        `;
      }}).join("");

      gpuCard = `
        <div class="sub-card">
          <h4>GPU Frame Breakdown <span class="pill p-info">p95 ${{fmtF(g.gpu_p95_ms, 2)}} ms &middot; ${{fmtF(g.uncapped_fps, 0)}} FPS</span></h4>
          <div class="kv-grid" style="margin-bottom:10px">
            <div class="kv-item"><span class="kv-k">GPU Mean / p50 / p95</span><span class="kv-v">${{fmtF(g.gpu_mean_ms, 2)}} / ${{fmtF(g.gpu_p50_ms, 2)}} / ${{fmtF(g.gpu_p95_ms, 2)}} ms</span></div>
            <div class="kv-item"><span class="kv-k">CPU Update / Encode</span><span class="kv-v">${{fmtF(g.cpu_update_ms, 2)}} / ${{fmtF(g.cpu_encode_ms, 2)}} ms</span></div>
            <div class="kv-item"><span class="kv-k">Load / Upload</span><span class="kv-v">${{fmtF(g.load_ms, 0)}} / ${{fmtF(g.upload_ms, 1)}} ms</span></div>
            <div class="kv-item"><span class="kv-k">Tris / Draws / Chars</span><span class="kv-v">${{fmtInt(g.triangles)}} / ${{fmtInt(g.draws)}} / ${{fmtInt(g.characters)}}</span></div>
          </div>
          ${{stages.length ? `
            <div class="stage-stack">${{stackSegs}}</div>
            <table class="stage-table">
              <thead><tr><th>Pass</th><th class="num">Mean</th><th class="num">p95</th><th class="num">%</th><th>Share</th></tr></thead>
              <tbody>${{stageRows}}</tbody>
            </table>
          ` : `<div class="empty-note">No per-stage GPU timestamps recorded for this level.</div>`}}
        </div>
      `;
    }}

    // 3. Findings & Perf Regressions
    let findingsBlock = "";
    const hasFindings = (l.findings||[]).length || (l.resolved_findings||[]).length || (l.perf_regressions||[]).length;
    if (hasFindings) {{
      const curLi = (l.findings || []).map(f => `
        <li class="finding-item f-${{esc(f.severity)}}">
          ${{statusPill(f.severity)}}
          <span class="pill p-dim">${{esc(f.category)}}</span>
          ${{f.escalated ? `<span class="pill p-new">NEW/ESCALATED</span>` : (f.is_new ? `<span class="pill p-new">NEW</span>` : "")}}
          <span>${{esc(f.message)}}</span>
          ${{f.pos ? `<span class="chip">@ (${{f.pos.join(", ")}})</span>` : ""}}
        </li>
      `).join("");
      const perfLi = (l.perf_regressions || []).map(r => `
        <li class="finding-item f-${{esc(r.severity)}}">
          ${{statusPill(r.severity)}}
          <span class="pill p-dim">perf:${{esc(r.metric)}}</span>
          <span>${{esc(r.message)}}</span>
        </li>
      `).join("");
      const fixLi = (l.resolved_findings || []).map(f => `
        <li class="finding-item f-fix">
          <span class="pill p-fix">FIXED</span>
          <span class="pill p-dim">${{esc(f.category)}}</span>
          <span>${{esc(f.message)}}</span>
        </li>
      `).join("");
      findingsBlock = `
        <div class="sub-card">
          <h4>Findings &amp; Regressions</h4>
          <ul class="finding-list">${{perfLi}}${{curLi}}${{fixLi}}</ul>
        </div>
      `;
    }}

    // 4. Captured POI Screenshots (including Classic side-by-side if present)
    let shotsBlock = "";
    const shots = l.shots || [];
    if (shots.length) {{
      const shotCards = shots.map(sh => {{
        const idx = registerShot(sh);
        const d = sh.diff || {{}};
        const h = sh.health;
        const cardCls = d.visual_severity === "fail" ? "shot-fail" : (d.visual_changed ? "shot-changed" : "");
        const diffChips = d.compared
          ? `<span class="chip">RMSE ${{fmtF(d.rmse_pct, 2)}}%</span><span class="chip">SSIM ${{fmtF(d.ssim, 4)}}</span><span class="chip">p99 ${{fmtF(d.p99_diff, 1)}}</span>`
          : "";
        const healthChips = h
          ? `<span class="chip">luma ${{fmtF(h.mean_luma, 2)}}</span><span class="chip">black ${{fmtF(h.pure_black_pct, 1)}}%</span><span class="chip">overexp ${{fmtF(h.overexposed_pct, 1)}}%</span>`
          : "";
        const modePill = `<span class="pill p-dim">${{esc(sh.mode)}}</span>`;
        const visBadge = d.visual_severity === "fail"
          ? `<span class="pill p-fail">VIS FAIL</span>`
          : (d.visual_changed ? `<span class="pill p-vis">CHANGED</span>` : "");
        return `
          <div class="shot-card ${{cardCls}}">
            <div class="shot-thumb-wrap" data-lb="${{idx}}" data-lb-tab="current">
              <img src="${{esc(sh.path)}}" loading="lazy" alt="${{esc(sh.label)}}">
            </div>
            <div class="shot-meta">
              <div class="shot-head">
                <span>${{esc(sh.label)}} <span class="lvl-sub">(${{esc(sh.tag)}})</span></span>
                <span style="display:inline-flex;gap:4px">${{modePill}}${{visBadge}}</span>
              </div>
              <div class="shot-chips">${{diffChips}}${{healthChips}}</div>
              ${{sh.diff_path ? `<div><a href="#" data-lb="${{idx}}" data-lb-tab="diff" style="font-size:11.5px">View Diff Heatmap / Baseline Swipe &rarr;</a></div>` : (sh.baseline_path ? `<div><a href="#" data-lb="${{idx}}" data-lb-tab="swipe" style="font-size:11.5px">Compare vs Baseline &rarr;</a></div>` : "")}}
            </div>
          </div>
        `;
      }}).join("");

      shotsBlock = `
        <div class="sub-card">
          <h4>Captured POI Screenshots <span class="pill p-dim">${{shots.length}}</span></h4>
          <div class="shot-gallery">${{shotCards}}</div>
        </div>
      `;
    }}

    return `
      <div class="detail-box">
        <div class="detail-grid">${{simCard}}${{gpuCard}}</div>
        ${{findingsBlock}}
        ${{shotsBlock}}
      </div>
    `;
  }}

  // -------------------------------------------------------------------------
  // All-Levels Matrix Filtering, Sorting & Rendering
  // -------------------------------------------------------------------------
  const statusRank = {{ fail: 3, warn: 2, pass: 1 }};

  function getFilteredLevels() {{
    const q = state.search.trim().toLowerCase();
    let list = LEVELS.filter(l => {{
      if (state.filter === "fail" && l.effective_status !== "fail") return false;
      if (state.filter === "warn" && l.effective_status !== "warn") return false;
      if (state.filter === "pass" && l.effective_status !== "pass") return false;
      if (state.filter === "changed" && !(l.visual_changes_count > 0)) return false;
      if (state.filter === "perf" && !(l.perf_regressions && l.perf_regressions.length > 0)) return false;
      if (q) {{
        const hay = [
          l.level, l.title, l.world,
          ...(l.findings || []).map(f => f.message + " " + f.category),
          ...(l.perf_regressions || []).map(r => r.message),
        ].join(" ").toLowerCase();
        if (!hay.includes(q)) return false;
      }}
      return true;
    }});

    const dir = state.sortAsc ? 1 : -1;
    list.sort((a, b) => {{
      let va, vb;
      switch (state.sortCol) {{
        case "level": va = a.level; vb = b.level; return va.localeCompare(vb) * dir;
        case "status":
          va = statusRank[a.effective_status] || 0;
          vb = statusRank[b.effective_status] || 0;
          if (va !== vb) return (va - vb) * dir;
          return a.level.localeCompare(b.level);
        case "p95": va = a.gpu ? a.gpu.gpu_p95_ms : -1; vb = b.gpu ? b.gpu.gpu_p95_ms : -1; break;
        case "fps": va = a.gpu ? a.gpu.uncapped_fps : -1; vb = b.gpu ? b.gpu.uncapped_fps : -1; break;
        case "tris": va = a.gpu ? a.gpu.triangles : -1; vb = b.gpu ? b.gpu.triangles : -1; break;
        case "draws": va = a.gpu ? a.gpu.draws : -1; vb = b.gpu ? b.gpu.draws : -1; break;
        case "vram": va = a.gpu ? a.gpu.vram_mb : -1; vb = b.gpu ? b.gpu.vram_mb : -1; break;
        case "load": va = a.load_ms ?? -1; vb = b.load_ms ?? -1; break;
        case "sim": va = a.sim ? a.sim.pure_sim_us : -1; vb = b.sim ? b.sim.pure_sim_us : -1; break;
        case "findings": va = (a.findings || []).length; vb = (b.findings || []).length; break;
        default: va = 0; vb = 0;
      }}
      if (va === vb) return a.level.localeCompare(b.level);
      return (va < vb ? -1 : 1) * dir;
    }});
    return list;
  }}

  function renderMatrixTableBody() {{
    const rows = getFilteredLevels();
    if (!rows.length) {{
      return `<tr><td colspan="11" class="empty-note" style="text-align:center;padding:24px">No levels match the current filter/search.</td></tr>`;
    }}
    return rows.map(l => {{
      const g = l.gpu;
      const s = l.sim;
      const d = l.deltas || {{}};
      const exp = state.expanded.has(l.level);
      const fc = (l.findings || []).filter(f => f.severity === "fail").length;
      const wc = (l.findings || []).filter(f => f.severity === "warn").length;

      const tags = [];
      if (l.perf_regressions && l.perf_regressions.length) tags.push(`<span class="pill p-${{l.perf_status}}">PERF</span>`);
      if (l.visual_changes_count > 0) tags.push(`<span class="pill ${{l.visual_status === 'fail' ? 'p-fail' : 'p-vis'}}">VIS ${{l.visual_changes_count}}</span>`);
      if (l.new_findings_count > 0) tags.push(`<span class="pill p-new">+${{l.new_findings_count}} NEW</span>`);

      const mainRow = `
        <tr class="lvl-row ${{exp ? 'expanded' : ''}}" id="lvl-${{esc(l.level)}}" data-toggle="${{esc(l.level)}}">
          <td>
            <div class="lvl-code">${{exp ? "&#9662;" : "&#9656;"}} ${{esc(l.level)}}</div>
            <div class="lvl-sub">${{esc(l.title)}}${{l.world ? ` &middot; ${{esc(l.world)}}` : ""}}</div>
          </td>
          <td><div style="display:flex;flex-wrap:wrap;gap:4px">${{statusPill(l.effective_status)}}${{tags.join("")}}</div></td>
          <td class="num">${{g ? `${{fmtF(g.gpu_p95_ms, 2)}} ms` : "—"}} ${{deltaHtml(d.gpu_p95_ms, "ms", 18, 35)}}</td>
          <td class="num">${{g ? fmtF(g.uncapped_fps, 0) : "—"}}</td>
          <td class="num">${{g ? fmtInt(g.triangles) : "—"}} ${{deltaHtml(d.triangles, "tris", 15, 35)}}</td>
          <td class="num">${{g ? fmtInt(g.draws) : "—"}}</td>
          <td class="num">${{g ? `${{fmtF(g.vram_mb, 0)}} MB` : "—"}} ${{deltaHtml(d.vram_mb, "MB", 20, null)}}</td>
          <td class="num">${{l.load_ms != null ? `${{fmtF(l.load_ms, 0)}} ms` : "—"}} ${{deltaHtml(d.load_ms, "ms", 35, null)}}</td>
          <td class="num">${{s ? `${{fmtF(s.pure_sim_us, 1)}} &micro;s` : "—"}}</td>
          <td class="num">${{(fc || wc) ? `<span class="pill ${{fc ? 'p-fail' : 'p-warn'}}">${{fc}}F / ${{wc}}W</span>` : `<span class="lvl-sub">0</span>`}}</td>
          <td class="num">${{(l.shots || []).length ? `${{(l.shots||[]).length}}${{l.visual_changes_count ? ` <span class="pill p-vis">${{l.visual_changes_count}}</span>` : ""}}` : "—"}}</td>
        </tr>
      `;
      if (!exp) return mainRow;
      return mainRow + `<tr class="detail-row"><td colspan="11">${{renderLevelDetail(l)}}</td></tr>`;
    }}).join("");
  }}

  function renderMatrixSection() {{
    const counts = {{
      all: LEVELS.length,
      fail: LEVELS.filter(l => l.effective_status === "fail").length,
      warn: LEVELS.filter(l => l.effective_status === "warn").length,
      changed: LEVELS.filter(l => l.visual_changes_count > 0).length,
      perf: LEVELS.filter(l => (l.perf_regressions || []).length > 0).length,
      pass: LEVELS.filter(l => l.effective_status === "pass").length,
    }};
    const filters = [
      ["all", `All (${{counts.all}})`],
      ["fail", `Fail (${{counts.fail}})`],
      ["warn", `Warn (${{counts.warn}})`],
      ["changed", `Changed (${{counts.changed}})`],
      ["perf", `Perf Reg (${{counts.perf}})`],
      ["pass", `Pass (${{counts.pass}})`],
    ];
    const th = (col, label, num = false) => {{
      const arrow = state.sortCol === col ? (state.sortAsc ? "&#9650;" : "&#9660;") : "";
      return `<th class="sortable ${{num ? 'num' : ''}}" data-sort="${{col}}">${{label}}<span class="sort-ind">${{arrow}}</span></th>`;
    }};
    return `
      <div class="section">
        <div class="section-head">
          <h2>All-Levels Matrix</h2>
          <span class="section-sub">Click any row to expand Sim audit, 13-stage GPU breakdown, and POI screenshots</span>
        </div>
        <div class="controls">
          <input type="search" id="lvl-search" class="search-input" placeholder="Search level, world, or finding..." value="${{esc(state.search)}}">
          <div class="filter-bar">
            ${{filters.map(([k, lbl]) => `<button class="fbtn ${{state.filter === k ? 'active' : ''}}" data-filter="${{k}}">${{lbl}}</button>`).join("")}}
          </div>
        </div>
        <div class="tbl-wrap">
          <table>
            <thead>
              <tr>
                ${{th("level", "Level")}}
                ${{th("status", "Status")}}
                ${{th("p95", "GPU p95", true)}}
                ${{th("fps", "FPS", true)}}
                ${{th("tris", "Triangles", true)}}
                ${{th("draws", "Draws", true)}}
                ${{th("vram", "VRAM", true)}}
                ${{th("load", "Load", true)}}
                ${{th("sim", "Sim µs", true)}}
                ${{th("findings", "Findings", true)}}
                <th class="num">Shots</th>
              </tr>
            </thead>
            <tbody id="matrix-body">${{renderMatrixTableBody()}}</tbody>
          </table>
        </div>
      </div>
    `;
  }}

  // -------------------------------------------------------------------------
  // Replays Table
  // -------------------------------------------------------------------------
  function renderReplaysSection() {{
    if (!REPLAYS.length) {{
      return `
        <div class="section">
          <div class="section-head">
            <h2>Gameplay Replays (.r3rec)</h2>
            <span class="section-sub">Deterministic physics &amp; assertion regression clips</span>
          </div>
          <div class="empty-note">No replay clips executed in this run. Record clips live with <code>F9</code> or <code>--record</code> and store them in <code>qc/replays/</code>.</div>
        </div>
      `;
    }}
    const rows = REPLAYS.map(rp => `
      <tr>
        <td>${{statusPill(rp.passed ? "pass" : "fail")}}</td>
        <td class="mono">${{esc(rp.clip_path)}}</td>
        <td class="mono">${{esc(rp.level)}}</td>
        <td class="num">${{fmtInt(rp.frames_run)}}</td>
        <td class="num">${{fmtF(rp.elapsed_ms, 1)}} ms</td>
        <td class="num">
          <span class="pill p-pass">${{rp.assertions_passed}} pass</span>
          ${{rp.assertions_failed ? `<span class="pill p-fail">${{rp.assertions_failed}} fail</span>` : ""}}
        </td>
        <td>
          ${{(rp.failures || []).map(f => `<div style="color:#fca5a5">&bull; ${{esc(f)}}</div>`).join("")}}
          ${{(rp.notes || []).map(n => `<div class="lvl-sub">&bull; ${{esc(n)}}</div>`).join("")}}
        </td>
      </tr>
    `).join("");

    return `
      <div class="section">
        <div class="section-head">
          <h2>Gameplay Replays (.r3rec) <span class="pill ${{SM.replays_failed ? 'p-fail' : 'p-pass'}}">${{SM.replays_passed}} / ${{SM.replays_total}} passed</span></h2>
        </div>
        <div class="tbl-wrap">
          <table>
            <thead>
              <tr><th>Status</th><th>Clip</th><th>Level</th><th class="num">Frames</th><th class="num">Elapsed</th><th class="num">Assertions</th><th>Details / Notes</th></tr>
            </thead>
            <tbody>${{rows}}</tbody>
          </table>
        </div>
      </div>
    `;
  }}

  // -------------------------------------------------------------------------
  // Lightbox Viewer (Baseline | Current | Diff | Split Swipe)
  // -------------------------------------------------------------------------
  const lb = {{
    el: document.getElementById("lightbox"),
    title: document.getElementById("lb-title"),
    tabs: document.getElementById("lb-tabs"),
    stage: document.getElementById("lb-stage"),
    swipeCtrl: document.getElementById("lb-swipe-ctrl"),
    slider: document.getElementById("lb-slider"),
    foot: document.getElementById("lb-foot"),
    idx: 0,
    tab: "current",
    splitPct: 50,
  }};

  function openLightbox(idx, tab) {{
    if (!SHOT_LIST.length) return;
    lb.idx = ((idx % SHOT_LIST.length) + SHOT_LIST.length) % SHOT_LIST.length;
    lb.tab = tab || "current";
    renderLightbox();
    lb.el.classList.add("open");
  }}

  function closeLightbox() {{
    lb.el.classList.remove("open");
  }}

  function renderLightbox() {{
    const s = SHOT_LIST[lb.idx];
    if (!s) return;
    const avail = [];
    if (s.baseline_path) avail.push(["baseline", "1: Baseline"]);
    if (s.path) avail.push(["current", "2: Current"]);
    if (s.diff_path) avail.push(["diff", "3: Diff Heatmap"]);
    if (s.baseline_path && s.path) avail.push(["swipe", "4: Split Swipe"]);

    if (!avail.some(([k]) => k === lb.tab)) {{
      lb.tab = avail[0] ? avail[0][0] : "current";
    }}

    lb.title.innerHTML = `
      <span class="lvl-code">${{esc(s.level)}}</span>
      <span>${{esc(s.label)}}</span>
      <span class="pill p-dim">${{esc(s.tag)}} &middot; ${{esc(s.mode)}}</span>
      <span class="lvl-sub">(${{lb.idx + 1}} / ${{SHOT_LIST.length}})</span>
    `;

    lb.tabs.innerHTML = avail.map(([k, lbl]) =>
      `<button class="lb-btn ${{lb.tab === k ? 'active' : ''}}" data-set-tab="${{k}}">${{lbl}}</button>`
    ).join("");

    if (lb.tab === "swipe" && s.baseline_path && s.path) {{
      lb.swipeCtrl.style.display = "flex";
      lb.slider.value = String(lb.splitPct);
      lb.stage.innerHTML = `
        <div class="lb-swipe" id="lb-swipe-box">
          <img src="${{esc(s.path)}}" alt="Current">
          <div class="lb-swipe-overlay" id="lb-swipe-ov" style="clip-path: inset(0 ${{100 - lb.splitPct}}% 0 0)">
            <img src="${{esc(s.baseline_path)}}" alt="Baseline">
          </div>
          <div class="lb-swipe-line" id="lb-swipe-ln" style="left:${{lb.splitPct}}%"></div>
        </div>
      `;
    }} else {{
      lb.swipeCtrl.style.display = "none";
      const src = lb.tab === "baseline" ? s.baseline_path : (lb.tab === "diff" ? s.diff_path : s.path);
      lb.stage.innerHTML = src
        ? `<img class="lb-single" src="${{esc(src)}}" alt="${{esc(s.label)}}">`
        : `<div class="empty-note">Image unavailable</div>`;
    }}

    const d = s.diff || {{}};
    const h = s.health;
    const diffStr = d.compared
      ? `RMSE ${{fmtF(d.rmse_pct, 2)}}% &middot; MAE ${{fmtF(d.mae_pct, 2)}}% &middot; SSIM ${{fmtF(d.ssim, 4)}} &middot; p99 ${{fmtF(d.p99_diff, 1)}}/255`
      : "No baseline image";
    const healthStr = h
      ? `Luma mean ${{fmtF(h.mean_luma, 3)}} &middot; black ${{fmtF(h.pure_black_pct, 2)}}% &middot; max black patch ${{fmtF(h.largest_black_patch_pct, 2)}}% &middot; overexp ${{fmtF(h.overexposed_pct, 2)}}%`
      : "";
    lb.foot.innerHTML = `<span class="mono">${{diffStr}}</span><span class="mono">${{healthStr}}</span>`;
  }}

  lb.slider.addEventListener("input", () => {{
    lb.splitPct = Number(lb.slider.value);
    const ov = document.getElementById("lb-swipe-ov");
    const ln = document.getElementById("lb-swipe-ln");
    if (ov) ov.style.clipPath = `inset(0 ${{100 - lb.splitPct}}% 0 0)`;
    if (ln) ln.style.left = `${{lb.splitPct}}%`;
  }});

  lb.tabs.addEventListener("click", (e) => {{
    const btn = e.target.closest("[data-set-tab]");
    if (!btn) return;
    lb.tab = btn.dataset.setTab;
    renderLightbox();
  }});
  document.getElementById("lb-prev").addEventListener("click", () => openLightbox(lb.idx - 1, lb.tab));
  document.getElementById("lb-next").addEventListener("click", () => openLightbox(lb.idx + 1, lb.tab));
  document.getElementById("lb-close").addEventListener("click", closeLightbox);
  lb.el.addEventListener("click", (e) => {{ if (e.target === lb.el) closeLightbox(); }});

  document.addEventListener("keydown", (e) => {{
    if (!lb.el.classList.contains("open")) return;
    if (e.key === "Escape") closeLightbox();
    else if (e.key === "ArrowLeft") openLightbox(lb.idx - 1, lb.tab);
    else if (e.key === "ArrowRight") openLightbox(lb.idx + 1, lb.tab);
    else if (e.key === "1") {{ lb.tab = "baseline"; renderLightbox(); }}
    else if (e.key === "2") {{ lb.tab = "current"; renderLightbox(); }}
    else if (e.key === "3") {{ lb.tab = "diff"; renderLightbox(); }}
    else if (e.key === "4") {{ lb.tab = "swipe"; renderLightbox(); }}
  }});

  // -------------------------------------------------------------------------
  // Full Mount & Event Delegation
  // -------------------------------------------------------------------------
  const app = document.getElementById("app");
  function renderAll() {{
    app.innerHTML = renderHeader() + renderTriage() + renderCharts() + renderMatrixSection() + renderReplaysSection();
    wireMatrixInput();
  }}

  function refreshMatrixOnly() {{
    const tbody = document.getElementById("matrix-body");
    if (tbody) tbody.innerHTML = renderMatrixTableBody();
    document.querySelectorAll("[data-filter]").forEach(btn => {{
      btn.classList.toggle("active", btn.dataset.filter === state.filter);
    }});
    document.querySelectorAll("th[data-sort]").forEach(th => {{
      const ind = th.querySelector(".sort-ind");
      if (ind) ind.innerHTML = th.dataset.sort === state.sortCol ? (state.sortAsc ? "&#9650;" : "&#9660;") : "";
    }});
  }}

  function wireMatrixInput() {{
    const search = document.getElementById("lvl-search");
    if (search) {{
      search.addEventListener("input", () => {{
        state.search = search.value;
        refreshMatrixOnly();
      }});
    }}
  }}

  function jumpToLevel(code) {{
    state.filter = "all";
    state.search = "";
    state.expanded.add(code);
    const search = document.getElementById("lvl-search");
    if (search) search.value = "";
    refreshMatrixOnly();
    const row = document.getElementById(`lvl-${{code}}`);
    if (row) row.scrollIntoView({{ behavior: "smooth", block: "start" }});
  }}

  app.addEventListener("click", (e) => {{
    const lbEl = e.target.closest("[data-lb]");
    if (lbEl) {{
      e.preventDefault();
      e.stopPropagation();
      openLightbox(Number(lbEl.dataset.lb), lbEl.dataset.lbTab || "current");
      return;
    }}
    const jumpEl = e.target.closest("[data-jump]");
    if (jumpEl) {{
      e.preventDefault();
      jumpToLevel(jumpEl.dataset.jump);
      return;
    }}
    const fbtn = e.target.closest("[data-filter]");
    if (fbtn) {{
      state.filter = fbtn.dataset.filter;
      refreshMatrixOnly();
      return;
    }}
    const sortTh = e.target.closest("th[data-sort]");
    if (sortTh) {{
      const col = sortTh.dataset.sort;
      if (state.sortCol === col) state.sortAsc = !state.sortAsc;
      else {{ state.sortCol = col; state.sortAsc = (col === "level"); }}
      refreshMatrixOnly();
      return;
    }}
    const row = e.target.closest("tr[data-toggle]");
    if (row) {{
      const code = row.dataset.toggle;
      if (state.expanded.has(code)) state.expanded.delete(code);
      else state.expanded.add(code);
      refreshMatrixOnly();
    }}
  }});

  renderAll();
}})();
</script>
</body>
</html>
"""


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------

def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="qc_sweep.py",
        description="Remaster Havoc Layer-3 QC runner, baseline diff, perceptual image diff & HTML dashboard generator.",
    )
    parser.add_argument(
        "--levels",
        default="all",
        help="Target levels: `all` or comma-separated list (e.g. `tower_40,moor_60`). Default: all.",
    )
    parser.add_argument(
        "--mode",
        choices=("full", "sim", "gpu"),
        default="full",
        help="QC mode: `full` (--qc), `sim` (--qc-sim), or `gpu` (--qc-gpu). Default: full.",
    )
    parser.add_argument(
        "--bin",
        default=None,
        help="Path to `remaster-havoc` executable (auto-detects target/release or target/debug).",
    )
    parser.add_argument(
        "--game-dir",
        default=None,
        help="Optional Rayman 3 installation directory passed through to `--game-dir`.",
    )
    parser.add_argument(
        "--out",
        default="qc-report",
        help="Output directory for `qc_report.json`, screenshots, diff heatmaps, `index.html`, and `summary.md`. Default: qc-report.",
    )
    parser.add_argument(
        "--baseline",
        default="qc/baseline",
        help="Baseline directory containing `baseline.json` and `shots/`. Default: qc/baseline.",
    )
    parser.add_argument(
        "--replays",
        default=None,
        help="Directory containing `.r3rec` gameplay replay clips. Default: qc/replays.",
    )
    parser.add_argument(
        "--size",
        default="1280x720",
        help="Offscreen render resolution WxH (for full/gpu modes). Default: 1280x720.",
    )
    parser.add_argument(
        "--ticks",
        type=int,
        default=300,
        help="Headless simulation ticks per level (for full/sim modes). Default: 300.",
    )
    parser.add_argument(
        "--frames",
        type=int,
        default=20,
        help="Steady-state GPU benchmark frames per level (for full/gpu modes). Default: 20.",
    )
    parser.add_argument(
        "--classic",
        action="store_true",
        help="Also capture Classic 2003 comparison screenshots (`--qc-classic`).",
    )
    parser.add_argument(
        "--skip-run",
        action="store_true",
        help="Skip running the engine binary and re-analyze existing `<out>/qc_report.json`.",
    )
    parser.add_argument(
        "--update-baseline",
        action="store_true",
        help="After analysis, save `<out>/qc_report.json` and compressed screenshots into `<baseline>`.",
    )
    parser.add_argument(
        "--baseline-format",
        choices=("png", "jpg"),
        default="png",
        help="Image format used by `--update-baseline` (`png` lossless optimized, or `jpg` Q92). Default: png.",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Exit with code 2 on warnings (and 1 on failures). Default exits 1 only on hard failures.",
    )
    heavy_group = parser.add_mutually_exclusive_group()
    heavy_group.add_argument(
        "--use-heavy-run",
        action="store_true",
        help="Wrap engine invocation in `heavy-run` (automatic for gpu/full when `heavy-run` is in PATH).",
    )
    heavy_group.add_argument(
        "--no-heavy-run",
        action="store_true",
        help="Disable automatic `heavy-run` wrapping.",
    )

    args = parser.parse_args(argv)
    args.replays_explicit = args.replays is not None
    if args.replays is None:
        args.replays = "qc/replays"
    return args


def print_terminal_summary(data: dict[str, Any], out_dir: Path, baseline_updated: tuple[Path, int] | None) -> None:
    sm = data["summary"]
    meta = data["meta"]
    triage = data["triage"]

    verdict = "FAIL" if sm["has_hard_fail"] else ("WARN" if sm["has_warn"] else "PASS")
    v_col = {"PASS": "32;1", "WARN": "33;1", "FAIL": "31;1"}[verdict]

    print()
    print(_color(f"=== Remaster Havoc QC Result: {verdict} ===", v_col))
    print(
        f"  Levels:   {sm['total_levels']} total "
        f"({sm['passed']} pass, {sm['warned']} warn, {sm['failed']} fail)"
    )
    print(
        f"  Findings: {sm['engine_findings_fail']} fail, {sm['engine_findings_warn']} warn"
        + (
            f" (+{sm['new_findings']} new, -{sm['resolved_findings']} fixed)"
            if meta["has_baseline"]
            else ""
        )
    )
    print(
        f"  Perf:     {sm['perf_regressions_fail']} fail, {sm['perf_regressions_warn']} warn"
    )
    print(
        f"  Visual:   {sm['shots_changed']} changed / {sm['shots_compared']} compared "
        f"({sm['shots_visual_fail']} severe, {sm['shots_total']} captured)"
    )
    if sm["replays_total"]:
        print(
            f"  Replays:  {sm['replays_passed']} / {sm['replays_total']} passed "
            f"({sm['replays_failed']} failed)"
        )

    for r in triage["perf_regressions"][:10]:
        col = "31" if r["severity"] == "fail" else "33"
        print(_color(f"  [PERF {r['severity'].upper()}] {r['level']}: {r['message']}", col))

    for s in triage["visual_changes"][:10]:
        d = s["diff"]
        sev = d.get("visual_severity", "warn").upper()
        col = "31" if sev == "FAIL" else "35"
        print(
            _color(
                f"  [VIS {sev}] {s['level']} ({s['tag']}/{s['mode']}): "
                f"RMSE={d.get('rmse_pct', 0):.2f}% SSIM={d.get('ssim', 1):.4f} p99={d.get('p99_diff', 0):.1f}",
                col,
            )
        )

    for rp in triage["failed_replays"][:10]:
        print(_color(f"  [REPLAY FAIL] {rp['clip_path']} ({rp['level']}): {'; '.join(rp['failures'])}", "31"))

    if baseline_updated is not None:
        b_json, n_shots = baseline_updated
        print(_color(f"  Baseline updated: {b_json} ({n_shots} screenshot(s))", "32"))

    print(f"  Dashboard: {(out_dir / 'index.html').resolve()}")
    print(f"  Summary:   {(out_dir / 'summary.md').resolve()}")


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    out_dir = Path(args.out)
    baseline_dir = Path(args.baseline)

    engine_rc = 0
    if not args.skip_run:
        engine_rc = run_engine(args, out_dir)

    report_path = out_dir / "qc_report.json"
    if not report_path.is_file():
        print(
            _color(f"[error] Report JSON not found at `{report_path}`.", "31"),
            file=sys.stderr,
        )
        return engine_rc if engine_rc != 0 else 1

    try:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(_color(f"[error] Failed to read `{report_path}`: {exc}", "31"), file=sys.stderr)
        return 1

    baseline: dict[str, Any] | None = None
    baseline_json_path = baseline_dir / "baseline.json"
    if baseline_json_path.is_file():
        try:
            baseline = json.loads(baseline_json_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            print(
                _color(f"[warn] Could not parse baseline `{baseline_json_path}`: {exc}", "33"),
                file=sys.stderr,
            )

    if not HAS_PIL:
        print(
            _color("[warn] Pillow (PIL) is not installed; perceptual image diffing will be skipped.", "33"),
            file=sys.stderr,
        )

    analysis = analyze_report(report, baseline, out_dir, baseline_dir)

    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "qc_analysis.json").write_text(
        json.dumps(analysis, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    (out_dir / "summary.md").write_text(render_markdown_summary(analysis), encoding="utf-8")
    (out_dir / "index.html").write_text(render_html_dashboard(analysis), encoding="utf-8")

    baseline_updated: tuple[Path, int] | None = None
    if args.update_baseline:
        if analysis["summary"]["has_hard_fail"]:
            print(
                _color("[warn] Updating baseline even though this run contains hard FAIL items.", "33"),
                file=sys.stderr,
            )
        baseline_updated = update_baseline(
            report_path, report, out_dir, baseline_dir, baseline_format=args.baseline_format
        )

    print_terminal_summary(analysis, out_dir, baseline_updated)

    sm = analysis["summary"]
    if sm["has_hard_fail"] or engine_rc != 0:
        return 1
    if args.strict and sm["has_warn"]:
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
