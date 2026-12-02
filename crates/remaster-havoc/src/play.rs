//! Playing Rayman in the viewer: the keys and mouse become the game's
//! input actions and stick, and a modern orbit camera follows him.
//!
//! The camera turns with raw mouse motion (the cursor is captured while
//! playing), keeps walls out of the way by moving in front of them, and
//! drifts back behind Rayman when the mouse has been still for a moment and
//! he is moving.

use std::collections::HashSet;

use glam::Vec3;
use r3_sim::collide::CollisionWorld;
use r3_sim::Input;

use crate::render::FlyCamera;

/// Radians per count of raw mouse motion.
const MOUSE_SENSITIVITY: f32 = 0.0022;
/// How long the mouse rests before the camera drifts behind Rayman.
const RECENTER_AFTER: f32 = 1.2;
/// How quickly it drifts back (share of the way per second).
const RECENTER_RATE: f32 = 1.6;
/// What the camera looks at, above Rayman's feet.
const LOOK_HEIGHT: f32 = 1.6;
const DISTANCE: (f32, f32, f32) = (2.5, 5.5, 14.0);
/// Kept between the camera and a wall it would be behind.
const WALL_MARGIN: f32 = 0.35;

/// What the player holds this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Keys {
    /// Right and forward, -1 to 1.
    pub move_axis: [f32; 2],
    pub jump: bool,
    pub shoot: bool,
    pub strafe: bool,
    pub crouch: bool,
}

pub struct Play {
    /// Radians around Z (0 looks along +X) and up from the horizon (negative looks down).
    yaw: f32,
    pitch: f32,
    distance: f32,
    idle: f32,
    target: Option<Vec3>,
}

impl Play {
    /// Starts behind a character facing `facing`.
    pub fn new(facing: Vec3) -> Play {
        Play { yaw: facing.y.atan2(facing.x), pitch: -0.25, distance: DISTANCE.1, idle: 0.0, target: None }
    }

    /// Raw mouse motion in counts.
    pub fn mouse(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * MOUSE_SENSITIVITY;
        self.pitch = (self.pitch - dy * MOUSE_SENSITIVITY).clamp(-1.2, 0.9);
        if dx != 0.0 || dy != 0.0 {
            self.idle = 0.0;
        }
    }

    /// The mouse wheel moves the camera in and out.
    pub fn zoom(&mut self, wheel: f32) {
        self.distance = (self.distance * (1.0 - wheel * 0.002)).clamp(DISTANCE.0, DISTANCE.2);
    }

    /// The game's input for these keys, the stick turned by the camera.
    pub fn input(&self, keys: Keys) -> Input {
        let [x, y] = keys.move_axis;
        let length = (x * x + y * y).sqrt();
        let stick = if length > 1.0 { [x / length, y / length] } else { [x, y] };
        let forward = Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.0);
        let right = forward.cross(Vec3::Z);
        let mut held = HashSet::new();
        for (on, name) in [(keys.jump, "Action_Sauter"), (keys.shoot, "Action_Tirer"), (keys.strafe, "Action_Strafe"), (keys.crouch, "Action_Baisser")] {
            if on {
                held.insert(name.to_owned());
            }
        }
        Input { stick, world_stick: right * stick[0] + forward * stick[1], held }
    }

    /// Follows the character at `position` (feet) facing `facing`; returns
    /// where the camera is this frame.
    pub fn update(&mut self, dt: f32, position: Vec3, facing: Vec3, moving: bool, collision: &CollisionWorld) -> FlyCamera {
        self.idle += dt;
        if self.idle > RECENTER_AFTER && moving {
            let behind = facing.y.atan2(facing.x);
            let mut d = behind - self.yaw;
            d = (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            self.yaw += d * (1.0 - (-RECENTER_RATE * dt).exp());
        }
        let want = position + Vec3::Z * LOOK_HEIGHT;
        // follow smoothly, but never fall far behind
        let target = match self.target {
            Some(t) if t.distance(want) < 8.0 => t.lerp(want, 1.0 - (-12.0 * dt).exp()),
            _ => want,
        };
        self.target = Some(target);
        let look = Vec3::new(self.pitch.cos() * self.yaw.cos(), self.pitch.cos() * self.yaw.sin(), self.pitch.sin());
        let mut eye = target - look * self.distance;
        if let Some(hit) = collision.ray(target, eye, false) {
            eye = target - look * (hit.distance - WALL_MARGIN).max(0.3);
        }
        FlyCamera::new(eye, self.yaw, self.pitch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_on_the_stick_goes_where_the_camera_looks() {
        let play = Play::new(Vec3::Y);
        let input = play.input(Keys { move_axis: [0.0, 1.0], jump: true, ..Default::default() });
        assert!((input.world_stick - Vec3::Y).length() < 1e-5);
        assert!(input.held.contains("Action_Sauter"));
        let input = play.input(Keys { move_axis: [1.0, 1.0], ..Default::default() });
        assert!((input.world_stick.length() - 1.0).abs() < 1e-5);
        // right of +Y is +X
        assert!(input.world_stick.x > 0.0);
    }

    #[test]
    fn the_camera_stays_in_front_of_walls() {
        let mut play = Play::new(Vec3::X);
        let world = CollisionWorld::default();
        let cam = play.update(0.016, Vec3::ZERO, Vec3::X, false, &world);
        // behind (−X) and above the character, looking at it
        assert!(cam.position.x < -4.0 && cam.position.z > LOOK_HEIGHT);
    }
}
