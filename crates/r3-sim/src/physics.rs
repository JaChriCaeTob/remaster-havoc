//! What scripts ask of the physics and the input: speeds, mechanics,
//! collision reports, rays into the level, buttons and the stick.

use glam::Vec3;

use crate::dynamics::{jump_impulse, mech, CollisionReport, Touch};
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
            "GetMechanicGravityFactor" => Value::Float(self.actors[me].motion.overrides.gravity_factor.unwrap_or(1.0)),
            "JumpImpulsion" => {
                let gravity = self.actors[me].state.and_then(|s| self.states.get(&s)).and_then(|s| s.mechanics).map_or(25.0, |m| m.gravity);
                let factor = self.actors[me].motion.overrides.gravity_factor.unwrap_or(1.0);
                Value::Vector(jump_impulse(arg(0).vector(), arg(1).vector(), arg(2).float(), gravity * factor))
            }
            _ => return None,
        })
    }

    pub(crate) fn physics_procedure(&mut self, name: &str, args: &[Value], me: ActorId) -> bool {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        let f = |i: usize| args.get(i).map_or(0.0, |v| v.float());
        let rot = self.actors[me].rotation();
        let speed = self.actors[me].speed;
        let actor = &mut self.actors[me];
        let motion = &mut actor.motion;
        // speeds along the character's own axes become world speeds; per-axis
        // requests keep the other axes as they are
        let local = |axes: [Option<f32>; 3], base: Vec3| -> Vec3 {
            let l = rot.transpose() * base;
            rot * Vec3::new(axes[0].unwrap_or(l.x), axes[1].unwrap_or(l.y), axes[2].unwrap_or(l.z))
        };
        let current_proposal = motion.proposed.unwrap_or(speed);
        match name {
            "ProposeSpeed" => motion.proposed = Some(rot * arg(0).vector()),
            "ProposeAbsoluteSpeed" => motion.proposed = Some(arg(0).vector()),
            "ProposeSpeedX" => motion.proposed = Some(local([Some(f(0)), None, None], current_proposal)),
            "ProposeSpeedY" => motion.proposed = Some(local([None, Some(f(0)), None], current_proposal)),
            "ProposeSpeedZ" => motion.proposed = Some(local([None, None, Some(f(0))], current_proposal)),
            "ProposeAbsoluteSpeedZ" => motion.proposed = Some(Vec3::new(current_proposal.x, current_proposal.y, f(0))),
            "ProposeAbsoluteSpeedXY" => motion.proposed = Some(Vec3::new(f(0), f(1), current_proposal.z)),
            "ImposeSpeed" => motion.imposed = (rot * arg(0).vector()).to_array().map(Some),
            "ImposeSpeedXYZ" => motion.imposed = (rot * Vec3::new(f(0), f(1), f(2))).to_array().map(Some),
            "ImposeSpeedX" | "ImposeSpeedY" | "ImposeSpeedZ" | "ImposeSpeedXY" => {
                let axes = match name {
                    "ImposeSpeedX" => [Some(f(0)), None, None],
                    "ImposeSpeedY" => [None, Some(f(0)), None],
                    "ImposeSpeedZ" => [None, None, Some(f(0))],
                    _ => [Some(f(0)), Some(f(1)), None],
                };
                motion.imposed = local(axes, speed).to_array().map(Some);
            }
            "ImposeAbsoluteSpeed" => motion.imposed = arg(0).vector().to_array().map(Some),
            "ImposeAbsoluteSpeedX" => motion.imposed[0] = Some(f(0)),
            "ImposeAbsoluteSpeedY" => motion.imposed[1] = Some(f(0)),
            "ImposeAbsoluteSpeedZ" => motion.imposed[2] = Some(f(0)),
            "ImposeAbsoluteSpeedXY" => {
                motion.imposed[0] = Some(f(0));
                motion.imposed[1] = Some(f(1));
            }
            "SetMechanicGravity" => motion.overrides.set_flag(mech::GRAVITY, arg(0).truthy()),
            "SetMechanicCollide" => motion.overrides.set_flag(mech::COLLISION, arg(0).truthy()),
            "SetMechanicOnGround" => motion.overrides.set_flag(mech::ON_GROUND, arg(0).truthy()),
            "SetMechanicCollisionControl" => motion.overrides.set_flag(mech::COLLISION_CONTROL, arg(0).truthy()),
            "SetMechanicKeepSpeedZ" => motion.overrides.set_flag(mech::KEEP_Z_SPEED, arg(0).truthy()),
            "SetMechanicSpeedLimit" => motion.overrides.set_flag(mech::SPEED_LIMIT, arg(0).truthy()),
            "SetMechanicInertia" => motion.overrides.set_flag(mech::INERTIA, arg(0).truthy()),
            "SetMechanicStream" => motion.overrides.set_flag(mech::STREAM, arg(0).truthy()),
            "SetMechanicScale" => motion.overrides.set_flag(mech::SCALE, arg(0).truthy()),
            "SetMechanicGravityFactor" => motion.overrides.gravity_factor = Some(f(0)),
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
