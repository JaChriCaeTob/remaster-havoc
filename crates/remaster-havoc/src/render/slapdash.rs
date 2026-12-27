//! High-fidelity Slapdash / Hoodblaster (`ODA_mBaffeSimple` obj[0] 12-bone body
//! `charact/cagbaffe.gf` + obj[1] 3-bone giant slapping paddle `charact/cagbaffe_baffe.gf`,
//! 15 levels · 52 instances, Dev Playground Bay #29) authored with Sculta
//! (`assets/slapdash_body.sculta` -> `assets/slapdash_body.obj`,
//! `assets/slapdash_paddle.sculta` -> `assets/slapdash_paddle.obj`) and paired with ONE
//! shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space normal atlas
//! (`assets/slapdash_{albedo,pbr}.png` -> 1 opaque draw call per mesh!).
//!
//! - **Slapdash Body (`3,888` tris, 11 watertight parts, 1 single opaque draw call):**
//!   faithful hunched, pot-bellied Rayman 3 Hoodlum burlap silhouette matching exact
//!   12-bone `ODA_mBaffeSimple` obj[0] rest bounds (`X[-1.784..+1.759]`, `Y[-1.279..+0.847]`,
//!   `Z[-1.080..+1.518]`):
//!   ruffled flared crimson-and-olive burlap sack cloak with pinched golden whip-stitched
//!   hem seam and sagging floor-sweeping olive skirt reaching cleanly to `z = -1.080`
//!   (NO feet — faithful to the original 2003 Slapdash!), draped V-bib olive shoulder
//!   collar, smooth noise-free crooked bulbous potato-sack hood with jutting stitched mouth
//!   snout and gently graded concave pitch-black eye cavities, TWO dedicated smooth
//!   elliptical 3D stitched crimson cloth grommet torus collars (`slapdash_rim_l` /
//!   `slapdash_rim_r`) seated flush against the curved hood contour and fusing cleanly at
//!   the central nose bridge, deeply inset asymmetric glossy sapphire-blue eyeballs
//!   (`-X` big, `+X` small) seated solidly inside the dark sockets, flared bent olive
//!   trumpet bell sleeves hitting the exact elbow span, and plump stitched crimson-and-cream
//!   pillow mitten hands with opposable thumbs.
//! - **Giant Slapping Paddle (`1,164` tris, 4 watertight parts, 1 single opaque draw call):**
//!   faithful 3-bone `ODA_mBaffeSimple` obj[1] rest space (`X[-0.846..+0.556]`,
//!   `Y[-0.988..+0.329]`, `Z[-1.361..+3.357]`):
//!   crooked rough-hewn walnut timber shaft (`bone[0]`) with carved wooden collar flange,
//!   flared hammered tarnished brass ferrule (`bone[2]`) with baked domed rivets, and an
//!   oversized cupped crimson-and-cream quilted slapping mitten + curled thumb (`bone[1]`)
//!   with continuous golden twine whip-stitching around the entire perimeter seam.
//! - **Anatomical CPA Skin-Weight Transfer:**
//!   transfers exact 12-bone body & 3-bone paddle weights directly from `orig_mesh.vertices`
//!   and `orig_mesh.deform.weights` via region-bucketed `rework_mesh::transfer_skin_weights`,
//!   keeping isolated limbs (hands, hood/eyes, lower skirt hem, low-hanging paddle thumb)
//!   strictly bounded so walking, charging, winding-up, and slapping animations remain 100%
//!   spike-free and faithful to 2003 Rayman 3!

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

