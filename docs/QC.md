# Remaster Havoc — Quality Control (QC) & Regression Pipeline Guide

Remaster Havoc ships a 4-layer automated QC pipeline that audits simulation correctness, Vulkan GPU performance, visual regressions, and deterministic gameplay replays across all levels before every merge and release.

---

## 1. Architecture Overview (4 Layers)

| Layer | Component | What It Checks | Typical Runtime |
| :--- | :--- | :--- | :--- |
| **Layer 1** | **Headless Sim Audit** (`--qc-sim`) | Level loading, 300-tick `r3-sim` stability, void-falls, NaN/stretched actors, expected vs. found collectibles (Cages, Matuvus, Tribelles, Secrets), degenerate climb surfaces, audio bank/spam/unresolved event health, POI discovery. | ~5–15 s (CPU only) |
| **Layer 2** | **Headless Vulkan GPU & Visual Health** (`--qc-gpu`, combined in `--qc`) | Offscreen Vulkan rendering across spawn + discovered POIs, triangle/draw/VRAM budgets, CPU update/encode ms, GPU mean/p50/p95 ms, 13-stage Vulkan hardware timestamp breakdown, per-shot luminance/black-patch/overexposure health, optional Classic 2003 capture (`--qc-classic`). | ~1–3 min (all levels) |
| **Layer 3** | **Baseline Diff, Perceptual Image Diff & Triage Dashboard** (`tools/qc_sweep.py`) | Compares every level against `qc/baseline/` (triangles, GPU p95, load time, VRAM, `[NEW]`/`[FIXED]` findings), runs MAE/RMSE/8×8 SSIM/p99 local image diffing, generates magenta/yellow amplified diff heatmaps, and builds an offline HTML dashboard (`index.html`) + Markdown summary (`summary.md`). | ~2–8 s post-processing |
| **Layer 4** | **Deterministic Gameplay Replays** (`--record`, `F10`, `--replay`, `.r3rec`) | Records exact per-frame inputs into human-editable `.r3rec` clips and replays them headlessly with physics/position/collectible/trigger assertions so tricky gameplay sequences never regress. | ~20–100 ms per clip |

---

## 2. Quickstart Commands

Build a release binary first (`cargo build --release`). `tools/qc_sweep.py` auto-detects `./target/release/remaster-havoc` (falling back to `./target/debug/remaster-havoc`) and automatically wraps `full` / `gpu` sweeps in `heavy-run --class gpu` when `heavy-run` is on `PATH` (override with `--no-heavy-run`).

### Recommended Wrapper (`tools/qc_sweep.py`)

```bash
# Full 4-layer QC sweep across all levels (Sim + Vulkan GPU + Replays + Diff + HTML Dashboard)
./tools/qc_sweep.py

# Fast sweep on specific levels while iterating on a prop, shader, or boss fight
./tools/qc_sweep.py --levels tower_40,moor_60,wood_11

# CPU-only Layer 1 simulation & replay sweep (no Vulkan GPU required)
./tools/qc_sweep.py --mode sim

# GPU-only Layer 2 profiling + visual diff sweep (also capture Classic 2003 shots)
./tools/qc_sweep.py --mode gpu --levels tower_40 --classic

# Re-analyze & re-render HTML/Markdown dashboard from an existing qc_report.json (instant)
./tools/qc_sweep.py --skip-run --out qc-report

# Strict mode for CI / pre-release gates (exit 1 on FAIL, exit 2 on WARN)
./tools/qc_sweep.py --strict

# Accept current run as the new baseline (saves baseline.json + compressed shots)
./tools/qc_sweep.py --update-baseline
# Or promote an already-inspected report without re-running the engine:
./tools/qc_sweep.py --skip-run --update-baseline
```

### Direct Engine CLI Flags (`remaster-havoc`)

You can also invoke the engine binary directly when scripting or debugging:

