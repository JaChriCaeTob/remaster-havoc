//! What touches the modern water in the viewer: the camera skimming or
//! diving through it, splashes (the F key, `--splash`), and small ambient
//! ripples. Characters and projectiles join once they move (step 5).

use glam::{Vec2, Vec3};

use crate::render::water::{Drop, WaterInput};
use crate::render::LevelScene;

/// Player feet & motion state passed to [`WaterActivity::update`] during
/// gameplay so shallow puddles, wading footsteps, landings, and helicopter
/// downdrafts all ripple the GPU water surface accurately.
#[derive(Clone, Copy, Debug)]
pub struct PlayerWaterState {
    /// Rayman's feet position in world space.
    pub feet: Vec3,
    /// Horizontal facing direction.
    pub facing: Vec3,
    /// Instantaneous world-space velocity.
    pub velocity: Vec3,
    /// True when Rayman is walking/standing on ground or wading (not airborne).
    pub grounded: bool,
    /// True while hovering with helicopter hair / Throttle Copter.
    pub helicoptering: bool,
}

#[derive(Default)]
pub struct WaterActivity {
    input: WaterInput,
    last_eye: Option<Vec3>,
    /// Cooldown between movement wake drops so wading produces smooth wakes.
    wake_in: f32,
    /// Accumulated horizontal distance walked in water since the last footstep ripple.
    step_accum: f32,
    /// Alternates `+1.0` / `-1.0` for right/left boot offsets.
    step_side: f32,
    /// Whether the player's feet were in/touching water on the previous frame.
    prev_feet_in_water: bool,
    /// Whether the player was grounded on the previous frame.
    prev_grounded: bool,
    /// Cooldown & phase between helicopter downdraft ripple pulses.
    heli_in: f32,
    heli_phase: f32,
    /// Seconds until the next ambient ripple.
    ambient_in: f32,
    rng: u64,
    /// Parts of splashes still to come: seconds until due, the drop.
    later: Vec<(f32, Drop)>,
}

/// Maximum height (game units) above a water surface at which Rayman's
/// helicopter hair generates downdraft ripples directly underneath him.
const HELI_RIPPLE_MAX_HEIGHT: f32 = 4.5;

/// Feet vertical band relative to the water surface (`feet.z - water_h`) that
/// generates footstep ripples (from deep waist wading `-1.35u` up to shallow
/// ankle-deep puddles / sloping shoreline `+0.30u`).
const FOOTSTEP_DZ_MIN: f32 = -1.35;
const FOOTSTEP_DZ_MAX: f32 = 0.30;

/// A splash bobs the surface a few times, each weaker and the other way,
/// so it throws several rings: (seconds after the start, share of the depth).
const SPLASH_BOBS: [(f32, f32); 4] = [(0.0, 1.0), (0.09, -0.6), (0.18, 0.35), (0.27, -0.15)];

impl WaterActivity {
    /// Gathers this frame's disturbances (player footsteps, landings, wading wake,
    /// helicopter downdraft, camera skimming, manual `F` splashes, and ambient ripples).
    /// Returns the world point of any manual `splash` (`F` / `--splash`) hit.
    pub fn update(
        &mut self,
        scene: &LevelScene,
        eye: Vec3,
        forward: Vec3,
        dt: f32,
        splash: bool,
        ambient: bool,
        player: Option<PlayerWaterState>,
    ) -> Option<Vec3> {
        self.input.dt = dt;
        self.input.focus = player.map_or(eye.truncate(), |p| p.feet.truncate());
        let mut due = Vec::new();
        self.later.retain_mut(|(t, d)| {
            *t -= dt;
            if *t <= 0.0 {
                due.push(*d);
            }
            *t > 0.0
        });
        for d in due {
            self.push(d);
        }
        let cam_velocity = self.last_eye.map_or(Vec3::ZERO, |last| (eye - last) / dt.max(1e-3));
        self.last_eye = Some(eye);
        let surfaces: Vec<_> = scene.water_surfaces().collect();
        let height_at = |p: Vec2, ref_z: f32| scene.water_height_at(p, ref_z);

        self.wake_in = (self.wake_in - dt).max(0.0);
        self.heli_in = (self.heli_in - dt).max(0.0);

        if let Some(p) = player {
            let water_h = height_at(p.feet.truncate(), p.feet.z);
            self.step_player_water(p, water_h, dt);
        } else {
            // Free camera skimming through or just above the surface.
            self.prev_feet_in_water = false;
            self.prev_grounded = false;
            self.step_accum = 0.0;
            if self.wake_in <= 0.0 {
                if let Some(h) = height_at(eye.truncate(), eye.z) {
                    let speed = cam_velocity.length();
                    let dz = eye.z - h;
                    if dz > -0.75 && dz < 0.50 && speed > 1.2 {
                        self.wake_in = 0.11;
                        self.push(Drop { position: eye.truncate(), radius: 0.75, depth: (speed * 0.011).min(0.10) });
                    }
                }
            }
        }

        // a splash where the camera looks
        let mut splash_hit = None;
        if splash {
            let hit = surfaces.iter().find_map(|&((n, d), lo, hi)| {
                let along = n.dot(forward);
                if along.abs() < 1e-4 {
                    return None;
                }
                let t = (d - n.dot(eye)) / along;
                let p = eye + forward * t;
                (t > 0.0 && p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y).then_some((t, p))
            });
            match hit {
                Some((_, p)) => {
                    self.splash(Drop { position: p.truncate(), radius: 0.7, depth: 0.9 });
                    splash_hit = Some(p);
                }
                None => log::info!("splash: no water where the camera looks"),
            }
        }

        // now and then a small ripple near the focus, as from an insect
        if ambient && !surfaces.is_empty() {
            self.ambient_in -= dt;
            let focus = self.input.focus;
            let ref_z = player.map_or(eye.z, |p| p.feet.z);
            while self.ambient_in <= 0.0 {
                self.ambient_in += 0.15 + self.random() * 0.5;
                let p = focus + Vec2::new(self.random() - 0.5, self.random() - 0.5) * 40.0;
                let depth = 0.025 + self.random() * 0.035;
                if height_at(p, ref_z).is_some() {
                    self.push(Drop { position: p, radius: 0.65, depth });
                }
            }
        }
        splash_hit
    }

