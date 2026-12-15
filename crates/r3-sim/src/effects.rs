//! Effects the scripts launch (`LaunchAGO(kind, position, direction,
//! material, value)`), as far as they are done: the two trails that draw
//! Rayman's flying fist. Its character is hidden in the normal power; what
//! shows is the trails it launches every tick (`LaunchAGO(10012, …)` and
//! `LaunchAGO(10014, …)`, macro 0x0f9028 of `YAM_Poing`).
//!
//! As the engine keeps them (read from its code: kinds from 10000 go to a
//! switch of particle classes at 0x4b1420; kind 12 adds at 0x4a8f30, 14 at
//! 0x4a9540, each class with an update and a draw):
//!
//! - A class keeps two trails, picked by the sign of the value (a negative
//!   one picks the second and counts as its opposite), each a ring of 64
//!   points, and one material: the one given when a trail starts empty.
//! - A launch adds a point where it is given, with a life of 300 (new) and
//!   the trail's colour worked out from the value (0 is a pale blue, 1 an
//!   orange: [`trail_color`]).
//! - Each tick a new point becomes 191 and an older one loses a unit a
//!   millisecond; at 0 it is gone. Its half size is [`PUFF`] at
//!   `(255 − life) / 5.1` times the class's scale (1/60 for 12, 1/135 for
//!   14): it swells, then shrinks. Its alpha is `life / 255`.
//! - Between the newest point and the one before, the tick adds points in
//!   line, 4 for a tick of 1/60 s less the newest (so 3; at most 10), whose
//!   life and size are taken in line with the two ends'.
//! - Class 14 draws a square facing the camera at each point (a glow),
//!   class 12 a square across the direction it was launched with.

use std::collections::VecDeque;

use glam::Vec3;
use r3_data::level::memory::Ptr;

/// The size of a point by its age: index `(255 − life) / 5.1`. The engine's
/// table at 0x5aa298.
pub const PUFF: [u8; 51] = [11, 28, 36, 44, 49, 53, 56, 58, 60, 61, 62, 63, 63, 63, 63, 63, 62, 60, 59, 57, 54, 51, 47, 43, 40, 36, 32, 29, 26, 23, 20, 17, 15, 14, 12, 10, 9, 8, 7, 7, 6, 4, 4, 3, 3, 2, 2, 1, 1, 0, 0];

const POINTS: usize = 64;
const NEW: f32 = 300.0;
const BORN: f32 = 191.0;

/// How a trail draws its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrailLook {
    /// Squares facing the camera.
    Facing,
    /// Squares across the direction given at launch.
    Across,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrailPoint {
    pub position: Vec3,
    pub life: f32,
    /// Half the side of its square.
    pub size: f32,
    /// The square's half axes for [`TrailLook::Across`], unit length.
    pub axes: [Vec3; 2],
    /// Points in line towards the point before it, nearest first.
    pub between: Vec<Vec3>,
}

impl TrailPoint {
    /// Its alpha, 0..1.
    pub fn alpha(&self) -> f32 {
        alpha(self.life)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trail {
    /// Oldest first.
    pub points: VecDeque<TrailPoint>,
    /// Red, green, blue, 0..1.
    pub color: [f32; 3],
    /// Where the last launch was.
    head: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrailClass {
    pub kind: i32,
    pub look: TrailLook,
    pub scale: f32,
    /// The visual material it draws with.
    pub material: Option<Ptr>,
    pub trails: [Trail; 2],
}

impl TrailClass {
    fn new(kind: i32, look: TrailLook, scale: f32) -> TrailClass {
        TrailClass { kind, look, scale, material: None, trails: Default::default() }
    }
}

/// A generic 3D billboard effect launched via `LaunchAGO` (arrival swirl,
/// lock-on crosshair, sparks, glows, ripples) and optionally updated/killed by
/// handle (`AGO_GetHandle`, `AGO_ReInit`, `AGO_Kill`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleEffect {
    pub handle: i32,
    pub kind: i32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub material: Option<Ptr>,
    pub size: f32,
    pub color: [f32; 4],
    pub age: f32,
    /// Total elapsed seconds since creation (keeps advancing across `AGO_ReInit`
    /// refreshes for continuous spin/growth animation).
    pub total_age: f32,
    pub lifetime: f32,
    pub persistent: bool,
}

/// A 2D HUD sprite launched via `LaunchAGO(125, min_pct, max_pct_alpha, mat, slot)`.
#[derive(Debug, Clone, PartialEq)]
pub struct HudSprite {
    pub handle: i32,
    pub slot: i32,
    pub min_pct: [f32; 2],
    pub max_pct: [f32; 2],
    pub alpha: f32,
    pub material: Option<Ptr>,
    pub ttl: f32,
}

/// Script-driven cutscene score & combo meter widget (`LaunchAGO(10028)` /
/// `LaunchAGO(10029)`, used by `YAM_GenGratificator` and Murfy's combo
/// tutorial in `intro_15`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CineComboHud {
    /// Screen position in percent (`0..100`, `x` left-to-right, `y` top-to-bottom).
    pub x_pct: f32,
    pub y_pct: f32,
    /// Scale percentage (`20` = normal HUD size, `40` = zoomed-in tutorial demo).
    pub scale: f32,
    /// Animated displayed score points (`0` -> `+50` -> `+50` -> `+50` -> reset).
    pub score: f32,
    /// Pending combo points accumulated during the active combo window.
    pub combo_points: f32,
    /// Combo timer gauge (`0.0..=1.0`, refills on each combo hit).
    pub combo_fill: f32,
    /// Whether the combo timer bar is currently active/visible.
    pub combo_active: bool,
    /// Remaining highlight flash time in seconds when points are awarded.
    pub flash: f32,
    /// Pulsing highlight active (`LaunchAGO(10029, ..., vec(2, 6, 0), ...)`).
    pub pulsing: bool,
}

/// A 3D floating score popup launched via `LaunchAGO(10027, pos, dir, mat, points)`
/// when Rayman collects gems, breaks cages, or defeats enemies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScorePopup {
    pub position: Vec3,
    pub points: i32,
    pub age: f32,
    pub lifetime: f32,
}