```bash
# Full QC (Layer 1 Sim + Layer 2 GPU + Replays)
./target/release/remaster-havoc --qc all --qc-out qc-report

# Targeted levels with custom resolution, tick count, GPU frames, and Classic shots
./target/release/remaster-havoc --qc tower_40,moor_60 \
  --qc-out qc-report \
  --size 1280x720 \
  --qc-ticks 300 \
  --qc-frames 20 \
  --qc-classic \
  --qc-replays qc/replays

# Layer 1 Sim-only audit (fast, headless CPU)
./target/release/remaster-havoc --qc-sim all --qc-out qc-report-sim

# Layer 2 GPU-only audit (offscreen Vulkan)
./target/release/remaster-havoc --qc-gpu tower_40 --qc-out qc-report-gpu --size 1280x720

# Explicitly pass Rayman 3 game data path if not auto-detected
./tools/qc_sweep.py --game-dir "/path/to/Rayman 3"
```

### All `tools/qc_sweep.py` Options

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--levels <all\|a,b>` | `all` | Target all levels or a comma-separated list of level codes. |
| `--mode <full\|sim\|gpu>` | `full` | Maps to `--qc`, `--qc-sim`, or `--qc-gpu`. |
| `--bin <path>` | auto-detect | Path to `remaster-havoc` binary. |
| `--game-dir <path>` | auto-detect | Passed through to engine `--game-dir`. |
| `--out <dir>` | `qc-report` | Directory for `qc_report.json`, `shots/`, `diffs/`, `index.html`, `summary.md`. |
| `--baseline <dir>` | `qc/baseline` | Directory containing `baseline.json` and `shots/`. |
| `--replays <dir>` | `qc/replays` | Directory of `.r3rec` clips passed to `--qc-replays`. |
| `--size <WxH>` | `1280x720` | Offscreen capture resolution (`full`/`gpu`). |
| `--ticks <N>` | `300` | Simulation ticks per level (`full`/`sim`). |
| `--frames <N>` | `20` | Steady-state GPU benchmark frames per level (`full`/`gpu`). |
| `--classic` | off | Also capture Classic 2003 comparison screenshots (`--qc-classic`). |
| `--skip-run` | off | Skip launching `remaster-havoc`; re-run baseline diffing and dashboard generation on `<out>/qc_report.json`. |
| `--update-baseline` | off | Copy `<out>/qc_report.json` to `<baseline>/baseline.json` and save compressed screenshots to `<baseline>/shots/`. |
| `--baseline-format <png\|jpg>` | `png` | Baseline shot format (`png` lossless level-9 avoids compression noise; `jpg` Q92 saves disk space). |
| `--strict` | off | Exit `2` on warnings and `1` on failures (default exits `1` only on hard failures or perf/visual `FAIL` regressions). |
| `--use-heavy-run` / `--no-heavy-run` | auto | Auto-wraps `full`/`gpu` in `heavy-run --class gpu` when available; `--no-heavy-run` disables it. |

---

## 3. Recording & Replaying Gameplay Clips (`.r3rec`)

Gameplay clips turn flaky bug reports ("Rayman clips through the climb wall in `tower_40`", "the cage trigger doesn't fire") into permanent, millisecond-fast regression tests.

### Option A: Live Quick-Record Hotkey (`F10`) Mid-Level

While playing any level normally in Remaster Havoc:

1. Walk to the spot just before the mechanic you want to test (e.g., a climbable wall, boss attack, moving platform, or puzzle trigger).
2. Press **`F10`** to start recording (`F5` Quicksave / `F9` Quickload stay untouched) — the engine snapshots the starting level/state and records deterministic per-frame inputs (a pulsing `REC` badge appears on the HUD).
3. Perform the action cleanly (climbing, jumping, punching a cage, triggering a cutscene, etc.).
4. Press **`F10`** again to stop and save the `.r3rec` clip (the HUD / log prints the exact saved path).
5. Move the saved clip into `qc/replays/<descriptive_name>.r3rec` to include it in every QC sweep!

### Option B: CLI Recording (`--record`)

Start directly into a level with recording active from frame 0:

```bash
./target/release/remaster-havoc --view tower_40 --record qc/replays/tower40_climb.r3rec
```

Quit the level (or press `F10`) when finished to flush the `.r3rec` file.

### Replaying Clips (`--replay`)

Run a single clip or an entire folder headlessly to verify all assertions pass:

```bash
# Run a single clip
./target/release/remaster-havoc --replay qc/replays/tower40_climb.r3rec

