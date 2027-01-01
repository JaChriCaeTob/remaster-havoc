# Changelog

All notable changes to **Remaster Havoc** are documented here and displayed inside the game's Main Menu and **Version History** screen.

## [1.16.1] — 2027-01-01 — Factory Crates Steep-POM Displacement, Outer Refinery Secret & Dark Lum Collectible Red Lums

### Added
- **Physical Steep-POM Displacement Pipeline for Factory Crates (`assets/materials.toml`, `src/modern.rs`, `render/level.rs`, `render/level.wgsl`)**: Added a zero-extra-geometry physical Steep Parallax Occlusion Mapping (`kind = 'displacement'`, Mode 12) material for Hoodlum Headquarters plum-juice crates (`factory/box.gf`, `factory/fac_boxbase.gf`) across *Outer Refinery* (`Fact_40`), *Fact_22*, *Wood_50*, and `ship_map`, backed by Cycles OptiX supersampled albedo + normal/height/roughness maps (`fac_crate_box_*.png`, `fac_crate_base_*.png`) with exact signed-determinant tangent Jacobians for mirrored UVs, top-plane sticker pinning, parallax self-shadowing, glossy blown-glass vs. matte timber roughness separation, and instant Classic 2003 (`F1`) revert.
- **Reworked 3D Glowing Winged Red Lums (`r3-sim/src/effects.rs`, `render/effects.rs`)**: Replaced the flat 2D sprite card emitted by grimaced Dark Lums in Modern mode with a true 3D glowing ruby-crimson Red Lum featuring four fluttering translucent veined iridescent fairy wings, an orbiting energy halo, a dynamic flight wake ribbon, and twinkling 3D ruby-gold sparkles, while deduplicating Classic 2003 (`F1`) sprites cleanly without stacking smear.

### Fixed
- **Grimaced Dark Lum Collectible Red Lums (`r3-sim/src/world.rs`, `r3-sim/src/tests.rs`)**: Fixed grimaced Dark Lums (`ODA_mDarkLum`) spawning Red Lums that hovered in front of the camera and followed Rayman uncollectibly — lifted the `"global".Int_62` heal ceiling to match cage-extended max HP (`Int_61`), added smooth sprint catch-up so homing Red Lums (`rule[3]`) overtake a running Rayman to orbit, heal `+4 HP` (synced to `global.hit_points`), and despawn cleanly, redirected visible full-HP Red Lums (`rule[4]`) into homing heal if Rayman takes damage mid-flight, replaced the cone-only `NOT_ON_SCREEN` check with a proper perspective frustum so full-HP fly-past Lums never stall under downward-pitched cameras, and woke grimaced Dark Lums immediately out of `brain_freq = 20` sleep.
- **Missing Secret in *Outer Refinery* (`Fact_40`) (`r3-sim/src/campaign.rs`, `r3-sim/src/world.rs`, `src/achievements.rs`, `achievements.json`)**: Registered the hidden under-floor wooden-crate Bonus Room beneath Salle 1 (`OLP_GenCamCut_BonusRoom`, 16 gems + exit teleporter) as `Fact_40`'s secret (`16 → 17` campaign secrets), wired into Secret Finder and synced across all 5 localized *Master of Mysteries* achievement descriptions.

---

## [1.16.0] — 2027-01-01 — World Prop & Architecture Remaster (Waves 1–5 + Giant Veined Mushrooms), 4-Layer QC & Replay Pipeline, RecompLauncher Achievements & Mesh Optimization

### Added
- **Waves 1–5 AAA Hard-Surface, Prop, Architecture & Shader Remaster**: Upgraded hundreds of iconic world props, architectural setpieces, braided ropes/nets/chains, mechanical gear, and boss/arena VFX shaders across all 61 levels using Cycles OptiX baked PBR atlases while preserving instant Classic 2003 (`F1`) and Original Models (`M`) toggles:
  - **Wave 1 (Ropes, Chains, Grates & Filigree)**: 3D climbable rope nets, braided hanging ropes/cables, Knaaren iron garlands & chains, forged Factory catwalk railings, Temple filigree archways, and wicker trellises (`rope_net.rs`, `rope_cable.rs`, `hanging_chain.rs`, `factory_railing.rs`, `knaaren_garland.rs`, `temple_filigree.rs`, `wicker_trellis.rs`, `lockjaw_chain.rs`).
  - **Wave 2 (Hero Props & Refractive Teensie Highway)**: Reworked Raykart shoe-kart, Plum Machine, Slapdash paddle, Murfy's Manual, Globox's sunglasses, Begoniax's highchair, Lavomatrix gear, and lightweight brushed-titanium/gold Teensie Highway hover-rails with real-time refractive laser decks (`hero_props_wave2.rs`, `plum_machine.rs`, `sk8_plank.rs`, `sk8_track.rs`).
  - **Wave 3 (Breakable Doors, Knaaren Teeth Walls & Gear)**: Grunge-forged metal/wood breakable doors, 3D sculpted Knaaren climbable teeth/fang walls, Hoodlum Warship, Razorfly turret, Razoff padlock/pickelhaube, and hero combat gear (`breakable_door.rs`, `knaaren_teeth_wall.rs`, `hoodlum_warship.rs`, `hero_props_wave3.rs`).
  - **Wave 4 (Céloche Boss, Razoff Mansion & Knaaren Setpieces)**: Full 3D Céloche tripod submarine boss & turret, Knaaren skull braziers, portcullis gates, eggboxes, Razoff mansion chairs/benches/clockwork/cellar grates/barrels, Commando vines, and enemy gear (`celoche_boss.rs`, `knaaren_setpieces.rs`, `knaaren_eggbox.rs`, `mansion_props_wave4.rs`, `climbable_walls_wave4.rs`, `enemy_gear_pack3.rs`).
  - **Wave 5 (Factory, Fairy Council, Alpine, Forest & Boss VFX)**: Hoodlum HQ industrial machinery & naval rigging, Fairy Council pointed Gothic portals & obsidian-sealed `con_padvis` sockets, Razoff fireplace/weapons/books, alpine teleferic gondolas & breakable sniper snowmen, organically draped crimson-velvet Forest Teensie wizard hats, 1-layer bare-chrome naval reflections, Knaaren/Leptys boss arena shaders, and Steep POM architectural reliefs (`factory_props_wave5.rs`, `fairy_temple_wave5.rs`, `world_props_wave5.rs`, `action_setpieces_wave5.rs`, `enemy_gear_pack4.rs`, `materials.toml`, `level.wgsl`).
  - **Giant Veined Mushrooms (`render/giant_veined_mushroom.rs`)**: Sculpted 6-lobed coral-magenta veined mushroom caps with wavy radial underside gills, fluted olive-to-plum stalks, top mini-shroom buds, base root nodules, and Glade of Dreams water-lily triple-sprout cushions across *Outer Council* (`intro_15`), *Glade of Dreams* (`intro_10`), `menumap`, `crush`, `Wood_10`, `ten_map`, and `commando`.
- **4-Layer Automated QC & Deterministic Replay Pipeline (`src/qc/`, `src/replay.rs`, `tools/qc_sweep.py`, `docs/QC.md`)**: Added headless 61-level simulation audits (`--qc-sim`), Vulkan GPU perf/visual regression baselines (`--qc-gpu`, `qc/baseline/baseline.json`), and live `F10` / `--record` `.r3rec` gameplay replay capture & headless verification (`--replay`).
- **Global RecompLauncher Achievements Integration (`achievements.json`, `src/achievements.rs`)**: Synced Remaster Havoc's full achievement registry with RecompLauncher and hardened trigger tracking for gem tiers (`Shiny Beginnings`, `Glade Jeweler`) and all five Laser-Washing Powder combat fatigues (`Laser-Washing Connoisseur`).

### Improved
- **Full Waves 1–5 Mesh & Binary Footprint Optimization**: Optimized all 119 newly sculpted `.obj` meshes with normal/UV-preserving decimation and lossless 4-decimal vertex/normal deduplication — reducing unique triangles by **−27.2%** (`113,602 → 82,658`), instanced scene triangles by **−33.2%** (`−213,660`), and embedded `.obj` binary footprint by **−70.3%** (`23.61 MB → 7.01 MB`) with zero visible loss.