/// The effects playing.
#[derive(Debug, Clone, PartialEq)]
pub struct Effects {
    pub trail_classes: [TrailClass; 2],
    /// Short-lived and handle-tracked 3D billboard effects (swirls, lock-on
    /// crosshairs, sparks, impact puffs).
    pub particles: Vec<ParticleEffect>,
    /// Floating 3D world-space score popups (`LaunchAGO(10027)`).
    pub score_popups: Vec<ScorePopup>,
    /// 2D HUD icons/bars drawn by `LaunchAGO(125, ...)`.
    pub hud_sprites: Vec<HudSprite>,
    /// Active cutscene score & combo meter overlay (`LaunchAGO(10028/10029)`).
    pub cine_combo_hud: Option<CineComboHud>,
    /// Minigame timer/progress gauge (`LaunchAGO(5606)` from `ZHT_BonusInterface`).
    pub bonus_gauge: Option<f32>,
    /// Screen fade amount (`0.0` clear .. `1.0` full black, driven by `LaunchAGO(262, ...)`).
    pub screen_fade: f32,
    pub screen_fade_target: f32,
    pub screen_fade_speed: f32,
    pub last_handle: i32,
    next_handle: i32,
    /// Launches of kinds not done yet, by kind.
    pub missed: std::collections::BTreeMap<i32, u32>,
}

impl Default for Effects {
    fn default() -> Effects {
        Effects {
            trail_classes: [TrailClass::new(10012, TrailLook::Across, 1.0 / 60.0), TrailClass::new(10014, TrailLook::Facing, 1.0 / 135.0)],
            particles: Vec::new(),
            score_popups: Vec::new(),
            hud_sprites: Vec::new(),
            cine_combo_hud: None,
            bonus_gauge: None,
            screen_fade: 0.0,
            screen_fade_target: 0.0,
            screen_fade_speed: 2.0,
            last_handle: 0,
            next_handle: 1,
            missed: Default::default(),
        }
    }
}

/// A trail's colour for a launch's value (the engine packs it as 0xAARRGGBB).
pub fn trail_color(value: f32) -> [f32; 3] {
    let c = |n: f32| (150 - n as i32) as u8 as f32 / 255.0;
    [c(21.5 * (1.0 - value)), c(25.0 * (1.0 - value) + 59.0 * value), c(92.5 * value)]
}

fn alpha(life: f32) -> f32 {
    (life / 255.0).clamp(0.0, 1.0)
}

/// Half the side of a point of this life, for a class's scale.
pub fn puff_size(life: f32, scale: f32) -> f32 {
    if life <= 0.0 || life > 255.0 {
        return 0.0;
    }
    PUFF[(((255.0 - life) * (1.0 / 5.1)) as usize).min(PUFF.len() - 1)] as f32 * scale
}

/// Two unit axes across `d`: the one of `(−y, x, 0)`, `(0, −z, y)`, `(z, 0,
/// −x)` that is longest, and its cross product with `d`.
fn across(d: Vec3) -> [Vec3; 2] {
    let candidates = [Vec3::new(-d.y, d.x, 0.0), Vec3::new(0.0, -d.z, d.y), Vec3::new(d.z, 0.0, -d.x)];
    let a = candidates.into_iter().max_by(|p, q| p.length_squared().total_cmp(&q.length_squared())).unwrap_or(Vec3::X);
    let a = a.normalize_or(Vec3::X);
    [a, a.cross(d).normalize_or(Vec3::Y)]
}

impl Effects {
    fn alloc_handle(&mut self) -> i32 {
        let h = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        self.last_handle = h;
        h
    }

