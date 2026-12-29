//! High-fidelity Hoodlum Wooden Teensie Cage (`ODA_mTeenWoodCage`, `charact/cage.gf`)
//! authored with Sculta (`assets/teensie_cage.sculta` -> `assets/teensie_cage.obj`)
//! and paired with ONE shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space
//! normal atlas (`assets/teensie_cage_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean 2-Bone Silhouette (~3,266 tris, 6 watertight parts, 1 draw call):**
//!   exact original `orig_obj12.obj` rest-space bounds (`X/Y [-1.14..+1.14]`, `Z [-5.35..+1.32]`):
//!   - **Bone 0 (`z > -1.94`):** 8-gore quilted red-and-yellow stitched leather Hoodlum
//!     hot-air balloon with stitched crown cap, gathered leather neck lip, and upper helical
//!     twisted tether rope (blends smoothly across `z = -2.10..-1.94` onto bone 1).
//!   - **Bone 1 (`z < -2.10`, pendulum pivot near `z = -3.30`):** bulky rope hitch knot
//!     gripping a forged-iron hanging shackle loop bolted into the roof apex cap, domed
//!     4-sided Hoodlum timber pyramid roof clamped by 4 forged-iron hip straps, riveted
//!     pewter-steel upper eaves & flared bottom base collars, solid timber floorboards,
//!     4 flared rough-hewn corner posts, 8 crooked vertical wooden prison bars + 4 skew
//!     cross-rails leaving wide-open 3D prison windows, and 8 chunky twine lashing knots.
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   muted Rayman 3 burnt-terracotta & warm ochre-gold stitched leather balloon gores with
//!   cross-stitch seam ticks and hand-painted charcoal-indigo spiky Hoodlum bat emblems
//!   (front `-Y` & back `+Y`), weathered chestnut roof/floor planks with baked rusty nails,
//!   gnarly axe-split timber posts/bars, cool hammered brushed pewter-steel rims with
//!   ping-pong seam-free baked dome rivets, fibrous red-and-yellow helical tether rope, and
//!   layered criss-cross dusty tan hemp twine lashings.
//! - **100% Optional & Collision-Exact:**
//!   replaces all `ODA_mTeenWoodCage` cages across 10 campaign levels + Dev Playground
//!   when **Updated Models (`M`)** is active, toggling instantly back to the original
//!   574-triangle 2003 cage when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const CAGE_OBJ: &str = include_str!("../../assets/teensie_cage.obj");
const CAGE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/teensie_cage_albedo.png");
const CAGE_PBR_PNG: &[u8] = include_bytes!("../../assets/teensie_cage_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const CAGE_ALBEDO_TEX_PATH: &str = "procedural/teensie_cage_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CagePartKind {
    Balloon,
    Rope,
    WoodFrame,
    Iron,
    Bars,
    Lashings,
    DarkCore,
}

impl CagePartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "cage_balloon" => Some(Self::Balloon),
            "cage_rope" => Some(Self::Rope),
            "cage_wood_frame" => Some(Self::WoodFrame),
            "cage_iron" => Some(Self::Iron),
            "cage_bars" => Some(Self::Bars),
            "cage_lashings" => Some(Self::Lashings),
            "cage_dark_core" => Some(Self::DarkCore),
            _ => None,
        }
    }
}

struct ParsedCagePart {
    kind: CagePartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedCageObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedCagePart>,
}

fn parsed_cage_obj() -> &'static ParsedCageObj {
    static CACHE: OnceLock<ParsedCageObj> = OnceLock::new();
    CACHE.get_or_init(parse_cage_obj)
}

