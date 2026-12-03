//! How characters move: the speeds scripts propose and impose, the state's
//! mechanics (gravity, inertia, limits) and the collision response against
//! the level, which leaves a report scripts read (`CollideWithGround`...).
//!
//! A character has a body when its collision set has movement zones (ZDM);
//! the first zone's sphere is what touches the level (Rayman's is 0.8 units
//! around a point 0.8 above his feet). It moves by itself only in states
//! with a mechanics card.
//!
//! What the card's fields do is read from how the game's data uses them
//! (raymap names the flags) and, where noted, from the engine's code; not
//! all of the original's formulas are known:
//! - with the animation flag the animation moves the character: each frame
//!   of it carries a step in the character's own axes (Rayman's walk 0.1
//!   forward, his run 0.225, his climbing up and sideways), which becomes
//!   its speed as if proposed. Gravity keeps the vertical speed unless the
//!   step has one; without gravity the step's is the speed;
//! - scripts ask for speeds along some axes, the character's own
//!   (`ProposeSpeedY`) or the world's (`ProposeAbsoluteSpeedZ`). As the
//!   engine does it (0x5185a0 and 0x518150): the tick's own move (the
//!   animation's step, or nothing) is turned into those axes, the asked
//!   axes replace its own, and it is turned back; the other axes keep the
//!   move's, not the speed left over from the tick before ([`Request`]);
//! - a proposed speed is where the horizontal speed goes; with the inertia
//!   flag the speed keeps `inertia` of its difference from it per 1/60 s
//!   (1 ignores proposals, as in the air after a jump), without it the
//!   speed is the proposal;
//! - with no proposal and no inertia nothing carries the speed over: the
//!   character stops, on the ground or in the air, and without gravity
//!   stops going up or down too;
//! - an imposed speed replaces the speed along its axes, last of all (after
//!   gravity);
//! - gravity pulls down by the card's value; the speed limit flag caps each
//!   axis at the maximum inertia;
//! - ground (surfaces flatter than [`crate::collide::GROUND_COS`]) holds
//!   the body up; walls and slopes steeper than that push it out across,
//!   never up, and take away only the speed into them, so a character
//!   walking into a steep slope stops and one standing on it slides down.
//!
//! Characters don't turn by themselves to face where they go: scripts turn
//! them, and Rayman turns towards the stick through `ReadAnalogJoystick`.

use glam::{Mat3, Mat4, Vec3};
use r3_data::level::character::Mechanics;
use r3_data::level::collision::flags as surface;

use crate::collide::{CollisionWorld, Contact, Kind};

/// Bits of a mechanics card's flags (names from raymap).
pub mod mech {
    pub const ANIMATION: u32 = 1 << 0;
    pub const COLLISION: u32 = 1 << 1;
    pub const GRAVITY: u32 = 1 << 2;
    pub const TILT: u32 = 1 << 3;
    pub const GYMNASTICS: u32 = 1 << 4;
    pub const ON_GROUND: u32 = 1 << 5;
    pub const CLIMBING: u32 = 1 << 6;
    pub const SPIDER: u32 = 1 << 7;
    pub const SHOOT: u32 = 1 << 8;
    pub const COLLISION_CONTROL: u32 = 1 << 9;
    pub const KEEP_Z_SPEED: u32 = 1 << 10;
    pub const SPEED_LIMIT: u32 = 1 << 11;
    pub const INERTIA: u32 = 1 << 12;
    pub const STREAM: u32 = 1 << 13;
    pub const STICK_ON_PLATFORM: u32 = 1 << 14;
    pub const SCALE: u32 = 1 << 15;
    pub const SWIM: u32 = 1 << 17;
}

/// A sphere of a character's body, in its own axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodySphere {
    pub centre: Vec3,
    pub radius: f32,
}

/// The movement zones of a character: what touches the level.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Body {
    pub spheres: Vec<BodySphere>,
}

