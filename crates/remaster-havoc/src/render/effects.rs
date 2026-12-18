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

/// Emits real 3D dynamic effects above our custom boiling cauldron waterline:
/// 1. Rising translucent glowing emerald-chartreuse 3D potion bubbles (geodesic spheres
///    tagged with `weights.y = 3.0` for `water.wgsl`'s `shade_potion_bubble`) that bud
///    from the brew, wobble lazily upward, and pop cleanly.
/// 2. Glossy glowing 3D potion splash droplets launching in parabolic arcs directly out
///    of each of the 7 3D boiling blisters at the exact moment it bursts (`CAULDRON_POP_U`).
/// 3. Soft swirling emerald-lime cauldron steam wisps drifting gently above the brew.
#[allow(clippy::too_many_arguments)]
pub fn cauldron_effects(
    center: Vec3,
    radius: f32,
    elapsed: f32,
    water_material: usize,
    steam_material: usize,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    let emit_sphere = |pos: Vec3, radii: Vec3, subdivisions: u32, weight_y: f32, alpha: f32, vertices: &mut Vec<Vertex>, draws: &mut Vec<PosedDraw>| {
        let (sv, sn, sc) = smooth_ellipsoid(pos, radii, subdivisions);
        let start = vertices.len() as u32;
        for (vi, uv0, uv1) in sc {
            let p = sv[vi as usize];
            let n = sn[vi as usize];
            vertices.push(Vertex {
                position: p.into(),
                color: [1.0, 1.0, 1.0, alpha],
                uv0,
                uv1,
                weights: [1.0, weight_y],
                wind: [0.0; 4],
                normal: n.into(),
            });
        }
        let end = vertices.len() as u32;
        if end > start {
            draws.push(PosedDraw {
                material: water_material,
                vertices: start..end,
                center: pos,
                lo: pos - radii,
                hi: pos + radii,
                force_double_sided: false,
            });
        }
    };

    // 1. Synchronized 3D pop-splash droplets erupting out of every bursting 3D boil blister.
    let domes = super::level::cauldron_dome_states(radius, elapsed);
    for d in &domes {
        if d.u < super::level::CAULDRON_POP_U || d.u > super::level::CAULDRON_POP_U + 0.34 {
            continue;
        }
        let p = ((d.u - super::level::CAULDRON_POP_U) / 0.34).clamp(0.0, 1.0);
        let origin = center + Vec3::new(d.dx, d.dy, 0.14);
        for k in 0..4u32 {
            let h = d.cycle_id.wrapping_mul(2654435761) ^ k.wrapping_mul(2246822519);
            let ang = ((h & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
            let spd_xy = 0.75 + (((h >> 16) & 0xff) as f32 / 255.0) * 1.15;
            let peak_z = 0.65 + (((h >> 24) & 0xff) as f32 / 255.0) * 0.95;
            let arc_z = 4.0 * peak_z * p * (1.0 - p);
            let pos = origin + Vec3::new(ang.cos() * spd_xy * p, ang.sin() * spd_xy * p, arc_z);
            let r = (0.065 + 0.045 * (1.0 - p)) * (1.0 - (p * 1.15 - 0.15).max(0.0).powi(3));
            if r > 0.015 {
                let stretch = 1.0 + 0.35 * (1.0 - 2.0 * p).abs();
                emit_sphere(pos, Vec3::new(r, r, r * stretch), 1, 1.80, 1.0, vertices, draws);
            }
        }
    }

    // 2. Rising glossy translucent 3D emerald potion bubbles floating upward from the brew.
    const BUBBLE_COUNT: usize = 12;
    for i in 0..BUBBLE_COUNT {
        let seed = ((i as u32).wrapping_add(1)).wrapping_mul(747796405).wrapping_add(2891336453);
        let speed = 0.20 + ((seed & 0xff) as f32 / 255.0) * 0.14;
        let phase = (((seed >> 8) & 0xffff) as f32) / 65535.0;
        let cyc = elapsed * speed + phase;
        let id = cyc.floor() as u32;
        let u = cyc.fract();

        let h1 = (id.wrapping_mul(1664525) ^ seed).wrapping_mul(2246822519);
        let h2 = h1.rotate_left(11).wrapping_mul(2654435761);
        let ang = ((h1 & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
        let r_frac = 0.10 + (((h2 & 0xffff) as f32 / 65535.0).sqrt()) * 0.68;
        let base_r = 0.13 + (((h1 >> 16) & 0xff) as f32 / 255.0) * 0.18;
        let max_h = 2.4 + (((h2 >> 16) & 0xff) as f32 / 255.0) * 4.4;

        // Smooth grow-in out of the brew (0..0.14), gentle drift upward, brief swell & clean pop (0.88..1.0).
        let grow = (u / 0.14).clamp(0.0, 1.0);
        let grow_s = grow * grow * (3.0 - 2.0 * grow);
        let pop_fade = 1.0 - ((u - 0.88) / 0.12).clamp(0.0, 1.0);
        let alpha = grow_s * pop_fade;
        if alpha <= 0.02 {
            continue;
        }
        let wobble_t = elapsed * (2.6 + (i as f32) * 0.21) + phase * std::f32::consts::TAU;
        let drift_x = ang.cos() * r_frac * radius + wobble_t.sin() * 0.28 * u;
        let drift_y = ang.sin() * r_frac * radius + (wobble_t * 0.83).cos() * 0.28 * u;
        let z = 0.05 + u.powf(0.92) * max_h;
        let r = base_r * (0.45 + 0.65 * grow_s) * (1.0 + 0.14 * (1.0 - pop_fade));
        let squash = 1.0 + 0.09 * (wobble_t * 1.4).sin();
        let radii = Vec3::new(r * squash, r * squash, r / squash);
        emit_sphere(center + Vec3::new(drift_x, drift_y, z), radii, 2, 3.0, alpha, vertices, draws);
    }

    // 3. Swirling luminous emerald cauldron steam wisps rising above the brew.
    const STEAM_COUNT: usize = 16;
    let steam_start = vertices.len() as u32;
    let mut s_sum = Vec3::ZERO;
    let mut s_lo = Vec3::splat(f32::INFINITY);
    let mut s_hi = Vec3::splat(f32::NEG_INFINITY);
    for i in 0..STEAM_COUNT {
        let seed = ((i as u32).wrapping_add(17)).wrapping_mul(2654435761);
        let speed = 0.14 + ((seed & 0xff) as f32 / 255.0) * 0.08;
        let phase = (i as f32) / STEAM_COUNT as f32;
        let cyc = elapsed * speed + phase;
        let id = cyc.floor() as u32;
        let u = cyc.fract();

        let h1 = (id.wrapping_mul(1103515245) ^ seed).wrapping_mul(2246822519);
        let ang0 = ((h1 & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
        let rad0 = radius * (0.08 + (((h1 >> 16) & 0xff) as f32 / 255.0) * 0.52);
        // Gentle rising spiral vortex curl above the cauldron mouth.
        let swirl_ang = ang0 + u * 1.35 + (elapsed * 0.45 + phase * 6.28).sin() * 0.25;
        let rad = rad0 * (1.0 - 0.15 * u) + u * 0.65;
        let pos = center + Vec3::new(swirl_ang.cos() * rad, swirl_ang.sin() * rad, 0.45 + u * 6.2);

        let fade_in = (u / 0.22).clamp(0.0, 1.0);
        let fade_out = 1.0 - ((u - 0.35) / 0.65).clamp(0.0, 1.0);
        let alpha = fade_in * fade_in * fade_out * fade_out * 0.085;
        if alpha <= 0.002 {
            continue;
        }
        let size = 1.15 + u * 1.85;
        let spin = (phase * 6.283 + elapsed * (0.28 + (i % 3) as f32 * 0.10)) * if i % 2 == 0 { 1.0 } else { -1.0 };
        let (sn, cs) = spin.sin_cos();
        let a = (right * cs + up * sn) * size;
        let mut b = (-right * sn + up * cs) * size;
        if a.cross(b).dot(eye - pos) < 0.0 {
            b = -b;
        }
        let col = [0.36, 0.96, 0.18, alpha];
        let corner = |p: Vec3, uv: [f32; 2]| Vertex {
            position: p.into(),
            color: col,
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0; 3],
        };
        let tl = pos - a + b;
        let tr = pos + a + b;
        let bl = pos - a - b;
        let br = pos + a - b;
        for q in [tl, tr, bl, br] {
            s_lo = s_lo.min(q);
            s_hi = s_hi.max(q);
        }
        s_sum += pos * 6.0;
        vertices.extend([
            corner(tl, [0.0, 0.0]),
            corner(bl, [0.0, 1.0]),
            corner(br, [1.0, 1.0]),
            corner(tl, [0.0, 0.0]),
            corner(br, [1.0, 1.0]),
            corner(tr, [1.0, 0.0]),
        ]);
    }
    let steam_end = vertices.len() as u32;
    if steam_end > steam_start {
        draws.push(PosedDraw {
            material: steam_material,
            vertices: steam_start..steam_end,
            center: s_sum / (steam_end - steam_start) as f32,
            lo: s_lo,
            hi: s_hi,
            force_double_sided: true,
        });
    }
}

/// Lightweight glistening water droplets dripping off Rayman for a few seconds
/// after he climbs out of water (`wetness > 0.12`). Emits at most 8 small
/// alpha-blended teardrop billboards in a single draw call.
#[allow(clippy::too_many_arguments)]
pub fn wet_drips(
    origin: Vec3,
    wetness: f32,
    elapsed: f32,
    material: usize,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    if wetness <= 0.12 || origin.distance_squared(eye) > 35.0 * 35.0 {
        return;
    }
    let count = ((wetness * 8.0).round() as usize).clamp(2, 8);
    let start = vertices.len() as u32;
    let mut sum = Vec3::ZERO;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let view_n = (eye - origin).normalize_or(Vec3::Z);
    for i in 0..count {
        let seed = ((i as u32).wrapping_add(3)).wrapping_mul(747796405).wrapping_add(2891336453);
        let rate = 1.65 + ((seed & 0xff) as f32 / 255.0) * 0.85;
        let phase = (((seed >> 8) & 0xffff) as f32) / 65535.0;
        let cyc = elapsed * rate + phase;
        let id = cyc.floor() as u32;
        let u = cyc.fract();
        let h = (id.wrapping_mul(1664525) ^ seed).wrapping_mul(2246822519);
        let ang = ((h & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
        let rad = 0.14 + (((h >> 16) & 0xff) as f32 / 255.0) * 0.34;
        let z0 = 0.45 + (((h >> 24) & 0xff) as f32 / 255.0) * 1.15;
        // Gravity fall from body/gloves/hoodie down toward feet, fading cleanly at ground.
        let fall = 1.35 * u * u;
        let z = z0 - fall;
        if z < 0.04 {
            continue;
        }
        let fade = (u / 0.15).min(1.0) * (1.0 - ((u - 0.72) / 0.28).clamp(0.0, 1.0));
        let alpha = (fade * wetness * 0.68).clamp(0.0, 0.72);
        if alpha <= 0.03 {
            continue;
        }
        let pos = origin + Vec3::new(ang.cos() * rad, ang.sin() * rad, z);
        let hw = 0.026 + 0.012 * wetness;
        let hh = hw * (1.45 + 0.9 * u);
        let a = right * hw;
        let b = up * hh;
        let tl = pos - a + b;
        let tr = pos + a + b;
        let bl = pos - a - b;
        let br = pos + a - b;
        for q in [tl, tr, bl, br] {
            lo = lo.min(q);
            hi = hi.max(q);
        }
        sum += pos * 6.0;
        let col = [0.78, 0.90, 1.0, alpha];
        let v = |p: Vec3, uv: [f32; 2]| Vertex {
            position: p.into(),
            color: col,
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: view_n.into(),
        };
        vertices.extend([v(tl, [0.0, 0.0]), v(bl, [0.0, 1.0]), v(br, [1.0, 1.0]), v(tl, [0.0, 0.0]), v(br, [1.0, 1.0]), v(tr, [1.0, 0.0])]);
    }
    let end = vertices.len() as u32;
    if end > start {
        draws.push(PosedDraw {
            material,
            vertices: start..end,
            center: sum / (end - start) as f32,
            lo,
            hi,
            force_double_sided: true,
        });
    }
}

/// Active 3D ballistic water splash burst triggered when Rayman jumps into a
/// water pool (`curtain == false`) or leaps through a vertical waterfall curtain
/// such as `wood_10`'s intro water stream (`curtain == true`).
#[derive(Debug, Clone)]
pub struct WaterSplashBurst {
    pub origin: Vec3,
    /// Directional momentum carried from the jumper into the spray plume.
    pub carry: Vec3,
    /// Surface normal (`Vec3::Z` for pools, waterfall normal for curtains).
    pub normal: Vec3,
    /// Splash energy multiplier (`0.45..=1.8`).
    pub intensity: f32,
    /// True for a waterfall jump-through curtain burst; false for a horizontal pool plunge.
    pub curtain: bool,
    /// Elapsed age in seconds.
    pub age: f32,
    /// Lifetime in seconds.
    pub duration: f32,
    pub seed: u32,
}

/// Emits frothy splash crowns, spray mist puffs, and velocity-elongated flying
/// water droplets for all active [`WaterSplashBurst`] instances in a single
/// alpha-blended draw call (`water_droplet_material`).
#[allow(clippy::too_many_arguments)]
pub fn water_splashes(
    splashes: &[WaterSplashBurst],
    material: usize,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    if splashes.is_empty() {
        return;
    }
    let start = vertices.len() as u32;
    let mut sum = Vec3::ZERO;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

    let mut push_quad = |pos: Vec3, axis_a: Vec3, axis_b: Vec3, color: [f32; 4]| {
        let view_n = (eye - pos).normalize_or(Vec3::Z);
        let tl = pos - axis_a + axis_b;
        let tr = pos + axis_a + axis_b;
        let bl = pos - axis_a - axis_b;
        let br = pos + axis_a - axis_b;
        for q in [tl, tr, bl, br] {
            lo = lo.min(q);
            hi = hi.max(q);
        }
        sum += pos * 6.0;
        let v = |p: Vec3, uv: [f32; 2]| Vertex {
            position: p.into(),
            color,
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: view_n.into(),
        };
        vertices.extend([
            v(tl, [0.0, 0.0]),
            v(bl, [0.0, 1.0]),
            v(br, [1.0, 1.0]),
            v(tl, [0.0, 0.0]),
            v(br, [1.0, 1.0]),
            v(tr, [1.0, 0.0]),
        ]);
    };

    for s in splashes {
        if s.age < 0.0 || s.age >= s.duration || s.origin.distance_squared(eye) > 95.0 * 95.0 {
            continue;
        }
        let t = s.age;
        let u = (t / s.duration).clamp(0.0, 1.0);
        let intensity = s.intensity.clamp(0.45, 1.85);
        let n_dir = s.normal.normalize_or(Vec3::Z);
        let ref_axis = if n_dir.z.abs() > 0.85 { Vec3::X } else { Vec3::Z };
        let tang_u = ref_axis.cross(n_dir).normalize_or(Vec3::X);
        let tang_v = n_dir.cross(tang_u).normalize_or(Vec3::Y);

        let hash_f = |i: u32, salt: u32| -> f32 {
            let h = (s.seed.wrapping_mul(1664525) ^ i.wrapping_mul(747796405) ^ salt.wrapping_mul(2246822519))
                .wrapping_mul(2654435761);
            ((h >> 8) & 0xffff) as f32 / 65535.0
        };

        // 1. Expanding aerated whitewater crown / breakthrough mist sheet.
        let mist_count = if s.curtain { 16 } else { 18 };
        let mist_life = (s.duration * 0.62).max(0.35);
        if t < mist_life {
            let mu = (t / mist_life).clamp(0.0, 1.0);
            let fade = (mu / 0.14).min(1.0) * (1.0 - ((mu - 0.35) / 0.65).clamp(0.0, 1.0));
            for i in 0..mist_count {
                let r0 = hash_f(i, 11);
                let r1 = hash_f(i, 23);
                let r2 = hash_f(i, 37);
                let ang = (i as f32 / mist_count as f32) * std::f32::consts::TAU + (r0 - 0.5) * 0.32;
                let radial = tang_u * ang.cos() + tang_v * ang.sin();
                let (pos, size, alpha) = if s.curtain {
                    let spread = (0.30 + 1.15 * r1) * intensity;
                    let vel = radial * (1.2 + 2.0 * r1) * intensity
                        + s.carry * (0.55 + 0.45 * r2)
                        + n_dir * (1.4 + 1.8 * r0) * intensity
                        + Vec3::Z * (0.35 + 1.05 * r0);
                    let p = s.origin + n_dir * 0.35 + radial * (0.22 * spread) + vel * t - Vec3::Z * (4.8 * t * t);
                    let sz = (0.22 + 0.28 * r2) * intensity * (0.62 + 0.95 * mu);
                    (p, sz, (fade * (0.54 + 0.18 * r0)).clamp(0.0, 0.72))
                } else {
                    let out_speed = (1.5 + 2.4 * r1) * intensity;
                    let up_speed = (2.6 + 2.8 * r2) * intensity;
                    let p = s.origin
                        + radial * (0.25 + out_speed * t * 0.72)
                        + s.carry * (t * 0.35)
                        + Vec3::Z * (up_speed * t - 6.8 * t * t).max(-0.08);
                    let sz = (0.26 + 0.34 * r0) * intensity * (0.55 + 1.25 * mu);
                    (p, sz, (fade * (0.54 + 0.20 * r1)).clamp(0.0, 0.76))
                };
                if alpha <= 0.02 {
                    continue;
                }
                let col = [0.84, 0.95, 1.0, alpha];
                push_quad(pos, right * size, up * size, col);
            }
        }

        // 2. Ballistic glistening water droplets arcing outward & downward under gravity,
        //    elongated along their flight velocity vector so they read as crisp liquid spray.
        let drop_count = ((if s.curtain { 34.0 } else { 32.0 }) * intensity.sqrt()).round() as u32;
        let gravity = if s.curtain { 12.5 } else { 15.0 };
        let fade_out = (1.0 - ((u - 0.58) / 0.42).clamp(0.0, 1.0)) * (u / 0.05).min(1.0);
        for i in 0..drop_count {
            let r0 = hash_f(i, 53);
            let r1 = hash_f(i, 71);
            let r2 = hash_f(i, 97);
            let r3 = hash_f(i, 131);
            let ang = (i as f32 / drop_count as f32) * std::f32::consts::TAU + (r0 - 0.5) * 0.45;
            let radial = tang_u * ang.cos() + tang_v * ang.sin();
            let v0 = if s.curtain {
                radial * (1.5 + 3.0 * r1) * intensity
                    + s.carry * (0.55 + 0.65 * r2)
                    + n_dir * ((0.5 + 2.4 * r3) * intensity)
                    + Vec3::Z * (0.45 + 2.1 * r0) * intensity
            } else {
                radial * (1.6 + 3.6 * r1) * intensity
                    + s.carry * 0.35
                    + Vec3::Z * (4.2 + 5.4 * r2) * intensity
            };
            let pos = s.origin + radial * (0.18 + 0.32 * r3) + v0 * t - Vec3::Z * (0.5 * gravity * t * t);
            if !s.curtain && pos.z < s.origin.z - 0.22 {
                continue;
            }
            let vel = v0 - Vec3::Z * (gravity * t);
            let speed = vel.length();
            let hw = (0.048 + 0.068 * r3) * intensity * (1.0 - 0.35 * u);
            let streak = (1.35 + (speed * 0.14).min(2.2)) * hw;
            // Align the droplet's long axis along its screen-projected flight direction.
            let view_dir = (eye - pos).normalize_or(Vec3::Z);
            let along = (vel - view_dir * vel.dot(view_dir)).normalize_or(up);
            let across = view_dir.cross(along).normalize_or(right);
            let alpha = (fade_out * (0.68 + 0.24 * r1)).clamp(0.0, 0.92);
            if alpha <= 0.02 {
                continue;
            }
            let bright = 0.80 + 0.20 * r2;
            let col = [0.76 * bright + 0.16, 0.91 * bright + 0.08, 1.0, alpha];
            push_quad(pos, across * hw, along * streak, col);
        }
    }

    let end = vertices.len() as u32;
    if end > start {
        draws.push(PosedDraw {
            material,
            vertices: start..end,
            center: sum / (end - start) as f32,
            lo,
            hi,
            force_double_sided: true,
        });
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

    #[test]
    fn cauldron_effects_emit_bubbles_droplets_and_steam_above_waterline() {
        let (mut vertices, mut draws) = (Vec::new(), Vec::new());
        let center = Vec3::new(-0.47, 1.05, 3.82);
        let eye = Vec3::new(9.4, -9.6, 10.4);
        cauldron_effects(center, 5.08, 1.45, 77, 78, eye, Vec3::X, Vec3::Z, &mut vertices, &mut draws);
        let water_draws: Vec<_> = draws.iter().filter(|d| d.material == 77).collect();
        let steam_draws: Vec<_> = draws.iter().filter(|d| d.material == 78).collect();
        assert!(!water_draws.is_empty(), "must emit rising 3D potion bubbles / splash droplets");
        assert_eq!(steam_draws.len(), 1, "must batch soft cauldron steam wisps into one draw");
        // Rising bubbles must be tagged with `weights.y > 2.5` for translucent bubble shading.
        let has_translucent_bubble = water_draws.iter().any(|d| {
            vertices[d.vertices.start as usize..d.vertices.end as usize]
                .iter()
                .all(|v| v.weights[1] > 2.5)
        });
        assert!(has_translucent_bubble, "rising 3D cauldron bubbles must tag weights.y > 2.5");
        // Every emitted 3D bubble & droplet sphere must have CCW outward winding.
        for d in water_draws {
            for tri in vertices[d.vertices.start as usize..d.vertices.end as usize].chunks_exact(3) {
                let p: Vec<Vec3> = tri.iter().map(|v| Vec3::from(v.position)).collect();
                let n_avg: Vec3 = tri.iter().map(|v| Vec3::from(v.normal)).sum();
                assert!((p[1] - p[0]).cross(p[2] - p[0]).dot(n_avg) > 0.0, "cauldron 3D sphere must wind CCW outward");
            }
        }
    }

    #[test]
    fn water_splashes_emit_pool_plunge_and_curtain_spray_billboards() {
        let splashes = [
            WaterSplashBurst {
                origin: Vec3::new(0.0, 0.0, 2.0),
                carry: Vec3::new(2.0, 0.0, 0.0),
                normal: Vec3::Z,
                intensity: 1.2,
                curtain: false,
                age: 0.18,
                duration: 0.95,
                seed: 7,
            },
            WaterSplashBurst {
                origin: Vec3::new(-44.5, 89.5, 26.5),
                carry: Vec3::new(6.0, -3.5, -2.0),
                normal: Vec3::new(0.87, -0.48, 0.03),
                intensity: 1.35,
                curtain: true,
                age: 0.22,
                duration: 1.05,
                seed: 13,
            },
        ];
        let (mut vertices, mut draws) = (Vec::new(), Vec::new());
        water_splashes(&splashes, 99, Vec3::new(-32.0, 89.0, 23.0), Vec3::Y, Vec3::Z, &mut vertices, &mut draws);
        assert_eq!(draws.len(), 1, "active water splashes should batch into one draw");
        assert_eq!(draws[0].material, 99);
        assert!(vertices.len() >= 180, "expected mist + ballistic droplets, got {} verts", vertices.len());
    }
}
