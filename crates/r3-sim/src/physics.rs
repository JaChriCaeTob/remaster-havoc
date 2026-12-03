//! What scripts ask of the physics and the input: speeds, mechanics,
//! collision reports, rays into the level, buttons and the stick.

use glam::Vec3;

use crate::dynamics::{jump_impulse, mech, turn_to, turn_toward, CollisionReport, Touch};
use crate::value::Value;
use crate::world::{ActorId, World};

/// The touch a report kind names (`GetCollideMaterialType2(1)`...): 1
/// ground, 2 wall, 3 ceiling, 4 water, otherwise whatever was touched.
/// Read from how the game's scripts pair kinds and surface flags (1 with
/// death and lava, 4 with water).
fn touch_of(report: &CollisionReport, kind: i32) -> Option<Touch> {
    match kind {
        1 => report.ground,
        2 => report.wall,
        3 => report.ceiling,
        4 => report.water,
        _ => report.any().or(report.water),
    }
}

/// Whether a zone mask includes the body (zone 0).
fn zone_mask(args: &[Value]) -> bool {
    args.first().is_some_and(|m| m.int() & 1 != 0)
}

impl World {
    fn report(&self, a: ActorId) -> &CollisionReport {
        &self.actors[a].motion.report
    }

    fn held(&self, args: &[Value]) -> (bool, bool) {
        let Some(at) = args.first().and_then(|v| v.ptr()) else { return (false, false) };
        (self.held_now.contains(&at), self.held_before.contains(&at))
    }

    /// The gravity pulling a character now: what a script set, else its
    /// state's card's (25, the jumping and falling cards', for a state
    /// without one).
    fn gravity_of(&self, a: ActorId) -> f32 {
        let card = self.actors[a].state.and_then(|s| self.states.get(&s)).and_then(|s| s.mechanics).map_or(25.0, |m| m.gravity);
        self.actors[a].motion.overrides.gravity.unwrap_or(card)
    }

    /// How far the stick is pushed, 0 to 100, as the game measures it.
    fn analog(&self) -> f32 {
        (Vec3::new(self.input.stick[0], self.input.stick[1], 0.0).length() * 100.0).min(100.0)
    }

    pub(crate) fn physics_condition(&mut self, name: &str, args: &[Value], me: ActorId) -> Option<bool> {
        let r = *self.report(me);
        Some(match name {
            "PressedBut" => self.held(args).0,
            "JustPressedBut" => {
                let (now, before) = self.held(args);
                now && !before
            }
            "ReleasedBut" => !self.held(args).0,
            "JustReleasedBut" => {
                let (now, before) = self.held(args);
                !now && before
            }
            "CollideWithGround" => r.ground.is_some(),
            "CollideWithWall" => r.wall.is_some(),
            "CollideWithCeiling" => r.ceiling.is_some(),
            "CollideWithWater" => r.water.is_some(),
            "CollideWithNothing" => r.nothing(),
            // the mask picks movement zones by bit; only the first zone (the body) moves
            "ZDMCollideWithGround" | "IsZDMCollideWithGround" => zone_mask(args) && r.ground.is_some(),
            "IsZDMCollideWithWall" => zone_mask(args) && r.wall.is_some(),
            "IsZDMCollideWithCeiling" => zone_mask(args) && r.ceiling.is_some(),
            "CmtIdentifierContainsMask" => {
                let (id, mask) = (args.first().map_or(0, |v| v.int()), args.get(1).map_or(0, |v| v.int()));
                id & mask != 0
            }
            "IsMechanicCrash" => false,
            _ => return None,
        })
    }

