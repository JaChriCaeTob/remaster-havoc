//! High-fidelity Hoodsorcerer / Hoodoo (`MAT_mCagouSorcier` obj[0] 21-bone body
//! `charact/cagsorcier.gf`, Dev Playground Bay #32) authored with Sculta
//! (`assets/hoodsorcerer.sculta` -> `assets/hoodsorcerer.obj`) and paired with ONE
//! 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space normal atlas
//! (`assets/hoodsorcerer_{albedo,pbr}.png` -> 1 single opaque draw call!).
//!
//! - **Hoodsorcerer Body (`3,444` tris, 13 watertight parts, 1 single opaque draw call):**
//!   faithful floating hourglass Rayman 3 Hoodoo wizard silhouette matching exact
//!   21-bone `MAT_mCagouSorcier` obj[0] rest bounds (`X[-1.755..+1.755]`, `Y[-0.452..+1.055]`,
//!   `Z[-1.840..+3.109]`):
//!   sagging crimson-red burlap wizard robe decorated with hand-painted metallic-sheen
//!   golden stars & crescent moons narrowing to a cinched knotted burlap waist (`bone[14]`)
//!   with twisted hemp cord and flaring gracefully into a trailing floating moss-green
//!   ruffled skirt tail (`bone[6]`, `z = -1.840`, `y = +1.055` — NO feet!),
//!   thick watertight 3D sculpted tan-ochre shoulder mantle (`bones[3,15..18]`) with
//!   warm celestial motifs & moss-green zigzag trim, wide billowing crimson starry wizard
//!   sleeves (`bones[1,2,7,8,19,20]`) with deep downward-drooping cuffs & dark recessed
//!   wrist shadows, plump stitched warm tan-ochre crescent mittens (`bones[4,5,9,10]`),
//!   warm tan potato-sack hood (`bone[13]`) with chunky grimacing stitched mouth snout,
//!   cylindrical moss-green eye-mask band, TWO silky-smooth deeply recessed dark eye
//!   cavities framed by smooth dedicated 3D elliptical moss-green cloth rim collars
//!   (ZERO jagged noise spikes!), deeply inset glossy white eyeballs with dark pinpoint
//!   pupils seated solidly inside the dark sockets (ZERO air gap, ZERO side protrusion!),
//!   and a SOLID, THICK, SCULPTED 3D crooked wizard hat (`bones[11,12]`, `z = +2.49..+3.11`)
//!   featuring a chunky wavy rolled moss-green hat brim (`~0.106u` thick — NEVER flat!)
//!   crowned by a bent crinkled crimson starry conical wizard spire curving organically
//!   up and back to `(0.0, +0.588, +3.114)`.
//! - **Anatomical Dominant-Bone CPA Skin-Weight Transfer:**
//!   transfers exact 21-bone weights directly from `orig_mesh.vertices` and
//!   `orig_mesh.deform.weights` via isolated anatomical buckets (`rework_mesh::transfer_skin_weights`),
//!   keeping hat (`bones[11,12]`), hood/eyes (`bone[13]`), shoulder mantle (`bones[3,15..18]`),
//!   left/right billowing sleeves (`bones[1,2,7,8,19,20]`), left/right crescent mittens
//!   (`bones[4,5,9,10]`), and hourglass robe/waist/tail (`bones[0,3,6,14]`) strictly
//!   bounded so floating, casting, and shield animations remain 100% spike-free!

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

const HOODSORCERER_OBJ: &str = include_str!("../../assets/hoodsorcerer.obj");
const HOODSORCERER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodsorcerer_albedo.png");
const HOODSORCERER_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodsorcerer_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const ATLAS_F: f32 = ATLAS_SIZE as f32;
const HOODSORCERER_ALBEDO_TEX_PATH: &str = "procedural/hoodsorcerer_albedo.gf";

// Exact 1024×1024 MaterialCraft atlas pixel bounds matching `pack_atlas.py`
const YA1_0: f32 = 0.0;
const YA1_1: f32 = 384.0;
const YA2_0: f32 = 396.0;
const YA2_1: f32 = 540.0;
const YB_0: f32 = 552.0;
const YB_1: f32 = 814.0;
const XB_0: f32 = 4.0;
const XB_1: f32 = 552.0;
const YC1_0: f32 = 552.0;
const YC1_1: f32 = 674.0;
const XC1_0: f32 = 564.0;
const XC1_1: f32 = 714.0;
const YC2_0: f32 = 552.0;
const YC2_1: f32 = 674.0;
const XC2_0: f32 = 726.0;
const XC2_1: f32 = 1020.0;
const YC3_0: f32 = 686.0;
const YC3_1: f32 = 814.0;
const XC3_0: f32 = 564.0;
const XC3_1: f32 = 1020.0;
const YD1_0: f32 = 826.0;
const YD1_1: f32 = 1020.0;
const XD1_0: f32 = 4.0;
const XD1_1: f32 = 552.0;
const YD2_0: f32 = 826.0;
const YD2_1: f32 = 1020.0;
const XD2_0: f32 = 564.0;
const XD2_1: f32 = 1020.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoodsorcererPartKind {
    Robe,
    Mantle,
    Hood,
    EyeRimL,
    EyeRimR,
    EyeL,
    EyeR,
    HatBrim,
    HatSpire,
    SleeveL,
    SleeveR,
    MittenL,
    MittenR,
}