    /// Generates footstep rings, landing splashes, wading wakes, and helicopter
    /// downdraft ripples for Rayman given the water surface height `water_h`
    /// directly beneath `p.feet`.
    fn step_player_water(&mut self, p: PlayerWaterState, water_h: Option<f32>, dt: f32) {
        let Some(h) = water_h else {
            self.prev_feet_in_water = false;
            self.prev_grounded = p.grounded;
            self.step_accum = 0.0;
            return;
        };

        let dz_feet = p.feet.z - h;
        let feet_in_water = (FOOTSTEP_DZ_MIN..=FOOTSTEP_DZ_MAX).contains(&dz_feet);
        let horiz_vel = p.velocity.truncate();
        let horiz_speed = horiz_vel.length();

        // 1. Stepping or landing into water emits a crisp concentric entry ring + rebound bobs.
        let entered_water = feet_in_water && !self.prev_feet_in_water && (p.velocity.z < -0.6 || horiz_speed > 0.5);
        let landed_in_water = feet_in_water && p.grounded && !self.prev_grounded;
        if entered_water || landed_in_water {
            let impact = (-p.velocity.z).max(0.0) * 0.036 + horiz_speed * 0.012;
            let depth = (0.14 + impact).clamp(0.14, 0.36);
            let drop = Drop { position: p.feet.truncate(), radius: 0.66, depth };
            self.push(drop);
            self.later.push((0.085, Drop { depth: -depth * 0.50, radius: 0.72, ..drop }));
            self.later.push((0.17, Drop { depth: depth * 0.28, radius: 0.78, ..drop }));
            self.step_accum = 0.60;
        }

        // 2. Alternating left/right boot footstep ripple rings while walking/running in
        //    shallow ankle puddles OR deeper wading water.
        if feet_in_water && p.grounded && horiz_speed > 0.35 {
            let stride = 1.15 + (horiz_speed * 0.07).min(0.65);
            self.step_accum += horiz_speed * dt;
            if self.step_accum >= stride {
                self.step_accum = (self.step_accum - stride).min(stride * 0.45);
                self.step_side = if self.step_side >= 0.0 { -1.0 } else { 1.0 };
                let fwd = if horiz_speed > 0.2 {
                    horiz_vel / horiz_speed
                } else {
                    p.facing.truncate().normalize_or(Vec2::X)
                };
                let right = Vec2::new(fwd.y, -fwd.x);
                let foot_xy = p.feet.truncate() + right * (self.step_side * 0.24) + fwd * 0.14;
                let speed_t = ((horiz_speed - 0.35) / 8.0).clamp(0.0, 1.0);
                let radius = 0.54 + 0.14 * speed_t;
                let depth = (0.09 + 0.095 * speed_t).clamp(0.09, 0.185);
                let step_drop = Drop { position: foot_xy, radius, depth };
                self.push(step_drop);
                self.later.push((
                    0.075,
                    Drop { position: foot_xy, radius: radius * 1.08, depth: -depth * 0.46 },
                ));
            }
        } else if !feet_in_water || horiz_speed <= 0.2 {
            // Prime half a stride so the very first step after pausing ripples promptly.
            self.step_accum = self.step_accum.min(0.65);
        }

        // 3. Continuous trailing wake while wading/swimming deeper through water.
        if self.wake_in <= 0.0 && dz_feet >= -1.35 && dz_feet <= 0.08 && horiz_speed > 1.4 {
            self.wake_in = 0.11;
            self.push(Drop {
                position: p.feet.truncate(),
                radius: 0.72,
                depth: (horiz_speed * 0.013).min(0.11),
            });
        }

        // 4. Helicopter hair / Throttle Copter downdraft ripples directly underneath
        //    Rayman, strictly capped to `HELI_RIPPLE_MAX_HEIGHT` above the water.
        if p.helicoptering && self.heli_in <= 0.0 && (-0.25..=HELI_RIPPLE_MAX_HEIGHT).contains(&dz_feet) {
            let atten = (1.0 - (dz_feet.max(0.0) / HELI_RIPPLE_MAX_HEIGHT)).clamp(0.0, 1.0);
            let strength = atten * atten;
            if strength > 0.02 {
                self.heli_in = 0.085;
                self.heli_phase = (self.heli_phase + 2.399_963_2) % std::f32::consts::TAU;
                let swirl_r = 0.22 + 0.36 * (1.0 - atten);
                let offset = Vec2::new(self.heli_phase.cos(), self.heli_phase.sin()) * swirl_r;
                self.push(Drop {
                    position: p.feet.truncate() + offset,
                    radius: 0.72 + 0.42 * (1.0 - atten),
                    depth: 0.03 + 0.11 * strength,
                });
            }
        }

        self.prev_feet_in_water = feet_in_water;
        self.prev_grounded = p.grounded;
    }

