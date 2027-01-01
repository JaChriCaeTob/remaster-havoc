//! Full Teensie Highway Static & SPO Track Rework (`sk8_00`, `Sk8_10`, `Sk8_20`):
//! upgrades EVERY static/SPO Teensie Highway track ribbon (`sk8_way.gf`, `sk8_way2.gf`,
//! `sk8_wayb1.gf`, `sk8_wayd2.gf`, `sk8_waye2.gf`) AND all 5 giant 25-meter circular
//! disco portal rings (`Sk8_10` `n184/n197/n220/n241`, `Sk8_20` `n342`) to match the
//! lightweight brushed titanium-silver & champagne-gold hover-rail + real-time screen-space
//! refractive hard-light laser bridge architecture of `sk8_plank`!
//!
//! Architecture & Guarantees:
//! - **Coplanar Twin Deduplication:** Ubisoft doubles several highway ribbons with a
//!   coplanar backing draw (`sk8_wayb1.gf`, `sk8_way2.gf`). Each coplanar twin cluster
//!   selects the highest-priority neon track color as primary and sets `modern_vertices =
//!   Some(0..0)` on its coplanar duplicate so ONLY one metal frame & refractive laser deck
//!   renders (leaving original `d.vertices` 100% untouched for Classic 2003 `F1` & Original
//!   Models `M`!).
//! - **Part A (Opaque Hover-Rail Frame):** Attached to the primary draw via `d.modern_vertices`
//!   + `d.modern_material`, sharing `sk8_plank`'s exact 1024px brushed titanium-silver &
//!   champagne-gold PBR atlas with ZERO duplicate texture uploads. Every closed solid sub-part
//!   (rails, end tie-bars, pyramidal chamfered emitter nozzles, circular outer/inner rings,
//!   radial emitter pods) is strictly watertight (`vol6 > 0`) with `0` flipped normals!
//! - **Part B (Open-Center Double-Sided Refractive Laser Deck):** Appended as a companion
//!   `modern_only: true` draw sharing the exact same `node`, `sector`, `lo`, `hi`, `center`
//!   (so SPO moving planks in `Sk8_10` move in lockstep!) and Stage 3
//!   `crystal.wgsl::shade_sk8_laser_deck` material with per-track disco color tinting
//!   (golden-amber, electric rose-magenta, electric sapphire-cyan) and 1:1 emitter-to-rung
//!   alignment!

use std::f32::consts::TAU;

use glam::Vec3;

use super::level::{DrawData, LevelSceneData, Vertex};
use super::sk8_plank::{get_or_register_sk8_frame_material, get_or_register_sk8_laser_material};

/// Target spacing (meters) between transverse laser rungs and paired inward emitter nozzles.
/// Keeps every level strictly lean (`< 65_000` tris) while maintaining crisp 1:1 alignment
/// between every glowing laser beam and its machined emitter aperture.
const TARGET_RUNG_SPACING: f32 = 2.40;

/// Maximum single rail segment length before inserting a UV ping-pong station (keeps
/// brushed-titanium metallic grain crisp across 180–240 m straightaway tracks without
/// adding redundant triangles).
const MAX_UV_SEG_LEN: f32 = 64.0;

/// Angular resolution for the 5 giant 25 m circular disco portal rings.
const RING_SEGS: usize = 48;

/// Number of radial laser spokes & paired inner/outer emitter pods on each portal ring.
const RING_SPOKES: usize = 24;

/// 8-point sleek chamfered hover-rail cross-section `(s_out, z)` matching `sk8_plank.obj`:
/// - `s_out`: offset perpendicular to track edge (`< 0` inward toward laser deck, `> 0` outward)
/// - `z`: offset along track upward normal (`0.0` flush with original riding height!)
/// Ordered clockwise in `(s_out, z)` so sweeping along `+T` yields strictly outward CCW faces.
const RAIL_PROFILE: [(f32, f32); 8] = [
    (-0.120, -0.013), // 0: inner-top gold bevel bottom
    (-0.098, 0.000),  // 1: inner-top riding lip (flush Z = 0!)
    (0.002, 0.000),   // 2: outer-top riding lip (flush Z = 0!)
    (0.045, -0.022),  // 3: outer-top champagne-gold chamfer corner
    (0.036, -0.062),  // 4: outer upper cheek bottom
    (-0.028, -0.135), // 5: aerodynamic tapered hover-keel bottom
    (-0.096, -0.104), // 6: inner lower cheek bottom
    (-0.120, -0.042), // 7: inner recessed dark-slate emitter channel bottom
];

/// Exact atlas V bands (`sk8_plank_albedo.png` / `sk8_plank_pbr.png`) for each of the 8
/// rail perimeter faces `(i -> (i + 1) % 8)`:
///   0->1: inner champagne-gold bevel
///   1->2: top brushed titanium riding surface
///   2->3: outer champagne-gold bevel
///   3->4: outer champagne-gold accent trim
///   4->5: outer lower brushed titanium cheek
///   5->6: bottom brushed titanium keel
///   6->7: inner lower brushed titanium cheek
///   7->0: recessed dark-slate inner emitter channel
const RAIL_FACE_V: [(f32, f32); 8] = [
    (0.984, 0.980), // 0->1: champagne gold
    (0.976, 0.958), // 1->2: brushed titanium silver
    (0.953, 0.942), // 2->3: champagne gold
    (0.940, 0.934), // 3->4: champagne gold trim
    (0.928, 0.912), // 4->5: brushed titanium silver
    (0.906, 0.894), // 5->6: brushed titanium silver
    (0.888, 0.878), // 6->7: brushed titanium silver
    (0.874, 0.870), // 7->0: dark slate emitter channel
];

/// Clean UV patches inside `sk8_plank_albedo.png` / `sk8_plank_pbr.png` (staying strictly
/// inside `[0.04..0.96]` since the shared atlas uses clamped wrapping).
const UV_SILVER_V: (f32, f32) = (0.958, 0.976);
const UV_GOLD_V: (f32, f32) = (0.942, 0.953);
const UV_SLATE_V: (f32, f32) = (0.870, 0.874);
/// Incandescent golden rectangular emitter aperture (`emissive = 255` in `sk8_plank_albedo.png`).
const UV_EMITTER_U: (f32, f32) = (0.532, 0.572);
const UV_EMITTER_V: (f32, f32) = (0.237, 0.249);

