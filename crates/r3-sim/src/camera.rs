//! The game's camera controller (`StdCamer` and its `Cam_*` calls).
//!
//! `StdCamer` runs two parameter layers: a persistent base (`layer == 0`,
//! saved and restored around each tick by `Cam_SaveConstants` and
//! `Cam_RestoreConstants`) and a working frame layer (`layer == 1`, modified
//! by the active rule and committed by `Cam_UpdatePosition`).
//!
//! `Cam_UpdatePosition` moves the `StdCamer` actor smoothly towards the
//! requested position and target (snapping when the `NoLinearParsing` /
//! `NoTargetParsing` flags are set) and keeps it clear of level collision
//! unless `NoObstacle` is set. During normal play the viewer's modern mouse
//! orbit camera can drive the viewport and sync back into `StdCamer` via
//! [`World::sync_camera`]; during cutscenes (`cinemascope` or scripted forced
//! shots) the viewer can follow `World::camera_view()`.

use glam::{Mat3, Mat4, Vec3};

use crate::value::Value;
use crate::world::{ActorId, World};

/// One layer of camera constants (0 = persistent base, 1 = working frame).
#[derive(Debug, Clone, PartialEq)]
pub struct CameraParams {
    pub shift_target: Vec3,
    pub shift_pos: Vec3,
    pub dist_min: f32,
    pub dist_max: f32,
    pub bound_dist_min: f32,
    pub bound_dist_max: f32,
    pub angle_alpha: f32,
    pub angle_theta: f32,
    pub linear_speed: f32,
    pub linear_inc: f32,
    pub linear_dec: f32,
    pub angular_speed: f32,
    pub angular_inc: f32,
    pub angular_dec: f32,
    pub target_speed: f32,
    pub target_inc: f32,
    pub target_dec: f32,
    pub focal: f32,
    pub target_actor: Option<ActorId>,
    pub forced_target: Option<Vec3>,
    pub forced_position: Option<Vec3>,
    pub ref_axis: Option<(Vec3, Vec3)>,
    pub flags: u32,
}

impl Default for CameraParams {
    fn default() -> CameraParams {
        CameraParams {
            shift_target: Vec3::new(0.0, 0.0, 1.5),
            shift_pos: Vec3::ZERO,
            dist_min: 4.5,
            dist_max: 7.5,
            bound_dist_min: 2.0,
            bound_dist_max: 16.0,
            angle_alpha: 0.0,
            angle_theta: 0.25,
            linear_speed: 20.0,
            linear_inc: 10.0,
            linear_dec: 10.0,
            angular_speed: 10.0,
            angular_inc: 10.0,
            angular_dec: 10.0,
            target_speed: 20.0,
            target_inc: 10.0,
            target_dec: 10.0,
            focal: 1.0,
            target_actor: None,
            forced_target: None,
            forced_position: None,
            ref_axis: None,
            flags: 0,
        }
    }
}

pub mod cam_flags {
    pub const NO_DYNAMIC_TARGET: u32 = 1 << 0;
    pub const NO_AVERAGE_MOVE_TGT: u32 = 1 << 1;
    pub const NO_PARSE_CUT_ANGLE: u32 = 1 << 2;
    pub const NO_VISIBILITY: u32 = 1 << 3;
    pub const NO_DYN_CHANGE_THETA: u32 = 1 << 4;
    pub const NO_DYN_SPEED: u32 = 1 << 5;
    pub const NO_LINEAR_PARSING: u32 = 1 << 6;
    pub const NO_LINEAR_INERTIA: u32 = 1 << 7;
    pub const NO_ANGULAR_PARSING: u32 = 1 << 8;
    pub const NO_ANGULAR_INERTIA: u32 = 1 << 9;
    pub const NO_TARGET_PARSING: u32 = 1 << 10;
    pub const NO_TARGET_INERTIA: u32 = 1 << 11;
    pub const FIXED_ORIENTATION: u32 = 1 << 12;
    pub const NO_OBSTACLE: u32 = 1 << 13;
}

