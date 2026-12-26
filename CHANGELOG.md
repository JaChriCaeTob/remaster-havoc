# Changelog

All notable changes to **Remaster Havoc** are documented here and displayed inside the game's Main Menu and **Version History** screen.

## [1.4.0] — 2026-12-26 — Reworked 3D PBR Models, MaterialCraft Weathering & Dev Playground

### Added
- **Optional Reworked 3D PBR Models (`Updated Models` / hotkey `M`)** — First wave of single-draw-call Sculta + MaterialCraft PBR models, cleanly toggleable back to authentic 2003 meshes at any time:
  - **Shock Rocket (Flying & 6-Part Cutscene)** — Aero-turned fuselage, 4-bone flight rigging, 6-part Rayman pickup transformation clamshells, baked 3D normal-mapped rivets, recessed glowing cyan louver intake vents, concentric HDR afterburner core, and MaterialCraft battle scratches & seam rust on metal parts.
  - **Laser-Washing Powder Conserve Cans (All 5 Colors + Open-Lid)** — Authentic flared-skirt conserve tin silhouette with stamped concentric corrugated lids, condensation droplets, glowing interior powder vortex, stitched-grin face medallions, and MaterialCraft tinplate scratches & groove rust.
  - **Hoodlum Factory Roundflask Shipping Crate (`factory/box.gf`)** — Mortised oak corner posts & rails, 8 forged dark-iron 3-way corner reinforcement brackets with carriage bolts, smoothly worn board edges, solid floorboards, and 44 densely packed 3D wicker-wrapped plum-juice flasks with cork stoppers.
- **Dev Playground Model Showcase & Dedicated Dev Menu** — New **Dev** section in the Main Menu and Pause Settings housing the Texture/Mesh Rework Studio, Custom Fonts, and a BeamNG-style metric inspection arena lining up 24+ recurring Rayman 3 models in numbered bays.

### Improved
- **MaterialCraft PBR Authoring Pipeline** — Authored dedicated MaterialCraft PBR graphs (`crate_wood`, `crate_wicker`, `crate_cork`, `crate_glass`, `metal_weathered`) with proper 16-bit channel extraction and aspect-correct UV projection for crisp micro-detail at high performance.
- **Static `PbrCharacter` Shading** — Extended static level geometry to support full tangent-space normal + metallic/roughness PBR shading matching character models.

### Fixed
- **Heart of the World (`menu_00`) DJ Beat Sync** — Matched `MENU_00.HXC` RIFF `cue ` beat intervals and normalized `Mic_mDJ`'s 8-beat bar seed so dancing Teensies & Turtles stay in sync with the music.

---

## [1.3.1] — 2026-12-23 — Stat Popups, Volumetric Sanctuary FX & Collision Fixes

### Added
- **Live In-Game Stat-Update Popups** — Animated slide-in toast notifications whenever you break a Teensie Cage, spot a Matuvu, discover a Secret, or collect a Tribelle, showing live stage and campaign progress counters (with smart coalescing and clean stacking).

### Improved
- **3D Volumetric Stardust & Cosmic Shimmer (`menu_00` & Oversized Sparkle Fields)** — Replaced flat blurry 2D yellow/violet sparkle sprite-sheet cards (including the Heart of the World sanctuary ring and secret spiral slide in `menu_00`, plus wide stardust fields in `ship_map`) with distributed 3D volumetric stardust orb clusters and subtle golden cosmic shimmer while preserving authentic 2003 sprites in Classic mode (`F1`).

### Fixed
- **Secret Room Detection & `Operator_Ultra` Caller Scope** — Fixed `collider_procedure`, `hit_points_function`, `hit_points_procedure`, and `SetBooleanInArray` using `cx.me` instead of `cx.scope`, restoring `YAM_GenGratPonctuel` secret triggers and stat popups across `menu_00`, `wood_10`, `menu_20`, `knaar_70`, `menu_30`, and `flash_10` (plus `SND_SendSoundRequest` trick-jingle secret detection).
- **Fairy Council (`Intro_17`) Basin Softlock** — Fixed sphere-vs-mesh collision so vertical wall top edges (such as the `OLP_EpreuveDoublePoing_1` stone basin lip) never falsely classify as standable `SLIDE` ground and trap Rayman in place.
- **Heart of the World (`menu_00`) Secret Floor Fall-Through** — Fixed asymmetric overlapping sector transitions (`Sector 76` → `Sector 68`) so stepping onto the balcony floor switch and walking through the secret corridor keeps solid floor collision all the way to the spiral slide instead of dropping out of bounds.

---

## [1.3.0] — 2026-12-23 — Progress Hub, Secrets & Changelog