    /// `LaunchAGO`; false for kinds not done.
    pub fn launch(&mut self, kind: i32, position: Vec3, direction: Vec3, material: Option<Ptr>, value: f32) -> bool {
        if let Some(class) = self.trail_classes.iter_mut().find(|c| c.kind == kind) {
            let (slot, value) = if value < 0.0 { (1, -value) } else { (0, value) };
            let look = class.look;
            if class.trails[slot].points.is_empty() {
                class.material = material;
            }
            let trail = &mut class.trails[slot];
            trail.head = position;
            trail.color = trail_color(value);
            if trail.points.len() == POINTS {
                trail.points.pop_front();
            }
            let axes = if look == TrailLook::Across { across(direction) } else { [Vec3::X, Vec3::Y] };
            trail.points.push_back(TrailPoint { position, life: NEW, size: 0.0, axes, between: Vec::new() });
            self.alloc_handle();
            return true;
        }

        // 2D HUD zoom bar (`LaunchAGO(110, vec(x0,y0,0), vec(x1,y1,alpha), mat, size)`):
        // used by `StdCam.rule[9]` for the first-person look zoom slider bar.
        if kind == 110 {
            let handle = self.alloc_handle();
            const ZOOM_BAR_SLOT: i32 = -110;
            self.hud_sprites.retain(|s| s.slot != ZOOM_BAR_SLOT);
            if direction.z > 0.5 && value > 0.5 {
                let alpha = (direction.z / 255.0).clamp(0.0, 1.0);
                self.hud_sprites.push(HudSprite {
                    handle,
                    slot: ZOOM_BAR_SLOT,
                    min_pct: [position.x, position.y],
                    max_pct: [direction.x, direction.y],
                    alpha,
                    material,
                    ttl: f32::INFINITY,
                });
            }
            return true;
        }

        // 2D HUD sprite (`LaunchAGO(125, vec(x0,y0,0), vec(x1,y1,alpha), mat, slot)`).
        // Scripts call this once to show (`alpha > 0`) and once with `alpha == 0`
        // to hide, so active sprites persist until explicitly hidden or killed.
        if kind == 125 {
            let handle = self.alloc_handle();
            let slot = value.round() as i32;
            self.hud_sprites.retain(|s| s.slot != slot);
            if direction.z > 0.5 {
                let alpha = (direction.z / 255.0).clamp(0.0, 1.0);
                self.hud_sprites.push(HudSprite {
                    handle,
                    slot,
                    min_pct: [position.x, position.y],
                    max_pct: [direction.x, direction.y],
                    alpha,
                    material,
                    ttl: f32::INFINITY,
                });
            }
            return true;
        }

        // Gameplay HUD status widgets (`LaunchAGO(4606)` health/powerup ring,
        // `LaunchAGO(5606)` minigame timer/progress gauge from `ZHT_BonusInterface`).
        if kind == 4606 {
            self.alloc_handle();
            return true;
        }
        if kind == 5606 {
            self.alloc_handle();
            if value > 0.5 && direction.y > 0.0 {
                self.bonus_gauge = Some((direction.x / direction.y).clamp(0.0, 1.0));
            } else {
                self.bonus_gauge = None;
            }
            return true;
        }

        // Floating 3D score popup (`LaunchAGO(10027, pos, dir, mat, points)`):
        // in CPA `mat` is a digit-atlas sprite sheet and `value` is the exact
        // numeric score awarded. Capture it as a typed `ScorePopup` instead of
        // letting it fall through to a raw billboard of the whole sprite sheet.
        if kind == 10027 {
            self.alloc_handle();
            let points = value.round() as i32;
            if points != 0 {
                if self.score_popups.len() >= 32 {
                    self.score_popups.remove(0);
                }
                self.score_popups.push(ScorePopup { position, points, age: 0.0, lifetime: 1.45 });
            }
            return true;
        }

        // Score & combo meter (`LaunchAGO(10028)` & `LaunchAGO(10029)`):
        // `pos = (x_pct, y_pct, scale)`.
        // `dir.x == 2` hides it; `dir.x == 5` sets the absolute displayed score;
        // `dir.x == 0` with `pos.z > 0` shows/scales it and with `dir.z > 0`
        // (and `pos.z == 0`) adds `value` points while keeping the existing scale.
        // `10029` drives the attached combo timer bar (`dir = (0, -1, 0)` starts/refills,
        // `dir = (2, 6, 0)` pulses, `dir = (1, 0, 0)` banks/ends the combo).
        if kind == 10028 {
            self.alloc_handle();
            if direction.x >= 1.5 && direction.x < 4.5 {
                self.cine_combo_hud = None;
            } else if position.z <= 0.5 && direction.z <= 0.5 && direction.x < 4.5 && value.abs() <= 0.01 {
                self.cine_combo_hud = None;
            } else {
                let hud = self.cine_combo_hud.get_or_insert(CineComboHud {
                    x_pct: position.x,
                    y_pct: position.y,
                    scale: if position.z > 0.5 { position.z } else { 20.0 },
                    score: 0.0,
                    combo_points: 0.0,
                    combo_fill: 0.0,
                    combo_active: false,
                    flash: 0.0,
                    pulsing: false,
                });
                hud.x_pct = position.x;
                hud.y_pct = position.y;
                if position.z > 0.5 {
                    hud.scale = position.z;
                }
                if direction.x >= 4.5 {
                    hud.score = value.max(0.0);
                } else if value.abs() > 0.01 {
                    hud.score = (hud.score + value).max(0.0);
                    if value > 0.0 {
                        hud.combo_points += value;
                        hud.combo_fill = 1.0;
                        hud.combo_active = true;
                        hud.flash = 0.65;
                    } else {
                        hud.combo_points = 0.0;
                        hud.combo_fill = 0.0;
                        hud.combo_active = false;
                    }
                }
            }
            return true;
        }
        if kind == 10029 {
            self.alloc_handle();
            if let Some(hud) = &mut self.cine_combo_hud {
                if direction.x >= 1.5 {
                    hud.pulsing = true;
                } else if direction.x >= 0.5 {
                    hud.pulsing = false;
                    hud.combo_active = false;
                    hud.combo_points = 0.0;
                    hud.combo_fill = 0.0;
                } else if direction.y < 0.0 {
                    hud.combo_active = true;
                    hud.combo_fill = 1.0;
                    hud.flash = 0.65;
                }
            }
            return true;
        }

        // Screen fade (`LaunchAGO(262, vec(dir, ...), ..., duration_secs)`):
        // `position.x == 0`: fade in from black to clear over `value` seconds;
        // `position.x >= 0.5`: fade to black over `value` seconds.
        if kind == 262 {
            self.alloc_handle();
            let to_black = position.x >= 0.5;
            if value <= 0.001 {
                self.screen_fade = if to_black { 1.0 } else { 0.0 };
                self.screen_fade_target = self.screen_fade;
            } else {
                if !to_black && self.screen_fade <= 0.01 {
                    self.screen_fade = 1.0;
                }
                self.screen_fade_target = if to_black { 1.0 } else { 0.0 };
                self.screen_fade_speed = 1.0 / value.max(0.05);
            }
            return true;
        }

        // Lock-on target reticle (`LaunchAGO(10005)` outer ring, `LaunchAGO(10033)`
        // inner crosshair/curve arrows): emitted every frame by Rayman while aiming
        // at or locked onto a target; refresh in place with a short TTL so it tracks
        // cleanly without leaving ghost trails.
        if matches!(kind, 10005 | 10033) {
            let size = (value.abs().max(0.5) * if kind == 10005 { 0.36 } else { 0.28 }).clamp(0.35, 1.4);
            let color = if kind == 10005 { [1.0, 0.92, 0.35, 0.92] } else { [1.0, 0.5, 0.25, 0.95] };
            if let Some(existing) = self.particles.iter_mut().find(|p| p.kind == kind) {
                existing.position = position;
                existing.age = 0.0;
                existing.size = size;
                existing.color = color;
                if material.is_some() {
                    existing.material = material;
                }
                self.last_handle = existing.handle;
                return true;
            }
            let handle = self.alloc_handle();
            if self.particles.len() >= 256 {
                self.particles.remove(0);
            }
            self.particles.push(ParticleEffect {
                handle,
                kind,
                position,
                velocity: Vec3::ZERO,
                material,
                size,
                color,
                age: 0.0,
                total_age: 0.0,
                lifetime: 0.08,
                persistent: false,
            });
            return true;
        }

        // Pickup glow aura (`LaunchAGO(7008, pos, vec(w, h, wobble), mat, alpha)`):
        // called every frame by active `NIK_mPickup` actors; refresh any nearby
        // glow instead of stacking duplicates.
        if kind == 7008 {
            let glow_pos = position + Vec3::Z * (direction.y.max(0.4) * 0.35);
            let size = direction.x.max(direction.y).clamp(0.4, 2.5) * 0.45;
            let alpha = if value > 1.0 { (value / 255.0).clamp(0.25, 0.9) } else { value.clamp(0.25, 0.9) };
            if let Some(existing) = self.particles.iter_mut().find(|p| p.kind == 7008 && p.position.distance_squared(glow_pos) < 0.25) {
                existing.position = glow_pos;
                existing.age = 0.0;
                existing.size = size;
                existing.color[3] = alpha;
                if material.is_some() {
                    existing.material = material;
                }
                self.last_handle = existing.handle;
                return true;
            }
            let handle = self.alloc_handle();
            if self.particles.len() >= 256 {
                self.particles.remove(0);
            }
            self.particles.push(ParticleEffect {
                handle,
                kind,
                position: glow_pos,
                velocity: Vec3::ZERO,
                material,
                size,
                color: [1.0, 0.96, 0.85, alpha],
                age: 0.0,
                total_age: 0.0,
                lifetime: 0.22,
                persistent: false,
            });
            return true;
        }

        // Smoke / dust burst (`LaunchAGO(10026, pos, dir, mat, scale)`): used
        // when breaking garden gnomes (`Mic_mCrateToBreak`), crates, and doors
        // (`NIN_m_SwapSpoDoor`). Spawn a lively cluster of rising, expanding
        // smoke puffs around the impact point.
        if kind == 10026 {
            let handle = self.alloc_handle();
            let scale = value.abs().clamp(0.8, 5.0);
            let count = 9usize;
            for i in 0..count {
                if self.particles.len() >= 256 {
                    self.particles.remove(0);
                }
                let angle = i as f32 * 2.399_963_2 + position.x * 0.7 + position.y * 0.5;
                let ring = (i % 3) as f32;
                let layer = (i / 3) as f32;
                let r = (0.14 + 0.16 * ring) * (scale * 0.45);
                let offset = Vec3::new(angle.cos() * r, angle.sin() * r, (layer - 0.6) * 0.22 * (scale * 0.45));
                let out_speed = (0.75 + 0.35 * ring) * (scale * 0.45);
                let up_speed = (0.65 + 0.30 * layer) * (scale * 0.45);
                let vel = Vec3::new(angle.cos() * out_speed, angle.sin() * out_speed, up_speed);
                let puff_size = (0.26 + 0.08 * ring) * scale;
                let lifetime = 0.65 + 0.14 * layer + 0.05 * ring;
                let h = if i == 0 { handle } else { self.alloc_handle() };
                self.particles.push(ParticleEffect {
                    handle: h,
                    kind,
                    position: position + offset,
                    velocity: vel,
                    material,
                    size: puff_size,
                    color: [0.95, 0.94, 0.90, 0.85],
                    age: 0.0,
                    total_age: 0.0,
                    lifetime,
                    persistent: false,
                });
            }
            self.last_handle = handle;
            return true;
        }

        // Globox drunk rising bubbles (`LaunchAGO(9, pos, dir, mat, val)` from
        // `Mic_mGlobox` `macro@lvl:0x2e4d30` after drinking plum juice).
        if kind == 9 {
            let handle = self.alloc_handle();
            if self.particles.len() >= 256 {
                self.particles.remove(0);
            }
            let phase = position.x * 1.7 + position.y * 2.3 + self.next_handle as f32 * 1.13;
            let drift = Vec3::new(phase.cos() * 0.28, phase.sin() * 0.28, 0.95 + (phase * 0.7).sin().abs() * 0.45);
            let sz = (0.18 + (phase * 1.3).sin().abs() * 0.14) * value.abs().clamp(0.6, 1.6);
            self.particles.push(ParticleEffect {
                handle,
                kind,
                position: position + Vec3::new(phase.sin() * 0.25, phase.cos() * 0.25, 0.0),
                velocity: drift,
                material,
                size: sz,
                color: [0.88, 0.96, 1.0, 0.78],
                age: 0.0,
                total_age: 0.0,
                lifetime: 1.55,
                persistent: false,
            });
            return true;
        }

        // Waterfall splash & expanding water surface ripple rings
        // (`LaunchAGO(7005, wp, dir, mat, val)` called from `LevelMoor_00.reflex[0]`
        // at every waterfall foot): throttle per emitter so rings expand smoothly
        // flat across the water surface instead of stacking into bright white blobs.
        if kind == 7005 {
            let too_soon = self.particles.iter().any(|p| {
                p.kind == 7005 && p.age < 0.38 && p.position.distance_squared(position) < 2.25
            });
            if too_soon {
                return true;
            }
            let handle = self.alloc_handle();
            if self.particles.len() >= 256 {
                self.particles.remove(0);
            }
            self.particles.push(ParticleEffect {
                handle,
                kind,
                position: position + Vec3::new(0.0, 0.0, 0.06),
                velocity: Vec3::ZERO,
                material,
                size: 0.45,
                color: [0.78, 0.93, 1.0, 0.36],
                age: 0.0,
                total_age: 0.0,
                lifetime: 1.15,
                persistent: false,
            });
            return true;
        }

        // Green Vortex suit tornado projectile (`LaunchAGO(10022, pos, dir, mat, val)`
        // from `YAM_Poing` when `global.Int_0 == 0`): tracked by handle and refreshed
        // every frame via `AGO_ReInit`, then automatically fades out and despawns
        // once `YAM_Poing` finishes its flight (without calling `AGO_Kill`).
        if kind == 10022 {
            let handle = self.alloc_handle();
            if self.particles.len() >= 256 {
                self.particles.remove(0);
            }
            let scale = 1.0 + value.abs().clamp(0.0, 1.0) * 0.35;
            self.particles.push(ParticleEffect {
                handle,
                kind,
                position,
                velocity: Vec3::ZERO,
                material,
                size: scale,
                color: [0.42, 1.0, 0.56, 0.92],
                age: 0.0,
                total_age: 0.0,
                lifetime: 0.16,
                persistent: false,
            });
            return true;
        }

        // Underwater swimming bubbles (`LaunchAGO(10024)` / `LaunchAGO(27)` called
        // every frame by `YLT_RaymanModel.rule[49]` and `Levelmoor_19.rule[4]`):
        // throttle per emitter and release small clusters of buoyant, varied-size
        // rising bubbles instead of a stationary high-frequency stream of clones.
        if kind == 10024 || kind == 27 {
            let min_interval = if kind == 10024 { 0.11 } else { 0.16 };
            let too_soon = self.particles.iter().any(|p| {
                p.kind == kind && p.age < min_interval && p.position.distance_squared(position) < 9.0
            });
            if too_soon {
                return true;
            }
            let first_handle = self.alloc_handle();
            let seed = (first_handle as u32)
                .wrapping_mul(2654435761)
                ^ (position.x.to_bits().wrapping_mul(2246822519))
                ^ (position.y.to_bits().wrapping_mul(3266489917));
            let count = if kind == 10024 {
                1 + ((seed >> 3) % 3) as usize // 1..=3 organic bubbles per burst
            } else {
                1 + ((seed >> 5) % 2) as usize // 1..=2 ambient body bubbles
            };
            for i in 0..count {
                if self.particles.len() >= 256 {
                    self.particles.remove(0);
                }
                let h = if i == 0 { first_handle } else { self.alloc_handle() };
                let s = seed.wrapping_add((i as u32).wrapping_mul(0x9e3779b9));
                let f0 = ((s & 0xffff) as f32) / 65535.0;
                let f1 = (((s >> 16) & 0xffff) as f32) / 65535.0;
                let f2 = ((s.rotate_left(7) & 0xffff) as f32) / 65535.0;
                let angle = f0 * std::f32::consts::TAU;
                let scatter_r = 0.06 + f1 * 0.22;
                let offset = Vec3::new(angle.cos() * scatter_r, angle.sin() * scatter_r, (f2 - 0.45) * 0.20);
                let drift = Vec3::new(
                    (angle + 1.1).cos() * (0.10 + f2 * 0.22),
                    (angle + 1.1).sin() * (0.10 + f2 * 0.22),
                    0.90 + f1 * 0.85,
                );
                let sz = if kind == 10024 {
                    0.055 + f2 * 0.11
                } else {
                    0.045 + f2 * 0.085
                };
                let lifetime = 0.85 + f0 * 0.65;
                let alpha = 0.54 + f1 * 0.22;
                self.particles.push(ParticleEffect {
                    handle: h,
                    kind,
                    position: position + offset,
                    velocity: drift,
                    material,
                    size: sz,
                    color: [0.84, 0.96, 1.0, alpha],
                    age: 0.0,
                    total_age: 0.0,
                    lifetime,
                    persistent: false,
                });
            }
            self.last_handle = first_handle;
            return true;
        }

        // 3D billboard particles: arrival swirls (55, 68, 105), sparkles/auras
        // (0, 2, 7, 30, 50, 60, 69, 10021, 10025), and lock-on markers.
        if let Some((size, lifetime, color)) = particle_spec(kind, value) {
            let handle = self.alloc_handle();
            if self.particles.len() >= 256 {
                self.particles.remove(0);
            }
            let vel = if matches!(kind, 55 | 68 | 105) { Vec3::new(0.0, 0.0, 0.6) } else { Vec3::ZERO };
            self.particles.push(ParticleEffect {
                handle,
                kind,
                position,
                velocity: vel,
                material,
                size,
                color,
                age: 0.0,
                total_age: 0.0,
                lifetime,
                persistent: false,
            });
            return true;
        }

        *self.missed.entry(kind).or_default() += 1;
        false
    }