### Fixed
- **`mount_50` Breakable Snowmen Rubble Visibility (`r3-sim/src/world.rs`, `r3-sim/tests/levels.rs`)**: Hid the shattered rubble `SuperObject_1` of deactivated stage-2 snowmen `I4`, `I6`, and `I11` at level init (matching Ubisoft's `LevelMount_50.rule[0]` handling for `I2`, `I13`, and `I15`), eliminating spare hats and planks sitting beside intact snowmen before they are punched.
- **Photo-Mode / Free-Cam Snow Footprint Crash (`render/level.rs`)**: Guarded `deform_stamps()` when AI is paused (`self.player()` is `None`) by falling back to the player actor's facing direction instead of panicking on `.unwrap()` while standing on snow.
- **`Swamp_50` Spawn Grounding & Camera Fixes (`r3-sim/src/camera.rs`, `r3-sim/src/world.rs`)**: Fixed Rayman spawning slightly sunken at *Swamp_50* entrance and hardened camera framing edge cases.

---

## [1.15.1] — 2026-12-30 — macOS `.app` Zip Packaging for RecompLauncher & Linux AppImage CI Hardening

### Added
- **macOS `.app` Zip Bundles (`packaging/package-macos-app.sh`, `.github/workflows/release.yml`, `recomplauncher.json`)**: Added self-contained, ad-hoc code-signed `Remaster Havoc.app` bundles packaged with `recomplauncher.json` directly beside the app inside `remaster-havoc-1.15.1-macos-arm64.zip` (Apple Silicon) and `remaster-havoc-1.15.1-macos-x86_64.zip` (Intel) for full RecompLauncher macOS install support and drag-to-Applications convenience, while retaining `.tar.gz` archives for standalone updater compatibility.

### Fixed
- **Linux AppImage Release Download Reliability (`packaging/package-appimage.sh`)**: Added automatic `curl --retry 5 --retry-delay 5 --retry-all-errors` when fetching `appimagetool` in CI so transient GitHub `502` responses never interrupt Linux `.AppImage` publishing.

---

## [1.15.0] — 2026-12-30 — Final Boss Remaster, Unified Refractive Glass Energy Shields, 3D Knaaren Tower Grates, Boss HUD & Skinning Fixes, and Windows Installer Fix

### Added
- **3D Forged Knaaren Tower Lattice Grates (`render/tower_grate.rs`, `render/level.rs`)**: Replaced flat 2D alpha-cutout Tower grate cards (`tower/tow_grid2.gf` in *Tower_40* and `tower/tow_grid.gf` in *Tower_10* / *Tower_20*) in Modern + Updated Models mode with surface-conforming 3D forged bronze-iron metalwork (pinched hexagonal diagonal bars, 40°-beveled diamond collar plates, double-sided hammered brass dome rivets, curled wrought-iron scroll hooks, flush pillar/curb clipping) and a `OnceLock`-cached 512×512 PBR normal/metallic/roughness atlas. Classic 2003 (`F1`) and Original Models (`M`) stay untouched.
- **Purple Arcane Magic Orb & Orbiting Lightning VFX (`r3-sim/src/effects.rs`, `r3-sim/src/world.rs`, `render/flame.wgsl`, `render/effects.rs`)**: Replaced Reflux's small orange flame projectile in the final bossfight (*lept_15*) with a swirling 3D volumetric purple dark-magic orb (Palette 11) wrapped in 3 tightly orbiting crackling electric-purple lightning arcs.

### Improved
- **Unified Translucent Colored-Glass Refractive Energy Shields (`render/crystal.wgsl`, `render/level.rs`, `render/characters.rs`, `render/effects.rs`)**: Reworked energy shields game-wide (`Tower_40` rune shield & protection aura, `lept_15` top back orb & 25u repel dome, `Knaar_60` & `Knaar_10..60` shields, and Hoodsorcerer barriers) into Stage 3 alpha-blended translucent colored-glass force walls with Beer-Lambert interior transmission, curved screen-space optical refraction, subtle chromatic dispersion, undulating ripples, acid-etched runes, Fresnel sky reflection, and a soft-knee HDR cap to eliminate neon whiteout.
- **Brightened Final Bossfight Arena Lighting (`render/lighting.rs`, `render/characters.rs`, `render/level.rs`)**: Lifted *lept_15*'s crushed straight-down zenith lighting and negative-RLI stone arena shadows with balanced 360° stormy amethyst key, sky rim, cross-axis fill, and Reflux magma chest bounce lighting in Modern mode.

### Fixed
- **Dual-Quaternion Skinning Stretching on Scaled/Sheared Bones (`render/characters.rs`, `render/skin.wgsl`)**: Enforced strict column orthogonality (`≤ 0.5%` shear) and uniform scale matching across multi-bone vertices before running GPU/CPU DQS (falling back cleanly to exact affine LBS when bones squash, stretch, or scale differently), eliminating Reflux's extreme jaw stretching during attacks and back-crystal tearing when struck in *Tower_40* Stage 2 — as well as similar artifacts game-wide.
- **Game-Wide Boss Health Bar HUD (`r3-sim/src/game_flow.rs`, `r3-sim/src/world.rs`)**: Fixed boss health bars freezing or hiding incorrectly across *Reflux's Awakening* (`Tower_40` DSG `Int_32`), Twin Hoodlum Airships (`SET_mTwinBF` shared HP), *Swamp_50* Count Razoff (`Int_9` clamp), and *lept_15* final Reflux defeat cutscenes.
- **`Tower_40` Phase 3 Rising & Dissolving Stone Blocks Timing (`r3-sim/src/world.rs`)**: Reset Phase 2's leaked `1.3×` rage animation rate entering Phase 3 (restoring the full rising-stones intro and Mega-Beam cadence) and normalized Act 2 shatter-dissolve progress smoothly across the full range instead of jumping halfway dissolved.
- **Windows Inno Setup Installer Unauthorized-Character Error (`packaging/windows/remaster-havoc.iss`, `packaging/windows/install.ps1`, `.github/workflows/ci.yml`)**: Fixed Issue #4 where `MyAppName` (`"Rayman 3: Remaster Havoc"`) leaked a colon (`:`) into the hidden Start Menu `DefaultGroupName` and desktop/Start Menu `.lnk` filenames, causing Inno Setup to reject valid install paths right before installing. Added a CI static validator and `ISCC.exe` compile check, plus updated GOG (`1207658930`) and Ubisoft Connect install auto-detection.

---

## [1.14.0] — 2026-12-30 — Instant Lazy Startup, Branded Loading Screens, Cutscene Theater & Soundtrack Jukebox, Fairy Council Menu Ambiance & Major QOL Suite

### Added
- **Fairy Council Main Menu Ambiance (`ui/menu_bg.rs`, `ui/extras_gallery.rs`, `ui/mod.rs`, `main.rs`)**: Lazily decodes Rayman 3's Fairy Council Entrance theme (`Play_MIt_Con_01IntroA_00`, `INTRO_17.HXC`) off the UI thread with smooth 1.4 s fade-in, seamless looping, live Master/Music/Mute/Background-Mute sync, and automatic handoff whenever gameplay, a cutscene, or the Jukebox takes over — paired with an animated Gaussian-blurred scenic Fairy Council background, drifting aurora light-blooms, and multi-depth glowing bokeh fireflies in both Dark and Light modes.
- **Extras Cutscene Theater & Soundtrack Jukebox (`ui/extras_gallery.rs`)**: Browse and rewatch all `.bik` story and bonus cutscenes in fullscreen, or stream Rayman 3's original DARE `.HXC` world themes with a live 16-band spectrum equalizer, seekable progress bar, pure-vector transport controls, and a bounded horizontally scrollable world filter bar with smooth left/right edge fades.
- **Branded Animated Loading Screens (`ui/loading.rs`, `assets/banner.png`)**: Replaces frozen startup/load waits with full-bleed branded loading screens featuring smooth Ken Burns drift, animated Lum progress bars, live stage/shader counters, and localized tips across all 5 languages.
- **9 Quality-of-Life Features (`settings.rs`, `hud.rs`, `hud_classic.rs`, `post.wgsl`, `viewer.rs`, `save.rs`, `fps.rs`, `recomplauncher.json`)**:
  - Auto-Pause on window focus loss & automatic Mute in background (`Alt+Tab`).
  - Ultrawide HUD safe zone (`Edge`, `21:9`, `16:9`).
  - Display Brightness & Contrast post-FX calibration.
  - Mouse & Controller Invert-X plus manual Xbox / PlayStation / Nintendo button prompt override.
  - Third-person Camera Distance slider & Camera Auto-Center toggle.
  - Score-Attack / Speedrun HUD with live Stage & Campaign IGT timers and Combo Timer decay bar.
  - Rolling 3-slot automatic Stage Checkpoints inside `Play` so you can roll back recent stages per save slot.
  - Expanded `Shift+F3` Performance HUD with rolling 64-frame frametime graph, 1% low FPS, active GPU, DLSS mode, and internal render resolution.
  - One-click **Clear Shader Cache** button in Options → Graphics.

### Improved
- **Instant Non-Blocking Startup & Faster Level Loading (`main.rs`, `render/mod.rs`, `render/level.rs`, `audio.rs`, `data.rs`)**: Shaders compile lazily on a parallel background worker so the Main Menu becomes interactive immediately (only showing the branded loading screen if you launch a level before compilation finishes), level geometry/AI/sound banks load concurrently, the CNT texture index and `FIXE.HXC` bank are cached across loads, and RT-GI surfels build lazily on demand.
- **Dynamic Auto-Sizing Settings & Universal UI Safezones (`ui/mod.rs`, `ui/theme.rs`, `ui/progress.rs`, `ui/changelog_ui.rs`, `viewer.rs`)**: Added consistent 8 px inner safezone padding inside every `ScrollArea` so focus rings and borders never clip, and rewrote settings, cheats, and keybind rows to expand dynamically for wrapped multi-line translations and narrow/scaled viewports.

### Fixed
- **Missing Monospace Glyphs & Jukebox Bounds (`ui/theme.rs`, `ui/extras_gallery.rs`)**: Registered bundled UI fonts into `FontFamily::Monospace` (eliminating `□□□□□` tofu glyphs in Jukebox timestamps and the `Shift+F3` HUD), replaced Unicode media symbols with crisp pure-vector icons, and bounded the Jukebox world filter bar and Back button strictly inside the panel width.
- **RecompLauncher TOML Paths & FFmpeg Auto-Installer (`settings.rs`, `video.rs`, `render/pipeline_cache.rs`)**: Serialized Windows paths with forward slashes and added self-healing TOML recovery for unescaped `game_dir` paths written by launchers, switched FFmpeg downloads to `curl -fsSL` with strict HTTP status verification, and hardened GPU shader cache validation.

---

## [1.13.1] - 2026-12-30 - Modular Graphics Toggles, Decoupled Modern Lighting & Optical Shock Rocket Shockwave

### Added
- **Independent Modular Graphics Toggles (`settings.rs`, `ui/mod.rs`, `viewer.rs`, `recomplauncher.json`)**: Split every visual upgrade into its own on/off switch with localized descriptions in English, Français, Español, Italiano, and Deutsch across the Main Menu, Pause Menu, and RecompLauncher:
  - **Modern models**: Adds reworked 3D props and objects while keeping characters the same.
  - **Updated textures**: Changes some textures completely and updates others with extra detail, bump, parallax, wetness, and PBR relief.
  - **Modern water & glass**: Refractive animated water, ripples, planar mirrors, glass, and faceted crystals.
  - **Modern foliage & cloth**: 3D grass shells, scattered plants, wind sway, cloth/cobweb physics, and snow/sand footprints.
  - **Modern effects & atmosphere**: Volumetric flames, god rays, lens flares, shockwaves, heat haze, rain, particles, and bloom.
  - **Modern lighting** (moved out of Experimental, with a heavy-performance note): Master toggle plus nested **RT Global Illumination (`F4`)**, **RT Shadows**, and **RT Reflections**.
- **Original 2003 Assets + Ray Tracing Mode (`render/mod.rs`, `render/level.wgsl`, `render/post.rs`)**: Decoupled Modern lighting (RT) from texture, model, water, foliage, and VFX toggles so players can keep 100% original 2003 textures and environments while enabling only real-time ray tracing. Legacy `settings.toml` files migrate automatically.

### Improved
- **Colorless Optical Shock Rocket Shockwave (`render/crystal.wgsl`, `r3-sim/src/effects.rs`)**: Replaced the colored shock rocket blast sphere and colored lightning ring with a pure, achromatic, high-refraction circular shockwave visible strictly at its refracting edge.

### Fixed
- **Doctor's Office & Shock Rocket Black Refraction Patches (`render/level.rs`, `render/mod.rs`, `render/flame.rs`, `render/vfx_props.rs`)**: Routed Bay #33 plasma cores into standard alpha blending, moved shockwaves, Doppler cones, ghostly trails, heat haze, vortex cyclones, and bubbles into the post-blend refraction pass (`Stage 3`) reading a clean full-scene backdrop, and stopped unclipped `BlastSmoke` clouds from writing black holes over refractive effects.

---

## [1.13.0] — 2026-12-29 — Automatic `ubi.ini` & Locale Detection, 5-Language Menus & Volumetric Vortex Cyclone

### Added
- **Automatic `ubi.ini` & OS Locale Language Detection (`r3-data/src/install.rs`, `settings.rs`, `main.rs`)** — On first launch (or when `settings.toml` has no explicit `language` key), reads `[Rayman3]` / `[Rayman 3]` `Language=` from `ubi.ini` across Windows (`%WINDIR%\Ubisoft\ubi.ini`, UAC VirtualStore, `%PROGRAMDATA%`), portable installs, and Wine/Lutris/Heroic/Bottles/CrossOver/Whisky prefixes (decoding UTF-8, UTF-16 BOM, and CP1252 localized names like `Français` / `Español`), falling back cleanly to the OS locale (`GetUserDefaultLocaleName` on Windows, `LC_ALL`/`LC_MESSAGES`/`LANGUAGE`/`LANG` on Unix, `AppleLanguages` on macOS). Once `settings.toml` saves a language choice, it always takes precedence and `ubi.ini` is never modified.
- **Custom Install Path Auto-Discovery (`r3-data/src/install.rs`)** — Reads `ubi.ini` `Directory=` (automatically mapping Wine `C:\...` drive paths into host prefixes) and queries the Windows Registry (`HKLM\SOFTWARE\{WOW6432Node,}Ubi Soft\RAYMAN 3\InstallDir` and GOG `1207658930\path`) to auto-find non-default Rayman 3 installations without manual browsing.
- **Complete 5-Language UI Localization (`i18n.rs`, `ui/*`, `viewer.rs`, `hud.rs`, `achievements.rs`)** — Live-reactive translations in **English, Français, Español, Italiano, and Deutsch** covering every Main Menu screen, Save Slots, 9-World Level Select & stage names, Options (Display, Graphics, Audio, Controls, Data & Updates), Extras, Dev tools, Changelog chrome, in-game Pause Menu, Pause Options, Cheats & powerup suits, Photo Mode, HUD overlays, Secret Finder tags, stat popups, and all 26 Achievements.
- **Volumetric 3D Vortex Cyclone VFX (`vortex_fx.rs`, `crystal.wgsl` Mode 9, `level.rs`)** — Replaces the 2D stacked Vortex powerup cards (`LaunchAGO(10022)`) in Modern mode (Classic 2003 `F1` untouched) with a 28-step raymarched 3D emerald whirlwind with organic noise-carved wisps, hollow twisting luminous core, real-time cyclonic background refraction, 3 smooth 80-segment helical slipstream ribbons, 14 orbiting velocity-streaked air sparks, and a live emerald dynamic point light.

### Improved
- **Object-Space Rolling Snowball Material (`vfx_props.rs`, `level.wgsl`)** — Replaced Bay #108 rolling snowballs (`SET_mGenSnowBall`) with a seamless 1,568-tri octahedral lumpy snow sphere whose snow clumps, 2-octave analytical bump gradients, and Frostbite micro-crystal sparkle evaluate in object space via exact screen-space surface Jacobians so the entire snow surface rolls rigidly with the snowball.
- **GitHub Actions macOS Runners (`.github/workflows/ci.yml`, `.github/workflows/release.yml`)** — Migrated primary macOS builds from retired `macos-14` to `macos-15` Apple Silicon with `macos-15-intel` fallback.

### Fixed
- **Looping Timer-Switch Expiry Audio (`r3-data/src/sound.rs`, `r3-sim/src/sound.rs`, `audio.rs`)** — Distinguished continuous ambiance beds (`Play_AL*`) from one-shot ambiance SFX so `Play_BDr_TimerOff01` (`flash_10` timer switches) and other one-shot ambiance cues honor their non-looping metadata, layer cleanly without interrupting level ambiance, and stop cleanly on `EventAction::Stop`.
- **Secret Tracking & Secret Finder Fixes (`r3-sim/src/campaign.rs`, `render/level.rs`, `achievements.rs`, `achievements.json`)** — Remapped `tower_20`'s secret from the ordinary wooden breakdoor to the ground-floor Knaaren statue lever (`PSY_MAT_Gen_Switch_Ground_I1` -> `PSY_NIK_mSpoAnimate_I2` -> `PSY_NIK_mPickup_Green02`), registered `mount_50`'s hidden ice minecart cave Green Gem (`PSY_NIK_mPickup_I7`) as campaign secret #16, and synced `all_secrets` achievement descriptions to 16.

---

## [1.12.1] — 2026-12-29 — Shock Rocket Aiming Heat Haze, Aim-Cancel & Resilient macOS CI/Releases

### Added
- **Shock Rocket Aim-Cancel (`r3-sim/src/camera.rs`, `viewer.rs`)** — Press **Right Click** or **`C`** on keyboard/mouse, or **Circle (PlayStation) / B (Xbox)** on controller while aiming the campaign Shock Rocket powerup (`YAM_Poing.rule[6]`) to cleanly exit aiming back to normal movement while preserving your orange Shock Rocket suit & remaining timer (automatically disabled inside the `snipe_00` rocket minigame where aiming is the core loop).
- **Angle-Independent Shock Rocket Aiming & Chase-Cam Heat Haze (`heat_haze.rs`, `crystal.wgsl`, `level.rs`)** — Emits camera-facing convective thermal shimmer puffs directly behind the Shock Rocket's main rear exhaust bell and 3 outer booster micro-nozzles (safely clear of the `local (0, +2.0, +0.5)` rear aiming/chase camera) so wavy heat shimmer is clearly visible in **Aiming mode**, **Flight**, and **Boost** as well as side/docked/cutscene views.

### Improved
- **Resilient macOS GitHub Actions CI & Releases (`.github/workflows/ci.yml`, `.github/workflows/release.yml`)** — Migrated from legacy `macos-15-intel` to Apple Silicon `macos-14` (~2.5× faster Rust compilation & higher capacity) and added an automatic `macos-15` fallback job in `release.yml` if `macos-14` ever hits GitHub's 15-minute runner queue timeout.

---

## [1.12.0] — 2026-12-29 — Optical Heat Haze, Climbing & Audio Overhauls, Directional Fire/Steam Fix, Lens Flares, Adaptive Theme & AppImageUpdate

### Added
- **Physical 3D Optical Heat Haze (`heat_haze.rs`, `crystal.wgsl` Mode 8, Stage 3 `level heat haze`)** — Seamless, depth-tested convective Schlieren air-index refraction with zero quad seams or milky wash across three thermal sources:
  - **Factory Molten Lava Pools & Pour Streams (`Fact_22`, `Fact_34`, `Fact_40`, `Fact_50`, `Fact_55` + all lava levels):** Triangle-fitted rising vertical cross-curtains, overhead convective canopies, curved ribbons hugging parabolic lava pour spouts, and SPO-attached rising lava haze (`Fact_22`).
  - **Fixed Directional Fire Jets (`LaunchAGO(10010)` `ago_steamfire`):** Soft rising radial shimmer puffs crowning directional flamethrowers (`ODA_mKnaarFire`, `SET_mTwinBF`, `NIN_m_NewStic`, `Mic_mRayKart`) while keeping white steam (`ago_steam2`) and dark smoke (`ago_blacksmoke`) crisp and haze-free.
  - **Shock Rocket Exhaust Plumes (Flying & Non-Flying):** Smooth closed 3D aerodynamic exhaust shimmer sheaths rigged directly onto the Shock Rocket's rear nozzle bell & booster pods (visible both while docked/held on Rayman's hand, aiming, in cutscenes, and in Dev Playground) plus a boosted trailing afterburner wake during flight (`YAM_Poing.rule[4]`).
