//! What scripts ask of the physics and the input: speeds, mechanics,
//! collision reports, rays into the level, buttons and the stick.

use glam::Vec3;
use r3_data::level::collision::{flags as surface, ZoneKind};

use crate::dynamics::{jump_impulse, mech, turn_to, turn_toward, CollisionReport, MechanicsOverride, Touch};
use crate::value::Value;
use crate::world::{ActorId, World};

/// The touch a CPA collision kind names (`GetCollideMaterialType2`,
/// `GetCollidePoint2`, `GetNormalCollideVector2`, `GetScrollSpeed`):
/// 0 ground/any, 1 ground, 2 wall, 3 perso (actor collision), 4 water, 5 ceiling.
pub(crate) fn touch_of(world: &World, me: ActorId, report: &CollisionReport, kind: i32) -> Option<Touch> {
    match kind {
        0 => report.ground.or_else(|| report.any()).or(report.water),
        1 => report.ground,
        2 => report.wall,
        3 => {
            let a = &world.actors[me];
            let p_me = a.position();
            if let Some((point, normal)) = a.frame_collision_point.or(a.last_collision_point) {
                return Some(Touch {
                    point,
                    normal,
                    flags: 0,
                    ai_type: 0,
                    zdm_flags: 0,
                    mover: None,
                    spo: None,
                    actor: a.frame_collision_actor.or(a.last_collision_actor),
                });
            }
            if let Some(other_id) = a.frame_collision_actor.or(a.last_collision_actor) {
                if let Some(b) = world.actors.get(other_id).filter(|act| act.active) {
                    let p_other = b.position();
                    let delta = p_me - p_other;
                    let normal = delta.normalize_or(Vec3::Z);
                    let contact = if let Some(s) = b.body.as_ref().and_then(|bd| bd.spheres.first()) {
                        let r = s.radius * b.scale.max_element().max(1e-3);
                        let c = p_other + b.transform.transform_vector3(s.centre * b.scale);
                        c + normal * r
                    } else {
                        p_me.lerp(p_other, 0.5)
                    };
                    return Some(Touch {
                        point: contact,
                        normal,
                        flags: 0,
                        ai_type: 0,
                        zdm_flags: 0,
                        mover: None,
                        spo: None,
                        actor: Some(other_id),
                    });
                }
            }
            Some(Touch {
                point: p_me,
                normal: Vec3::Z,
                flags: 0,
                ai_type: 0,
                zdm_flags: 0,
                mover: None,
                spo: None,
                actor: None,
            })
        }
        4 => report.water,
        5 => report.ceiling,
        _ => report.any().or(report.water),
    }
}

/// Tests `mask` against `flags`: all bits of `mask` must be set (exe 0x4f5730).
fn has_mask(flags: u16, args: &[Value]) -> bool {
    let mask = args.first().map_or(0, |v| v.int()) as u16;
    flags & mask == mask
}

impl World {
    fn report(&self, a: ActorId) -> &CollisionReport {
        &self.actors[a].motion.report
    }

