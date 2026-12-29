//! Physical screen-space **Optical Heat Haze** (`crystal.wgsl` mode 8, `water2.x == 8.0`)
//! for three specific thermal sources:
//!
//! 1. **Molten Lava Pools & Factory Pour Streams** (`water.lava == true` across
//!    `Fact_22`, `Fact_34`, `Fact_40`, `Fact_50`, `Fact_55`, `Tower_10`, `Tower_20`, `Knaar_60`):
//!    lean triangle-fitted rising vertical cross-curtains + overhead convective canopies
//!    for horizontal pools, plus curved crossed vertical ribbons hugging parabolic lava pour streams.
//! 2. **Fixed Directional Fire Jets** (`LaunchAGO(10010)` strictly with fire texture
//!    `ago_steamfire`, e.g. `ODA_mKnaarFire`, `SET_mTwinBF`, `NIN_m_NewStic`, `Mic_mRayKart` —
//!    strictly excluding white steam `ago_steam2` and dark smoke `ago_blacksmoke`).
//! 3. **Shock Rocket Exhaust Plumes** — BOTH when NOT flying (docked/held on Rayman's hand
//!    in `YAM_Poing.rule[9]`, aiming in `rule[6]`, first-pickup cutscene `slots 133..=138`,
//!    and Dev Playground) AND when flying (`YAM_Poing.rule[4]` + boosted afterburner wake!).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Mat3, Mat4, Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;
use r3_data::level::memory::Ptr;
use r3_sim::effects::ParticleEffect;
use r3_sim::ShockRocketState;

use super::characters::PosedDraw;
use super::level::{DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{HeatHazeLook, ModernLook};

const HEAT_HAZE_WHITE_TEX_PATH: &str = "procedural/heat_haze_white.gf";

/// Rising vertical curtain / overhead canopy shimmer for molten lava pools & pours.
pub const LAVA_HEAT_HAZE_LOOK: HeatHazeLook = HeatHazeLook {
    strength: 0.0068,
    rise_speed: 2.35,
    wave_freq: 1.55,
    mode: 0,
    warmth: 0.55,
};

/// Soft radial rising convective shimmer puffs for active `LaunchAGO(10010)` `ago_steamfire` fire jets.
pub const FIRE_JET_HEAT_HAZE_LOOK: HeatHazeLook = HeatHazeLook {
    strength: 0.0064,
    rise_speed: 3.85,
    wave_freq: 2.60,
    mode: 2,
    warmth: 0.45,
};

/// Tight convective exhaust shimmer directly behind the Shock Rocket nozzle bell
/// (used in ALL states: docked on Rayman's fist, aiming, flying, cutscene, & Dev Playground).
pub const ROCKET_IDLE_HEAT_HAZE_LOOK: HeatHazeLook = HeatHazeLook {
    strength: 0.0078,
    rise_speed: 4.40,
    wave_freq: 4.80,
    mode: 1,
    warmth: 0.52,
};

/// High-velocity trailing afterburner heat-haze wake streamed behind a flying Shock Rocket (`rule[4]`).
pub const ROCKET_FLIGHT_HEAT_HAZE_LOOK: HeatHazeLook = HeatHazeLook {
    strength: 0.0092,
    rise_speed: 8.80,
    wave_freq: 3.40,
    mode: 1,
    warmth: 0.65,
};

/// Camera-facing convective thermal shimmer puffs directly behind the Shock Rocket
/// exhaust nozzle & booster pods — clearly visible from dead-on rear Aiming (`rule[6]`)
/// and rear-chase Flying (`rule[4]`) angles where an axial cone alone would be viewed edge-on.
pub const ROCKET_EXHAUST_PUFF_HAZE_LOOK: HeatHazeLook = HeatHazeLook {
    strength: 0.0088,
    rise_speed: 5.20,
    wave_freq: 4.10,
    mode: 2,
    warmth: 0.58,
};

#[inline]
fn smoothstep_f32(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ensure_heat_haze_white_tex(scene: &mut LevelSceneData) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == HEAT_HAZE_WHITE_TEX_PATH) {
        return slot;
    }
    let td = TextureData::from_images(vec![Image {
        width: 4,
        height: 4,
        rgba: vec![255u8; 4 * 4 * 4],
    }])
    .expect("heat haze white texture");
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: HEAT_HAZE_WHITE_TEX_PATH.into(),
        source: None,
        data: TextureData { alpha: AlphaUse::None, ..td },
        transparent: false,
        light: false,
    });
    slot
}

/// Registers (or reuses) a synthetic `ModernLook::HeatHaze` material in `scene`.
pub fn register_heat_haze_material(scene: &mut LevelSceneData, look: HeatHazeLook, cull: bool) -> usize {
    let tex_slot = ensure_heat_haze_white_tex(scene);
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.modern == Some(ModernLook::HeatHaze(look))
            && m.cull == cull
            && m.layers.len() == 1
            && m.layers[0].texture == tex_slot
    }) {
        return existing;
    }
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_idx = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![LayerData { texture: tex_slot, wrap, scroll: [0.0; 2], sphere_map: false }],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::HeatHaze(look)),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_idx
}

// =============================================================================
// 1. Factory / Level Molten Lava Heat Haze (`water.lava == true`)
// =============================================================================

/// Exact 2D Separating Axis Theorem intersection test between XY triangle `(a, b, c)`
/// and axis-aligned rectangle `lo..=hi`.
fn tri_intersects_aabb_xy(a: Vec2, b: Vec2, c: Vec2, lo: Vec2, hi: Vec2) -> bool {
    let tlo = a.min(b).min(c);
    let thi = a.max(b).max(c);
    if thi.x < lo.x || tlo.x > hi.x || thi.y < lo.y || tlo.y > hi.y {
        return false;
    }
    let bc = (lo + hi) * 0.5;
    let bh = (hi - lo) * 0.5;
    for (p0, p1) in [(a, b), (b, c), (c, a)] {
        let e = p1 - p0;
        if e.length_squared() < 1e-12 {
            continue;
        }
        let n = Vec2::new(-e.y, e.x);
        let d0 = n.dot(a);
        let d1 = n.dot(b);
        let d2 = n.dot(c);
        let tmin = d0.min(d1).min(d2);
        let tmax = d0.max(d1).max(d2);
        let c_proj = n.dot(bc);
        let r = n.x.abs() * bh.x + n.y.abs() * bh.y;
        if tmax < c_proj - r || tmin > c_proj + r {
            return false;
        }
    }
    true
}