### Added
- **Horizontal 9-World Level Select / Progress Hub** directly under **Play** with official world cover artwork from `tex32_1.cnt` (full color when reached, desaturated grayscale + Locked badge when not yet reached).
- **Expandable Per-World Chapter Dropdown** showing world and per-stage collected vs. missing breakdowns, with full mouse-wheel and controller navigation.
- **Persistent Per-Stage Collectibles & Secret Tracking** for all **60 Teensie Cages**, **40 Matuvus**, **13 Tribelles**, and **26 optional secrets** (detected via secret-room & riddle-solved jingles `Play_MJ_Rm_01TrickA/B/C` and `YAM_GenGratPonctuel`), persisted in save slots and v2 quicksaves.
- **In-Game Changelog & Dedicated Version History Screen** showing the current update's highlights on the Main Menu and a full browsable archive of all releases and patch notes.

### Improved
- Refocused the **Play** page into a clean two-option launch hub (**Current Chapter** and **Quick Load F9**) alongside the 3-slot selector.
- Unified full-score stage skipping across **Glade of Dreams (`intro_10`)**, **Teensie Highways (`sk8_00/10/20`)**, and **The Looming Sea (`sea_10`)** with a bottom-right skip prompt and Pause Menu entry.
- Replaced stochastic alpha-tested shell grass with smooth hardware alpha-blended grass layers and tightened Nyquist pre-filtering to eliminate shimmering.

### Fixed
- Eliminated underwater caustics bleeding into dry indoor tunnels and curved shorelines (such as `Swamp_60`) via an exact triangle-rasterized 2D water-coverage SDF mask.

---

## [1.2.1] — 2026-12-23 — Full Controller Menu Navigation

### Added
- Complete controller and keyboard-arrow focus navigation across Main Menu (`Home`, `Play`, `Options`, `Extras`, `Quit`) and Pause Settings (`L1/R1` / `LB/RB` tab switching, focus rings, live slider/toggle controls, and automatic PlayStation/Xbox/Nintendo prompts).

### Improved
- Updated README controls documentation and platform installation instructions.

---

## [1.2.0] — 2026-12-23 — In-Game Auto-Updater, Controls & Visual Polish

### Added
- Background GitHub version check, outdated-version warning banner, and one-click automatic in-game update & restart on Linux, Windows, and macOS.
- Full-state **`F5` / `F9` Quicksave & Quickload** while grounded on foot.
- Rebindable keyboard controls (with one-click **WASD / ZQSD AZERTY** presets), Gameplay FOV slider, FPS limit, Graphics Quality presets, dual-motor controller rumble, crash dialogs, and one-click FFmpeg cutscene codec installer.
- Controller D-Pad remapped to **Camera Distance (`↑↓`)**, **Free Camera (`←`)**, and **Classic/Remastered Toggle (`→`)**.

### Improved
- Hardened cross-platform GPU/audio/window support, fixed Windows/Linux Vulkan DLSS discovery & first-frame initialization, restored smooth Classic/Remastered morph transitions, and standardized on stabilized Parallax Occlusion Mapping.

### Fixed
- Fixed stuck continuous controller rumble.
- Eliminated shadow checkerboarding via bilateral AO blur and 3×3 Gaussian PCF.
- Fixed Classic 2003 gem and chrome sphere mapping (D3D8 camera-space normals).
- Fixed indoor underwater caustics, cross-scene DLSS/renderer state resets, and quickload crashes when generated actor pool sizes shrink.

---

## [1.1.0] — 2026-12-22 — VRAM & Frame-Time Overhaul + Boss VFX

### Added
- Refractive `lept_15` missile shockwaves, boss soap-bubble shield, multi-color Reflux rune magic walls, 3D Shock Rocket explosion VFX, 3D-projected `tower_30` turret aiming reticle, and native Linux/Windows/macOS installers.

### Improved
- Major GPU & CPU optimization pass (56-byte packed vertices, `Rg11b10Ufloat` HDR targets, 16-bit shadows, lazy per-biome passes, hardware Early-Z preservation, GPU rigid movers, pose caching), cutting VRAM by **35–38%** and CPU frame times by **28–69%**.

### Fixed
- Fixed `lept_15` cutscene softlock, `tower_40` cutscene cameras & Reflux boss audio, LockJaw boss progression, `tower_30` reticle jitter, and removed non-LockJaw enemy-hit lightning.

---

## [1.0.0] — 2026-12-21 — Initial Remastered Campaign Release

### Added
- Full 9-world native Rust engine for *Rayman 3: Hoodlum Havoc* with 3-slot persistent saves, 5 languages, 3D audio, Bink (`.bik`) cutscenes, Photo Mode (`F2`), Pause Cheats, instant Classic 2003 toggle (`F1`), and live `rework/` modding tools (Level Explorer, Texture Studio, Custom Fonts).
- Remastered PBR lighting, refractive water & glacier ice, sky-occluded rain & puddles, snow deformation, wind-swept foliage & 3D grass, cloth simulation, bespoke faceted crystal gems, volumetric flames/portals/lava, and optional NVIDIA DLSS / DLAA.