/// Returns `(dedup_priority, laser_tint_rgba)` when `path` identifies a Teensie Highway
/// static/SPO track texture, or `None` otherwise.
pub(crate) fn track_texture_palette(path: &str) -> Option<(u8, [f32; 4])> {
    let norm = path.to_ascii_lowercase().replace('\\', "/");
    let file = norm.rsplit('/').next().unwrap_or(&norm);
    match file {
        // Electric disco rose-magenta neon track (`sk8_00` & `Sk8_20`)
        "sk8_wayd2.gf" | "sk8_wayd2.tga" => Some((5, [1.0, 0.36, 0.88, 1.0])),
        // Electric sapphire-cyan neon track (`sk8_00`)
        "sk8_waye2.gf" | "sk8_waye2.tga" => Some((4, [0.32, 0.72, 1.0, 1.0])),
        // Golden-amber primary track (`Sk8_10` ribbons, SPO moving planks & portal rings)
        "sk8_way.gf" | "sk8_way.tga" => Some((3, [1.0, 1.0, 1.0, 1.0])),
        // Golden-amber/coral track & `Sk8_20` portal ring (`Sk8_10` solo `n245`, `Sk8_20` `n342`)
        "sk8_way2.gf" | "sk8_way2.tga" => Some((2, [1.0, 1.0, 1.0, 1.0])),
        // Silver-white coplanar backing ribbon (`sk8_00` twins of wayd2/waye2)
        "sk8_wayb1.gf" | "sk8_wayb1.tga" => Some((1, [1.0, 1.0, 1.0, 1.0])),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct TrackQuad {
    l0: Vec3,
    r0: Vec3,
    l1: Vec3,
    r1: Vec3,
}

/// Upgrades all static & SPO Teensie Highway track ribbons and 25 m circular disco portal rings
/// in `sk8_00`, `Sk8_10`, and `Sk8_20` to lightweight brushed titanium & champagne-gold
/// hover-rail frames + double-sided refractive laser bridges matching `sk8_plank`.
pub(crate) fn upgrade_teensie_highway_tracks(scene: &mut LevelSceneData) {
    if !scene.level_name.to_ascii_lowercase().starts_with("sk8_") {
        return;
    }

    // 1. Collect all eligible static/SPO Teensie Highway track draws (skipping degenerate <4-tri draws).
    struct Candidate {
        draw_idx: usize,
        priority: u8,
        tint: [f32; 4],
        lo: Vec3,
        hi: Vec3,
        tri_count: usize,
        initially_hidden: bool,
    }

    let mut candidates: Vec<Candidate> = Vec::new();
    for (draw_idx, d) in scene.draws.iter().enumerate() {
        if d.modern_only
            || d.is_flame
            || d.is_cauldron_legacy
            || d.modern_vertices.is_some()
        {
            continue;
        }
        let tri_count = d.vertices.len() / 3;
        if tri_count < 4 {
            continue;
        }
        let Some(layer0) = scene.materials[d.material].layers.first() else { continue };
        let tex_path = &scene.textures[layer0.texture].path;
        let Some((priority, tint)) = track_texture_palette(tex_path) else { continue };
        candidates.push(Candidate {
            draw_idx,
            priority,
            tint,
            lo: Vec3::from(d.lo),
            hi: Vec3::from(d.hi),
            tri_count,
            initially_hidden: d.initially_hidden,
        });
    }

    if candidates.is_empty() {
        return;
    }

    // 2. Coplanar Twin Deduplication: group draws sharing identical tri_count and matching bounds (<0.6m).
    let n_cand = candidates.len();
    let mut visited = vec![false; n_cand];
    let mut primaries: Vec<(usize, [f32; 4])> = Vec::new();
    let mut suppressed: Vec<usize> = Vec::new();

    for i in 0..n_cand {
        if visited[i] {
            continue;
        }
        visited[i] = true;
        let mut group = vec![i];
        let mut head = 0;
        while head < group.len() {
            let cur = group[head];
            head += 1;
            for j in 0..n_cand {
                if visited[j] {
                    continue;
                }
                let a = &candidates[cur];
                let b = &candidates[j];
                if a.tri_count == b.tri_count
                    && a.initially_hidden == b.initially_hidden
                    && (a.lo - b.lo).abs().max_element() < 0.6
                    && (a.hi - b.hi).abs().max_element() < 0.6
                {
                    visited[j] = true;
                    group.push(j);
                }
            }
        }
        // Pick highest-priority neon track draw as primary (tie-break: lowest draw index).
        let best_pos = *group
            .iter()
            .max_by(|&&a, &&b| {
                candidates[a]
                    .priority
                    .cmp(&candidates[b].priority)
                    .then_with(|| candidates[b].draw_idx.cmp(&candidates[a].draw_idx))
            })
            .unwrap();
        primaries.push((candidates[best_pos].draw_idx, candidates[best_pos].tint));
        for &g in &group {
            if g != best_pos {
                suppressed.push(candidates[g].draw_idx);
            }
        }
    }

    // Register shared GPU materials & texture slots once (zero duplicate uploads vs sk8_plank).
    let frame_mat = get_or_register_sk8_frame_material(scene);
    let laser_mat = get_or_register_sk8_laser_material(scene);

    // Suppress coplanar duplicate backing draws cleanly in Modern mode (Classic `d.vertices` untouched!).
    for dup_idx in suppressed {
        scene.draws[dup_idx].modern_vertices = Some(0..0);
    }

    // 3. Upgrade each primary track ribbon or 25 m circular disco portal ring.
    let mut new_laser_draws: Vec<DrawData> = Vec::new();
    for (draw_idx, tint) in primaries {
        let orig_range = scene.draws[draw_idx].vertices.clone();
        let orig_lo = Vec3::from(scene.draws[draw_idx].lo);
        let orig_hi = Vec3::from(scene.draws[draw_idx].hi);
        let node = scene.draws[draw_idx].node;
        let sector = scene.draws[draw_idx].sector;
        let initially_hidden = scene.draws[draw_idx].initially_hidden;
        let ext = orig_hi - orig_lo;

        let mut frame_verts: Vec<Vertex> = Vec::new();
        let mut laser_verts: Vec<Vertex> = Vec::new();

        let is_portal_ring = ext.x < 1.0 && ext.y > 18.0 && ext.z > 18.0;
        if is_portal_ring {
            let src = &scene.vertices[orig_range.start as usize..orig_range.end as usize];
            build_portal_ring(src, orig_lo, orig_hi, tint, &mut frame_verts, &mut laser_verts);
        } else {
            let src = &scene.vertices[orig_range.start as usize..orig_range.end as usize];
            let strips = extract_track_strips(src);
            for strip in &strips {
                build_track_strip(strip, tint, &mut frame_verts, &mut laser_verts);
            }
        }

        if frame_verts.is_empty() {
            continue;
        }

        // Compute tight finite bounds covering both upgraded frame & laser deck.
        let mut lo = orig_lo;
        let mut hi = orig_hi;
        for v in frame_verts.iter().chain(laser_verts.iter()) {
            let p = Vec3::from(v.position);
            if p.is_finite() {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let center = (lo + hi) * 0.5;

        let f_start = scene.vertices.len() as u32;
        scene.vertices.extend_from_slice(&frame_verts);
        let f_end = scene.vertices.len() as u32;

        let d = &mut scene.draws[draw_idx];
        d.modern_vertices = Some(f_start..f_end);
        d.modern_material = Some(frame_mat);
        d.lo = lo.to_array();
        d.hi = hi.to_array();
        d.center = center.to_array();

        if !laser_verts.is_empty() {
            let l_start = scene.vertices.len() as u32;
            scene.vertices.extend_from_slice(&laser_verts);
            let l_end = scene.vertices.len() as u32;
            new_laser_draws.push(DrawData {
                vertices: l_start..l_end,
                modern_vertices: None,
                modern_material: None,
                node,
                sector,
                material: laser_mat,
                center: center.to_array(),
                lo: lo.to_array(),
                hi: hi.to_array(),
                plane: None,
                initially_hidden,
                double_sided: true,
                is_flame: false,
                is_cauldron_legacy: false,
                modern_only: true,
                reflection_only: false,
                no_reflection: false,
                diamond_material: None,
            });
        }
    }

    scene.draws.extend(new_laser_draws);

    // Refresh `modern_triangles` count in case this runs standalone or after `refine_static_geometry`.
    let mut modern_tris = 0usize;
    for d in &scene.draws {
        if d.is_flame || d.is_cauldron_legacy {
            continue;
        }
        let range = d.modern_vertices.as_ref().unwrap_or(&d.vertices);
        modern_tris += range.len() / 3;
    }
    scene.modern_triangles = modern_tris.max(scene.triangles);
}

#[inline]
fn make_vert(pos: Vec3, normal: Vec3, uv0: [f32; 2], color: [f32; 4], wind: [f32; 4]) -> Vertex {
    Vertex {
        position: pos.to_array(),
        color,
        uv0,
        uv1: uv0,
        weights: [1.0, 0.0],
        wind,
        normal: normal.to_array(),
    }
}

/// Emits one flat-shaded triangle `(a, b, c)` with exact outward CCW normal.
#[inline]
fn push_tri(
    out: &mut Vec<Vertex>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    uva: [f32; 2],
    uvb: [f32; 2],
    uvc: [f32; 2],
    color: [f32; 4],
    wind: [f32; 4],
) {
    let cross = (b - a).cross(c - a);
    let len2 = cross.length_squared();
    if !len2.is_finite() || len2 < 1e-12 {
        return;
    }
    let n = cross * (1.0 / len2.sqrt());
    out.push(make_vert(a, n, uva, color, wind));
    out.push(make_vert(b, n, uvb, color, wind));
    out.push(make_vert(c, n, uvc, color, wind));
}

/// Emits one flat-shaded quad `(a, b, c, d)` split along `(a, c)`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn push_quad(
    out: &mut Vec<Vertex>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
    uva: [f32; 2],
    uvb: [f32; 2],
    uvc: [f32; 2],
    uvd: [f32; 2],
    color: [f32; 4],
    wind: [f32; 4],
) {
    push_tri(out, a, b, c, uva, uvb, uvc, color, wind);
    push_tri(out, a, c, d, uva, uvc, uvd, color, wind);
}

/// Triangle-wave ping-pong U coordinate inside `[0.04..0.96]` every `16 m` of arc length so
/// clamped 1024 px brushed-metal textures never hit the atlas margin or show UV seams.
#[inline]
fn ping_pong_u(arc_m: f32) -> f32 {
    let period = 16.0;
    let phase = (arc_m / period).rem_euclid(2.0);
    let t = if phase <= 1.0 { phase } else { 2.0 - phase };
    0.04 + 0.92 * t
}

/// Extracts independent welded polylines `[(L_0, R_0), ..., (L_n, R_n)]` from a static/SPO
/// track ribbon's triangles, cleanly handling both consecutive and interleaved multi-lane quads.
fn extract_track_strips(src: &[Vertex]) -> Vec<Vec<(Vec3, Vec3)>> {
    let tri_count = src.len() / 3;
    if tri_count < 2 {
        return Vec::new();
    }

    // 1. Pair triangles sharing 2 vertices into quads (fast consecutive check + fallback scan).
    let mut paired = vec![false; tri_count];
    let mut quads: Vec<TrackQuad> = Vec::with_capacity(tri_count / 2);

    let shared_verts = |ti: usize, tj: usize| -> usize {
        let mut cnt = 0usize;
        for a in 0..3 {
            let pa = Vec3::from(src[ti * 3 + a].position);
            for b in 0..3 {
                let pb = Vec3::from(src[tj * 3 + b].position);
                if pa.distance_squared(pb) < 1e-4 {
                    cnt += 1;
                    break;
                }
            }
        }
        cnt
    };

    for i in 0..tri_count {
        if paired[i] {
            continue;
        }
        let mate = if i + 1 < tri_count && !paired[i + 1] && shared_verts(i, i + 1) >= 2 {
            Some(i + 1)
        } else {
            ((i + 1)..tri_count).find(|&j| !paired[j] && shared_verts(i, j) >= 2)
        };
        let Some(j) = mate else { continue };
        paired[i] = true;
        paired[j] = true;

        // Collect 4 unique corners split by v < 0.5 (left edge) vs v >= 0.5 (right edge).
        let mut v0_pts: Vec<(Vec3, f32)> = Vec::with_capacity(2);
        let mut v1_pts: Vec<(Vec3, f32)> = Vec::with_capacity(2);
        for &ti in &[i, j] {
            for k in 0..3 {
                let v = src[ti * 3 + k];
                let p = Vec3::from(v.position);
                if !p.is_finite() {
                    continue;
                }
                let dst = if v.uv0[1] < 0.5 { &mut v0_pts } else { &mut v1_pts };
                if !dst.iter().any(|&(q, _)| q.distance_squared(p) < 1e-4) {
                    dst.push((p, v.uv0[0]));
                }
            }
        }
        if v0_pts.len() != 2 || v1_pts.len() != 2 {
            continue;
        }
        v0_pts.sort_by(|a, b| a.1.total_cmp(&b.1));
        v1_pts.sort_by(|a, b| a.1.total_cmp(&b.1));

        let (mut l0, mut l1) = (v0_pts[0].0, v0_pts[1].0);
        let (mut r0, mut r1) = (v1_pts[0].0, v1_pts[1].0);
        // Reject degenerate zero-width or zero-length quads.
        if l0.distance(r0) < 0.25 || l1.distance(r1) < 0.25 {
            continue;
        }
        let m0 = (l0 + r0) * 0.5;
        let m1 = (l1 + r1) * 0.5;
        if m0.distance(m1) < 0.05 {
            continue;
        }
        // Enforce consistent upward normal: `(R - L) x fwd` points `+Z`.
        let fwd = m1 - m0;
        let across = r0 - l0;
        if across.cross(fwd).z < 0.0 {
            std::mem::swap(&mut l0, &mut r0);
            std::mem::swap(&mut l1, &mut r1);
        }
        quads.push(TrackQuad { l0, r0, l1, r1 });
    }

    if quads.is_empty() {
        return Vec::new();
    }

    // 2. Geometrically weld consecutive quads `(l1, r1) == (l0, r0)` within 0.08 m into chains.
    let n = quads.len();
    let mut next: Vec<Option<usize>> = vec![None; n];
    let mut prev: Vec<Option<usize>> = vec![None; n];
    const WELD_TOL: f32 = 0.08;

    for i in 0..n {
        let mut best_j = None;
        let mut best_d = WELD_TOL;
        for j in 0..n {
            if i == j || prev[j].is_some() {
                continue;
            }
            let d = quads[i].l1.distance(quads[j].l0).max(quads[i].r1.distance(quads[j].r0));
            if d < best_d {
                best_d = d;
                best_j = Some(j);
            }
        }
        if let Some(j) = best_j {
            next[i] = Some(j);
            prev[j] = Some(i);
        }
    }

    // 3. Walk each maximal chain from head to tail, then simplify collinear interior joints
    //    and subdivide ultra-long straight runs (> 64 m) for crisp UV ping-ponging.
    let mut used = vec![false; n];
    let mut strips: Vec<Vec<(Vec3, Vec3)>> = Vec::new();

    for start in 0..n {
        if prev[start].is_some() || used[start] {
            continue;
        }
        let mut raw: Vec<(Vec3, Vec3)> = Vec::new();
        let mut cur = Some(start);
        while let Some(idx) = cur {
            if used[idx] {
                break;
            }
            used[idx] = true;
            if raw.is_empty() {
                raw.push((quads[idx].l0, quads[idx].r0));
            }
            raw.push((quads[idx].l1, quads[idx].r1));
            cur = next[idx];
        }
        if raw.len() >= 2 {
            strips.push(simplify_and_refine_strip(&raw));
        }
    }
    // Catch any cyclic fallback chains (defensive).
    for start in 0..n {
        if used[start] {
            continue;
        }
        let mut raw: Vec<(Vec3, Vec3)> = Vec::new();
        let mut cur = Some(start);
        while let Some(idx) = cur {
            if used[idx] {
                break;
            }
            used[idx] = true;
            if raw.is_empty() {
                raw.push((quads[idx].l0, quads[idx].r0));
            }
            raw.push((quads[idx].l1, quads[idx].r1));
            cur = next[idx];
        }
        if raw.len() >= 2 {
            strips.push(simplify_and_refine_strip(&raw));
        }
    }

    strips
}

/// Drops redundant collinear interior joints (`< 0.25°` bend on both edges) so flat straight
/// rails stay razor-clean and lean, then subdivides any segment longer than `MAX_UV_SEG_LEN`.
fn simplify_and_refine_strip(raw: &[(Vec3, Vec3)]) -> Vec<(Vec3, Vec3)> {
    let mut kept: Vec<(Vec3, Vec3)> = Vec::with_capacity(raw.len());
    kept.push(raw[0]);
    for k in 1..(raw.len() - 1) {
        let (p0l, p0r) = *kept.last().unwrap();
        let (p1l, p1r) = raw[k];
        let (p2l, p2r) = raw[k + 1];
        let d1l = (p1l - p0l).normalize_or(Vec3::X);
        let d2l = (p2l - p1l).normalize_or(Vec3::X);
        let d1r = (p1r - p0r).normalize_or(Vec3::X);
        let d2r = (p2r - p1r).normalize_or(Vec3::X);
        // cos(0.25 deg) ≈ 0.9999905
        let bent = d1l.dot(d2l) < 0.99998 || d1r.dot(d2r) < 0.99998;
        let bank_change = ((p1l.z - p1r.z) - 0.5 * ((p0l.z - p0r.z) + (p2l.z - p2r.z))).abs() > 0.005;
        if bent || bank_change {
            kept.push((p1l, p1r));
        }
    }
    kept.push(*raw.last().unwrap());

    // Subdivide segments longer than `MAX_UV_SEG_LEN` for crisp brushed-metal UV ping-ponging.
    let mut refined: Vec<(Vec3, Vec3)> = Vec::with_capacity(kept.len() + 2);
    refined.push(kept[0]);
    for w in kept.windows(2) {
        let (l0, r0) = w[0];
        let (l1, r1) = w[1];
        let seg_len = ((l0 + r0) * 0.5).distance((l1 + r1) * 0.5);
        let steps = ((seg_len / MAX_UV_SEG_LEN).ceil() as usize).max(1);
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            refined.push((l0.lerp(l1, t), r0.lerp(r1, t)));
        }
    }
    refined
}

#[derive(Clone, Copy)]
struct StationFrame {
    l: Vec3,
    r: Vec3,
    /// Unit forward vector along the strip (`+Y` in `sk8_plank` convention).
    fwd: Vec3,
    /// Unit right vector pointing from `L` to `R` (`+X` in `sk8_plank` convention).
    right: Vec3,
    /// Unit upward normal (`right x fwd`, `+Z` in `sk8_plank` convention).
    up: Vec3,
    /// Cumulative center-line arc length from strip start (meters).
    arc_s: f32,
    /// Clamped miter scale along `up` for pitch bends.
    miter_u: f32,
    /// Clamped miter scale along `right` for yaw bends.
    miter_r: f32,
}

fn compute_station_frames(strip: &[(Vec3, Vec3)]) -> Vec<StationFrame> {
    let n = strip.len();
    let mut seg_fwd = Vec::with_capacity(n - 1);
    let mut seg_right = Vec::with_capacity(n - 1);
    let mut seg_up = Vec::with_capacity(n - 1);
    let mut arc = vec![0.0f32; n];

    for i in 0..(n - 1) {
        let (l0, r0) = strip[i];
        let (l1, r1) = strip[i + 1];
        let m0 = (l0 + r0) * 0.5;
        let m1 = (l1 + r1) * 0.5;
        let d = m1 - m0;
        let len = d.length().max(1e-4);
        arc[i + 1] = arc[i] + len;
        let fwd = d / len;
        let mut right = ((r0 - l0) + (r1 - l1)).normalize_or(Vec3::NEG_Y);
        // Orthonormalize right against fwd.
        right = (right - fwd * right.dot(fwd)).normalize_or(Vec3::NEG_Y);
        let mut up = right.cross(fwd).normalize_or(Vec3::Z);
        if up.z < 0.0 {
            up = -up;
        }
        right = fwd.cross(up).normalize_or(right);
        seg_fwd.push(fwd);
        seg_right.push(right);
        seg_up.push(up);
    }

    let mut frames = Vec::with_capacity(n);
    for i in 0..n {
        let (fwd, right, up, miter_u, miter_r) = if i == 0 {
            (seg_fwd[0], seg_right[0], seg_up[0], 1.0, 1.0)
        } else if i == n - 1 {
            (seg_fwd[n - 2], seg_right[n - 2], seg_up[n - 2], 1.0, 1.0)
        } else {
            let f_prev = seg_fwd[i - 1];
            let f_next = seg_fwd[i];
            let r_prev = seg_right[i - 1];
            let r_next = seg_right[i];
            let u_prev = seg_up[i - 1];
            let u_next = seg_up[i];

            let fwd = (f_prev + f_next).normalize_or(f_next);
            let mut right = (r_prev + r_next).normalize_or(r_next);
            right = (right - fwd * right.dot(fwd)).normalize_or(r_next);
            let mut up = right.cross(fwd).normalize_or(u_next);
            if up.z < 0.0 {
                up = -up;
            }
            right = fwd.cross(up).normalize_or(right);

            let mu = (1.0 / up.dot(u_prev).abs().max(0.74)).min(1.35);
            let mr = (1.0 / right.dot(r_prev).abs().max(0.74)).min(1.35);
            (fwd, right, up, mu, mr)
        };
        frames.push(StationFrame {
            l: strip[i].0,
            r: strip[i].1,
            fwd,
            right,
            up,
            arc_s: arc[i],
            miter_u,
            miter_r,
        });
    }
    frames
}

/// Emits one watertight closed swept 8-sided hover-rail along either the Left (`is_right = false`)
/// or Right (`is_right = true`) track edge, strictly `vol6 > 0` with `0` flipped normals.
fn emit_swept_hover_rail(frames: &[StationFrame], is_right: bool, out: &mut Vec<Vertex>) {
    let n = frames.len();
    if n < 2 {
        return;
    }
    let white = [1.0; 4];
    let zero_w = [0.0; 4];

    // Precompute 8-point cross-section rings at every station (extended 0.035 m past both ends
    // so corner caps frame the end tie-bars cleanly just like `sk8_plank`!).
    let mut rings: Vec<[Vec3; 8]> = Vec::with_capacity(n);
    for (k, f) in frames.iter().enumerate() {
        let base_anchor = if is_right { f.r } else { f.l };
        let end_ext = if k == 0 {
            -f.fwd * 0.035
        } else if k == n - 1 {
            f.fwd * 0.035
        } else {
            Vec3::ZERO
        };
        let anchor = base_anchor + end_ext;
        let out_dir = if is_right { f.right } else { -f.right };

        let mut ring = [Vec3::ZERO; 8];
        for (pi, &(s_out, z)) in RAIL_PROFILE.iter().enumerate() {
            ring[pi] = anchor + out_dir * (s_out * f.miter_r) + f.up * (z * f.miter_u);
        }
        rings.push(ring);
    }

    // Side tube quads (8 faces per segment).
    // Right rail (`out_dir = +right`): `(out_dir, fwd, up)` is right-handed -> `(a0, b0, b1, a1)` winds outward CCW.
    // Left rail (`out_dir = -right`): mirrored across track center -> reverse quad winding `(a0, a1, b1, b0)` for outward CCW!
    for seg in 0..(n - 1) {
        let r0 = &rings[seg];
        let r1 = &rings[seg + 1];
        let u0 = ping_pong_u(frames[seg].arc_s);
        let u1 = ping_pong_u(frames[seg + 1].arc_s);
        for fi in 0..8 {
            let fj = (fi + 1) % 8;
            let (v0, v1) = RAIL_FACE_V[fi];
            if is_right {
                push_quad(
                    out,
                    r0[fi],
                    r0[fj],
                    r1[fj],
                    r1[fi],
                    [u0, v0],
                    [u0, v1],
                    [u1, v1],
                    [u1, v0],
                    white,
                    zero_w,
                );
            } else {
                push_quad(
                    out,
                    r0[fi],
                    r1[fi],
                    r1[fj],
                    r0[fj],
                    [u0, v0],
                    [u1, v0],
                    [u1, v1],
                    [u0, v1],
                    white,
                    zero_w,
                );
            }
        }
    }

    // Watertight flat end caps (6 triangles each, convex fan around ring[0]).
    // Check cap orientation explicitly against expected outward direction (`-fwd` at start, `+fwd` at end)
    // so both Left and Right rails are guaranteed strictly outward CCW!
    let emit_cap = |out: &mut Vec<Vertex>, ring: &[Vec3; 8], want_dir: Vec3| {
        let p0 = ring[0];
        let test_n = (ring[1] - p0).cross(ring[2] - p0);
        let flip = test_n.dot(want_dir) < 0.0;
        let uv_c = [0.25, 0.5 * (UV_SILVER_V.0 + UV_SILVER_V.1)];
        let uv_a = [0.40, UV_SILVER_V.0];
        let uv_b = [0.40, UV_SILVER_V.1];
        for k in 1..7 {
            let (pa, pb) = if flip { (ring[k + 1], ring[k]) } else { (ring[k], ring[k + 1]) };
            push_tri(out, p0, pa, pb, uv_c, uv_a, uv_b, white, zero_w);
        }
    };
    emit_cap(out, &rings[0], -frames[0].fwd);
    emit_cap(out, &rings[n - 1], frames[n - 1].fwd);
}

/// Emits a watertight 6-face (`12`-tri) brushed-titanium & champagne-gold end tie-bar
/// joining the Left and Right hover-rails cleanly at a strip start or end.
fn emit_end_tie_bar(f: &StationFrame, is_start: bool, out: &mut Vec<Vertex>) {
    let white = [1.0; 4];
    let zero_w = [0.0; 4];
    // Span from inside Left rail to inside Right rail with 2.5 cm tuck into both rails (zero seam!).
    let p_l = f.l + f.right * 0.095;
    let p_r = f.r - f.right * 0.095;
    if (p_r - p_l).dot(f.right) < 0.10 {
        return;
    }

    // Flush with rail ends (`-0.035..+0.095` along inward track direction).
    let (y_back, y_front) = if is_start { (-0.035, 0.095) } else { (-0.095, 0.035) };
    let z_top = -0.008;
    let z_bot = -0.096;

    // 8 box corners in right-handed `(right, fwd, up)` basis:
    //   x: 0 = L, 1 = R;  y: 0 = y_back, 1 = y_front;  z: 0 = z_bot, 1 = z_top.
    let c = |xr: bool, yf: f32, z: f32| -> Vec3 {
        (if xr { p_r } else { p_l }) + f.fwd * yf + f.up * z
    };
    let b00 = c(false, y_back, z_bot);
    let b10 = c(true, y_back, z_bot);
    let b11 = c(true, y_front, z_bot);
    let b01 = c(false, y_front, z_bot);
    let t00 = c(false, y_back, z_top);
    let t10 = c(true, y_back, z_top);
    let t11 = c(true, y_front, z_top);
    let t01 = c(false, y_front, z_top);

    // Top (+up): champagne-gold trim
    push_quad(out, t00, t10, t11, t01, [0.10, UV_GOLD_V.0], [0.90, UV_GOLD_V.0], [0.90, UV_GOLD_V.1], [0.10, UV_GOLD_V.1], white, zero_w);
    // Bottom (-up): brushed titanium
    push_quad(out, b01, b11, b10, b00, [0.10, UV_SILVER_V.0], [0.90, UV_SILVER_V.0], [0.90, UV_SILVER_V.1], [0.10, UV_SILVER_V.1], white, zero_w);
    // Back (-fwd): brushed titanium
    push_quad(out, b00, b10, t10, t00, [0.10, UV_SILVER_V.0], [0.90, UV_SILVER_V.0], [0.90, UV_SILVER_V.1], [0.10, UV_SILVER_V.1], white, zero_w);
    // Front (+fwd): brushed titanium
    push_quad(out, b11, b01, t01, t11, [0.10, UV_SILVER_V.0], [0.90, UV_SILVER_V.0], [0.90, UV_SILVER_V.1], [0.10, UV_SILVER_V.1], white, zero_w);
    // Left cap (-right): dark slate
    push_quad(out, b01, b00, t00, t01, [0.10, UV_SLATE_V.0], [0.30, UV_SLATE_V.0], [0.30, UV_SLATE_V.1], [0.10, UV_SLATE_V.1], white, zero_w);
    // Right cap (+right): dark slate
    push_quad(out, b10, b11, t11, t10, [0.10, UV_SLATE_V.0], [0.30, UV_SLATE_V.0], [0.30, UV_SLATE_V.1], [0.10, UV_SLATE_V.1], white, zero_w);
}

/// Emits one strictly watertight 5-vertex pyramidal chamfered laser emitter nozzle (`6` tris,
/// `vol6 > 0`, `0` flipped normals):
/// - Apex buried cleanly inside the metal rail wall (`base - inward * depth_embed`)
/// - 4 sloped triangular chamfered gold/titanium bezel faces emerging out of the rail
/// - Flat rectangular glowing emitter aperture (`emissive = 255` in `sk8_plank_albedo.png`)
///   facing directly along `inward` toward the laser rung!
#[allow(clippy::too_many_arguments)]
fn emit_emitter_nozzle(
    base: Vec3,
    inward: Vec3,
    along: Vec3,
    up: Vec3,
    depth_embed: f32,
    protrude: f32,
    half_len: f32,
    half_h: f32,
    out: &mut Vec<Vertex>,
) {
    let white = [1.0; 4];
    let zero_w = [0.0; 4];

    // Ensure right-handed local frame `(along_o, up_o, inward)` where `along_o x up_o == inward`.
    let in_u = inward.normalize_or(Vec3::X);
    let mut al_u = (along - in_u * along.dot(in_u)).normalize_or(Vec3::Y);
    let mut up_u = in_u.cross(al_u).normalize_or(up);
    // Match requested `up` hemisphere so top/bottom bezel stays upright.
    if up_u.dot(up) < 0.0 {
        up_u = -up_u;
        al_u = -al_u;
    }
    // Now `al_u.cross(up_u) == +in_u`!
    if al_u.cross(up_u).dot(in_u) < 0.0 {
        al_u = -al_u;
    }

    let apex = base - in_u * depth_embed;
    let face_c = base + in_u * protrude;

    // 4 rectangular aperture corners ordered CCW when viewed from `+in_u` (facing outward along `+in_u`):
    let b0 = face_c - al_u * half_len - up_u * half_h;
    let b1 = face_c + al_u * half_len - up_u * half_h;
    let b2 = face_c + al_u * half_len + up_u * half_h;
    let b3 = face_c - al_u * half_len + up_u * half_h;

    // Glowing rectangular emitter lens (2 tris, outward normal == `+in_u`).
    push_quad(
        out,
        b0,
        b1,
        b2,
        b3,
        [UV_EMITTER_U.0, UV_EMITTER_V.1],
        [UV_EMITTER_U.1, UV_EMITTER_V.1],
        [UV_EMITTER_U.1, UV_EMITTER_V.0],
        [UV_EMITTER_U.0, UV_EMITTER_V.0],
        white,
        zero_w,
    );

    // 4 sloped beveled metallic housing cheeks converging back to `apex` inside the rail:
    // `(apex, b_{k+1}, b_k)` winds strictly outward CCW around the convex pyramid!
    let uv_apex = [0.50, UV_GOLD_V.0];
    let uv_g0 = [0.35, UV_GOLD_V.1];
    let uv_g1 = [0.65, UV_GOLD_V.1];
    let uv_s0 = [0.35, UV_SILVER_V.1];
    let uv_s1 = [0.65, UV_SILVER_V.1];
    // Bottom cheek (b0..b1): silver
    push_tri(out, apex, b1, b0, uv_apex, uv_s1, uv_s0, white, zero_w);
    // Forward cheek (b1..b2): champagne gold
    push_tri(out, apex, b2, b1, uv_apex, uv_g1, uv_g0, white, zero_w);
    // Top hood cheek (b2..b3): champagne gold
    push_tri(out, apex, b3, b2, uv_apex, uv_g1, uv_g0, white, zero_w);
    // Rear cheek (b3..b0): champagne gold
    push_tri(out, apex, b0, b3, uv_apex, uv_g1, uv_g0, white, zero_w);
}

/// Samples interpolated `(L, R, fwd, right, up)` along the polyline at arc length `s`.
fn sample_strip(frames: &[StationFrame], s: f32) -> (Vec3, Vec3, Vec3, Vec3, Vec3) {
    let n = frames.len();
    let mut seg = n - 2;
    for i in 0..(n - 1) {
        if s <= frames[i + 1].arc_s || i == n - 2 {
            seg = i;
            break;
        }
    }
    let a = frames[seg];
    let b = frames[seg + 1];
    let span = (b.arc_s - a.arc_s).max(1e-4);
    let t = ((s - a.arc_s) / span).clamp(0.0, 1.0);
    let l = a.l.lerp(b.l, t);
    let r = a.r.lerp(b.r, t);
    let fwd = (((b.l + b.r) - (a.l + a.r)) * 0.5).normalize_or(a.fwd);
    let mut right = (r - l).normalize_or(a.right);
    right = (right - fwd * right.dot(fwd)).normalize_or(a.right);
    let mut up = right.cross(fwd).normalize_or(a.up);
    if up.z < 0.0 {
        up = -up;
    }
    right = fwd.cross(up).normalize_or(right);
    (l, r, fwd, right, up)
}

/// Emits both brushed-metal hover-rails, end tie-bars, paired 1:1 emitter nozzles, and the
/// open-center refractive laser bridge for a single continuous track strip.
fn build_track_strip(
    strip: &[(Vec3, Vec3)],
    tint: [f32; 4],
    frame_out: &mut Vec<Vertex>,
    laser_out: &mut Vec<Vertex>,
) {
    if strip.len() < 2 {
        return;
    }
    let frames = compute_station_frames(strip);
    let total_len = frames.last().unwrap().arc_s;
    if !total_len.is_finite() || total_len < 0.5 {
        return;
    }

    // 1. Both swept watertight 8-sided hover-rails.
    emit_swept_hover_rail(&frames, false, frame_out);
    emit_swept_hover_rail(&frames, true, frame_out);

    // 2. Both watertight end tie-bars joining L and R cleanly at strip start & end.
    emit_end_tie_bar(&frames[0], true, frame_out);
    emit_end_tie_bar(frames.last().unwrap(), false, frame_out);

    // 3. Exact integer rung count so ZERO laser rungs are clipped at strip ends and
    //    EVERY glowing rung aligns 100% 1:1 with its opposing emitter nozzle pair!
    let num_rungs = ((total_len / TARGET_RUNG_SPACING).round() as usize).max(2);
    let actual_spacing = total_len / num_rungs as f32;
    let v_max = num_rungs as f32 * 0.1;

    for i in 0..num_rungs {
        let s = (i as f32 + 0.5) * actual_spacing;
        let (l, r, fwd, right, up) = sample_strip(&frames, s);
        let z_nozz = -0.024;
        // Left rail inward emitter (pointing +right across the laser bridge).
        let base_l = l + right * 0.118 + up * z_nozz;
        emit_emitter_nozzle(base_l, right, fwd, up, 0.055, 0.036, 0.125, 0.017, frame_out);
        // Right rail inward emitter (pointing -right across the laser bridge).
        let base_r = r - right * 0.118 + up * z_nozz;
        emit_emitter_nozzle(base_r, -right, fwd, up, 0.055, 0.036, 0.125, 0.017, frame_out);
    }

    // 4. Open-center double-sided refractive laser bridge recessed -0.022 m (matching sk8_plank!).
    let laser_wind = [v_max, 0.0, 0.0, 0.0];
    for seg in 0..(frames.len() - 1) {
        let f0 = frames[seg];
        let f1 = frames[seg + 1];
        let v0 = (f0.arc_s / actual_spacing) * 0.1;
        let v1 = (f1.arc_s / actual_spacing) * 0.1;

        let pl0 = f0.l + f0.right * (0.115 * f0.miter_r) - f0.up * (0.022 * f0.miter_u);
        let pr0 = f0.r - f0.right * (0.115 * f0.miter_r) - f0.up * (0.022 * f0.miter_u);
        let pl1 = f1.l + f1.right * (0.115 * f1.miter_r) - f1.up * (0.022 * f1.miter_u);
        let pr1 = f1.r - f1.right * (0.115 * f1.miter_r) - f1.up * (0.022 * f1.miter_u);

        // CCW upward-facing quad (`(pr0 - pl0) x (pl1 - pl0) = +right x +fwd = +up`!).
        push_quad(
            laser_out,
            pl0,
            pr0,
            pr1,
            pl1,
            [0.0, v0],
            [1.0, v0],
            [1.0, v1],
            [0.0, v1],
            tint,
            laser_wind,
        );
    }
}

/// Emits one watertight closed 8-sided circular hover-ring torus lying in the YZ plane at `x = cx`,
/// strictly `vol6 > 0` with `0` flipped normals.
/// `profile` lists 8 `(dr, dx)` offsets around `r_center` in CCW/CW order that sweeps into
/// outward CCW quads around `+theta`.
fn emit_portal_torus_ring(
    cx: f32,
    cy: f32,
    cz: f32,
    r_center: f32,
    profile: &[(f32, f32); 8],
    face_v: &[(f32, f32); 8],
    out: &mut Vec<Vertex>,
) {
    let white = [1.0; 4];
    let zero_w = [0.0; 4];

    // Precompute ring cross-sections around 0..RING_SEGS in YZ plane:
    //   radial(theta)  = (0, cos(theta), sin(theta))
    //   tangent(theta) = (0, -sin(theta), cos(theta))
    //   axial          = (1, 0, 0)
    // Right-handed check: `radial x axial = (0, cos, sin) x (1, 0, 0) = (0, sin, -cos) = -tangent`,
    // so `axial x radial = +tangent`!
    // Check quad `(r0[i], r0[j], r1[j], r1[i])` where `r1 - r0` is along `+tangent`:
    //   edge1 = d_rad * radial + d_ax * axial, edge2 = +tangent
    //   edge1 x edge2 = d_rad * (radial x tangent) + d_ax * (axial x tangent)
    //                 = d_rad * (+axial) + d_ax * (-radial)
    // So:
    //   +axial face  => d_rad > 0 (increasing r)
    //   +radial face => d_ax < 0  (decreasing x)
    //   -axial face  => d_rad < 0 (decreasing r)
    //   -radial face => d_ax > 0  (increasing x)
    let mut rings: Vec<[Vec3; 8]> = Vec::with_capacity(RING_SEGS);
    for k in 0..RING_SEGS {
        let theta = (k as f32 / RING_SEGS as f32) * TAU;
        let (st, ct) = theta.sin_cos();
        let mut pts = [Vec3::ZERO; 8];
        for (pi, &(dr, dx)) in profile.iter().enumerate() {
            let r = (r_center + dr).max(0.2);
            pts[pi] = Vec3::new(cx + dx, cy + r * ct, cz + r * st);
        }
        rings.push(pts);
    }

    let circum = TAU * r_center;
    for k in 0..RING_SEGS {
        let kn = (k + 1) % RING_SEGS;
        let u0 = ping_pong_u((k as f32 / RING_SEGS as f32) * circum);
        let u1 = ping_pong_u(((k + 1) as f32 / RING_SEGS as f32) * circum);
        let r0 = &rings[k];
        let r1 = &rings[kn];
        for fi in 0..8 {
            let fj = (fi + 1) % 8;
            let (v0, v1) = face_v[fi];
            push_quad(
                out,
                r0[fi],
                r0[fj],
                r1[fj],
                r1[fi],
                [u0, v0],
                [u0, v1],
                [u1, v1],
                [u1, v0],
                white,
                zero_w,
            );
        }
    }
}

/// Upgrades one giant 25 m circular disco portal ring (`Sk8_10` `n184/n197/n220/n241`,
/// `Sk8_20` `n342`) into twin beveled brushed-titanium & champagne-gold hover-rings,
/// 24 paired inward+outward radial emitter pods, and a double-sided 24-spoke refractive
/// laser annulus!
fn build_portal_ring(
    src: &[Vertex],
    lo: Vec3,
    hi: Vec3,
    tint: [f32; 4],
    frame_out: &mut Vec<Vertex>,
    laser_out: &mut Vec<Vertex>,
) {
    if src.is_empty() {
        return;
    }
    let cx = src.iter().map(|v| v.position[0]).sum::<f32>() / src.len() as f32;
    let cy = 0.5 * (lo.y + hi.y);
    let cz = 0.5 * (lo.z + hi.z);

    let mut r_min = f32::INFINITY;
    let mut r_max = 0.0f32;
    for v in src {
        let r = (v.position[1] - cy).hypot(v.position[2] - cz);
        if r.is_finite() {
            r_min = r_min.min(r);
            r_max = r_max.max(r);
        }
    }
    if !r_min.is_finite() || r_max - r_min < 2.0 {
        return;
    }
    let r_mid = 0.5 * (r_min + r_max);
    let (mut sum_in, mut cnt_in) = (0.0f32, 0usize);
    let (mut sum_out, mut cnt_out) = (0.0f32, 0usize);
    for v in src {
        let r = (v.position[1] - cy).hypot(v.position[2] - cz);
        if r < r_mid {
            sum_in += r;
            cnt_in += 1;
        } else {
            sum_out += r;
            cnt_out += 1;
        }
    }
    let r_inner = if cnt_in > 0 { sum_in / cnt_in as f32 } else { r_min };
    let r_outer = if cnt_out > 0 { sum_out / cnt_out as f32 } else { r_max };

    // Symmetric chamfered 8-sided octagonal torus profile `(dr, dx)`:
    // Ordered so `0->1` (+r at +x front face), `1->2` (+r,-x gold bevel), `2->3` (-x outer rim),
    // `3->4` (-r,-x gold bevel), `4->5` (-r at -x back face), `5->6` (-r,+x gold bevel),
    // `6->7` (+x inner rim), `7->0` (+r,+x gold bevel) -> strictly outward CCW (`vol6 > 0`)!
    let make_oct_profile = |hr: f32, hx: f32| -> [(f32, f32); 8] {
        let cr = hr * 0.58;
        let cx_c = hx * 0.58;
        [
            (-cr, hx),     // 0: front-inner chamfer top
            (cr, hx),      // 1: front-outer chamfer top
            (hr, cx_c),    // 2: outer-front chamfer
            (hr, -cx_c),   // 3: outer-back chamfer
            (cr, -hx),     // 4: back-outer chamfer bottom
            (-cr, -hx),    // 5: back-inner chamfer bottom
            (-hr, -cx_c),  // 6: inner-back chamfer
            (-hr, cx_c),   // 7: inner-front chamfer
        ]
    };

    // Outer ring: recessed dark slate on inner face (6->7), champagne gold bevels on all 4 chamfers,
    // brushed titanium on front/back/outer faces!
    let outer_face_v: [(f32, f32); 8] = [
        UV_SILVER_V, // 0->1: front titanium
        UV_GOLD_V,   // 1->2: outer-front gold bevel
        UV_SILVER_V, // 2->3: outer titanium rim
        UV_GOLD_V,   // 3->4: outer-back gold bevel
        UV_SILVER_V, // 4->5: back titanium
        UV_GOLD_V,   // 5->6: inner-back gold bevel
        UV_SLATE_V,  // 6->7: inner emitter groove (faces laser annulus!)
        UV_GOLD_V,   // 7->0: inner-front gold bevel
    ];
    // Inner ring: recessed dark slate on outer face (2->3, facing laser annulus!).
    let inner_face_v: [(f32, f32); 8] = [
        UV_SILVER_V, // 0->1: front titanium
        UV_GOLD_V,   // 1->2: outer-front gold bevel
        UV_SLATE_V,  // 2->3: outer emitter groove (faces laser annulus!)
        UV_GOLD_V,   // 3->4: outer-back gold bevel
        UV_SILVER_V, // 4->5: back titanium
        UV_GOLD_V,   // 5->6: inner-back gold bevel
        UV_SILVER_V, // 6->7: inner titanium rim
        UV_GOLD_V,   // 7->0: inner-front gold bevel
    ];

    let r_out_ring = r_outer - 0.14;
    let r_in_ring = r_inner + 0.12;
    let outer_prof = make_oct_profile(0.18, 0.17);
    let inner_prof = make_oct_profile(0.14, 0.14);

    emit_portal_torus_ring(cx, cy, cz, r_out_ring, &outer_prof, &outer_face_v, frame_out);
    emit_portal_torus_ring(cx, cy, cz, r_in_ring, &inner_prof, &inner_face_v, frame_out);

    // 24 paired inward (from outer ring) + outward (from inner ring) radial laser emitter pods
    // positioned at `(i + 0.5) * TAU / 24`, aligned 1:1 with the 24 radial laser spokes!
    for i in 0..RING_SPOKES {
        let theta = ((i as f32 + 0.5) / RING_SPOKES as f32) * TAU;
        let (st, ct) = theta.sin_cos();
        let radial = Vec3::new(0.0, ct, st);
        let tangent = Vec3::new(0.0, -st, ct);
        let axial = Vec3::X;

        // Outer ring inward emitter pod (points `-radial` into the laser annulus).
        let base_out = Vec3::new(cx, cy, cz) + radial * (r_out_ring - 0.175);
        emit_emitter_nozzle(base_out, -radial, tangent, axial, 0.11, 0.085, 0.22, 0.055, frame_out);

        // Inner ring outward emitter pod (points `+radial` into the laser annulus).
        let base_in = Vec3::new(cx, cy, cz) + radial * (r_in_ring + 0.135);
        emit_emitter_nozzle(base_in, radial, tangent, axial, 0.09, 0.075, 0.18, 0.048, frame_out);
    }

    // Double-sided refractive 24-spoke laser annulus (`uv0.x = 0..1` radially, `uv0.y = 0..2.4` around 360°,
    // `wind.x = -1.0` signals closed ring with zero end-bar seam and exact 360° wave periodicity!).
    let r_laser_in = r_in_ring + 0.13;
    let r_laser_out = r_out_ring - 0.17;
    let ring_wind = [-1.0, 0.0, 0.0, 0.0];
    let v_total = RING_SPOKES as f32 * 0.1; // 2.4

    for k in 0..RING_SEGS {
        let t0 = (k as f32 / RING_SEGS as f32) * TAU;
        let t1 = ((k + 1) as f32 / RING_SEGS as f32) * TAU;
        let (s0, c0) = t0.sin_cos();
        let (s1, c1) = t1.sin_cos();
        let v0 = (k as f32 / RING_SEGS as f32) * v_total;
        let v1 = ((k + 1) as f32 / RING_SEGS as f32) * v_total;

        let p_in0 = Vec3::new(cx, cy + r_laser_in * c0, cz + r_laser_in * s0);
        let p_out0 = Vec3::new(cx, cy + r_laser_out * c0, cz + r_laser_out * s0);
        let p_out1 = Vec3::new(cx, cy + r_laser_out * c1, cz + r_laser_out * s1);
        let p_in1 = Vec3::new(cx, cy + r_laser_in * c1, cz + r_laser_in * s1);

        push_quad(
            laser_out,
            p_in0,
            p_out0,
            p_out1,
            p_in1,
            [0.0, v0],
            [1.0, v0],
            [1.0, v1],
            [0.0, v1],
            tint,
            ring_wind,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modern::ModernMaterials;
    use crate::render::level::TextureLookup;
    use crate::render::sk8_plank::SK8_PLANK_LASER_TEX_PATH;
    use r3_data::level::geometry::StaticGeometry;
    use r3_data::level::Level;

    /// Verifies that every closed solid sub-part emitted into `verts` has strictly positive
    /// signed volume (`vol6 > 0`), finite attributes, and `0` flipped triangles vs vertex normals.
    fn assert_solid_mesh_watertight_and_ccw(label: &str, verts: &[Vertex]) {
        assert!(!verts.is_empty() && verts.len() % 3 == 0, "{label}: invalid vertex count {}", verts.len());
        let mut vol6 = 0.0f64;
        let mut flipped = 0usize;
        // Translate near origin for numerical precision on large world coords (x ~ 6,700 m!).
        let origin = Vec3::from(verts[0].position).as_dvec3();
        for tri in verts.chunks_exact(3) {
            for v in tri {
                assert!(Vec3::from(v.position).is_finite(), "{label}: non-finite pos {:?}", v.position);
                assert!(Vec3::from(v.normal).is_finite(), "{label}: non-finite normal {:?}", v.normal);
                assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite(), "{label}: non-finite uv {:?}", v.uv0);
                let nlen = Vec3::from(v.normal).length();
                assert!((0.98..=1.02).contains(&nlen), "{label}: non-unit normal len {nlen}");
            }
            let p0 = Vec3::from(tri[0].position).as_dvec3() - origin;
            let p1 = Vec3::from(tri[1].position).as_dvec3() - origin;
            let p2 = Vec3::from(tri[2].position).as_dvec3() - origin;
            let gn = (p1 - p0).cross(p2 - p0);
            let an = (Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal)).as_dvec3();
            if gn.dot(an) < -1e-6 {
                flipped += 1;
            }
            vol6 += p0.dot(p1.cross(p2));
        }
        assert_eq!(flipped, 0, "{label}: {flipped} flipped triangles vs vertex normals");
        assert!(vol6 > 1e-4, "{label}: closed solid must have strictly positive CCW signed volume (vol6={vol6:.6})");

        // Verify strict manifold watertight half-edge closure (`open_edges == 0`).
        let quant = |p: [f32; 3]| -> [i64; 3] {
            [(p[0] * 2000.0).round() as i64, (p[1] * 2000.0).round() as i64, (p[2] * 2000.0).round() as i64]
        };
        let mut edges: std::collections::HashMap<([i64; 3], [i64; 3]), i32> = std::collections::HashMap::new();
        for tri in verts.chunks_exact(3) {
            let q = [quant(tri[0].position), quant(tri[1].position), quant(tri[2].position)];
            for &(a, b) in &[(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
                *edges.entry((a, b)).or_insert(0) += 1;
            }
        }
        let open_edges = edges
            .iter()
            .filter(|(&(a, b), &cnt)| edges.get(&(b, a)).copied().unwrap_or(0) != cnt)
            .count();
        assert_eq!(open_edges, 0, "{label}: {open_edges} non-manifold / open boundary half-edges");
    }

    #[test]
    fn unit_subparts_are_watertight_positive_volume_and_zero_flipped() {
        // Test every individual solid primitive generator (left rail, right rail, start/end tie-bar,
        // left/right emitter nozzle, outer/inner portal torus ring) independently!
        let strip = vec![
            (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, -1.0, 0.0)),
            (Vec3::new(10.0, 1.0, 0.0), Vec3::new(10.0, -1.0, 0.0)),
            (Vec3::new(25.0, 2.0, 3.0), Vec3::new(25.0, 0.0, 3.0)),
        ];
        let frames = compute_station_frames(&strip);

        let mut v = Vec::new();
        emit_swept_hover_rail(&frames, false, &mut v);
        assert_solid_mesh_watertight_and_ccw("left_rail", &v);

        v.clear();
        emit_swept_hover_rail(&frames, true, &mut v);
        assert_solid_mesh_watertight_and_ccw("right_rail", &v);

        v.clear();
        emit_end_tie_bar(&frames[0], true, &mut v);
        assert_solid_mesh_watertight_and_ccw("start_tie_bar", &v);

        v.clear();
        emit_end_tie_bar(frames.last().unwrap(), false, &mut v);
        assert_solid_mesh_watertight_and_ccw("end_tie_bar", &v);

        v.clear();
        emit_emitter_nozzle(Vec3::ZERO, Vec3::NEG_Y, Vec3::X, Vec3::Z, 0.055, 0.036, 0.125, 0.017, &mut v);
        assert_solid_mesh_watertight_and_ccw("nozzle_left", &v);

        v.clear();
        emit_emitter_nozzle(Vec3::ZERO, Vec3::Y, Vec3::X, Vec3::Z, 0.055, 0.036, 0.125, 0.017, &mut v);
        assert_solid_mesh_watertight_and_ccw("nozzle_right", &v);

        let prof = [
            (-0.10, 0.17),
            (0.10, 0.17),
            (0.18, 0.10),
            (0.18, -0.10),
            (0.10, -0.17),
            (-0.10, -0.17),
            (-0.18, -0.10),
            (-0.18, 0.10),
        ];
        v.clear();
        emit_portal_torus_ring(0.0, 0.0, 0.0, 12.0, &prof, &[UV_SILVER_V; 8], &mut v);
        assert_solid_mesh_watertight_and_ccw("portal_torus_ring", &v);
    }

    #[test]
    fn sk8_all_three_levels_upgrade_cleanly_dedup_twins_and_stay_within_budget() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(|| r3_data::install::guess().and_then(|d| r3_data::install::data_dir(&d)))
        else {
            return;
        };
        let modern = ModernMaterials::load(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modern").as_path(),
        );
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(tex) = r3_data::gf::decode(&bytes) {
                            return TextureLookup { source: None, images: Some(tex.mips) };
                        }
                    }
                }
            }
            let alpha = if path.to_ascii_lowercase().contains("ptz_sk8_special") { 101 } else { 255 };
            TextureLookup {
                source: None,
                images: Some(vec![r3_data::gf::Image {
                    width: 1,
                    height: 1,
                    rgba: vec![128, 128, 128, alpha],
                }]),
            }
        };

        let cases = [
            // (level_name, expected_primaries, expected_suppressed_twins, expected_rings)
            ("sk8_00", 5usize, 3usize, 0usize),
            ("Sk8_10", 15usize, 6usize, 4usize),
            ("Sk8_20", 8usize, 5usize, 1usize),
        ];

        for (name, exp_primaries, exp_suppressed, exp_rings) in cases {
            let level = Level::load(&dir, name).unwrap();
            let geo = StaticGeometry::read(&level).unwrap();
            let mut scene = LevelSceneData::build(&level, &geo, &modern, &mut lookup);

            // Snapshot original track vertex ranges & data to prove Classic 2003 (`F1`) is 100% untouched!
            let orig_track_snapshots: Vec<(usize, std::ops::Range<u32>, Vec<[f32; 3]>)> = scene
                .draws
                .iter()
                .enumerate()
                .filter_map(|(i, d)| {
                    let l0 = scene.materials[d.material].layers.first()?;
                    track_texture_palette(&scene.textures[l0.texture].path)?;
                    let pts = scene.vertices[d.vertices.start as usize..d.vertices.end as usize]
                        .iter()
                        .map(|v| v.position)
                        .collect();
                    Some((i, d.vertices.clone(), pts))
                })
                .collect();

            // Run track upgrade (idempotent if already run by LevelSceneData::build!).
            upgrade_teensie_highway_tracks(&mut scene);

            // Verify Classic original vertices & ranges are 100% untouched.
            for (i, orig_range, orig_pts) in &orig_track_snapshots {
                assert_eq!(scene.draws[*i].vertices, *orig_range, "{name}: draw {i} Classic vertices range mutated");
                let cur_pts: Vec<[f32; 3]> = scene.vertices[orig_range.start as usize..orig_range.end as usize]
                    .iter()
                    .map(|v| v.position)
                    .collect();
                assert_eq!(cur_pts, *orig_pts, "{name}: draw {i} Classic vertices mutated");
            }

            let mut upgraded_primaries = 0usize;
            let mut suppressed_twins = 0usize;
            let mut ring_draws = 0usize;
            let mut frame_tris = 0usize;
            let mut laser_tris = 0usize;
            let mut laser_draws = 0usize;

            for d in &scene.draws {
                if d.modern_only {
                    let is_laser = scene.materials[d.material]
                        .layers
                        .first()
                        .is_some_and(|l| scene.textures[l.texture].path == SK8_PLANK_LASER_TEX_PATH);
                    if is_laser {
                        laser_draws += 1;
                        assert!(d.double_sided, "{name}: laser deck draw must be double_sided");
                        let verts = &scene.vertices[d.vertices.start as usize..d.vertices.end as usize];
                        assert!(!verts.is_empty() && verts.len() % 3 == 0);
                        laser_tris += verts.len() / 3;
                        if verts[0].wind[0] <= -0.5 {
                            ring_draws += 1;
                        }
                        for v in verts {
                            assert!(Vec3::from(v.position).is_finite());
                            assert!(Vec3::from(v.normal).is_finite());
                            assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite());
                        }
                    }
                    continue;
                }
                let Some(l0) = scene.materials[d.material].layers.first() else { continue };
                if track_texture_palette(&scene.textures[l0.texture].path).is_none() {
                    continue;
                }
                if d.vertices.len() / 3 < 4 {
                    // Degenerate 1-tri draw (e.g. `Sk8_20` `n341`) must be skipped cleanly.
                    assert!(d.modern_vertices.is_none());
                    continue;
                }
                let mv = d.modern_vertices.as_ref().expect("eligible sk8 track draw must set modern_vertices");
                if mv.is_empty() {
                    suppressed_twins += 1;
                } else {
                    upgraded_primaries += 1;
                    assert!(d.modern_material.is_some(), "{name}: primary track draw must bind modern_material");
                    let verts = &scene.vertices[mv.start as usize..mv.end as usize];
                    assert_solid_mesh_watertight_and_ccw(&format!("{name}_node{}", d.node), verts);
                    frame_tris += verts.len() / 3;
                }
            }

            let total_tris = frame_tris + laser_tris;
            eprintln!(
                "[sk8_track] {name}: primaries={upgraded_primaries} suppressed_twins={suppressed_twins} rings={ring_draws} laser_draws={laser_draws} frame_tris={frame_tris} laser_tris={laser_tris} total_tris={total_tris}"
            );
            assert_eq!(upgraded_primaries, exp_primaries, "{name}: primary track draw count mismatch");
            assert_eq!(suppressed_twins, exp_suppressed, "{name}: coplanar suppressed twin count mismatch");
            assert_eq!(laser_draws, exp_primaries, "{name}: must emit exactly 1 laser deck per primary draw (0 duplicates!)");
            assert_eq!(ring_draws, exp_rings, "{name}: circular 25m portal ring count mismatch");
            assert!(
                total_tris < 65_000,
                "{name}: total upgraded frame+laser tris ({total_tris}) exceeded 65,000 budget"
            );
        }
    }
}