    /// `AGO_ReInit(handle, kind, pos, dir, mat, val)`: moves/refreshes an
    /// active handle-tracked effect (Vortex tornadoes, lock-on crosshairs, beams).
    /// Refreshes a short TTL rather than marking permanent so projectiles that
    /// die without calling `AGO_Kill` (like `YAM_Poing`'s Vortex tornado 10022)
    /// dissolve and despawn cleanly instead of getting stuck in mid-air.
    pub fn reinit(&mut self, handle: i32, kind: i32, position: Vec3, _direction: Vec3, material: Option<Ptr>, value: f32) {
        let refresh_ttl = if kind == 10022 { 0.14 } else { 0.18 };
        if let Some(p) = self.particles.iter_mut().find(|p| p.handle == handle) {
            p.position = position;
            p.velocity = Vec3::ZERO;
            p.age = 0.0;
            p.lifetime = refresh_ttl;
            if kind == 10022 {
                p.size = 1.0 + value.abs().clamp(0.0, 1.0) * 0.35;
            }
            if material.is_some() {
                p.material = material;
            }
            p.persistent = false;
            return;
        }
        if let Some(s) = self.hud_sprites.iter_mut().find(|s| s.handle == handle) {
            s.min_pct = [position.x, position.y];
            s.max_pct = [_direction.x, _direction.y];
            s.ttl = 0.12;
            if material.is_some() {
                s.material = material;
            }
            return;
        }
        // If the handle wasn't created yet (or was recycled), spawn a short-TTL
        // particle under that handle so it tracks cleanly while refreshed and
        // despawns once refreshes stop.
        let (size, lifetime, color) = if kind == 10022 {
            (1.0 + value.abs().clamp(0.0, 1.0) * 0.35, refresh_ttl, [0.42, 1.0, 0.56, 0.92])
        } else {
            particle_spec(kind, value).unwrap_or((0.45, refresh_ttl, [1.0, 0.9, 0.4, 0.9]))
        };
        self.particles.push(ParticleEffect {
            handle,
            kind,
            position,
            velocity: Vec3::ZERO,
            material,
            size,
            color,
            age: 0.0,
            total_age: 0.0,
            lifetime: lifetime.min(refresh_ttl),
            persistent: false,
        });
    }