- **Adaptive System / Light / Dark UI Theme (`ui/theme.rs`, `settings.rs`)** — Automatically follows OS dark/light preference and defaults cleanly to Light mode when the OS does not specify dark mode (with instant manual `System` / `Light` / `Dark` switcher in Display Settings and `recomplauncher.json`).
- **AppImageUpdate Delta Updates (`packaging/package-appimage.sh`, `.github/workflows/release.yml`)** — Embeds GitHub Releases `.upd_info` via `appimagetool -u` and publishes matching `.AppImage.zsync` delta sidecars alongside every Linux AppImage release.

### Improved
- **Full-Resolution Cinematic Lens Flares (`flame.wgsl`, `flame.rs`)** — Replaced chunky low-res flare artifacts with crisp full-resolution optical star bursts, subtle anamorphic streaks, and chromatic aperture ghosts scaled smoothly by light-source color and distance.
- **Gamewide Climbing Physics Overhaul (`r3-sim/src/dynamics.rs`, `physics.rs`, `world.rs`)** — Reworked climbable wall attachment, convex corner wrapping, and surface-tangent left/right steering across every climbable wall in the campaign so Rayman never sticks in mid-air, glides off walls, or peels off when steering along curved/angled climbing surfaces.
- **Complete Audio Engine Overhaul (`audio.rs`, `r3-data/src/sound.rs`, `r3-sim/src/sound.rs`)** — Fixed missing gameplay SFX (gem collection, powerup suit expiration jingles), eliminated runaway voice/banter spamming (Teensie cage *"Hilfe!"* calls and Knaaren creature barks), honored `RandRes` empty-weight silence and semaphores, and hardened voice priority/eviction so 2D HUD SFX and looping cues play reliably at every volume level.

