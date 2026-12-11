//! Shadows of characters.
//!
//! The levels' own lighting is baked, so only what moves needs a shadow:
//! characters are drawn into a depth map as seen from the sun, and the level
//! shader darkens what lies behind them (`level.wgsl`, `shadow_light`). This
//! file fits the map to the characters near the camera.
//!
//! The map is an orthographic box along the sun's direction around the
//! characters. It is sized in coarse steps and moved in whole texels, so a
//! shadow edge doesn't crawl as characters move and animate.

use glam::Vec3;

use glam::camera::rh::{proj::directx, view};

/// Width and height of the shadow map, in texels.
pub const MAP_SIZE: u32 = 2048;
/// The box grows in steps of this many units.
const STEP: f32 = 8.0;
/// Room around the characters, in units.
const MARGIN: f32 = 2.0;
/// How far behind the characters (along the light) shadows are still cast.
const REACH: f32 = 400.0;
/// In front of the nearest character there is nothing to catch.
const LEAD: f32 = 4.0;
/// A receiver this much (units) closer to the light than the stored depth
/// still counts as lit, so surfaces don't shadow themselves.
const BIAS: f32 = 0.08;
/// The sun never gets lower than this (the vertical part of its direction),
/// so shadows don't stretch out beyond use.
const LOWEST_SUN: f32 = 0.3;

/// The light that casts the shadows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    /// The direction the light travels in (unit).
    pub travel: Vec3,
    /// How much of the light a shadow takes away, 0..1.
    pub strength: f32,
}

impl Sun {
    /// A sun that shines along `travel`, kept high enough and normalised.
    pub fn new(travel: Vec3, strength: f32) -> Sun {
        let mut t = travel.normalize_or(-Vec3::Z);
        if -t.z < LOWEST_SUN {
            // too flat: raise it, keeping its heading
            let flat = Vec3::new(t.x, t.y, 0.0).normalize_or(Vec3::X);
            t = (flat * (1.0 - LOWEST_SUN * LOWEST_SUN).sqrt() - Vec3::Z * LOWEST_SUN).normalize();
        }
        Sun { travel: t, strength: strength.clamp(0.0, 1.0) }
    }
}

/// What the shader reads: the sun's view of the world and the shadow's look.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ShadowUniform {
    pub view_proj: [[f32; 4]; 4],
    /// x: how much light a shadow takes away (0: no shadows),
    /// y: one texel in texture coordinates, z: depth bias
    pub params: [f32; 4],
    /// xyz: sun travel direction (unit), w: orthographic depth span (`far - near`) in world units.
    pub sun: [f32; 4],
}

impl ShadowUniform {
    pub const OFF: ShadowUniform = ShadowUniform { view_proj: [[0.0; 4]; 4], params: [0.0; 4], sun: [0.0, 0.0, -1.0, 1.0] };
}

/// A fitted shadow map: what the shaders read.
#[derive(Debug, Clone, Copy)]
pub struct ShadowFit {
    pub uniform: ShadowUniform,
}