    /// `AGO_Kill(handle)`: removes a tracked effect immediately.
    pub fn kill(&mut self, handle: i32) {
        self.particles.retain(|p| p.handle != handle);
        self.hud_sprites.retain(|s| s.handle != handle);
    }

    /// Ages the trails and particles by `dt` seconds.
    pub fn update(&mut self, dt: f32) {
        // Screen fade ramp.
        let fade_speed = self.screen_fade_speed.max(0.1);
        if self.screen_fade < self.screen_fade_target {
            self.screen_fade = (self.screen_fade + fade_speed * dt).min(self.screen_fade_target);
        } else if self.screen_fade > self.screen_fade_target {
            self.screen_fade = (self.screen_fade - fade_speed * dt).max(self.screen_fade_target);
        }

        // Age finite-TTL 2D HUD sprites and animate the cutscene combo meter.
        for s in &mut self.hud_sprites {
            if s.ttl.is_finite() {
                s.ttl -= dt;
            }
        }
        self.hud_sprites.retain(|s| s.ttl > 0.0);
        if let Some(hud) = &mut self.cine_combo_hud {
            hud.flash = (hud.flash - dt).max(0.0);
            if hud.combo_active && hud.combo_fill > 0.15 {
                // Gentle visible countdown while the combo bar is active.
                hud.combo_fill = (hud.combo_fill - dt * 0.12).max(0.15);
            }
        }

        // Age 3D floating score popups (gently float upward as they fade).
        for sp in &mut self.score_popups {
            sp.age += dt;
            sp.position.z += 1.15 * dt;
        }
        self.score_popups.retain(|sp| sp.age < sp.lifetime);

        // Age 3D billboard particles.
        for p in &mut self.particles {
            p.age += dt;
            p.total_age += dt;
            p.position += p.velocity * dt;
        }
        self.particles.retain(|p| p.persistent || p.age < p.lifetime);

        // in line between ticks: 4 for a tick of 1/60 s, the newest point being one
        let between = ((4.0 * dt * 60.0 + 0.5) as i32 - 1).clamp(0, 10) as usize;
        for class in &mut self.trail_classes {
            for trail in &mut class.trails {
                let n = trail.points.len();
                if n > 1 {
                    let before = trail.points[n - 2].position;
                    let head = trail.head;
                    let newest = &mut trail.points[n - 1];
                    newest.between = (1..=between).map(|i| head + (before - head) * (i as f32 / (between + 1) as f32)).collect();
                }
                for p in &mut trail.points {
                    if p.life == NEW {
                        p.life = BORN;
                    } else {
                        p.life -= dt * 1000.0;
                    }
                    if p.life > 0.0 && p.life <= 255.0 {
                        p.size = puff_size(p.life, class.scale);
                    } else {
                        (p.size, p.life) = (0.0, 0.0);
                    }
                }
                while trail.points.front().is_some_and(|p| p.life <= 0.0) {
                    trail.points.pop_front();
                }
            }
        }
    }