    pub(crate) fn physics_function(&mut self, name: &str, args: &[Value], me: ActorId) -> Option<Value> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        let r = *self.report(me);
        Some(match name {
            "InputAnalogicValue" | "InputAnalogicValue2" | "InputAnalogicValueX" => Value::Float(self.analog()),
            // the stick of a pad (the argument), as the PadXxx fields give it
            "PAD2_GetGlobalVector" => Value::Vector(self.pad.global),
            "PAD2_GetHorizontalAxis" => Value::Float(self.pad.horizontal),
            "PAD2_GetVerticalAxis" => Value::Float(self.pad.vertical),
            "PAD2_GetAnalogForce" => Value::Float(self.pad.force),
            "PAD2_GetTrueAnalogForce" => Value::Float(self.pad.true_force),
            "PAD2_GetRotationAngle" => Value::Float(self.pad.rotation),
            "PAD2_GetPadSector" => Value::Int(0),
            "PAD_GetHorizontalInvertion" | "PAD_GetVerticalInvertion" => Value::Int(0),
            "GetCollideMaterialType" => Value::Int(r.any().map_or(0, |t| t.flags as i32)),
            "GetCollideMaterialType2" => Value::Int(touch_of(&r, arg(0).int()).map_or(0, |t| t.flags as i32)),
            "GetCollidePoint" => Value::Vector(r.any().map_or(Vec3::ZERO, |t| t.point)),
            "GetCollidePoint2" => Value::Vector(touch_of(&r, arg(0).int()).map_or(Vec3::ZERO, |t| t.point)),
            "GetNormalCollideVector" => Value::Vector(r.any().map_or(Vec3::ZERO, |t| t.normal)),
            "GetNormalCollideVector2" => Value::Vector(touch_of(&r, arg(0).int()).map_or(Vec3::ZERO, |t| t.normal)),
            // a segment from a point along a vector: the first surface on it, or nothing (0, 0, 0)
            "GetCollisionPoint" | "GetCollisionVector" => {
                let (from, along) = (arg(0).vector(), arg(1).vector());
                let hit = self.collision.ray(from, from + along, false);
                Value::Vector(match (hit, name) {
                    (Some(h), "GetCollisionPoint") => h.point,
                    (Some(h), _) => h.normal,
                    (None, _) => Vec3::ZERO,
                })
            }
            "GetCollisionPointMaterial" => {
                let (from, along, mask) = (arg(0).vector(), arg(1).vector(), arg(3).int() as u16);
                Value::Vector(self.collision.ray_where(from, from + along, false, |f| f & mask != 0).map_or(Vec3::ZERO, |h| h.point))
            }
            "GetMechanicGravityFactor" => Value::Float(self.gravity_of(me)),
            "JumpImpulsion" => Value::Vector(jump_impulse(arg(0).vector(), arg(1).vector(), arg(2).float(), self.gravity_of(me))),
            _ => return None,
        })
    }

    /// `ReadAnalogJoystick(pad, dead zone, ?, ?, smoothing, read, turn, ?)`,
    /// which the camera runs for Rayman every tick of his moving rules:
    /// with `read` and `turn`, turns the main character towards the stick
    /// (as the camera sees it) once it is pushed past the dead zone (in
    /// percent). Smoothing is how much of the turn is left after 1/60 s:
    /// 0.8 walking, 0.9 running, 0 (with no turn) while strafing. What the
    /// third, fourth and last numbers do isn't known.
    fn read_analog_joystick(&mut self, args: &[Value]) {
        let f = |i: usize| args.get(i).map_or(0.0, |v| v.float());
        let flag = |i: usize| args.get(i).is_some_and(|v| v.truthy());
        let direction = Vec3::new(self.pad.global.x, self.pad.global.y, 0.0);
        let Some(main) = self.main_actor.filter(|_| flag(5) && flag(6)) else { return };
        if self.pad.force <= f(1) || direction.length() < 1e-3 {
            return;
        }
        let left = f(4).clamp(0.0, 1.0).powf(self.clock.delta_ms as f32 / (1000.0 / 60.0));
        let m = &mut self.actors[main].transform;
        let angle = turn_to(m, direction) * (1.0 - left);
        *m = turn_toward(*m, direction, angle.abs());
        self.pad.rotation = self.pad_rotation();
    }

    pub(crate) fn physics_procedure(&mut self, name: &str, args: &[Value], me: ActorId) -> bool {
        if name == "ReadAnalogJoystick" {
            self.read_analog_joystick(args);
            return true;
        }
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        let f = |i: usize| args.get(i).map_or(0.0, |v| v.float());
        let actor = &mut self.actors[me];
        let motion = &mut actor.motion;
        // `ProposeSpeed…` and `ImposeSpeed…`: along the character's own axes,
        // or the world's with `Absolute`; the move works them out
        let request = name
            .strip_prefix("Propose")
            .map(|rest| (false, rest))
            .or_else(|| name.strip_prefix("Impose").map(|rest| (true, rest)))
            .and_then(|(impose, rest)| {
                let (own, axes) = match rest.strip_prefix("AbsoluteSpeed") {
                    Some(axes) => (false, axes),
                    None => (true, rest.strip_prefix("Speed")?),
                };
                let axes = match axes {
                    "" => arg(0).vector().to_array().map(Some),
                    "X" => [Some(f(0)), None, None],
                    "Y" => [None, Some(f(0)), None],
                    "Z" => [None, None, Some(f(0))],
                    "XY" => [Some(f(0)), Some(f(1)), None],
                    "XYZ" => [Some(f(0)), Some(f(1)), Some(f(2))],
                    _ => return None,
                };
                Some((impose, own, axes))
            });
        if let Some((impose, own, axes)) = request {
            if impose { &mut motion.imposed } else { &mut motion.proposed }.ask(axes, own);
            return true;
        }
        match name {
            "SetMechanicGravity" => motion.overrides.set_flag(mech::GRAVITY, arg(0).truthy()),
            "SetMechanicCollide" => motion.overrides.set_flag(mech::COLLISION, arg(0).truthy()),
            "SetMechanicOnGround" => motion.overrides.set_flag(mech::ON_GROUND, arg(0).truthy()),
            "SetMechanicCollisionControl" => motion.overrides.set_flag(mech::COLLISION_CONTROL, arg(0).truthy()),
            "SetMechanicKeepSpeedZ" => motion.overrides.set_flag(mech::KEEP_Z_SPEED, arg(0).truthy()),
            "SetMechanicSpeedLimit" => motion.overrides.set_flag(mech::SPEED_LIMIT, arg(0).truthy()),
            "SetMechanicInertia" => motion.overrides.set_flag(mech::INERTIA, arg(0).truthy()),
            "SetMechanicStream" => motion.overrides.set_flag(mech::STREAM, arg(0).truthy()),
            "SetMechanicScale" => motion.overrides.set_flag(mech::SCALE, arg(0).truthy()),
            "SetMechanicGravityFactor" => motion.overrides.gravity = Some(f(0)),
            "SetMechanicInertiaX" => motion.overrides.inertia[0] = Some(f(0)),
            "SetMechanicInertiaY" => motion.overrides.inertia[1] = Some(f(0)),
            "SetMechanicInertiaZ" => motion.overrides.inertia[2] = Some(f(0)),
            "SetMechanicInertiaXYZ" => motion.overrides.inertia = [Some(f(0)), Some(f(1)), Some(f(2))],
            "SetMechanicSpeedMax" => motion.overrides.speed_max = Some(arg(0).vector()),
            "ClearCollisionReport" => motion.report = CollisionReport::default(),
            // nothing remembered about the last character touched yet
            "ResetLastCollisionActor" | "LibereActivationZDM" => {}
            _ => return false,
        }
        true
    }
}