/// One surface a body touched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub point: Vec3,
    pub normal: Vec3,
    pub flags: u16,
    pub ai_type: u32,
    /// The object scripts move that the surface belongs to.
    pub mover: Option<usize>,
}

impl Touch {
    fn of(c: &Contact) -> Touch {
        Touch { point: c.point, normal: c.face, flags: c.flags, ai_type: c.ai_type, mover: c.mover }
    }
}

/// What a body touched in its last move.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CollisionReport {
    pub ground: Option<Touch>,
    pub wall: Option<Touch>,
    pub ceiling: Option<Touch>,
    pub water: Option<Touch>,
}

impl CollisionReport {
    pub fn nothing(&self) -> bool {
        self.ground.is_none() && self.wall.is_none() && self.ceiling.is_none()
    }

    /// The surface touched first in order of what matters for standing.
    pub fn any(&self) -> Option<Touch> {
        self.ground.or(self.wall).or(self.ceiling)
    }
}

/// Changes scripts make to the mechanics of the current state
/// (`SetMechanicGravity(1)`, `SetMechanicInertiaXYZ`...). A new state clears them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MechanicsOverride {
    /// Flags switched on and off.
    pub on: u32,
    pub off: u32,
    /// The gravity in place of the card's (`SetMechanicGravityFactor`: the
    /// card's value is where this "factor" starts, and scripts set it to
    /// 40 for Rayman's fall where his card has 25).
    pub gravity: Option<f32>,
    pub inertia: [Option<f32>; 3],
    pub speed_max: Option<Vec3>,
}

impl MechanicsOverride {
    pub fn set_flag(&mut self, flag: u32, on: bool) {
        if on {
            self.on |= flag;
            self.off &= !flag;
        } else {
            self.off |= flag;
            self.on &= !flag;
        }
    }
}

/// Speeds a script asks for this tick along some axes: the character's own
/// (`ProposeSpeedY`, `ImposeSpeed`) or the world's (`…AbsoluteSpeed…`).
/// As the engine keeps them: each call sets its axes, and the last call
/// says whose axes they all are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Request {
    pub axes: [Option<f32>; 3],
    /// Along the character's own axes.
    pub own: bool,
}

impl Request {
    /// All three world axes.
    pub fn world(speed: Vec3) -> Request {
        Request { axes: speed.to_array().map(Some), own: false }
    }

    pub fn is_empty(&self) -> bool {
        self.axes.iter().all(Option::is_none)
    }

    pub(crate) fn ask(&mut self, axes: [Option<f32>; 3], own: bool) {
        for (mine, asked) in self.axes.iter_mut().zip(axes) {
            if asked.is_some() {
                *mine = asked;
            }
        }
        self.own = own;
    }

    /// `base` (world axes) with the asked axes replaced; in the
    /// character's own axes (`rotation`) the other axes keep what `base`
    /// has along them.
    pub fn apply(&self, base: Vec3, rotation: Mat3) -> Vec3 {
        let set = |v: Vec3| Vec3::from_array(std::array::from_fn(|k| self.axes[k].unwrap_or(v[k])));
        if self.own {
            rotation * set(rotation.transpose() * base)
        } else {
            set(base)
        }
    }
}

/// A character's movement between ticks.
#[derive(Debug, Clone, Default)]
pub struct Motion {
    /// Asked for this tick, cleared after each move.
    pub proposed: Request,
    pub imposed: Request,
    /// How fast its animation moves it this tick, in its own axes (units
    /// a second); used in states with the animation flag.
    pub animated: Option<Vec3>,
    pub overrides: MechanicsOverride,
    pub on_ground: bool,
    pub report: CollisionReport,
    /// The moving object stood on, and where it was then.
    pub(crate) platform: Option<(usize, Mat4)>,
    /// Goes through the level (debug noclip).
    pub ghost: bool,
}