    /// The squares to draw, trail by trail, oldest first.
    pub fn sprites(&self) -> Vec<Sprite> {
        let mut out = Vec::new();
        for class in &self.trail_classes {
            for trail in &class.trails {
                let [r, g, b] = trail.color;
                // the oldest point's "before" is one gone, at 0
                let mut before_life = 0.0;
                for p in &trail.points {
                    if p.life > 0.0 {
                        out.push(Sprite { material: class.material, look: class.look, position: p.position, size: p.size, axes: p.axes, color: [r, g, b, p.alpha()] });
                        // the points in line take their life between this one's and the one before
                        let own = if p.life == NEW { BORN } else { p.life };
                        let other = if before_life == NEW { BORN } else { before_life };
                        let step = (other - own) / (p.between.len() + 1) as f32;
                        for (i, &at) in p.between.iter().enumerate() {
                            let life = own + step * (i + 1) as f32;
                            out.push(Sprite { material: class.material, look: class.look, position: at, size: puff_size(life, class.scale), axes: p.axes, color: [r, g, b, alpha(life)] });
                        }
                    }
                    before_life = p.life;
                }
            }
        }
        for p in &self.particles {
            if p.kind == 10022 {
                // Green Vortex suit conical tornado: 7 stacked swirling rings
                // expanding from a narrow base tip to a wide luminous top funnel
                // (~2.1u tall), plus a central vertical glow core so it reads
                // boldly from every viewing angle and dissolves smoothly once
                // `AGO_ReInit` stops.
                let grow = (p.total_age / 0.11).clamp(0.25, 1.0);
                // Active refreshes keep `age <= 0.03s`; once refreshes stop,
                // fade and shrink smoothly over the remaining TTL.
                let fade_t = ((p.age - 0.035).max(0.0) / (p.lifetime - 0.035).max(0.02)).clamp(0.0, 1.0);
                let alive = 1.0 - fade_t;
                let base_scale = p.size * grow * (0.35 + 0.65 * alive);
                if alive <= 0.02 || base_scale <= 0.05 {
                    continue;
                }
                const RINGS: usize = 7;
                for r in 0..RINGS {
                    let frac = r as f32 / (RINGS - 1) as f32; // 0 = bottom tip, 1 = wide top funnel
                    let z_off = (-0.55 + frac * 2.15) * base_scale;
                    let radius = (0.42 + frac.powf(1.25) * 1.10) * base_scale;
                    let spin = p.total_age * (15.0 - frac * 4.5) + frac * 4.2 + p.handle as f32 * 1.7;
                    let wobble_r = (0.06 + 0.12 * frac) * base_scale;
                    let wobble = Vec3::new(spin.cos() * wobble_r, spin.sin() * wobble_r, 0.0);
                    let (s, c) = spin.sin_cos();
                    // Slightly tilted swirling disk axes around world Z.
                    let tilt = 0.16 * (0.4 + 0.6 * frac);
                    let ax = Vec3::new(c, s, tilt * s).normalize();
                    let ay = Vec3::new(-s, c, tilt * c).normalize();
                    let ring_alpha = p.color[3] * alive * (0.62 + 0.32 * (1.0 - (frac - 0.55).abs()));
                    let tint = [
                        0.30 + 0.35 * frac,
                        0.92 + 0.08 * frac,
                        0.58 - 0.12 * frac,
                        ring_alpha,
                    ];
                    out.push(Sprite {
                        material: p.material,
                        look: TrailLook::Across,
                        position: p.position + Vec3::new(0.0, 0.0, z_off) + wobble,
                        size: radius,
                        axes: [ax, ay],
                        color: tint,
                    });
                }
                // Central camera-facing vortex core so the funnel reads solid even edge-on.
                out.push(Sprite {
                    material: p.material,
                    look: TrailLook::Facing,
                    position: p.position + Vec3::new(0.0, 0.0, 0.55 * base_scale),
                    size: 1.05 * base_scale,
                    axes: [Vec3::X, Vec3::Z],
                    color: [0.46, 1.0, 0.56, p.color[3] * alive * 0.58],
                });
                continue;
            }
            let t = if p.persistent { 0.0 } else { (p.age / p.lifetime.max(1e-3)).clamp(0.0, 1.0) };
            let alpha = if p.kind == 7005 {
                // Smooth fade-in then long gentle fade-out as the ripple ring expands.
                p.color[3] * (t * 4.0).min(1.0) * (1.0 - t) * (1.0 - t)
            } else if p.kind == 9 {
                // Rising bubbles stay luminous then pop cleanly near the end.
                p.color[3] * (t * 6.0).min(1.0) * (1.0 - t * t)
            } else if p.kind == 10024 || p.kind == 27 {
                // Underwater bubbles pop in softly, stay crisp while rising, then pop cleanly.
                p.color[3] * (t * 8.0).min(1.0) * (1.0 - t * t * t)
            } else {
                p.color[3] * (1.0 - t)
            };
            let scale = if p.persistent {
                p.size
            } else if p.kind == 7005 {
                // Expanding horizontal ripple ring at the foot of a waterfall.
                p.size * (0.85 + 4.4 * t)
            } else if p.kind == 9 {
                // Drunk bubbles gently swell as they rise.
                p.size * (0.70 + 0.55 * t)
            } else if p.kind == 10024 || p.kind == 27 {
                // Underwater air bubbles gently expand as they ascend.
                p.size * (0.78 + 0.42 * t)
            } else if p.kind == 10026 {
                // Smoke puffs billow outward as they rise and dissipate.
                p.size * (0.65 + 0.95 * t)
            } else {
                p.size * (0.75 + 0.5 * (1.0 - t))
            };
            let pos = if p.kind == 10024 || p.kind == 27 {
                let phase = p.handle as f32 * 2.17 + p.age * 5.2;
                let wobble_amp = (0.04 + 0.08 * t).min(0.11);
                p.position + Vec3::new(phase.cos() * wobble_amp, phase.sin() * wobble_amp, 0.0)
            } else {
                p.position
            };
            let look = if p.kind == 7005 { TrailLook::Across } else { TrailLook::Facing };
            if alpha > 0.01 && scale > 0.005 {
                out.push(Sprite {
                    material: p.material,
                    look,
                    position: pos,
                    size: scale,
                    axes: [Vec3::X, Vec3::Y],
                    color: [p.color[0], p.color[1], p.color[2], alpha],
                });
            }
        }
        out
    }
}

