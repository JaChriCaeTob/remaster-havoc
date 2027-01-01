//! Structured in-game release history & patch notes for Remaster Havoc.
//!
//! Kept in sync with root `CHANGELOG.md` and `CARGO_PKG_VERSION`.

/// Category badge for a group of patch-note entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Improved,
    Fixed,
}

impl ChangeKind {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            ChangeKind::Added => "Added",
            ChangeKind::Improved => "Improved",
            ChangeKind::Fixed => "Fixed",
        }
    }
}

/// A grouped list of patch notes under a single category (`Added`, `Improved`, `Fixed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeGroup {
    pub kind: ChangeKind,
    pub items: &'static [&'static str],
}

/// One published release of Remaster Havoc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseNotes {
    /// Clean SemVer without leading `v`, matching `Cargo.toml` (e.g. `"1.3.0"`).
    pub version: &'static str,
    /// Release headline / theme.
    pub title: &'static str,
    /// Release date (`YYYY-MM-DD`).
    pub date: &'static str,
    /// One-line summary shown in compact cards and the Version History header.
    pub summary: &'static str,
    /// Concise bullet highlights displayed directly on the Main Menu home card.
    pub highlights: &'static [&'static str],
    /// Detailed categorized patch notes displayed on the dedicated Version History screen.
    pub sections: &'static [ChangeGroup],
}