### Fixed
- **Directional `LaunchAGO(10010)` Fire, Steam & Smoke Jets (`r3-sim/src/effects.rs`, `render/effects.rs`)** — Matched `Rayman3.exe` (`0x4a8680` / `0x4a8850` / `0x4a8930`) emitter axes and spawn directions so wall-mouth flamethrowers (`Knaar_30`), factory steam pipes (`Fact_34`), and vehicle/boss jets fire straight out of their nozzles at the exact authored angle.
- **False Water/Acid Splashes on Dry Stone Gamewide (`water_activity.rs`, `render/level.rs`)** — Occludes buried water/acid sheets running beneath opaque upward-facing static floors (such as `Knaar_30`'s stone walkway beside the acid pool) and gates splashes/ripples on dry static terrain & dynamic platforms while keeping open pools, shallow twilight ponds (`Intro_10`), and deadly swamp/acid hazards splashing accurately.
- **Count Razoff Wrecking Ball & Moving-SPO Shadows (`light_pass.rs`, `shadow_map.rs`, `razoff_ball.rs`)** — Fixed missing real-time shadows on Count Razoff's wrecking ball and script-moved SPOs in the dungeon arena.

---

## [1.11.0] — 2026-12-29 — 25 Remastered Enemy Gear, Gunships, Boss Machines, Critters & VFX Shaders, Async Startup & Cutscene Airship Fix

### Added
- **25 High-Fidelity Cycles-Baked 3D Models, Rigged Contraptions & Modern VFX Shaders (`Updated Models` / `M`, 2048→1024 Baked PBR + Raytraced AO)** — Every model and shader toggles cleanly back to original 2003 visuals via `M` or `F1`:
  - **Rigged Enemy Gear (`enemy_gear_pack2.rs`):** Hybrid **Leptys L15 Sniper Blunderbuss Rifle** (Loop-subdivided golden Hoodmonger body + bespoke rifle), 7-bone **Hoodstyler (Hoodstormer) Jetpack, Cannon, Crane & 3D Rotor**, and 4-bone **Heckler (Hoodlock) Siege Carapace, Knight's Bevor, Perforated Colander Helm, Shoulder Cannon & Pull-Trigger Crane** tailored flush to Heckler's live posed body with zero shoulder hovering or clipping.
  - **Rigged Gunships & Boss Machines (`gunships.rs`, `boss_machines.rs`):** **Razorfly / Pirate Gunship** and **Turreted Armaguiddon Shuttle** keeping the iconic janky bolted silhouette in crisp high-res iron/timber plating, **Horrible Machine** with 3D gears, pipes & readable pressure gauge, and **Master Kaag's 7-Bone Gantry** with forged iron anchor loops, pulley sheaves & continuous 3D suspension cables.
  - **Critters, Fairies, Foliage & Overhauled Cannonball (`critter_props.rs`, `boss_ordnance.rs`, `char_pbr*.rs`):** **Golden Fairy Lum**, **Luminous Blue Luisane Butterfly**, **Swamp Bramble**, 3D cloth-rippling **Ship Flag**, **Francesco** (3D plumage & clean beak/eyes), 3D-fanged **Swamp Piranha** & **Mini Piranha Swarm**, upgraded fur/chitin/scale/eye PBR materials across critters, and a fully Cycles-baked **Hoodlum Warship Cannonball** with seamless 8-octant hull UVs and 1:1 conformal strap UVs (perfectly circular domed rivets & crossing gusset bolts).
  - **Next-Gen VFX, Glacial Ice, Shimmering Snow & Volumetric Ghost Shaders (`vfx_props.rs`, `crystal.wgsl`, `level.wgsl`):** Animated **Doppler Shock-Wave Blunderbuss Shot** with smooth rear Mach cone fade-out + 4 expanding/fading shock rings, clear refractive **Globox Ice Block** with enclosed air bubbles & chromatic dispersion, **Knaaren Shadow Spirit** with refractive ghost body, clean glowing eyes & 16-step 3D raymarched volumetric trail, and **Giant Rolling Snowball** with seamless UVs, subsurface scattering & micro-crystalline specular glitter.

### Improved
- **Non-Blocking Async Startup & Cached DLSS Discovery (`main.rs`, `dlss.rs`)** — Moves 3D `Renderer` initialization onto a dedicated background thread with non-blocking frame polling and deferred asset prewarming, plus `OnceLock` + on-disk `dlss_dir.txt` caching for NVIDIA NGX discovery — bringing startup-to-interactive Main Menu down from ~3–6s to ~0.48s with zero UI freeze.

### Fixed
- **Invisible Fairy Council (`intro_15`) Cutscene Airships (`characters.rs`, #2)** — Replaced pre-pose frustum culling on cutscene tracks (`StartCine`) and large-offset animations with post-pose animated bounds + unclamped `model_radii` and `model_anim_reach`, restoring overhead Hoodlum airships anchored to off-camera `ref_transform` roots.
- **Vortex Tornado Fist UV Projection (`hero_rayman.rs`, `level.wgsl`)** — Fixed misaligned/mixed texture UV sampling on Rayman's Vortex Tornado Fist (`YAM_Poing` slot 2).

---

## [1.10.1] — 2026-12-29 — Instant Main Menu Startup (Lazy 3D Renderer) & macOS CI Runner Update

### Improved
- **Instant Main Menu & First-Launch Setup Rendering (`main.rs`)** — Defers heavy 3D Vulkan/DX12/Metal shader pipeline compilation (`Renderer::new_with_cache`) until after the Main Menu paints on Frame 1 (and skips background 3D pre-warming when no Rayman 3 install is configured or on software Vulkan adapters like `llvmpipe`), cutting startup-to-menu time to under 0.2s and ensuring AppImageHub's headless test environment captures the full setup UI cleanly.
- **GitHub Actions macOS Runners (`ci.yml`, `release.yml`)** — Migrated from congested `macos-15` runners to `macos-latest`.

---

## [1.10.0] — 2026-12-29 — AAA World Prop & Boss Ordnance Overhaul, Persistent GPU Pipeline Cache, AppImageHub Packaging & Gameplay Fixes

### Added
- **Wave of 14 Remastered Hard-Surface & Organic World Props (`Updated Models` / `M`, Blender Cycles 2048→1024 Baked PBR + Raytraced AO)** — Every prop toggles cleanly back to its original 2003 mesh via `M` or `F1` and showcases in the expanded **Dev Playground**:
  - **Organic Mushroom Giant Vortex Screws (`vortex_screw.rs`, 7 Campaign Levels):** Plump, gently rounded and organically uneven mushroom dome cap with wavy margin, 72 sculpted curved underside *Lamellen* (36 primary + 36 secondary gills, zero straight bars), and an undulating helical auger stem across dedicated **Livid Dead Petrified Stone-Mushroom** (`lan_pasdevis00.gf`) and **Clearleaf Forest Spotted Toadstool** (`wood_padvis.gf`) 1024×1024 biome atlases.
  - **Boss & Combat Ordnance (`boss_ordnance.rs`, `razoff_ball.rs`):** Céloche's riveted brass-and-iron Homing Torpedo, Razoff's forged iron Dungeon Wrecking Ball, Razoff's barbed Harpoon, Razoff's spiked Naval Mine, and Hoodlum cast-iron Cannonballs.
  - **Traversal, Relics & Signature Gear (`world_gear.rs`, `action_props.rs`):** 4-bone rigged LockJaw Grapple-Ring Drone with spinning blur rotor, chased 24K Golden Teensie Crown Key with sapphire & ruby settings, Rayman's Jet Funkyboard & Summit Snowboard, Mansion Gothic Floor Candelabra with sculpted dripping wax & ruby finial, and Hoodlum Flagpole Mast.
  - **Industrial & Environmental Props (`industrial_props.rs`, `factory_oil_lamp.rs`):** Summit Mountain Alpine Storm Lantern, Factory Steam Grate with non-stretched UVs, carriage bolts & soot louvers, Factory Floor Switch with hammered copper skirt & weathered oak planks, and swinging/static chained Factory Oil Lamps with lamp-centered moving light sources.
- **Persistent On-Disk GPU Shader Pipeline Cache & Background Asset Prewarming (`pipeline_cache.rs`, `render/mod.rs`)** — Serializes compiled Vulkan/DX12/Metal `wgpu::PipelineCache` binaries to disk and pre-parses embedded OBJ/PNG assets on a background thread at startup, dramatically reducing area-transition loading hitches across the campaign.
- **AppImageHub-Compliant Linux AppImage & AppStream Metainfo (`packaging/package-appimage.sh`, `packaging/linux/io.github.jachricaetob.remaster_havoc.appdata.xml`)** — Bundles XKB/X11 fallback libraries (`usr/lib/fallback/`, loaded only when absent on the host), adds validated AppStream metainfo, adopts AppImageHub naming (`Remaster_Havoc-<version>-<arch>.AppImage`), and adds an explicit `<h1>Remaster Havoc</h1>` header for clean catalog ingestion.
- **Permanent AAA Modeling Standard (`docs/MODELING_STANDARD.md`, `AGENTS.md`)** — Codifies our Blender Cycles 2048→1024 DirectX normal + raytraced AO + MaterialCraft PBR baking pipeline and dual studio/Vulkan visual verification gates.

### Improved
- **Engine & Rendering Optimization Pass** — Tightened hot-path GPU passes, shadow updates, and shader allocations for leaner frame times at identical visual fidelity.

### Fixed
- **Rocket-Opened Teensie Cages, `Knaar_10` Secret & `menu_20` Secret Door (`r3-sim`, `campaign.rs`)** — Teensie cages destroyed with a Shock Rocket now properly credit stage and campaign collection stats, `Knaar_10`'s mandatory pressure plate is no longer misflagged as a secret (the hidden Green Gem room is now marked instead), and Roméo Patti's ceiling secret door opens reliably when the target switch is struck.
- **Classic 2003 HUD Alignment, Hanging Lamps & Gameplay Polish (`hud_classic.rs`, `flame.rs`, `r3-sim`)** — Fixed Classic 2003 HUD element alignment, removed misplaced god-ray cards on static hanging lamps, fixed Infinite Helicopter behavior during fixed-camera sequences, restored Plum auto-targeting, and ensured Plums always hang stem-up on trees.
- **macOS CI Runner Fix (`.github/workflows/ci.yml`)** — Migrated CI from retired `macos-14` runners to `macos-15` so macOS checks pass reliably alongside Linux and Windows.

---

## [1.9.1] — 2026-12-28 — Classic 2003 Rayman 3 HUD (`F2`), macOS Release Fix & Automated Release Checksums / VirusTotal

### Added
- **Authentic Classic 2003 Rayman 3 In-Game HUD (`F2` Live Toggle, `hud_classic.rs`)** — Decodes the original 2003 HUD sprite sheets directly from the player's installed `tex32_*.cnt` archives (`sfx/ago_lifebar.gf`, `sfx/ago_score2.gf`, `sfx/score.gf`, `sfx/medaillon_sm.gf`):
  - **Top-Left Mechanical Odometer & Combo Meter:** Wooden-and-steel rolling-drum Score counter (auto-expanding cleanly to 6 drums at `100,000+`) plus the Purple→Gold `COMBO` mechanical 4-drum counter and glowing countdown timer bar.
  - **Bottom-Right Extending Lifebar, Superpower Wheel & Boss Bar:** Rayman's yellow capsule lifebar extending leftward with 6-cage upgrades, Rayman's eyes portrait medallion, concentric rainbow Laser-Washing Powder timer wheel with glowing `x2` multiplier badge, and stacked red Boss lifebar with villain portrait icon & nameplate.
  - **Original 3D Score Popups, Teensie Medallion & Zoom Bar:** Uses `sfx/score.gf` (`+10`, `+10 x2`, `+30`, `+30 x2`, `+100`, `+100 x2`, `+250`, `+250 x2`, `+1500`, `+1500 x2`, `-1`), top-right `medaillon_sm.gf` cage counter, and classic `- [L1] [R1] +` first-person zoom bar.
  - **Flexible Switching (`F2` & `HUD style` Setting):** Defaults to `Auto` (matches `F1` Classic 2003 graphics), and pressing **`F2`** anytime toggles Classic 2003 HUD ↔ Remastered HUD independently so players can also pair the Classic 2003 HUD with Remastered graphics (Photo Mode moved cleanly to **`F6`**).
- **Release `SHA256SUMS.txt` & Automated VirusTotal Scan Table (`release.yml`)** — Every GitHub Release now publishes full SHA-256 checksums and clickable per-platform VirusTotal report links (automatically uploading builds via VirusTotal v3 API whenever `VIRUSTOTAL_API_KEY` is configured as a repository secret).

### Fixed
- **macOS GitHub Actions Queue Cancellations (`ci.yml`, `release.yml`)** — Consolidated macOS `arm64` + `x86_64` release packaging onto a single `macos-15` runner (sharing one Cargo cache and cutting runner contention in half) while moving CI to the separate `macos-14` runner pool with branch concurrency cancellation so macOS builds publish reliably alongside Linux and Windows.

---

## [1.9.0] — 2026-12-28 — RecompLauncher Integration, 26 Achievements (Recomp + Standalone), Linux AppImage, Volumetric God Rays, Ocean Water & Bouncy Webs

### Added
- **Full RecompLauncher Support (`recomplauncher.json`, `launcher.rs`)** — Ships `recomplauncher.json` at the top of every release archive (Linux `.AppImage` & `.tar.gz`, Windows `.zip`, macOS `arm64`/`x86_64` `.tar.gz`) with Easy Setup (`Gamedatabin/fix.lvl` verification + optional Windows `nvidia.dlss` runtime), Straight to Game (`opens: "game"`), full Game Settings (Display, Graphics, Audio, Controls, Keyboard Bindings, and advanced Experimental Ray Tracing), Cloud Saves (`{data}/saves`), folder actions (**Open Mods Folder**, Saves, Logs, Screenshots, Clear Texture & NGX Cache), strict opt-in `{data}` write isolation (`RECOMPLAUNCHER_DATA` / `--data-dir`), Big Picture & controller glyph defaults (`RECOMPLAUNCHER_MODE` / `RECOMPLAUNCHER_PAD`), and automatic self-updater suppression under `RECOMPLAUNCHER=1`.
- **26 Achievements & Score Leaderboards — Standalone & Recomp Achievements (`achievements.rs`, `achievements.json`, `Extras → Achievements`)** — Track 26 catchy Rayman 3 milestones (*Shiny Beginnings*, *Glade Jeweler*, *Jailbreak in Clearleaf*, *Grand Minimus's Hero*, *Off the Beaten Glade*, *Master of Mysteries*, *I Spy a Matuvu*, *Eagle-Eyed Glade Watcher*, *Tiptoe Through the Tulips*, *Whispering Footsteps*, *Funky Fresh Cruiser*, *Disco Highway Legend*, *No Time for Murfy*, *Laser-Washing Connoisseur*, all 8 world clears, *Savior of the Glade*, plus *Postcard from the Glade* and *Time Traveler (2003)* bonus achievements) both locally (persisted in `saves/achievements.toml` with celebratory golden in-game toasts and an in-game **Extras → Achievements** trophy gallery) and live over the Recomp Achievements v1 IPC channel (`RL_SESSION`, rich presence, leaderboards, Ranked/Casual tracking, and `RL_ACH_TEST` test mode).
- **Portable Linux AppImage Packaging (`packaging/package-appimage.sh`, `release.yml`)** — Publishes a Type-2 SquashFS `remaster-havoc-<version>-linux-x86_64.AppImage` built on Ubuntu 22.04 (glibc 2.35) with `recomplauncher.json` at the AppDir root and an unpacked-safe `AppRun` entrypoint.
- **Linux 1-Click Static FFmpeg Installer (`video.rs`)** — Adds automatic 1-click download and installation of static LGPL `ffmpeg`/`ffprobe` binaries into the managed tools folder (`{data}/tools/ffmpeg` under RecompLauncher) for Bink `.bik` cutscenes on x86_64 and aarch64 Linux.
- **Game-Wide Volumetric God Rays & Colored Lens Flares (`flame.rs`, `flame.wgsl`, `effects.rs`)** — Replaced legacy 2D light-shaft cards everywhere with animated volumetric god rays and replaced legacy shimmer billboards with subtle light-source-colored optical lens flares.
- **Gerstner Ocean Water Shader & Interactive Water Froth (`water.wgsl`, `ripples.wgsl`, `level.rs`)** — Upgraded the Looming Sea (`sea_10`) boat ride with multi-octave Gerstner swells, deep ocean scattering, specular glints, and wake foam, and added self-healing parting water froth/slush across shallow waterways.
- **High-Res Deformable Spider Webs & Repeatable 3D LockJaw Chain (`deform.rs`, `level.wgsl`, `effects.rs`)** — Reworked bouncy spider webs with high-resolution silk strands and radial outward wave deformation when Rayman jumps on them, added soft parting/deforming cobweb cloth physics, and replaced the LockJaw tether sprite with a repeatable 3D metallic chain-link mesh cut dynamically to tether length.
- **High-Contrast Secret Finder Beacons & Directional Edge Arrows (`outline.rs`, `outline.wgsl`, `hud.rs`)** — Improved Secret Finder readability against bright backgrounds with high-contrast outlines and on-screen / screen-edge directional arrows pointing toward the nearest remaining secret or collectible.
- **Post-Game Cheats Unlock (`viewer.rs`, `main.rs`)** — The Pause → Cheats menu now unlocks automatically after finishing the Rayman 3 campaign (carried across all saves once beaten).

### Fixed
- **`menu_20` Ceiling Chimney Secret Rocket Trigger (`r3-sim`)** — Fixed Roméo Patti's Office ceiling chimney switch failing to trigger the hidden secret when struck with a Shock Rocket.
- **Boss-Only Health Bar & Peeking-Eye Splotches (`hud.rs`, `level.rs`)** — Removed targeted regular-enemy names above the boss bar so only active bosses display their name and health bar, eliminated dark splotches around peeking eyes (`intro_15`), fixed seamless non-cutoff cobweb borders, and refined walking/running water foley realism.

---

## [1.8.0] — 2026-12-28 — Ray-Tracing Stability, Mirrors & CRT Monitor, Dancing Flame Lights, Cast Bronze Statues & Realistic Water Foley

### Added
- **Live CRT Security Monitor (`Swamp_50` Control Room)** — Upgraded Count Razoff's surveillance screen (`water.wgsl::shade_crt_monitor`) with authentic curved-tube barrel distortion, rounded black bezel, RGB triad phosphor aperture grille, horizontal scanlines, subtle chroma convergence, rolling hum bar, and an in-bounds Grand Hall CCTV camera that never reveals outer void.
- **Shattered Floor Mirror Reflections (`Swamp_50`)** — Promoted Razoff's broken mirror shards (`maraisbego/raz_glass1.gf`) to live planar mirrors with subtle glass hairline scratches.
- **Game-Wide Dancing Flame & Candle Light Sources (`lights.rs`, `light_pass.rs`)** — Automatically aligned light sources to fire, hearth, torch, brazier, candle, and candelabra meshes across all levels and animated their light positions and live 768² shadow cubemaps (lively flickering motion for fires and fireplaces; slower, gentler sway for candles and candelabras) so grates, railings, and furniture cast naturally dancing shadows.
- **Realistic Fluid Water Foley (`audio.rs`, `water_activity.rs`)** — Synthesizes organic Paul-Kellet pink-noise fluid turbulence, multi-band water parting/swish/spray, scattered falling water-droplet splashes, and natural stride jitter with distinct non-repeating variants for jumping into water, running through water, and wading/walking.

### Improved
- **Polished Cast-Bronze Statues (`static_geo.rs`, `level.wgsl`, `ao.wgsl`)** — Eliminated accidental cobweb wind-billow sway on metallic statues, smoothed curved bronze contours (`78°` crease-aware PN-triangle refinement) while keeping flat pedestals and rifle plates razor-flat, and routed full-resolution reflections via packed smooth normals with anti-self-hit biasing.
- **Antique Vanity Wall Mirror (`Swamp_50`)** — Upgraded Razoff's wall mirror with live 4× MSAA planar reflections, subtle optical glass warps, diagonal hairline scratches, dusty smudges, aged silvering edge patina, and solid playing-camera collision so the camera can no longer clip behind the mirror.
- **Aspect-Correct Gossamer Spider-Silk Cobwebs (`level.wgsl`)** — Rewrote cobweb rendering with a 2×2 world-space UV Jacobian so circular orb-webs and draped catenary silk strands scale and tile cleanly across arbitrary doorway, stairwell, and rafter aspect ratios throughout the game without vertical stretching.
- **Natural Matte Skin & Hair for Rayman (`hero_rayman.rs`, `hero_pbr.rs`)** — Reworked Rayman's skin and hair roughness/specular response to look like soft organic skin and matte hair instead of sweaty plastic, while keeping dry wooden plank floors (`materials.toml`) authentically matte instead of wet glass.
- **Per-Pixel Material G-Buffer & Rock-Solid RT Stability (`ao.rs`, `ao.wgsl`, `gi_probes.rs`)** — Added an `Rgba8Unorm` material G-buffer preventing black-and-white reflection checkerboard artifacts and dry-wood shine, replaced coarse surfel shadow discs with crisp geometric + soft-cone screen-space contact shadows (eliminating `Wood_10` black polka-dot splotches and shadow pop-in), eliminated abrupt open-space lighting shifts, and made sector/quicksave transitions stutter-free.
- **Tile-Grout Doorway Floor Split (`Swamp_50`)** — Split the `Swamp_50` reflective-to-matte doorway floor transition precisely along the tile grout contour rather than an abrupt straight vertical band.

### Fixed
- **Floor Reflection Lattice Transparency (`Swamp_50`)** — Fixed the wrought-iron diamond lattice window and adjacent hall rendering as a solid black rectangle in checkered floor reflections (`no_reflection` scoped cleanly so Sector 281 reflects transparently).
- **Pitch-Black Peeking-Eye Hollows (`intro_15` & Game-Wide)** — Darkened inward-facing hollow interior geometry behind peeking-eye cards (`wood_oeil_01.gf`, etc.) to pure pitch black while leaving outer tree bark untouched so peeking eyes emerge organically out of darkness without exposing rectangular card borders.
- **Language Selector Pill Borders (`ui/theme.rs`)** — Fixed the segmented language selector overflowing past the top and bottom borders of its settings row container.
- **Secrets & Secret Finder Audit (`campaign.rs`)** — Audited per-stage secret definitions so mandatory breakable doors (e.g. Hoodlum Outpost) and phantom empty spots (e.g. Doctor's Trail vent pipe) are no longer counted or highlighted as false secrets.

---

## [1.7.0] — 2026-12-28 — Experimental Ray Tracing Suite, Redesigned Powerup Suits, Display/Graphics Settings & Secret Finder

### Added
- **Experimental Ray Tracing Suite (`Graphics → Ray Tracing · Experimental`)** — Three independent real-time toggles (default Off, auto-disabled in Classic 2003 `F1` mode, `F4` live toggle for RT-GI):
  - **RT Global Illumination (`gi_probes.rs`, `gi_probes.wgsl`, `ao.wgsl`)** — Replaces flat 2003 baked ambient lighting with a real-time 2-cascade world-space surfel SH-L1 probe clipmap (4,096 toroidal probes with recursive multi-bounce feedback and Chebychev anti-leaking), 4-ray spatiotemporal screen-space multi-bounce tracing, live flickering volumetric torches/portals, and crisp native-resolution demodulated albedo remodulation — carefully energy-balanced with soft multi-light highlight compression so light-dense meadows (`intro_15`), sunlit valleys (`Wood_10`), dark caves (`Tower_10`), and stained-glass halls (`Swamp_50`) all stay vibrant with zero light washout.
  - **RT Shadows** — 10-step non-skipping world-space surfel DDA + 12-step screen-space soft ray-traced sun and local torch/point-light shadows with 3×3 temporal variance clamping.
  - **RT Reflections** — All-angle hybrid screen-space + world-space surfel ray-traced reflections with probe fallback, tuned to biome surface glossiness, wet shorelines, ice, metal, and rain puddles.
- **Separated `Display` & `Graphics` Settings Tabs** — Reorganized both the **Main Menu Options** (`Display`, `Graphics`, `Audio`, `Controls`, `Data & Updates`) and **Pause Menu Settings** (`Display`, `Graphics`, `Audio`, `Controls`) with independent scroll state, updated gamepad `L1/R1` cycling, and CLI `--pause-graphics` / `--pause-controls` support.
- **Redesigned Laser-Washing Powder Powerup Suits & 3D Gear (`suit_costumes.rs`, `powerup_gear.rs`)** — High-resolution PBR costume texture & normal-map overhauls for all 5 Rayman powerup suits, brand-new hard-surface Sculta 3D models for **Throttle Copter** (multi-part helmet with translucent green-tinted visor showing Rayman's eyes + articulated rotor assembly) and **LockJaw** (sleek twin-jaw metallic grappling claws & wrist cuffs), and enhanced metallic/energy shaders on original **Heavy Metal Fist** & **Vortex** gloves.
- **Secret Finder Mode (`Pause → Cheats`)** — Optional cheat toggle rendering glowing through-wall outlines and beacons (`outline.rs` / `outline.wgsl`) around uncollected Matuvus, Tribelles, Teensie Cages, and stage secrets while filtering out ordinary gems and inert markers.
- **Hard-Surface Remastered Enemy & Boss Inorganic Props (`boss_props.rs`, `enemy_gear.rs`)** — Sculta CAD rebuilds with lean performance-baked silhouettes and dedicated 1024×1024 MaterialCraft PBR + OpenGL tangent-space normal atlases for Bégoniax's Giant Pitchfork, Reflux's Ceremonial Leptys Sceptre, Grim Keeper's Battle-Scarred Timber Shield, Knaaren Bronze Gong, and Forest Teensie's Carved Crook Staff, plus Razoff's Sniper Rifle, Bégoniax's Hammered Copper Cauldron Hat, Spinneroo's Kettlebells, Hoodboom's 6-bone Stilts, and Gumsi's Crown & Sceptre.
- **Complete 6-Row Dev Playground (111 Models)** — Organized every distinct Rayman 3 model into 6 compact, scale-matched showroom rows with per-row height-ruler walls, 3D ray-picked bay selection, and quick-jump row buttons.

### Improved
- **Volumetric 3D Steam Plumes (`flame.wgsl`)** — Replaced flat 2D steam cards with animated volumetric rising steam clouds.
- **Dedicated Boss Health Bar with Boss Name (`hud.rs`)** — Removed regular targeted enemy HP bars and kept a clean Boss Health Bar crowned with the active boss's name.
- **Character & Enemy Silhouette Smoothing** — Smoothed low-poly organic artifacts across characters and enemies with Loop subdivision and richer PBR surface detail.

### Fixed
- **Polished Reflective Floors Looking See-Through** — Fixed polished checkered and mirror floors (`Swamp_50`, etc.) rendering solid and mirror-reflective instead of translucent (`water.wgsl` / `level.rs`).
- **False Secret Triggers & Missing Secret Popups** — Fixed `Tower_10` mandatory break-doors falsely triggering a secret popup, fixed `menu_10` (Otto Psi's Office) basement secret triggering `Secret (1/1)`, and fixed Secret Finder highlighting random gems or missing Tribelles.
- **Pause → Cheats Powerup Suit Names** — Corrected misassigned powerup suit labels in the Cheats menu.
- **Gameplay, Effects & Geometry Fixes** — Fixed blocking level geometry obstructing Rayman's path, eliminated the stray flame when leaving first-person look mode (`LaunchAGO 10025`), rendered `Wood_50` stomped enemy juice splats (`LaunchAGO 157` / `cagjuice.gf`) as flat alpha-blended ground decals instead of glowing flames, and fixed Master Kaag's `Wood_50` victory animation gliding into the floor on incompatible skeleton-hierarchy morphs.

---

## [1.6.0] — 2026-12-27 — Full Character & Enemy PBR Material Overhaul, Pause Stats & Gameplay Fixes

### Added
- **Original-Geometry Character & Enemy PBR + 512×512 Texture Enhancement Pipeline** — Upgrades **106** character, companion, fairy, Teensie, Hoodlum, creature, and boss textures purely at runtime (clamped Catmull-Rom upscaling, adaptive edge clarity sharpening, RNM-blended multi-scale Sobel + procedural micro-normals, and zero binary bloat) while preserving authentic 2003 geometry, bones, facial morphs, and skin swaps:
  - **Companions, Allies, Fairies, Teensies & Gumsi:** Globox (subtle smooth amphibian pebble-scales, low-specular ceiling, scale-free smooth hands & Beer-Lambert SSS, plus blinking eyes, sunglasses & frozen ice), Murfy (+ translucent ladybug wings & manual), André (matte roughness-masked 3D shell fur + fur-free glossy eye/teeth + translucent wings), Ludivine, Luisane, Fairy Lum, Ly, Otto Psi, Roméo Patti, Gonzo, Grand Minimus, Mountain & Forest Teensies, Teensie Highway Guard, Gumsi (+ carved stone/turquoise crown & Leptys sceptre), Flab, Glute & Dwarf.
  - **All Hoodlums & Contraptions:** Hoodmongers (Standard, Officer/Elite, Soldier & Leptys L15), Slapdash (+ paddle), Hoodboom (+ wooden stilts), Hoodstyler (+ metal pack & sail), Hoodsorcerer (starry velvet + gold embroidery), Grim Keeper (+ timber shield), Heckler (+ riveted iron helmet & leather harness), Spinneroo, Lavomatrix, Hoodoctor, Funkyboard, Armaguiddon Shuttle & machines.
  - **Knaaren, Creatures & All Bosses:** Knaaren Warrior & Gong, Muddibog (3D fur + glowing eyes), Ninja Crab, Swamp Piranhas, Toad, Giant Turtle, Cave Bat, Mouse, Water Bug, Bird, Verdule, Padlock Creature, Francesco, Bégoniax, Count Razoff, Master Kaag, Céloche, Horrible Machine (with iridescent cockpit bubble) & Razorfly, Xowar (3D fur), and all 3 Reflux boss forms.
- **Upgraded Character PBR & Fur Shaders (`level.wgsl` & `fur.wgsl`)** — Added Charlie-style microfiber cloth sheen for woven fabrics, reserved HDR self-emissive tagging for glowing Hoodlum eyes/runes/bioluminescence, alpha-cutout/blend preservation, and roughness-masked 3D GPU shell fur that keeps eyes, teeth, skin, and alpha cutouts fur-free.
- **In-Game Pause Menu Stage Collection Stats** — Anchored a vertical collection stats panel to the left of the Pause Menu displaying live stage Teensie Cages, Matuvus, Tribelles, Secrets, overall progress bar, and world totals.

### Improved
- **Authentic Character Geometry Restored** — Restored original 2003 character & enemy models (Globox, Murfy, André, Knaaren, Hoodmongers, Slapdash, Hoodboom, Hoodstyler, Hoodsorcerer) while keeping smoothed Rayman, Teensie's sculpted crown, and all remastered props, weapons, vehicles, Black Lums, Matuvu, and Tribelles.
- **Material Fixes** — Fixed Hoodoctor (`charact/cagoufiole.gf`) so it renders as Hoodlum cloth instead of purple `liquid_glass`, and upgraded Gumsi's crown (`charact/gum_crown.gf`) to carved desert sandstone + bronze/turquoise inlay PBR.

### Fixed
- **Rayman Side-Face Dark Smudges** — Fixed Rayman's coarse invisible `shadowlod.gf` proxy part corrupting smooth snout/cheek vertex normals during hero subdivision and toned down face cavity Sobel weight.
- **Clearleaf Forest (`Wood_10`) Breakable Skull Door** — Fixed `BEN_Gen_break_canyon` (`NIK_mSpoBreakDoor`) ignoring Heavy Metal Fist punches and target lock-on.
- **Plum Stake Lock-On & Throw Physics** — Fixed Rayman/plum lock-on onto invisible wooden stakes (`NIK_mPlumMagnet`) and fixed thrown plums spiraling in a corkscrew by gating pitched-axis projection to local-axis speed proposals.
- **Clearleaf Forest (`Wood_19`) Globox Bubble Spawning** — Kept hidden `cheap_lists` owners synced so Globox's bouncy plum-juice bubbles render as bubbles instead of floating standing Globoxes.
- **Stitched Canvas Barn Wall Camera Collision (`Wood_19`)** — Kept stretched structural tent/barn walls (`stiffness >= 0.8`) solid to the playing camera while allowing loose hanging curtains/banners (`stiffness < 0.8`) to stay camera-transparent.

---

## [1.5.0] — 2026-12-27 — Sculpted Characters & Props, GPU Compute Skinning & Performance Overhaul

### Added
- **Major Wave of Optional Sculpted & MaterialCraft 3D PBR Models (`Updated Models` / hotkey `M`)** — All toggleable back to classic 2003 meshes at any time:
  - **Sculpted Organic Characters & Enemies (Blender High-Poly Sculpt → Retopo → OptiX Cycles Normal/AO/PBR Bake):** **Globox** (amphibian skin with subtle subsurface scattering), **André** (fuzzy shell-fur Black Lum leader), **Murfy** (translucent ladybug-style veined wings), **Matuvu** (smooth leg/foot rigging & SSS), **Knaaren Warrior** (chiseled gaunt anatomy, attached jaw & baked surface relief), **Hoodboom / Artilleur** (21-bone grenadier, charred 3D crown hat, 6-bone lashed stilts & raised-strap grenades), **Hoodmongers (Standard, Elite, Officer & Soldier)** with reworked Blunderbuss & Plum-Juice Grenade Flask, **Hoodstyler**, **Hoodsorcerer**, **Slapdash**, **Black Lums**, **Tribelles**, and **Hero Upgrades** (smoothed Rayman & Teensies with sculpted Teensie Crown).
  - **Reworked World Props & Vehicles:** **Piggy Bank** (beveled crude wooden legs & riveted iron bands), **Plum Juice Barrel** (brass tap, squiggly plum drawing & integrated staves), **Teensie Cage** (flush dark interior inset & beveled corner brackets), **Forest Plum** (fruit & leaf subsurface scattering), **Hoodlum Balloon**, **Hoodlum Dirigible**, **Factory Oil Lamp**, **Bouncy Mushroom**, **Switchball**, and **Wooden Stake**.
- **Shell-Fur Rendering Pipeline** — Multi-shell fuzzy hair shader (`fur.wgsl`) with distance LOD for Black Lums and André.
- **Expanded Single-Row Dev Playground** — Taller, pushed-back metric wall lining up 70+ characters, enemy variants (all Hoodmongers, André, Globox, Hoodboom, Knaaren), and props in a single continuous row.

### Improved
- **GPU Compute Character Skinning (`skin.wgsl`) & Massive CPU Speedup** — Offloaded rigid, linear-blend, and dual-quaternion character skinning plus sector lighting onto a single GPU compute pass, boosting frame rates up to 3×–20× in character-heavy scenes (Dev Playground 71 bays: `47 → ~988 FPS`; `Wood_11`: `133 → 440 FPS`; `Wood_50`: `178 → 732 FPS`; `Knaar_10`: `245 → 742 FPS`).
- **Normal-Baked Mesh Optimization & Smart LOD** — Decimated the 11 heaviest sculpted models (`135k → 96.5k` triangles total) while re-baking 100% of their sculpted surface detail into tangent-space normal/PBR atlases, paired with radius-scaled reworked-model distance LOD and tighter shadow-pass AABB culling.
- **Raised Leather-Strap Normal Relief on Grenade Bottles** — Re-baked Hoodboom's 4 grenades and updated the standalone Plum-Juice Grenade Flask with steep chamfered bevel normals, contact shadows, overlapped X-crossings, and recessed saddle stitching so the leather straps visibly stand off the glass bottles.
- **Translucent Wings** — Added subtle ladybug-style wing translucency across Murfy, Tribelles, and flying fairies.

### Fixed
- **Hero Double-Tessellation & Rayman Smoothing** — Prevented double PN-triangle subdivision on hero meshes and smoothed Rayman's hands and hard geometric edges.
- **First-Person Camera Stray Flames** — Fixed two stray small flame sprites appearing in first-person view.
- **Classic 2003 Factory Oil Lamp** — Fixed broken geometry when playing with Classic graphics (`F1` / `M`).
- **Dev Playground Bay Cycling** — Fixed cycling through showcase models getting stuck after the Plum Juice Barrel.

---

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