/// Visual parameters `(half_size, lifetime_secs, rgba)` for supported 3D
/// `LaunchAGO` particle kinds (arrival swirl, lock-on crosshair, sparks, glows).
fn particle_spec(kind: i32, value: f32) -> Option<(f32, f32, [f32; 4])> {
    Some(match kind {
        // Underwater air bubbles (fallback if refreshed via `reinit`)
        27 | 10024 => (0.11, 1.0, [0.84, 0.96, 1.0, 0.65]),
        // Sparks / charge glows / hand sparkles / muzzle flashes / powerup aura
        0 | 2 | 45 | 60 | 69 | 10003 | 10021 | 10022 | 10023 | 10025 => (0.28, 0.25, [0.95, 0.9, 1.0, 0.85]),
        // Smoke / dust / impact / plum splash / sleep Zs
        10013 | 10017 | 10018 => (0.35, 0.45, [0.95, 0.92, 0.85, 0.8]),
        // Ambient dust / fireflies / powerup pickup bursts (`YAM_mPowerz`, `intro_15`, etc.)
        7000 | 7001 | 7002 | 7004 | 7006 | 7007 => (0.32, 0.40, [0.95, 0.95, 0.85, 0.7]),
        // World glow halos / flames / torches
        4012 | 4013 | 4014 => (0.45, 0.35, [1.0, 0.88, 0.65, 0.7]),
        // Red lum / health collect burst
        30 => (0.55, 0.45, [1.0, 0.55, 0.45, 0.9]),
        // Water ripple & splash rings
        7 | 62 => (0.45, 0.45, [0.7, 0.9, 1.0, 0.55]),
        // Arrival swirl / energy rings / burst puffs
        55 | 68 | 105 => {
            let sz = (0.35 + value.abs().min(15.0) * 0.04).clamp(0.35, 1.1);
            (sz, 0.55, [0.85, 0.95, 1.0, 0.85])
        }
        // Score/hud world glow
        50 => (0.3, 0.35, [1.0, 0.9, 0.5, 0.75]),
        // Other engine 3D particle classes (10000..10050)
        10000..=10050 => (0.30, 0.35, [0.95, 0.92, 0.95, 0.75]),
        _ => return None,
    })
}

