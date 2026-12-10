//! What touches the modern water in the viewer: the camera skimming or
//! diving through it, splashes (the F key, `--splash`), and small ambient
//! ripples. Characters and projectiles join once they move (step 5).

use glam::{Vec2, Vec3};

use crate::render::water::{Drop, WaterInput};
use crate::render::LevelScene;

#[derive(Default)]
pub struct WaterActivity {
    input: WaterInput,
    last_eye: Option<Vec3>,
    /// Cooldown between movement wake drops so walking produces smooth wakes.
    wake_in: f32,
    /// Seconds until the next ambient ripple.
    ambient_in: f32,
    rng: u64,
    /// Parts of splashes still to come: seconds until due, the drop.
    later: Vec<(f32, Drop)>,
}

/// A splash bobs the surface a few times, each weaker and the other way,
/// so it throws several rings: (seconds after the start, share of the depth).
const SPLASH_BOBS: [(f32, f32); 4] = [(0.0, 1.0), (0.09, -0.6), (0.18, 0.35), (0.27, -0.15)];

impl WaterActivity {
    /// Gathers this frame's disturbances.
    pub fn update(&mut self, scene: &LevelScene, eye: Vec3, forward: Vec3, dt: f32, splash: bool, ambient: bool) {
        self.input.dt = dt;
        self.input.focus = eye.truncate();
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
        let velocity = self.last_eye.map_or(Vec3::ZERO, |last| (eye - last) / dt.max(1e-3));
        self.last_eye = Some(eye);
        let surfaces: Vec<_> = scene.water_surfaces().collect();
        let height_at = |p: Vec2| {
            surfaces.iter().find_map(|&((n, d), lo, hi)| {
                let inside = p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
                inside.then(|| (d - n.x * p.x - n.y * p.y) / n.z)
            })
        };

        // the camera or Rayman moving through or just above the surface
        self.wake_in = (self.wake_in - dt).max(0.0);
        if self.wake_in <= 0.0 {
            if let Some(h) = height_at(eye.truncate()) {
                let speed = velocity.length();
                if (eye.z - h).abs() < 1.0 && speed > 0.5 {
                    self.wake_in = 0.09;
                    self.push(Drop { position: eye.truncate(), radius: 0.80, depth: (speed * 0.012).min(0.11) });
                }
            }
        }

        // a splash where the camera looks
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
                Some((_, p)) => self.splash(Drop { position: p.truncate(), radius: 0.7, depth: 0.9 }),
                None => log::info!("splash: no water where the camera looks"),
            }
        }

        // now and then a small ripple near the focus, as from an insect
        if ambient && !surfaces.is_empty() {
            self.ambient_in -= dt;
            while self.ambient_in <= 0.0 {
                self.ambient_in += 0.15 + self.random() * 0.5;
                let p = eye.truncate() + Vec2::new(self.random() - 0.5, self.random() - 0.5) * 40.0;
                let depth = 0.025 + self.random() * 0.035;
                if height_at(p).is_some() {
                    self.push(Drop { position: p, radius: 0.65, depth });
                }
            }
        }
    }

    /// A splash: the drop, followed by the surface bobbing back.
    pub fn splash(&mut self, d: Drop) {
        for (at, share) in SPLASH_BOBS {
            self.later.push((at, Drop { depth: d.depth * share, ..d }));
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