impl HoodsorcererPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "hoodsorcerer_robe" => Some(Self::Robe),
            "hoodsorcerer_mantle" => Some(Self::Mantle),
            "hoodsorcerer_hood" => Some(Self::Hood),
            "hoodsorcerer_eyerim_l" => Some(Self::EyeRimL),
            "hoodsorcerer_eyerim_r" => Some(Self::EyeRimR),
            "hoodsorcerer_eye_l" => Some(Self::EyeL),
            "hoodsorcerer_eye_r" => Some(Self::EyeR),
            "hoodsorcerer_hat_brim" => Some(Self::HatBrim),
            "hoodsorcerer_hat_spire" => Some(Self::HatSpire),
            "hoodsorcerer_sleeve_l" => Some(Self::SleeveL),
            "hoodsorcerer_sleeve_r" => Some(Self::SleeveR),
            "hoodsorcerer_mitten_l" => Some(Self::MittenL),
            "hoodsorcerer_mitten_r" => Some(Self::MittenR),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::EyeL | Self::EyeR | Self::EyeRimL | Self::EyeRimR => 0.18,
            Self::Mantle | Self::HatBrim => 0.42,
            _ => 0.34,
        }
    }
}

struct ParsedPart {
    kind: HoodsorcererPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedPart>,
}

fn parsed_hoodsorcerer_obj() -> &'static ParsedObj {
    static CACHE: OnceLock<ParsedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(HOODSORCERER_OBJ))
}