impl Motion {
    pub(crate) fn clear_requests(&mut self) {
        self.proposed = Request::default();
        self.imposed = Request::default();
        self.animated = None;
    }
}

/// How far a body is kept off surfaces it touches, and how far a contact
/// counts as touching.
const SKIN: f32 = 0.02;
/// How far below its feet a walking body looks for ground to stay on: a
/// small step, or as much as a steep slope drops over the distance walked.
const STEP_DOWN: f32 = 0.12;
const STEP_DOWN_SLOPE: f32 = 1.2;

/// One move of one body: new speed and position from the requests and the
/// mechanics, then out of the level's surfaces.
pub(crate) struct Move<'a> {
    pub collision: &'a CollisionWorld,
    pub mechanics: Mechanics,
    pub dt: f32,
}

impl Move<'_> {
    /// Returns the new transform and speed.
    pub fn run(&self, transform: Mat4, scale: Vec3, speed: Vec3, body: &Body, motion: &mut Motion) -> (Mat4, Vec3) {
        let m = &self.mechanics;
        let o = motion.overrides;
        let flags = (m.flags | o.on) & !o.off;
        let flag = |f: u32| flags & f != 0;
        let mut transform = transform;

        // carried by the platform it stands on
        if let Some((spo, then)) = motion.platform {
            if let Some(now) = self.collision.mover_delta(spo) {
                transform = now * then.inverse() * transform;
            }
        }

        let ticks = self.dt * 60.0;
        let inertia = |k: usize| o.inertia[k].unwrap_or(m.inertia[k]).clamp(0.0, 1.0);
        let rotation = Mat3::from_cols(
            transform.x_axis.truncate().normalize_or(Vec3::X),
            transform.y_axis.truncate().normalize_or(Vec3::Y),
            transform.z_axis.truncate().normalize_or(Vec3::Z),
        );
        let mut v = speed;
        // the move of its own this tick: the animation's step, turned into
        // the world, with a script's proposal along the axes it gives
        let animated = motion.animated.filter(|_| flag(mech::ANIMATION)).map(|a| transform.transform_vector3(a));
        let proposal = if motion.proposed.is_empty() { animated } else { Some(motion.proposed.apply(animated.unwrap_or(Vec3::ZERO), rotation)) };
        match proposal {
            Some(p) => {
                for k in 0..2 {
                    v[k] = if flag(mech::INERTIA) { p[k] + (v[k] - p[k]) * inertia(k).powf(ticks) } else { p[k] };
                }
                let vertical = p.z != 0.0 || (animated.is_some() && !flag(mech::GRAVITY));
                if vertical && !flag(mech::KEEP_Z_SPEED) {
                    v.z = if flag(mech::INERTIA) { p.z + (v.z - p.z) * inertia(2).powf(ticks) } else { p.z };
                }
            }
            None if flag(mech::INERTIA) => {
                for k in 0..2 {
                    v[k] *= inertia(k).powf(ticks);
                }
            }
            // nothing carries the speed over
            None => {
                v.x = 0.0;
                v.y = 0.0;
            }
        }
        // without gravity or inertia nothing carries the vertical speed either
        if !flag(mech::GRAVITY) && !flag(mech::INERTIA) && !flag(mech::KEEP_Z_SPEED) {
            v.z = proposal.map_or(0.0, |p| p.z);
        }
        if flag(mech::GRAVITY) {
            v.z -= o.gravity.unwrap_or(m.gravity) * self.dt;
        }
        // last, as the engine does: an imposed speed is the speed along its axes
        if !motion.imposed.is_empty() {
            v = motion.imposed.apply(v, rotation);
        }
        if flag(mech::SPEED_LIMIT) {
            for k in 0..3 {
                let limit = o.speed_max.map_or(m.max_inertia[k], |s| s[k]);
                if limit > 0.0 {
                    v[k] = v[k].clamp(-limit, limit);
                }
            }
        }

        let position = transform.w_axis.truncate();
        let Some(sphere) = body.spheres.first().filter(|_| !motion.ghost) else {
            motion.report = CollisionReport::default();
            motion.on_ground = false;
            motion.platform = None;
            transform.w_axis = (position + v * self.dt).extend(1.0);
            return (transform, v);
        };
        let radius = sphere.radius * scale.max_element().max(1e-3);
        let offset = transform.transform_vector3(sphere.centre * scale);
        let mut centre = position + offset;
        let delta = v * self.dt;
        let steps = ((delta.length() / (radius * 0.5)).ceil() as usize).clamp(1, 32);
        let mut report = CollisionReport::default();
        for _ in 0..steps {
            centre += delta / steps as f32;
            resolve(self.collision, &mut centre, radius, &mut v, &mut report);
        }
        // walking down a slope or off a small step: stay on the ground
        if motion.on_ground && report.ground.is_none() && v.z <= 0.0 {
            let reach = STEP_DOWN + Vec3::new(delta.x, delta.y, 0.0).length() * STEP_DOWN_SLOPE;
            if let Some(hit) = self.collision.ray(centre, centre - Vec3::Z * (radius + reach), true) {
                if Kind::of(hit.normal) == Kind::Ground && hit.flags & surface::NO_COLLISION == 0 && hit.flags & surface::WATER == 0 {
                    centre.z = hit.point.z + radius;
                    report.ground = Some(Touch { point: hit.point, normal: hit.normal, flags: hit.flags, ai_type: hit.ai_type, mover: None });
                    resolve(self.collision, &mut centre, radius, &mut v, &mut report);
                }
            }
        }
        if report.ground.is_some() && v.z < 0.0 {
            v.z = 0.0;
        }
        motion.on_ground = report.ground.is_some();
        motion.platform = report.ground.and_then(|g| g.mover).and_then(|spo| self.collision.mover_delta(spo).map(|d| (spo, d)));
        motion.report = report;
        transform.w_axis = (centre - offset).extend(1.0);
        (transform, v)
    }
}

