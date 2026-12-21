# Packaging & Release Guide

Remaster Havoc ships as a mod/engine that installs cleanly **over an already-installed copy of Rayman 3: Hoodlum Havoc** without bundling or modifying any original game files.

## Contents

- `packaging/package-release.sh` — Builds the optimized binary, stages a clean release bundle in `dist/`, runs an automated guardrail check (verifying zero proprietary game files or personal paths exist), and creates a `.tar.gz` archive.
- `packaging/linux/install.sh` & `uninstall.sh` — Interactive and scriptable Linux installer/uninstaller supporting Steam/Proton, Lutris, Heroic, Wine, and custom directories.
- `packaging/windows/remaster-havoc.iss` — Inno Setup 6 installer script for creating `RemasterHavoc-Setup.exe` (auto-detects GOG, Ubisoft Connect, Steam, and Retail installs, strictly validates `Gamedatabin\fix.lvl` and core `.cnt` archives before proceeding, and cleanly restores backups on uninstall).
- `packaging/windows/install.ps1` & `uninstall.ps1` — Standalone Windows PowerShell installer/uninstaller for portable `.zip` releases.

---

## Building a Linux Release Archive

```sh
./packaging/package-release.sh
```

To also include a custom `rework/` pack (textures, meshes, fonts, materials — excluding `.cache/` and any proprietary files):

```sh
./packaging/package-release.sh --include-rework /path/to/rework
```

Outputs are written to `dist/`:
- `dist/remaster-havoc-<version>-linux-x86_64/` (staged folder)
- `dist/remaster-havoc-<version>-linux-x86_64.tar.gz` (distributable archive)

---

## Building the Windows Installer (`RemasterHavoc-Setup.exe`)

1. Build the Windows release binary on Windows (or via a `x86_64-pc-windows-gnu` / `msvc` toolchain):
   ```powershell
   cargo build --release --bin remaster-havoc
   ```
2. Stage the Windows payload in `dist\windows-stage\` containing:
   - `remaster-havoc.exe` (from `target\release\remaster-havoc.exe`)
   - `README.txt` (copy of `README.md`)
   - `THIRD_PARTY_LICENSES.txt`
   - `install.ps1` and `uninstall.ps1` (from `packaging\windows\`)
   - Optional: `rework\` folder (without `.cache\`)
3. Compile the Inno Setup installer with [Inno Setup 6](https://jrsoftware.org/isinfo.php):
   ```powershell
   iscc packaging\windows\remaster-havoc.iss
   ```
   The resulting `dist\RemasterHavoc-Setup-1.0.0.exe` auto-detects existing Rayman 3 installations, refuses to install into any folder missing `Gamedatabin\fix.lvl` and core archives, and installs non-destructively alongside the original game.