fn parse_cage_obj() -> ParsedCageObj {
    let mut positions = Vec::with_capacity(2000);
    let mut normals = Vec::with_capacity(4000);
    let mut raw_parts: Vec<(CagePartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in CAGE_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = CagePartKind::from_obj_name(rest.trim()) {
                raw_parts.push((kind, Vec::new()));
                current = Some(raw_parts.len() - 1);
            } else {
                current = None;
            }
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = current else { continue };
            let mut face_verts = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    face_verts.push((vi - 1, ni - 1));
                }
            }
            for k in 1..face_verts.len().saturating_sub(1) {
                raw_parts[pi].1.push([face_verts[0], face_verts[k], face_verts[k + 1]]);
            }
        }
    }

    let pos_key = |p: Vec3| -> (i32, i32, i32) {
        (
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        )
    };

    let mut parts = Vec::with_capacity(raw_parts.len());
    for (kind, raw_tris) in raw_parts {
        // Crease-aware smooth normals: silky-smooth across the quilted balloon, twisted rope,
        // twine knots & crooked round prison bars while keeping sharp iron rims & timber edges crisp!
        let mut smooth_acc: HashMap<(i32, i32, i32), Vec3> = HashMap::new();
        for tri in &raw_tris {
            let p0 = positions[tri[0].0];
            let p1 = positions[tri[1].0];
            let p2 = positions[tri[2].0];
            let area_n = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *smooth_acc.entry(pos_key(positions[vi])).or_insert(Vec3::ZERO) += area_n;
            }
        }
        let crease_cos = match kind {
            CagePartKind::Balloon | CagePartKind::Rope | CagePartKind::Lashings => 0.35,
            CagePartKind::Bars => 0.48,
            CagePartKind::Iron | CagePartKind::WoodFrame | CagePartKind::DarkCore => 0.65,
        };
        let tris = raw_tris
            .into_iter()
            .map(|tri| {
                let mut out = [(0usize, Vec3::Z); 3];
                for k in 0..3 {
                    let (vi, ni) = tri[k];
                    let raw_n = normals[ni];
                    let sm_n = smooth_acc
                        .get(&pos_key(positions[vi]))
                        .copied()
                        .unwrap_or(raw_n)
                        .normalize_or(raw_n);
                    out[k] = (vi, if raw_n.dot(sm_n) > crease_cos { sm_n } else { raw_n });
                }
                out
            })
            .collect();
        parts.push(ParsedCagePart { kind, tris });
    }

    ParsedCageObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Teensie Cage Atlas
//   Region A:  u [0.000..1.000] (Repeat), v [0.000..0.520] — 8-Gore Leather Balloon + Bat Emblems
//   Region B1: u [0.000..0.520],          v [0.535..0.785] — Chestnut Roof Planks & Floorboards + Nails
//   Region B2: u [0.000..0.520],          v [0.797..1.000] — Whittled Corner Posts & Crooked Prison Bars
//   Region C1: u [0.535..1.000],          v [0.535..0.672] — Hammered Pewter-Steel Rims & Hips + 2 Rivets
//   Region C2: u [0.535..1.000],          v [0.682..0.770] — Darker Forged-Iron Shackle, Cap & Rim Lips
//   Region D:  u [0.535..0.766],          v [0.785..1.000] — Red/Yellow Helical Twisted Hemp Tether Rope
//   Region E:  u [0.781..1.000],          v [0.785..1.000] — Criss-Cross Layered Dusty Tan Twine Lashings
// =============================================================================

#[inline]
fn azimuth_front_u(x: f32, y: f32) -> f32 {
    // 0.0 faces -Y (front toward player / Bay camera), 0.25 = +X, 0.50 = +Y back, 0.75 = -X
    (x.atan2(-y) / TAU).rem_euclid(1.0)
}

#[inline]
fn unwrap_tri_u(uvs: &mut [[f32; 2]; 3]) {
    let lo = uvs[0][0].min(uvs[1][0]).min(uvs[2][0]);
    let hi = uvs[0][0].max(uvs[1][0]).max(uvs[2][0]);
    if hi - lo > 0.5 {
        for uv in uvs.iter_mut() {
            if uv[0] < 0.5 {
                uv[0] += 1.0;
            }
        }
    }
}

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with `half_periods` (even integer!)
/// around `[0..1]`, giving 100% seam-free periodic wrapping inside any sub-atlas band!
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

/// Maps clean forged-iron hardware (shackle, apex cap, rim top/bottom ledges, corner chamfers,
/// and hip-strap side walls) onto Region C2 (`u [0.548..0.878], v [0.690..0.760]`, staying
/// clear of Region F `[0.912..1.000]`) using monotonic non-folding world-scale planar projection.
#[inline]
fn map_clean_iron_c2(p: [Vec3; 3], face_n: Vec3) -> [[f32; 2]; 3] {
    let an = face_n.abs();
    let mut out = [[0.0; 2]; 3];
    for i in 0..3 {
        let (su, sv) = if an.z >= an.x && an.z >= an.y {
            (
                ((p[i].x + 0.90) / 1.80).clamp(0.0, 1.0),
                ((p[i].y + 0.90) / 1.80).clamp(0.0, 1.0),
            )
        } else if an.x >= an.y {
            (
                ((p[i].y + 0.90) / 1.80).clamp(0.0, 1.0),
                ((p[i].z + 5.35) / 2.15).clamp(0.0, 1.0),
            )
        } else {
            (
                ((p[i].x + 0.90) / 1.80).clamp(0.0, 1.0),
                ((p[i].z + 5.35) / 2.15).clamp(0.0, 1.0),
            )
        };
        out[i] = [0.548 + su * 0.330, 0.690 + sv * 0.070];
    }
    out
}

