# Packaging & Release Guide

Remaster Havoc ships as a native remaster engine that installs cleanly **over an already-installed copy of *Rayman 3: Hoodlum Havoc*** without bundling or modifying any original game files.

## Contents

- `install.sh` (repo root) — Universal installer entrypoint that auto-detects Linux, macOS, or Windows shells and runs the matching platform script (automatically compiling from source if no prebuilt binary is present).
- `packaging/package-release.sh` — Builds the optimized release binary, stages a clean bundle in `dist/` (including `recomplauncher.json` beside the executable for RecompLauncher support), runs an automated ship-safety audit (confirming zero proprietary Rayman 3 files exist), and creates a `.tar.gz` archive on both Linux and macOS.
- `packaging/package-macos-app.sh` — Packages a self-contained, ad-hoc code-signed `Remaster Havoc.app` bundle with `recomplauncher.json` directly beside it inside `dist/remaster-havoc-<version>-macos-<arch>.zip` (required by RecompLauncher on macOS and directly draggable to `/Applications`).
- `packaging/package-appimage.sh` — Builds a portable Type-2 SquashFS Linux `.AppImage` (`dist/Remaster_Havoc-<version>-<arch>.AppImage`) with embedded AppImageUpdate metadata (`appimagetool -u`) and matching `.AppImage.zsync` delta sidecar, bundled XKB/X11 fallback libraries (loaded only when missing on the host), validated AppStream metainfo, `recomplauncher.json` at the AppDir root, and an `AppRun` entrypoint that runs unpacked cleanly inside RecompLauncher without FUSE.
- `packaging/linux/install.sh` & `uninstall.sh` — Interactive and scriptable Linux installer/uninstaller supporting Steam/Proton, Lutris, Heroic (native & Flatpak), Bottles (native & Flatpak), Wine, and custom directories.
- `packaging/macos/install.sh` & `uninstall.sh` — Interactive and scriptable macOS installer/uninstaller supporting CrossOver, Whisky, Heroic, Wine, `/Applications`, and custom directories, creating `~/Applications/Remaster Havoc.app` and `~/.local/bin/remaster-havoc`.
- `packaging/windows/install.ps1` & `uninstall.ps1` — Standalone Windows PowerShell installer/uninstaller supporting both portable `.zip` releases and source checkouts (via `-Build`).
- `packaging/windows/remaster-havoc.iss` — Inno Setup 6 installer script for creating `RemasterHavoc-Setup-1.16.1.exe` (auto-detects GOG, Ubisoft Connect, Steam, and Retail installs, validates `Gamedatabin\fix.lvl` and core `.cnt` archives, and cleanly restores backups on uninstall).

---

## Building a Linux or macOS Release Archive

```sh
./packaging/package-release.sh
```

To build for a specific Rust target triple (for example universal / Intel macOS cross-builds):

```sh
./packaging/package-release.sh --target x86_64-apple-darwin
```

To also bundle a custom `rework/` pack (textures, meshes, fonts, materials — automatically excluding `.cache/` and any proprietary files):

```sh
./packaging/package-release.sh --include-rework /path/to/rework
```

Outputs are written to `dist/`:
- `dist/remaster-havoc-<version>-<os>-<arch>/` (staged folder)
- `dist/remaster-havoc-<version>-<os>-<arch>.tar.gz` (distributable archive)

---

## Building the Linux AppImage (with AppImageUpdate `.zsync`)

Install the `zsync` package (which provides `zsyncmake`) alongside the X11/XKB development and runtime libraries so `appimagetool -u` can embed GitHub Releases update information and generate the `.zsync` delta file:

```sh
sudo apt-get install -y zsync desktop-file-utils appstream
./packaging/package-appimage.sh
```

Outputs are written to `dist/`:
- `dist/Remaster_Havoc-<version>-<arch>.AppImage` (with embedded `.upd_info`: `gh-releases-zsync|JaChriCaeTob|remaster-havoc|latest|Remaster_Havoc-*-<arch>.AppImage.zsync`)
- `dist/Remaster_Havoc-<version>-<arch>.AppImage.zsync` (published alongside the `.AppImage` on GitHub Releases for delta updates via AppImageUpdate, Gear Lever, AM, etc.)

Useful flags:
- `--skip-build` — Package an already-compiled release binary.
- `--require-update-info` — Fail fast if `zsyncmake` is missing or `.upd_info` / `.zsync` verification fails (enabled in CI).
- `--no-update-info` — Skip embedding update metadata and `.zsync` generation for offline local builds without `zsync`.

---

## Building the Windows Installer (`RemasterHavoc-Setup-1.16.1.exe`)

1. Build the Windows release binary on Windows (or via an `x86_64-pc-windows-msvc` / `gnu` toolchain):
   ```powershell
   cargo build --release --bin remaster-havoc
   ```
2. Stage the Windows payload in `dist\windows-stage\` containing:
   - `remaster-havoc.exe` (from `target\release\remaster-havoc.exe`)
   - `recomplauncher.json` (RecompLauncher manifest — included automatically in every release archive)
   - `README.txt` (copy of `README.md`)
   - `THIRD_PARTY_LICENSES.txt`
   - `install.ps1` and `uninstall.ps1` (from `packaging\windows\`)
   - Optional: `rework\` folder (without `.cache\`)
3. Compile the Inno Setup installer with [Inno Setup 6](https://jrsoftware.org/isinfo.php):
   ```powershell
   iscc packaging\windows\remaster-havoc.iss
   ```
   The resulting `dist\RemasterHavoc-Setup-1.16.1.exe` auto-detects existing Rayman 3 installations, refuses to install into any folder missing `Gamedatabin\fix.lvl` and core archives, and installs non-destructively alongside the original game.

---

## Automated GitHub Releases

Pushing a version tag (`git tag v1.16.1 && git push origin v1.16.1`) triggers [`.github/workflows/release.yml`](../.github/workflows/release.yml), which builds and publishes verified archives for:
- Linux (`x86_64` — portable `.AppImage` + `.AppImage.zsync` + `.tar.gz`)
- macOS (`arm64` Apple Silicon & `x86_64` Intel)
- Windows (`x86_64` — portable `.zip` + Inno Setup `.exe`)