#[inline]
fn push_haze_quad(
    out: &mut Vec<Vertex>,
    p00: Vec3,
    p10: Vec3,
    p11: Vec3,
    p01: Vec3,
    normal: Vec3,
    alpha: f32,
) {
    let n = normal.normalize_or(Vec3::Z).to_array();
    let col = [1.0, 1.0, 1.0, alpha];
    let mk = |p: Vec3, uv: [f32; 2]| Vertex {
        position: p.to_array(),
        color: col,
        uv0: uv,
        uv1: uv,
        weights: [1.0; 2],
        wind: [0.0; 4],
        normal: n,
    };
    let v00 = mk(p00, [0.0, 0.0]);
    let v10 = mk(p10, [1.0, 0.0]);
    let v11 = mk(p11, [1.0, 1.0]);
    let v01 = mk(p01, [0.0, 1.0]);
    out.extend([v00, v10, v11, v00, v11, v01]);
}

/// Synthesizes lightweight 3D rising optical heat-haze curtains & overhead convective
/// canopies above every horizontal molten lava pool/channel (`water.lava == true`) AND
/// curved vertical ribbons around every tall/parabolic lava pour stream (such as `Fact_55`'s
/// 5 pouring smelter spouts).
///
/// Must be called AFTER `build_factory_lava_pours` during `LevelSceneData::build`.
/// Every emitted draw is `modern_only: true`, `double_sided: true`, `no_reflection: true`,
/// and inherits the parent lava draw's `node`, `sector`, and `initially_hidden` so
/// SPO-driven rising lava (such as `Fact_22`) moves its heat haze in locked 3D sync.
#[allow(dead_code)]
pub fn build_lava_heat_haze(scene: &mut LevelSceneData, mirrored: &mut Vec<bool>) {
    struct LavaSource {
        draw_idx: usize,
        node: r3_data::level::scene::NodeId,
        sector: Option<r3_data::level::scene::NodeId>,
        initially_hidden: bool,
        lo: Vec3,
        hi: Vec3,
        tris: usize,
        is_vertical: bool,
    }

    let mut sources: Vec<LavaSource> = Vec::new();
    for (di, d) in scene.draws.iter().enumerate() {
        if d.is_flame || d.is_cauldron_legacy || d.reflection_only || d.vertices.is_empty() {
            continue;
        }
        if !scene.materials[d.material].water().is_some_and(|w| w.lava) {
            continue;
        }
        let lo = Vec3::from(d.lo);
        let hi = Vec3::from(d.hi);
        let span = hi - lo;
        // Skip tiny decorative 1u grate flecks / distant background specks.
        if span.x < 1.8 && span.y < 1.8 && span.z < 2.0 {
            continue;
        }
        let is_vertical = span.z >= 3.5;
        sources.push(LavaSource {
            draw_idx: di,
            node: d.node,
            sector: d.sector,
            initially_hidden: d.initially_hidden,
            lo,
            hi,
            tris: d.vertices.len() / 3,
            is_vertical,
        });
    }
    if sources.is_empty() {
        return;
    }

    // Deduplicate redundant coplanar horizontal overlays sharing elevation & visibility
    // (e.g. `Fact_40` `draw[267]` sitting directly on top of `draw[76]`, or `Fact_55`
    // hidden `draw[74]` underneath `draw[308]`), while keeping distinct SPO rising-lava
    // nodes (e.g. `Fact_22` `node=111`/`112`) intact.
    let mut skip = vec![false; sources.len()];
    for i in 0..sources.len() {
        if sources[i].is_vertical {
            continue;
        }
        let ai = &sources[i];
        let zi = 0.5 * (ai.lo.z + ai.hi.z);
        let area_i = ((ai.hi.x - ai.lo.x) * (ai.hi.y - ai.lo.y)).max(1e-3);
        for j in 0..sources.len() {
            if i == j || skip[j] || sources[j].is_vertical {
                continue;
            }
            let aj = &sources[j];
            let zj = 0.5 * (aj.lo.z + aj.hi.z);
            if (zi - zj).abs() > 0.65 {
                continue;
            }
            // Never suppress a visible lava pool because of a hidden one.
            if !ai.initially_hidden && aj.initially_hidden {
                continue;
            }
            // Keep separate hidden SPO mover nodes (e.g. `Fact_22` rising lava) intact.
            if ai.initially_hidden && aj.initially_hidden && ai.node != aj.node {
                continue;
            }
            let ox = (ai.hi.x.min(aj.hi.x) - ai.lo.x.max(aj.lo.x)).max(0.0);
            let oy = (ai.hi.y.min(aj.hi.y) - ai.lo.y.max(aj.lo.y)).max(0.0);
            let overlap = ox * oy;
            let area_j = ((aj.hi.x - aj.lo.x) * (aj.hi.y - aj.lo.y)).max(1e-3);
            if overlap >= area_i * 0.82 && (area_j > area_i * 1.02 || (area_j >= area_i * 0.98 && j < i)) {
                skip[i] = true;
                break;
            }
        }
    }

    let haze_mat = register_heat_haze_material(scene, LAVA_HEAT_HAZE_LOOK, false);
    const CURTAIN_HEIGHT: f32 = 4.6;
    const CANOPY_Z_OFFSET: f32 = 1.80;

    for (si, src) in sources.iter().enumerate() {
        if skip[si] {
            continue;
        }
        let v_range = scene.draws[src.draw_idx].vertices.clone();
        let src_verts: Vec<Vec3> = scene.vertices[v_range.start as usize..v_range.end as usize]
            .iter()
            .map(|v| Vec3::from(v.position))
            .collect();
        if src_verts.len() < 3 {
            continue;
        }

        let start = scene.vertices.len() as u32;
        if src.is_vertical {
            // Vertical / parabolic molten lava pour stream (`Fact_55` spouts, `Tower_20` falls):
            // sample actual stream cross-sections across 6 vertical elevation bands and build
            // 2 smooth crossed vertical ribbons wrapping the falling molten column + rising crown!
            const BANDS: usize = 6;
            let z_lo = src.lo.z;
            let z_hi = src.hi.z;
            let z_span = (z_hi - z_lo).max(1.0);
            let mut centers = Vec::with_capacity(BANDS + 2);
            let mut radii = Vec::with_capacity(BANDS + 2);
            let mut zs = Vec::with_capacity(BANDS + 2);
            for b in 0..=BANDS {
                let frac = b as f32 / BANDS as f32;
                let z_c = z_lo + z_span * frac;
                let half_band = z_span / BANDS as f32 * 0.85;
                let mut sum_xy = Vec2::ZERO;
                let mut count = 0usize;
                let mut lo_xy = Vec2::splat(f32::INFINITY);
                let mut hi_xy = Vec2::splat(f32::NEG_INFINITY);
                for &p in &src_verts {
                    if (p.z - z_c).abs() <= half_band {
                        let xy = p.truncate();
                        sum_xy += xy;
                        lo_xy = lo_xy.min(xy);
                        hi_xy = hi_xy.max(xy);
                        count += 1;
                    }
                }
                let (cxy, r) = if count > 0 {
                    let mean = sum_xy / count as f32;
                    let ext = 0.5 * (hi_xy - lo_xy);
                    (mean, ext.x.max(ext.y).clamp(0.75, 3.2))
                } else if let Some(&prev_c) = centers.last() {
                    (prev_c, *radii.last().unwrap_or(&1.2))
                } else {
                    ((src.lo.truncate() + src.hi.truncate()) * 0.5, 1.2)
                };
                centers.push(cxy);
                radii.push(r + 1.45);
                zs.push(z_c + if b == 0 { 0.25 } else { 0.0 });
            }
            // Add rising thermal convection crown directly above the pouring pipe mouth.
            let top_c = *centers.last().unwrap();
            let top_r = *radii.last().unwrap();
            centers.push(top_c);
            radii.push(top_r * 1.15);
            zs.push(z_hi + 2.8);

            let travel = (centers[0] - centers[BANDS]).normalize_or(Vec2::X);
            let perp = Vec2::new(-travel.y, travel.x);
            let slices = centers.len();
            // `uv0.y` reaches `0.55` at the pipe mouth (`BANDS`) and `1.0` at the top crown
            // so the entire falling molten column shimmers strongly before fading above the spout.
            let v_at = |k: usize| -> f32 {
                if k <= BANDS {
                    0.05 + 0.50 * (k as f32 / BANDS as f32)
                } else {
                    1.0
                }
            };
            for &(axis, n_xy) in &[(travel, perp), (perp, -travel)] {
                let n = Vec3::new(n_xy.x, n_xy.y, 0.0).normalize_or(Vec3::X);
                for k in 0..(slices - 1) {
                    let c0 = centers[k];
                    let c1 = centers[k + 1];
                    let r0 = radii[k];
                    let r1 = radii[k + 1];
                    let z0 = zs[k];
                    let z1 = zs[k + 1];
                    let v0 = v_at(k);
                    let v1 = v_at(k + 1);
                    let a0 = Vec3::new(c0.x - axis.x * r0, c0.y - axis.y * r0, z0);
                    let b0 = Vec3::new(c0.x + axis.x * r0, c0.y + axis.y * r0, z0);
                    let b1 = Vec3::new(c1.x + axis.x * r1, c1.y + axis.y * r1, z1);
                    let a1 = Vec3::new(c1.x - axis.x * r1, c1.y - axis.y * r1, z1);
                    let mk = |p: Vec3, uv: [f32; 2]| Vertex {
                        position: p.to_array(),
                        color: [1.0; 4],
                        uv0: uv,
                        uv1: uv,
                        weights: [1.0; 2],
                        wind: [0.0; 4],
                        normal: n.to_array(),
                    };
                    let va0 = mk(a0, [0.0, v0]);
                    let vb0 = mk(b0, [1.0, v0]);
                    let vb1 = mk(b1, [1.0, v1]);
                    let va1 = mk(a1, [0.0, v1]);
                    scene.vertices.extend([va0, vb0, vb1, va0, vb1, va1]);
                }
            }
        } else {
            // Horizontal / gently-sloped lava pool or channel:
            // Cap giant 2-tri backdrop sheets (e.g. `Fact_22` 248x271u outer sheet) around
            // their active center so we keep curtains dense and lean without covering void.
            let mut min_xy = src.lo.truncate();
            let mut max_xy = src.hi.truncate();
            if src.tris <= 4 && (max_xy.x - min_xy.x).max(max_xy.y - min_xy.y) > 130.0 {
                let c = 0.5 * (min_xy + max_xy);
                let half = Vec2::new(
                    (0.5 * (max_xy.x - min_xy.x)).min(48.0),
                    (0.5 * (max_xy.y - min_xy.y)).min(48.0),
                );
                min_xy = c - half;
                max_xy = c + half;
            }
            let span_xy = (max_xy - min_xy).max(Vec2::splat(1.0));
            let nx = ((span_xy.x / 11.0).ceil() as usize).clamp(2, 9);
            let ny = ((span_xy.y / 11.0).ceil() as usize).clamp(2, 9);
            let step_x = span_xy.x / nx as f32;
            let step_y = span_xy.y / ny as f32;

            let total = nx * ny;
            let mut occ = vec![false; total];
            let mut z_sum = vec![0.0f32; total];
            let mut z_cnt = vec![0u32; total];
            let default_z = 0.5 * (src.lo.z + src.hi.z);

            for tri in src_verts.chunks_exact(3) {
                let (a, b, c) = (tri[0].truncate(), tri[1].truncate(), tri[2].truncate());
                let tri_z = (tri[0].z + tri[1].z + tri[2].z) * (1.0 / 3.0);
                let tlo = a.min(b).min(c);
                let thi = a.max(b).max(c);
                if thi.x < min_xy.x || tlo.x > max_xy.x || thi.y < min_xy.y || tlo.y > max_xy.y {
                    continue;
                }
                let x0 = (((tlo.x - min_xy.x) / step_x).floor() as isize).clamp(0, nx as isize - 1) as usize;
                let x1 = (((thi.x - min_xy.x) / step_x).floor() as isize).clamp(0, nx as isize - 1) as usize;
                let y0 = (((tlo.y - min_xy.y) / step_y).floor() as isize).clamp(0, ny as isize - 1) as usize;
                let y1 = (((thi.y - min_xy.y) / step_y).floor() as isize).clamp(0, ny as isize - 1) as usize;
                for cy in y0..=y1 {
                    let cylo = min_xy.y + cy as f32 * step_y;
                    let cyhi = cylo + step_y;
                    for cx in x0..=x1 {
                        let cxlo = min_xy.x + cx as f32 * step_x;
                        let cxhi = cxlo + step_x;
                        if tri_intersects_aabb_xy(a, b, c, Vec2::new(cxlo, cylo), Vec2::new(cxhi, cyhi)) {
                            let idx = cy * nx + cx;
                            occ[idx] = true;
                            z_sum[idx] += tri_z;
                            z_cnt[idx] += 1;
                        }
                    }
                }
            }
            let cell_z = |cx: usize, cy: usize| -> f32 {
                let idx = cy * nx + cx;
                if z_cnt[idx] > 0 { z_sum[idx] / z_cnt[idx] as f32 } else { default_z }
            };

            // 1. X-aligned rising curtains (merged along contiguous occupied rows -> 2 tris per span!)
            for cy in 0..ny {
                let y_mid = min_xy.y + (cy as f32 + 0.5) * step_y;
                let mut cx = 0usize;
                while cx < nx {
                    if !occ[cy * nx + cx] {
                        cx += 1;
                        continue;
                    }
                    let run_start = cx;
                    let z_start = cell_z(cx, cy);
                    cx += 1;
                    while cx < nx && occ[cy * nx + cx] && (cell_z(cx, cy) - z_start).abs() < 1.2 {
                        cx += 1;
                    }
                    let run_end = cx;
                    let x0 = min_xy.x + run_start as f32 * step_x;
                    let x1 = min_xy.x + run_end as f32 * step_x;
                    let z0 = cell_z(run_start, cy) + 0.06;
                    let z1 = cell_z(run_end - 1, cy) + 0.06;
                    push_haze_quad(
                        &mut scene.vertices,
                        Vec3::new(x0, y_mid, z0),
                        Vec3::new(x1, y_mid, z1),
                        Vec3::new(x1, y_mid, z1 + CURTAIN_HEIGHT),
                        Vec3::new(x0, y_mid, z0 + CURTAIN_HEIGHT),
                        Vec3::Y,
                        1.0,
                    );
                }
            }

            // 2. Y-aligned rising cross-curtains (merged along contiguous occupied columns)
            for cx in 0..nx {
                let x_mid = min_xy.x + (cx as f32 + 0.5) * step_x;
                let mut cy = 0usize;
                while cy < ny {
                    if !occ[cy * nx + cx] {
                        cy += 1;
                        continue;
                    }
                    let run_start = cy;
                    let z_start = cell_z(cx, cy);
                    cy += 1;
                    while cy < ny && occ[cy * nx + cx] && (cell_z(cx, cy) - z_start).abs() < 1.2 {
                        cy += 1;
                    }
                    let run_end = cy;
                    let y0 = min_xy.y + run_start as f32 * step_y;
                    let y1 = min_xy.y + run_end as f32 * step_y;
                    let z0 = cell_z(cx, run_start) + 0.06;
                    let z1 = cell_z(cx, run_end - 1) + 0.06;
                    push_haze_quad(
                        &mut scene.vertices,
                        Vec3::new(x_mid, y0, z0),
                        Vec3::new(x_mid, y1, z1),
                        Vec3::new(x_mid, y1, z1 + CURTAIN_HEIGHT),
                        Vec3::new(x_mid, y0, z0 + CURTAIN_HEIGHT),
                        Vec3::X,
                        1.0,
                    );
                }
            }

            // 3. Overhead horizontal convective shimmer canopy (greedy merged rectangles)
            //    so looking steeply DOWN from upper catwalks over lava vats also shimmers!
            let mut used = vec![false; total];
            for y in 0..ny {
                for x in 0..nx {
                    if !occ[y * nx + x] || used[y * nx + x] {
                        continue;
                    }
                    let z_ref = cell_z(x, y);
                    let mut w = 1usize;
                    while x + w < nx && occ[y * nx + x + w] && !used[y * nx + x + w] && (cell_z(x + w, y) - z_ref).abs() < 0.8 {
                        w += 1;
                    }
                    let mut h = 1usize;
                    'grow_h: while y + h < ny {
                        for cx in x..(x + w) {
                            let idx = (y + h) * nx + cx;
                            if !occ[idx] || used[idx] || (cell_z(cx, y + h) - z_ref).abs() >= 0.8 {
                                break 'grow_h;
                            }
                        }
                        h += 1;
                    }
                    let mut z_acc = 0.0f32;
                    for cy in y..(y + h) {
                        for cx in x..(x + w) {
                            used[cy * nx + cx] = true;
                            z_acc += cell_z(cx, cy);
                        }
                    }
                    let z_avg = z_acc / (w * h) as f32 + CANOPY_Z_OFFSET;
                    let x0 = min_xy.x + x as f32 * step_x;
                    let x1 = min_xy.x + (x + w) as f32 * step_x;
                    let y0 = min_xy.y + y as f32 * step_y;
                    let y1 = min_xy.y + (y + h) as f32 * step_y;
                    push_haze_quad(
                        &mut scene.vertices,
                        Vec3::new(x0, y0, z_avg),
                        Vec3::new(x1, y0, z_avg),
                        Vec3::new(x1, y1, z_avg),
                        Vec3::new(x0, y1, z_avg),
                        Vec3::Z,
                        0.85,
                    );
                }
            }
        }

        let end = scene.vertices.len() as u32;
        if end <= start {
            continue;
        }
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for v in &scene.vertices[start as usize..end as usize] {
            let p = Vec3::from(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        mirrored.push(false);
        scene.draws.push(DrawData {
            vertices: start..end,
            modern_vertices: None,
            modern_material: None,
            node: src.node,
            sector: src.sector,
            material: haze_mat,
            center: (0.5 * (lo + hi)).to_array(),
            lo: lo.to_array(),
            hi: hi.to_array(),
            plane: None,
            initially_hidden: src.initially_hidden,
            double_sided: true,
            is_flame: false,
            is_cauldron_legacy: false,
            modern_only: true,
            reflection_only: false,
            no_reflection: true,
            diamond_material: None,
        });
    }
}

// =============================================================================
// 2. Fixed Directional Fire Jets (`LaunchAGO(10010)` with `ago_steamfire` ONLY)
// =============================================================================

/// Strictly true ONLY for directional fire-jet textures (`ago_steamfire`),
/// explicitly rejecting white steam (`ago_steam2`) and dark smoke (`ago_blacksmoke`).
#[inline]
pub fn is_fire_jet_texture(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("ago_steamfire") && !p.contains("steam2") && !p.contains("blacksmoke")
}

/// Emits soft rising optical heat-haze distortion billboards enveloping & crowning
/// every active `LaunchAGO(10010)` directional fire jet (`ago_steamfire`, e.g.
/// `ODA_mKnaarFire`, `SET_mTwinBF`, `NIN_m_NewStic`, `Mic_mRayKart`).
///
/// All puffs batch into at most ONE `PosedDraw` using `haze_material`
/// (`FIRE_JET_HEAT_HAZE_LOOK`). Zero allocations when no fire jets are active.
#[allow(clippy::too_many_arguments)]
pub fn fire_jet_heat_haze_draws(
    particles: &[ParticleEffect],
    effect_materials: &HashMap<Ptr, usize>,
    materials: &[MaterialData],
    textures: &[TextureSlot],
    haze_material: usize,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    let start = vertices.len() as u32;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut sum = Vec3::ZERO;
    let mut count = 0u32;

    for p in particles {
        if p.kind != 10010 || p.size <= 0.01 {
            continue;
        }
        let is_fire = p
            .material
            .and_then(|mp| effect_materials.get(&mp).copied())
            .and_then(|mi| materials.get(mi))
            .and_then(|m| m.layers.first())
            .and_then(|l| textures.get(l.texture))
            .is_some_and(|t| is_fire_jet_texture(&t.path));
        if !is_fire {
            continue;
        }

        let t = (p.age / p.lifetime.max(1e-3)).clamp(0.0, 1.0);
        let fade = smoothstep_f32(0.0, 0.16, t) * (1.0 - smoothstep_f32(0.56, 1.0, t));
        if fade <= 0.01 {
            continue;
        }

        // Shift center upward slightly above the roaring flame puff so rising hot air
        // visibly ripples directly over & around the directional fire stream.
        let pos = p.position + Vec3::Z * ((0.32 + 0.62 * t) * p.size);
        let r = p.size * (1.32 + 0.34 * t);
        let a = right * r;
        let mut b = up * r;
        let to_eye = eye - pos;
        if a.cross(b).dot(to_eye) < 0.0 {
            b = -b;
        }
        let n = to_eye.normalize_or(Vec3::Y).to_array();
        // Deterministic per-puff phase offset in `uv1` so adjacent puffs shimmer organically.
        let h = (p.handle as u32).wrapping_mul(2_654_435_761);
        let phase_uv = [
            ((h & 0xffff) as f32) * (1.0 / 65535.0),
            (((h >> 16) & 0xffff) as f32) * (1.0 / 65535.0),
        ];
        let col = [1.0, 1.0, 1.0, fade];
        let mk = |pt: Vec3, uv0: [f32; 2]| Vertex {
            position: pt.to_array(),
            color: col,
            uv0,
            uv1: phase_uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n,
        };
        let tl = pos - a + b;
        let tr = pos + a + b;
        let bl = pos - a - b;
        let br = pos + a - b;
        lo = lo.min(tl).min(tr).min(bl).min(br);
        hi = hi.max(tl).max(tr).max(bl).max(br);
        sum += pos;
        count += 1;

        let vtl = mk(tl, [0.0, 0.0]);
        let vtr = mk(tr, [1.0, 0.0]);
        let vbl = mk(bl, [0.0, 1.0]);
        let vbr = mk(br, [1.0, 1.0]);
        vertices.extend([vtl, vbl, vbr, vtl, vbr, vtr]);
    }

    let end = vertices.len() as u32;
    if end > start && count > 0 {
        draws.push(PosedDraw {
            material: haze_material,
            vertices: start..end,
            center: sum / count as f32,
            lo,
            hi,
            force_double_sided: true,
            rt_index: None,
        });
    }
}

// =============================================================================
// 3. Shock Rocket Exhaust Plumes (Docked / Idle / Aiming / Flying / Cutscene)
// =============================================================================

/// Smooth closed teardrop radius profile (`s in [0..1]`): starts at `0`, flares quickly
/// right behind the exhaust bell (`s ≈ 0.25..0.38`), and tapers smoothly to a rounded tip.
#[inline]
fn plume_radius(s: f32, r_max: f32) -> f32 {
    if s <= 0.0 || s >= 1.0 {
        return 0.0;
    }
    r_max * (s * PI).sin().powf(0.65) * (1.0 - 0.32 * s)
}

/// Appends a smooth closed 3D aerodynamic exhaust heat-haze teardrop sheath oriented along
/// local `+Y` (`y_start` at exhaust lip -> `y_end` at trailing tip), transformed by
/// `xform` (position) and `nrm_xform` (inverse-transpose normal matrix).
///
/// Outward CCW winding with smooth analytical normals so `crystal.wgsl` Mode 8 (`mode = 1`)
/// fades distortion cleanly to 0 along the entire 360-degree silhouette from ANY camera angle!
#[allow(clippy::too_many_arguments)]
pub fn append_rocket_exhaust_plume(
    vertices: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    weights: Option<&mut Vec<Vec<(u8, f32)>>>,
    corners: &mut Vec<(u32, [f32; 2])>,
    bone: u8,
    origin_xz: [f32; 2],
    y_start: f32,
    y_end: f32,
    r_max: f32,
    rad_segs: usize,
    axial_segs: usize,
    xform: Mat4,
    nrm_xform: Mat3,
) {
    let len = (y_end - y_start).max(0.05);
    let mut weights_opt = weights;
    let base_idx = vertices.len() as u32;
    let cols = rad_segs + 1;

    for ai in 0..=axial_segs {
        let s = ai as f32 / axial_segs as f32;
        let y = y_start + len * s;
        let r = plume_radius(s, r_max);
        // Numerical derivative `dr/ds` for exact smooth analytical surface normals at poles & body
        let eps = 0.004;
        let s_lo = (s - eps).max(0.0);
        let s_hi = (s + eps).min(1.0);
        let dr_ds = (plume_radius(s_hi, r_max) - plume_radius(s_lo, r_max)) / (s_hi - s_lo).max(1e-5);

        for ri in 0..=rad_segs {
            let u = ri as f32 / rad_segs as f32;
            let theta = u * TAU;
            let (st, ct) = theta.sin_cos();
            let p_local = Vec3::new(origin_xz[0] + r * st, y, origin_xz[1] + r * ct);
            let n_local = if ai == 0 {
                Vec3::NEG_Y
            } else if ai == axial_segs {
                Vec3::Y
            } else {
                Vec3::new(len * st, -dr_ds, len * ct).normalize_or(Vec3::new(st, 0.0, ct))
            };
            vertices.push(xform.transform_point3(p_local));
            normals.push((nrm_xform * n_local).normalize_or(Vec3::Z));
            if let Some(ws) = weights_opt.as_deref_mut() {
                ws.push(vec![(bone, 1.0)]);
            }
        }
    }

    for ai in 0..axial_segs {
        let v0 = ai as f32 / axial_segs as f32;
        let v1 = (ai + 1) as f32 / axial_segs as f32;
        let row0 = base_idx + (ai * cols) as u32;
        let row1 = base_idx + ((ai + 1) * cols) as u32;
        for ri in 0..rad_segs {
            let u0 = ri as f32 / rad_segs as f32;
            let u1 = (ri + 1) as f32 / rad_segs as f32;
            let i00 = row0 + ri as u32;
            let i01 = row0 + (ri + 1) as u32;
            let i10 = row1 + ri as u32;
            let i11 = row1 + (ri + 1) as u32;
            // Skip degenerate pole triangles on the first/last ring cleanly.
            if ai > 0 {
                corners.push((i00, [u0, v0]));
                corners.push((i01, [u1, v0]));
                corners.push((i11, [u1, v1]));
            }
            if ai + 1 < axial_segs {
                corners.push((i00, [u0, v0]));
                corners.push((i11, [u1, v1]));
                corners.push((i10, [u0, v1]));
            }
        }
    }
}

/// Emits a dynamic high-velocity trailing afterburner heat-haze wake cone behind
/// an actively flying Shock Rocket (`YAM_Poing.rule[4]`), extending further and
/// shimmering stronger when `boosting` is active!
///
/// Emits optical heat-haze distortion directly behind an active Shock Rocket in BOTH
/// **Aiming mode (`YAM_Poing.rule[6]`)** and **Flight / Boost mode (`YAM_Poing.rule[4]`)**:
///
/// - **Camera-facing convective exhaust puffs (`puff_material`, `mode = 2`, `cull = false`):**
///   Placed strictly between the rear exhaust bell (`y = +0.50`) and `y = +1.35..1.55`
///   (safely in front of the rear aiming/chase camera at local `(0, +2.0, +0.5)` so they
///   never clip the lens or suffer grazing-angle silhouette dropoff!). In Aiming mode, hot
///   air gently rises in world `+Z` right out of the primed nozzle & 3 booster pods; in
///   Flying/Boost mode, faster stronger ripples stream straight aft.
/// - **Aerodynamic axial wake sheath (`plume_material`, `mode = 1`, `cull = true`):**
///   Adds crisp 3D depth volume from oblique and side-on views (clamped clear of the chase
///   camera at `y = +2.0` so the camera is never trapped inside a back-face culled cone).
#[allow(clippy::too_many_arguments)]
pub fn rocket_exhaust_haze_draws(
    rocket_transform: Mat4,
    state: ShockRocketState,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    plume_material: usize,
    puff_material: usize,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    let (boosting, is_aiming) = match state {
        ShockRocketState::Aiming => (false, true),
        ShockRocketState::Flying { boosting } => (boosting, false),
    };

    // 1. Camera-facing convective puffs directly behind the main exhaust bell & 3 booster pods.
    //    Guarantees unmistakable, angle-independent thermal shimmer from the rear Aiming camera!
    let puff_start = vertices.len() as u32;
    let mut plo = Vec3::splat(f32::INFINITY);
    let mut phi = Vec3::splat(f32::NEG_INFINITY);
    let mut psum = Vec3::ZERO;
    let mut pcount = 0u32;

    let mut push_puff = |world_pos: Vec3, radius: f32, alpha: f32, phase: [f32; 2]| {
        // Keep every puff safely in front of the eye so it never clips the near plane.
        let to_eye = eye - world_pos;
        if to_eye.length_squared() < 0.35 * 0.35 {
            return;
        }
        let a = right * radius;
        let mut b = up * radius;
        if a.cross(b).dot(to_eye) < 0.0 {
            b = -b;
        }
        let n = to_eye.normalize_or(Vec3::Y).to_array();
        let col = [1.0, 1.0, 1.0, alpha];
        let mk = |pt: Vec3, uv0: [f32; 2]| Vertex {
            position: pt.to_array(),
            color: col,
            uv0,
            uv1: phase,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n,
        };
        let tl = world_pos - a + b;
        let tr = world_pos + a + b;
        let bl = world_pos - a - b;
        let br = world_pos + a - b;
        plo = plo.min(tl).min(tr).min(bl).min(br);
        phi = phi.max(tl).max(tr).max(bl).max(br);
        psum += world_pos;
        pcount += 1;
        let vtl = mk(tl, [0.0, 0.0]);
        let vtr = mk(tr, [1.0, 0.0]);
        let vbl = mk(bl, [0.0, 1.0]);
        let vbr = mk(br, [1.0, 1.0]);
        vertices.extend([vtl, vbl, vbr, vtl, vbr, vtr]);
    };

    if is_aiming {
        // Core nozzle idling convective column rising gently off the glowing rear bell
        // (`local y = +0.52..+1.26`, always cleanly in front of the camera at `y = +2.0`).
        const AIM_PUFFS: [(f32, f32, f32, f32, [f32; 2]); 4] = [
            (0.52, 0.03, 0.44, 1.10, [0.13, 0.27]),
            (0.76, 0.09, 0.52, 1.00, [0.47, 0.61]),
            (1.00, 0.17, 0.58, 0.85, [0.79, 0.19]),
            (1.24, 0.27, 0.62, 0.64, [0.31, 0.83]),
        ];
        for (ly, lift_z, radius, alpha, phase) in AIM_PUFFS {
            let p = rocket_transform.transform_point3(Vec3::new(0.0, ly, 0.027)) + Vec3::Z * lift_z;
            push_puff(p, radius, alpha, phase);
        }
        // Subtle heat shimmer right behind the 3 outer booster micro-nozzles (top, lower-left, lower-right)
        for k in 0..3 {
            let deg = [0.0f32, 120.0, -120.0][k];
            let (sd, cd) = deg.to_radians().sin_cos();
            let pod_pt = Vec3::new(0.24 * sd, 0.56, 0.027 + 0.24 * cd);
            let p = rocket_transform.transform_point3(pod_pt) + Vec3::Z * 0.06;
            push_puff(p, 0.26, 0.72, [0.21 + k as f32 * 0.29, 0.53 + k as f32 * 0.17]);
        }
    } else {
        // Active flight / afterburner boost exhaust stream trailing aft behind the rocket.
        let r_scale = if boosting { 1.28 } else { 1.0 };
        let a_scale = if boosting { 1.32 } else { 1.05 };
        const FLIGHT_PUFFS: [(f32, f32, f32, [f32; 2]); 5] = [
            (0.52, 0.44, 1.15, [0.11, 0.37]),
            (0.78, 0.52, 1.05, [0.43, 0.71]),
            (1.04, 0.58, 0.90, [0.73, 0.23]),
            (1.30, 0.62, 0.72, [0.29, 0.89]),
            (1.54, 0.64, 0.50, [0.61, 0.41]),
        ];
        for (ly, radius, alpha, phase) in FLIGHT_PUFFS {
            let p = rocket_transform.transform_point3(Vec3::new(0.0, ly, 0.027));
            push_puff(p, radius * r_scale, alpha * a_scale, phase);
        }
    }

    let puff_end = vertices.len() as u32;
    if puff_end > puff_start && pcount > 0 {
        draws.push(PosedDraw {
            material: puff_material,
            vertices: puff_start..puff_end,
            center: psum / pcount as f32,
            lo: plo,
            hi: phi,
            force_double_sided: true,
            rt_index: None,
        });
    }

    // 2. Smooth closed 3D aerodynamic exhaust wake sheath (kept strictly in front of the
    //    `y = +2.0` chase camera during flight/boost so it never gets back-face culled!).
    if !is_aiming {
        let mut pts = Vec::with_capacity(140);
        let mut nrms = Vec::with_capacity(140);
        let mut corners = Vec::with_capacity(600);
        let nrm_xform = Mat3::from_mat4(rocket_transform).inverse().transpose();
        let y_end = if boosting { 1.85 } else { 1.68 };
        let r_max = if boosting { 0.48 } else { 0.36 };
        let intensity = if boosting { 1.35 } else { 0.96 };

        append_rocket_exhaust_plume(
            &mut pts,
            &mut nrms,
            None,
            &mut corners,
            0,
            [0.0, 0.027],
            0.46,
            y_end,
            r_max,
            14,
            9,
            rocket_transform,
            nrm_xform,
        );
        if !corners.is_empty() {
            let start = vertices.len() as u32;
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            let col = [1.0, 1.0, 1.0, intensity];
            for &(vi, uv) in &corners {
                let p = pts[vi as usize];
                let n = nrms[vi as usize];
                lo = lo.min(p);
                hi = hi.max(p);
                vertices.push(Vertex {
                    position: p.to_array(),
                    color: col,
                    uv0: uv,
                    uv1: uv,
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: n.to_array(),
                });
            }
            let end = vertices.len() as u32;
            draws.push(PosedDraw {
                material: plume_material,
                vertices: start..end,
                center: 0.5 * (lo + hi),
                lo,
                hi,
                force_double_sided: false,
                rt_index: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3_data::level::geometry::StaticGeometry;
    use r3_data::level::Level;

    #[test]
    fn fire_jet_texture_filter_accepts_only_steamfire() {
        assert!(is_fire_jet_texture("sfx/ago_steamfire.gf"));
        assert!(is_fire_jet_texture("SFX/AGO_SteamFire.GF"));
        assert!(!is_fire_jet_texture("sfx/ago_steam2.gf"));
        assert!(!is_fire_jet_texture("sfx/ago_blacksmoke_mul_effect.gf"));
        assert!(!is_fire_jet_texture("factory/fac_red.gf"));
    }

    #[test]
    fn fire_jet_haze_emits_only_for_steamfire_particles() {
        let mut textures = Vec::new();
        let mk_tex = |path: &str| TextureSlot {
            path: path.into(),
            source: None,
            data: TextureData::from_images(vec![Image { width: 1, height: 1, rgba: vec![255; 4] }]).unwrap(),
            transparent: false,
            light: false,
        };
        textures.push(mk_tex("sfx/ago_steamfire.gf"));
        textures.push(mk_tex("sfx/ago_steam2.gf"));
        textures.push(mk_tex("sfx/ago_blacksmoke_mul_effect.gf"));
        let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
        let mk_mat = |t: usize| MaterialData {
            layers: vec![LayerData { texture: t, wrap, scroll: [0.0; 2], sphere_map: false }],
            layer0_op: 2,
            operation: 0,
            additive: false,
            weighted: false,
            cull: false,
            animation: Vec::new(),
            skin_textures: Vec::new(),
            skin_layer1: Vec::new(),
            modern: None,
            receives_shadow: false,
            source: None,
            sector_fog: SectorFogOverride::Inherit,
            glitch_wall: false,
        };
        let materials = vec![mk_mat(0), mk_mat(1), mk_mat(2)];
        use r3_data::level::memory::FileId;
        let p_fire = Ptr { file: FileId::Lvl, offset: 0x10 };
        let p_steam = Ptr { file: FileId::Lvl, offset: 0x20 };
        let p_smoke = Ptr { file: FileId::Lvl, offset: 0x30 };
        let effect_materials = HashMap::from([(p_fire, 0), (p_steam, 1), (p_smoke, 2)]);

        let mk_p = |handle: i32, kind: i32, mat: Ptr| ParticleEffect {
            handle,
            kind,
            position: Vec3::new(1.0, 2.0, 3.0),
            velocity: Vec3::X * 5.0,
            material: Some(mat),
            size: 1.2,
            age: 0.3,
            total_age: 0.3,
            lifetime: 1.0,
            color: [1.0; 4],
            persistent: false,
        };
        let particles = vec![
            mk_p(1, 10010, p_fire),
            mk_p(2, 10010, p_steam),
            mk_p(3, 10010, p_smoke),
            mk_p(4, 7008, p_fire),
        ];

        let mut verts = Vec::new();
        let mut draws = Vec::new();
        fire_jet_heat_haze_draws(
            &particles,
            &effect_materials,
            &materials,
            &textures,
            99,
            Vec3::new(1.0, -4.0, 3.5),
            Vec3::X,
            Vec3::Z,
            &mut verts,
            &mut draws,
        );
        assert_eq!(draws.len(), 1, "all active ago_steamfire puffs must batch into 1 draw");
        assert_eq!(draws[0].material, 99);
        assert_eq!(verts.len(), 6, "strictly 1 puff (6 verts) for ago_steamfire; steam/smoke/non-10010 excluded");
        assert!(draws[0].center.z > 3.3, "fire-jet heat haze must rise slightly above flame center");
    }

    #[test]
    fn rocket_exhaust_haze_covers_aiming_and_flight_cleanly_in_front_of_chase_camera() {
        // Aiming / chase camera sits at local (0, +2.0, +0.5) per `macro@fix:0x0f9030`.
        let eye = Vec3::new(0.0, 2.0, 0.5);
        let right = Vec3::X;
        let up = Vec3::Z;

        // 1. Aiming mode: emits camera-facing convective puffs cleanly behind the nozzle & 3 pods,
        //    strictly in front of the `y = +2.0` camera so nothing clips or backface-culls.
        let mut verts_aim = Vec::new();
        let mut draws_aim = Vec::new();
        rocket_exhaust_haze_draws(Mat4::IDENTITY, ShockRocketState::Aiming, eye, right, up, 7, 8, &mut verts_aim, &mut draws_aim);
        assert_eq!(draws_aim.len(), 1, "Aiming mode must emit convective exhaust puffs in 1 draw");
        assert_eq!(draws_aim[0].material, 8);
        assert_eq!(verts_aim.len(), 7 * 6, "4 core + 3 booster-pod aiming puffs = 7 quads");
        assert!(draws_aim[0].lo.y >= 0.45 && draws_aim[0].hi.y < 1.85, "aiming haze must sit strictly behind nozzle and in front of y=2.0 camera");

        // 2. Flying & Boosting modes: emits BOTH camera-facing puffs AND sleek axial wake sheath.
        let mut verts_fly = Vec::new();
        let mut draws_fly = Vec::new();
        rocket_exhaust_haze_draws(Mat4::IDENTITY, ShockRocketState::Flying { boosting: false }, eye, right, up, 7, 8, &mut verts_fly, &mut draws_fly);
        assert_eq!(draws_fly.len(), 2, "Flying mode must emit convective puffs + axial sheath");
        assert!(draws_fly[1].lo.y >= 0.44 && draws_fly[1].hi.y < 1.95, "flight wake must stay clear of y=2.0 chase camera");
        for v in &verts_fly {
            let n = Vec3::from(v.normal);
            assert!((n.length() - 1.0).abs() < 1e-3 && n.is_finite(), "normal must be finite unit vec: {n:?}");
        }

        let mut verts_boost = Vec::new();
        let mut draws_boost = Vec::new();
        rocket_exhaust_haze_draws(Mat4::IDENTITY, ShockRocketState::Flying { boosting: true }, eye, right, up, 7, 8, &mut verts_boost, &mut draws_boost);
        assert_eq!(draws_boost.len(), 2);
        assert!(draws_boost[1].hi.y > draws_fly[1].hi.y + 0.1, "boosted wake must extend further aft");
    }

    #[test]
    fn factory_lava_heat_haze_builds_lean_curtains_and_pours_across_all_factory_levels() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };

        for name in ["fact_22", "fact_34", "fact_40", "fact_50", "fact_55"] {
            let lvl = Level::load(&dir, name).unwrap();
            let geo = StaticGeometry::read(&lvl).unwrap();
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            let mut mirrored = vec![false; scene.draws.len()];
            let before = scene.draws.len();
            build_lava_heat_haze(&mut scene, &mut mirrored);
            let added = &scene.draws[before..];
            assert!(!added.is_empty(), "{name} must synthesize lava heat-haze draws");
            let total_tris: usize = added.iter().map(|d| d.vertices.len() / 3).sum();
            assert!(
                total_tris >= 10 && total_tris <= 650,
                "{name} lava heat-haze tri count should be rich yet lean (got {total_tris})"
            );
            for d in added {
                assert!(d.modern_only && d.double_sided && d.no_reflection);
                assert!(matches!(scene.materials[d.material].modern, Some(ModernLook::HeatHaze(h)) if h.mode == 0));
                for v in &scene.vertices[d.vertices.start as usize..d.vertices.end as usize] {
                    assert!(Vec3::from(v.position).is_finite());
                    let n = Vec3::from(v.normal);
                    assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3);
                }
            }
            if name == "fact_55" {
                let pour_haze = added.iter().filter(|d| d.hi[2] - d.lo[2] > 10.0).count();
                assert_eq!(pour_haze, 5, "Fact_55 must emit heat-haze ribbons for all 5 pouring lava streams");
            }
        }
    }
}