# Run all clips in qc/replays/ as part of a full QC sweep
./tools/qc_sweep.py --replays qc/replays
```

### Editing Assertions Inside `.r3rec`

`.r3rec` files are human-readable JSON containing clip metadata, starting snapshot/level info, per-frame input samples, and an `assertions` array evaluated during/after playback. After recording a clip, open it in any text editor and refine or add assertions to lock down the exact invariant you care about:

```json
{
  "format": 1,
  "level": "tower_40",
  "description": "Climb wall ascent without falling into void or stalling",
  "assertions": [
    { "kind": "no_void_fall" },
    { "kind": "no_nan_actors" },
    { "kind": "final_pos_near", "pos": [12.4, -8.2, 44.0], "radius": 2.5 },
    { "kind": "min_z", "z": 40.0 }
  ]
}
```

**Best practices for `.r3rec` clips:**
- Keep clips focused and short (**3–15 seconds / 180–900 frames**) so the entire replay suite runs in under a second.
- Name files clearly: `<level>_<mechanic>.r3rec` (e.g., `tower40_climb.r3rec`, `moor60_cage_trigger.r3rec`).
- Give spatial assertions a small tolerance (`radius` ~1.5–3.0 units) unless testing exact sub-unit alignment.
- Re-run `--replay <clip.r3rec>` right after editing assertions to confirm the clip passes cleanly before committing.

---

## 4. Regression & Perceptual Diff Thresholds

When `qc/baseline/baseline.json` and `qc/baseline/shots/` exist, `tools/qc_sweep.py` evaluates every level against these thresholds:

### Performance & Memory Budgets

| Metric | `WARN` Threshold | `FAIL` Threshold |
| :--- | :--- | :--- |
| **Triangles** | `>+15%` vs. baseline | `>+35%` vs. baseline |
| **GPU p95 Frame Time** | `>+1.5 ms` **AND** `>+18%` | `>+3.5 ms` **AND** `>+35%` |
| **Load Time** | `>+600 ms` **AND** `>+35%` | — |
| **VRAM Usage** | `>+80 MB` **AND** `>+20%` | — |
| **Engine Findings** | Any new `warn` finding (`[NEW]`) | Any `fail` finding or `warn -> fail` escalation (`[NEW/ESCALATED]`) |

### Perceptual Visual Diff

Every captured screenshot is matched against `qc/baseline/shots/<filename>` (supports `.png`, `.jpg`, `.jpeg`, `.webp`):

- **MAE (%)**: Mean absolute RGB channel difference across the whole frame.
- **RMSE (%)**: Root-mean-square RGB difference (penalizes localized high-contrast errors more than MAE).
- **8×8 Block SSIM (`0..1`)**: Structural similarity averaged over 8×8 luminance blocks (catches blur, missing normal detail, contrast shifts, and geometry distortion).
- **99th-Percentile Local Diff (`p99_diff`, `0..255`)**: Computed on 4×4 box-averaged max-channel deltas — suppresses 1px FXAA edge shimmer while catching small localized regressions (a broken eye, shield, cobweb, or missing prop texture) even when 95% of the frame is unchanged.

| Verdict | Condition | Action |
| :--- | :--- | :--- |
| **Unchanged (`PASS`)** | `rmse_pct <= 2.0` AND `ssim >= 0.96` AND `p99_diff <= 18.0` | Hidden from Triage so you never waste time reviewing identical frames. |
| **Visual Changed (`WARN`)** | `rmse_pct > 2.0` OR `ssim < 0.96` OR `p99_diff > 18.0` | Generates glowing magenta/yellow amplified heatmap (`diffs/*.png`) and promotes to **Needs Your Eyes First**. |
| **Severe Visual Breakage (`FAIL`)** | `rmse_pct > 15.0` OR `ssim < 0.70` | Fails the sweep (exit `1`) even without `--strict` (catches black frames, broken shaders, blown-out renders). |

---

## 5. Reading the HTML Triage Dashboard (`qc-report/index.html`)

Open `qc-report/index.html` in any browser — it is **100% self-contained and offline** (zero external scripts or CDNs, and baseline reference images are copied into `qc-report/baseline_ref/` so the folder can be zipped or archived as a CI artifact).

1. **Header & KPI Cards:** Instant verdict pill (`PASS` / `WARN` / `FAIL`), GPU & resolution metadata, level pass/warn/fail counts, `[NEW]` / `[FIXED]` finding deltas, perf regressions, visually changed shots, and replay pass/fail count.
2. **Needs Your Eyes First (Top-Priority Triage):**
   - **Flagged Engine Findings:** Only levels with warnings/failures; brand-new regressions are tagged **`[NEW]`** or **`[NEW/ESCALATED]`** with world coordinates.
   - **Performance & Poly Budget Regressions:** Exact Baseline -> Current deltas sorted worst-first.
   - **Failed Gameplay Replays:** Clip path, assertion counts, and failure reasons.
   - **Visually Changed Screenshots (3-Column Viewer):** Side-by-side **Baseline | Current | Amplified Diff Heatmap**. Click any image to open the full-screen Lightbox:
     - Keys **`1`** (Baseline), **`2`** (Current), **`3`** (Diff Heatmap), **`4`** (Interactive Split-Wipe Slider)
     - Keys **`←` / `→`** to step across screenshots, **`Esc`** to close
3. **Top-10 Heaviest Levels Charts:** Horizontal bars for **GPU p95 Frame Time** (with a subtle 16.67 ms / 60 FPS reference marker) and **Triangle Count** (or Pure Sim µs & Actor Count in `--mode sim`). Click any bar to jump straight to that level in the matrix.
4. **All-Levels Matrix:** Instant search (level code, title, world, or finding text), filter pills (`All / Fail / Warn / Changed / Perf Reg / Pass`), and sortable columns. **Click any row** to expand:
   - Full **Sim Audit** (actors, void/NaN/stretched checks, climb surfaces, collectibles found vs. expected, audio spam/missing banks)
   - **13-Stage GPU Breakdown** stacked bar + per-pass mean/p95 µs table
   - Level findings + resolved **`[FIXED]`** findings
   - Complete **POI Screenshot Gallery** (including Classic 2003 pairs when `--classic` was enabled)
5. **Markdown Summary (`qc-report/summary.md`):** Compact tables ready to paste directly into PR descriptions or release notes.

---

## 6. Updating Baselines (`--update-baseline`)

Update the baseline **only after** you have opened `qc-report/index.html` and confirmed every visual or performance change is intentional (e.g., an upgraded 3D prop, improved lighting/shadows, or an optimization pass):

```bash
# 1. Run full sweep and inspect qc-report/index.html
./tools/qc_sweep.py

# 2. If every flagged visual/perf delta is expected and approved, promote to baseline:
./tools/qc_sweep.py --skip-run --update-baseline
```

> **Note:** Never commit proprietary Rayman 3 assets (`.lvl`, `.ptr`, `.cnt`, `.gf`, etc.). Keep `qc-report/` output folders out of git; only commit curated `.r3rec` clips (and optionally `qc/baseline/baseline.json` if tracking perf baselines in-repo).

---

## 7. Pre-Release Workflow Checklist

Run this sequence before tagging any `vX.Y.Z` release:

- [ ] **Unit & integration tests green:**
  ```bash
  cargo test --release -p r3-data
  cargo test --release -p r3-sim
  cargo test --release -p remaster-havoc -- --test-threads=1
  cargo check --target x86_64-pc-windows-msvc --workspace
  ```
- [ ] **Build release binary:**
  ```bash
  cargo build --release
  ```
- [ ] **Run full QC sweep across all levels + replays:**
  ```bash
  ./tools/qc_sweep.py --levels all --strict
  ```
- [ ] **Review `qc-report/index.html` ("Needs Your Eyes First"):**
  - Zero hard `FAIL` levels, zero `[NEW]` sim/audio/trigger errors, zero failed `.r3rec` replays.
  - Every `WARN` perf delta is understood and within acceptable frame-time/VRAM budgets.
  - Every visually changed screenshot has been inspected in the 3-column / split-wipe lightbox (and verified against Classic 2003 with `--classic` for reworked props).
- [ ] **Promote approved release baseline:**
  ```bash
  ./tools/qc_sweep.py --skip-run --update-baseline
  ```
- [ ] **Archive `qc-report/summary.md`** into the release PR / notes for traceability.