/// A square of an effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pub material: Option<Ptr>,
    pub look: TrailLook,
    pub position: Vec3,
    /// Half its side.
    pub size: f32,
    /// Its half axes when it doesn't face the camera.
    pub axes: [Vec3; 2],
    pub color: [f32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trail_point_swells_shrinks_and_fades_in_191_ms() {
        let mut e = Effects::default();
        assert!(e.launch(10014, Vec3::ZERO, Vec3::ZERO, None, 0.0));
        assert!(!e.launch(99999, Vec3::ZERO, Vec3::ZERO, None, 0.0), "another kind isn't done");
        e.update(1.0 / 60.0);
        let p = &e.trail_classes[1].trails[0].points[0];
        assert_eq!(p.life, 191.0);
        assert!((p.size - 63.0 / 135.0).abs() < 1e-6, "{}", p.size);
        assert!((p.alpha() - 191.0 / 255.0).abs() < 1e-6);
        // 11 more ticks of 1/60 s: 183 ms
        for _ in 0..11 {
            e.update(1.0 / 60.0);
        }
        let p = &e.trail_classes[1].trails[0].points[0];
        assert!(p.life > 0.0 && p.size < 3.0 / 135.0, "life {} size {}", p.life, p.size);
        e.update(1.0 / 60.0);
        assert!(e.trail_classes[1].trails[0].points.is_empty());
    }

    #[test]
    fn a_moving_launch_fills_the_gap_and_a_negative_value_is_the_second_trail() {
        let mut e = Effects::default();
        for i in 0..2 {
            e.launch(10012, Vec3::X * i as f32, Vec3::X, None, -1.0);
            e.update(1.0 / 60.0);
        }
        let trail = &e.trail_classes[0].trails[1];
        assert!(e.trail_classes[0].trails[0].points.is_empty());
        let newest = trail.points.back().unwrap();
        assert_eq!(newest.between, vec![Vec3::X * 0.75, Vec3::X * 0.5, Vec3::X * 0.25]);
        // across the direction: the squares lie in the YZ plane
        assert!(newest.axes.iter().all(|a| a.dot(Vec3::X).abs() < 1e-6 && (a.length() - 1.0).abs() < 1e-6));
        assert_eq!(trail.color, trail_color(1.0));
        // 2 points and 3 in line
        assert_eq!(e.sprites().len(), 5);
    }

    #[test]
    fn the_colour_goes_from_pale_blue_to_orange_with_the_value() {
        let to_bytes = |c: [f32; 3]| c.map(|x| (x * 255.0).round() as u8);
        assert_eq!(to_bytes(trail_color(0.0)), [129, 125, 150]);
        assert_eq!(to_bytes(trail_color(1.0)), [150, 91, 58]);
    }

    #[test]
    fn vortex_tornado_10022_renders_full_funnel_and_despawns_when_reinit_stops() {
        let mut e = Effects::default();
        assert!(e.launch(10022, Vec3::ZERO, Vec3::X, None, 0.8));
        let h = e.last_handle;
        // Refresh via `AGO_ReInit` while flying for 12 ticks (0.2s): grows to full multi-ring funnel.
        for i in 1..=12 {
            e.reinit(h, 10022, Vec3::X * i as f32, Vec3::X, None, 0.8);
            e.update(1.0 / 60.0);
        }
        let sprites = e.sprites();
        assert!(sprites.len() >= 8, "Vortex tornado should emit multi-ring funnel + core (got {})", sprites.len());
        let max_radius = sprites.iter().map(|s| s.size).fold(0.0f32, f32::max);
        assert!(max_radius > 1.2, "Vortex tornado top funnel must be full-sized (got {max_radius})");
        // Stop calling `AGO_ReInit` (simulating `YAM_Poing` returning/dying without `AGO_Kill`):
        // tornado must dissolve and despawn cleanly within ~0.25s instead of getting stuck forever.
        for _ in 0..16 {
            e.update(1.0 / 60.0);
        }
        assert!(e.particles.is_empty(), "Vortex tornado must despawn once AGO_ReInit stops");
        assert!(e.sprites().is_empty());
    }

    #[test]
    fn underwater_swim_bubbles_throttle_rise_and_vary() {
        let mut e = Effects::default();
        // Calling `LaunchAGO(10024)` every frame for 18 frames (0.3s) at the same
        // emitter must throttle instead of stacking 18 identical stationary sprites.
        for _ in 0..18 {
            assert!(e.launch(10024, Vec3::ZERO, Vec3::X, None, 0.0));
            e.update(1.0 / 60.0);
        }
        assert!(!e.particles.is_empty() && e.particles.len() <= 12, "expected throttled burst (got {})", e.particles.len());
        let max_z = e.particles.iter().map(|p| p.position.z).fold(0.0f32, f32::max);
        assert!(max_z > 0.18, "underwater bubbles must rise buoyantly (max_z={max_z})");
        let max_sz = e.particles.iter().map(|p| p.size).fold(0.0f32, f32::max);
        assert!(max_sz < 0.22, "underwater bubbles should be delicate varied sizes (max_sz={max_sz})");
        // After 2.0s with no further emissions, all bubbles pop cleanly.
        for _ in 0..120 {
            e.update(1.0 / 60.0);
        }
        assert!(e.particles.is_empty(), "underwater bubbles must pop cleanly");
    }
}
