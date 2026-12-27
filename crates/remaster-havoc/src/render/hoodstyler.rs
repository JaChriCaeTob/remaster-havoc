//! High-fidelity Hoodstyler / Hoodstormer (`NIN_m_NewStic` obj[0] 11-bone body
//! `charact/cagoustic01.gf` + obj[1] 7-bone helicopter pack, side blunderbuss
//! cannon & 3-blade rotor `charact/cagoustic01.gf` + `charact/cagoustic02.gf`,
//! Dev Playground Bay #31) authored with Sculta
//! (`assets/hoodstyler_body.sculta` -> `assets/hoodstyler_body.obj`,
//! `assets/hoodstyler_pack.sculta` -> `assets/hoodstyler_pack.obj`) and paired
//! with ONE shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space
//! normal atlas (`assets/hoodstyler_{albedo,pbr}.png` -> 1 opaque draw call per
//! mesh!).
//!
//! - **Hoodstyler Body (`3,096` tris, 12 watertight parts, 1 single opaque draw call):**
//!   faithful 11-bone `NIN_m_NewStic` obj[0] rest bounds
//!   (`X[-1.320..+1.394]`, `Y[-0.428..+0.464]`, `Z[-0.995..+0.666]`):
//!   sagging patched slate-blue & pale ice-blue burlap cloak reaching cleanly to
//!   `z = -0.995` (NO invented feet!), chunky golden twine whip-stitched skirt hem,
//!   angled stitched sky-blue side patch, sewn yellow-tan square patches, molded
//!   worn chestnut-brown leather chest harness with brass buckles, draped ice-blue
//!   burlap cowl collar, forward-leaning stitched aviator hood with grimacing
//!   stitched mouth, wraparound leather goggle strap + nose bridge, smooth watertight
//!   3D beveled leather/brass aviator goggle cups deeply seated into the hood with
//!   domed glossy dark-purple aviator glass lenses, wide flared drooping yellow-tan
//!   trumpet sleeves with shadowed hollow cuffs, and plump stitched ice-blue pillow
//!   mittens with upward-pointing opposable thumbs.
//! - **Helicopter Pack, Side Cannon & 3-Blade Rotor (`3,024` tris, 14 watertight parts,
//!   1 single opaque draw call):**
//!   faithful 7-bone `NIN_m_NewStic` obj[1] rest bounds
//!   (`X[-1.271..+1.375]`, `Y[-1.584..+1.280]`, `Z[-0.634..+0.978]`):
//!   bolted weathered vertical oak-plank & riveted darkened-iron helicopter engine
//!   barrel (`bone[0]`), lower-back-left mount & forged curved iron pull-arm
//!   (`bone[1]`), right-side horizontal blunderbuss air-cannon with conical riveted
//!   iron breech, wooden rear chamber, iron barrel & deep hollow-bored trumpet muzzle
//!   (`bones[2,3]`), iron pulley sheave block, TRUE 3D interlocking forged iron
//!   pull-chain & turned wooden bell handle (`bones[4,5]`), and an overhead central
//!   riveted rotor mast & domed hub cap driving THREE thick sculpted 3D arched timber
//!   spars & cambered bamboo-and-canvas airfoil rotor blades (`>= 0.055..0.076u`
//!   genuine 3D thickness, rounded bamboo rails & raised cross-ribs — ZERO flat
//!   single-sided cards!, `bone[6]`).
//! - **Anatomical CPA Skin-Weight Transfer:**
//!   transfers exact 11-bone body & 7-bone pack weights directly from
//!   `orig_mesh.vertices` and `orig_mesh.deform.weights` via region-bucketed
//!   `rework_mesh::transfer_skin_weights`, keeping rigid assemblies (goggles/strap
//!   on `bone[10]`, spinning 3-blade rotor + hub on `bone[6]`, pull-chain on
//!   `bone[4]`, blunderbuss cannon on `bones[2,3]`, sleeves/hands & sagging skirt)
//!   cleanly isolated with ZERO cross-limb spikes!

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

const HOODSTYLER_BODY_OBJ: &str = include_str!("../../assets/hoodstyler_body.obj");
const HOODSTYLER_PACK_OBJ: &str = include_str!("../../assets/hoodstyler_pack.obj");
const HOODSTYLER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodstyler_albedo.png");
const HOODSTYLER_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodstyler_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const ATLAS_F: f32 = ATLAS_SIZE as f32;
const HOODSTYLER_ALBEDO_TEX_PATH: &str = "procedural/hoodstyler_albedo.gf";
const HOODSTYLER_PBR_TEX_PATH: &str = "procedural/hoodstyler_pbr.gf";

