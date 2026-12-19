//! A free camera for looking around a level (the debug camera).

use glam::camera::rh::{proj::directx, view};
use glam::{Mat4, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct FlyCamera {
    pub position: Vec3,
    /// Radians around Z; 0 looks along +X.
    pub yaw: f32,
    /// Radians up from the horizon.
    pub pitch: f32,
    pub fov_y: f32,
    /// Units per second.
    pub speed: f32,
    /// Screen-up reference axis (defaults to world `+Z`, overridden by scripted
    /// cameras that author an explicit banking vector such as top-down waterfalls).
    pub up: Vec3,
}

impl FlyCamera {
    pub fn new(position: Vec3, yaw: f32, pitch: f32) -> Self {
        Self { position, yaw, pitch, fov_y: 65f32.to_radians(), speed: 12.0, up: Vec3::Z }
    }

    /// Placed at `eye`, looking at `target`.
    pub fn looking_at(eye: Vec3, target: Vec3) -> Self {
        Self::looking_at_with_up(eye, target, Vec3::Z)
    }

    /// Placed at `eye`, looking at `target` with explicit screen-up reference `up`.
    pub fn looking_at_with_up(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let d = (target - eye).normalize_or(Vec3::X);
        let mut cam = Self::new(eye, d.y.atan2(d.x), d.z.clamp(-1.0, 1.0).asin());
        let up_n = up.normalize_or(Vec3::Z);
        if d.cross(up_n).length_squared() > 1e-6 {
            cam.up = up_n;
        }
        cam
    }

    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * cy, cp * sy, sp)
    }

    pub fn right(&self) -> Vec3 {
        let f = self.forward();
        let r = f.cross(self.up);
        if r.length_squared() > 1e-6 { r.normalize() } else { f.cross(Vec3::Z).normalize_or(Vec3::Y) }
    }

    /// Turns by mouse movement in pixels.
    pub fn look(&mut self, dx: f32, dy: f32) {
        const SENSITIVITY: f32 = 0.0035;
        self.yaw -= dx * SENSITIVITY;
        self.pitch = (self.pitch - dy * SENSITIVITY).clamp(-1.55, 1.55);
    }

    /// Moves by `input` (x right, y forward, z up), scaled by speed and time.
    /// Analog magnitudes `< 1.0` glide smoothly without snapping to full speed.
    pub fn fly(&mut self, input: Vec3, dt: f32, fast: bool) {
        let mag = input.length().min(1.0);
        if mag <= 1e-5 {
            return;
        }
        let speed = self.speed * mag * if fast { 4.0 } else { 1.0 };
        let delta = self.right() * input.x + self.forward() * input.y + Vec3::Z * input.z;
        self.position += delta.normalize_or_zero() * speed * dt;
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let f = self.forward();
        let up = if f.cross(self.up).length_squared() > 1e-6 { self.up } else { Vec3::Z };
        let view = view::look_to_mat4(self.position, f, up);
        // WebGPU takes the DirectX conventions: depth 0 to 1, Y up
        let proj = directx::perspective_infinite_reverse(self.fov_y, aspect, 0.1);
        proj * view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_at_points_the_camera() {
        let c = FlyCamera::looking_at(Vec3::new(0.0, 0.0, 10.0), Vec3::new(10.0, 10.0, 10.0));
        assert!((c.forward() - Vec3::new(1.0, 1.0, 0.0).normalize()).length() < 1e-5);
        // in front of the camera ends up in front, depth between 0 and 1
        let p = c.view_proj(1.0) * glam::Vec4::new(20.0, 20.0, 10.0, 1.0);
        let z = p.z / p.w;
        assert!(p.w > 0.0 && z > 0.0 && z < 1.0, "{p:?}");
    }

    #[test]
    fn looking_at_with_up_honors_explicit_downward_banking() {
        // Matches `wood_11` `Mic_mGlobWaterfall`'s downward camera: looking down
        // `-Z - 0.1*Y` with explicit banking `+Y` must map `+X` to screen right
        // (not inverted `-X` as hardcoded `Vec3::Z` up did).
        let eye = Vec3::new(0.0, 0.0, 20.0);
        let look = Vec3::new(0.0, -0.1, -1.0).normalize();
        let bank = Vec3::Y;
        let c = FlyCamera::looking_at_with_up(eye, eye + look * 5.0, bank);
        assert!(c.right().dot(Vec3::X) > 0.99, "expected +X right, got {:?}", c.right());
        let vp = c.view_proj(1.0);
        let pt_right = vp * glam::Vec4::new(2.0, -0.5, 15.0, 1.0);
        assert!(pt_right.x / pt_right.w > 0.0, "world +X must project to screen right (+NDC X), got {pt_right:?}");
    }
}
