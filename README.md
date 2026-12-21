# Remaster Havoc

**A native modern remaster engine for *Rayman 3: Hoodlum Havoc*.**

Remaster Havoc installs cleanly alongside your existing PC copy of *Rayman 3: Hoodlum Havoc* and runs the entire 9-world campaign natively with modern widescreen rendering, real-time lighting, PBR materials, 3D positional audio, full controller support, and instant switching back to Classic 2003 visuals at any time.

> **Pre-installed game required:** Remaster Havoc contains **no** original Rayman 3 assets. You must already have a legally owned PC installation of *Rayman 3: Hoodlum Havoc* (GOG, Ubisoft Connect, Steam, or Retail) on your system. Original game files are read-only and never modified.

---

## Features

- **Full 9-World Campaign Playable Start to Finish** — Persistent multi-slot saves (3 slots), world & stage replay, auto-saving at transitions, score/combo/cage tracking, and Bink (`.bik`) video cutscenes.
- **Remastered Visuals + Instant Classic 2003 Toggle (`F1`)** — Refractive water with dynamic ripples & splashes, wind-swept foliage and cloth simulation, real-time dynamic lights and character shadows, modern PBR materials, volumetric effects, bloom & tone mapping, and optional NVIDIA DLSS / DLAA (with native 4× MSAA fallback). Press **`F1`** at any time to morph smoothly between Remastered and authentic 2003 graphics.
- **Native Widescreen HUD & Multi-Language Support** — Crisp scaling UI across 16:9, 16:10, and ultrawide displays with English, Français, Español, Italiano, and Deutsch menus, subtitles, and spoken dialogue.
- **Full Controller & Keyboard/Mouse Support** — Automatic PlayStation, Xbox, and Nintendo button prompts, modern non-inverted 360° orbit camera, analog tiptoe sneaking, first-person Look Mode with zoom, and hot-plug USB/Bluetooth controller support.
- **Photo Mode (`F2`) & Pause Cheats** — Freeze-frame free camera with adjustable FOV, Bokeh Depth of Field, custom sun angle, and PNG capture (`F12`), plus an in-game Cheats menu (God Mode, One-Hit Kill, Infinite Suit Time, Super Jump, Infinite Helicopter, Super Speed, Instant Max Charge Fist, Suit Equip, and more).
- **Live Modding & Rework Studio** — Drop custom HD PNG textures, `.obj` mesh overrides, or TrueType/OpenType fonts into the `rework/` folder with hot reloading and built-in **Extras → Texture Studio / Level Explorer / Custom Fonts**.

---

## Requirements

- **Pre-installed PC copy of *Rayman 3: Hoodlum Havoc*** (GOG, Ubisoft Connect, Steam, or Retail) with `Gamedatabin` (`fix.lvl`, `tex32_1.cnt`, `tex32_2.cnt`, `vignette.cnt`).
- **GPU** with Vulkan 1.2 or DirectX 12 support.
- **Optional:** `ffmpeg` and `ffprobe` on `PATH` for pre-rendered `.bik` video cutscenes.
- **Optional:** NVIDIA DLSS runtime (`libnvidia-ngx-dlss.so*` on Linux) for DLSS / DLAA upscaling; automatically falls back to native 4× MSAA when unavailable.

---

## Installing Over an Existing Rayman 3 Copy

Remaster Havoc is designed to install directly into your existing Rayman 3 directory without altering or deleting any original game files. When installed inside the game folder, `Gamedatabin` is detected automatically on launch.

### Windows

**Option A — Windows Installer (`.exe`):**
1. Ensure *Rayman 3: Hoodlum Havoc* is already installed.
2. Run `RemasterHavoc-Setup.exe`.
3. Confirm or browse to your existing Rayman 3 installation folder (for example `C:\GOG Games\Rayman 3`). The installer verifies `Gamedatabin\fix.lvl` before continuing.
4. Launch **Rayman 3 — Remaster Havoc** from the Desktop or Start Menu shortcut.

**Option B — Portable Release (`.zip`):**
1. Extract the release zip and run `install.ps1` (right-click → *Run with PowerShell*, or run from a PowerShell terminal):
   ```powershell
   .\install.ps1
   ```