fn compute_cage_tri_uvs(kind: CagePartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        CagePartKind::Balloon => {
            // Region A (Wrap::Repeat on U!, v [0.006..0.513]):
            // 8 vertical quilted gores align 1:1 with stitched seams at u = k/8;
            // front (-Y, u=0) & back (+Y, u=0.5) display the painted Hoodlum bat emblems!
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let rad = p[i].x.hypot(p[i].y);
                let tv = ((1.325 - p[i].z) / 2.680).clamp(0.0, 1.0);
                out[i][1] = 0.006 + tv * 0.507;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(p[i].x, p[i].y);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        CagePartKind::Rope => {
            // Region D (`u 0.542..0.758, v 0.792..0.992`): 2-cycle periodic red/yellow spiral hemp rope!
            // Unwrap azimuth & vertical phase cleanly and shift by integer half-periods (0.5)
            // so EVERY triangle preserves exact helical slope with ZERO seam jump or chevron flip!
            let mut u_ang = [0.0f32; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let rad = p[i].x.hypot(p[i].y);
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(p[i].x, p[i].y);
                    u_ang[i] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    u_ang[i] = ref_u;
                }
            }
            let u_lo = u_ang[0].min(u_ang[1]).min(u_ang[2]);
            let u_hi = u_ang[0].max(u_ang[1]).max(u_ang[2]);
            if u_hi - u_lo > 0.5 {
                for u in &mut u_ang {
                    if *u < 0.5 {
                        *u += 1.0;
                    }
                }
            }
            let u_min = u_ang[0].min(u_ang[1]).min(u_ang[2]);
            let u_shift = (u_min * 2.0).floor() * 0.5;

            let v_raw = [
                (-1.19 - p[0].z) * 1.15,
                (-1.19 - p[1].z) * 1.15,
                (-1.19 - p[2].z) * 1.15,
            ];
            let v_min = v_raw[0].min(v_raw[1]).min(v_raw[2]);
            let v_shift = (v_min * 2.0).floor() * 0.5;

            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let du = (u_ang[i] - u_shift).clamp(0.0, 1.0);
                let dv = (v_raw[i] - v_shift).clamp(0.0, 1.0);
                out[i] = [0.542 + du * 0.216, 0.792 + dv * 0.200];
            }
            out
        }
        CagePartKind::WoodFrame => {
            if c.z < -4.97 {
                // Solid recessed timber floorboard deck -> Region B1 (`u 0.008..0.512, v 0.542..0.778`)
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let lu = ((p[i].x + 0.67) / 1.34).clamp(0.01, 0.99);
                    let lv = ((p[i].y + 0.67) / 1.34).clamp(0.01, 0.99);
                    out[i] = [0.008 + lu * 0.504, 0.542 + lv * 0.236];
                }
                out
            } else if c.z > -4.07 {
                // Domed 4-sided pyramid wooden roof -> Region B1 (planks run parallel to eaves on all 4 slopes!)
                let use_y = navg.x.abs() > navg.y.abs();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let along = if use_y {
                        ((p[i].y + 0.85) / 1.70).clamp(0.01, 0.99)
                    } else {
                        ((p[i].x + 0.85) / 1.70).clamp(0.01, 0.99)
                    };
                    let up = ((p[i].z + 4.06) / 0.58).clamp(0.01, 0.99);
                    out[i] = [0.008 + along * 0.504, 0.542 + up * 0.236];
                }
                out
            } else {
                // 4 flared rough-hewn corner posts -> Region B2 (`u 0.008..0.512, v 0.804..0.992`), vertical grain along u!
                let px_c = if c.x >= 0.0 { 0.675 } else { -0.675 };
                let py_c = if c.y >= 0.0 { 0.675 } else { -0.675 };
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let along = ((p[i].z + 5.06) / 1.00).clamp(0.01, 0.99);
                    let ang = ((p[i].x - px_c).atan2(p[i].y - py_c) / TAU).rem_euclid(1.0);
                    let across = ping_pong_u(ang, 2.0);
                    out[i] = [0.008 + along * 0.504, 0.804 + across * 0.188];
                }
                out
            }
        }
        CagePartKind::Bars => {
            // Whittled crooked prison bars & skew cross-rails -> Region B2 (`u 0.008..0.512, v 0.804..0.992`)
            // Detect whether triangle belongs to a horizontal cross-rail (sits at |z+4.55| < 0.095 & outer flank)
            let on_front_back = c.y.abs() >= c.x.abs();
            let near_rail_z = (c.z + 4.55).abs() < 0.098;
            let dx_tri = p[0].x.max(p[1].x).max(p[2].x) - p[0].x.min(p[1].x).min(p[2].x);
            let dy_tri = p[0].y.max(p[1].y).max(p[2].y) - p[0].y.min(p[1].y).min(p[2].y);
            let dz_tri = p[0].z.max(p[1].z).max(p[2].z) - p[0].z.min(p[1].z).min(p[2].z);
            let is_horiz_x = on_front_back && near_rail_z && (dx_tri > dz_tri * 1.15 || (c.x.abs() - 0.24).abs() > 0.085);
            let is_horiz_y = !on_front_back && near_rail_z && (dy_tri > dz_tri * 1.15 || (c.y.abs() - 0.24).abs() > 0.085);

            let mut out = [[0.0; 2]; 3];
            if is_horiz_x {
                let sy = if c.y >= 0.0 { 0.738 } else { -0.738 };
                for i in 0..3 {
                    let along = ((p[i].x + 0.72) / 1.44).clamp(0.01, 0.99);
                    let ang = ((p[i].z + 4.55).atan2(p[i].y - sy) / TAU).rem_euclid(1.0);
                    let across = ping_pong_u(ang, 2.0);
                    out[i] = [0.008 + along * 0.504, 0.804 + across * 0.188];
                }
            } else if is_horiz_y {
                let sx = if c.x >= 0.0 { 0.738 } else { -0.738 };
                for i in 0..3 {
                    let along = ((p[i].y + 0.72) / 1.44).clamp(0.01, 0.99);
                    let ang = ((p[i].z + 4.55).atan2(p[i].x - sx) / TAU).rem_euclid(1.0);
                    let across = ping_pong_u(ang, 2.0);
                    out[i] = [0.008 + along * 0.504, 0.804 + across * 0.188];
                }
            } else {
                // Vertical crooked prison bar (grain runs vertically from z=-5.06..z=-4.06!)
                let (bx, by) = if on_front_back {
                    (if c.x >= 0.0 { 0.24 } else { -0.24 }, if c.y >= 0.0 { 0.702 } else { -0.702 })
                } else {
                    (if c.x >= 0.0 { 0.702 } else { -0.702 }, if c.y >= 0.0 { 0.24 } else { -0.24 })
                };
                for i in 0..3 {
                    let along = ((p[i].z + 5.06) / 1.00).clamp(0.01, 0.99);
                    let ang = ((p[i].x - bx).atan2(p[i].y - by) / TAU).rem_euclid(1.0);
                    let across = ping_pong_u(ang, 2.0);
                    out[i] = [0.008 + along * 0.504, 0.804 + across * 0.188];
                }
            }
            out
        }
        CagePartKind::Iron => {
            let cr = c.x.hypot(c.y);
            // Use true geometric face normal so crease-smoothed vertex normals along the rim edge
            // never misclassify flat outer riveted walls as bevels or miss diagonal corner chamfers.
            let gn = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(navg);
            let is_top_or_bevel = gn.z.abs() > 0.38;
            let is_chamfer_corner = gn.x.abs() > 0.35 && gn.y.abs() > 0.35;
            if c.z < -4.80 {
                // Flared riveted bottom base rim collar (`z = -5.35..-5.00`)
                if is_top_or_bevel || is_chamfer_corner {
                    return map_clean_iron_c2(p, gn);
                }
                let use_y = gn.x.abs() >= gn.y.abs();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let t_side = if use_y {
                        ((p[i].y + 0.76) / 1.52).clamp(0.0, 1.0)
                    } else {
                        ((p[i].x + 0.76) / 1.52).clamp(0.0, 1.0)
                    };
                    let v_t = ((-5.00 - p[i].z) / 0.35).clamp(0.02, 0.98);
                    out[i] = [0.542 + t_side * 0.450, 0.542 + v_t * 0.123];
                }
                out
            } else if c.z < -3.94 && cr > 0.65 {
                // Upper riveted eaves rim collar (`z = -4.17..-3.97`)
                if is_top_or_bevel || is_chamfer_corner {
                    return map_clean_iron_c2(p, gn);
                }
                let use_y = gn.x.abs() >= gn.y.abs();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let t_side = if use_y {
                        ((p[i].y + 0.88) / 1.76).clamp(0.0, 1.0)
                    } else {
                        ((p[i].x + 0.88) / 1.76).clamp(0.0, 1.0)
                    };
                    let v_t = ((-3.97 - p[i].z) / 0.21).clamp(0.02, 0.98);
                    out[i] = [0.542 + t_side * 0.450, 0.542 + v_t * 0.123];
                }
                out
            } else if cr > 0.27 && c.z <= -3.50 {
                // 4 diagonal forged-iron roof hip straps -> Region C1 on sloped tops (4 baked dome rivets),
                // clean unstretched Region C2 on thin vertical side edges!
                if gn.z.abs() < 0.35 {
                    return map_clean_iron_c2(p, gn);
                }
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let r = p[i].x.hypot(p[i].y);
                    let t_along = ((1.18 - r) / 0.94).clamp(0.0, 1.0);
                    let u_tile = ping_pong_u(t_along, 2.0);
                    let v_t = (((p[i].x.abs() - p[i].y.abs()) / 0.14) + 0.5).clamp(0.02, 0.98);
                    out[i] = [0.542 + u_tile * 0.450, 0.542 + v_t * 0.123];
                }
                out
            } else {
                // Roof apex cap boss & hanging shackle bail loop (`z = -3.57..-3.21`) -> Region C2!
                map_clean_iron_c2(p, gn)
            }
        }
        CagePartKind::Lashings => {
            // Chunky criss-cross dusty tan hemp twine lashings -> Region E (`u 0.788..0.992, v 0.792..0.992`)
            let on_front_back = c.y.abs() >= c.x.abs();
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let s = if on_front_back { p[i].x } else { p[i].y };
                let su = ping_pong_u((s * 3.8 + 0.5).rem_euclid(1.0), 2.0);
                let sv = ((p[i].z + 4.66) / 0.24).clamp(0.02, 0.98);
                out[i] = [0.788 + su * 0.204, 0.792 + sv * 0.200];
            }
            out
        }
        CagePartKind::DarkCore => {
            // Region F (`u 0.912..1.000, v 0.682..0.770`): opaque pitch-black matte interior inset!
            [[0.957, 0.726]; 3]
        }
    }
}