/// Complete chronological release archive (newest first).
pub const RELEASES: &[ReleaseNotes] = &[
    ReleaseNotes {
        version: "1.16.1",
        title: "Factory Crates Steep-POM Displacement, Outer Refinery Secret & Dark Lum Collectible Red Lums",
        date: "2027-01-01",
        summary: "Adds zero-extra-geometry physical Steep-POM displacement for Hoodlum HQ crates, registers the hidden Outer Refinery (Fact_40) Bonus Room secret (17 total), fixes grimaced Dark Lum Red Lums so they are reliably collectible, and reworks spawned Red Lums into 3D glowing winged fairies.",
        highlights: &[
            "Factory Crates Steep-POM Displacement: High-impact Cycles-baked normal/height/roughness parallax occlusion depth with glossy glass bottles, recessed timber slats, and parallax self-shadowing at zero extra triangle cost.",
            "Dark Lum Grimace Fix & 3D Red Lums: Grimacing on Dark Lums now reliably heals (even on cage-extended HP bars or while sprinting) and despawns cleanly at full HP, upgraded in Modern mode to a 3D glowing ruby Red Lum with four fluttering veined fairy wings and sparkles.",
            "Outer Refinery (Fact_40) Missing Secret: Registered Salle 1's hidden under-floor Bonus Room (17 total campaign secrets) with automatic Secret Finder tracking.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Factory Crates Physical Steep-POM Displacement (materials.toml, modern.rs, render/level.rs, render/level.wgsl): Added zero-extra-geometry Mode 12 physical Steep Parallax Occlusion Mapping for factory/box.gf and factory/fac_boxbase.gf with Cycles OptiX baked albedo/normal/height/roughness textures, exact signed-determinant tangent Jacobians for mirrored UVs, top-plane sticker pinning, parallax self-shadowing, and instant Classic F1 revert.",
                    "3D Glowing Winged Spawned Red Lums (r3-sim/src/effects.rs, render/effects.rs): Upgraded grimaced Dark Lum Red Lums in Modern mode to a 3D volumetric ruby core with 4 fluttering translucent veined iridescent fairy wings, orbiting energy halo, dynamic wake ribbon, and twinkling ruby-gold sparkles, while keeping deduplicated crisp sprites in Classic 2003 (F1).",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Grimaced Dark Lum Collectible Red Lums (r3-sim/src/world.rs): Lifted the global Int_62 heal ceiling to match cage-extended max HP, added smooth sprint catch-up so homing Red Lums reliably orbit, heal +4 HP, sync global.hit_points, and despawn, redirected visible full-HP Red Lums if Rayman takes damage mid-flight, replaced cone-only NOT_ON_SCREEN with a perspective frustum so full-HP Lums exit smoothly instead of hovering forever, and woke grimaced Dark Lums immediately from brain_freq sleep.",
                    "Outer Refinery (Fact_40) Missing Secret (r3-sim/src/campaign.rs, r3-sim/src/world.rs, src/achievements.rs, achievements.json): Registered Salle 1's under-floor wooden-crate Bonus Room (OLP_GenCamCut_BonusRoom) as Fact_40's secret (16 -> 17 total secrets) with Secret Finder support and synced 5-language Master of Mysteries descriptions.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.16.0",
        title: "World Prop & Architecture Remaster (Waves 1–5 + Giant Veined Mushrooms), 4-Layer QC & RecompLauncher Achievements",
        date: "2027-01-01",
        summary: "Massive 5-wave AAA Cycles PBR prop, architecture, boss & shader remaster across all 61 levels plus sculpted giant veined mushrooms, a 4-layer automated QC & F10 replay pipeline, RecompLauncher achievements, −70% mesh footprint optimization, and mount_50/Photo-Mode fixes.",
        highlights: &[
            "Waves 1–5 & Giant Veined Mushrooms: Hundreds of upgraded 3D props, braided ropes/nets/chains, breakable doors, 3D Knaaren teeth walls, Céloche submarine boss, refractive Teensie Highway laser tracks, Razoff mansion & Fairy Council architecture, breakable snowmen, Forest Teensie wizard hats, and sculpted coral-veined mushrooms with radial gills.",
            "4-Layer QC & F10 Gameplay Replays: Press F10 mid-level (or pass --record) to capture deterministic .r3rec clips and verify all 61 levels across sim, Vulkan GPU perf, visual diff, and headless replays.",
            "Mesh Optimization & Bug Fixes: Cut new mesh binary footprint by 70.3% and instanced tris by 33.2%, fixed RecompLauncher achievement triggers, hid stray mount_50 snowman rubble stages, and fixed a Photo-Mode crash on snow.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Waves 1–5 World Prop, Architecture & Shader Remaster: Cycles OptiX baked PBR 3D replacements across all 61 levels covering braided ropes/nets/chains, Factory railings, Temple filigree, Raykart, Plum Machine, refractive titanium/gold Teensie Highway laser tracks, grunge breakable doors, 3D Knaaren climbable teeth walls, Céloche boss & turret, Razoff mansion furnishings, Knaaren portcullis/braziers/eggboxes, Fairy Council Gothic portals & obsidian-sealed sockets, Forest Teensie velvet wizard hats, bare-chrome naval shaders, boss arena VFX, and Steep POM architectural reliefs.",
                    "Giant Veined Mushrooms (render/giant_veined_mushroom.rs): Sculpted 6-lobed coral-magenta veined mushroom caps with wavy radial underside gills, fluted olive-to-plum stalks, top mini-shroom buds, base root nodules, and water-lily triple-sprout cushions across intro_15, intro_10, menumap, crush, Wood_10, ten_map, and commando.",
                    "4-Layer Automated QC & Deterministic Replay Pipeline (src/qc/, src/replay.rs, tools/qc_sweep.py, docs/QC.md): Headless 61-level simulation & Vulkan GPU regression baselines plus live F10 / --record .r3rec gameplay clip capture and --replay verification.",
                    "RecompLauncher Achievements Integration (achievements.json, src/achievements.rs): Published full achievement manifest and fixed gem-tier and five-suit unlock tracking.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Waves 1–5 Mesh Optimization: Normal/UV-preserving decimation and lossless 4-decimal compaction across all 119 new OBJ assets, cutting unique triangles by 27.2%, instanced triangles by 33.2%, and embedded OBJ footprint by 70.3% (23.61 MB -> 7.01 MB).",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "mount_50 Snowmen Rubble Visibility (r3-sim/src/world.rs): Initialized deactivated stage-2 snowman rubble SPOs I4, I6, and I11 as hidden at level start so spare hats and planks never sit beside intact snowmen before being punched.",
                    "Photo-Mode Snow Crash (render/level.rs): Replaced player_info.unwrap() in deform_stamps() with a safe fallback to actor facing so entering Free-Cam/Photo Mode while standing on snow never panics.",
                    "Swamp_50 Spawn & Camera Polish (r3-sim/src/world.rs, r3-sim/src/camera.rs): Fixed Rayman starting partially sunk at Swamp_50 entrance and tightened camera grounding.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.15.1",
        title: "macOS .app Zip Packaging for RecompLauncher & Linux AppImage CI Hardening",
        date: "2026-12-30",
        summary: "Adds ad-hoc signed macOS Remaster Havoc.app .zip archives (arm64 & x86_64) with recomplauncher.json at zip root for native RecompLauncher macOS installs, and adds retry hardening for Linux AppImage builds in CI.",
        highlights: &[
            "macOS .app .zip Releases: Ships ad-hoc code-signed Remaster Havoc.app with recomplauncher.json directly inside remaster-havoc-1.15.1-macos-arm64.zip (Apple Silicon) and macos-x86_64.zip for native RecompLauncher macOS support.",
            "Linux AppImage CI Hardening: Added automatic retry handling when downloading appimagetool so transient GitHub 502 errors no longer drop Linux AppImage release uploads.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "macOS .app Zip Bundles (packaging/package-macos-app.sh, .github/workflows/release.yml, recomplauncher.json): Builds self-contained ad-hoc signed Remaster Havoc.app bundles alongside recomplauncher.json inside macos-arm64.zip and macos-x86_64.zip, adding Remaster Havoc.app to start.program while keeping .tar.gz archives for existing standalone updater compatibility.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Linux AppImage CI Reliability (packaging/package-appimage.sh): Added curl --retry 5 --retry-delay 5 --retry-all-errors around appimagetool downloads so transient GitHub 5xx errors recover automatically.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.15.0",
        title: "Final Boss Remaster, Refractive Glass Energy Shields, 3D Knaaren Tower Grates, Boss HUD & Skinning Fixes, and Windows Installer Fix",
        date: "2026-12-30",
        summary: "Adds 3D forged Knaaren Tower lattice grates with procedural PBR metalwork, reworks all energy shields game-wide into translucent refractive colored-glass force walls, brightens the final bossfight arena and replaces Reflux's fire orb with a purple dark-magic orb & crackling purple lightning, fixes Dual-Quaternion skinning stretching on Reflux's jaw and back crystal, fixes boss health bars game-wide & Tower_40 Phase 3 dissolving stone timing, and fixes the Windows Inno Setup installer colon error (Issue #4).",
        highlights: &[
            "Unified Translucent Refractive Glass Energy Shields across the entire game (Tower_40 rune shield, lept_15 back orb & repel dome, Knaaren & Hoodsorcerer shields) with optical screen-space refraction, subtle runes, and zero HDR blowout.",
            "3D Forged Knaaren Tower Grates (tow_grid2.gf / tow_grid.gf) + brightened final bossfight (lept_15) lighting with a swirling volumetric purple dark-magic orb and orbiting purple lightning arcs.",
            "Critical Fixes: Eliminated Reflux's jaw & back-crystal stretching (strict orthonormal/scale-matched DQS fallback), fixed live boss health bars game-wide, fixed Tower_40 Phase 3 stone-block dissolve timing, and fixed the Windows Inno Setup installer colon error (Fixes #4).",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "3D Forged Knaaren Tower Lattice Grates (render/tower_grate.rs, render/level.rs): Replaced 2D cutout grate meshes in Tower_40, Tower_10, and Tower_20 with surface-conforming 3D forged bronze-iron diagonal bars, beveled diamond collars, hammered brass dome rivets, and curled scroll-hooks paired with a 512x512 procedural PBR atlas (Classic F1 & Original Models M untouched).",
                    "Purple Dark-Magic Orb & Orbiting Lightning VFX (r3-sim/src/effects.rs, render/flame.wgsl, render/effects.rs): Upgraded Reflux's final-stage projectile in lept_15 from a small flame into a swirling volumetric purple arcane orb wrapped in 3 crackling purple lightning arcs.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Unified Refractive Glass Energy Shields (render/crystal.wgsl, render/level.rs, render/characters.rs): Reworked every energy shield in the game into a Stage 3 alpha-blended colored-glass force wall with Beer-Lambert transmission, curved refraction, prismatic dispersion, delicate etched runes, Fresnel reflections, and soft-knee HDR capping.",
                    "Final Bossfight (lept_15) Arena Lighting (render/lighting.rs, render/characters.rs, render/level.rs): Lifted crushed negative-RLI shadows and zenith-only directional light with balanced 360-degree stormy amethyst lighting, sky rim, and warm magma chest bounce.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Dual-Quaternion Skinning Stretching (render/characters.rs, render/skin.wgsl): Tightened orthogonality and matching-scale checks for GPU & CPU DQS so scaled/sheared squash-and-stretch bones fall back cleanly to exact affine LBS, eliminating Reflux's stretched jaw during attacks and back-crystal tearing when hit.",
                    "Game-Wide Boss Health Bar HUD & Tower_40 Phase 3 Stone Blocks (r3-sim/src/game_flow.rs, r3-sim/src/world.rs): Fixed live boss HP tracking for Tower_40 Reflux (Int_32), Twin Airships, Razoff, and lept_15 defeat cutscenes, reset Phase 2's leaked 1.3x anim rate entering Phase 3, and smoothed Act 2 stone-block shatter dissolution.",
                    "Windows Inno Setup Installer Error (packaging/windows/remaster-havoc.iss, packaging/windows/install.ps1, .github/workflows/ci.yml): Removed the illegal colon from the hidden Start Menu group and shortcut filenames (Fixes #4), added a CI static validator + ISCC compile check, and expanded GOG/Ubisoft Connect auto-detection.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.14.0",
        title: "Instant Lazy Startup, Branded Loading Screens, Cutscene Theater & Soundtrack Jukebox, Fairy Council Menu Ambiance & Major QOL Suite",
        date: "2026-12-30",
        summary: "Makes the Main Menu responsive immediately via lazy background shader compilation, adds branded animated loading screens, Cutscene Theater & Soundtrack Jukebox with live 16-band equalizer, Fairy Council menu BGM + animated blurred bokeh background, 9 QOL upgrades (ultrawide HUD safe zone, brightness/contrast, auto-pause & background mute, speedrun HUD, camera tuning, rolling 3-slot checkpoints, expanded Shift+F3 perf graph), dynamic auto-sizing UI layout & scroll safezones, and RecompLauncher/FFmpeg/load-time hardening.",
        highlights: &[
            "Instant Main Menu startup via lazy background shader compilation, parallel two-phase GPU pipeline init, persistent GPU shader cache, cached texture index & shared FIXE.HXC sound cache, lazy RT-GI surfels, and branded animated loading screens.",
            "New Extras Cutscene Theater (.bik browser) & Soundtrack Jukebox (live 16-band spectrum equalizer, pure-vector controls, scrollable world filter strip), plus Fairy Council Main Menu music (Play_MIt_Con_01IntroA_00) and an animated Gaussian-blurred Fairy Council bokeh background.",
            "Major QOL & UI Polish: Auto-Pause on focus loss + Background Mute, Ultrawide HUD safe zone (21:9 / 16:9), Brightness & Contrast calibration, Controller Invert-X & Prompt Style, Camera Distance & Auto-Center, Score-Attack/Speedrun HUD, Rolling 3-slot Stage Checkpoints, Shift+F3 64-frame Performance HUD, Clear Shader Cache, dynamic auto-sizing settings rows, universal ScrollArea safezones, and RecompLauncher Windows path & FFmpeg download fixes.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Fairy Council Main Menu Ambiance (ui/menu_bg.rs, ui/extras_gallery.rs): Streams Rayman 3's Fairy Council Entrance theme (Play_MIt_Con_01IntroA_00) seamlessly off the UI thread with smooth fade-in, live volume/mute sync, and automatic handoff to gameplay, cutscenes, and the Jukebox — paired with a velvety Gaussian-blurred animated Fairy Council background, drifting aurora clouds, and multi-depth bokeh fireflies in both Dark and Light modes.",
                    "Extras Cutscene Theater & Soundtrack Jukebox (ui/extras_gallery.rs): Browse and play all discovered .bik story & bonus cutscenes in fullscreen, or listen to Rayman 3's original DARE .HXC world soundtracks with a live 16-band bandpass spectrum equalizer, seekable progress bar, pure-vector transport controls, and a bounded scrollable world filter strip with smooth gradient edge fades.",
                    "Branded Animated Loading Screens (ui/loading.rs, assets/banner.png): Full-bleed branded loading screens with smooth Ken Burns drift, animated Lum progress bar, live stage/shader counters, and localized gameplay tips during lazy shader waits and level loading.",
                    "Major Quality-of-Life Suite (settings.rs, hud.rs, hud_classic.rs, post.wgsl, viewer.rs, save.rs, fps.rs): Added Auto-Pause on focus loss & Mute in background, Ultrawide HUD safe zone (Edge / 21:9 / 16:9), Brightness & Contrast post-FX calibration, Mouse/Controller Invert-X & manual Xbox/PlayStation/Nintendo prompt style override, Camera Distance & Auto-Center, Score-Attack / Speedrun HUD (Stage & Campaign IGT + live combo decay bar), Rolling 3-slot Stage Checkpoints, Expanded Shift+F3 64-frame frametime graph with 1% low & GPU/DLSS telemetry, and a Clear Shader Cache button.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Instant Non-Blocking Startup & Faster Level Loading (main.rs, render/mod.rs, render/level.rs, audio.rs, data.rs): Deferred GPU pipeline compilation to a parallel background worker so the Main Menu opens immediately (only showing the branded loading screen if you launch a level before shaders finish), parallelized level geometry/AI/sound loading, cached the CNT texture index and FIXE.HXC sound bank, and made RT-GI surfels build lazily on demand when Modern lighting is toggled on.",
                    "Dynamic Auto-Sizing Settings & Universal UI Safezones (ui/mod.rs, ui/theme.rs, ui/progress.rs, ui/changelog_ui.rs, viewer.rs): Added 8px all-around scroll safezone padding so focus rings and borders never clip against viewports, and rewrote settings, cheats, and keybind rows to dynamically expand vertically and wrap segmented controls cleanly across all 5 languages and UI scales.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Missing Monospace Glyphs & Jukebox Overflow (ui/theme.rs, ui/extras_gallery.rs): Registered bundled UI fonts into egui 0.38's FontFamily::Monospace so timestamps and Shift+F3 readouts never render tofu rectangles, replaced Unicode transport symbols with crisp vector icons, and bounded the Jukebox world bar and Back button cleanly within the panel.",
                    "RecompLauncher Windows TOML Paths & FFmpeg Installer (settings.rs, video.rs, render/pipeline_cache.rs): Escaped Windows backslashes cleanly as forward slashes with automatic self-healing for malformed game_dir lines, hardened FFmpeg downloads with curl -fsSL + HTTP status checks, and hardened GPU shader cache validation.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.13.1",
        title: "Modular Graphics Toggles, Decoupled Modern Lighting & Optical Shock Rocket Shockwave",
        date: "2026-12-30",
        summary: "Adds independent toggles with localized descriptions for Modern models, Updated textures, Modern water & glass, Modern foliage & cloth, Modern effects & atmosphere, and Modern lighting (moved out of Experimental), allowing Ray Tracing on original 2003 textures and environments; fixes Doctor's Office and Shock Rocket black refraction patches; and upgrades the Shock Rocket blast wave to a clean colorless optical edge-refraction shockwave.",
        highlights: &[
            "Independent modular toggles in Main Menu, Pause Menu (all 5 languages), and RecompLauncher for Modern models, Updated textures, Modern water & glass, Modern foliage & cloth, Modern effects & atmosphere, and Modern lighting.",
            "Modern lighting (RT Global Illumination, RT Shadows, RT Reflections) moved out of Experimental with a heavy-performance note and completely decoupled from textures and environment upgrades, letting you play with original 2003 assets + Ray Tracing only.",
            "Fixed Doctor's Office and Shock Rocket black refraction patches and upgraded the Shock Rocket blast wave into a pure, colorless edge-refraction optical shockwave.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Independent Modular Graphics Toggles (settings.rs, ui/mod.rs, viewer.rs, recomplauncher.json): Split visual upgrades into Modern models, Updated textures, Modern water & glass (+ Water ripples), Modern foliage & cloth, Modern effects & atmosphere, Character shadows, Dynamic level lighting (+ Light shadows), and Modern lighting (+ RT GI, RT Shadows, RT Reflections), each with localized descriptions across English, Français, Español, Italiano, and Deutsch.",
                    "Original 2003 Textures + Ray Tracing Support (render/mod.rs, level.wgsl, post.rs): Decoupled Modern lighting (RT) from texture, model, water, foliage, and VFX upgrades so you can run original 2003 textures and environments with just Ray Tracing enabled. Existing settings.toml files migrate seamlessly.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Colorless Optical Shock Rocket Shockwave (crystal.wgsl, r3-sim/src/effects.rs): Upgraded the Shock Rocket explosion wave into a pure, achromatic, exaggerated edge-refraction lens wave with zero color tint or dispersion and removed the colored lightning ring.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Doctor's Office & Shock Rocket Black Refraction Patches (level.rs, mod.rs, flame.rs, vfx_props.rs): Routed plasma core draws to alpha blending, moved refractive VFX (shockwaves, Doppler cones, ghostly trails, heat haze, vortex cyclones, and bubbles) into the post-blend Stage 3 pass sampling the resolved backdrop, and prevented unclipped BlastSmoke clouds from leaving dark patches.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.13.0",
        title: "Automatic ubi.ini & Locale Detection, 5-Language Menus & Volumetric Vortex Cyclone",
        date: "2026-12-29",
        summary: "Automatically detects the player's language from Rayman 3's ubi.ini (and OS locale fallback) plus custom install paths via ubi.ini Directory= and Windows Registry; translates every Main Menu, Options, Level Select, Pause, Cheats, Photo Mode, HUD, and Achievement screen across English, Français, Español, Italiano, and Deutsch; replaces the 2D Vortex attack with a 3D volumetric raymarched cyclone; fixes rolling snowball object-space snow, mount_50 & tower_20 secrets, and looping timer-switch expiry audio.",
        highlights: &[
            "Automatic first-launch language & install detection from Rayman 3's ubi.ini (Windows, VirtualStore, Wine/Lutris/Heroic/Bottles/CrossOver/Whisky), Windows Registry (Ubi Soft & GOG), and OS locale fallback — strictly respecting saved settings.toml overrides.",
            "Full live 5-language UI translation (English, Français, Español, Italiano, Deutsch) across every Main Menu screen, 9-world Level Select, Options, in-game Pause Menu, Cheats, Photo Mode, HUD overlays, Secret Finder badges, and all 26 Achievements.",
            "Volumetric 3D Vortex Cyclone VFX (28-step raymarched swirling emerald funnel with cyclonic optical refraction, 3 helical slipstream ribbons & orbiting sparks), object-space rolling snowball snow material, secret tracking fixes (tower_20 lever & mount_50 ice cave), and looping timer-switch expiry audio fix.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Automatic ubi.ini & OS Locale Language Detection (r3-data/src/install.rs, settings.rs, main.rs): On first launch (or when settings.toml has no explicit language key), reads [Rayman3] / [Rayman 3] Language= from ubi.ini (handling UTF-8, UTF-16 BOM, and CP1252 localized spellings like Français/Español across Windows, UAC VirtualStore, and Wine/Lutris/Heroic/Bottles/CrossOver/Whisky prefixes) with automatic OS locale fallback. Saved settings.toml choices always take precedence and ubi.ini is never modified.",
                    "Custom Install Path Auto-Discovery (r3-data/src/install.rs): Reads ubi.ini Directory= (mapping Wine drive letters cleanly to host prefix paths) and Windows Registry keys (HKLM\\SOFTWARE\\{WOW6432Node,}Ubi Soft\\RAYMAN 3\\InstallDir and GOG 1207658930) to find custom Rayman 3 install folders automatically.",
                    "Full 5-Language Menu, Pause, HUD & Achievement Localization (i18n.rs, ui/*, viewer.rs, hud.rs, achievements.rs): Translates every screen, setting, world/stage name, powerup suit, cheat, Photo Mode tool, Secret Finder tag, stat popup, and all 26 achievements across English, Français, Español, Italiano, and Deutsch with live instant switching.",
                    "Volumetric 3D Vortex Cyclone VFX (vortex_fx.rs, crystal.wgsl Mode 9, level.rs): Replaces the 2D Vortex attack cards in Modern mode (Classic 2003 F1 preserved) with a 28-step raymarched 3D emerald cyclone featuring organic turbulent wisps, hollow twisting core, cyclonic background refraction, 3 smooth 80-segment helical wind ribbons, orbiting air sparks, and a live dynamic emerald point light.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Object-Space Rolling Snowball Material (vfx_props.rs, level.wgsl): Replaced Bay #108 rolling snowballs with a seamless octahedral lumpy snow sphere whose snow clumps, analytical bumps, and Frostbite micro-crystal glitter evaluate in object space and roll rigidly with the snowball.",
                    "GitHub Actions macOS Runners (.github/workflows/ci.yml, release.yml): Migrated primary macOS builds from retired macos-14 to macos-15 Apple Silicon with macos-15-intel fallback.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Looping Timer-Switch Expiry Audio (r3-data/src/sound.rs, r3-sim/src/sound.rs, audio.rs): Separated continuous ambiance beds (Play_AL*) from one-shot ambiance SFX so Play_BDr_TimerOff01 (flash_10 timer switches) and other one-shot ambiance cues honor their non-looping metadata and layer cleanly without repeating forever.",
                    "Secret Tracking & Secret Finder Accuracy (r3-sim/src/campaign.rs, render/level.rs, achievements.rs): Mapped tower_20's secret to the ground statue lever (PSY_MAT_Gen_Switch_Ground_I1) instead of the ordinary wooden breakdoor, registered mount_50's hidden ice minecart cave Green Gem (PSY_NIK_mPickup_I7) as secret #16, and synced all_secrets achievement metadata to 16.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.12.1",
        title: "Shock Rocket Aiming Heat Haze, Aim-Cancel & macOS CI Reliability",
        date: "2026-12-29",
        summary: "Adds unmistakable angle-independent optical heat haze directly behind the Shock Rocket exhaust bell & booster pods during Aiming mode (and chase-cam flight/boost), adds clean campaign Shock Rocket Aim-Cancel (Right Click / C / Circle / B) preserving the suit timer, and switches CI/Release macOS builds to fast macos-14 Apple Silicon runners with automatic macos-15 fallback.",
        highlights: &[
            "Optical heat haze now shimmers clearly directly behind the Shock Rocket's main exhaust nozzle & 3 booster pods in Aiming mode as well as Flight, Boost, and docked views.",
            "Shock Rocket Aim-Cancel: press Right Click / C (KB/M) or Circle / B (controller) while aiming the campaign Shock Rocket powerup to cancel cleanly without losing the suit.",
            "Switched macOS CI & Release builds to Apple Silicon macos-14 with automatic macos-15 fallback on GitHub Actions queue cancellations.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Shock Rocket Aim-Cancel (camera.rs, viewer.rs): Right Click / C or Circle / B cancels campaign Shock Rocket aiming cleanly, restoring Rayman, hand module, and camera while keeping the Shock Rocket suit active (disabled in snipe_00 minigame).",
                    "Aiming & Chase-Cam Shock Rocket Heat Haze (heat_haze.rs, crystal.wgsl, level.rs): Adds camera-facing convective shimmer puffs behind the main rear exhaust bell and 3 booster micro-nozzles cleanly clear of the rear aiming/chase camera.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Resilient macOS CI & Release workflows (.github/workflows/ci.yml, release.yml): Switched from macos-15-intel to macos-14 Apple Silicon with automatic macos-15 fallback in release.yml.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.12.0",
        title: "Optical Heat Haze, Climbing & Audio Overhauls, Fire Jets & Adaptive Theme",
        date: "2026-12-29",
        summary: "Adds physical 3D depth-tested optical heat haze for factory molten lava & pours, directional fire jets, and Shock Rocket exhaust (flying & held); overhauls gamewide climbing physics, the audio engine, and full-res cinematic lens flares; fixes directional LaunchAGO(10010) fire/steam angles, false dry-stone water/acid splashes, and Razoff wrecking-ball shadows; and adds adaptive System/Light/Dark UI themes plus AppImageUpdate .zsync delta metadata.",
        highlights: &[
            "3D optical heat haze across factory molten lava & pours, directional flamethrowers, and Shock Rocket exhaust (both held/docked and flying).",
            "Gamewide climbing physics overhaul (surface-tangent steering & flush attachment), complete audio engine overhaul (missing SFX & spam fixes), and full-res cinematic lens flares.",
            "Fixed directional wall-mouth fire/steam angles, false dry-stone acid/water splashes (Knaar_30 & gamewide), Razoff wrecking-ball shadows, plus adaptive Light/Dark UI theme & AppImage .zsync updates.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Physical 3D Optical Heat Haze (heat_haze.rs, crystal.wgsl Mode 8): Seamless, depth-tested convective air refraction for all factory molten lava pools & pour streams (including SPO rising lava in Fact_22), active directional LaunchAGO(10010) fire jets (excluding white steam & dark smoke), and Shock Rocket exhaust plumes both docked on Rayman's hand and streaming a boosted afterburner wake in flight.",
                    "Adaptive System / Light / Dark UI Theme (ui/theme.rs, settings.rs, recomplauncher.json): Follows OS theme preference and defaults to Light mode when unspecified, with an instant switcher in Display Settings.",
                    "AppImageUpdate Delta Updates (packaging/package-appimage.sh): Embeds gh-releases-zsync update info via appimagetool -u and publishes matching .AppImage.zsync files with every release.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Full-Resolution Cinematic Lens Flares (flame.wgsl, flame.rs): Crisp optical star bursts, subtle anamorphic streaks, and chromatic aperture ghosts replacing chunky low-res flare artifacts.",
                    "Gamewide Climbing Physics Overhaul (r3-sim): Flush attachment, convex corner hugging, and surface-tangent left/right steering across every climbable wall in the campaign.",
                    "Complete Audio Engine Overhaul (audio.rs, r3-data, r3-sim): Restores missing gem & suit-expiration SFX, eliminates runaway Teensie cage & Knaaren banter spam, honors RandRes empty-weight silence & semaphores, and protects 2D HUD SFX from voice eviction.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed LaunchAGO(10010) directional fire, steam, and smoke emitter angles to match Rayman3.exe so wall-mouth flamethrowers (Knaar_30) and factory jets shoot straight out of their nozzles.",
                    "Fixed false water/acid splashes when landing on dry stone over buried liquid sheets (Knaar_30 & gamewide) while keeping open pools, shallow ponds (Intro_10), and deadly swamp/acid hazards splashing cleanly.",
                    "Fixed missing shadows on Count Razoff's wrecking ball and moving dungeon SPOs (light_pass.rs, shadow_map.rs, razoff_ball.rs).",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.11.0",
        title: "25 Remastered Gear, Gunships, Machines & VFX + Async Startup",
        date: "2026-12-29",
        summary: "Adds 25 Cycles-baked 3D models & next-gen VFX shaders (Leptys Sniper Rifle, Hoodstyler 7-bone Jetpack/Rotor, Heckler 4-bone Siege Armor, Pirate Gunships, Horrible Machine, Master Kaag's Gantry, Fairies, Francesco, Piranhas, Doppler Blunderbuss Shot, Refractive Ice Block, Volumetric Knaaren Spirit, Glittering Snowball, and Seamless Riveted Cannonball), moves 3D startup off the UI thread (~0.48s interactive Main Menu), and fixes invisible Fairy Council cutscene airships (#2) & Vortex Fist UVs.",
        highlights: &[
            "25 remastered PBR models & VFX shaders (M toggle): Leptys Sniper Rifle, Hoodstyler Jetpack/Rotor, Heckler Siege Armor, Pirate Gunships, Horrible Machine, Master Kaag's Gantry, Fairies, Francesco, 3D-fanged Piranhas, Seamless Riveted Cannonball, Doppler Blunderbuss Shot, Refractive Ice Block, Volumetric Shadow Spirit, and Glittering Snowball.",
            "Non-blocking async 3D startup + cached DLSS discovery: interactive Main Menu in ~0.48s with zero UI freeze.",
            "Fixed invisible Fairy Council (intro_15) overhead cutscene airships (#2) and Vortex Tornado Fist UV mapping.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Rigged Enemy Gear (enemy_gear_pack2.rs): Hybrid Leptys L15 Sniper Blunderbuss Rifle, 7-bone Hoodstyler (Hoodstormer) steam jetpack, cannon, crane & 3D rotor, and 4-bone Heckler (Hoodlock) tailored front-to-dorsal siege carapace, bevor, colander helm, shoulder cannon & pull-trigger crane.",
                    "Rigged Gunships & Boss Machines (gunships.rs, boss_machines.rs): Razorfly / Pirate Gunship, Turreted Armaguiddon Shuttle, Horrible Machine (3D gears, pipes & readable gauge), and Master Kaag's 7-bone Gantry (anchor loops, sheaves & 3D suspension cables).",
                    "Critters, Fairies, Plants & Riveted Cannonball (critter_props.rs, boss_ordnance.rs, char_pbr*.rs): Golden Fairy Lum, Luminous Blue Luisane Butterfly, Swamp Bramble, 3D cloth-rippling Ship Flag, Francesco (3D plumage & clean beak), 3D-fanged Swamp & Mini Piranhas, upgraded fur/scale/eye PBR across critters, and a seamless 8-octant Cycles-baked Hoodlum Cannonball with 1:1 circular strap rivets.",
                    "Modern VFX, Ice, Snow & Ghost Shaders (vfx_props.rs, crystal.wgsl, level.wgsl): Animated Doppler Shock-Wave Blunderbuss Shot, clear refractive Globox Ice Block with enclosed air bubbles, Knaaren Shadow Spirit with 16-step 3D raymarched volumetric trail, and Giant Rolling Snowball with SSS & micro-crystalline glitter.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Async background Renderer initialization (main.rs) with non-blocking polling, deferred asset prewarming, and OnceLock + on-disk dlss_dir.txt caching (dlss.rs) — cutting startup-to-interactive Main Menu to ~0.48s with 0ms UI freeze.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed invisible Fairy Council (intro_15) overhead cutscene airships (#2) by evaluating post-pose animated bounds and unclamped model radii/reach on cutscene tracks.",
                    "Fixed Vortex Tornado Fist (YAM_Poing slot 2) UV projection in hero_rayman.rs & level.wgsl.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.10.1",
        title: "Instant Startup (Lazy 3D Renderer) & macOS Runner Update",
        date: "2026-12-29",
        summary: "Lazily initializes the 3D shader renderer after the Main Menu paints so startup is instantaneous (<0.2s even on cold shader caches and software Vulkan llvmpipe / AppImageHub), shortens the Main Menu changelog header to avoid button overlap, and switches GitHub Actions macOS runners to macos-latest.",
        highlights: &[
            "Instant Main Menu & setup screen startup (<0.2s): 3D shader pipeline compilation now waits until after Frame 1 paints (and stays deferred until a level opens on software Vulkan / fresh setups without Rayman 3).",
            "Fixed AppImageHub headless test screenshot capture and switched GitHub Actions macOS runners from congested macos-15 to macos-latest.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Made Renderer lazy on App startup (main.rs) so the Main Menu and Rayman 3 folder setup screen render immediately on Frame 1 (<0.2s even on software llvmpipe), pre-warming 3D pipelines transparently right after on hardware GPUs when Rayman 3 is installed.",
                    "Switched GitHub Actions CI & Release macOS jobs from macos-15 to macos-latest.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.10.0",
        title: "AAA World Props, Mushroom Vortex Screws & Pipeline Cache",
        date: "2026-12-29",
        summary: "Adds 14 high-fidelity Cycles-baked PBR world props & boss ordnance (organic mushroom Giant Vortex Screws with 72 curved underside Lamellen in both Limestone and Clearleaf Forest biomes, Céloche's Torpedo, LockJaw Grapple-Ring Drone, Golden Teensie Crown Key, Funkyboard, Gothic Candelabra, Alpine Storm Lantern, Factory Steam Grate & Floor Switch, Chained Oil Lamps, and Razoff's Dungeon Ball/Harpoon/Mine), persistent on-disk GPU shader pipeline caching + background asset prewarming to cut area-load hitches, AppImageHub-compliant Linux AppImage packaging, macOS 15 CI fix, and Teensie cage / Knaar_10 / Classic HUD / Plum fixes.",
        highlights: &[
            "14 remastered PBR world props & boss ordnance (M toggle): Organic Mushroom Vortex Screws with 72 curved Lamellen gills (Limestone & Clearleaf Forest), Céloche's Torpedo, Grapple-Ring Drone, Golden Crown Key, Funkyboard, Gothic Candelabra, Storm Lantern, Steam Grate, Floor Switch, Chained Oil Lamps, and Razoff's Dungeon gear.",
            "Faster area loading: persistent on-disk GPU shader PipelineCache and background startup prewarming for embedded 3D meshes and PBR atlases.",
            "Gameplay & UI fixes: Shock Rocket-opened Teensie cages now count toward stats, Knaar_10 Green Gem secret & menu_20 secret door fixed, Classic 2003 HUD aligned, Infinite Helicopter under fixed cameras & Plum auto-target/orientation fixed.",
            "Linux AppImageHub compliance (bundled XKB/X11 fallback libs + AppStream metainfo) and macos-15 CI fix.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Organic Mushroom Giant Vortex Screws (vortex_screw.rs across 7 campaign levels): plump uneven domed mushroom cap, 72 wavy curved underside Lamellen gills (zero straight bars), and undulating helical auger stem with dedicated 1024×1024 Limestone and Clearleaf Forest biome PBR atlases.",
                    "13 additional high-fidelity Cycles-baked world props & boss ordnance: Céloche's Homing Torpedo, 4-bone LockJaw Grapple-Ring Drone, Golden Teensie Crown Key, Jet Funkyboard & Summit Snowboard, Mansion Gothic Floor Candelabra, Summit Alpine Storm Lantern, Factory Steam Grate, Factory Floor Switch, chained hanging Oil Lamps (moving & static), Razoff's Wrecking Ball, Harpoon & Spiked Mine, Hoodlum Cannonball, and Flagpole Mast.",
                    "Persistent on-disk wgpu PipelineCache (pipeline_cache.rs) and background startup asset prewarming to cut shader compilation and level-entry stutters.",
                    "AppImageHub-compliant Linux AppImage packaging (Remaster_Havoc-<version>-<arch>.AppImage with host-aware XKB/X11 fallback libs and validated AppStream metainfo) plus permanent AAA modeling guidelines (docs/MODELING_STANDARD.md, AGENTS.md).",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Engine-wide rendering & hot-path optimization pass keeping frame times lean across all new lighting, reflection, and remastered model features.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed Teensie cages opened via Shock Rocket not counting toward stage/campaign stats, fixed Knaar_10 pressure plate false secret (now highlights the hidden Green Gem room), and fixed menu_20 secret door activation.",
                    "Fixed Classic 2003 HUD alignment, removed stray god-ray cards on static hanging lamps, fixed Infinite Helicopter during fixed-camera segments, restored Plum lock-on targeting, and ensured tree Plums always hang stem-up.",
                    "Migrated GitHub Actions CI from retired macos-14 to macos-15 so macOS builds pass reliably.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.9.1",
        title: "Classic 2003 Rayman 3 HUD (F2), macOS Release Fix & Release Checksums",
        date: "2026-12-28",
        summary: "Adds the authentic 2003 Rayman 3 in-game HUD decoded directly from installed game archives (mechanical rolling-drum score odometer, purple/gold combo counter, Rayman eyes extending lifebar, rainbow superpower ring, stacked boss bar, and score.gf popups) with an instant F2 toggle and HUD style selector, fixes macOS GitHub Actions runner cancellations, and adds SHA256SUMS.txt + VirusTotal scan reporting to releases.",
        highlights: &[
            "Authentic 2003 Rayman 3 HUD toggled anytime with F2 (or Options → Graphics → HUD style): rolling mechanical score odometer, purple/gold COMBO counter, bottom-right Rayman eyes lifebar, circular rainbow superpower wheel with x2 badge, stacked boss bar, and score.gf popups.",
            "Mix and match freely: Auto follows F1 Classic Graphics, or press F2 anytime to use the Classic 2003 HUD right over Remastered visuals (Photo Mode moved cleanly to F6).",
            "Fixed macOS release builds on GitHub Actions (single unified macos-15 arm64 + x86_64 job + separate macos-14 CI pool) and added automatic SHA256SUMS.txt + VirusTotal links to every release.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Authentic Classic 2003 Rayman 3 HUD (hud_classic.rs): decodes sfx/ago_lifebar.gf, sfx/ago_score2.gf, sfx/score.gf, and sfx/medaillon_sm.gf from the player's installed archives for a faithful rolling-drum score odometer, purple/gold COMBO counter, extending yellow lifebar, rainbow superpower wheel with x2 badge, stacked red boss bar, original score popups, Teensie medallion, and wooden zoom bar.",
                    "Independent F2 live HUD toggle & HUD style setting (Auto / Modern / Classic) in Main Menu Options, Pause Settings, CLI (--hud), and recomplauncher.json (Photo Mode moved cleanly to F6).",
                    "Automated SHA256SUMS.txt checksums and per-platform VirusTotal report links (with automatic v3 API uploads when VIRUSTOTAL_API_KEY is set) in GitHub Releases.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed macOS GitHub Actions release runs getting cancelled in the hosted runner queue by consolidating arm64 + x86_64 builds onto a single macos-15 runner and separating CI onto macos-14 with branch concurrency.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.9.0",
        title: "RecompLauncher Full Support, 26 Achievements (Recomp + Standalone), Linux AppImage, God Rays & Ocean Water",
        date: "2026-12-28",
        summary: "Adds full RecompLauncher support (recomplauncher.json, keybinds, strict {data} isolation, portable Linux AppImage, and automatic self-updater handoff), 26 catchy Rayman 3 achievements working both standalone (in-game trophy gallery & golden toasts) and live via Recomp Achievements, 1-click Linux static FFmpeg setup, volumetric god rays & colored lens flares, Gerstner ocean water & parting froth, deformable bouncy spider webs, 3D LockJaw chains, Secret Finder edge arrows, and menu_20 secret & boss-HUD fixes.",
        highlights: &[
            "Full RecompLauncher support: recomplauncher.json bundled in every Windows/Linux/macOS release (including new portable Linux .AppImage), Easy Setup, full TOML settings & keybinds, Cloud Saves, and strict {data} isolation.",
            "26 catchy Achievements + Score Leaderboards: works both standalone (Extras → Achievements gallery + golden in-game toasts) and synced live with Recomp Achievements (RL_SESSION IPC, Rich Presence & Ranked/Casual rules).",
            "Visual & physics leap: volumetric god rays & colored lens flares everywhere, Gerstner ocean waves on The Looming Sea, self-healing parting water froth, high-res deformable bouncy spider webs & cobwebs, and 3D LockJaw chain meshes.",
            "1-click Linux static LGPL FFmpeg download for Bink cutscenes, high-contrast Secret Finder arrows, post-game Cheats unlock (after finishing the campaign), boss-only health bar fix, and menu_20 ceiling rocket secret fix.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Full RecompLauncher integration: recomplauncher.json in every release archive (Easy Setup, Straight to Game, Display/Graphics/Audio/Controls/Keybinds/Ray Tracing settings, Cloud Saves, Open Mods Folder & Clear Cache actions, optional Windows NVIDIA DLSS fetch, strict {data} isolation, and disabled self-updater under RECOMPLAUNCHER=1).",
                    "26 Rayman 3 achievements (Shiny Beginnings, Glade Jeweler, Jailbreak in Clearleaf, Grand Minimus's Hero, Off the Beaten Glade, Master of Mysteries, I Spy a Matuvu, Eagle-Eyed Glade Watcher, Tiptoe Through the Tulips, Whispering Footsteps, Funky Fresh Cruiser, Disco Highway Legend, No Time for Murfy, Laser-Washing Connoisseur, all 8 world clears, Savior of the Glade, plus 2 bonus trophies) with local saves/achievements.toml persistence, Extras → Achievements gallery, golden standalone toasts, and full Recomp Achievements v1 IPC.",
                    "Portable Type-2 SquashFS Linux AppImage build (packaging/package-appimage.sh & CI release workflow) alongside .tar.gz archives, plus 1-click static LGPL FFmpeg auto-install on Linux.",
                    "Game-wide volumetric 3D god rays and light-colored optical lens flares replacing legacy 2D shimmer/shaft cards, Gerstner ocean waves on sea_10, self-healing parting water froth/slush, high-res radially deforming bouncy spider webs, repeatable 3D LockJaw metallic chain meshes, and Secret Finder contrast outlines + directional edge arrows.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed menu_20 (Roméo Patti's Office) ceiling chimney secret failing to trigger on Shock Rocket hits.",
                    "Removed targeted regular-enemy names above the boss bar so only active bosses show name + HP, removed dark splotches around intro_15 peeking eyes, eliminated cobweb edge cutoffs, and refined realistic water walking/running foley.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.8.0",
        title: "Ray-Tracing Stability, Mirrors & CRT Monitor, Dancing Flame Lights, Cast Bronze Statues & Realistic Water Foley",
        date: "2026-12-28",
        summary: "Major visual, lighting, reflection, and audio polish release: rock-solid zero-splotch RT lighting & reflections with a per-pixel material G-buffer, smooth motionless cast-bronze statues with clear reflections, live CRT security monitor, antique mirror reflections & camera collision, broken mirror shards, game-wide dancing fire & candle lights/shadows, aspect-correct spider-silk cobwebs, pitch-black peeking-eye hollows, matte Rayman skin/hair, realistic fluid water foley, and UI/secrets fixes.",
        highlights: &[
            "Rock-solid RT lighting, shadows & reflections: per-pixel material G-buffer removes square reflection artifacts, eliminates Wood_10 black shadow splotches and abrupt pop-in, and keeps dry wood floors & Rayman's skin/hair naturally matte.",
            "Swamp_50 Mansion overhaul: motionless smoothed cast-bronze statues with clear reflections, in-bounds CRT security monitor, antique wall mirror (with warps, scratches, smudges & camera collision), reflective broken mirror shards, transparent lattice window reflections, and tile-grout floor transitions.",
            "Game-wide dancing fire & candle light sources casting live moving 768² shadows through fireplace grates and rooms, plus aspect-correct gossamer spider-silk cobwebs everywhere they appear.",
            "Pitch-black recessed hollows around peeking eyes (intro_15 & game-wide), realistic multi-band fluid water splash/run/walk audio, fixed language pill borders, and audited stage secrets.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Authentic CRT security surveillance monitor in Swamp_50 (curved barrel distortion, rounded tube bezel, RGB triad phosphor grille, scanlines, hum bar, and an in-bounds Grand Hall CCTV view with zero void).",
                    "Live planar mirror reflections with subtle glass scratches on Swamp_50's shattered floor mirror shards.",
                    "Game-wide automated flame-to-light alignment and animated dancing light sources + live 768² shadow cubemaps for all fires/hearths/torches (lively flicker) and candles/candelabras (gentler, slower sway).",
                    "Realistic fluid water foley (Paul-Kellet pink-noise fluid turbulence, multi-band splash/swish/spray, droplet tails & stride jitter) with distinct variants for jumping into, running through, and walking in water.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Smoothed Count Razoff's cast-bronze statues on curved contours while keeping flat pedestals and rifle plates razor-flat, fixed accidental wind-sway breathing, and upgraded full-resolution bronze reflections with anti-self-hit biasing.",
                    "Upgraded Swamp_50's vanity wall mirror with live 4× MSAA reflections, subtle antique glass warps, hairline scratches, smudges, edge silvering patina, and playing-camera collision blocking.",
                    "Rewrote spider-silk cobweb shading with a world-space 2×2 UV Jacobian so circular orb-webs and catenary silk drapes scale and repeat cleanly across rafters, corridors, and staircases everywhere in the game.",
                    "Added a per-pixel material G-buffer for RT Reflections, eliminated coarse surfel shadow splotches and abrupt lighting/shadow pop-in, and toned Rayman's skin & hair to natural matte shading alongside matte dry wood floors.",
                    "Split Swamp_50's doorway floor matte-to-reflective transition cleanly along the tile grout contour.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed solid black floor-reflection cutout on Swamp_50's wrought-iron lattice window so the iron grille and hall behind it reflect transparently.",
                    "Darkened inward-facing hollow cavities around peeking eyes (intro_15 & game-wide) to pure pitch black while keeping outer tree bark untouched so rectangular eye borders never show.",
                    "Fixed the segmented Language selector overflowing past the top and bottom borders of its settings row container.",
                    "Audited stage secrets & Secret Finder to eliminate false break-door secrets (Hoodlum Outpost) and empty phantom highlights (Doctor's Trail).",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.7.0",
        title: "Experimental Ray Tracing Suite, Redesigned Powerup Suits, Display/Graphics Settings & Secret Finder",
        date: "2026-12-28",
        summary: "Adds an Experimental Ray Tracing suite (RT Global Illumination, RT Shadows, and RT Reflections) tuned for balanced zero-washout lighting across light-dense meadows, caves, and sunlit forests; splits Settings cleanly into Display and Graphics tabs; redesigns all 5 Rayman powerup suits (with new Sculta 3D Throttle Copter & LockJaw gear); remasters iconic enemy/boss inorganic props; adds Secret Finder cheat outlines, volumetric 3D steam, boss name health bars, and the complete 6-row 111-model Dev Playground.",
        highlights: &[
            "Experimental Ray Tracing suite in Graphics Settings (RT Global Illumination with F4 live toggle, soft RT Sun & Torch Shadows, and hybrid screen+world-space RT Reflections) tuned to stay vibrant with zero light washout.",
            "Settings cleanly separated into Display and Graphics tabs across both the Main Menu and in-game Pause Menu.",
            "Redesigned all 5 powerup suits with high-res PBR costumes, new Sculta 3D Throttle Copter helmet (translucent tinted visor) & LockJaw claws, plus upgraded Heavy Metal & Vortex shaders.",
            "Hard-surface Sculta + MaterialCraft remasters for Bégoniax's Pitchfork & Cauldron, Reflux's Sceptre, Grim Keeper's Shield, Knaaren Gong, Razoff's Rifle & Teensie Staff, plus the 6-row 111-model Dev Playground.",
            "New Secret Finder mode in Pause → Cheats, volumetric 3D steam plumes, named Boss Health Bar, opaque reflective floors, and fixes for Tower_10/menu_10 secrets, Wood_50 splats/ending, and first-person flames.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Experimental Ray Tracing group under Graphics Settings (default Off, auto-disabled in Classic 2003 F1 mode): RT Global Illumination (2-cascade world-space surfel SH-L1 probes + 4-ray screen-space multi-bounce + live volumetric torches + full-res albedo remodulation, F4 live toggle), soft RT Sun & Local Torch Shadows, and all-angle hybrid screen-space + world-space RT Reflections.",
                    "Separated Display (Language, Fullscreen, VSync, FPS Cap, FOV, FPS Counter, UI Scale) and Graphics (Classic 2003, Quality, DLSS, Render Scale, Materials, Models, Shadows, Dynamic Lights, Water Ripples & Ray Tracing) tabs in both Main Menu Options and Pause Menu Settings.",
                    "Redesigned all 5 Rayman Laser-Washing Powder powerup suits with high-resolution PBR normal/material costumes, new multi-part Sculta 3D Throttle Copter helmet (with translucent green-tinted visor showing Rayman's eyes) & rotor, sleek Sculta 3D LockJaw grappling claws, and enhanced metallic/energy shaders for original Heavy Metal Fist & Vortex gloves.",
                    "Secret Finder mode in Pause → Cheats rendering glowing through-wall outlines and beacons around uncollected Matuvus, Tribelles, Teensie Cages, and stage secrets.",
                    "Hard-surface Sculta + MaterialCraft PBR remasters with performance-baked normal/AO atlases for Bégoniax's Giant Pitchfork, Reflux's Leptys Sceptre, Grim Keeper's Shield, Knaaren Bronze Gong, Forest Teensie's Staff, plus Razoff's Sniper Rifle, Bégoniax's Copper Cauldron Hat, Spinneroo's Kettlebells, Hoodboom's Stilts, and Gumsi's Crown & Sceptre.",
                    "Expanded Dev Playground to all 111 distinct Rayman 3 models across 6 compact, scale-matched showroom rows with per-row height-ruler walls and 3D bay selection.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Replaced flat 2D steam cards with animated 3D volumetric rising steam plumes.",
                    "Removed regular targeted enemy HP bars and upgraded the Boss Health Bar with the boss's name displayed cleanly on top.",
                    "Smoothed low-poly character and enemy silhouettes with Loop subdivision and richer PBR micro-detail.",
                    "Energy-balanced RT-GI, RT Shadows, and RT Reflections across both dark/light-dense arenas (intro_15, Tower_10, Swamp_50) and bright sunlit levels (Wood_10) to prevent multi-light or sky-dome washout.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed polished checkered and mirror floors rendering see-through instead of solid and reflective.",
                    "Fixed geometry obstructing Rayman's path, corrected powerup suit names in Pause → Cheats, and refined Secret Finder so random gems are ignored while all Tribelles and secrets highlight reliably.",
                    "Fixed Tower_10 mandatory break-doors falsely triggering a secret popup and fixed menu_10's basement secret room firing the Secret (1/1) stats popup.",
                    "Fixed the stray first-person exit flame (LaunchAGO 10025), rendered Wood_50 stomped Hoodlum splats (LaunchAGO 157 / cagjuice.gf) as flat alpha-blended ground decals, and prevented Master Kaag's Wood_50 victory animation from gliding into the floor on incompatible skeleton morphs.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.6.0",
        title: "Full Character & Enemy PBR Material Overhaul, Pause Stats & Gameplay Fixes",
        date: "2026-12-27",
        summary: "Restored authentic original 2003 models for all characters and enemies (while keeping Rayman and all remastered props/weapons/critters) and upgraded all 106 character, companion, Teensie, Hoodlum, creature, and boss textures with runtime 512×512 upscaling, procedural PBR/normal maps, microfiber cloth sheen, roughness-masked 3D shell fur, and glowing enemy eyes — plus in-game Pause Menu stage collection stats and major Wood_10/Wood_19 gameplay fixes.",
        highlights: &[
            "Authentic original 2003 character & enemy geometry restored (Globox, Murfy, André, Knaaren, Hoodmongers, Slapdash, Hoodboom, Hoodstyler, Hoodsorcerer) while keeping smoothed Rayman and all remastered props, weapons & critters.",
            "106 character, companion, Teensie, Hoodlum, creature & boss textures upgraded at load time to crisp 512×512 PBR materials with Charlie microfiber cloth sheen, weathered hammered metal, leather grain, subtle amphibian scales (smooth hands on Globox), skin SSS, glowing eyes, and roughness-masked 3D GPU shell fur (André, Muddibog, Xowar & furry creatures).",
            "In-game Pause Menu now displays a vertical Stage Collection Stats panel (Teensie Cages, Matuvus, Tribelles, Secrets & world totals) to the left of the menu.",
            "Fixed Rayman's side-face shadow-LOD normal smudges, Wood_10 breakable canyon skull door, plum stake lock-on & corkscrew throw physics, Wood_19 Globox bubble spawning, and playing camera clipping through stitched barn walls.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Original-geometry Character & Enemy PBR Material + 512×512 Texture Enhancement pipeline covering 106 textures across all companions, allies, fairies, Teensie Doctors, regional Teensies, Gumsi, every Hoodlum class, Knaaren, creatures, and all bosses (Bégoniax, Count Razoff, Master Kaag, Céloche, Horrible Machine, Xowar, and all 3 Reflux forms) — synthesized purely at runtime with zero binary bloat.",
                    "Charlie-style microfiber cloth sheen on high-roughness woven fabrics (Hoodlum burlap, Hoodsorcerer starry velvet, Razoff's coat, Bégoniax's dress, Teensie robes & Rayman's hoodie), self-emissive HDR glow tagging for glowing Hoodlum eyes & arcane runes, and roughness-masked 3D GPU shell fur on original André, Muddibog, Xowar, Mountain Teensie, Bat, Mouse, Flab & Padlock Creature meshes.",
                    "Vertical Stage Collection Stats card anchored to the left of the in-game Pause Menu displaying live per-stage Teensie Cages, Matuvus, Tribelles, Secrets, overall progress bar, and world totals.",
                    "Iridescent cockpit bubble shader on Horrible Machine (bossfly_bubble.gf).",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Restored authentic 2003 models for Globox, Murfy, André, Knaaren, Hoodmongers, Slapdash, Hoodboom, Hoodstyler, and Hoodsorcerer while preserving Rayman's smoothed hero mesh, Teensie's sculpted crown, and all remastered props, weapons, vehicles, Black Lums, Matuvu, and Tribelles.",
                    "Preserved alpha-cutout and alpha-blend channels inside shade_pbr_character so ragged cloth hems, helmet grates, hair cards, feathers, and translucent ladybug wings render cleanly.",
                    "Fixed Hoodoctor (cagoufiole.gf) rendering as cloth instead of purple liquid_glass, and replaced Gumsi's uniform chrome-gold crown material with carved sandstone + bronze/turquoise inlay PBR.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Removed the two dark normal smudges on Rayman's cheeks/snout by preventing his coarse invisible shadow-LOD proxy part from corrupting smooth hero vertex normals during subdivision.",
                    "Fixed the Clearleaf Forest (Wood_10) breakable canyon skull door (BEN_Gen_break_canyon) ignoring Heavy Metal Fist punches and target lock-on.",
                    "Fixed plum lock-on onto wooden stakes (NIK_mPlumMagnet) and fixed thrown plums spiraling in a corkscrew by gating pitched-frame projection strictly to local-axis speed proposals.",
                    "Fixed Wood_19 Globox bubble spawning rendering floating standing Globoxes instead of bouncy bubbles by keeping hidden cheap-list owners' animation state synced.",
                    "Prevented the playing camera from clipping through opaque stretched stitched canvas barn/tent walls (stiffness >= 0.8) in Wood_19 and other outdoor camps.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.5.0",
        title: "Sculpted Characters & Props, GPU Compute Skinning & Performance Overhaul",
        date: "2026-12-27",
        summary: "Massive wave of optional Blender-sculpted & MaterialCraft 3D PBR characters and props (Globox, André, Murfy, Matuvu, Knaaren, Hoodboom, all Hoodmonger variants, Hoodstyler, Hoodsorcerer, Slapdash, Black Lums, Tribelles, Piggy Bank, Plum Barrel, Teensie Cage & more) paired with full GPU Compute Character Skinning and normal-baked mesh optimization for 3x–20x higher frame rates.",
        highlights: &[
            "20+ reworked optional 3D PBR characters & props (Globox, André, Murfy, Knaaren, Hoodboom, all Hoodmongers, Hoodstyler, Hoodsorcerer, Slapdash, Black Lums, Matuvu, Tribelles, Piggy Bank, Plum Barrel, Teensie Cage, Forest Plum, Balloon, Dirigible & more).",
            "Full GPU Compute Character Skinning (skin.wgsl) + normal-baked mesh decimation delivering 3x–20x faster CPU frame times in crowded scenes (Wood_11 133 -> 440 FPS, Dev Playground 47 -> 988 FPS).",
            "New shell-fur shader for Black Lums & André, translucent fairy wings, and strongly raised normal-mapped leather straps on all grenade bottles.",
            "Expanded single-row Dev Playground (70+ bays), smoothed Rayman hands, fixed Classic oil lamp, fixed first-person flames, and fixed bay cycling.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Blender high-poly sculpted + OptiX normal-baked PBR character reworks: Globox (subtle SSS & amphibian bump skin), André (shell-fur Black Lum leader), Murfy (translucent veined wings), Matuvu, Knaaren Warrior, Hoodboom / Artilleur (with 6-bone lashed cedar stilts & 4 raised-strap grenades), all Hoodmonger variants (Standard, Elite, Officer, Soldier) with Blunderbuss & Plum-Juice Grenade Flask, Hoodstyler, Hoodsorcerer, Slapdash, Black Lums, Tribelles, and smoothed Rayman/Teensies + sculpted Teensie Crown.",
                    "Reworked world props & vehicles: Piggy Bank, Plum Juice Barrel (brass tap & squiggly plum painting), Teensie Cage (flush dark interior inset), Forest Plum (fruit & leaf SSS), Hoodlum Balloon, Hoodlum Dirigible, Factory Oil Lamp, Bouncy Mushroom, Switchball, and Wooden Stake.",
                    "Multi-shell fuzzy hair/fur rendering pipeline (fur.wgsl) with automatic distance LOD for Black Lums and André.",
                    "Expanded single-row Dev Playground with a taller pushed-back metric ruler wall showcasing 70+ models including separated Hoodmonger variants, André, and Globox.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Full GPU Compute Character Skinning (skin.wgsl) moving rigid, LBS, and dual-quaternion skinning plus sector lighting onto the GPU for a 3x–20x CPU frame-time reduction in character-dense levels.",
                    "Decimated the 11 heaviest reworked meshes (135k -> 96.5k total triangles) while re-baking 100% of sculpted surface detail into tangent-space normal/PBR atlases, plus radius-scaled distance LOD and tighter shadow AABB culling.",
                    "Added steep chamfered normal bevels, contact drop-shadows, over/under X-crossing relief, and recessed saddle stitching to the leather straps on both Hoodboom's 4 grenades and the standalone Plum-Juice Grenade Flask.",
                    "Added subtle ladybug-style wing translucency across Murfy, Tribelles, and flying fairies.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Prevented PN-triangle double-tessellation on subdivided hero meshes and smoothed Rayman's hands and hard geometric edges.",
                    "Removed two stray small flame sprites that appeared when entering first-person view.",
                    "Fixed the Classic 2003 Factory Oil Lamp model when switching off Updated Models or Remastered graphics.",
                    "Fixed Dev Playground model cycling getting stuck after the Plum Juice Barrel.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.4.0",
        title: "Reworked 3D PBR Models, MaterialCraft Weathering & Dev Playground",
        date: "2026-12-26",
        summary: "First wave of optional high-fidelity 3D PBR prop & weapon models (Shock Rocket + Cutscene Rocket, all 5 Conserve Powerup Cans, and Factory Roundflask Crates) with MaterialCraft surface materials, a Dev Model Showcase Playground, and a dedicated Dev menu.",
        highlights: &[
            "Reworked 3D PBR Shock Rocket (flying + 6-part transformation cutscene), all 5 Laser-Washing Powder conserve cans, and Factory Roundflask Crates with 44 packed 3D flasks & forged iron corner brackets.",
            "MaterialCraft-authored PBR materials: oak cathedral wood grain, hand-woven wicker, porous cork, hand-blown purple glass, and weathered steel scratches & rust across crates, rockets, and cans.",
            "New Dev menu & BeamNG-inspired Dev Playground model showcase with metric floor grid, height ruler wall, and instant Updated Models (M) / Classic (F1) toggles.",
            "Fixed Heart of the World (menu_00) DJ beat-marker seed so dancing Teensies & Turtles stay in sync with the soundtrack.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Dev menu in Main Menu & Pause Settings grouping the Model & Texture Rework Studio, Custom Fonts, and the new Dev Playground Model Showcase.",
                    "Dev Playground showcase map with metric floor/wall measurement grid lining up 24+ recurring Rayman 3 models in bays for side-by-side Classic vs. Updated inspection.",
                    "Optional Updated Models toggle (under Graphics settings and hotkey M) so every reworked 3D model can be toggled independently of Remastered shaders (F1).",
                    "Reworked 3D PBR Shock Rocket (both 4-bone flying missile and 6-part first-pickup transformation cutscene) with single-draw baked rivets, recessed cyan louver vents, afterburner core, and MaterialCraft metal scratches & seam rust.",
                    "Reworked 3D PBR Laser-Washing Powder Conserve Cans for all 5 powerup colors (plus rear-hinged open-lid glowing vortex) with stamped concentric tinplate lids, condensation droplets, stitched-grin emblems, and MaterialCraft tin scratches & rust specks.",
                    "Reworked 3D PBR Hoodlum Factory Roundflask Crate (factory/box.gf) with mortised timber posts & rails, 8 forged dark-iron bolted corner brackets, smoothly worn board edges, floorboards, and 44 densely packed 3D wicker-wrapped plum-juice flasks.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "MaterialCraft PBR material pipeline for weathered oak wood grain, woven reed wicker, porous cork, hand-blown bottle glass, and scratched/rusted dark iron & steel.",
                    "Fixed static-geometry PbrCharacter lighting & dielectric roughness shading so reworked level props match dynamic character lighting seamlessly.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed Heart of the World (menu_00) Mic_mDJ beat-marker bar seed and RIFF cue tempo intervals so dancing Teensies & Turtles move on beat instead of oscillating at 8× speed.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.3.1",
        title: "Stat Popups, Volumetric Sanctuary FX & Collision Fixes",
        date: "2026-12-23",
        summary: "Live in-game collectible & secret popups, 3D volumetric stardust replacing flat Heart of the World sprite cards, and collision/sector fixes for Fairy Council and Heart of the World.",
        highlights: &[
            "Live in-game toast popups for Teensie Cages, Matuvus, Secrets, and Tribelles with stage & campaign counters.",
            "3D volumetric stardust orbs & cosmic shimmer replacing flat yellow sparkle cards in Heart of the World (menu_00) and wide stardust fields.",
            "Fixed Fairy Council (Intro_17) stone basin lip softlock and Heart of the World (menu_00) secret corridor floor fall-through.",
            "Fixed Operator_Ultra script caller scope so YAM_GenGratPonctuel secret rooms reliably record progress and emit popups.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Live in-game slide-in stat-update popups whenever you break a Teensie Cage, spot a Matuvu, discover a Secret, or collect a Tribelle, showing live stage and campaign progress counters.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Replaced flat blurry 2D sparkle sprite-sheet cards (Heart of the World sanctuary ring and secret spiral shaft in menu_00, plus wide stardust fields in ship_map) with distributed 3D volumetric stardust orb clusters and subtle golden cosmic shimmer in Modern mode.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed Operator_Ultra caller scope in script collider/hit-point/array builtins and SND_SendSoundRequest so YAM_GenGratPonctuel secret triggers reliably record secrets and fire stat popups.",
                    "Fixed Fairy Council (Intro_17) stone basin lip softlock where grazing vertical SLIDE wall top edges falsely registered as standable ground and froze Rayman.",
                    "Fixed Heart of the World (menu_00) secret balcony & corridor floor fall-through caused by premature transition into an asymmetric overlapping sector.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.3.0",
        title: "Progress Hub, Secrets & Changelog",
        date: "2026-12-23",
        summary: "Horizontal 9-world Level Select progress hub with collectible & secret tracking, refocused Play hub, full-score stage skipping, shimmer-free grass, and an in-game Version History screen.",
        highlights: &[
            "Horizontal 9-world Level Select progress hub with official world covers (greyed when locked) and chapter dropdowns.",
            "Per-stage tracking for all 60 Teensie Cages, 40 Matuvus, 13 Tribelles, and 26 secret rooms/riddles.",
            "Refocused Play screen with Current Chapter & Quick Load launch cards, plus dedicated Version History & Patch Notes.",
            "Unified full-score skipping (Glade of Dreams, Teensie Highways, Looming Sea), shimmer-free alpha grass, and exact water SDF caustics.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Horizontal-scrolling Level Select / Progress Hub right under Play with all 9 official Rayman 3 world cover emblems — full color when reached, desaturated grayscale when not reached yet.",
                    "Expandable per-world chapter dropdown showing collected vs. missing totals per world and per stage, with full mouse-wheel and controller navigation.",
                    "Persistent per-stage tracking for all 60 Teensie Cages, 40 Matuvus, 13 Tribelles, and 26 optional secrets (triggered via secret/riddle jingles and secret-room scripts), persisted in save slots and quicksaves.",
                    "In-game What's New current changelog card on the Main Menu and a dedicated Version History & Patch Notes screen archiving all releases.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Refocused the Play page into a clean two-option launch hub (Current Chapter and Quick Load F9) alongside the 3-slot selector.",
                    "Unified full-score stage skipping across Glade of Dreams (intro_10), Teensie Highways (sk8_00/10/20), and The Looming Sea (sea_10) with a bottom-right skip prompt and Pause Menu entry.",
                    "Replaced stochastic alpha-tested shell grass with smooth hardware alpha-blended grass layers and tightened Nyquist pre-filtering to eliminate shimmering.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Eliminated underwater caustics bleeding into dry indoor tunnels and curved shorelines (such as Swamp_60) using an exact triangle-rasterized 2D water-coverage SDF mask.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.2.1",
        title: "Full Controller Menu Navigation",
        date: "2026-12-23",
        summary: "End-to-end controller and keyboard navigation across the entire Main Menu and Pause Settings, plus refreshed controls documentation.",
        highlights: &[
            "Full gamepad & keyboard-arrow navigation across Main Menu and Pause Settings.",
            "L1/R1 (LB/RB) tab switching, crisp focus rings, and live slider/toggle editing.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Complete controller & keyboard-arrow focus navigation across Home, Play, Options, Extras, Quit, and Pause Settings.",
                    "Bumper tab switching (L1/R1, LB/RB, L/R), highlighted focus rings, and automatic PlayStation / Xbox / Nintendo button prompts.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Updated README controls reference and multi-platform installation instructions.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.2.0",
        title: "In-Game Auto-Updater, Controls & Visual Polish",
        date: "2026-12-23",
        summary: "Automatic in-game GitHub updater with instant restart, full-state F5/F9 quicksaves, rebindable controls, D-Pad shortcuts, rumble fix, and checkerboard-free shadows.",
        highlights: &[
            "Built-in version checker, outdated-version banner, and one-click in-game update & restart.",
            "Full-state F5/F9 quicksave & quickload, rebindable controls (WASD/ZQSD), and D-Pad camera shortcuts.",
            "Checkerboard-free bilateral AO & 3×3 PCF shadows, plus stabilized Parallax Occlusion Mapping.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Background GitHub version check on startup, outdated-version warning banner, and in-game download, install, and automatic relaunch on Linux, Windows, and macOS.",
                    "Full-state F5 / F9 Quicksave & Quickload while grounded on foot, with exact stage & timestamp display in the Main Menu.",
                    "Rebindable keyboard controls with one-click WASD and ZQSD (AZERTY) presets, Gameplay FOV slider, FPS cap, Graphics Quality presets, dual-motor rumble, and one-click FFmpeg cutscene codec installer.",
                    "Remapped controller D-Pad to Camera Distance (Up/Down), Free Camera (Left), and Classic/Remastered graphics toggle (Right).",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Hardened multi-hardware GPU, audio, window, and cross-platform compatibility including Windows Vulkan DLSS discovery.",
                    "Restored the smooth Classic/Remastered morph transition and standardized on stabilized Parallax Occlusion Mapping.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed controller rumble getting stuck continuously vibrating.",
                    "Eliminated shadow checkerboarding using bilateral ambient-occlusion blur and 3×3 Gaussian PCF filtering.",
                    "Fixed Classic 2003 gem and chrome sphere mapping (D3D8 camera-space normals).",
                    "Fixed indoor caustics leakage, cross-scene DLSS/renderer state resets, and quickload crashes when generated actor pool sizes shrink.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.1.0",
        title: "VRAM & Frame-Time Overhaul + Boss VFX",
        date: "2026-12-22",
        summary: "Major 35–38% VRAM and 28–69% CPU frame-time optimization pass, bespoke final-boss volumetric VFX, and native all-platform installers.",
        highlights: &[
            "35–38% VRAM reduction and 28–69% faster CPU frames at identical visual quality.",
            "Refractive final-boss missile shockwaves, soap-bubble shield, multi-color Reflux rune walls, and 3D Shock Rocket blasts.",
            "Native Linux, Windows (Inno Setup + PowerShell), and macOS installers.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Refractive shockwaves with dynamic lighting on final-boss (lept_15) missile impacts, soap-bubble boss collision shield, and multi-color magical rune shields on Reflux.",
                    "3D volumetric Shock Rocket explosion effects (shockwave, fire, smoke) and 3D-projected turret lock-on reticle in Tower_30.",
                    "Automated cross-platform installers and release packaging for Linux, Windows, and macOS.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Improved,
                items: &[
                    "Packed GPU vertices to 56 bytes, switched HDR render targets to Rg11b10Ufloat and shadow maps to 16-bit depth, lazily allocated per-biome passes, preserved hardware Early-Z, moved rigid transforms to GPU, and cached bit-exact character poses.",
                ],
            },
            ChangeGroup {
                kind: ChangeKind::Fixed,
                items: &[
                    "Fixed lept_15 cutscene softlock, Tower_40 cutscene camera drops and Reflux boss audio, LockJaw boss progression, and Tower_30 reticle jitter.",
                    "Removed unintended lightning spawns on non-LockJaw enemy hits.",
                ],
            },
        ],
    },
    ReleaseNotes {
        version: "1.0.0",
        title: "Initial Remastered Campaign Release",
        date: "2026-12-21",
        summary: "Full native Rust engine for Rayman 3: Hoodlum Havoc playable from Glade of Dreams to The Tower of the Leptys with modern PBR rendering and instant Classic 2003 toggle.",
        highlights: &[
            "All 9 worlds playable start to finish with 3-slot persistent saves and 5-language support.",
            "Remastered PBR materials, refractive water/ice, rain & snow deformation, crystal gems, DLSS/DLAA, and F1 Classic toggle.",
            "Photo Mode (F2), Pause Cheats, 3D audio, Bink cutscenes, and live Texture/Font rework studio.",
        ],
        sections: &[
            ChangeGroup {
                kind: ChangeKind::Added,
                items: &[
                    "Complete native Rust simulation & rendering engine for all 9 worlds of Rayman 3: Hoodlum Havoc with persistent 3-slot saves, 3D positional audio, Bink (.bik) cutscenes, and 5 languages (EN, FR, ES, IT, DE).",
                    "Remastered visuals: PBR lighting, refractive water with ripples & splashes, refractive glacier ice, sky-occluded rain & puddles, snow deformation, wind-swept foliage & 3D grass, cloth simulation, bespoke faceted crystal gems, volumetric fire/portals/lava, and optional NVIDIA DLSS / DLAA.",
                    "Instant F1 Classic 2003 graphics toggle, Photo Mode (F2) with Depth of Field & custom sun angle, Pause Cheats, and Extras modding tools (Level Explorer, Texture Studio, Custom Fonts).",
                ],
            },
        ],
    },
];

/// Returns the release notes entry matching the running binary's `CARGO_PKG_VERSION`,
/// falling back to the newest entry if running an unreleased dev build.
pub fn current_release() -> &'static ReleaseNotes {
    let running = env!("CARGO_PKG_VERSION");
    RELEASES
        .iter()
        .find(|r| r.version == running)
        .unwrap_or(&RELEASES[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::SemVer;

    #[test]
    fn current_pkg_version_is_first_in_changelog_and_ordered_descending() {
        assert!(!RELEASES.is_empty());
        assert_eq!(
            RELEASES[0].version,
            env!("CARGO_PKG_VERSION"),
            "newest RELEASES entry must match workspace Cargo.toml version"
        );
        assert_eq!(current_release().version, env!("CARGO_PKG_VERSION"));
        for pair in RELEASES.windows(2) {
            let newer = SemVer::parse(pair[0].version).expect("valid newer semver");
            let older = SemVer::parse(pair[1].version).expect("valid older semver");
            assert!(
                newer > older,
                "RELEASES must be strictly descending: {} vs {}",
                pair[0].version,
                pair[1].version
            );
        }
        for rel in RELEASES {
            assert!(!rel.title.is_empty());
            assert!(!rel.summary.is_empty());
            assert!(!rel.highlights.is_empty());
            assert!(!rel.sections.is_empty());
        }
    }
}