const SLAPDASH_BODY_OBJ: &str = include_str!("../../assets/slapdash_body.obj");
const SLAPDASH_PADDLE_OBJ: &str = include_str!("../../assets/slapdash_paddle.obj");
const SLAPDASH_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/slapdash_albedo.png");
const SLAPDASH_PBR_PNG: &[u8] = include_bytes!("../../assets/slapdash_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const ATLAS_F: f32 = ATLAS_SIZE as f32;
const SLAPDASH_ALBEDO_TEX_PATH: &str = "procedural/slapdash_albedo.gf";

// Exact shared 1024×1024 atlas pixel coordinates matching `pack_atlas.py`
const YA0_0: f32 = 0.0;
const YA0_1: f32 = 90.0;
const YA1_0: f32 = 94.0;
const YA1_1: f32 = 446.0;
const YB_0: f32 = 458.0;
const YB_1: f32 = 738.0;
const XB_0: f32 = 4.0;
const XB_1: f32 = 636.0;
const YC1_0: f32 = 458.0;
const YC1_1: f32 = 596.0;
const XC1_0: f32 = 650.0;
const XC1_1: f32 = 832.0;
const YC2_0: f32 = 458.0;
const YC2_1: f32 = 596.0;
const XC2_0: f32 = 844.0;
const XC2_1: f32 = 1022.0;
const YC3_0: f32 = 606.0;
const YC3_1: f32 = 738.0;
const XC3_0: f32 = 650.0;
const XC3_1: f32 = 1022.0;
const YD_0: f32 = 752.0;
const YD_1: f32 = 1022.0;
const XD1_0: f32 = 2.0;
const XD1_1: f32 = 452.0;
const XD2_0: f32 = 464.0;
const XD2_1: f32 = 756.0;
const XD3_0: f32 = 768.0;
const XD3_1: f32 = 1022.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyPartKind {
    Cloak,
    Collar,
    Hood,
    RimL,
    RimR,
    EyeL,
    EyeR,
    SleeveL,
    SleeveR,
    HandL,
    HandR,
}

impl BodyPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "slapdash_cloak" => Some(Self::Cloak),
            "slapdash_collar" => Some(Self::Collar),
            "slapdash_hood" => Some(Self::Hood),
            "slapdash_rim_l" => Some(Self::RimL),
            "slapdash_rim_r" => Some(Self::RimR),
            "slapdash_eye_l" => Some(Self::EyeL),
            "slapdash_eye_r" => Some(Self::EyeR),
            "slapdash_sleeve_l" => Some(Self::SleeveL),
            "slapdash_sleeve_r" => Some(Self::SleeveR),
            "slapdash_hand_l" => Some(Self::HandL),
            "slapdash_hand_r" => Some(Self::HandR),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::RimL | Self::RimR | Self::EyeL | Self::EyeR => -1.1,
            Self::Hood => 0.15,
            _ => 0.36,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaddlePartKind {
    Pole,
    Ferrule,
    Mitten,
    Thumb,
}

impl PaddlePartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "paddle_pole" => Some(Self::Pole),
            "paddle_ferrule" => Some(Self::Ferrule),
            "paddle_mitten" => Some(Self::Mitten),
            "paddle_thumb" => Some(Self::Thumb),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::Ferrule | Self::Pole => 0.52,
            Self::Mitten | Self::Thumb => 0.32,
        }
    }
}

struct ParsedPart<K> {
    kind: K,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedObj<K> {
    positions: Vec<Vec3>,
    parts: Vec<ParsedPart<K>>,
}

fn parsed_body_obj() -> &'static ParsedObj<BodyPartKind> {
    static CACHE: OnceLock<ParsedObj<BodyPartKind>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_sculta_obj(SLAPDASH_BODY_OBJ, BodyPartKind::from_obj_name, BodyPartKind::crease_cos)
    })
}

fn parsed_paddle_obj() -> &'static ParsedObj<PaddlePartKind> {
    static CACHE: OnceLock<ParsedObj<PaddlePartKind>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_sculta_obj(SLAPDASH_PADDLE_OBJ, PaddlePartKind::from_obj_name, PaddlePartKind::crease_cos)
    })
}