/// Exact 2-bone linear blend skinning for `ODA_mTeenWoodCage`:
/// - `z > -1.94`: 100% bone 0 (floating hot-air balloon + upper tether rope)
/// - `z < -2.10`: 100% bone 1 (lower tether rope + shackle + swinging wooden/iron prison cage)
/// - `-2.10 <= z <= -1.94`: smooth linear blend so the rope bends cleanly with zero tearing!
#[inline]
fn compute_cage_bone_weights(p: Vec3) -> Vec<(u8, f32)> {
    if p.z > -1.94 {
        vec![(0, 1.0)]
    } else if p.z < -2.10 {
        vec![(1, 1.0)]
    } else {
        let w0 = ((p.z - (-2.10)) / (-1.94 - (-2.10))).clamp(0.0, 1.0);
        let w1 = 1.0 - w0;
        vec![(0, w0), (1, w1)]
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedCageTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("teensie cage PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("teensie cage png buf size")];
    let info = reader.next_frame(&mut buf).expect("teensie cage png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected teensie cage PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_cage_obj();
    let _ = baked_cage_textures();
}

fn baked_cage_textures() -> &'static BakedCageTextures {
    static CACHE: OnceLock<BakedCageTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(CAGE_ALBEDO_PNG)])
            .expect("teensie cage MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(CAGE_PBR_PNG)])
            .expect("teensie cage MaterialCraft pbr atlas");
        BakedCageTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Hoodlum Teensie Cages (`ODA_mTeenWoodCage`) in a scene.
fn get_or_register_cage_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == CAGE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_cage_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: CAGE_ALBEDO_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.albedo_emissive_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: "procedural/teensie_cage_pbr.gf".into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.normal_pbr_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });

    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0_slot, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1_slot, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 2.0,
            normal_strength: 1.20,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call 2-bone skinned Sculta + MaterialCraft PBR