// Exact shared 1024×1024 atlas pixel coordinates matching `pack_atlas.py`
const YA0_0: f32 = 0.0;
const YA0_1: f32 = 84.0;
const YA1_0: f32 = 96.0;
const YA1_1: f32 = 412.0;
const YB_0: f32 = 424.0;
const YB_1: f32 = 648.0;
const XB_0: f32 = 4.0;
const XB_1: f32 = 500.0;
const YC1_0: f32 = 424.0;
const YC1_1: f32 = 530.0;
const XC1_0: f32 = 512.0;
const XC1_1: f32 = 676.0;
const YC2_0: f32 = 424.0;
const YC2_1: f32 = 530.0;
const XC2_0: f32 = 688.0;
const XC2_1: f32 = 852.0;
const YC3_0: f32 = 424.0;
const YC3_1: f32 = 530.0;
const XC3_0: f32 = 864.0;
const XC3_1: f32 = 1020.0;
const YC4_0: f32 = 542.0;
const YC4_1: f32 = 648.0;
const XC4_0: f32 = 512.0;
const XC4_1: f32 = 1020.0;
const YD1_0: f32 = 660.0;
const YD1_1: f32 = 1020.0;
const XD1_0: f32 = 4.0;
const XD1_1: f32 = 500.0;
const YD2_0: f32 = 660.0;
const YD2_1: f32 = 1020.0;
const XD2_0: f32 = 512.0;
const XD2_1: f32 = 828.0;
const YD3_0: f32 = 660.0;
const YD3_1: f32 = 842.0;
const XD3_0: f32 = 840.0;
const XD3_1: f32 = 1020.0;
const YD4_0: f32 = 854.0;
const YD4_1: f32 = 1020.0;
const XD4_0: f32 = 840.0;
const XD4_1: f32 = 1020.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyPartKind {
    Cloak,
    Collar,
    Hood,
    Strap,
    GoggleL,
    GoggleR,
    LensL,
    LensR,
    SleeveL,
    SleeveR,
    HandL,
    HandR,
}

impl BodyPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "hoodstyler_cloak" => Some(Self::Cloak),
            "hoodstyler_collar" => Some(Self::Collar),
            "hoodstyler_hood" => Some(Self::Hood),
            "hoodstyler_strap" => Some(Self::Strap),
            "hoodstyler_goggle_l" => Some(Self::GoggleL),
            "hoodstyler_goggle_r" => Some(Self::GoggleR),
            "hoodstyler_lens_l" => Some(Self::LensL),
            "hoodstyler_lens_r" => Some(Self::LensR),
            "hoodstyler_sleeve_l" => Some(Self::SleeveL),
            "hoodstyler_sleeve_r" => Some(Self::SleeveR),
            "hoodstyler_hand_l" => Some(Self::HandL),
            "hoodstyler_hand_r" => Some(Self::HandR),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::LensL | Self::LensR => 0.18,
            Self::GoggleL | Self::GoggleR | Self::Strap => 0.42,
            _ => 0.35,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackPartKind {
    Engine,
    Cannon,
    Mount,
    Arm,
    Pulley,
    Chain,
    Handle,
    RotorHub,
    Spar0,
    Spar1,
    Spar2,
    Wing0,
    Wing1,
    Wing2,
}

impl PackPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "pack_engine" => Some(Self::Engine),
            "pack_cannon" => Some(Self::Cannon),
            "pack_mount" => Some(Self::Mount),
            "pack_arm" => Some(Self::Arm),
            "pack_pulley" => Some(Self::Pulley),
            "pack_chain" => Some(Self::Chain),
            "pack_handle" => Some(Self::Handle),
            "pack_rotor_hub" => Some(Self::RotorHub),
            "pack_spar_0" => Some(Self::Spar0),
            "pack_spar_1" => Some(Self::Spar1),
            "pack_spar_2" => Some(Self::Spar2),
            "pack_wing_0" => Some(Self::Wing0),
            "pack_wing_1" => Some(Self::Wing1),
            "pack_wing_2" => Some(Self::Wing2),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::Mount | Self::Pulley => 0.62,
            Self::Cannon | Self::Engine | Self::RotorHub | Self::Arm => 0.48,
            Self::Chain | Self::Handle => 0.36,
            Self::Spar0 | Self::Spar1 | Self::Spar2 | Self::Wing0 | Self::Wing1 | Self::Wing2 => 0.34,
        }
    }

    fn blade_azimuth_rad(self) -> Option<f32> {
        match self {
            Self::Spar0 | Self::Wing0 => Some(90.6f32.to_radians()),
            Self::Spar1 | Self::Wing1 => Some((-26.1f32).to_radians()),
            Self::Spar2 | Self::Wing2 => Some((-138.5f32).to_radians()),
            _ => None,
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
        parse_sculta_obj(
            HOODSTYLER_BODY_OBJ,
            BodyPartKind::from_obj_name,
            BodyPartKind::crease_cos,
        )
    })
}