    /// A splash: the drop, followed by the surface bobbing back.
    pub fn splash(&mut self, d: Drop) {
        for (at, share) in SPLASH_BOBS {
            let bob = Drop { depth: d.depth * share, ..d };
            if at <= 0.0 {
                self.push(bob);
            } else {
                self.later.push((at, bob));
            }
        }
    }

    /// The input for the renderer; the drops are handed over once.
    pub fn take(&mut self) -> WaterInput {
        let drops = std::mem::take(&mut self.input.drops);
        WaterInput { drops, ..self.input.clone() }
    }

    fn push(&mut self, d: Drop) {
        if self.input.drops.len() < 16 {
            self.input.drops.push(d);
        }
    }

    /// A number in 0..1 (xorshift; the look only needs variety).
    fn random(&mut self) -> f32 {
        if self.rng == 0 {
            self.rng = 0x9E37_79B9_7F4A_7C15;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shallow_water_footsteps_emit_alternating_ripples_and_landing_splash() {
        let mut act = WaterActivity::default();
        let water_z = 2.0f32;
        let dt = 1.0 / 60.0;

        // 1. Walk across ankle-deep shallow water (`feet.z = water_z + 0.08`, previously missed!).
        let mut drops = Vec::new();
        let mut x = 0.0f32;
        for _ in 0..90 {
            x += 5.0 * dt;
            let p = PlayerWaterState {
                feet: Vec3::new(x, 0.0, water_z + 0.08),
                facing: Vec3::X,
                velocity: Vec3::new(5.0, 0.0, 0.0),
                grounded: true,
                helicoptering: false,
            };
            act.step_player_water(p, Some(water_z), dt);
            drops.extend(act.take().drops);
        }
        let left_steps = drops.iter().filter(|d| d.position.y > 0.15).count();
        let right_steps = drops.iter().filter(|d| d.position.y < -0.15).count();
        assert!(left_steps >= 2 && right_steps >= 2, "expected alternating left/right footstep ripples in shallow water, got L={left_steps} R={right_steps}");

        // 2. Dry ground well above water emits zero footsteps.
        act.step_player_water(
            PlayerWaterState {
                feet: Vec3::new(x + 1.0, 0.0, water_z + 1.2),
                facing: Vec3::X,
                velocity: Vec3::new(5.0, 0.0, 0.0),
                grounded: true,
                helicoptering: false,
            },
            Some(water_z),
            dt,
        );
        assert!(act.take().drops.is_empty(), "dry ground above water must not ripple");

        // 3. Landing into water emits an immediate entry splash ring.
        act.step_player_water(
            PlayerWaterState {
                feet: Vec3::new(x + 2.0, 0.0, water_z - 0.10),
                facing: Vec3::X,
                velocity: Vec3::new(1.0, 0.0, -4.5),
                grounded: true,
                helicoptering: false,
            },
            Some(water_z),
            dt,
        );
        let land = act.take().drops;
        assert!(!land.is_empty() && land[0].depth >= 0.20, "landing in water must emit a crisp ripple ring");
    }
}
