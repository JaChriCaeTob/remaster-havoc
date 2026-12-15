//! The squares of the effects the scripts launch (`r3_sim::effects`: the
//! trails of Rayman's fist), drawn with the characters: each a square of its
//! material, coloured and faded by the effect, facing the camera or lying
//! across the way it was launched.

use std::collections::HashMap;

use glam::Vec3;
use r3_data::level::memory::Ptr;
use r3_sim::effects::{BeamEffect, Sprite, TrailLook};

use super::characters::{PosedDraw, smooth_ellipsoid};
use super::level::Vertex;

/// Adds the squares to `vertices` and `draws`, one draw for each run of the
/// same material. `right` and `up` are the camera's; `eye` is where it is.
/// Squares whose material wasn't loaded are left out.
pub fn squares(sprites: &[Sprite], materials: &HashMap<Ptr, usize>, eye: Vec3, right: Vec3, up: Vec3, vertices: &mut Vec<Vertex>, draws: &mut Vec<PosedDraw>) {
    let mut run: Option<(usize, u32)> = None;
    let close = |run: Option<(usize, u32)>, vertices: &[Vertex], draws: &mut Vec<PosedDraw>| {
        if let Some((material, start)) = run {
            let end = vertices.len() as u32;
            if end > start {
                let mut sum = Vec3::ZERO;
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for v in &vertices[start as usize..end as usize] {
                    let p = Vec3::from(v.position);
                    sum += p;
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                let center = sum / (end - start) as f32;
                draws.push(PosedDraw { material, vertices: start..end, center, lo, hi, force_double_sided: true });
            }
        }
    };
    for s in sprites {
        let Some(&material) = s.material.and_then(|m| materials.get(&m)) else { continue };
        if s.size <= 0.0 || s.color[3] <= 0.0 {
            continue;
        }
        if run.is_none_or(|(m, _)| m != material) {
            close(run, vertices, draws);
            run = Some((material, vertices.len() as u32));
        }
        let (mut a, mut b) = match s.look {
            TrailLook::Facing => (right * s.size, up * s.size),
            TrailLook::Across => (s.axes[0] * s.size, s.axes[1] * s.size),
            TrailLook::Beam => {
                let along = s.axes[0];
                let view = (eye - s.position).normalize_or(up);
                let side = along.cross(view).normalize_or(right);
                (side * s.size, along)
            }
        };
        // turned to the eye, so it is a front face
        if a.cross(b).dot(eye - s.position) < 0.0 {
            if s.look == TrailLook::Beam {
                a = -a;
            } else {
                b = -b;
            }
        }
        let [u0, v0, u1, v1] = s.uv;
        let corner = |p: Vec3, uv: [f32; 2]| Vertex { position: p.into(), color: s.color, uv0: uv, uv1: uv, weights: [1.0; 2], wind: [0.0; 4], normal: [0.0; 3] };
        let top_left = corner(s.position - a + b, [u0, v0]);
        let top_right = corner(s.position + a + b, [u1, v0]);
        let bottom_left = corner(s.position - a - b, [u0, v1]);
        let bottom_right = corner(s.position + a - b, [u1, v1]);
        vertices.extend([top_left, bottom_left, bottom_right, top_left, bottom_right, top_right]);
    }
    close(run, vertices, draws);
}

/// Emits smooth 3D refractive rainbow bubble geometry for every active
/// Hoodsorcerer protection spell (`LaunchAGO(2021)`):
/// 1. A breathing geodesic protective dome wrapping the guarded enemy.
/// 2. A pulsing refractive cast orb between the Hoodsorcerer's hands.
/// 3. A smooth undulating 3D refractive energy conduit tube with flowing
///    peristaltic swells linking the cast orb into the protective dome.
///
/// All geometry uses `shield_material` (which carries `ModernLook::Bubble` with
/// `arcane = true`), routing through `crystal.wgsl`'s screen-space chromatic
/// RGB refraction and thin-film rainbow iridescence pass.
pub fn sorcerer_bubbles(
    beams: &[BeamEffect],
    elapsed: f32,
    shield_material: usize,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    let emit_sphere = |center: Vec3, radius: f32, subdivisions: u32, vertices: &mut Vec<Vertex>, draws: &mut Vec<PosedDraw>| {
        let (sv, sn, sc) = smooth_ellipsoid(center, Vec3::splat(radius), subdivisions);
        let start = vertices.len() as u32;
        for (vi, uv0, uv1) in sc {
            let p = sv[vi as usize];
            let n = sn[vi as usize];
            vertices.push(Vertex {
                position: p.into(),
                color: [1.0; 4],
                uv0,
                uv1,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: n.into(),
            });
        }
        let end = vertices.len() as u32;
        if end > start {
            draws.push(PosedDraw {
                material: shield_material,
                vertices: start..end,
                center,
                lo: center - Vec3::splat(radius),
                hi: center + Vec3::splat(radius),
                force_double_sided: false,
            });
        }
    };

    for b in beams {
        if b.kind != 2021 {
            continue;
        }
        let delta = b.end - b.start;
        let dist = delta.length();
        if dist < 0.05 {
            continue;
        }
        let dir = delta / dist;
        // `MAT_mCagouSorcier` stops `b.end` 4u short of the guarded enemy's center.
        let shield_center = b.end + dir * 3.0;
        let phase = b.handle as f32 * 0.7;
        let dome_r = 1.92 + 0.08 * (elapsed * 4.5 + phase).sin();
        let orb_r = 0.44 + 0.05 * (elapsed * 8.5 + phase * 1.3).sin();

        // 1. Protective rainbow refractive dome around the guarded enemy.
        emit_sphere(shield_center, dome_r, 2, vertices, draws);
        // 2. Refractive cast orb between the Hoodsorcerer's hands.
        emit_sphere(b.start, orb_r, 2, vertices, draws);

        // 3. Smooth undulating 3D refractive conduit tube from hand orb to dome.
        let tube_start = b.start;
        let tube_end = shield_center - dir * (dome_r - 0.14);
        let tube_delta = tube_end - tube_start;
        if tube_delta.dot(dir) > 0.25 {
            let tube_len = tube_delta.length();
            let segs = (tube_len / 0.75).ceil().clamp(8.0, 28.0) as usize;
            const SIDES: usize = 12;
            let up_ref = if dir.z.abs() > 0.92 { Vec3::X } else { Vec3::Z };
            let base_u = up_ref.cross(dir).normalize_or(Vec3::X);
            let base_v = dir.cross(base_u).normalize_or(Vec3::Y);

            let mut pts = Vec::with_capacity(segs + 1);
            let mut radii = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let frac = i as f32 / segs as f32;
                let env = (frac * std::f32::consts::PI).sin();
                let mut p = tube_start.lerp(tube_end, frac);
                if i > 0 && i < segs {
                    let wave1 = (elapsed * 6.5 + frac * 6.5 + phase).sin() * 0.20 * env;
                    let wave2 = (elapsed * 5.0 - frac * 5.0 + phase * 1.5).cos() * 0.15 * env;
                    p += base_u * wave1 + base_v * wave2;
                }
                let swell = ((frac * 15.0 - elapsed * 8.5 + phase).sin().max(0.0)).powi(2);
                let r = (0.16 + 0.08 * frac) + 0.085 * swell * (0.25 + 0.75 * env);
                pts.push(p);
                radii.push(r);
            }

            let mut rings: Vec<[(Vec3, Vec3, [f32; 2]); SIDES]> = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let t = if i == 0 {
                    (pts[1] - pts[0]).normalize_or(dir)
                } else if i == segs {
                    (pts[segs] - pts[segs - 1]).normalize_or(dir)
                } else {
                    (pts[i + 1] - pts[i - 1]).normalize_or(dir)
                };
                let u = (base_u - t * base_u.dot(t)).normalize_or(base_u);
                let v = t.cross(u).normalize_or(base_v);
                let frac = i as f32 / segs as f32;
                let r = radii[i];
                let mut ring = [(Vec3::ZERO, Vec3::Z, [0.0; 2]); SIDES];
                for s in 0..SIDES {
                    let theta = (s as f32 / SIDES as f32) * std::f32::consts::TAU;
                    let (sn, cs) = theta.sin_cos();
                    let radial = (u * cs + v * sn).normalize_or(u);
                    ring[s] = (pts[i] + radial * r, radial, [s as f32 / SIDES as f32, frac]);
                }
                rings.push(ring);
            }

            let start = vertices.len() as u32;
            let push_v = |vertices: &mut Vec<Vertex>, (p, n, uv): (Vec3, Vec3, [f32; 2])| {
                vertices.push(Vertex {
                    position: p.into(),
                    color: [1.0; 4],
                    uv0: uv,
                    uv1: uv,
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: n.into(),
                });
            };
            for i in 0..segs {
                for s in 0..SIDES {
                    let s_next = (s + 1) % SIDES;
                    let a = rings[i][s];
                    let b = rings[i][s_next];
                    let c = rings[i + 1][s_next];
                    let d = rings[i + 1][s];
                    push_v(vertices, a);
                    push_v(vertices, b);
                    push_v(vertices, c);
                    push_v(vertices, a);
                    push_v(vertices, c);
                    push_v(vertices, d);
                }
            }
            let end = vertices.len() as u32;
            if end > start {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for v in &vertices[start as usize..end as usize] {
                    let p = Vec3::from(v.position);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                draws.push(PosedDraw {
                    material: shield_material,
                    vertices: start..end,
                    center: (tube_start + tube_end) * 0.5,
                    lo,
                    hi,
                    force_double_sided: false,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3_data::level::memory::FileId;

    fn sprite(material: Option<Ptr>, look: TrailLook) -> Sprite {
        Sprite { material, look, position: Vec3::new(0.0, 5.0, 0.0), size: 0.5, axes: [Vec3::X, Vec3::Z], color: [1.0, 0.5, 0.25, 0.75], uv: [0.0, 0.0, 1.0, 1.0] }
    }

    #[test]
    fn squares_face_the_eye_and_runs_of_a_material_are_one_draw() {
        let (m1, m2) = (Ptr::new(FileId::Fix, 0x10), Ptr::new(FileId::Fix, 0x20));
        let materials: HashMap<_, _> = [(m1, 3), (m2, 4)].into();
        let sprites = [sprite(Some(m1), TrailLook::Facing), sprite(Some(m1), TrailLook::Across), sprite(None, TrailLook::Facing), sprite(Some(m2), TrailLook::Across)];
        let (mut vertices, mut draws) = (Vec::new(), Vec::new());
        // looking along +Y from the origin: right is +X, up +Z
        squares(&sprites, &materials, Vec3::ZERO, Vec3::X, Vec3::Z, &mut vertices, &mut draws);
        assert_eq!(vertices.len(), 18);
        assert_eq!(draws.iter().map(|d| (d.material, d.vertices.clone())).collect::<Vec<_>>(), [(3, 0..12), (4, 12..18)]);
        for tri in vertices.chunks_exact(3) {
            let p = tri.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>();
            let normal = (p[1] - p[0]).cross(p[2] - p[0]);
            assert!(normal.dot(-p[0]) > 0.0, "counter-clockwise seen from the eye");
            assert!(p.iter().all(|q| (q.x.abs() - 0.5).abs() < 1e-6 && ((q.z.abs()) - 0.5).abs() < 1e-6));
        }
        assert_eq!(vertices[0].color, [1.0, 0.5, 0.25, 0.75]);
    }

    #[test]
    fn sorcerer_bubbles_emit_outward_refractive_dome_orb_and_conduit() {
        let beams = [
            BeamEffect {
                handle: 7,
                kind: 2021,
                start: Vec3::new(0.0, 0.0, 2.0),
                end: Vec3::new(10.0, 0.0, 2.0),
                material: None,
                width: 0.3,
                ttl: 0.1,
            },
            // Non-2021 beams (e.g. LockJaw lightning) must not generate sorcerer domes.
            BeamEffect {
                handle: 8,
                kind: 10020,
                start: Vec3::new(0.0, 5.0, 2.0),
                end: Vec3::new(6.0, 5.0, 2.0),
                material: None,
                width: 0.2,
                ttl: 0.1,
            },
        ];
        let (mut vertices, mut draws) = (Vec::new(), Vec::new());
        sorcerer_bubbles(&beams, 1.25, 42, &mut vertices, &mut draws);
        assert_eq!(draws.len(), 3, "dome + hand orb + conduit tube");
        assert!(draws.iter().all(|d| d.material == 42));
        for d in &draws {
            for tri in vertices[d.vertices.start as usize..d.vertices.end as usize].chunks_exact(3) {
                let p: Vec<Vec3> = tri.iter().map(|v| Vec3::from(v.position)).collect();
                let n_avg: Vec3 = tri.iter().map(|v| Vec3::from(v.normal)).sum();
                for v in tri {
                    let len = Vec3::from(v.normal).length();
                    assert!((len - 1.0).abs() < 1e-4, "smooth outward normal must be unit length");
                }
                let face_n = (p[1] - p[0]).cross(p[2] - p[0]);
                assert!(face_n.dot(n_avg) > 0.0, "triangles must be CCW outward-wound");
            }
        }
    }
}