#[derive(Debug, Clone)]
pub struct CameraState {
    /// Two parameter layers: 0 = persistent base, 1 = working frame.
    pub layers: [CameraParams; 2],
    /// Snapshot stored by `Cam_SaveConstants`, put back by `Cam_RestoreConstants`.
    pub saved: CameraParams,
    /// Current world-space position and look-at target after `Cam_UpdatePosition`.
    pub position: Vec3,
    pub target: Vec3,
    pub mode: i32,
    pub constants_id: i32,
    /// Whether `Cam_ForcePosition` or `Cam_ForceTarget` was active on the last update.
    pub forced_position_active: bool,
    pub forced_target_active: bool,
    /// True once `Cam_UpdatePosition` has run at least once.
    pub updated: bool,
}

impl Default for CameraState {
    fn default() -> CameraState {
        let base = CameraParams::default();
        CameraState {
            layers: [base.clone(), base.clone()],
            saved: base,
            position: Vec3::ZERO,
            target: Vec3::ZERO,
            mode: 0,
            constants_id: 0,
            forced_position_active: false,
            forced_target_active: false,
            updated: false,
        }
    }
}

impl CameraState {
    fn layer_index(v: i32) -> usize {
        if v == 0 { 0 } else { 1 }
    }

    /// Reads layer `idx` (0 or 1).
    pub fn layer(&self, idx: i32) -> &CameraParams {
        &self.layers[Self::layer_index(idx)]
    }

    fn layer_mut(&mut self, idx: i32) -> &mut CameraParams {
        &mut self.layers[Self::layer_index(idx)]
    }

    /// True while a script is forcing the camera position or target during a
    /// cutscene or fixed-camera shot.
    pub fn is_forced(&self) -> bool {
        self.updated && (self.forced_position_active || self.forced_target_active)
    }
}

/// Builds a character-style transform at `pos` looking toward `target` (forward
/// is −Y, up is +Z).
fn look_transform(pos: Vec3, target: Vec3) -> Mat4 {
    let forward = (target - pos).normalize_or(Vec3::Y);
    let y = -forward;
    let x = y.cross(Vec3::Z).normalize_or(Vec3::X);
    let z = x.cross(y).normalize_or(Vec3::Z);
    let mut m = Mat4::from_mat3(Mat3::from_cols(x, y, z));
    m.w_axis = pos.extend(1.0);
    m
}

impl World {
    /// Syncs the viewer's camera into the `StdCamer` actor (for normal orbit
    /// play where the player controls the camera directly, so targeting rays
    /// and lock-on indicators see the real camera position and look direction).
    pub fn sync_camera(&mut self, position: Vec3, forward: Vec3) {
        let forward = forward.normalize_or(Vec3::X);
        self.camera.position = position;
        self.camera.target = position + forward * 5.0;
        if let Some(a) = self.find("StdCamer") {
            let m = look_transform(position, position + forward);
            self.actors[a].transform = m;
            self.actors[a].prev_transform = m;
        }
    }

