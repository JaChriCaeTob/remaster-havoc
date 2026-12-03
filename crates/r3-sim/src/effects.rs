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

/// The effects playing.
#[derive(Debug, Clone, PartialEq)]
pub struct Effects {
    pub trail_classes: [TrailClass; 2],
    /// Launches of kinds not done yet, by kind.
    pub missed: std::collections::BTreeMap<i32, u32>,
}

impl Default for Effects {
    fn default() -> Effects {
        Effects { trail_classes: [TrailClass::new(10012, TrailLook::Across, 1.0 / 60.0), TrailClass::new(10014, TrailLook::Facing, 1.0 / 135.0)], missed: Default::default() }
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
    /// `LaunchAGO`; false for kinds not done.
    pub fn launch(&mut self, kind: i32, position: Vec3, direction: Vec3, material: Option<Ptr>, value: f32) -> bool {
        let Some(class) = self.trail_classes.iter_mut().find(|c| c.kind == kind) else {
            *self.missed.entry(kind).or_default() += 1;
            return false;
        };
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
        true
    }

    /// Ages the trails by `dt` seconds.
    pub fn update(&mut self, dt: f32) {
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
        out
    }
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
        assert!(!e.launch(10003, Vec3::ZERO, Vec3::ZERO, None, 0.0), "another kind isn't done");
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
}