    fn held(&self, args: &[Value]) -> (bool, bool) {
        let Some(at) = args.first().and_then(|v| v.ptr()) else { return (false, false) };
        if self.disabled_buttons.contains(&at) {
            return (false, false);
        }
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
            // ZDMCollideWith* (0x4f6600) tests the character's own ZDM sphere material bits;
            // IsZDMCollideWith* (0x4f7440) tests the collided level surface's material bits
            "ZDMCollideWithGround" => r.ground.is_some_and(|t| has_mask(t.zdm_flags, args)),
            "ZDMCollideWithWall" => r.wall.is_some_and(|t| has_mask(t.zdm_flags, args)),
            "ZDMCollideWithCeiling" => r.ceiling.is_some_and(|t| has_mask(t.zdm_flags, args)),
            "IsZDMCollideWithGround" => r.ground.is_some_and(|t| has_mask(t.flags, args)),
            "IsZDMCollideWithWall" => r.wall.is_some_and(|t| has_mask(t.flags, args)),
            "IsZDMCollideWithCeiling" => r.ceiling.is_some_and(|t| has_mask(t.flags, args)),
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
            "PAD2_GetPadSector" => Value::Int(self.pad.sector),
            "PAD_GetHorizontalInvertion" | "PAD_GetVerticalInvertion" => Value::Int(0),
            "GetCollideMaterialType" => Value::Int(r.any().map_or(0, |t| t.flags as i32)),
            "GetCollideMaterialType2" => Value::Int(touch_of(self, me, &r, arg(0).int()).map_or(0, |t| t.flags as i32)),
            "GetCollidePoint" => Value::Vector(r.any().map_or(Vec3::ZERO, |t| t.point)),
            "GetCollidePoint2" => Value::Vector(touch_of(self, me, &r, arg(0).int()).map_or(Vec3::ZERO, |t| t.point)),
            "GetNormalCollideVector" => Value::Vector(r.any().map_or(Vec3::ZERO, |t| t.normal)),
            "GetNormalCollideVector2" => Value::Vector(touch_of(self, me, &r, arg(0).int()).map_or(Vec3::ZERO, |t| t.normal)),
            // ground contact point when the surface is a grabbable ledge (exe 0x4d6e4d, bit 2)
            "GetHandsCollidePoint" => Value::Vector(r.ground.filter(|t| t.flags & surface::GRABBABLE_LEDGE != 0).map_or(Vec3::ZERO, |t| t.point)),
            // the static or moving SPO collided with (exe 0x4d8370)
            "GetSPO_GetCollidedSPO" => Value::Ptr(r.ground.and_then(|t| t.mover.and_then(|i| self.spos.get(i)).map(|s| s.at).or(t.spo))),
            "GetSPO_GetCollidedWallSPO" => Value::Ptr(r.wall.and_then(|t| t.mover.and_then(|i| self.spos.get(i)).map(|s| s.at).or(t.spo))),
            "GetSPO_GetCollidedCeilingSPO" => Value::Ptr(r.ceiling.and_then(|t| t.spo.or_else(|| t.mover.and_then(|i| self.spos.get(i)).map(|s| s.at)))),
            // local position and dimensions of a zone, 1-based (exe 0x4d1380, 0x4d0b30)
            "LitPositionZDM" | "LitPositionZDE" | "LitPositionZDD" => {
                let idx = usize::try_from(arg(0).int() - 1).ok();
                let pos = match (name, idx) {
                    ("LitPositionZDM", Some(i)) => self.actors[me].body.as_ref().and_then(|b| b.spheres.get(i)).map(|s| s.centre),
                    ("LitPositionZDE", Some(i)) => self.actors[me].zones.as_ref().and_then(|z| z.set.zones[ZoneKind::Zde as usize].get(i)).and_then(|s| s.first()).map(|s| s.centre()),
                    ("LitPositionZDD", Some(i)) => self.actors[me].zones.as_ref().and_then(|z| z.set.zones[ZoneKind::Zdd as usize].get(i)).and_then(|s| s.first()).map(|s| s.centre()),
                    _ => None,
                };
                Value::Vector(pos.unwrap_or(Vec3::ZERO))
            }
            "LitDimensionZDM" | "LitDimensionZDE" | "LitDimensionZDD" => {
                let idx = usize::try_from(arg(0).int() - 1).ok();
                let dim = match (name, idx) {
                    ("LitDimensionZDM", Some(i)) => self.actors[me].body.as_ref().and_then(|b| b.spheres.get(i)).map(|s| Vec3::splat(s.radius)),
                    ("LitDimensionZDE", Some(i)) => self.actors[me].zones.as_ref().and_then(|z| z.set.zones[ZoneKind::Zde as usize].get(i)).and_then(|s| s.first()).map(|s| s.dimension()),
                    ("LitDimensionZDD", Some(i)) => self.actors[me].zones.as_ref().and_then(|z| z.set.zones[ZoneKind::Zdd as usize].get(i)).and_then(|s| s.first()).map(|s| s.dimension()),
                    _ => None,
                };
                Value::Vector(dim.unwrap_or(Vec3::ZERO))
            }
            // a segment from a point along a vector: the first surface on it, or nothing (0, 0, 0)
            "GetCollisionPoint" | "GetCollisionVector" => {
                let (from, along) = (arg(0).vector(), arg(1).vector());
                // CPA raycasts are front-face only so LOS rays from cliff-perched
                // actors (e.g. `NIK_mChameleon` Matuvus in `moor_00`/`moor_30`)
                // don't hit backfaces of overhanging rock shells.
                // While Rayman is actively climbing (`rule[48]`/`rule[69]`), his
                // orientation fallback calls `GetCollisionVector` straight into the
                // wall: prefer `CLIMBABLE_WALL` surfaces first so adjacent stone
                // bevels/pillars never twist him off the climbable surface.
                let hit = if name == "GetCollisionVector" && self.is_rayman_climbing(me) {
                    self.collision
                        .ray_where(from, from + along, true, |f| {
                            f & surface::CLIMBABLE_WALL != 0 && f & surface::NO_COLLISION == 0
                        })
                        .filter(|h| h.normal.z.abs() < 0.92)
                        .or_else(|| self.collision.ray(from, from + along, true))
                } else {
                    self.collision.ray(from, from + along, true)
                };
                Value::Vector(match (hit, name) {
                    (Some(h), "GetCollisionPoint") => h.point,
                    (Some(h), _) => h.normal,
                    (None, _) => Vec3::ZERO,
                })
            }
            "GetCollisionPointMaterial" => {
                let (from, along, mask) = (arg(0).vector(), arg(1).vector(), arg(3).int() as u16);
                Value::Vector(self.collision.ray_where(from, from + along, true, |f| f & mask != 0).map_or(Vec3::ZERO, |h| h.point))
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
        let mode = args.get(5).map_or(0, |v| v.int());
        let Some(main) = self.main_actor else { return };
        if mode == 0 {
            if self.is_rayman_climbing(main) {
                self.pad.global = Vec3::ZERO;
                self.pad.horizontal = 0.0;
                self.pad.vertical = 0.0;
                self.pad.force = 0.0;
                self.pad.true_force = 0.0;
            }
            return;
        }
        if mode == 2 {
            // Climbing wall / ladder mode (`rule[48]`, `rule[69]`):
            // Stick up/down ALWAYS moves along the climbing surface's true 3D
            // tangent up vector (`Z - n*(Z·n)`), and stick left/right ALWAYS moves
            // strictly along the climbing surface's horizontal tangent (`(-n) × up`),
            // NEVER camera-relative perpendicular off the wall.
            let [mut sx, mut sy] = self.input.stick;
            let narrow_ladder = self.actors[main]
                .mind
                .as_ref()
                .and_then(|m| m.vars.get(111))
                .is_some_and(|v| v.truthy());
            let top_vault_allowed = self.actors[main]
                .mind
                .as_ref()
                .and_then(|m| m.vars.get(112))
                .is_some_and(|v| v.truthy());
            let climb_normal = self.actors[main]
                .motion
                .report
                .wall
                .filter(|w| w.flags & surface::CLIMBABLE_WALL != 0 && w.normal.z.abs() < 0.92)
                .map(|w| w.normal.normalize_or_zero())
                .filter(|&n| n.length_squared() > 0.5)
                .or_else(|| {
                    // If `report.wall` transiently drops while crossing a convex
                    // crease between angled climbable triangles, probe along the
                    // tracked climb normal (or current facing) into the surface.
                    let pos = self.actors[main].position();
                    let up = self.actors[main].transform.z_axis.truncate().normalize_or(Vec3::Z);
                    let into = self.climb_wall_normal.map_or_else(|| self.actors[main].sighting(), |n| -n);
                    self.collision
                        .ray_where(pos + up, pos + up + into * 2.5, true, |f| {
                            f & surface::CLIMBABLE_WALL != 0 && f & surface::NO_COLLISION == 0
                        })
                        .filter(|h| h.normal.z.abs() < 0.92 && h.normal.dot(into) < -0.25)
                        .map(|h| h.normal.normalize_or_zero())
                        .filter(|&n| n.length_squared() > 0.5)
                });
            if let Some(n) = climb_normal {
                self.climb_wall_normal = Some(n);
            }
            let eff_normal = climb_normal
                .or(self.climb_wall_normal)
                .or_else(|| {
                    let f = self.actors[main].sighting().normalize_or_zero();
                    (f.length_squared() > 0.5).then_some(-f)
                });
            let (up, right, n_for_probes) = if let Some(n) = eff_normal {
                // Full 3D wall tangent basis: both `up` and `right` are strictly
                // orthogonal to `n` so climbing up, down, left, right, or diagonally
                // on vertical, slanted (`Sea_10`/`Mount_50`/`wood_19`), or overhanging
                // (`Tower_10`/`Knaar_30`) surfaces never peels Rayman off the wall.
                let up = (Vec3::Z - n * Vec3::Z.dot(n)).normalize_or(Vec3::Z);
                let right = (-n).cross(up).normalize_or(Vec3::X);
                (up, right, Some(n))
            } else {
                let up = self.actors[main].transform.z_axis.truncate().normalize_or(Vec3::Z);
                let facing = self.actors[main].sighting();
                let right = facing.cross(up).normalize_or(Vec3::new(facing.y, -facing.x, 0.0).normalize_or(Vec3::X));
                (up, right, None)
            };
            // On any solid wall (including edge-on corridor cameras like `Knaar_30`),
            // the camera sits on the playable front side (`(cam - ray)·n > 0`), so
            // `right = (-n) × up` mathematically moves screen-right in perspective.
            // Only flip horizontal direction when the camera is physically behind a
            // thin transparent/double-sided climbable fence/net looking at Rayman's
            // face (`view_dir · (-n_horiz) < -0.35`).
            if let (Some(n), Some((cam_pos, cam_fwd))) = (n_for_probes, self.active_view_camera()) {
                let ray_pos = self.actors[main].position();
                let to_ray = Vec3::new(ray_pos.x - cam_pos.x, ray_pos.y - cam_pos.y, 0.0);
                let view_dir = if to_ray.length_squared() > 0.25 {
                    to_ray.normalize()
                } else {
                    Vec3::new(cam_fwd.x, cam_fwd.y, 0.0).normalize_or(Vec3::Y)
                };
                let into_horiz = Vec3::new(-n.x, -n.y, 0.0).normalize_or_zero();
                if into_horiz != Vec3::ZERO && view_dir.dot(into_horiz) < -0.35 {
                    sx = -sx;
                }
            }
            if narrow_ladder && sy.abs() > 0.25 {
                // On narrow vertical ladders (`Boolean_111 == 1`), `rule[69]`
                // zeroes `Vector_22.x` AFTER normalizing `PadGlobalVector`,
                // causing diagonal stick inputs (e.g. W+D or an off-axis
                // thumbstick) to drop `|Vector_22.z|` below the `3.0` deadzone
                // and stall Rayman dead. Project onto vertical here instead.
                sx = 0.0;
            } else if !narrow_ladder && sx.abs() > 0.20 && sy.abs() > 0.20 && self.collision.triangle_count() > 0 {
                // Same boundary diagonal-stall fix for wide climbing walls (`rule[48]`):
                // `macro@fix:0x111604` zeroes the blocked component AFTER normalizing
                // `Vector_22` to `4.2`, dropping 45° inputs to `4.2/sqrt(2) = 2.97 < 3.0`
                // and freezing Rayman dead at edges instead of sliding smoothly along them.
                if let Some(n) = n_for_probes {
                    let pos = self.actors[main].position();
                    let has_climb = |off: Vec3| {
                        let from = pos + off + n * 2.0;
                        let to = from - n * 5.0;
                        self.collision
                            .ray_where(from, to, true, |f| f & surface::CLIMBABLE_WALL != 0 && f & surface::NO_COLLISION == 0)
                            .is_some()
                    };
                    if sx > 0.0 && !has_climb(right * 1.0 + up * 1.0) {
                        sx = 0.0;
                    } else if sx < 0.0 && !has_climb(-right * 1.0 + up * 1.0) {
                        sx = 0.0;
                    } else if sy > 0.0 && !top_vault_allowed && !has_climb(up * 2.5) {
                        sy = 0.0;
                    } else if sy < 0.0 && !has_climb(-up * 0.5) {
                        sy = 0.0;
                    }
                }
            }
            let mag = (sx * sx + sy * sy).sqrt().min(1.0);
            if mag > 0.20 {
                // Both `rule[48]` and `rule[69]` discard `GetVectorNorm(Vector_22) < 3.0`
                // (out of max `4.2`), which creates a 72% deadzone on analog sticks.
                // Remap intentional stick deflections `[0.20..1.0]` smoothly into `[76..100]`
                // so climbing responds smoothly without stuttering or stalling.
                let eff_force = 76.0 + ((mag - 0.20) / 0.80) * 24.0;
                self.pad.force = eff_force;
                self.pad.true_force = eff_force;
            }
            self.pad.horizontal = sx * 100.0;
            self.pad.vertical = sy * 100.0;
            self.pad.global = (right * sx + up * sy) * 100.0;
            return;
        }
        let direction = Vec3::new(self.pad.global.x, self.pad.global.y, 0.0);
        if mode == 0 || !flag(6) || self.pad.force <= f(1) || direction.length() < 1e-3 {
            return;
        }
        let raw_smooth = f(4).clamp(0.0, 1.0);
        // Rayman's walk/run rules pass `smoothing = 0.8..0.9`, producing a wide
        // turning radius ("Wendekreis") because full forward run speed plays
        // while turning at only 10%/tick. Tighten ground walk/run turning while
        // preserving exact explicit smoothing (<= 0.55) and sluggish slide/swim (> 0.92).
        let tightened = raw_smooth > 0.55 && raw_smooth <= 0.92;
        let eff_smooth = if tightened { (raw_smooth * 0.58).min(0.52) } else { raw_smooth };
        let dt_ticks = (self.clock.delta_ms as f32 / (1000.0 / 60.0)).max(0.0);
        let left = eff_smooth.powf(dt_ticks);
        let m = &mut self.actors[main].transform;
        let to_target = turn_to(m, direction);
        let mut step = (to_target * (1.0 - left)).abs();
        if tightened {
            // Floor angular rate so pivots finish crisply instead of trailing asymptotically.
            let min_turn = 18.0 * (self.clock.delta_ms as f32 / 1000.0).max(1.0 / 60.0);
            step = step.max(min_turn).min(to_target.abs());
        }
        *m = turn_toward(*m, direction, step);
        // On sharp ground reversals/turns (> ~20 deg), attenuate forward animated
        // horizontal step by `cos(remaining_angle)` so Rayman pivots in place
        // instead of carving a wide U-turn arc.
        if tightened && self.actors[main].motion.report.ground.is_some() {
            let rem = turn_to(&self.actors[main].transform, direction).abs();
            if rem > 0.35 {
                let scale = rem.cos().clamp(0.0, 1.0);
                if let Some(anim) = &mut self.actors[main].motion.animated {
                    anim.x *= scale;
                    anim.y *= scale;
                }
            }
        }
        self.pad.rotation = self.pad_rotation();
    }

    pub(crate) fn physics_procedure(&mut self, name: &str, args: &[Value], me: ActorId) -> bool {
        if name == "ReadAnalogJoystick" {
            self.read_analog_joystick(args);
            return true;
        }
        if name == "FixePositionZDM" {
            let target = self.arg_actor(args, 0);
            let idx = usize::try_from(args.get(1).map_or(0, |v| v.int()) - 1).ok();
            let pos = args.get(2).map_or(Vec3::ZERO, |v| v.vector());
            if let (Some(a), Some(i)) = (target, idx) {
                if let Some(s) = self.actors[a].body.as_mut().and_then(|b| b.spheres.get_mut(i)) {
                    s.centre = pos;
                }
            }
            return true;
        }
        if name == "SetZDMSizeSphere" {
            let idx = usize::try_from(args.first().map_or(0, |v| v.int()) - 1).ok();
            let radius = args.get(1).map_or(0.0, |v| v.float());
            if let Some(i) = idx {
                if let Some(s) = self.actors[me].body.as_mut().and_then(|b| b.spheres.get_mut(i)) {
                    s.radius = radius;
                }
            }
            return true;
        }
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        let f = |i: usize| args.get(i).map_or(0.0, |v| v.float());
        let super_jump = self.cheats.super_jump && self.can_use_movement_cheats(me);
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
        if let Some((impose, own, mut axes)) = request {
            if super_jump {
                if let Some(z) = &mut axes[2] {
                    if *z >= 6.0 && *z <= 32.0 {
                        *z *= 1.65;
                    }
                }
            }
            if impose { &mut motion.imposed } else { &mut motion.proposed }.ask(axes, own);
            // If an actor was pinned by `FixePositionPerso` or
            // `FixePositionPersoWithInterpol` earlier on the same tick (e.g.
            // Rayman releasing a carried plum in `rule[32]` before `ImposeAbsoluteSpeed`,
            // or `Mic_mSnowSurf.rule[6]` centering onto the snow trough floor with
            // `FixePositionPersoWithInterpol` right before `ProposeSpeedY(-32)`),
            // a non-zero speed request releases the pin so dynamics advance.
            if axes.iter().any(|a| a.is_some_and(|v| v.abs() > 1e-4)) {
                actor.position_fixed = false;
            }
            return true;
        }
        match name {
            "SetMechanicGravity" => motion.overrides.set_flag(mech::GRAVITY, arg(0).truthy()),
            "SetMechanicCollide" => motion.overrides.set_flag(mech::COLLISION, arg(0).truthy()),
            "SetMechanicOnGround" => motion.overrides.set_flag(mech::ON_GROUND, arg(0).truthy()),
            "SetMechanicClimb" => motion.overrides.set_flag(mech::CLIMBING, arg(0).truthy()),
            "SetMechanicSpider" => motion.overrides.set_flag(mech::SPIDER, arg(0).truthy()),
            "SetMechanicSwim" => motion.overrides.set_flag(mech::SWIM, arg(0).truthy()),
            "SetMechanicNeverFall" => motion.overrides.set_flag(mech::NEVER_FALL, arg(0).truthy()),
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
            "ResetDynamicsWithCard" => motion.overrides = MechanicsOverride::default(),
            "MecSetScale" => actor.scale = Vec3::new(f(0), f(1), f(2)),
            "SetMechanicSlide" => motion.overrides.slide = Some(f(0)),
            "SetMechanicSlopeLimit" => motion.overrides.slope_limit = Some(f(0)),
            "MecSetSlideFactorX" => motion.overrides.slide_factor[0] = Some(f(0)),
            "MecSetSlideFactorY" => motion.overrides.slide_factor[1] = Some(f(0)),
            "MecSetSlideFactorZ" => motion.overrides.slide_factor[2] = Some(f(0)),
            "MecSetSlideFactorXYZ" => motion.overrides.slide_factor = [Some(f(0)), Some(f(1)), Some(f(2))],
            "MecSetHangingOff" | "MecSetHangingLimit" | "MecSetClimbSpeedLimit" | "MecSetBaseCoeff" | "MecSetWalkCoeff" | "SetMechanicRebound" | "SetGoThroughMechanicsHandling" | "StopMoveLimitXYZ" => {}
            "ClearCollisionReport" => motion.report = CollisionReport::default(),
            "ResetLastCollisionActor" => {
                actor.last_collision_actor = None;
                actor.last_collision_point = None;
            }
            _ => return false,
        }
        true
    }
}