fn parse_sculta_obj<K: Copy>(
    obj_src: &str,
    parse_kind: fn(&str) -> Option<K>,
    crease_fn: fn(K) -> f32,
) -> ParsedObj<K> {
    let mut positions = Vec::with_capacity(1800);
    let mut normals = Vec::with_capacity(3200);
    let mut raw_parts: Vec<(K, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in obj_src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = parse_kind(rest.trim()) {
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
        let crease_cos = crease_fn(kind);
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
// Analytical UV Mapping onto ONE Shared 1024×1024 MaterialCraft Slapdash Atlas
//   Region A0: u[0..1] (Repeat), v[0.000..0.088] — Folded Olive Burlap Shoulder Collar
//   Region A1: u[0..1] (Repeat), v[0.092..0.436] — Crimson Burlap Cloak + Whip-Stitched Olive Hem
//   Region B:  u[0.004..0.621],  v[0.447..0.721] — Smooth Olive Hood + Pitch-Black Eye Cavities + Stitched Mouth
//   Region C1: u[0.635..0.813],  v[0.447..0.582] — Glossy Deeply Inset Sapphire-Blue Eyeballs
//   Region C2: u[0.824..0.998],  v[0.447..0.582] — Stitched Crimson Burlap Eye-Rim Grommet Collars (`slapdash_rim_l/r`)
//   Region C3: u[0.635..0.998],  v[0.592..0.721] — Flared Olive Burlap Bell Sleeves + Whip-Stitch Cuffs
//   Region D1: u[0.002..0.441],  v[0.734..0.998] — Quilted Crimson/Cream Mittens + Whip-Stitch Rim
//   Region D2: u[0.453..0.738],  v[0.734..0.998] — Weathered Rough Walnut Timber Paddle Shaft
//   Region D3: u[0.750..0.998],  v[0.734..0.998] — Hammered Tarnished Brass Ferrule + Domed Rivets
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn azimuth_front_center_u(x: f32, y: f32) -> f32 {
    // 0.50 faces -Y (front face toward player / Bay #29), 0.0/1.0 wraps seamlessly at +Y back!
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

fn compute_body_tri_uvs(kind: BodyPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    const CX: f32 = -0.013;
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);

    match kind {
        BodyPartKind::Collar => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u_a = azimuth_front_center_u(p[i].x - CX, p[i].y - 0.03);
                let tv = ((0.835 - p[i].z) / 0.275).clamp(0.0, 1.0);
                out[i] = [u_a, (YA0_0 + 4.0 + tv * (YA0_1 - YA0_0 - 8.0)) / ATLAS_F];
            }
            unwrap_tri_u(&mut out);
            out
        }
        BodyPartKind::Cloak => {
            let is_under = navg.z < -0.55 && c.z < -1.04;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u_a = azimuth_front_center_u(p[i].x - CX, p[i].y - 0.01);
                let tv = if is_under { 0.98 } else { ((0.68 - p[i].z) / 1.760).clamp(0.0, 1.0) };
                out[i] = [u_a, (YA1_0 + 4.0 + tv * (YA1_1 - YA1_0 - 8.0)) / ATLAS_F];
            }
            unwrap_tri_u(&mut out);
            out
        }
        BodyPartKind::Hood => {
            let mut raw_lu = [0.0f32; 3];
            for i in 0..3 {
                let dx = p[i].x - CX;
                let dy = p[i].y - 0.12;
                // Depth-invariant front face projection keeps deeply carved +Y eye sockets
                // aligned millimeter-for-millimeter with the painted red rim & black cavity!
                let fg = 1.0 - smoothstep(0.04, 0.11, p[i].y);
                let cg = 1.0 - smoothstep(0.22, 0.29, dx.abs());
                let dy_eff = dy + (-0.30 - dy) * (fg * cg);
                raw_lu[i] = azimuth_front_center_u(dx, dy_eff);
            }
            let lo = raw_lu[0].min(raw_lu[1]).min(raw_lu[2]);
            let hi = raw_lu[0].max(raw_lu[1]).max(raw_lu[2]);
            if hi - lo > 0.5 {
                // Keep triangles crossing the sewn back-of-hood vertical seam cleanly on the seam edge
                raw_lu = [0.992; 3];
            }
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let tv = ((1.518 - p[i].z) / 0.778).clamp(0.0, 1.0);
                out[i] = [
                    (XB_0 + 4.0 + raw_lu[i] * (XB_1 - XB_0 - 8.0)) / ATLAS_F,
                    (YB_0 + 4.0 + tv * (YB_1 - YB_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::RimL | BodyPartKind::RimR => {
            let (cx_r, cz_r, ax_r, az_r) = if kind == BodyPartKind::RimL {
                (-0.118f32, 1.300f32, 0.104f32, 0.092f32)
            } else {
                (0.072f32, 1.302f32, 0.082f32, 0.074f32)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rx_r = (p[i].x - cx_r) / ax_r;
                let rz_r = (p[i].z - cz_r) / az_r;
                let ang_r = (rz_r.atan2(rx_r) / TAU).rem_euclid(1.0);
                let lu_r = ping_pong_u(ang_r, 2.0);
                let rl = rx_r.hypot(rz_r);
                let s_cross = if rl > 1e-5 {
                    ((n[i].x * rx_r + n[i].z * rz_r) / rl).clamp(-1.0, 1.0)
                } else {
                    0.0
                };
                let lv_r = (0.50 + 0.44 * s_cross).clamp(0.04, 0.96);
                out[i] = [
                    (XC2_0 + 4.0 + lu_r * (XC2_1 - XC2_0 - 8.0)) / ATLAS_F,
                    (YC2_0 + 4.0 + lv_r * (YC2_1 - YC2_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::EyeL | BodyPartKind::EyeR => {
            let (ec, er) = if kind == BodyPartKind::EyeL {
                (Vec3::new(-0.118, -0.052, 1.298), 0.066f32)
            } else {
                (Vec3::new(0.072, -0.072, 1.300), 0.046f32)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let dx = ((p[i].x - ec.x) / er).clamp(-0.96, 0.96);
                let dz = ((ec.z - p[i].z) / er).clamp(-0.96, 0.96);
                out[i] = [
                    (XC1_0 + (0.5 + 0.46 * dx) * (XC1_1 - XC1_0)) / ATLAS_F,
                    (YC1_0 + (0.5 + 0.46 * dz) * (YC1_1 - YC1_0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::SleeveL | BodyPartKind::SleeveR => {
            let side = if kind == BodyPartKind::SleeveL { -1.0f32 } else { 1.0f32 };
            let is_cuff_cap = navg.y < -0.62 && c.y < -0.50;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (s_arm, ang) = if p[i].y >= -0.14 {
                    let t_up = (((p[i].x - CX).abs() - 0.43) / 1.24).clamp(0.0, 1.0);
                    let a = ((p[i].z - 0.66).atan2(p[i].y - 0.08) / TAU).rem_euclid(1.0);
                    (t_up * 0.46, a)
                } else {
                    let t_fore = ((-0.14 - p[i].y) / 0.48).clamp(0.0, 1.0);
                    let a = ((p[i].z - 0.65).atan2(p[i].x - (side * 1.335 + CX)) / TAU).rem_euclid(1.0);
                    (0.46 + t_fore * 0.31, a)
                };
                let sv = if is_cuff_cap { 0.92 } else { s_arm.clamp(0.02, 0.77) };
                let lu = ping_pong_u(ang, 2.0);
                out[i] = [
                    (XC3_0 + 4.0 + lu * (XC3_1 - XC3_0 - 8.0)) / ATLAS_F,
                    (YC3_0 + 4.0 + sv * (YC3_1 - YC3_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::HandL | BodyPartKind::HandR => {
            let (xc, zc) = if kind == BodyPartKind::HandL {
                (-1.348f32, 0.675f32)
            } else {
                (1.322f32, 0.693f32)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].x - xc).atan2(-(p[i].y + 0.88)) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let s_val = (((p[i].z - zc) / 0.13) * 0.55 + n[i].z * 0.65).clamp(-1.0, 1.0);
                let lv = (0.50 - 0.44 * s_val).clamp(0.04, 0.96);
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD_0 + 4.0 + lv * (YD_1 - YD_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
    }
}

fn compute_paddle_tri_uvs(kind: PaddlePartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    match kind {
        PaddlePartKind::Pole => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].y + 0.03).atan2(p[i].x + 0.03) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = ((1.88 - p[i].z) / 3.241).clamp(0.02, 0.98);
                out[i] = [
                    (XD2_0 + 4.0 + lu * (XD2_1 - XD2_0 - 8.0)) / ATLAS_F,
                    (YD_0 + 4.0 + lv * (YD_1 - YD_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PaddlePartKind::Ferrule => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].y + 0.015).atan2(p[i].x + 0.048) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 4.0);
                let lv = ((2.195 - p[i].z) / 0.460).clamp(0.02, 0.98);
                out[i] = [
                    (XD3_0 + 4.0 + lu * (XD3_1 - XD3_0 - 8.0)) / ATLAS_F,
                    (YD_0 + 4.0 + lv * (YD_1 - YD_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PaddlePartKind::Mitten => {
            let up_slap = Vec3::new(0.0, 0.42, 0.9075);
            let ctr = Vec3::new(-0.048, -0.30, 2.86);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rel = p[i] - ctr;
                let ang = (rel.x.atan2(-rel.y) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let s_val = ((rel.dot(up_slap) / 0.36) * 0.55 + n[i].dot(up_slap) * 0.65).clamp(-1.0, 1.0);
                let lv = (0.50 - 0.44 * s_val).clamp(0.04, 0.96);
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD_0 + 4.0 + lv * (YD_1 - YD_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PaddlePartKind::Thumb => {
            let up_slap = Vec3::new(0.0, 0.42, 0.9075);
            let ctr = Vec3::new(-0.62, -0.64, 2.68);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rel = p[i] - ctr;
                let ang = (rel.x.atan2(-rel.y) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let s_val = ((rel.dot(up_slap) / 0.18) * 0.40 + n[i].dot(up_slap) * 0.72).clamp(-1.0, 1.0);
                let lv = (0.50 - 0.44 * s_val).clamp(0.04, 0.96);
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD_0 + 4.0 + lv * (YD_1 - YD_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
    }
}

// =============================================================================
// Anatomical-Bucket CPA Skin Weight Transfer (`orig_mesh.deform` -> Remastered Mesh)
//   Guarantees 100% faithful Slapdash walking, charging, winding-up & slapping
//   animations across all 12 body bones + 3 paddle bones with ZERO cross-limb spikes!
// =============================================================================

struct WeightBucket {
    verts: Vec<Vec3>,
    weights: Vec<Vec<(u8, f32)>>,
}

impl WeightBucket {
    fn from_filter(
        orig_verts: &[Vec3],
        orig_weights: &[Vec<(u8, f32)>],
        pred: impl Fn(Vec3) -> bool,
    ) -> Self {
        let n = orig_verts.len().min(orig_weights.len());
        let mut verts = Vec::new();
        let mut weights = Vec::new();
        for i in 0..n {
            if pred(orig_verts[i]) {
                verts.push(orig_verts[i]);
                weights.push(orig_weights[i].clone());
            }
        }
        Self { verts, weights }
    }

    fn transfer(&self, fallback_verts: &[Vec3], fallback_weights: &[Vec<(u8, f32)>], query: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        if !self.verts.is_empty() {
            crate::rework_mesh::transfer_skin_weights(&self.verts, &self.weights, query)
        } else {
            crate::rework_mesh::transfer_skin_weights(fallback_verts, fallback_weights, query)
        }
    }
}

struct BodyWeightBuckets {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    cloak: WeightBucket,
    hood: WeightBucket,
    sleeve_l: WeightBucket,
    sleeve_r: WeightBucket,
    hand_l: WeightBucket,
    hand_r: WeightBucket,
}

impl BodyWeightBuckets {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        if orig_mesh.vertices.is_empty() || deform.weights.is_empty() {
            return None;
        }
        let all_v: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let all_w = deform.weights.clone();
        let is_cuff_rim_l = |v: Vec3| v.x < -1.30 && v.y > -0.62 && (v.z < 0.50 || v.z > 0.83);
        let is_cuff_rim_r = |v: Vec3| v.x > 1.28 && v.y > -0.62 && (v.z < 0.50 || v.z > 0.83);
        let is_hand_l = |v: Vec3| v.x < -0.94 && v.y < -0.54 && !is_cuff_rim_l(v);
        let is_hand_r = |v: Vec3| v.x > 0.92 && v.y < -0.55 && !is_cuff_rim_r(v);
        Some(Self {
            cloak: WeightBucket::from_filter(&all_v, &all_w, |v| {
                !is_hand_l(v) && !is_hand_r(v) && (v.x + 0.013).abs() < 1.04 && v.z < 0.90
            }),
            hood: WeightBucket::from_filter(&all_v, &all_w, |v| v.z > 0.72 && (v.x + 0.013).abs() < 0.46),
            sleeve_l: WeightBucket::from_filter(&all_v, &all_w, |v| v.x < -0.45 && v.z > 0.34 && !is_hand_l(v)),
            sleeve_r: WeightBucket::from_filter(&all_v, &all_w, |v| v.x > 0.43 && v.z > 0.34 && !is_hand_r(v)),
            hand_l: WeightBucket::from_filter(&all_v, &all_w, |v| is_hand_l(v)),
            hand_r: WeightBucket::from_filter(&all_v, &all_w, |v| is_hand_r(v)),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: BodyPartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            BodyPartKind::Cloak | BodyPartKind::Collar => self.cloak.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::Hood => self.hood.transfer(&self.all_v, &self.all_w, query_pos),
            // Keep smooth 3D crimson eye rims & deeply inset eyeballs rigid with the hood head bone!
            BodyPartKind::RimL => {
                let w = self.hood.transfer(&self.all_v, &self.all_w, &[Vec3::new(-0.118, -0.180, 1.300)]);
                vec![w.into_iter().next().unwrap_or_else(|| vec![(9, 1.0)]); query_pos.len()]
            }
            BodyPartKind::RimR => {
                let w = self.hood.transfer(&self.all_v, &self.all_w, &[Vec3::new(0.072, -0.185, 1.302)]);
                vec![w.into_iter().next().unwrap_or_else(|| vec![(9, 1.0)]); query_pos.len()]
            }
            BodyPartKind::EyeL => {
                let w = self.hood.transfer(&self.all_v, &self.all_w, &[Vec3::new(-0.118, -0.052, 1.298)]);
                vec![w.into_iter().next().unwrap_or_else(|| vec![(9, 1.0)]); query_pos.len()]
            }
            BodyPartKind::EyeR => {
                let w = self.hood.transfer(&self.all_v, &self.all_w, &[Vec3::new(0.072, -0.072, 1.300)]);
                vec![w.into_iter().next().unwrap_or_else(|| vec![(9, 1.0)]); query_pos.len()]
            }
            BodyPartKind::SleeveL => self.sleeve_l.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::SleeveR => self.sleeve_r.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::HandL => self.hand_l.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::HandR => self.hand_r.transfer(&self.all_v, &self.all_w, query_pos),
        }
    }
}

struct PaddleWeightBuckets {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    pole: WeightBucket,
    ferrule: WeightBucket,
    mitten: WeightBucket,
}

impl PaddleWeightBuckets {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        if orig_mesh.vertices.is_empty() || deform.weights.is_empty() {
            return None;
        }
        let all_v: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let all_w = deform.weights.clone();
        Some(Self {
            pole: WeightBucket::from_filter(&all_v, &all_w, |v| v.z <= 2.13),
            ferrule: WeightBucket::from_filter(&all_v, &all_w, |v| (1.72..=2.45).contains(&v.z)),
            mitten: WeightBucket::from_filter(&all_v, &all_w, |v| v.z >= 2.05),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: PaddlePartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            PaddlePartKind::Pole => self.pole.transfer(&self.all_v, &self.all_w, query_pos),
            PaddlePartKind::Ferrule => self.ferrule.transfer(&self.all_v, &self.all_w, query_pos),
            PaddlePartKind::Mitten | PaddlePartKind::Thumb => self.mitten.transfer(&self.all_v, &self.all_w, query_pos),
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

/// Analytical 12-bone fallback used only when an `orig_mesh` has no `DeformSet`
/// (e.g., standalone geometry unit tests without live CPA game files).
fn fallback_body_weights(kind: BodyPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        BodyPartKind::Hood
        | BodyPartKind::RimL
        | BodyPartKind::RimR
        | BodyPartKind::EyeL
        | BodyPartKind::EyeR => vec![(9, 1.0)],
        BodyPartKind::HandL => vec![(5, 1.0)],
        BodyPartKind::HandR => vec![(8, 1.0)],
        BodyPartKind::Collar => {
            let t_neck = smoothstep(0.72, 0.84, p.z) * 0.35;
            normalize_weights(vec![(2, 1.0 - t_neck), (9, t_neck)])
        }
        BodyPartKind::SleeveL => {
            let t_el = smoothstep(-0.85, -1.45, p.x);
            let t_wr = smoothstep(-0.22, -0.56, p.y);
            let w5 = t_wr * 0.25;
            let w4 = (t_el * (1.0 - w5)).max(0.0);
            let w3 = (1.0 - w4 - w5).max(0.0);
            normalize_weights(vec![(3, w3), (4, w4), (5, w5)])
        }
        BodyPartKind::SleeveR => {
            let t_el = smoothstep(0.83, 1.43, p.x);
            let t_wr = smoothstep(-0.22, -0.56, p.y);
            let w8 = t_wr * 0.25;
            let w7 = (t_el * (1.0 - w8)).max(0.0);
            let w6 = (1.0 - w7 - w8).max(0.0);
            normalize_weights(vec![(6, w6), (7, w7), (8, w8)])
        }
        BodyPartKind::Cloak => {
            if p.z < -0.45 {
                let foot_bone = if p.x < -0.013 { 10u8 } else { 11u8 };
                let t_low = smoothstep(-0.45, -0.82, p.z);
                normalize_weights(vec![(foot_bone, t_low), (0, 1.0 - t_low)])
            } else if p.z < 0.22 {
                let t_up = smoothstep(-0.25, 0.20, p.z);
                normalize_weights(vec![(0, 1.0 - t_up), (1, t_up)])
            } else {
                let t_ch = smoothstep(0.22, 0.56, p.z);
                normalize_weights(vec![(1, 1.0 - t_ch), (2, t_ch)])
            }
        }
    }
}

/// Analytical 3-bone fallback for the giant slapping paddle (`bone[0]` wooden pole,
/// `bone[2]` brass cuff & wrist, `bone[1]` stuffed oversized slapping mitten & thumb).
fn fallback_paddle_weights(kind: PaddlePartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        PaddlePartKind::Pole => {
            let t_top = smoothstep(1.68, 1.88, p.z) * 0.25;
            normalize_weights(vec![(0, 1.0 - t_top), (2, t_top)])
        }
        PaddlePartKind::Ferrule => {
            let t_bot = (1.0 - smoothstep(1.74, 1.92, p.z)) * 0.35;
            normalize_weights(vec![(2, 1.0 - t_bot), (0, t_bot)])
        }
        PaddlePartKind::Mitten | PaddlePartKind::Thumb => {
            let t_hand = smoothstep(2.14, 2.52, p.z);
            normalize_weights(vec![(1, t_hand), (2, 1.0 - t_hand)])
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 Shared PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedSlapdashTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("slapdash PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("slapdash png buf size")];
    let info = reader.next_frame(&mut buf).expect("slapdash png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected slapdash PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_slapdash_textures() -> &'static BakedSlapdashTextures {
    static CACHE: OnceLock<BakedSlapdashTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(SLAPDASH_ALBEDO_PNG)])
            .expect("slapdash MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(SLAPDASH_PBR_PNG)])
            .expect("slapdash MaterialCraft pbr atlas");
        BakedSlapdashTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the ONE shared 1024×1024 MaterialCraft PBR material slot
/// used by BOTH `slapdash_body` (`charact/cagbaffe.gf`) AND `slapdash_paddle`
/// (`charact/cagbaffe_baffe.gf`) -> 1 single opaque draw call per mesh!
fn get_or_register_slapdash_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == SLAPDASH_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_slapdash_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: SLAPDASH_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/slapdash_pbr.gf".into(),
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
            emissive_boost: 1.35,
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
/// for the 12-bone Slapdash / Hoodblaster body (`ODA_mBaffeSimple` obj[0],
/// `charact/cagbaffe.gf`, `242` verts / `454` tris, `12` bones). Skips stub meshes.
pub(super) fn try_build_slapdash_body_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 12 || orig_mesh.vertices.len() < 180 {
        return None;
    }
    let material = get_or_register_slapdash_material(scene);
    let buckets = BodyWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_slapdash_body_geometry(material, buckets.as_ref()))
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the 3-bone Slapdash Giant Slapping Paddle (`ODA_mBaffeSimple` obj[1],
/// `charact/cagbaffe_baffe.gf`, `68` verts / `108` tris, `3` bones). Skips stub meshes.
pub(super) fn try_build_slapdash_paddle_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 3 || orig_mesh.vertices.len() < 45 {
        return None;
    }
    let material = get_or_register_slapdash_material(scene);
    let buckets = PaddleWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_slapdash_paddle_geometry(material, buckets.as_ref()))
}

fn build_slapdash_body_geometry(
    material: usize,
    buckets: Option<&BodyWeightBuckets>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_body_obj();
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
            let uvs = compute_body_tri_uvs(part.kind, p_local, n_local);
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
            weights.extend(part_verts.iter().map(|&pos| fallback_body_weights(part.kind, pos)));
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

fn build_slapdash_paddle_geometry(
    material: usize,
    buckets: Option<&PaddleWeightBuckets>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_paddle_obj();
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
            let uvs = compute_paddle_tri_uvs(part.kind, p_local, n_local);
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
            weights.extend(part_verts.iter().map(|&pos| fallback_paddle_weights(part.kind, pos)));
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
    fn sculta_slapdash_parses_lean_and_weights_body_12_and_paddle_3_bones() {
        // 1. Slapdash 12-bone Body (`slapdash_body.obj`: 11 watertight parts, 3,200..=4,100 tris, NO feet!)
        let parsed_body = parsed_body_obj();
        assert_eq!(
            parsed_body.parts.len(),
            11,
            "expected cloak, collar, hood, 2 eye rims, 2 eyes, 2 sleeves, 2 hands (no feet)"
        );
        let body = build_slapdash_body_geometry(0, None);
        assert_eq!(body.parts.len(), 1, "Slapdash body must render in ONE single opaque draw call");
        let body_tris = body.parts[0].corners.len() / 3;
        assert!(
            (3_200..=4_100).contains(&body_tris),
            "expected lean 3,200..4,100-tri Slapdash body, got {body_tris}"
        );
        assert_eq!(body.vertices.len(), body.normals.len());
        assert_eq!(body.vertices.len(), body.weights.len());

        let mut body_bone_hits = [0usize; 12];
        let (mut blo, mut bhi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in body.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "body weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 12, "invalid body bone index {b}");
                if w > 0.20 {
                    body_bone_hits[b as usize] += 1;
                }
            }
            assert!((body.normals[i].length() - 1.0).abs() < 1e-3);
            blo = blo.min(body.vertices[i]);
            bhi = bhi.max(body.vertices[i]);
        }
        for (b, &cnt) in body_bone_hits.iter().enumerate() {
            assert!(cnt > 15, "Slapdash body bone {b} must influence >15 verts, got {cnt}");
        }

        // Exact original `ODA_mBaffeSimple` obj[0] rest bounds:
        // lo = [-1.784, -1.279, -1.080] .. hi = [+1.759, +0.847, +1.518]
        assert!((blo.x - (-1.784)).abs() < 0.05, "body min X out of range: {}", blo.x);
        assert!((bhi.x - 1.759).abs() < 0.05, "body max X out of range: {}", bhi.x);
        assert!((blo.y - (-1.279)).abs() < 0.05, "body min Y out of range: {}", blo.y);
        assert!((bhi.y - 0.847).abs() < 0.06, "body max Y out of range: {}", bhi.y);
        assert!((blo.z - (-1.080)).abs() < 0.02, "body bottom Z must rest near -1.080, got {}", blo.z);
        assert!((bhi.z - 1.518).abs() < 0.02, "body hood peak Z must reach near +1.518, got {}", bhi.z);

        // 2. Giant Slapping Paddle (`slapdash_paddle.obj`: 4 watertight parts, 900..=1,400 tris, 3 bones)
        let parsed_paddle = parsed_paddle_obj();
        assert_eq!(parsed_paddle.parts.len(), 4, "expected pole, ferrule, mitten, thumb");
        let paddle = build_slapdash_paddle_geometry(0, None);
        assert_eq!(paddle.parts.len(), 1, "Slapdash paddle must render in ONE single opaque draw call");
        let paddle_tris = paddle.parts[0].corners.len() / 3;
        assert!(
            (900..=1_400).contains(&paddle_tris),
            "expected lean 900..1,400-tri Slapdash paddle, got {paddle_tris}"
        );
        assert_eq!(paddle.vertices.len(), paddle.normals.len());
        assert_eq!(paddle.vertices.len(), paddle.weights.len());

        let mut pad_bone_hits = [0usize; 3];
        let (mut plo, mut phi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in paddle.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "paddle weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 3, "invalid paddle bone index {b}");
                if w > 0.40 {
                    pad_bone_hits[b as usize] += 1;
                }
            }
            assert!((paddle.normals[i].length() - 1.0).abs() < 1e-3);
            plo = plo.min(paddle.vertices[i]);
            phi = phi.max(paddle.vertices[i]);
        }
        for (b, &cnt) in pad_bone_hits.iter().enumerate() {
            assert!(cnt > 60, "Slapdash paddle bone {b} must own >60 verts, got {cnt}");
        }

        // Exact original `ODA_mBaffeSimple` obj[1] rest bounds:
        // lo = [-0.846, -0.988, -1.361] .. hi = [+0.556, +0.329, +3.357]
        assert!((plo.x - (-0.846)).abs() < 0.04, "paddle min X out of range: {}", plo.x);
        assert!((phi.x - 0.556).abs() < 0.04, "paddle max X out of range: {}", phi.x);
        assert!((plo.y - (-0.988)).abs() < 0.04, "paddle min Y out of range: {}", plo.y);
        assert!((phi.y - 0.329).abs() < 0.04, "paddle max Y out of range: {}", phi.y);
        assert!((plo.z - (-1.361)).abs() < 0.02, "paddle bottom Z must reach near -1.361, got {}", plo.z);
        assert!((phi.z - 3.357).abs() < 0.02, "paddle top Z must reach near +3.357, got {}", phi.z);
    }

    #[test]
    fn materialcraft_slapdash_atlas_has_burlap_stitches_eyes_wood_and_brass() {
        let baked = baked_slapdash_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let crimson_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 110 && px[1] < 68 && px[2] < 62)
            .count();
        let olive_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 85 && px[1] > 80 && px[2] < 85 && (px[0] as i32 - px[1] as i32).abs() < 35)
            .count();
        let stitch_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 155 && px[1] > 120 && px[2] < 95 && (px[0] as i32 - px[1] as i32) > 18)
            .count();
        let cream_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 140 && px[1] > 125 && px[2] > 100 && px[0] < 215)
            .count();
        let eye_glow_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 195 && px[1] > 195 && px[2] > 190 && px[3] > 30)
            .count();

        let w = ATLAS_SIZE as usize;
        let mut wood_px = 0usize;
        for py in 752..1022 {
            for px in 464..756 {
                let idx = (py * w + px) * 4;
                if a[idx] > 40 && a[idx] < 145 && a[idx] > a[idx + 1] && a[idx + 1] > a[idx + 2] {
                    wood_px += 1;
                }
            }
        }

        let brass_metal_px = p.chunks_exact(4).filter(|px| px[2] > 150).count();
        let gloss_eye_px = p.chunks_exact(4).filter(|px| px[3] < 45).count();
        let matte_burlap_px = p.chunks_exact(4).filter(|px| px[3] > 180).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 12 || (px[1] as i32 - 128).abs() > 12)
            .count();

        assert!(crimson_px > 200_000, "expected earthy crimson burlap cloak & mittens, got {crimson_px}");
        assert!(olive_px > 250_000, "expected dusty olive-ochre burlap hood, collar, sleeves & hem, got {olive_px}");
        assert!(stitch_px > 35_000, "expected chunky golden-yellow twine whip-stitches, got {stitch_px}");
        assert!(cream_px > 40_000, "expected warm cream-tan quilted slapping mitten palms, got {cream_px}");
        assert!(eye_glow_px > 4_000, "expected glossy glowing white Hoodlum eyes, got {eye_glow_px}");
        assert!(wood_px > 50_000, "expected weathered walnut timber paddle shaft, got {wood_px}");
        assert!(brass_metal_px > 45_000, "expected metallic hammered tarnished brass ferrule, got {brass_metal_px}");
        assert!(gloss_eye_px > 12_000, "expected glossy low-roughness eyeballs, got {gloss_eye_px}");
        assert!(matte_burlap_px > 800_000, "expected matte coarse woven burlap & timber, got {matte_burlap_px}");
        assert!(tilted_normals > 400_000, "expected rich burlap weave, stitches, grommets, wood grain & brass rivets, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_slapdash_closeup() {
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
            label: Some("slapdash_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("SLAPDASH_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("slapdash_target"),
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
            .find(|i| i.internal_name == "ODA_mBaffeSimple" || i.title.contains("Slapdash"))
            .expect("Slapdash bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (3_800..=5_200).contains(&bay.modern_tris) && bay.orig_tris >= 400 && bay.orig_tris <= 900,
            "unexpected Slapdash bay tris: orig={} modern={}",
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save slapdash preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(0.85, -3.45, 0.55), c + Vec3::new(0.10, 0.0, 0.05));
        let cam_side = look_at(c + Vec3::new(3.15, -1.45, 0.45), c + Vec3::new(0.15, -0.10, 0.05));
        // Tight head/eye macro shots framing the deeply inset eyes & red-rimmed hood cavities!
        let head_xy = bay.base_transform.transform_point3(Vec3::new(-0.02, -0.15, 1.28));
        let head_tgt = Vec3::new(head_xy.x, head_xy.y, bay.top_z - 0.25);
        let cam_head_macro = look_at(head_tgt + Vec3::new(0.52, -1.05, 0.08), head_tgt);
        let cam_head_side = look_at(head_tgt + Vec3::new(-1.05, -0.52, 0.05), head_tgt);

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_slapdash_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_slapdash_side.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_head_macro,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_slapdash_head_macro.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_head_side,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_slapdash_head_side.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_slapdash_classic.png")).as_deref(),
        );

        // Confirm real campaign `intro_15` (`ODA_mBaffeSimple`) hooks cleanly!
        let lvl = r3_data::level::Level::load(&dir, "intro_15").expect("intro_15");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == SLAPDASH_ALBEDO_TEX_PATH),
            "intro_15 must register the upgraded Slapdash MaterialCraft PBR texture!"
        );
    }
}