/// Pushes a sphere out of what it is in, takes away the speed into those
/// surfaces and notes what it touches.
fn resolve(collision: &CollisionWorld, centre: &mut Vec3, radius: f32, v: &mut Vec3, report: &mut CollisionReport) {
    let mut contacts = Vec::new();
    for _ in 0..4 {
        contacts.clear();
        collision.contacts(*centre, radius, SKIN, &mut contacts);
        let mut deepest: Option<Contact> = None;
        for c in &contacts {
            if c.flags & surface::NO_COLLISION != 0 {
                continue;
            }
            if c.is_water() {
                report.water.get_or_insert(Touch::of(c));
                continue;
            }
            let slot = match Kind::of(c.push) {
                Kind::Ground => &mut report.ground,
                Kind::Wall => &mut report.wall,
                Kind::Ceiling => &mut report.ceiling,
            };
            slot.get_or_insert(Touch::of(c));
            if c.depth > 0.0 && deepest.as_ref().is_none_or(|d| c.depth > d.depth) {
                deepest = Some(*c);
            }
        }
        let Some(c) = deepest else { break };
        if Kind::of(c.push) == Kind::Ground {
            // ground holds the body up without letting it slide down a slope
            centre.z += c.depth / c.push.z;
            if v.z < 0.0 {
                v.z = 0.0;
            }
        } else {
            // a wall (or a slope too steep to stand on) stops the body
            // across, never lifts it: out along the level, and only the
            // speed into it goes, so gravity slides it down a steep slope
            // instead of the walk carrying it up
            let across = Vec3::new(c.push.x, c.push.y, 0.0);
            let out = across.length();
            if out < 1e-4 {
                *centre += c.push * c.depth;
                continue;
            }
            let across = across / out;
            *centre += across * (c.depth / out).min(c.depth * 4.0);
            let into = v.dot(across);
            if into < 0.0 {
                *v -= across * into;
            }
        }
    }
}