fn parse_sculta_obj(obj_src: &str) -> ParsedObj {
    let mut positions = Vec::with_capacity(1900);
    let mut normals = Vec::with_capacity(3600);
    let mut raw_parts: Vec<(HoodsorcererPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in obj_src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = HoodsorcererPartKind::from_obj_name(rest.trim()) {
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
        let crease_cos = kind.crease_cos();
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
        parts.push(ParsedPart { kind, tris });
    }

    ParsedObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto ONE 1024×1024 MaterialCraft Hoodsorcerer Atlas
//   Region A1: u[0..1] (Repeat), v[0.000..0.375] — Hourglass Crimson Starry Robe + Knot + Moss Skirt
//   Region A2: u[0..1] (Repeat), v[0.387..0.527] — Tan Shoulder Mantle + Faint Stars + Moss Zigzag Trim
//   Region B:  u[0.004..0.539],  v[0.539..0.795] — Potato-Sack Hood + Green Eye Mask + Cavities + Stitched Mouth
//   Region C1: u[0.551..0.697],  v[0.539..0.658] — Glossy Deeply Inset White Eyeballs + Dark Pupils
//   Region C2: u[0.709..0.996],  v[0.539..0.658] — Thick 3D Moss-Green Hat Brim + Smooth 3D Eye Rim Collars
//   Region C3: u[0.551..0.996],  v[0.670..0.795] — Bent Crinkled Crimson Starry Wizard Hat Spire
//   Region D1: u[0.004..0.539],  v[0.807..0.996] — Wide Billowing Crimson Starry Wizard Sleeves + Green Cuffs
//   Region D2: u[0.551..0.996],  v[0.807..0.996] — Stitched Warm Tan-Ochre Crescent Mittens + Perimeter Stitches
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn azimuth_front_center_u(x: f32, y: f32) -> f32 {
    // 0.50 faces -Y (front), 0.0/1.0 wraps seamlessly at +Y (back)!
    (0.5 + x.atan2(-y) / TAU).rem_euclid(1.0)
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

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with even `half_periods` around `[0..1]`,
/// guaranteeing 100% seam-free periodic wrapping inside clamped atlas sub-tiles.
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

fn compute_tri_uvs(kind: HoodsorcererPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);

    match kind {
        HoodsorcererPartKind::Robe => {
            let is_under = navg.z < -0.60 && c.z < -1.80;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let t_sk = ((-0.70 - p[i].z) / 1.14).clamp(0.0, 1.0);
                let yc = 0.30 * t_sk;
                let u_a = azimuth_front_center_u(p[i].x + 0.02 * t_sk, p[i].y - yc);
                let tv = if is_under {
                    0.985
                } else {
                    ((1.66 - p[i].z) / 3.50).clamp(0.01, 0.955)
                };
                out[i] = [u_a, (YA1_0 + 4.0 + tv * (YA1_1 - YA1_0 - 8.0)) / ATLAS_F];
            }
            unwrap_tri_u(&mut out);
            out
        }
        HoodsorcererPartKind::Mantle => {
            let r_vec = Vec3::new(c.x, c.y, 0.0);
            let r_dir = r_vec.normalize_or(Vec3::NEG_Y);
            let is_under = navg.z < -0.35 && navg.dot(r_dir) < 0.15;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let th = p[i].x.atan2(-p[i].y);
                let u_a = (0.5 + th / TAU).rem_euclid(1.0);
                let (st, ct) = th.sin_cos();
                let z_hem = 1.295 * (st * st)
                    + if ct >= 0.0 {
                        0.675 * ct.max(0.0).powf(1.35)
                    } else {
                        0.430 * (-ct).max(0.0).powf(1.35)
                    }
                    - 0.035 * (2.0 * th).sin().powi(2);
                let r_hem = (0.855 * st).hypot(0.433 * ct);
                let r_neck = (0.245 * st).hypot(0.220 * ct);
                let r_cur = p[i].x.hypot(p[i].y);
                let s_r = ((r_cur - r_neck) / (r_hem - r_neck).max(0.12)).clamp(0.0, 1.0);
                let s_z = ((1.830 - p[i].z) / (1.830 - z_hem).max(0.25)).clamp(0.0, 1.0);
                let s_drape = (0.45 * s_r + 0.55 * s_z).clamp(0.0, 1.0);
                let tv = if is_under { 0.95 } else { 0.02 + 0.84 * s_drape };
                out[i] = [u_a, (YA2_0 + 4.0 + tv * (YA2_1 - YA2_0 - 8.0)) / ATLAS_F];
            }
            unwrap_tri_u(&mut out);
            out
        }
        HoodsorcererPartKind::Hood => {
            let mut raw_lu = [0.0f32; 3];
            for i in 0..3 {
                // Depth-invariant front-face projection keeps recessed dark eye cavities
                // aligned millimeter-for-millimeter with the sculpted 3D eye sockets!
                let t_up = ((p[i].z - 2.15) / 0.50).clamp(0.0, 1.0);
                let yc = 0.025 + 0.155 * t_up;
                let dx = p[i].x;
                let dy = p[i].y - yc;
                let fg = 1.0 - smoothstep(0.01, 0.08, p[i].y);
                let cg = 1.0 - smoothstep(0.12, 0.18, dx.abs());
                let eg = smoothstep(1.98, 2.04, p[i].z) * (1.0 - smoothstep(2.20, 2.26, p[i].z));
                let dy_eff = dy + (-0.22 - dy) * (fg * cg * eg);
                raw_lu[i] = azimuth_front_center_u(dx, dy_eff);
            }
            let lo = raw_lu[0].min(raw_lu[1]).min(raw_lu[2]);
            let hi = raw_lu[0].max(raw_lu[1]).max(raw_lu[2]);
            if hi - lo > 0.5 {
                // Keep triangles crossing the rear midline seamless without stretching
                for u_v in &mut raw_lu {
                    if *u_v < 0.5 {
                        *u_v = 0.996;
                    }
                }
            }
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let tv = ((2.710 - p[i].z) / 1.030).clamp(0.0, 1.0);
                out[i] = [
                    (XB_0 + 4.0 + raw_lu[i] * (XB_1 - XB_0 - 8.0)) / ATLAS_F,
                    (YB_0 + 4.0 + tv * (YB_1 - YB_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        HoodsorcererPartKind::EyeL | HoodsorcererPartKind::EyeR => {
            let (ec, rx, rz, in_bias) = if kind == HoodsorcererPartKind::EyeL {
                (Vec3::new(-0.068, -0.054, 2.114), 0.031f32, 0.038f32, -0.10f32)
            } else {
                (Vec3::new(0.064, -0.057, 2.114), 0.028f32, 0.035f32, 0.10f32)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let dx = ((p[i].x - ec.x) / rx + in_bias).clamp(-0.95, 0.95);
                let dz = ((ec.z - p[i].z) / rz).clamp(-0.95, 0.95);
                out[i] = [
                    (XC1_0 + (0.5 + 0.45 * dx) * (XC1_1 - XC1_0)) / ATLAS_F,
                    (YC1_0 + (0.5 + 0.45 * dz) * (YC1_1 - YC1_0)) / ATLAS_F,
                ];
            }
            out
        }
        HoodsorcererPartKind::EyeRimL | HoodsorcererPartKind::EyeRimR => {
            let ec = if kind == HoodsorcererPartKind::EyeRimL {
                Vec3::new(-0.068, -0.119, 2.118)
            } else {
                Vec3::new(0.064, -0.121, 2.118)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - ec.z).atan2(p[i].x - ec.x) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = 0.55 - 0.12 * n[i].y.clamp(-1.0, 1.0);
                out[i] = [
                    (XC2_0 + 4.0 + lu * (XC2_1 - XC2_0 - 8.0)) / ATLAS_F,
                    (YC2_0 + 4.0 + lv * (YC2_1 - YC2_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        HoodsorcererPartKind::HatBrim => {
            let (sa, ca) = 20.0f32.to_radians().sin_cos();
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let lx = p[i].x;
                let dy = p[i].y - 0.236;
                let dz = p[i].z - 2.648;
                let ly = dy * ca - dz * sa;
                let lz = dy * sa + dz * ca;
                let ang = azimuth_front_center_u(lx, ly);
                let lu = ping_pong_u(ang, 2.0);
                let r_loc = (lx / 0.405).hypot(ly / 0.362);
                let lv = if lz >= 0.0 {
                    (0.08 + 0.44 * ((r_loc - 0.62) / 0.40).clamp(0.0, 1.0)).clamp(0.05, 0.52)
                } else {
                    (0.52 + 0.42 * ((1.02 - r_loc) / 0.40).clamp(0.0, 1.0)).clamp(0.52, 0.95)
                };
                out[i] = [
                    (XC2_0 + 4.0 + lu * (XC2_1 - XC2_0 - 8.0)) / ATLAS_F,
                    (YC2_0 + 4.0 + lv * (YC2_1 - YC2_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        HoodsorcererPartKind::HatSpire => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let tv = ((3.110 - p[i].z) / 0.525).clamp(0.02, 0.96);
                let yc = 0.240 + 0.340 * (1.0 - tv).powf(1.35);
                let ang = (azimuth_front_center_u(p[i].x, p[i].y - yc) + 0.25).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                out[i] = [
                    (XC3_0 + 4.0 + lu * (XC3_1 - XC3_0 - 8.0)) / ATLAS_F,
                    (YC3_0 + 4.0 + tv * (YC3_1 - YC3_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        HoodsorcererPartKind::SleeveL | HoodsorcererPartKind::SleeveR => {
            let side = if kind == HoodsorcererPartKind::SleeveL { -1.0f32 } else { 1.0f32 };
            let (sa, ca) = (-side * 124.0f32).to_radians().sin_cos();
            let c_dx = c.x - side * 0.410;
            let c_dz = c.z - 1.345;
            let c_lz = -c_dx * sa + c_dz * ca;
            let is_cuff_in = c_lz > 1.136;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let dx = p[i].x - side * 0.410;
                let dy = p[i].y;
                let dz = p[i].z - 1.345;
                let lx = dx * ca + dz * sa;
                let lz = -dx * sa + dz * ca;
                let ang = (dy.atan2(side * lx) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = if is_cuff_in { 0.94 } else { (lz / 1.32).clamp(0.02, 0.84) };
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD1_0 + 4.0 + lv * (YD1_1 - YD1_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        HoodsorcererPartKind::MittenL | HoodsorcererPartKind::MittenR => {
            let side = if kind == HoodsorcererPartKind::MittenL { -1.0f32 } else { 1.0f32 };
            let (xc, yc, zc) = (side * 1.48, 0.015f32, 0.58f32);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - zc).atan2(side * (p[i].x - xc)) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let s_val = (((p[i].y - yc) / 0.09) * 0.36 + n[i].y * 0.78).clamp(-1.0, 1.0);
                let lv = (0.50 + 0.44 * s_val).clamp(0.05, 0.95);
                out[i] = [
                    (XD2_0 + 4.0 + lu * (XD2_1 - XD2_0 - 8.0)) / ATLAS_F,
                    (YD2_0 + 4.0 + lv * (YD2_1 - YD2_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
    }
}

// =============================================================================
// Anatomical Dominant-Bone CPA Skin-Weight Transfer (21 Bones, ZERO Cross-Limb Spikes!)
//   Original `MAT_mCagouSorcier` 21-bone skeleton mapping:
//     - Robe/Waist/Tail:  bones[0, 3, 6, 14]
//     - Shoulder Mantle:  bones[3, 15, 16, 17, 18]
//     - Hood & Eyes:      bone[13] (flared crown smoothly joins bone[11])
//     - Crooked Hat:      bones[11, 12]
//     - Right Sleeve:     bones[1, 7, 19]    | Left Sleeve:  bones[2, 8, 20]
//     - Right Mitten:     bones[4, 9]        | Left Mitten:  bones[5, 10]
// =============================================================================

struct WeightBucket {
    verts: Vec<Vec3>,
    weights: Vec<Vec<(u8, f32)>>,
}

impl WeightBucket {
    fn from_bone_mask(orig_verts: &[Vec3], orig_weights: &[Vec<(u8, f32)>], allowed: &[u8]) -> Self {
        let n = orig_verts.len().min(orig_weights.len());
        let mut verts = Vec::new();
        let mut weights = Vec::new();
        for i in 0..n {
            let dom = orig_weights[i]
                .iter()
                .copied()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(b, _)| b);
            if let Some(b) = dom {
                if allowed.contains(&b) {
                    verts.push(orig_verts[i]);
                    weights.push(orig_weights[i].clone());
                }
            }
        }
        Self { verts, weights }
    }

    fn transfer(
        &self,
        fallback_verts: &[Vec3],
        fallback_weights: &[Vec<(u8, f32)>],
        query: &[Vec3],
    ) -> Vec<Vec<(u8, f32)>> {
        if !self.verts.is_empty() {
            crate::rework_mesh::transfer_skin_weights(&self.verts, &self.weights, query)
        } else {
            crate::rework_mesh::transfer_skin_weights(fallback_verts, fallback_weights, query)
        }
    }
}

struct HoodsorcererWeightBuckets {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    robe: WeightBucket,
    mantle: WeightBucket,
    hood_crown: WeightBucket,
    hood_face: WeightBucket,
    hat_brim: WeightBucket,
    hat_spire: WeightBucket,
    sleeve_l: WeightBucket,
    sleeve_r: WeightBucket,
    mitten_l: WeightBucket,
    mitten_r: WeightBucket,
}

impl HoodsorcererWeightBuckets {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        if orig_mesh.vertices.is_empty() || deform.weights.is_empty() {
            return None;
        }
        let all_v: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let all_w = deform.weights.clone();
        Some(Self {
            robe: WeightBucket::from_bone_mask(&all_v, &all_w, &[0, 3, 6, 14]),
            mantle: WeightBucket::from_bone_mask(&all_v, &all_w, &[3, 15, 16, 17, 18]),
            hood_crown: WeightBucket::from_bone_mask(&all_v, &all_w, &[11, 13]),
            hood_face: WeightBucket::from_bone_mask(&all_v, &all_w, &[13]),
            hat_brim: WeightBucket::from_bone_mask(&all_v, &all_w, &[11]),
            hat_spire: WeightBucket::from_bone_mask(&all_v, &all_w, &[11, 12]),
            sleeve_l: WeightBucket::from_bone_mask(&all_v, &all_w, &[2, 8, 20]),
            sleeve_r: WeightBucket::from_bone_mask(&all_v, &all_w, &[1, 7, 19]),
            mitten_l: WeightBucket::from_bone_mask(&all_v, &all_w, &[5, 10]),
            mitten_r: WeightBucket::from_bone_mask(&all_v, &all_w, &[4, 9]),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: HoodsorcererPartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            HoodsorcererPartKind::Robe => self.robe.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::Mantle => self.mantle.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::Hood => self.hood_crown.transfer(&self.all_v, &self.all_w, query_pos),
            // Keep both deeply inset eyeballs AND both smooth 3D elliptical cloth eye rim collars
            // rigidly bound to the exact hood/eye bone (`bone[13]`) for ZERO socket separation!
            HoodsorcererPartKind::EyeL | HoodsorcererPartKind::EyeRimL => {
                let w = self.hood_face.transfer(
                    &self.all_v,
                    &self.all_w,
                    &[Vec3::new(-0.068, -0.085, 2.114)],
                );
                vec![w.into_iter().next().unwrap_or_else(|| vec![(13, 1.0)]); query_pos.len()]
            }
            HoodsorcererPartKind::EyeR | HoodsorcererPartKind::EyeRimR => {
                let w = self.hood_face.transfer(
                    &self.all_v,
                    &self.all_w,
                    &[Vec3::new(0.064, -0.085, 2.114)],
                );
                vec![w.into_iter().next().unwrap_or_else(|| vec![(13, 1.0)]); query_pos.len()]
            }
            HoodsorcererPartKind::HatBrim => self.hat_brim.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::HatSpire => self.hat_spire.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::SleeveL => self.sleeve_l.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::SleeveR => self.sleeve_r.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::MittenL => self.mitten_l.transfer(&self.all_v, &self.all_w, query_pos),
            HoodsorcererPartKind::MittenR => self.mitten_r.transfer(&self.all_v, &self.all_w, query_pos),
        }
    }
}

/// Normalize `(bone, weight)` pairs cleanly to sum to `1.0`.
fn normalize_weights(mut ws: Vec<(u8, f32)>) -> Vec<(u8, f32)> {
    ws.retain(|&(_, w)| w > 1e-4);
    if ws.is_empty() {
        return vec![(0, 1.0)];
    }
    let inv = 1.0 / ws.iter().map(|&(_, w)| w).sum::<f32>();
    for (_, w) in &mut ws {
        *w *= inv;
    }
    ws
}

/// Standalone analytical 21-bone fallback used only when an `orig_mesh` has no `DeformSet`
/// (e.g., unit tests without live CPA game archives). Matches `bones_obj0.txt` bounds 1:1.
fn fallback_weights(kind: HoodsorcererPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        HoodsorcererPartKind::EyeL
        | HoodsorcererPartKind::EyeR
        | HoodsorcererPartKind::EyeRimL
        | HoodsorcererPartKind::EyeRimR => vec![(13, 1.0)],
        HoodsorcererPartKind::Hood => {
            let t_hat = smoothstep(2.24, 2.40, p.z);
            normalize_weights(vec![(13, 1.0 - t_hat), (11, t_hat)])
        }
        HoodsorcererPartKind::HatBrim => vec![(11, 1.0)],
        HoodsorcererPartKind::HatSpire => {
            let t_tip = smoothstep(2.68, 2.86, p.z);
            normalize_weights(vec![(11, 1.0 - t_tip), (12, t_tip)])
        }
        HoodsorcererPartKind::Robe => {
            if p.z < -0.72 {
                let t_tail = smoothstep(-0.72, -0.92, p.z);
                normalize_weights(vec![(6, t_tail), (14, 1.0 - t_tail)])
            } else if p.z < -0.36 {
                let t_mid = smoothstep(-0.46, -0.30, p.z);
                normalize_weights(vec![(14, 1.0 - t_mid), (0, t_mid)])
            } else if p.z < 0.72 {
                let t_up = smoothstep(0.32, 0.78, p.z);
                normalize_weights(vec![(0, 1.0 - t_up), (3, t_up)])
            } else {
                vec![(3, 1.0)]
            }
        }
        HoodsorcererPartKind::Mantle => {
            let t_wing = smoothstep(0.34, 0.62, p.x.abs());
            let wing_bone = if p.x >= 0.0 { 17u8 } else { 18u8 };
            let t_back = smoothstep(0.24, 0.38, p.y) * smoothstep(1.25, 0.85, p.z);
            let t_front = smoothstep(-0.24, -0.38, p.y) * smoothstep(1.15, 0.82, p.z);
            let w_core = (1.0 - t_wing).max(0.0) * (1.0 - t_back.max(t_front)).max(0.0);
            normalize_weights(vec![
                (3, w_core + 0.15 * (1.0 - t_wing)),
                (wing_bone, t_wing),
                (15, t_back * (1.0 - t_wing)),
                (16, t_front * (1.0 - t_wing)),
            ])
        }
        HoodsorcererPartKind::SleeveR => {
            let t_fore = smoothstep(0.76, 1.02, p.x);
            let t_droop = smoothstep(0.86, 0.60, p.z)
                * smoothstep(0.62, 0.78, p.x)
                * (1.0 - smoothstep(1.12, 1.32, p.x));
            normalize_weights(vec![
                (1, (1.0 - t_fore) * (1.0 - t_droop)),
                (7, t_fore * (1.0 - t_droop)),
                (19, t_droop),
            ])
        }
        HoodsorcererPartKind::SleeveL => {
            let t_fore = smoothstep(0.76, 1.02, -p.x);
            let t_droop = smoothstep(0.86, 0.60, p.z)
                * smoothstep(0.62, 0.78, -p.x)
                * (1.0 - smoothstep(1.12, 1.32, -p.x));
            normalize_weights(vec![
                (2, (1.0 - t_fore) * (1.0 - t_droop)),
                (8, t_fore * (1.0 - t_droop)),
                (20, t_droop),
            ])
        }
        HoodsorcererPartKind::MittenR => {
            let t_tip = smoothstep(1.42, 1.62, p.x) * (1.0 - smoothstep(0.58, 0.72, p.z));
            normalize_weights(vec![(9, 1.0 - t_tip), (4, t_tip)])
        }
        HoodsorcererPartKind::MittenL => {
            let t_tip = smoothstep(1.42, 1.62, -p.x) * (1.0 - smoothstep(0.58, 0.72, p.z));
            normalize_weights(vec![(10, 1.0 - t_tip), (5, t_tip)])
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedHoodsorcererTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodsorcerer PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodsorcerer png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodsorcerer png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodsorcerer PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_hoodsorcerer_textures() -> &'static BakedHoodsorcererTextures {
    static CACHE: OnceLock<BakedHoodsorcererTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(HOODSORCERER_ALBEDO_PNG)])
            .expect("hoodsorcerer MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(HOODSORCERER_PBR_PNG)])
            .expect("hoodsorcerer MaterialCraft pbr atlas");
        BakedHoodsorcererTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the ONE 1024×1024 MaterialCraft PBR material slot for
/// `MAT_mCagouSorcier` (`charact/cagsorcier.gf`) -> 1 single opaque draw call!
fn get_or_register_hoodsorcerer_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == HOODSORCERER_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_hoodsorcerer_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: HOODSORCERER_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/hoodsorcerer_pbr.gf".into(),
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
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 1.30,
            normal_strength: 1.15,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the 21-bone Hoodsorcerer / Hoodoo (`MAT_mCagouSorcier` obj[0],
/// `charact/cagsorcier.gf`, `353` verts / `674` tris, `21` bones). Skips stub meshes.
pub(super) fn try_build_hoodsorcerer_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 21 || orig_mesh.vertices.len() < 240 {
        return None;
    }
    let material = get_or_register_hoodsorcerer_material(scene);
    let buckets = HoodsorcererWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_hoodsorcerer_geometry(material, buckets.as_ref()))
}

fn build_hoodsorcerer_geometry(
    material: usize,
    buckets: Option<&HoodsorcererWeightBuckets>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_hoodsorcerer_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut weights = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let part_tag = part.kind as u8;
        let part_start = vertices.len();
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_tri_uvs(part.kind, p_local, n_local);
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
                    vertices.push(parsed.positions[vi]);
                    normals.push(n_vec);
                    idx
                });
                corners.push((out_idx, uvs[k]));
            }
        }
        let part_verts = &vertices[part_start..];
        if let Some(b) = buckets {
            weights.extend(b.transfer_part(part.kind, part_verts));
        } else {
            weights.extend(part_verts.iter().map(|&pos| fallback_weights(part.kind, pos)));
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
    fn sculta_hoodsorcerer_parses_lean_and_weights_all_21_bones() {
        let parsed = parsed_hoodsorcerer_obj();
        assert_eq!(
            parsed.parts.len(),
            13,
            "expected robe, mantle, hood, 2 eye rims, 2 eyes, hat brim, hat spire, 2 sleeves, 2 mittens"
        );
        let mesh = build_hoodsorcerer_geometry(0, None);
        assert_eq!(mesh.parts.len(), 1, "Hoodsorcerer must render in ONE single opaque draw call");
        let tris = mesh.parts[0].corners.len() / 3;
        assert!(
            (3_200..=3_800).contains(&tris),
            "expected lean 3,200..3,800-tri Hoodsorcerer mesh, got {tris}"
        );
        assert_eq!(mesh.vertices.len(), mesh.normals.len());
        assert_eq!(mesh.vertices.len(), mesh.weights.len());

        let mut bone_hits = [0usize; 21];
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in mesh.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 21, "invalid bone index {b}");
                if w > 0.20 {
                    bone_hits[b as usize] += 1;
                }
            }
            assert!((mesh.normals[i].length() - 1.0).abs() < 1e-3);
            lo = lo.min(mesh.vertices[i]);
            hi = hi.max(mesh.vertices[i]);
        }
        for (b, &cnt) in bone_hits.iter().enumerate() {
            assert!(cnt >= 8, "Hoodsorcerer bone {b} must influence >=8 verts, got {cnt}");
        }

        // Exact original `MAT_mCagouSorcier` obj[0] rest bounds:
        // lo = [-1.755, -0.452, -1.840] .. hi = [+1.755, +1.055, +3.109]
        assert!((lo.x - (-1.755)).abs() < 0.04, "min X out of range: {}", lo.x);
        assert!((hi.x - 1.755).abs() < 0.04, "max X out of range: {}", hi.x);
        assert!((lo.y - (-0.452)).abs() < 0.04, "min Y out of range: {}", lo.y);
        assert!((hi.y - 1.055).abs() < 0.04, "max Y out of range: {}", hi.y);
        assert!((lo.z - (-1.840)).abs() < 0.02, "bottom skirt Z must rest near -1.840, got {}", lo.z);
        assert!((hi.z - 3.109).abs() < 0.02, "wizard hat tip Z must reach near +3.109, got {}", hi.z);

        // Verify thick 3D sculpted hat brim & recessed eyes behind smooth 3D eye rims!
        let part_bounds = |k: HoodsorcererPartKind| -> (Vec3, Vec3) {
            let part = parsed.parts.iter().find(|p| p.kind == k).expect("part present");
            let (mut plo, mut phi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for tri in &part.tris {
                for &(vi, _) in tri {
                    plo = plo.min(parsed.positions[vi]);
                    phi = phi.max(parsed.positions[vi]);
                }
            }
            (plo, phi)
        };
        let (brim_lo, brim_hi) = part_bounds(HoodsorcererPartKind::HatBrim);
        assert!(
            brim_hi.z - brim_lo.z > 0.20,
            "tilted 3D sculpted hat brim must have substantial vertical volume, got {}",
            brim_hi.z - brim_lo.z
        );
        let (eye_l_lo, _) = part_bounds(HoodsorcererPartKind::EyeL);
        let (rim_l_lo, _) = part_bounds(HoodsorcererPartKind::EyeRimL);
        assert!(
            eye_l_lo.y > rim_l_lo.y + 0.015,
            "left eyeball front ({}) must sit cleanly recessed behind 3D eye rim ({})",
            eye_l_lo.y,
            rim_l_lo.y
        );
        let (eye_r_lo, _) = part_bounds(HoodsorcererPartKind::EyeR);
        let (rim_r_lo, _) = part_bounds(HoodsorcererPartKind::EyeRimR);
        assert!(
            eye_r_lo.y > rim_r_lo.y + 0.015,
            "right eyeball front ({}) must sit cleanly recessed behind 3D eye rim ({})",
            eye_r_lo.y,
            rim_r_lo.y
        );
    }

    #[test]
    fn materialcraft_hoodsorcerer_atlas_has_burlap_stars_moss_stitches_and_eyes() {
        let baked = baked_hoodsorcerer_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let crimson_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 95 && px[1] < 65 && px[2] < 78 && px[0] > px[1] + 45)
            .count();
        let moss_px = a
            .chunks_exact(4)
            .filter(|px| px[1] > 80 && px[1] > px[0] + 8 && px[1] > px[2] + 35)
            .count();
        let tan_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 140 && px[1] > 110 && px[2] < 120 && px[0] > px[1] + 15)
            .count();
        let eye_glow_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 195 && px[1] > 195 && px[2] > 185 && px[3] > 25)
            .count();
        let gold_metallic_px = p
            .chunks_exact(4)
            .filter(|px| px[2] >= 75 && px[3] <= 135)
            .count();
        let gloss_eye_px = p.chunks_exact(4).filter(|px| px[3] < 45).count();
        let matte_burlap_px = p.chunks_exact(4).filter(|px| px[3] > 190).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 10 || (px[1] as i32 - 128).abs() > 10)
            .count();

        assert!(crimson_px > 260_000, "expected crimson burlap robe, sleeves & wizard spire, got {crimson_px}");
        assert!(moss_px > 100_000, "expected moss-green trim, hat brim, eye mask & cuffs, got {moss_px}");
        assert!(tan_px > 240_000, "expected warm tan-ochre hood, mantle & crescent mittens, got {tan_px}");
        assert!(eye_glow_px > 4_000, "expected glossy glowing white Hoodlum eyes, got {eye_glow_px}");
        assert!(gold_metallic_px > 35_000, "expected metallic-sheen golden stars & crescent moons, got {gold_metallic_px}");
        assert!(gloss_eye_px > 12_000, "expected glossy low-roughness eyeballs, got {gloss_eye_px}");
        assert!(matte_burlap_px > 800_000, "expected matte coarse woven burlap, got {matte_burlap_px}");
        assert!(tilted_normals > 350_000, "expected rich burlap weave, stitches & painted motif normals, got {tilted_normals}");
    }

    #[test]
    fn dominant_bone_buckets_isolate_limbs_without_cross_bleed() {
        // Synthetic 21-bone rest cloud placed at representative centers from `bones_obj0.txt`
        let bone_centers: [(u8, Vec3); 21] = [
            (0, Vec3::new(0.0, 0.0, 0.0)),
            (1, Vec3::new(0.70, 0.0, 1.22)),
            (2, Vec3::new(-0.70, 0.0, 1.22)),
            (3, Vec3::new(0.0, 0.0, 1.30)),
            (4, Vec3::new(1.58, 0.04, 0.48)),
            (5, Vec3::new(-1.58, 0.04, 0.48)),
            (6, Vec3::new(0.0, 0.30, -1.40)),
            (7, Vec3::new(1.10, 0.0, 0.84)),
            (8, Vec3::new(-1.10, 0.0, 0.84)),
            (9, Vec3::new(1.42, -0.05, 0.63)),
            (10, Vec3::new(-1.42, -0.05, 0.63)),
            (11, Vec3::new(0.0, 0.24, 2.52)),
            (12, Vec3::new(0.0, 0.38, 2.94)),
            (13, Vec3::new(0.0, 0.0, 2.08)),
            (14, Vec3::new(0.0, 0.0, -0.55)),
            (15, Vec3::new(0.0, 0.38, 0.80)),
            (16, Vec3::new(0.0, -0.40, 0.80)),
            (17, Vec3::new(0.56, 0.0, 1.43)),
            (18, Vec3::new(-0.56, 0.0, 1.43)),
            (19, Vec3::new(0.92, 0.0, 0.50)),
            (20, Vec3::new(-0.92, 0.0, 0.50)),
        ];
        let all_v: Vec<Vec3> = bone_centers.iter().map(|&(_, p)| p).collect();
        let all_w: Vec<Vec<(u8, f32)>> = bone_centers.iter().map(|&(b, _)| vec![(b, 1.0)]).collect();
        let buckets = HoodsorcererWeightBuckets {
            robe: WeightBucket::from_bone_mask(&all_v, &all_w, &[0, 3, 6, 14]),
            mantle: WeightBucket::from_bone_mask(&all_v, &all_w, &[3, 15, 16, 17, 18]),
            hood_crown: WeightBucket::from_bone_mask(&all_v, &all_w, &[11, 13]),
            hood_face: WeightBucket::from_bone_mask(&all_v, &all_w, &[13]),
            hat_brim: WeightBucket::from_bone_mask(&all_v, &all_w, &[11]),
            hat_spire: WeightBucket::from_bone_mask(&all_v, &all_w, &[11, 12]),
            sleeve_l: WeightBucket::from_bone_mask(&all_v, &all_w, &[2, 8, 20]),
            sleeve_r: WeightBucket::from_bone_mask(&all_v, &all_w, &[1, 7, 19]),
            mitten_l: WeightBucket::from_bone_mask(&all_v, &all_w, &[5, 10]),
            mitten_r: WeightBucket::from_bone_mask(&all_v, &all_w, &[4, 9]),
            all_v,
            all_w,
        };

        let check_allowed = |kind: HoodsorcererPartKind, allowed: &[u8]| {
            let parsed = parsed_hoodsorcerer_obj();
            let part = parsed.parts.iter().find(|p| p.kind == kind).expect("part");
            let pts: Vec<Vec3> = part.tris.iter().map(|t| parsed.positions[t[0].0]).collect();
            for ws in buckets.transfer_part(kind, &pts) {
                for (b, w) in ws {
                    if w > 1e-4 {
                        assert!(
                            allowed.contains(&b),
                            "part {kind:?} bled onto unexpected bone {b} (allowed {allowed:?})"
                        );
                    }
                }
            }
        };

        check_allowed(HoodsorcererPartKind::Robe, &[0, 3, 6, 14]);
        check_allowed(HoodsorcererPartKind::Mantle, &[3, 15, 16, 17, 18]);
        check_allowed(HoodsorcererPartKind::Hood, &[11, 13]);
        check_allowed(HoodsorcererPartKind::EyeL, &[13]);
        check_allowed(HoodsorcererPartKind::EyeR, &[13]);
        check_allowed(HoodsorcererPartKind::EyeRimL, &[13]);
        check_allowed(HoodsorcererPartKind::EyeRimR, &[13]);
        check_allowed(HoodsorcererPartKind::HatBrim, &[11]);
        check_allowed(HoodsorcererPartKind::HatSpire, &[11, 12]);
        check_allowed(HoodsorcererPartKind::SleeveL, &[2, 8, 20]);
        check_allowed(HoodsorcererPartKind::SleeveR, &[1, 7, 19]);
        check_allowed(HoodsorcererPartKind::MittenL, &[5, 10]);
        check_allowed(HoodsorcererPartKind::MittenR, &[4, 9]);
    }
}
