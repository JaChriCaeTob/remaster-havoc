# Remaster Havoc — Agent & Contributor Guidelines

## 1. AAA 3D Asset & Material Standard (Mandatory)

Read [`docs/MODELING_STANDARD.md`](docs/MODELING_STANDARD.md) before creating, editing, or reworking any 3D model or prop material.

**Non-negotiable rules:**
- **Quality Benchmark:** Every reworked prop must match or exceed our **Knaaren Bronze Gong / Torpedo / Storm Lantern / Funkyboard / Organic Mushroom Vortex Screw** bar — rich silhouettes, physically-based materials with authentic surface imperfections, crisp baked depth, and zero "cheap / blocky / Roblox-like" primitives.
- **Bake Detail, Keep Geometry Lean:** Sculpt rich 3D detail (rivets, bolts, bevels, wood planks, engravings, louvers, mushroom *Lamellen*, surface wear) on a High-Poly mesh in **Blender 5.3 + Cycles** and bake **2048→1024 DirectX (`NEG_Y`) tangent-space normal + 32-sample raytraced AO + MaterialCraft PBR (albedo, metallic, roughness)** onto a lean **700–3,000 tri** low-poly mesh with clean, non-overlapping Blender `vt` UVs.
- **Characters vs. Props:** Keep authentic 2003 Ubisoft meshes for characters and enemies (upgraded with runtime PBR, smoothing, skin SSS, fabric sheen, metal wear). Remodel **inorganic enemy/boss gear, weapons, world props, vehicles, and small critters** (Matuvu, Tribelle, Black Lum) in full 3D.
- **Mandatory Visual Self-Critique:** Always inspect BOTH **Cycles AgX studio renders of the baked low-poly mesh** AND **live Vulkan Dev Playground renders** before accepting any asset. Verify baked `*_pbr.png` channel min/max/unique values (normal, metallic, roughness) are non-degenerate.
- **Shader Guard:** Always keep `emissive_boost >= 0.5` on `ModernLook::PbrCharacter` props (`<= 0.001` is reserved as an internal shader sentinel in `level.wgsl`).
- **100% Toggleable:** Every reworked prop must revert cleanly to the original 2003 mesh when **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

---

## 2. Build, Test & Verification Rules

- **Vulkan GPU tests:** Always run `remaster-havoc` tests single-threaded to avoid Vulkan device contention:
  ```sh
  cargo test --release -p r3-data
  cargo test --release -p r3-sim
  cargo test --release -p remaster-havoc -- --test-threads=1
  ```
- **Windows cross-compile check:**
  ```sh
  cargo check --target x86_64-pc-windows-msvc --workspace
  ```
- **Shader/Asset Prewarm:** Register new embedded mesh/texture modules in `crates/remaster-havoc/src/render/mod.rs` (`prewarm()`) and keep the on-disk `wgpu::PipelineCache` working cleanly so level transitions stay hitch-free.
- **No Proprietary Assets:** Never commit or package any original Rayman 3 `.lvl`, `.ptr`, `.cnt`, `.gf`, `.bik`, `.hos`, `.hst`, `.hxc`, or `Rayman3.exe` files.

---

## 3. Releases, Packaging & RecompLauncher

- Every tagged release (`vX.Y.Z`) must update version metadata consistently across:
  - `Cargo.toml` (`workspace.package.version`)
  - `CHANGELOG.md` and `crates/remaster-havoc/src/changelog.rs`
  - `README.md` (`Highlights (vX.Y.Z)` and archive filename examples — keep `<h1 align="center">Remaster Havoc</h1>` intact for AppImageHub!)
  - Packaging manifests/scripts (`packaging/README.md`, `packaging/windows/remaster-havoc.iss`, `.github/ISSUE_TEMPLATE/bug_report.yml`)
- **Linux AppImage (`packaging/package-appimage.sh`):**
  - Output name must follow AppImageHub conventions: `Remaster_Havoc-<version>-<arch>.AppImage` (no `-linux-` token).
  - Keep `recomplauncher.json` at the AppDir root, AppStream metainfo under `packaging/linux/io.github.jachricaetob.remaster_havoc.appdata.xml`, and XKB/X11 fallback libraries under `usr/lib/fallback/` loaded only when absent on the host.
- **Never commit `dist/`** build artifacts.