/// `ReworkedCharacterMesh` for any Hoodlum Wooden Teensie Cage (`ODA_mTeenWoodCage`,
/// `charact/cage.gf`, `303` verts / `574` tris, `2` bones). Skips non-cage sub-meshes.
pub(super) fn try_build_teensie_cage_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 2 || orig_mesh.vertices.len() < 250 {
        return None;
    }
    let material = get_or_register_cage_material(scene);
    Some(build_teensie_cage_geometry(material))
}

fn build_teensie_cage_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_cage_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris * 2);
    let mut normals = Vec::with_capacity(total_tris * 2);
    let mut weights = Vec::with_capacity(total_tris * 2);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris * 2);

    for part in &parsed.parts {
        let part_tag = part.kind as u8;
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_cage_tri_uvs(part.kind, p_local, n_local);
            for k in 0..3 {
                let (vi, n_vec) = tri[k];
                let key = (
                    part_tag,
                    vi,
                    (n_vec.x * 1000.0).round() as i32,
                    (n_vec.y * 1000.0).round() as i32,
                    (n_vec.z * 1000.0).round() as i32,
                );
                let out_idx = *vert_map.entry(key).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    let pos = parsed.positions[vi];
                    vertices.push(pos);
                    normals.push(n_vec);
                    weights.push(compute_cage_bone_weights(pos));
                    idx
                });
                corners.push((out_idx, uvs[k]));
            }
        }
    }

    ReworkedCharacterMesh {
        vertices,
        normals,
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_teensie_cage_parses_lean_and_weights_both_bones_in_one_draw() {
        let parsed = parsed_cage_obj();
        assert_eq!(parsed.parts.len(), 7, "expected all 7 Teensie Cage parts (including dark core inset)");
        let rw = build_teensie_cage_geometry(0);
        assert_eq!(rw.parts.len(), 1, "Teensie Cage must render in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            (2_800..=3_800).contains(&tris),
            "expected lean performance-baked 2,800..3,800-tri Teensie Cage, got {tris}"
        );
        assert_eq!(rw.weights.len(), rw.vertices.len(), "every vertex must have bone weights");

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let (mut bone0_only, mut bone1_only, mut blended) = (0usize, 0usize, 0usize);
        for (&v, ws) in rw.vertices.iter().zip(&rw.weights) {
            lo = lo.min(v);
            hi = hi.max(v);
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights must sum to 1.0, got {sum} at {v:?}");
            match ws.as_slice() {
                [(0, w)] if (*w - 1.0).abs() < 1e-4 => bone0_only += 1,
                [(1, w)] if (*w - 1.0).abs() < 1e-4 => bone1_only += 1,
                [(0, _), (1, _)] => blended += 1,
                other => panic!("unexpected bone weight entry {other:?}"),
            }
        }
        assert!(bone0_only > 300, "expected balloon & upper rope on bone 0, got {bone0_only}");
        assert!(bone1_only > 1_000, "expected hanging cage & lower rope on bone 1, got {bone1_only}");
        assert!(blended >= 16, "expected smooth linear blend rings across z=-2.10..-1.94, got {blended}");

        // Exact original `ODA_mTeenWoodCage` obj[12] bounds:
        // lo = [-1.154, -1.160, -5.347], hi = [+1.165, +1.160, +1.317]
        assert!((lo.z - (-5.347)).abs() < 0.05, "cage foot must sit near z=-5.347, got {}", lo.z);
        assert!((hi.z - 1.317).abs() < 0.05, "balloon crown must sit near z=+1.317, got {}", hi.z);
        assert!(lo.x > -1.24 && hi.x < 1.24, "X bounds out of range: {}..{}", lo.x, hi.x);
        assert!(lo.y > -1.24 && hi.y < 1.24, "Y bounds out of range: {}..{}", lo.y, hi.y);

        for &(_, uv) in &rw.parts[0].corners {
            assert!(uv[0].is_finite() && uv[1].is_finite(), "non-finite UV {uv:?}");
            assert!((0.0..=1.0).contains(&uv[1]), "V out of atlas range: {uv:?}");
        }
    }

    #[test]
    fn materialcraft_teensie_cage_atlas_has_wood_iron_balloon_and_normals() {
        let baked = baked_cage_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let metallic_iron = p.chunks_exact(4).filter(|px| px[2] > 140).count();
        let rough_wood_rope = p.chunks_exact(4).filter(|px| px[3] > 150).count();
        let balloon_yel = a
            .chunks_exact(4)
            .filter(|px| px[0] > 155 && px[1] > 110 && px[2] < 85 && px[0] > px[2].saturating_add(85))
            .count();
        let balloon_red = a
            .chunks_exact(4)
            .filter(|px| px[0] > 140 && px[1] < 100 && px[2] < 65 && px[0] > px[1].saturating_add(55))
            .count();
        let bat_dark = a
            .chunks_exact(4)
            .filter(|px| px[0] < 36 && px[1] < 40 && px[2] < 58 && px[2] >= px[0])
            .count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        assert!(metallic_iron > 80_000, "expected hammered pewter-steel cage rims & rivets, got {metallic_iron}");
        assert!(rough_wood_rope > 650_000, "expected matte weathered timber, rope & leather, got {rough_wood_rope}");
        assert!(balloon_yel > 100_000, "expected muted ochre-yellow balloon gores, got {balloon_yel}");
        assert!(balloon_red > 120_000, "expected muted terracotta-red balloon gores, got {balloon_red}");
        assert!(bat_dark > 20_000, "expected hand-painted dark charcoal-indigo Hoodlum bat emblem, got {bat_dark}");
        assert!(tilted_normals > 200_000, "expected baked rivets, gore seams, helical rope & twine relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_teensie_cage_closeup_in_dev_playground() {
        use egui_wgpu::wgpu;

        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("teensie_cage_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("CAGE_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("teensie_cage_target"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let mut renderer = super::super::Renderer::new(&device, fmt);
        renderer.set_dlss_mode(crate::settings::DlssMode::Off);
        renderer.set_quality(crate::settings::GraphicsQuality::High);

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            super::super::level::TextureLookup {
                source: None,
                images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let (data, _) = super::super::dev_playground::build_dev_playground(
            &dir,
            &modern,
            &crate::rework_mesh::MeshReworkIndex::default(),
            &mut lookup,
        )
        .expect("dev playground");
        let bay = data
            .dev_showcase
            .iter()
            .find(|i| i.internal_name == "ODA_mTeenWoodCage")
            .expect("Teensie Cage bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            bay.modern_tris > bay.orig_tris + 2_000 && bay.orig_tris >= 574,
            "unexpected Teensie Cage bay tris: orig={} modern={}",
            bay.orig_tris,
            bay.modern_tris
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | orig={} tris -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            bay.bay, bay.title, bay.orig_tris, bay.modern_tris, bay.size.x, bay.size.y, bay.size.z,
        );

        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let look_at = |eye: Vec3, tgt: Vec3| -> super::super::FlyCamera {
            let d = (tgt - eye).normalize();
            super::super::FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };
        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           cam: &super::super::FlyCamera,
                           updated_models: bool,
                           out_file: Option<&std::path::Path>| {
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [1.5, 1.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.64, 0.75, 0.88, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam.position));
            let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(
                &device,
                &queue,
                &mut enc,
                &view,
                size,
                scene,
                &u,
                &wi,
                super::super::post::PostOverrides::default(),
            );
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            if let Some(p) = out_file {
                crate::capture::save_png(&device, &queue, &tex, p).expect("save cage preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(2.25, -6.20, 0.35), c);
        let cam_macro = look_at(c + Vec3::new(1.55, -2.55, -2.10), c + Vec3::new(0.0, 0.0, -2.15));
        let cam_corner = look_at(c + Vec3::new(2.15, -1.75, -1.05), c + Vec3::new(0.0, 0.0, -2.25));
        let cam_top = look_at(c + Vec3::new(1.60, -4.40, 4.10), c + Vec3::new(0.0, 0.0, 0.60));

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_cage_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_macro,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_cage_macro.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_corner,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_cage_corner.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_top,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_cage_top.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_cage_classic.png")).as_deref(),
        );

        // Confirm real campaign `wood_11` (`ODA_mTeenWoodCage`) hooks the reworked Teensie Cage cleanly!
        let lvl = r3_data::level::Level::load(&dir, "wood_11").expect("wood_11");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == CAGE_ALBEDO_TEX_PATH),
            "wood_11 must register the upgraded Teensie Cage MaterialCraft PBR texture!"
        );
    }
}