/// How far a transform has to turn about the vertical, the short way, to look
/// along a horizontal direction (radians, counter-clockwise positive).
/// Characters look along their −Y axis.
pub fn turn_to(m: &Mat4, direction: Vec3) -> f32 {
    let look = -m.y_axis.truncate();
    let now = look.y.atan2(look.x);
    let want = direction.y.atan2(direction.x);
    let mut d = want - now;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

/// Turns a transform about the vertical towards a horizontal direction, at
/// most `max` radians.
pub fn turn_toward(m: Mat4, direction: Vec3, max: f32) -> Mat4 {
    let angle = turn_to(&m, direction).clamp(-max, max);
    if angle.abs() < 1e-6 {
        return m;
    }
    let position = m.w_axis;
    let mut out = Mat4::from_rotation_z(angle) * Mat4::from_cols(m.x_axis, m.y_axis, m.z_axis, glam::Vec4::W);
    out.w_axis = position;
    out
}

/// The speed that throws something from `from` to `to` so that it rises
/// `height` above the higher of the two (`JumpImpulsion`). An estimate: the
/// original's formula is not known.
pub fn jump_impulse(from: Vec3, to: Vec3, height: f32, gravity: f32) -> Vec3 {
    let g = gravity.max(0.1);
    let apex = from.z.max(to.z) + height.max(0.0);
    let up = (2.0 * g * (apex - from.z)).max(0.0).sqrt();
    let time = up / g + (2.0 * (apex - to.z).max(0.0) / g).sqrt();
    let flat = Vec3::new(to.x - from.x, to.y - from.y, 0.0);
    let across = if time > 1e-4 { flat / time } else { Vec3::ZERO };
    Vec3::new(across.x, across.y, up)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collide::Surface;

    fn card(flags: u32, gravity: f32, inertia: [f32; 3]) -> Mechanics {
        Mechanics { kind: 1, flags, gravity, max_rebound: 0.0, slope_limit: 1.0, inertia, tilt_intensity: 0.0, tilt_inertia: 0.0, tilt_origin: 0.0, max_inertia: [40.0; 3] }
    }

    fn floor() -> CollisionWorld {
        let mut w = CollisionWorld::default();
        let (a, b, c, d) = (Vec3::new(-50.0, -50.0, 0.0), Vec3::new(50.0, -50.0, 0.0), Vec3::new(50.0, 50.0, 0.0), Vec3::new(-50.0, 50.0, 0.0));
        w.add(Surface { a, b, c, normal: Vec3::Z, flags: 0, ai_type: 0 });
        w.add(Surface { a, b: c, c: d, normal: Vec3::Z, flags: 0, ai_type: 0 });
        // a wall at x = 5 facing −X
        let (e, f, g, h) = (Vec3::new(5.0, -50.0, 0.0), Vec3::new(5.0, 50.0, 0.0), Vec3::new(5.0, 50.0, 10.0), Vec3::new(5.0, -50.0, 10.0));
        w.add(Surface { a: e, b: g, c: f, normal: -Vec3::X, flags: 0, ai_type: 0 });
        w.add(Surface { a: e, b: h, c: g, normal: -Vec3::X, flags: 0, ai_type: 0 });
        w
    }

    fn rayman() -> Body {
        Body { spheres: vec![BodySphere { centre: Vec3::new(0.0, 0.0, 0.8), radius: 0.8 }] }
    }

    #[test]
    fn a_body_falls_lands_and_walks_into_a_wall() {
        let world = floor();
        let mv = Move { collision: &world, mechanics: card(mech::GRAVITY, 25.0, [0.0; 3]), dt: 1.0 / 60.0 };
        let mut motion = Motion::default();
        let (mut t, mut v) = (Mat4::from_translation(Vec3::new(0.0, 0.0, 3.0)), Vec3::ZERO);
        for _ in 0..120 {
            (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
            motion.clear_requests();
        }
        assert!(motion.on_ground);
        assert!(t.w_axis.z.abs() < 0.05, "standing at {}", t.w_axis.z);
        assert!(v.z.abs() < 1e-4);
        // walk along +X for two seconds: stops at the wall, still on the ground
        for _ in 0..120 {
            motion.proposed = Request::world(Vec3::new(6.0, 0.0, 0.0));
            (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
            motion.clear_requests();
        }
        assert!((t.w_axis.x - 4.2).abs() < 0.05, "stopped at {}", t.w_axis.x);
        assert!(motion.report.wall.is_some() && motion.on_ground);
        // it didn't turn by itself
        assert!((-t.y_axis.truncate()).dot(-Vec3::Y) > 0.99);
    }

    /// The floor with a slope of `degrees` rising along +X from x = 2.
    fn ramp(degrees: f32) -> CollisionWorld {
        let mut w = CollisionWorld::default();
        let (a, b, c, d) = (Vec3::new(-50.0, -50.0, 0.0), Vec3::new(2.0, -50.0, 0.0), Vec3::new(2.0, 50.0, 0.0), Vec3::new(-50.0, 50.0, 0.0));
        w.add(Surface { a, b, c, normal: Vec3::Z, flags: 0, ai_type: 0 });
        w.add(Surface { a, b: c, c: d, normal: Vec3::Z, flags: 0, ai_type: 0 });
        let (t, rise) = (degrees.to_radians().tan(), 20.0);
        let (e, f) = (Vec3::new(2.0 + rise / t, -50.0, rise), Vec3::new(2.0 + rise / t, 50.0, rise));
        let normal = (f - c).cross(e - c).normalize();
        let normal = if normal.z < 0.0 { -normal } else { normal };
        w.add(Surface { a: b, b: e, c: f, normal, flags: 0, ai_type: 0 });
        w.add(Surface { a: b, b: f, c, normal, flags: 0, ai_type: 0 });
        w
    }

    /// Walks along +X for `seconds`; returns where it ended up.
    fn walk_up(world: &CollisionWorld, from: Vec3, seconds: f32) -> (Mat4, Motion) {
        let mv = Move { collision: world, mechanics: card(mech::GRAVITY, 25.0, [0.0; 3]), dt: 1.0 / 60.0 };
        let mut motion = Motion::default();
        let (mut t, mut v) = (Mat4::from_translation(from), Vec3::ZERO);
        for _ in 0..(seconds * 60.0) as usize {
            motion.proposed = Request::world(Vec3::new(6.0, 0.0, 0.0));
            (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
            motion.clear_requests();
        }
        (t, motion)
    }

    #[test]
    fn walking_goes_up_gentle_slopes_but_not_steep_ones() {
        // 30°: walked up, standing on it
        let (t, motion) = walk_up(&ramp(30.0), Vec3::ZERO, 2.0);
        assert!(t.w_axis.z > 3.0, "climbed to {}", t.w_axis.z);
        assert!(motion.on_ground);
        // 60°: stopped at its foot, however long it walks into it
        let (t, motion) = walk_up(&ramp(60.0), Vec3::ZERO, 3.0);
        assert!(t.w_axis.z < 0.3, "glided up to {}", t.w_axis.z);
        assert!(motion.report.wall.is_some());
        // put on the steep slope, it slides down it
        let (t, _) = walk_up(&ramp(60.0), Vec3::new(4.0, 0.0, 3.0), 0.0);
        let mv = Move { collision: &ramp(60.0), mechanics: card(mech::GRAVITY, 25.0, [0.0; 3]), dt: 1.0 / 60.0 };
        let (mut t, mut v, mut motion) = (t, Vec3::ZERO, Motion::default());
        for _ in 0..180 {
            (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
            motion.clear_requests();
        }
        assert!(t.w_axis.z < 0.3 && t.w_axis.x < 2.5, "still on the slope at {}", t.w_axis);
    }

    #[test]
    fn an_animation_moves_its_character_along_where_it_looks() {
        let world = floor();
        // Rayman's walking card: animation, gravity, on ground...
        let mv = Move { collision: &world, mechanics: card(0x2825, 9.81, [0.0; 3]), dt: 1.0 / 60.0 };
        let mut motion = Motion { on_ground: true, ..Default::default() };
        // looking along +X (its −Y axis turned there)
        let mut t = turn_toward(Mat4::IDENTITY, Vec3::X, 4.0);
        let mut v = Vec3::ZERO;
        for _ in 0..60 {
            // the run animation: 0.225 a frame at 60 frames a second
            motion.animated = Some(Vec3::new(0.0, -0.225 * 60.0, 0.0));
            (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
            motion.clear_requests();
        }
        // ran up to the wall at x = 5 (body radius 0.8), on the ground
        assert!((t.w_axis.x - 4.2).abs() < 0.05, "at {}", t.w_axis.x);
        assert!(t.w_axis.y.abs() < 1e-3 && motion.on_ground);
        // a script's proposal wins over the animation
        motion.animated = Some(Vec3::new(0.0, -13.5, 0.0));
        motion.proposed = Request::world(Vec3::new(-3.0, 0.0, 0.0));
        (_, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
        assert!((v.x + 3.0).abs() < 1e-4);
        // without the flag the animation doesn't move it
        let still = Move { mechanics: card(mech::GRAVITY, 9.81, [0.0; 3]), ..mv };
        let mut motion = Motion { on_ground: true, animated: Some(Vec3::new(0.0, -13.5, 0.0)), ..Default::default() };
        let (_, v) = still.run(Mat4::IDENTITY, Vec3::ONE, Vec3::ZERO, &rayman(), &mut motion);
        assert!(v.length() < 1e-4);
    }

    #[test]
    fn inertia_one_keeps_an_imposed_jump() {
        let world = floor();
        let mv = Move { collision: &world, mechanics: card(mech::GRAVITY | mech::INERTIA, 25.0, [1.0, 1.0, 1.0]), dt: 1.0 / 60.0 };
        let mut motion = Motion { on_ground: true, ..Default::default() };
        let (mut t, mut v) = (Mat4::IDENTITY, Vec3::ZERO);
        motion.imposed = Request::world(Vec3::new(-3.0, 0.0, 10.0));
        (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
        motion.clear_requests();
        let mut top: f32 = 0.0;
        for _ in 0..30 {
            motion.proposed = Request::world(Vec3::ZERO);
            (t, v) = mv.run(t, Vec3::ONE, v, &rayman(), &mut motion);
            motion.clear_requests();
            top = top.max(t.w_axis.z);
        }
        // 10 up against 25 down rises 2 units; the proposal didn't stop it
        assert!((top - 2.0).abs() < 0.2, "rose {top}");
        assert!((v.x + 3.0).abs() < 1e-4);
    }

    #[test]
    fn jump_impulse_reaches_its_target() {
        let (from, to) = (Vec3::ZERO, Vec3::new(6.0, 0.0, 1.0));
        let v = jump_impulse(from, to, 2.0, 25.0);
        // fly it
        let (mut p, mut s, dt) = (from, v, 1.0 / 600.0);
        let mut best = f32::MAX;
        for _ in 0..6000 {
            s.z -= 25.0 * dt;
            p += s * dt;
            best = best.min(p.distance(to));
        }
        assert!(best < 0.05, "missed by {best}");
    }

    #[test]
    fn turning_takes_the_short_way() {
        let m = Mat4::IDENTITY; // looks along −Y
        let t = turn_toward(m, Vec3::X, 0.1);
        let look = -t.y_axis.truncate();
        // from −Y towards +X is a left turn (counter-clockwise)
        assert!(look.x > 0.0 && look.y < 0.0);
    }
}