/// Fits a shadow map around `casters` (points of the characters) for `sun`.
/// `None` when there are no casters.
pub fn fit(casters: &[Vec3], sun: Sun) -> Option<ShadowFit> {
    if casters.is_empty() || sun.strength <= 0.0 {
        return None;
    }
    // the view's origin stays where it is (the world's), so the texel grid
    // is fixed in the world and shadow edges hold still as characters move
    let up = if sun.travel.z.abs() > 0.95 { Vec3::X } else { Vec3::Z };
    let view = view::look_to_mat4(Vec3::ZERO, sun.travel, up);
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for &p in casters {
        let v = view.transform_point3(p);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    // a square box, grown in steps
    let extent = (hi.x - lo.x).max(hi.y - lo.y) + 2.0 * MARGIN;
    let size = (extent / STEP).ceil().max(1.0) * STEP;
    let texel = size / MAP_SIZE as f32;
    // in whole texels, so the map doesn't crawl
    let snap = |v: f32| (v / texel).round() * texel;
    let (cx, cy) = (snap((lo.x + hi.x) * 0.5), snap((lo.y + hi.y) * 0.5));
    // the view looks down -z: the nearest caster has the largest z
    let near = -hi.z - LEAD;
    let far = -lo.z + REACH;
    let proj = directx::orthographic(cx - size * 0.5, cx + size * 0.5, cy - size * 0.5, cy + size * 0.5, near, far);
    let view_proj = proj * view;
    let span = (far - near).max(1.0);
    let uniform = ShadowUniform {
        view_proj: view_proj.to_cols_array_2d(),
        params: [sun.strength, 1.0 / MAP_SIZE as f32, BIAS / span, 0.0],
        sun: [sun.travel.x, sun.travel.y, sun.travel.z, span],
    };
    Some(ShadowFit { uniform })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    fn sun() -> Sun {
        Sun::new(Vec3::new(0.3, 0.2, -0.93), 0.5)
    }

    fn matrix(f: &ShadowFit) -> Mat4 {
        Mat4::from_cols_array_2d(&f.uniform.view_proj)
    }

    fn ndc(m: &Mat4, p: Vec3) -> Vec3 {
        let v = *m * p.extend(1.0);
        v.truncate() / v.w
    }

    #[test]
    fn the_casters_fit_in_the_map() {
        let points = [Vec3::new(10.0, 5.0, 0.0), Vec3::new(12.0, 6.0, 2.0), Vec3::new(11.0, 8.0, 1.0)];
        let fit = fit(&points, sun()).unwrap();
        for p in points {
            let n = ndc(&matrix(&fit), p);
            assert!(n.x.abs() <= 1.0 && n.y.abs() <= 1.0 && n.z > 0.0 && n.z < 1.0, "{p}: {n}");
        }
    }

    #[test]
    fn what_lies_behind_a_caster_is_deeper() {
        let caster = Vec3::new(10.0, 5.0, 2.0);
        let fit = fit(&[caster, caster + Vec3::X], sun()).unwrap();
        let on_the_ground_in_its_shadow = caster + sun().travel * 3.0;
        assert!(ndc(&matrix(&fit), on_the_ground_in_its_shadow).z > ndc(&matrix(&fit), caster).z);
        // and what lies in front of it, towards the sun, is shallower
        assert!(ndc(&matrix(&fit), caster - sun().travel * 3.0).z < ndc(&matrix(&fit), caster).z);
    }

    #[test]
    fn the_map_does_not_crawl_while_a_character_moves() {
        let ground = Vec3::new(30.0, 30.0, 0.0);
        let at = |x: f32| {
            let f = fit(&[Vec3::new(x, 5.0, 0.0), Vec3::new(x + 1.0, 6.0, 2.0)], sun()).unwrap();
            ndc(&matrix(&f), ground)
        };
        // the box follows the character in whole texels: a fixed point of the
        // world always lands on the same fraction of a texel
        let texel_fraction = |n: Vec3| ((n.x * MAP_SIZE as f32 * 0.5).rem_euclid(1.0), (n.y * MAP_SIZE as f32 * 0.5).rem_euclid(1.0));
        let first = texel_fraction(at(10.0));
        for x in [10.03, 10.1, 10.9, 11.4] {
            let f = texel_fraction(at(x));
            let near = |a: f32, b: f32| (a - b).abs() < 0.02 || (a - b).abs() > 0.98;
            assert!(near(f.0, first.0) && near(f.1, first.1), "x {x}: {f:?} vs {first:?}");
        }
    }

    #[test]
    fn no_casters_or_no_strength_means_no_shadow() {
        assert!(fit(&[], sun()).is_none());
        assert!(fit(&[Vec3::ZERO], Sun::new(Vec3::NEG_Z, 0.0)).is_none());
    }

    #[test]
    fn a_low_sun_is_raised_and_a_vertical_one_works() {
        let low = Sun::new(Vec3::new(1.0, 0.0, -0.05), 0.4);
        assert!((-low.travel.z - LOWEST_SUN).abs() < 1e-5 && (low.travel.length() - 1.0).abs() < 1e-5);
        assert!(low.travel.x > 0.9);
        // straight down: the box has to pick another "up" and still fit
        let down = fit(&[Vec3::new(1.0, 2.0, 3.0), Vec3::new(2.0, 2.0, 3.0)], Sun::new(Vec3::NEG_Z, 0.5));
        assert!(down.is_some());
    }

    #[test]
    fn the_uniform_matches_the_shader() {
        assert_eq!(std::mem::size_of::<ShadowUniform>(), 96);
    }
}