2. The script auto-detects your installed Rayman 3 folder, validates the original files, installs Remaster Havoc alongside them, and creates shortcuts.
3. To uninstall and restore a clean vanilla installation at any time, run `uninstall.ps1` inside the game folder.

### Linux (Steam / Proton, Lutris, Heroic, Wine)

1. Extract the Linux release archive and run the installer:
   ```sh
   ./install.sh
   ```
   You can also pass your Rayman 3 installation folder explicitly:
   ```sh
   ./install.sh --game-dir "/path/to/Rayman 3"
   ```
2. The installer verifies your existing `Gamedatabin` files, copies Remaster Havoc alongside them, and creates an application menu entry plus `~/.local/bin/remaster-havoc`.
3. To uninstall cleanly at any time, run `./uninstall-remaster-havoc.sh` from your Rayman 3 folder (or `./uninstall.sh --game-dir "/path/to/Rayman 3"`).

> You can also change or browse for your Rayman 3 folder at any time inside the app via **Options → Game Folder** (or override via `R3_DATA=/path/to/Gamedatabin` or `--game-dir <path>`).

---

## Controls

| Action | Keyboard & Mouse | PlayStation | Xbox |
| --- | --- | --- | --- |
| Move / Sneak | `W A S D` · `Alt` sneak | Left Stick (tilt lightly to sneak) | Left Stick (tilt lightly to sneak) |
| Camera & Zoom | Mouse · Scroll wheel | Right Stick · `R3` recenter | Right Stick · `R3` recenter |
| Jump / Helicopter | `Space` | Cross | `A` |
| Shoot / Charge Fist | Left Click / `K` | Square | `X` |
| Strafe / Lock-on / Align | Right Click / `Shift` | `R1` / `R2` | `RB` / `RT` |
| Crouch / Roll / Dive | `C` / `Ctrl` | `L1` / `L2` | `LB` / `LT` |
| Grimace (Black Lums) | `G` / `V` | Circle | `B` |
| Shock Rocket / Boost | Mouse or `W A S D` · Hold Left Click | Left/Right Stick · Hold Square | Left/Right Stick · Hold `X` |
| First-Person Look & Zoom | Middle Click (or max scroll zoom) + Scroll | Triangle · `L1`/`R1` zoom | `Y` · `LB`/`RB` zoom |
| Skip Cutscene | `Enter` / `Tab` | Cross | `A` |
| Classic ↔ Remastered Graphics | `F1` | — | — |
| Photo Mode | `F2` (`H` hide UI, `F12` save PNG) | Create / Select | View / Select |
| Framerate Counter | `F3` | — | — |
| Pause Menu | `Esc` | Options / Start | Menu / Start |

---

## Modding & Rework Packs

Custom assets live in the **Mods & Rework Folder** (automatically loaded from a `rework/` folder next to the executable if present, otherwise in your per-user app data directory, configurable under **Options → Game Folder**):

```text
rework/
  textures/<archive_path>.png     Replaces textures from tex32_1.cnt / tex32_2.cnt
  vignettes/<archive_path>.png    Replaces loading screens from vignette.cnt
  meshes/<category>/*.obj         Reworked 3D mesh overrides (Modern mode)
  fonts/<role>.ttf | .otf         Replaces UI / HUD / title fonts live
  text.toml                       Custom generated title-texture overrides
  materials.toml                  Custom PBR / water / foliage material rules
```

Open **Extras → Texture Studio** to export original textures as PNG templates, compare Reworked vs. Original live, or edit generated title text.

---

## Building From Source

Requires a current stable Rust toolchain (`rustc` + `cargo`):

```sh
cargo build --release --bin remaster-havoc
```

Run the test suite:

```sh
cargo test --release --workspace
```

For release packaging and building the Windows Inno Setup installer, see [`packaging/README.md`](packaging/README.md).

---

## Legal

*Rayman* and *Rayman 3: Hoodlum Havoc* are trademarks of Ubisoft Entertainment. Remaster Havoc is an independent, non-commercial community project not affiliated with Ubisoft. It distributes no copyrighted game assets and operates strictly with a pre-installed copy of the game you already own. See [`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt) for bundled font and dependency licenses.
