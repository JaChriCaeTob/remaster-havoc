//! The squares of the effects the scripts launch (`r3_sim::effects`: the
//! trails of Rayman's fist), drawn with the characters: each a square of its
//! material, coloured and faded by the effect, facing the camera or lying
//! across the way it was launched.

use std::collections::HashMap;

use glam::Vec3;
use r3_data::level::memory::Ptr;
use r3_sim::effects::{Sprite, TrailLook};

use super::characters::PosedDraw;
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
                let center = vertices[start as usize..].iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / (end - start) as f32;
                draws.push(PosedDraw { material, vertices: start..end, center });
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
}