fn parsed_pack_obj() -> &'static ParsedObj<PackPartKind> {
    static CACHE: OnceLock<ParsedObj<PackPartKind>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_sculta_obj(
            HOODSTYLER_PACK_OBJ,
            PackPartKind::from_obj_name,
            PackPartKind::crease_cos,
        )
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
// Analytical UV Mapping onto ONE Shared 1024×1024 MaterialCraft Hoodstyler Atlas
//   Region A0: u[0..1] (Repeat), v[0.000..0.082] — Pale Ice-Blue Burlap Hood Collar
//   Region A1: u[0..1] (Repeat), v[0.094..0.402] — Leather Harness + Patched Blue Cloak + Slate Skirt + Tan Patch
//   Region B:  u[0.004..0.488],  v[0.414..0.633] — Pale Ice-Blue Aviator Hood + Stitched Grimacing Mouth
//   Region C1: u[0.500..0.660],  v[0.414..0.518] — Glossy Dark-Purple Aviator Goggle Lenses
//   Region C2: u[0.672..0.832],  v[0.414..0.518] — Worn Brown Leather + Hammered Brass Goggle Cups & Strap
//   Region C3: u[0.844..0.996],  v[0.414..0.518] — Pale Ice-Blue Stitched Pillow Mittens
//   Region C4: u[0.500..0.996],  v[0.529..0.633] — Wide Flared Yellow-Tan Burlap Sleeves + Hollow Cuff
//   Region D1: u[0.004..0.488],  v[0.645..0.996] — Bolted Wood Planks + Riveted Darkened Iron + Soot Bore
//   Region D2: u[0.500..0.809],  v[0.645..0.996] — Lashed Bamboo Frame + Stretched Yellow-Tan Rotor Wings
//   Region D3: u[0.820..0.996],  v[0.645..0.822] — Carved Brown Timber Rotor Spars & Turned Pull-Handle
//   Region D4: u[0.820..0.996],  v[0.834..0.996] — Forged Tarnished Blue-Gray Iron (Arm, Pulley, Chain, Hub)
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn azimuth_front_center_u(x: f32, y: f32) -> f32 {
    // 0.50 faces -Y (front toward player / Bay #31), 0.0/1.0 wraps seamlessly at +Y back!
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

/// Exact local orthonormal frame of each beveled aviator goggle cup & domed lens
/// matching `rot(82, 0, ±19) | move(∓0.088/+0.125, -0.228, 0.482)` in `hoodstyler_body.sculta`.
fn goggle_cup_basis(is_left: bool) -> (Vec3, Vec3, Vec3, Vec3) {
    let yaw = if is_left { 19.0f32 } else { -19.0f32 }.to_radians();
    let (sx, cx) = 82.0f32.to_radians().sin_cos();
    let (sz, cz) = yaw.sin_cos();
    let center = Vec3::new(if is_left { -0.088 } else { 0.125 }, -0.228, 0.482);
    let right = Vec3::new(cz, sz, 0.0);
    let up = Vec3::new(-sz * cx, cz * cx, sx);
    let fwd = Vec3::new(sz * sx, -cz * sx, cx);
    (center, right, up, fwd)
}

fn compute_body_tri_uvs(kind: BodyPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    const CX: f32 = 0.0183;
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);

    match kind {
        BodyPartKind::Collar => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u_a = azimuth_front_center_u(p[i].x - CX, p[i].y - 0.015);
                let tv = ((0.298 - p[i].z) / 0.186).clamp(0.0, 1.0);
                out[i] = [u_a, (YA0_0 + 4.0 + tv * (YA0_1 - YA0_0 - 8.0)) / ATLAS_F];
            }
            unwrap_tri_u(&mut out);
            out
        }
        BodyPartKind::Cloak => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u_a = azimuth_front_center_u(p[i].x - CX, p[i].y - 0.01);
                let tv = ((0.295 - p[i].z) / 1.290).clamp(0.0, 1.0);
                out[i] = [u_a, (YA1_0 + 4.0 + tv * (YA1_1 - YA1_0 - 8.0)) / ATLAS_F];
            }
            unwrap_tri_u(&mut out);
            out
        }
        BodyPartKind::Hood => {
            let mut raw_lu = [
                azimuth_front_center_u(p[0].x - CX, p[0].y + 0.02),
                azimuth_front_center_u(p[1].x - CX, p[1].y + 0.02),
                azimuth_front_center_u(p[2].x - CX, p[2].y + 0.02),
            ];
            let lo = raw_lu[0].min(raw_lu[1]).min(raw_lu[2]);
            let hi = raw_lu[0].max(raw_lu[1]).max(raw_lu[2]);
            if hi - lo > 0.5 {
                // Unwrap back-seam triangles cleanly onto whichever side of the midline their centroid sits
                if c.x >= CX {
                    for u in &mut raw_lu {
                        if *u < 0.5 {
                            *u = 0.996;
                        }
                    }
                } else {
                    for u in &mut raw_lu {
                        if *u > 0.5 {
                            *u = 0.004;
                        }
                    }
                }
            }
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let tv = ((0.666 - p[i].z) / 0.431).clamp(0.0, 1.0);
                out[i] = [
                    (XB_0 + 4.0 + raw_lu[i] * (XB_1 - XB_0 - 8.0)) / ATLAS_F,
                    (YB_0 + 4.0 + tv * (YB_1 - YB_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::Strap => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = azimuth_front_center_u(p[i].x - CX, p[i].y + 0.02);
                let lu = ping_pong_u(ang, 2.0);
                let lv = (((0.545 - p[i].z) / 0.105) * 0.52 + 0.06).clamp(0.06, 0.58);
                out[i] = [
                    (XC2_0 + 4.0 + lu * (XC2_1 - XC2_0 - 8.0)) / ATLAS_F,
                    (YC2_0 + 4.0 + lv * (YC2_1 - YC2_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::GoggleL | BodyPartKind::GoggleR => {
            let (center, right, up, fwd) = goggle_cup_basis(kind == BodyPartKind::GoggleL);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rel = p[i] - center;
                let depth = rel.dot(fwd);
                let rx = rel.dot(right);
                let ry = rel.dot(up);
                let r_perp = rx.hypot(ry);
                let ang = (ry.atan2(rx) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = if r_perp < 0.070 && depth < 0.056 {
                    0.94
                } else if depth >= 0.042 {
                    (0.66 + ((depth - 0.042) / 0.028) * 0.17).clamp(0.65, 0.84)
                } else {
                    (0.08 + ((depth + 0.060) / 0.102) * 0.48).clamp(0.08, 0.58)
                };
                out[i] = [
                    (XC2_0 + 4.0 + lu * (XC2_1 - XC2_0 - 8.0)) / ATLAS_F,
                    (YC2_0 + 4.0 + lv * (YC2_1 - YC2_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::LensL | BodyPartKind::LensR => {
            let (center, right, up, _fwd) = goggle_cup_basis(kind == BodyPartKind::LensL);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rel = p[i] - center;
                let du = (rel.dot(right) / 0.078).clamp(-0.96, 0.96);
                let dv = (-rel.dot(up) / 0.078).clamp(-0.96, 0.96);
                out[i] = [
                    (XC1_0 + (0.5 + 0.46 * du) * (XC1_1 - XC1_0)) / ATLAS_F,
                    (YC1_0 + (0.5 + 0.46 * dv) * (YC1_1 - YC1_0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::SleeveL | BodyPartKind::SleeveR => {
            let is_l = kind == BodyPartKind::SleeveL;
            let is_cap = if is_l {
                navg.x < -0.55 && c.x < -0.990
            } else {
                navg.x > 0.55 && c.x > 1.050
            };
            let yc = if is_l { 0.16f32 } else { 0.12f32 };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - 0.04).atan2(p[i].y - yc) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let sv = if is_cap {
                    0.94
                } else {
                    let s = if is_l {
                        (-p[i].x - 0.26) / 0.755
                    } else {
                        (p[i].x - 0.30) / 0.780
                    };
                    (s * 0.76 + 0.02).clamp(0.02, 0.78)
                };
                out[i] = [
                    (XC4_0 + 4.0 + lu * (XC4_1 - XC4_0 - 8.0)) / ATLAS_F,
                    (YC4_0 + 4.0 + sv * (YC4_1 - YC4_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        BodyPartKind::HandL | BodyPartKind::HandR => {
            let is_l = kind == BodyPartKind::HandL;
            let (xc, yc, zc) = if is_l {
                (-1.14f32, 0.184f32, 0.152f32)
            } else {
                (1.21f32, 0.122f32, 0.182f32)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - zc).atan2(p[i].x - xc) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let s_val = (((p[i].y - yc) / 0.068) * 0.55 + n[i].y * 0.65).clamp(-1.0, 1.0);
                let lv = (0.50 - 0.44 * s_val).clamp(0.04, 0.96);
                out[i] = [
                    (XC3_0 + 4.0 + lu * (XC3_1 - XC3_0 - 8.0)) / ATLAS_F,
                    (YC3_0 + 4.0 + lv * (YC3_1 - YC3_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
    }
}

fn compute_pack_tri_uvs(kind: PackPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);

    match kind {
        PackPartKind::Engine => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = azimuth_front_center_u(p[i].x - 0.001, p[i].y + 0.02);
                let lu = ping_pong_u(ang, 2.0);
                let z = p[i].z;
                let lv = if z >= 0.42 {
                    (((0.699 - z) / 0.279) * 0.21 + 0.015).clamp(0.015, 0.225)
                } else if z >= -0.25 {
                    0.24 + ((0.42 - z) / 0.67).clamp(0.0, 1.0) * 0.43
                } else {
                    0.685 + ((-0.25 - z) / 0.384).clamp(0.0, 1.0) * 0.185
                };
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD1_0 + 4.0 + lv * (YD1_1 - YD1_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PackPartKind::Cannon => {
            let dx_c = c.x - 0.492;
            let dz_c = c.z - 0.212;
            // Normalize by `scale(1.00, 1.04, 1.00)` (local Y -> world Z after +90 deg X rot) so
            // the entire rolled iron bezel lip (`r_eff >= 0.280`) stays 100% continuous iron and
            // ONLY the strictly inward hollow bore (`r_eff < 0.278`) maps to soot-black!
            let r_eff = dx_c.hypot(dz_c / 1.04);
            let inward = (dx_c * navg.x + (dz_c / 1.04) * navg.z) < -0.015;
            let is_bore = c.y < -1.14
                && ((r_eff < 0.16 && c.y > -1.24) || (r_eff < 0.278 && inward));
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - 0.212).atan2(p[i].x - 0.492) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = if is_bore {
                    0.95
                } else {
                    let y = p[i].y;
                    if y >= 0.58 {
                        (((1.065 - y) / 0.485) * 0.21 + 0.015).clamp(0.015, 0.225)
                    } else if y >= -0.05 {
                        0.24 + ((0.58 - y) / 0.63).clamp(0.0, 1.0) * 0.43
                    } else {
                        0.685 + ((-0.05 - y) / 1.535).clamp(0.0, 1.0) * 0.188
                    }
                };
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD1_0 + 4.0 + lv * (YD1_1 - YD1_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PackPartKind::Mount => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].x + 0.42) * 1.8 + (p[i].y - 0.30) * 1.8).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = 0.25 + ((-0.21 - p[i].z) / 0.31).clamp(0.0, 1.0) * 0.41;
                out[i] = [
                    (XD1_0 + 4.0 + lu * (XD1_1 - XD1_0 - 8.0)) / ATLAS_F,
                    (YD1_0 + 4.0 + lv * (YD1_1 - YD1_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PackPartKind::Arm | PackPartKind::Pulley | PackPartKind::Chain | PackPartKind::RotorHub => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (lu, lv) = match kind {
                    PackPartKind::RotorHub => {
                        let ang = ((p[i].y + 0.073).atan2(p[i].x - 0.001) / TAU).rem_euclid(1.0);
                        (
                            ping_pong_u(ang, 2.0),
                            ((0.966 - p[i].z) / 0.367).clamp(0.04, 0.96),
                        )
                    }
                    PackPartKind::Chain => {
                        let ang = ((p[i].y + 0.998).atan2(p[i].x + 0.890) / TAU).rem_euclid(1.0);
                        (
                            ping_pong_u(ang, 2.0),
                            ((p[i].z + 0.24) * 3.0).rem_euclid(1.0).clamp(0.05, 0.95),
                        )
                    }
                    _ => (
                        ping_pong_u(((p[i].x + p[i].y) * 1.2).rem_euclid(1.0), 2.0),
                        ((0.55 - p[i].z) / 0.98).clamp(0.04, 0.96),
                    ),
                };
                out[i] = [
                    (XD4_0 + 4.0 + lu * (XD4_1 - XD4_0 - 8.0)) / ATLAS_F,
                    (YD4_0 + 4.0 + lv * (YD4_1 - YD4_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PackPartKind::Handle => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].y + 1.005).atan2(p[i].x + 0.878) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = ((-0.170 - p[i].z) / 0.335).clamp(0.04, 0.96);
                out[i] = [
                    (XD3_0 + 4.0 + lu * (XD3_1 - XD3_0 - 8.0)) / ATLAS_F,
                    (YD3_0 + 4.0 + lv * (YD3_1 - YD3_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PackPartKind::Spar0 | PackPartKind::Spar1 | PackPartKind::Spar2 => {
            let az = kind.blade_azimuth_rad().unwrap_or(0.0);
            let (dy, dx) = az.sin_cos();
            let (px_d, py_d) = (-dy, dx);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rx = p[i].x - 0.001;
                let ry = p[i].y + 0.073;
                let r = rx * dx + ry * dy;
                let w = rx * px_d + ry * py_d;
                let ang = ((p[i].z - 0.88).atan2(w) / TAU).rem_euclid(1.0);
                let lu = ping_pong_u(ang, 2.0);
                let lv = (r / 1.38).clamp(0.02, 0.98);
                out[i] = [
                    (XD3_0 + 4.0 + lu * (XD3_1 - XD3_0 - 8.0)) / ATLAS_F,
                    (YD3_0 + 4.0 + lv * (YD3_1 - YD3_0 - 8.0)) / ATLAS_F,
                ];
            }
            out
        }
        PackPartKind::Wing0 | PackPartKind::Wing1 | PackPartKind::Wing2 => {
            let az = kind.blade_azimuth_rad().unwrap_or(0.0);
            let (dy, dx) = az.sin_cos();
            let (px_d, py_d) = (-dy, dx);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rx = p[i].x - 0.001;
                let ry = p[i].y + 0.073;
                let r = rx * dx + ry * dy;
                let w = rx * px_d + ry * py_d;
                let lv = ((r - 0.245) / 1.135).clamp(0.01, 0.99);
                let hw = 0.238 + 0.145 * lv;
                let lu = (0.50 + 0.48 * (w / hw)).clamp(0.02, 0.98);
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
// Anatomical-Bucket CPA Skin Weight Transfer (`orig_mesh.deform` -> Remastered Mesh)
//   Isolates body hood/goggles (`bone[10]`), sleeves (`bones[1,2,6,7]`), mittens
//   (`bones[4,5,8,9]`), sagging skirt (`bones[0,3]`), plus pack engine (`bone[0]`),
//   pull-arm (`bone[1]`), blunderbuss cannon (`bones[2,3]`), pulley/chain/handle
//   (`bones[4,5]`), and spinning 3-blade rotor (`bone[6]`) with ZERO spikes!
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
        Some(Self {
            cloak: WeightBucket::from_filter(&all_v, &all_w, |v| {
                (v.x - 0.0183).abs() < 0.56 && v.z < 0.32
            }),
            hood: WeightBucket::from_filter(&all_v, &all_w, |v| {
                (v.x - 0.0183).abs() < 0.32 && v.z >= 0.22
            }),
            sleeve_l: WeightBucket::from_filter(&all_v, &all_w, |v| {
                (-1.03..=-0.30).contains(&v.x) && v.z >= -0.28
            }),
            sleeve_r: WeightBucket::from_filter(&all_v, &all_w, |v| {
                (0.34..=1.10).contains(&v.x) && v.z >= -0.28
            }),
            hand_l: WeightBucket::from_filter(&all_v, &all_w, |v| v.x <= -1.005 && v.z >= 0.04),
            hand_r: WeightBucket::from_filter(&all_v, &all_w, |v| v.x >= 1.060 && v.z >= 0.06),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: BodyPartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            BodyPartKind::Cloak | BodyPartKind::Collar => {
                self.cloak.transfer(&self.all_v, &self.all_w, query_pos)
            }
            BodyPartKind::Hood => self.hood.transfer(&self.all_v, &self.all_w, query_pos),
            // Keep aviator goggles, domed lenses & leather strap 100% rigid with the head bone!
            BodyPartKind::Strap
            | BodyPartKind::GoggleL
            | BodyPartKind::GoggleR
            | BodyPartKind::LensL
            | BodyPartKind::LensR => {
                let w = self.hood.transfer(
                    &self.all_v,
                    &self.all_w,
                    &[Vec3::new(0.0183, -0.04, 0.48)],
                );
                vec![w.into_iter().next().unwrap_or_else(|| vec![(10, 1.0)]); query_pos.len()]
            }
            BodyPartKind::SleeveL => self.sleeve_l.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::SleeveR => self.sleeve_r.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::HandL => self.hand_l.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::HandR => self.hand_r.transfer(&self.all_v, &self.all_w, query_pos),
        }
    }
}

struct PackWeightBuckets {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    engine: WeightBucket,
    arm: WeightBucket,
    cannon: WeightBucket,
    pull_chain: WeightBucket,
    handle: WeightBucket,
    rotor: WeightBucket,
}

impl PackWeightBuckets {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        if orig_mesh.vertices.is_empty() || deform.weights.is_empty() {
            return None;
        }
        let all_v: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let all_w = deform.weights.clone();

        let is_rotor = |v: Vec3| {
            v.z >= 0.595
                && (v.x.abs() > 0.52
                    || v.z >= 0.705
                    || (v.x.abs() < 0.085 && (-0.145..=-0.015).contains(&v.y)))
        };
        let is_cannon = |v: Vec3| {
            v.x > 0.085
                && v.z < 0.630
                && (v.y < -0.42
                    || v.y > 0.42
                    || (v.x > 0.35 && (-0.08..=0.02).contains(&v.y) && (0.0..=0.35).contains(&v.z)))
        };
        let is_pull_zone = |v: Vec3| v.x < -0.74 && v.y < -0.86 && v.z < 0.55;
        let is_arm_mount = |v: Vec3| {
            v.x < -0.23
                && v.x > -0.94
                && v.z > -0.53
                && v.z < 0.49
                && !(v.x < -0.75 && v.y < -0.88 && v.z < 0.36)
                && !(v.x > -0.51 && v.y.abs() < 0.40 && v.z > -0.24)
        };
        let is_engine = |v: Vec3| {
            v.x.abs() <= 0.515
                && (-0.41..=0.41).contains(&v.y)
                && v.z <= 0.705
                && !is_cannon(v)
                && !(v.x < -0.23 && v.y > 0.20 && (-0.53..=-0.20).contains(&v.z))
        };

        Some(Self {
            engine: WeightBucket::from_filter(&all_v, &all_w, is_engine),
            arm: WeightBucket::from_filter(&all_v, &all_w, is_arm_mount),
            cannon: WeightBucket::from_filter(&all_v, &all_w, is_cannon),
            pull_chain: WeightBucket::from_filter(&all_v, &all_w, |v| {
                is_pull_zone(v) && v.z >= -0.20
            }),
            handle: WeightBucket::from_filter(&all_v, &all_w, |v| is_pull_zone(v) && v.z <= -0.15),
            rotor: WeightBucket::from_filter(&all_v, &all_w, is_rotor),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: PackPartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            PackPartKind::Engine => self.engine.transfer(&self.all_v, &self.all_w, query_pos),
            PackPartKind::Mount | PackPartKind::Arm => {
                self.arm.transfer(&self.all_v, &self.all_w, query_pos)
            }
            PackPartKind::Cannon => self.cannon.transfer(&self.all_v, &self.all_w, query_pos),
            PackPartKind::Pulley | PackPartKind::Chain => {
                self.pull_chain.transfer(&self.all_v, &self.all_w, query_pos)
            }
            PackPartKind::Handle => self.handle.transfer(&self.all_v, &self.all_w, query_pos),
            // Keep the entire overhead 3-blade rotor + hub cap 100% rigid with the rotor spin bone (`bone[6]`)!
            PackPartKind::RotorHub
            | PackPartKind::Spar0
            | PackPartKind::Spar1
            | PackPartKind::Spar2
            | PackPartKind::Wing0
            | PackPartKind::Wing1
            | PackPartKind::Wing2 => {
                let w = self.rotor.transfer(
                    &self.all_v,
                    &self.all_w,
                    &[Vec3::new(0.001, -0.073, 0.88)],
                );
                vec![w.into_iter().next().unwrap_or_else(|| vec![(6, 1.0)]); query_pos.len()]
            }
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

/// Analytical 11-bone fallback used only when an `orig_mesh` has no `DeformSet`
/// (e.g., standalone geometry unit tests without live CPA game files).
fn fallback_body_weights(kind: BodyPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        BodyPartKind::Hood
        | BodyPartKind::Strap
        | BodyPartKind::GoggleL
        | BodyPartKind::GoggleR
        | BodyPartKind::LensL
        | BodyPartKind::LensR => vec![(10, 1.0)],
        BodyPartKind::Collar => {
            let t_neck = smoothstep(0.20, 0.29, p.z) * 0.45;
            normalize_weights(vec![(0, 1.0 - t_neck), (10, t_neck)])
        }
        BodyPartKind::Cloak => {
            let t_skirt = smoothstep(-0.32, -0.60, p.z);
            normalize_weights(vec![(0, 1.0 - t_skirt), (3, t_skirt)])
        }
        BodyPartKind::SleeveR => {
            let t_el = smoothstep(0.56, 0.84, p.x);
            normalize_weights(vec![(1, 1.0 - t_el), (6, t_el)])
        }
        BodyPartKind::SleeveL => {
            let t_el = smoothstep(-0.52, -0.80, p.x);
            normalize_weights(vec![(2, 1.0 - t_el), (7, t_el)])
        }
        BodyPartKind::HandR => {
            let t_tip = smoothstep(1.27, 1.35, p.x);
            normalize_weights(vec![(8, 1.0 - t_tip), (4, t_tip)])
        }
        BodyPartKind::HandL => {
            let t_tip = smoothstep(-1.20, -1.28, p.x);
            normalize_weights(vec![(9, 1.0 - t_tip), (5, t_tip)])
        }
    }
}

/// Analytical 7-bone fallback for the helicopter pack, side blunderbuss cannon,
/// pull-chain starter, and overhead 3-blade rotor.
fn fallback_pack_weights(kind: PackPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        PackPartKind::Engine => vec![(0, 1.0)],
        PackPartKind::Mount | PackPartKind::Arm => vec![(1, 1.0)],
        PackPartKind::Cannon => {
            let t_muz = smoothstep(-0.18, -1.04, p.y);
            normalize_weights(vec![(2, 1.0 - t_muz), (3, t_muz)])
        }
        PackPartKind::Pulley | PackPartKind::Chain => vec![(4, 1.0)],
        PackPartKind::Handle => {
            let t_bot = smoothstep(-0.26, -0.45, p.z);
            normalize_weights(vec![(4, 1.0 - t_bot), (5, t_bot)])
        }
        PackPartKind::RotorHub
        | PackPartKind::Spar0
        | PackPartKind::Spar1
        | PackPartKind::Spar2
        | PackPartKind::Wing0
        | PackPartKind::Wing1
        | PackPartKind::Wing2 => vec![(6, 1.0)],
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 Shared PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedHoodstylerTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodstyler PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodstyler png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodstyler png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodstyler PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_hoodstyler_textures() -> &'static BakedHoodstylerTextures {
    static CACHE: OnceLock<BakedHoodstylerTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(HOODSTYLER_ALBEDO_PNG)])
            .expect("hoodstyler MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(HOODSTYLER_PBR_PNG)])
            .expect("hoodstyler MaterialCraft pbr atlas");
        BakedHoodstylerTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the ONE shared 1024×1024 MaterialCraft PBR material slot
/// used by BOTH `hoodstyler_body` (`charact/cagoustic01.gf`) AND `hoodstyler_pack`
/// (`charact/cagoustic01.gf` + `charact/cagoustic02.gf`) -> 1 opaque draw call per mesh!
fn get_or_register_hoodstyler_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == HOODSTYLER_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_hoodstyler_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: HOODSTYLER_ALBEDO_TEX_PATH.into(),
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
        path: HOODSTYLER_PBR_TEX_PATH.into(),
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
/// for the 11-bone Hoodstyler / Hoodstormer body (`NIN_m_NewStic` obj[0],
/// `charact/cagoustic01.gf`, `163` verts / `322` tris, `11` bones). Skips stub meshes.
pub(super) fn try_build_hoodstyler_body_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 11 || orig_mesh.vertices.len() < 100 {
        return None;
    }
    let material = get_or_register_hoodstyler_material(scene);
    let buckets = BodyWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_hoodstyler_body_geometry(material, buckets.as_ref()))
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the 7-bone Hoodstyler / Hoodstormer helicopter pack, side blunderbuss
/// cannon, pull-chain & 3-blade rotor (`NIN_m_NewStic` obj[1],
/// `charact/cagoustic01.gf` + `charact/cagoustic02.gf`, `269` verts / `428` tris,
/// `7` bones). Skips stub meshes.
pub(super) fn try_build_hoodstyler_pack_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 7 || orig_mesh.vertices.len() < 150 {
        return None;
    }
    let material = get_or_register_hoodstyler_material(scene);
    let buckets = PackWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_hoodstyler_pack_geometry(material, buckets.as_ref()))
}

fn build_hoodstyler_body_geometry(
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

fn build_hoodstyler_pack_geometry(
    material: usize,
    buckets: Option<&PackWeightBuckets>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_pack_obj();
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
            let uvs = compute_pack_tri_uvs(part.kind, p_local, n_local);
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
            weights.extend(part_verts.iter().map(|&pos| fallback_pack_weights(part.kind, pos)));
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
    fn sculta_hoodstyler_parses_lean_and_weights_body_11_and_pack_7_bones() {
        // 1. Hoodstyler 11-bone Body (`hoodstyler_body.obj`: 12 watertight parts, 2,500..=3,400 tris, NO feet!)
        let parsed_body = parsed_body_obj();
        assert_eq!(
            parsed_body.parts.len(),
            12,
            "expected cloak, collar, hood, strap, 2 goggle cups, 2 lenses, 2 sleeves, 2 hands"
        );
        let body = build_hoodstyler_body_geometry(0, None);
        assert_eq!(body.parts.len(), 1, "Hoodstyler body must render in ONE single opaque draw call");
        let body_tris = body.parts[0].corners.len() / 3;
        assert!(
            (2_500..=3_400).contains(&body_tris),
            "expected lean 2,500..3,400-tri Hoodstyler body, got {body_tris}"
        );
        assert_eq!(body.vertices.len(), body.normals.len());
        assert_eq!(body.vertices.len(), body.weights.len());

        let mut body_bone_hits = [0usize; 11];
        let (mut blo, mut bhi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in body.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "body weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 11, "invalid body bone index {b}");
                if w > 0.20 {
                    body_bone_hits[b as usize] += 1;
                }
            }
            assert!((body.normals[i].length() - 1.0).abs() < 1e-3);
            blo = blo.min(body.vertices[i]);
            bhi = bhi.max(body.vertices[i]);
        }
        for (b, &cnt) in body_bone_hits.iter().enumerate() {
            assert!(cnt >= 15, "Hoodstyler body bone {b} must influence >=15 verts, got {cnt}");
        }

        // Exact original `NIN_m_NewStic` obj[0] rest bounds:
        // lo = [-1.320, -0.428, -0.995] .. hi = [+1.394, +0.464, +0.666]
        assert!((blo.x - (-1.320)).abs() < 0.04, "body min X out of range: {}", blo.x);
        assert!((bhi.x - 1.394).abs() < 0.04, "body max X out of range: {}", bhi.x);
        assert!((blo.y - (-0.428)).abs() < 0.04, "body min Y out of range: {}", blo.y);
        assert!((bhi.y - 0.464).abs() < 0.04, "body max Y out of range: {}", bhi.y);
        assert!((blo.z - (-0.995)).abs() < 0.02, "body bottom Z must rest near -0.995, got {}", blo.z);
        assert!((bhi.z - 0.666).abs() < 0.02, "body hood crown Z must reach near +0.666, got {}", bhi.z);

        // 2. Helicopter Pack, Cannon & 3-Blade Rotor (`hoodstyler_pack.obj`: 14 parts, 2,200..=3,200 tris, 7 bones)
        let parsed_pack = parsed_pack_obj();
        assert_eq!(
            parsed_pack.parts.len(),
            14,
            "expected engine, cannon, mount, arm, pulley, chain, handle, hub, 3 spars, 3 thick wings"
        );
        let pack = build_hoodstyler_pack_geometry(0, None);
        assert_eq!(pack.parts.len(), 1, "Hoodstyler pack must render in ONE single opaque draw call");
        let pack_tris = pack.parts[0].corners.len() / 3;
        assert!(
            (2_200..=3_900).contains(&pack_tris),
            "expected lean 2,200..3,900-tri Hoodstyler pack, got {pack_tris}"
        );
        assert_eq!(pack.vertices.len(), pack.normals.len());
        assert_eq!(pack.vertices.len(), pack.weights.len());

        let mut pack_bone_hits = [0usize; 7];
        let (mut plo, mut phi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in pack.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "pack weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 7, "invalid pack bone index {b}");
                if w > 0.25 {
                    pack_bone_hits[b as usize] += 1;
                }
            }
            assert!((pack.normals[i].length() - 1.0).abs() < 1e-3);
            plo = plo.min(pack.vertices[i]);
            phi = phi.max(pack.vertices[i]);
        }
        for (b, &cnt) in pack_bone_hits.iter().enumerate() {
            assert!(cnt >= 30, "Hoodstyler pack bone {b} must influence >=30 verts, got {cnt}");
        }

        // Exact original `NIN_m_NewStic` obj[1] rest bounds:
        // lo = [-1.271, -1.584, -0.634] .. hi = [+1.375, +1.280, +0.978]
        assert!((plo.x - (-1.271)).abs() < 0.04, "pack min X out of range: {}", plo.x);
        assert!((phi.x - 1.375).abs() < 0.04, "pack max X out of range: {}", phi.x);
        assert!((plo.y - (-1.584)).abs() < 0.04, "pack min Y out of range: {}", plo.y);
        assert!((phi.y - 1.280).abs() < 0.04, "pack max Y out of range: {}", phi.y);
        assert!((plo.z - (-0.634)).abs() < 0.02, "pack bottom Z must reach near -0.634, got {}", plo.z);
        assert!((phi.z - 0.978).abs() < 0.02, "pack rotor top Z must reach near +0.978, got {}", phi.z);
    }

    #[test]
    fn materialcraft_hoodstyler_atlas_has_burlap_goggles_wood_iron_and_rotor_canvas() {
        let baked = baked_hoodstyler_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let ice_blue_px = a
            .chunks_exact(4)
            .filter(|px| px[2] > 140 && px[1] > 120 && px[0] > 95 && px[2] > px[0])
            .count();
        let slate_blue_px = a
            .chunks_exact(4)
            .filter(|px| px[2] > 85 && px[2] > px[0].saturating_add(20) && px[0] < 115)
            .count();
        let leather_wood_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 70 && px[0] > px[1].saturating_add(25) && px[1] > px[2].saturating_add(15) && px[2] < 55)
            .count();
        let yellow_tan_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 130 && px[1] > 115 && px[2] < 110)
            .count();
        let purple_goggle_px = a
            .chunks_exact(4)
            .filter(|px| px[2] > 70 && px[2] > px[1].saturating_add(25) && px[0] > px[1].saturating_add(10) && px[3] > 8)
            .count();

        let metallic_px = p.chunks_exact(4).filter(|px| px[2] > 150).count();
        let gloss_lens_px = p.chunks_exact(4).filter(|px| px[3] < 45).count();
        let matte_px = p.chunks_exact(4).filter(|px| px[3] > 180).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 12 || (px[1] as i32 - 128).abs() > 12)
            .count();

        assert!(ice_blue_px > 200_000, "expected pale ice-blue burlap hood, collar & mittens, got {ice_blue_px}");
        assert!(slate_blue_px > 100_000, "expected dusty slate-blue lower skirt burlap, got {slate_blue_px}");
        assert!(leather_wood_px > 120_000, "expected worn brown leather harness & weathered oak wood planks, got {leather_wood_px}");
        assert!(yellow_tan_px > 100_000, "expected yellow-tan sleeves, rotor canvas & stitches, got {yellow_tan_px}");
        assert!(purple_goggle_px > 5_000, "expected glossy dark-purple aviator goggle lenses, got {purple_goggle_px}");
        assert!(metallic_px > 90_000, "expected metallic riveted iron engine, cannon, chain, hub & brass bezels, got {metallic_px}");
        assert!(gloss_lens_px > 10_000, "expected glossy low-roughness aviator goggle lenses, got {gloss_lens_px}");
        assert!(matte_px > 600_000, "expected matte coarse woven burlap, canvas & timber, got {matte_px}");
        assert!(tilted_normals > 500_000, "expected rich burlap weave, stitches, bamboo lashings, wood & rivets, got {tilted_normals}");
    }
}