    /// True when the camera is under cutscene or auto-flight control
    /// (`cinemascope`, an active `StartCine`, `StdCamer` `NO_AI`, or a
    /// non-Rayman main actor such as `intro_10`'s Murfy flight).
    ///
    /// Regular gameplay camera triggers (`ODA_GenCamera` setting
    /// `forced_position` while playing Rayman) intentionally do NOT lock the
    /// free orbit camera into fixed-angle tank controls.
    pub fn is_camera_scripted(&self) -> bool {
        if self.cinemascope || !self.cine.active_names().is_empty() {
            return true;
        }
        if let Some(a) = self.main_actor {
            let actor = &self.actors[a];
            let is_rayman = actor.name.eq_ignore_ascii_case("Rayman")
                || actor.family.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("Rayman"));
            if !is_rayman {
                return true;
            }
        }
        self.find("StdCamer")
            .is_some_and(|a| self.actors[a].custom_bits & crate::world::custom_bits::NO_AI != 0)
    }

    /// The camera position, target and focal multiplier computed by the game's
    /// scripts (`StdCamer`), if `Cam_UpdatePosition` has run or a cutscene
    /// script took direct control of `StdCamer` (`custom_bits::NO_AI`).
    pub fn camera_view(&self) -> Option<(Vec3, Vec3, f32)> {
        if let Some((_, pos, fwd)) = self.cine.active_camera {
            return Some((pos, pos + fwd * 5.0, self.camera.layers[1].focal));
        }
        if let Some(a) = self.find("StdCamer") {
            let cam = &self.actors[a];
            if cam.custom_bits & crate::world::custom_bits::NO_AI != 0 {
                let pos = cam.position();
                let forward = cam.sighting().normalize_or(Vec3::X);
                return Some((pos, pos + forward * 5.0, self.camera.layers[1].focal));
            }
        }
        self.camera.updated.then_some((self.camera.position, self.camera.target, self.camera.layers[1].focal))
    }

    /// Target point computed from the camera's target actor and `shift_target`.
    fn compute_cam_target(&self) -> Vec3 {
        let p = &self.camera.layers[1];
        let who = p.target_actor.or(self.main_actor);
        match who {
            Some(a) => {
                let actor = &self.actors[a];
                actor.position() + actor.rotation() * p.shift_target
            }
            None => self.camera.target,
        }
    }

    /// Ideal camera position behind the target actor using `dist_min`/`dist_max`
    /// and `angle_theta`.
    fn compute_best_pos(&self) -> Vec3 {
        let p = &self.camera.layers[1];
        let target = self.compute_cam_target();
        let dist = ((p.dist_min + p.dist_max) * 0.5).clamp(p.bound_dist_min.max(0.5), p.bound_dist_max.max(1.0));
        let behind = if let Some((axis, _)) = p.ref_axis {
            Vec3::new(axis.x, axis.y, 0.0).normalize_or(Vec3::Y)
        } else if let Some(a) = p.target_actor.or(self.main_actor) {
            let f = self.actors[a].sighting();
            -Vec3::new(f.x, f.y, 0.0).normalize_or(Vec3::Y)
        } else {
            Vec3::Y
        };
        let theta = p.angle_theta.clamp(-1.2, 1.2);
        target + behind * (dist * theta.cos()) + Vec3::Z * (dist * theta.sin().abs().max(0.15)) + p.shift_pos
    }

    fn update_camera_position(&mut self, me: ActorId) {
        let dt = (self.clock.delta_ms as f32 * 0.001).clamp(1.0 / 240.0, 0.1);
        let p = self.camera.layers[1].clone();
        let desired_target = p.forced_target.unwrap_or_else(|| self.compute_cam_target());
        let mut desired_pos = p.forced_position.unwrap_or_else(|| self.compute_best_pos());

        // Keep out of solid walls unless NoObstacle is set.
        if p.flags & cam_flags::NO_OBSTACLE == 0 {
            if let Some(hit) = self.collision.ray(desired_target, desired_pos, false) {
                let dir = (desired_pos - desired_target).normalize_or_zero();
                desired_pos = desired_target + dir * (hit.distance - 0.35).max(0.4);
            }
        }

        if !self.camera.updated {
            self.camera.position = desired_pos;
            self.camera.target = desired_target;
        } else {
            if p.flags & cam_flags::NO_TARGET_PARSING != 0 {
                self.camera.target = desired_target;
            } else {
                let step = (p.target_speed.max(1.0) * dt).min(1.0);
                self.camera.target = self.camera.target.lerp(desired_target, step);
            }
            if p.flags & cam_flags::NO_LINEAR_PARSING != 0 {
                self.camera.position = desired_pos;
            } else {
                let diff = desired_pos - self.camera.position;
                let max_move = p.linear_speed.max(1.0) * dt;
                if diff.length() <= max_move {
                    self.camera.position = desired_pos;
                } else {
                    self.camera.position += diff.normalize() * max_move;
                }
            }
        }
        self.camera.forced_position_active = p.forced_position.is_some();
        self.camera.forced_target_active = p.forced_target.is_some();
        self.camera.updated = true;

        if p.flags & cam_flags::FIXED_ORIENTATION != 0 {
            self.actors[me].set_position(self.camera.position);
        } else {
            let m = look_transform(self.camera.position, self.camera.target);
            self.actors[me].transform = m;
        }
    }

    pub(crate) fn camera_condition(&self, name: &str, args: &[Value]) -> Option<bool> {
        let layer = args.first().map_or(1, |v| v.int());
        Some(match name {
            "Cam_IsFlagForcedPosition" => self.camera.layer(layer).forced_position.is_some(),
            _ => return None,
        })
    }

    pub(crate) fn camera_function(&self, name: &str, args: &[Value]) -> Option<Value> {
        let layer = args.first().map_or(1, |v| v.int());
        Some(match name {
            "Cam_GetShiftTarget" => Value::Vector(self.camera.layer(layer).shift_target),
            "Cam_GetShiftPos" => Value::Vector(self.camera.layer(layer).shift_pos),
            "Cam_GetDistMin" => Value::Float(self.camera.layer(layer).dist_min),
            "Cam_GetDistMax" => Value::Float(self.camera.layer(layer).dist_max),
            "Cam_GetAngleTheta" => Value::Float(self.camera.layer(layer).angle_theta),
            "Cam_GetFocal" => Value::Float(self.camera.layer(layer).focal),
            "Cam_ComputeTargetWithTgtPerso" => Value::Vector(self.compute_cam_target()),
            "Cam_GetCurrentTargetPosition" => Value::Vector(self.camera.target),
            "Cam_GetBestPos" => Value::Vector(self.compute_best_pos()),
            _ => return None,
        })
    }

    pub(crate) fn camera_procedure(&mut self, name: &str, args: &[Value], me: ActorId) -> bool {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        let layer = arg(0).int();
        let enable = arg(1).int();
        let set_flag = |this: &mut World, bit: u32| {
            let p = this.camera.layer_mut(layer);
            if enable != 0 {
                p.flags |= bit;
            } else {
                p.flags &= !bit;
            }
        };
        match name {
            "Cam_UpdatePosition" => self.update_camera_position(me),
            "Cam_ChangeShiftTarget" => {
                let v = arg(2).vector();
                let p = self.camera.layer_mut(layer);
                if enable > 0 {
                    p.shift_target = v;
                } else if enable == 0 {
                    p.shift_target = Vec3::ZERO;
                }
            }
            "Cam_ChangeShiftPos" => {
                let v = arg(2).vector();
                let p = self.camera.layer_mut(layer);
                if enable > 0 {
                    p.shift_pos = v;
                } else if enable == 0 {
                    p.shift_pos = Vec3::ZERO;
                }
            }
            "Cam_ChangeDistMin" => {
                let v = arg(2).float();
                if enable > 0 {
                    self.camera.layer_mut(layer).dist_min = v;
                } else if enable < 0 {
                    let base = self.camera.layers[0].dist_min;
                    self.camera.layer_mut(layer).dist_min = base;
                }
            }
            "Cam_ChangeDistMax" => {
                let v = arg(2).float();
                if enable > 0 {
                    self.camera.layer_mut(layer).dist_max = v;
                } else if enable < 0 {
                    let base = self.camera.layers[0].dist_max;
                    self.camera.layer_mut(layer).dist_max = base;
                }
            }
            "Cam_ChangeBoundDistMin" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).bound_dist_min = arg(2).float();
                }
            }
            "Cam_ChangeBoundDistMax" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).bound_dist_max = arg(2).float();
                }
            }
            "Cam_ChangeAngleAlpha" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).angle_alpha = arg(2).float();
                }
            }
            "Cam_ChangeAngleTheta" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).angle_theta = arg(2).float();
                }
            }
            "Cam_ChangeLinearSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).linear_speed = arg(2).float();
                }
            }
            "Cam_ChangeLinearIncreaseSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).linear_inc = arg(2).float();
                }
            }
            "Cam_ChangeLinearDecreaseSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).linear_dec = arg(2).float();
                }
            }
            "Cam_ChangeAngularSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).angular_speed = arg(2).float();
                }
            }
            "Cam_ChangeAngularIncreaseSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).angular_inc = arg(2).float();
                }
            }
            "Cam_ChangeAngularDecreaseSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).angular_dec = arg(2).float();
                }
            }
            "Cam_ChangeTargetSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).target_speed = arg(2).float();
                }
            }
            "Cam_ChangeTargetIncreaseSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).target_inc = arg(2).float();
                }
            }
            "Cam_ChangeTargetDecreaseSpeed" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).target_dec = arg(2).float();
                }
            }
            "Cam_ChangeFocal" => {
                if enable > 0 {
                    self.camera.layer_mut(layer).focal = arg(2).float().max(0.1);
                }
            }
            "Cam_ChangeTgtPerso" => {
                let who = if enable > 0 { self.arg_actor(args, 2) } else { None };
                self.camera.layer_mut(layer).target_actor = who;
            }
            "Cam_SetFlagNoDynamicTarget" => set_flag(self, cam_flags::NO_DYNAMIC_TARGET),
            "Cam_SetFlagNoAverageMoveTgtPerso" => set_flag(self, cam_flags::NO_AVERAGE_MOVE_TGT),
            "Cam_SetFlagNoParseCutAngle" => set_flag(self, cam_flags::NO_PARSE_CUT_ANGLE),
            "Cam_SetFlagNoVisibility" => set_flag(self, cam_flags::NO_VISIBILITY),
            "Cam_SetFlagNoDynChangeTheta" => set_flag(self, cam_flags::NO_DYN_CHANGE_THETA),
            "Cam_SetFlagNoDynSpeed" => set_flag(self, cam_flags::NO_DYN_SPEED),
            "Cam_SetFlagNoLinearParsing" => set_flag(self, cam_flags::NO_LINEAR_PARSING),
            "Cam_SetFlagNoLinearInertia" => set_flag(self, cam_flags::NO_LINEAR_INERTIA),
            "Cam_SetFlagNoAngularParsing" => set_flag(self, cam_flags::NO_ANGULAR_PARSING),
            "Cam_SetFlagNoAngularInertia" => set_flag(self, cam_flags::NO_ANGULAR_INERTIA),
            "Cam_SetFlagNoTargetParsing" => set_flag(self, cam_flags::NO_TARGET_PARSING),
            "Cam_SetFlagNoTargetInertia" => set_flag(self, cam_flags::NO_TARGET_INERTIA),
            "Cam_SetFlagFixedOrientation" => set_flag(self, cam_flags::FIXED_ORIENTATION),
            "Cam_SetFlagNoObstacle" => set_flag(self, cam_flags::NO_OBSTACLE),
            "Cam_ChangeConstants" => {
                self.camera.constants_id = arg(0).int();
            }
            "Cam_SaveConstants" => {
                self.camera.saved = self.camera.layers[1].clone();
            }
            "Cam_RestoreConstants" => {
                self.camera.layers[1] = self.camera.saved.clone();
                self.camera.layers[1].forced_position = None;
                self.camera.layers[1].forced_target = None;
                self.camera.layers[1].ref_axis = None;
            }
            "Cam_ForceTarget" => {
                let v = (enable > 0).then(|| arg(2).vector());
                self.camera.layer_mut(layer).forced_target = v;
            }
            "Cam_ForcePosition" => {
                let v = (enable > 0).then(|| arg(2).vector());
                self.camera.layer_mut(layer).forced_position = v;
            }
            "Cam_ForceRefAxis" => {
                let v = (enable > 0).then(|| (arg(2).vector(), arg(3).vector()));
                self.camera.layer_mut(layer).ref_axis = v;
            }
            "Cam_ForceBestPos" => {
                let best = self.compute_best_pos();
                self.camera.position = best;
                self.actors[me].set_position(best);
            }
            "Cam_ForceNormalState" => {
                let base = self.camera.layers[0].clone();
                self.camera.layers[1] = base;
            }
            "Cam_SetCameraModeForEngine" => {
                self.camera.mode = arg(0).int();
            }
            _ => return false,
        }
        true
    }
}
