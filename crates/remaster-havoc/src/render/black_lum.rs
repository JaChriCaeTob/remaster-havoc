//! High-fidelity Black Lum / Darklum (`ODA_mDarkLum` obj[0], `charact/darklum.gf`,
//! 32 levels · every combat encounter!, Dev Playground Bay `"Black Lum"`) authored
//! with Sculta (`assets/black_lum.sculta` -> `assets/black_lum.obj`), paired with
//! ONE shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space normal
//! atlas (`assets/black_lum_{albedo,pbr}.png`), and rendered with our real-time
//! **GPU Instanced Shell-Fur Pipeline** (`render/fur.rs` + `fur.wgsl`)!
//!
//! - **Continuous Connected Organic Anatomy (`2,288` tris, 7 watertight parts, 0 disconnected limbs):**
//!   faithful Rayman 3 Black Lum silhouette in exact 13-bone rest space
//!   (`X[-0.635..+0.635]`, `Y[-0.290..+0.448]`, `Z[-0.253..+0.295]` before fur extrusion):
//!   - **ONE single continuous sculpted `lum_body` mesh** uniting the plump squat fuzzy
//!     skull (`bone[0]`), flush overhanging scowling V-brows (`bone[3]`, `bone[4]`),
//!     plump cheeks & mouth corners (`bone[9]`, `bone[10]`), wide protruding rolled pale-slate
//!     upper frog-lip, deep smooth empty grinning mouth cavity (**NO tongue `bone[6]`**,
//!     **NO monster fangs!**), AND the **continuous lower jaw, lower lip & compact rounded chin
//!     (`bone[5]`)** — skinned smoothly via anatomical-bucketed `transfer_skin_weights` from
//!     `orig_mesh` so the lower jaw, cheeks, and brows NEVER detach at any animation frame!
//!   - **Deeply-Seated Expressive Eyeballs (`lum_eye_r` `bone[1]`, `lum_eye_l` `bone[2]`):**
//!     huge luminous pale butter-cream / sulphur-yellow oval eyes nearly touching at the center
//!     bridge with their rear halves buried deeply inside `lum_body` behind sculpted overhanging
//!     brows and cheek rims (ZERO floating seam from front, 3/4, or side profile!), topped with
//!     flush glossy obsidian pupils (`lum_pupil_r` `bone[7]`, `lum_pupil_l` `bone[8]`).
//!   - **Tattered Curled-Tip Smoky Lilac Insect Wings (`lum_wing_r` `bone[11]`, `lum_wing_l` `bone[12]`):**
//!     scalloped dragonfly wings with dark raised chitin veins and smooth spiral tips anchored
//!     deeply inside the solid back of `lum_body`.
//! - **Real-Time Multi-Layer GPU Shell-Fur (`FurPass`) Sharing ONE Atlas (Zero Duplicate Textures):**
//!   - `fur_long_mat` (`length: 0.130`, `density: 58.0`, `taper: 1.75`, `droop: 0.012`, `layers: 20`):
//!     wild spiky fuzzy charcoal-slate hair exploding around the crown, temples, wide side cheeks & back.
//!   - `fur_short_mat` (`length: 0.042`, `density: 72.0`, `taper: 1.45`, `droop: 0.006`, `layers: 12`):
//!     plush short fuzz across the scowling brows, face margin, and compact fuzzy lower jaw/chin.
//!   - `bare_mat` (`fur: None`): smooth glowing eyes, glossy obsidian pupils, rolled pale-slate frog-lips,
//!     dark hollow grinning mouth interior, eye socket beds, and smoky lilac veined insect wings.
//! - **100% Optional & Skeleton-Exact:**
//!   replaces `ODA_mDarkLum` obj[0] (`bones.len() == 13 && orig_mesh.vertices.len() >= 250`,
//!   cleanly skipping the 6-bone 172-vert swarm mesh `obj[7]`) when **Updated Models (`M`)**
//!   is active, toggling cleanly back to the original 2003 mesh when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{FurLook, ModernLook, PbrCharacterLook, PbrCharacterOrganicLook, PbrInsectWingLook};

const BLACK_LUM_OBJ: &str = include_str!("../../assets/black_lum.obj");
const BLACK_LUM_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/black_lum_albedo.png");
const BLACK_LUM_PBR_PNG: &[u8] = include_bytes!("../../assets/black_lum_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const BLACK_LUM_ALBEDO_TEX_PATH: &str = "procedural/black_lum_albedo.gf";
const BLACK_LUM_PBR_TEX_PATH: &str = "procedural/black_lum_pbr.gf";

const BODY_CENTER: Vec3 = Vec3::new(0.0, -0.010, -0.025);

const FUR_LONG_LOOK: FurLook = FurLook {
    length: 0.130,
    density: 58.0,
    taper: 1.75,
    droop: 0.012,
    tip_tint: [0.38, 0.40, 0.48],
    layers: 12,
};

const FUR_SHORT_LOOK: FurLook = FurLook {
    length: 0.042,
    density: 72.0,
    taper: 1.45,
    droop: 0.006,
    tip_tint: [0.34, 0.36, 0.42],
    layers: 8,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlackLumPartKind {
    Body,
    EyeR,
    EyeL,
    PupilR,
    PupilL,
    WingR,
    WingL,
}

impl BlackLumPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "lum_body" => Some(Self::Body),
            "lum_eye_r" => Some(Self::EyeR),
            "lum_eye_l" => Some(Self::EyeL),
            "lum_pupil_r" => Some(Self::PupilR),
            "lum_pupil_l" => Some(Self::PupilL),
            "lum_wing_r" => Some(Self::WingR),
            "lum_wing_l" => Some(Self::WingL),
            _ => None,
        }
    }

    /// Rigid CPA bone index for articulated sub-organs (`lum_body` uses continuous multi-bone skinning!).
    fn rigid_bone_index(self) -> u8 {
        match self {
            Self::Body => 0,
            Self::EyeR => 1,
            Self::EyeL => 2,
            Self::PupilR => 7,
            Self::PupilL => 8,
            Self::WingR => 11,
            Self::WingL => 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyMatBucket {
    Bare,
    FurShort,
    FurLong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyUvZone {
    FrontDisk,
    BackDisk,
    MouthCavity,
}

#[derive(Debug, Clone, Copy)]
struct BlackLumMaterials {
    fur_long: usize,
    fur_short: usize,
    bare: usize,
    wings: usize,
}

struct ParsedBlackLumPart {
    kind: BlackLumPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedBlackLumObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedBlackLumPart>,
}

fn parsed_black_lum_obj() -> &'static ParsedBlackLumObj {
    static CACHE: OnceLock<ParsedBlackLumObj> = OnceLock::new();
    CACHE.get_or_init(parse_black_lum_obj)
}

fn parse_black_lum_obj() -> ParsedBlackLumObj {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(BlackLumPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in BLACK_LUM_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = BlackLumPartKind::from_obj_name(rest.trim()) {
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
        // Compute 100% smooth area-weighted vertex normals across `lum_body` so extruded
        // 20-layer GPU shell-fur layers fan outward seamlessly with ZERO seam cracks, while
        // keeping tattered insect-wing blade silhouettes sharp!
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
            BlackLumPartKind::Body => -2.0, // Always smooth across continuous furred body!
            BlackLumPartKind::WingR | BlackLumPartKind::WingL => 0.60,
            _ => 0.25,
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
        parts.push(ParsedBlackLumPart { kind, tris });
    }

    ParsedBlackLumObj { positions, parts }
}

// =============================================================================
// Per-Triangle Fur-Coat & Atlas Zone Classifier on Continuous `lum_body`
//   - Eye socket beds behind eyeballs, rolled frog-lips & empty mouth cavity -> Bare (`fur: None`)
//   - Overhanging V-brows, front cheek margin & compact fuzzy lower chin -> FurShort (`0.042u`, 12 shells)
//   - Wild crown, temples, wide side cheeks & full round back -> FurLong (`0.130u`, 20 shells)
// =============================================================================

fn classify_body_tri(p: [Vec3; 3]) -> (BodyMatBucket, BodyUvZone) {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let fn_dir = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
    let ax = c.x.abs();

    // 1. Eye socket bed directly behind/under eyeballs -> bare (ZERO fur poking through yellow eyes!)
    let ex = (ax - 0.074) / 0.080;
    let ez = (c.z - 0.090) / 0.084;
    if c.y < -0.118 && (ex * ex + ez * ez) < 1.00 {
        return (BodyMatBucket::Bare, BodyUvZone::FrontDisk);
    }
    if c.y < -0.155 && ax < 0.022 && (0.015..0.130).contains(&c.z) {
        return (BodyMatBucket::Bare, BodyUvZone::FrontDisk);
    }

    // 2. Smooth empty grinning mouth cavity & rolled pale-slate frog-lips -> bare!
    let x_norm = (ax / 0.218).min(1.0);
    let x_curve = x_norm.powf(1.65);
    let z_top = 0.002 - 0.056 * x_curve;
    let z_bot = -0.148 + 0.076 * x_curve;
    let z_cav_top = -0.022 - 0.036 * x_curve;
    let z_cav_bot = -0.118 + 0.048 * x_curve;

    if ax < 0.212 && c.y < -0.048 && c.z > z_cav_bot && c.z < z_cav_top {
        if fn_dir.x.abs() < 0.84 || c.y < -0.135 {
            return (BodyMatBucket::Bare, BodyUvZone::MouthCavity);
        }
    }
    if ax < 0.220 && c.y < -0.112 && c.z > z_bot && c.z < z_top {
        if fn_dir.x.abs() < 0.88 || c.y < -0.150 {
            return (BodyMatBucket::Bare, BodyUvZone::FrontDisk);
        }
    }

    let uv_zone = if c.y <= 0.020 { BodyUvZone::FrontDisk } else { BodyUvZone::BackDisk };

    // 3. Short plush fur: overhanging brows, front cheek margin, and compact fuzzy lower jaw/chin!
    if c.z < -0.150 && c.y < 0.015 {
        return (BodyMatBucket::FurShort, uv_zone);
    }
    if c.y < -0.068 && c.z <= 0.160 && ax <= 0.172 {
        return (BodyMatBucket::FurShort, uv_zone);
    }

    // 4. Long spiky fuzzy fur: wild crown, temples, wide side cheeks & full round back!
    (BodyMatBucket::FurLong, uv_zone)
}

// =============================================================================
// Analytical Dual-Hemisphere & Organ UV Mapping onto 1024×1024 MaterialCraft Atlas
//   Region A1: x [0..508],    y [0..508]    — Front Hemisphere (`lum_body` y <= +0.02, zero polar pinch!)
//   Region A2: x [516..1024], y [0..508]    — Back Hemisphere (`lum_body` y > +0.02, identical UV scale!)
//   Region B1: x [0..250],    y [524..774]  — Glowing Pale Butter-Yellow Eyeballs
//   Region B2: x [262..430],  y [524..774]  — Glossy Obsidian Pupils + Crisp Catchlight
//   Region C:  x [0..430],    y [786..1024] — Smooth Dark Hollow Grinning Mouth Cavity (NO tongue!)
//   Region D:  x [448..1024], y [524..1024] — High-Res Tattered Scalloped Smoky Lilac Insect Wing
// =============================================================================

/// Inverse rotation of `lum_wing_r` (`rot(-35.0, -17.5, 20.0) | move(0.054, 0.204, 0.034)`
/// in `assets/black_lum.sculta`) so every baked chitin vein & spiral curlicue aligns 1:1 with 3D lobes!
fn wing_r_inv_rot() -> Mat3 {
    static ROT: OnceLock<Mat3> = OnceLock::new();
    *ROT.get_or_init(|| {
        let r = Mat3::from_rotation_z(20.0f32.to_radians())
            * Mat3::from_rotation_y((-17.5f32).to_radians())
            * Mat3::from_rotation_x((-35.0f32).to_radians());
        r.transpose()
    })
}

fn compute_black_lum_tri_uvs(kind: BlackLumPartKind, p: [Vec3; 3], body_zone: BodyUvZone) -> [[f32; 2]; 3] {
    match kind {
        BlackLumPartKind::Body => {
            let mut out = [[0.0; 2]; 3];
            match body_zone {
                BodyUvZone::MouthCavity => {
                    // Region C: x [4..426] / 1024, y [790..1020] / 1024
                    for i in 0..3 {
                        let cu = ((p[i].x + 0.210) / 0.420).clamp(0.02, 0.98);
                        let cv = ((-0.060 - p[i].y) / 0.240).clamp(0.02, 0.98);
                        out[i] = [
                            (4.0 + cu * 422.0) / 1024.0,
                            (790.0 + cv * 230.0) / 1024.0,
                        ];
                    }
                }
                BodyUvZone::FrontDisk | BodyUvZone::BackDisk => {
                    let is_front = body_zone == BodyUvZone::FrontDisk;
                    for i in 0..3 {
                        let d = (p[i] - BODY_CENTER).normalize_or(Vec3::NEG_Y);
                        let dot_y = if is_front { -d.y } else { d.y };
                        let theta = dot_y.clamp(-1.0, 1.0).acos();
                        let r = (theta / (PI * 0.62)).min(1.0) * 0.475;
                        let lxz = d.x.hypot(d.z);
                        let (dx, dz) = if lxz > 1e-5 { (d.x / lxz, d.z / lxz) } else { (0.0, 0.0) };
                        if is_front {
                            let fu = 0.50 + dx * r;
                            let fv = 0.50 - dz * r;
                            out[i] = [(fu * 508.0) / 1024.0, (fv * 508.0) / 1024.0];
                        } else {
                            let bu = 0.50 - dx * r;
                            let bv = 0.50 - dz * r;
                            out[i] = [(516.0 + bu * 508.0) / 1024.0, (bv * 508.0) / 1024.0];
                        }
                    }
                }
            }
            out
        }
        BlackLumPartKind::EyeR | BlackLumPartKind::EyeL => {
            // Region B1: x [4..246] / 1024, y [528..770] / 1024 (radial front-cornea projection)
            let cx = if kind == BlackLumPartKind::EyeR { 0.074 } else { -0.074 };
            let (cy, cz) = (-0.160, 0.090);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let mut dx = (p[i].x - cx) / 0.074;
                let mut dz = (cz - p[i].z) / 0.082;
                let dy_back = ((p[i].y - cy) / 0.070).max(0.0);
                let r = dx.hypot(dz);
                if r > 1e-4 && dy_back > 0.0 {
                    let sr = (r + dy_back * (0.98 - r) * 0.72).min(0.98) / r;
                    dx *= sr;
                    dz *= sr;
                }
                let ex = dx.clamp(-0.98, 0.98);
                let ey = dz.clamp(-0.98, 0.98);
                out[i] = [
                    (125.0 + ex * 119.0) / 1024.0,
                    (649.0 + ey * 119.0) / 1024.0,
                ];
            }
            out
        }
        BlackLumPartKind::PupilR | BlackLumPartKind::PupilL => {
            // Region B2: x [266..426] / 1024, y [528..770] / 1024
            let cx = if kind == BlackLumPartKind::PupilR { 0.068 } else { -0.068 };
            let cz = 0.080;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let dx = ((p[i].x - cx) / 0.024).clamp(-0.95, 0.95);
                let dz = ((cz - p[i].z) / 0.029).clamp(-0.95, 0.95);
                out[i] = [
                    (346.0 + dx * 78.0) / 1024.0,
                    (649.0 + dz * 118.0) / 1024.0,
                ];
            }
            out
        }
        BlackLumPartKind::WingR | BlackLumPartKind::WingL => {
            // Region D: x [448..1024] / 1024, y [524..1024] / 1024 (exact inverse wing transform!)
            let is_left = kind == BlackLumPartKind::WingL;
            let inv_rot = wing_r_inv_rot();
            let wing_origin = Vec3::new(0.054, 0.204, 0.034);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let pw = if is_left { Vec3::new(-p[i].x, p[i].y, p[i].z) } else { p[i] };
                let loc = inv_rot * (pw - wing_origin);
                let wu = ((loc.x + 0.042) / 0.692).clamp(0.008, 0.992);
                let wv = ((0.145 - loc.z) / 0.310).clamp(0.008, 0.992);
                out[i] = [
                    (448.0 + wu * 576.0) / 1024.0,
                    (524.0 + wv * 500.0) / 1024.0,
                ];
            }
            out
        }
    }
}

// =============================================================================
// Continuous Anatomical-Bucket Skin Weight Transfer for `lum_body`
//   Guarantees the continuous lower jaw (`bone[5]`), cheeks (`bone[9]`/`bone[10]`),
//   brows (`bone[3]`/`bone[4]`), and head (`bone[0]`) bend seamlessly with ZERO
//   cross-lip bleed and ZERO detached parts at any animation frame (excluding unused
//   tongue `bone[6]`)!
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn is_body_shell_bone(b: u8) -> bool {
    matches!(b, 0 | 3 | 4 | 5 | 9 | 10)
}

/// Smooth continuous analytical rest-space weights for `lum_body` (used as fallback
/// when `orig_mesh` deform data is unavailable, e.g. offline unit tests).
fn body_fallback_weights(p: Vec3) -> Vec<(u8, f32)> {
    let ax = p.x.abs();
    // Overhanging scowl brows (`bone[3]` +X, `bone[4]` -X)
    let w_brow = smoothstep(0.012, 0.042, ax)
        * (1.0 - smoothstep(0.165, 0.215, ax))
        * smoothstep(-0.070, -0.140, p.y)
        * smoothstep(0.118, 0.148, p.z)
        * (1.0 - smoothstep(0.195, 0.218, p.z));
    // Continuous plump cheeks & mouth corners (`bone[9]` +X, `bone[10]` -X)
    let w_cheek = smoothstep(0.155, 0.195, ax)
        * smoothstep(0.085, 0.010, p.y)
        * smoothstep(-0.175, -0.115, p.z)
        * (1.0 - smoothstep(0.015, 0.060, p.z));
    // Continuous lower jaw, lower lip & chin (`bone[5]`): strictly below mouth split so upper lip NEVER bleeds!
    let x_norm = (ax / 0.215).min(1.0);
    let z_split = -0.072 + 0.006 * x_norm.powf(1.6);
    let w_jaw = smoothstep(z_split, z_split - 0.028, p.z)
        * smoothstep(0.045, -0.055, p.y)
        * (1.0 - 0.55 * w_cheek);

    let mut raw: Vec<(u8, f32)> = Vec::with_capacity(4);
    if w_brow > 1e-3 {
        raw.push((if p.x >= 0.0 { 3 } else { 4 }, w_brow));
    }
    if w_cheek > 1e-3 {
        raw.push((if p.x >= 0.0 { 9 } else { 10 }, w_cheek));
    }
    if w_jaw > 1e-3 {
        raw.push((5, w_jaw));
    }
    let s_other: f32 = raw.iter().map(|&(_, w)| w).sum();
    if s_other < 0.999 {
        raw.push((0, (1.0 - s_other).max(0.0)));
    }
    let tot: f32 = raw.iter().map(|&(_, w)| w).sum();
    if tot > 1e-6 {
        for (_, w) in &mut raw {
            *w /= tot;
        }
        raw
    } else {
        vec![(0, 1.0)]
    }
}

struct BodyWeightTransfer {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    upper_v: Vec<Vec3>,
    upper_w: Vec<Vec<(u8, f32)>>,
    lower_v: Vec<Vec3>,
    lower_w: Vec<Vec<(u8, f32)>>,
}

impl BodyWeightTransfer {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        let n = orig_mesh.vertices.len().min(deform.weights.len());
        if n == 0 {
            return None;
        }
        let mut all_v = Vec::with_capacity(n);
        let mut all_w = Vec::with_capacity(n);
        let mut upper_v = Vec::with_capacity(n);
        let mut upper_w = Vec::with_capacity(n);
        let mut lower_v = Vec::with_capacity(n);
        let mut lower_w = Vec::with_capacity(n);

        for i in 0..n {
            let ws = &deform.weights[i];
            let Some(&(dom_b, _)) = ws.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
                continue;
            };
            // Skip eye, pupil, wing, and removed-tongue vertices so they never pollute `lum_body`.
            if !is_body_shell_bone(dom_b) {
                continue;
            }
            let mut clean: Vec<(u8, f32)> = ws
                .iter()
                .copied()
                .filter(|&(b, w)| is_body_shell_bone(b) && w > 1e-4)
                .collect();
            let sum: f32 = clean.iter().map(|&(_, w)| w).sum();
            if sum <= 1e-6 {
                continue;
            }
            for (_, w) in &mut clean {
                *w /= sum;
            }
            let p = Vec3::from_array(orig_mesh.vertices[i]);
            let has_jaw = clean.iter().any(|&(b, w)| b == 5 && w > 0.05);
            let has_brow = clean.iter().any(|&(b, w)| (b == 3 || b == 4) && w > 0.05);

            all_v.push(p);
            all_w.push(clean.clone());
            if !has_jaw {
                upper_v.push(p);
                upper_w.push(clean.clone());
            }
            if !has_brow {
                lower_v.push(p);
                lower_w.push(clean);
            }
        }
        if all_v.len() < 32 {
            return None;
        }
        Some(Self { all_v, all_w, upper_v, upper_w, lower_v, lower_w })
    }

    fn transfer_body_verts(&self, query: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        let mut out = vec![Vec::new(); query.len()];
        let mut upper_idx = Vec::new();
        let mut upper_pos = Vec::new();
        let mut lower_idx = Vec::new();
        let mut lower_pos = Vec::new();
        let mut back_idx = Vec::new();
        let mut back_pos = Vec::new();

        for (i, &p) in query.iter().enumerate() {
            let x_norm = (p.x.abs() / 0.215).min(1.0);
            let z_split = -0.072 + 0.006 * x_norm.powf(1.6);
            if p.z > z_split && p.y < -0.04 {
                upper_idx.push(i);
                upper_pos.push(p);
            } else if p.z <= z_split && p.y < 0.06 {
                lower_idx.push(i);
                lower_pos.push(p);
            } else {
                back_idx.push(i);
                back_pos.push(p);
            }
        }

        let apply = |idxs: &[usize], pos: &[Vec3], sv: &[Vec3], sw: &[Vec<(u8, f32)>], dst: &mut [Vec<(u8, f32)>]| {
            if pos.is_empty() {
                return;
            }
            let src_v = if !sv.is_empty() { sv } else { &self.all_v };
            let src_w = if !sw.is_empty() { sw } else { &self.all_w };
            let res = crate::rework_mesh::transfer_skin_weights(src_v, src_w, pos);
            for (&qi, w) in idxs.iter().zip(res) {
                dst[qi] = if w.is_empty() { vec![(0, 1.0)] } else { w };
            }
        };

        apply(&upper_idx, &upper_pos, &self.upper_v, &self.upper_w, &mut out);
        apply(&lower_idx, &lower_pos, &self.lower_v, &self.lower_w, &mut out);
        apply(&back_idx, &back_pos, &self.all_v, &self.all_w, &mut out);
        out
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedBlackLumTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("black lum PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("black lum png buf size")];
    let info = reader.next_frame(&mut buf).expect("black lum png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected black lum PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_black_lum_obj();
    let _ = baked_black_lum_textures();
}

fn baked_black_lum_textures() -> &'static BakedBlackLumTextures {
    static CACHE: OnceLock<BakedBlackLumTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(BLACK_LUM_ALBEDO_PNG)])
            .expect("black lum MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(BLACK_LUM_PBR_PNG)])
            .expect("black lum MaterialCraft pbr atlas");
        BakedBlackLumTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

fn make_black_lum_material(tex0_slot: usize, tex1_slot: usize, modern: ModernLook) -> MaterialData {
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    MaterialData {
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
        modern: Some(modern),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    }
}

fn black_lum_fur_long_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_black_lum_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.65,
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0; 3],
            fur: Some(FUR_LONG_LOOK),
        }),
    )
}

fn black_lum_fur_short_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_black_lum_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.65,
            normal_strength: 1.22,
            sss: 0.0,
            sss_tint: [0.0; 3],
            fur: Some(FUR_SHORT_LOOK),
        }),
    )
}

fn black_lum_bare_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_black_lum_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 1.75,
            normal_strength: 1.20,
        }),
    )
}

fn black_lum_wing_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_black_lum_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrInsectWing(PbrInsectWingLook {
            opacity: 0.36,
            vein_opacity: 0.48,
            iridescence: 0.46,
            normal_strength: 1.25,
        }),
    )
}

/// Registers (or reuses) the 4 shared-atlas MaterialData slots (`fur_long`, `fur_short`, `bare`, `wings`)
/// pointing at ONE single pair of 1024×1024 GPU textures (zero duplicate GPU textures!).
fn get_or_register_black_lum_materials(scene: &mut LevelSceneData) -> BlackLumMaterials {
    let is_black_lum_mat = |m: &MaterialData| {
        m.layers
            .first()
            .and_then(|l| scene.textures.get(l.texture))
            .is_some_and(|t| t.path == BLACK_LUM_ALBEDO_TEX_PATH)
    };
    let existing_long = scene
        .materials
        .iter()
        .position(|m| is_black_lum_mat(m) && m.fur().is_some_and(|f| f.length > 0.08));
    let existing_short = scene
        .materials
        .iter()
        .position(|m| is_black_lum_mat(m) && m.fur().is_some_and(|f| f.length <= 0.08));
    let existing_bare = scene
        .materials
        .iter()
        .position(|m| is_black_lum_mat(m) && m.pbr_character().is_some() && m.fur().is_none());
    let existing_wings = scene
        .materials
        .iter()
        .position(|m| is_black_lum_mat(m) && m.insect_wing().is_some());

    if let (Some(fur_long), Some(fur_short), Some(bare), Some(wings)) =
        (existing_long, existing_short, existing_bare, existing_wings)
    {
        return BlackLumMaterials { fur_long, fur_short, bare, wings };
    }

    let baked = baked_black_lum_textures();
    let tex0_slot = scene
        .textures
        .iter()
        .position(|t| t.path == BLACK_LUM_ALBEDO_TEX_PATH)
        .unwrap_or_else(|| {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: BLACK_LUM_ALBEDO_TEX_PATH.into(),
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
            slot
        });
    let tex1_slot = scene
        .textures
        .iter()
        .position(|t| t.path == BLACK_LUM_PBR_TEX_PATH)
        .unwrap_or_else(|| {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: BLACK_LUM_PBR_TEX_PATH.into(),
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
            slot
        });

    let fur_long = existing_long.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(black_lum_fur_long_material(tex0_slot, tex1_slot));
        s
    });
    let fur_short = existing_short.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(black_lum_fur_short_material(tex0_slot, tex1_slot));
        s
    });
    let bare = existing_bare.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(black_lum_bare_material(tex0_slot, tex1_slot));
        s
    });
    let wings = existing_wings.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(black_lum_wing_material(tex0_slot, tex1_slot));
        s
    });

    BlackLumMaterials { fur_long, fur_short, bare, wings }
}

/// Builds the continuous GPU shell-fur + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the 13-bone flying Black Lum / Darklum (`ODA_mDarkLum` obj[0],
/// `charact/darklum.gf`, `326` verts / `438` tris, `13` bones).
/// Guard cleanly skips the 6-bone 172-vert elongated swarm/transformation mesh `obj[7]`.
pub(super) fn try_build_black_lum_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 13 || orig_mesh.vertices.len() < 250 {
        return None;
    }
    let materials = get_or_register_black_lum_materials(scene);
    let transfer = BodyWeightTransfer::from_orig_mesh(orig_mesh);
    Some(build_black_lum_geometry(materials, transfer.as_ref()))
}

fn build_black_lum_geometry(
    materials: BlackLumMaterials,
    transfer: Option<&BodyWeightTransfer>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_black_lum_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut weights = Vec::with_capacity(total_tris);

    let mut corners_bare = Vec::with_capacity(total_tris * 2);
    let mut corners_fur_short = Vec::with_capacity(total_tris);
    let mut corners_fur_long = Vec::with_capacity(total_tris * 2);
    let mut corners_wings = Vec::with_capacity(total_tris);

    let mut body_vert_indices = Vec::with_capacity(800);
    let mut body_vert_positions = Vec::with_capacity(800);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let part_tag = part.kind as u8;
        let rigid_bone = part.kind.rigid_bone_index();
        let is_wing = matches!(part.kind, BlackLumPartKind::WingR | BlackLumPartKind::WingL);
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let (mat_bucket, uv_zone) = if part.kind == BlackLumPartKind::Body {
                classify_body_tri(p_local)
            } else {
                (BodyMatBucket::Bare, BodyUvZone::FrontDisk)
            };
            let uvs = compute_black_lum_tri_uvs(part.kind, p_local, uv_zone);
            let dst_corners = if is_wing {
                &mut corners_wings
            } else {
                match mat_bucket {
                    BodyMatBucket::Bare => &mut corners_bare,
                    BodyMatBucket::FurShort => &mut corners_fur_short,
                    BodyMatBucket::FurLong => &mut corners_fur_long,
                }
            };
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
                    if part.kind == BlackLumPartKind::Body {
                        body_vert_indices.push(idx as usize);
                        body_vert_positions.push(pos);
                        weights.push(Vec::new());
                    } else {
                        weights.push(vec![(rigid_bone, 1.0)]);
                    }
                    idx
                });
                dst_corners.push((out_idx, uvs[k]));
            }
        }
    }

    // Assign continuous multi-bone skin weights to every `lum_body` vertex (from live CPA
    // `orig_mesh` via anatomical-bucketed `transfer_skin_weights`, with smooth analytical fallback).
    if let Some(xfer) = transfer {
        let transferred = xfer.transfer_body_verts(&body_vert_positions);
        for (&vi, ws) in body_vert_indices.iter().zip(transferred) {
            weights[vi] = ws;
        }
    } else {
        for (&vi, &pos) in body_vert_indices.iter().zip(&body_vert_positions) {
            weights[vi] = body_fallback_weights(pos);
        }
    }

    let make_part = |material: usize, corners: Vec<(u32, [f32; 2])>| ReworkedCharPart {
        material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners,
        is_liquid_glass: false,
    };

    let mut parts = Vec::with_capacity(4);
    if !corners_bare.is_empty() {
        parts.push(make_part(materials.bare, corners_bare));
    }
    if !corners_fur_short.is_empty() {
        parts.push(make_part(materials.fur_short, corners_fur_short));
    }
    if !corners_fur_long.is_empty() {
        parts.push(make_part(materials.fur_long, corners_fur_long));
    }
    if !corners_wings.is_empty() {
        parts.push(make_part(materials.wings, corners_wings));
    }

    ReworkedCharacterMesh { vertices, normals, weights, parts }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_black_lum_parses_lean_and_weights_all_13_bones() {
        let parsed = parsed_black_lum_obj();
        assert_eq!(
            parsed.parts.len(),
            7,
            "expected unified continuous lum_body + 2 deeply-seated eyes + 2 pupils + 2 wings (NO tongue, NO disconnected fur cones/jaw/brows/arms)"
        );

        let mats = BlackLumMaterials { fur_long: 0, fur_short: 1, bare: 2, wings: 3 };
        let rw = build_black_lum_geometry(mats, None);
        assert_eq!(
            rw.parts.len(),
            4,
            "Black Lum must split cleanly into bare + fur_short + fur_long + translucent wings sharing ONE atlas"
        );
        let tris: usize = rw.parts.iter().map(|p| p.corners.len() / 3).sum();
        assert!(
            (1_800..=2_600).contains(&tris),
            "expected lean 1,800..2,600-tri Black Lum, got {tris}"
        );
        assert_eq!(rw.vertices.len(), rw.normals.len());
        assert_eq!(rw.vertices.len(), rw.weights.len());

        // Verify shell-fur & translucent wing material definitions share identical texture slots!
        let m_long = black_lum_fur_long_material(10, 11);
        let m_short = black_lum_fur_short_material(10, 11);
        let m_bare = black_lum_bare_material(10, 11);
        let m_wings = black_lum_wing_material(10, 11);
        assert!(m_long.fur().is_some(), "fur_long_mat must enable GPU Shell-Fur (FurLook)");
        assert!(m_short.fur().is_some(), "fur_short_mat must enable GPU Shell-Fur (FurLook)");
        assert!(m_bare.fur().is_none(), "bare_mat must keep eyes & mouth 100% fur-free");
        assert!(m_wings.insect_wing().is_some() && m_wings.fur().is_none(), "wing_mat must use translucent insect_wing shader");
        assert!(m_long.pbr_character().is_some() && m_short.pbr_character().is_some() && m_bare.pbr_character().is_some());
        assert_eq!(m_long.layers[0].texture, m_bare.layers[0].texture);
        assert_eq!(m_short.layers[1].texture, m_bare.layers[1].texture);
        assert_eq!(m_wings.layers[0].texture, m_bare.layers[0].texture);

        let mut bone_hits = [0usize; 13];
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in rw.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 13, "invalid bone index {b}");
                if w > 0.50 {
                    bone_hits[b as usize] += 1;
                }
            }
            assert!((rw.normals[i].length() - 1.0).abs() < 1e-3);
            lo = lo.min(rw.vertices[i]);
            hi = hi.max(rw.vertices[i]);
        }
        // Tongue `bone[6]` is intentionally removed; all 12 active bones must be cleanly weighted!
        assert_eq!(bone_hits[6], 0, "removed tongue bone[6] must own 0 vertices");
        for (b, &cnt) in bone_hits.iter().enumerate() {
            if b == 6 {
                continue;
            }
            assert!(cnt >= 20, "Black Lum active bone {b} must own >=20 verts, got {cnt}");
        }

        // Exact solid rest bounds matching `ODA_mDarkLum` obj[0] (GPU shell-fur adds +0.13u silhouette halo!):
        // X[-0.635..+0.635], Y[-0.290..+0.448], Z[-0.253..+0.295]
        assert!((lo.x - (-0.635)).abs() < 0.03, "min X wingspan out of range: {}", lo.x);
        assert!((hi.x - 0.635).abs() < 0.03, "max X wingspan out of range: {}", hi.x);
        assert!((lo.y - (-0.290)).abs() < 0.03, "front lip min Y out of range: {}", lo.y);
        assert!((hi.y - 0.448).abs() < 0.03, "wing back max Y out of range: {}", hi.y);
        assert!((lo.z - (-0.253)).abs() < 0.03, "chin min Z out of range: {}", lo.z);
        assert!((hi.z - 0.295).abs() < 0.03, "wing crest max Z out of range: {}", hi.z);
    }

    #[test]
    fn materialcraft_black_lum_atlas_has_fur_glowing_eyes_wings_and_normals() {
        let baked = baked_black_lum_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let fur_charcoal_px = a
            .chunks_exact(4)
            .filter(|px| {
                (8..=95).contains(&px[0])
                    && (8..=90).contains(&px[1])
                    && (10..=105).contains(&px[2])
            })
            .count();
        let void_black_px = a
            .chunks_exact(4)
            .filter(|px| px[0] < 6 && px[1] < 6 && px[2] < 6)
            .count();
        let eye_yellow_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 180 && px[1] > 165 && px[2] < 220 && px[3] >= 80)
            .count();
        let eye_emissive_px = a.chunks_exact(4).filter(|px| px[3] >= 100).count();
        let gloss_eye_px = p.chunks_exact(4).filter(|px| px[3] < 50).count();
        let matte_fur_px = p.chunks_exact(4).filter(|px| px[3] > 165).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        let w = ATLAS_SIZE as usize;
        let mut lip_slate_px = 0usize;
        for py in 0..508 {
            for px in 0..508 {
                let idx = (py * w + px) * 4;
                if a[idx] >= 75 && a[idx + 1] >= 70 && a[idx + 2] >= 85 && a[idx + 3] < 10 {
                    lip_slate_px += 1;
                }
            }
        }
        let mut wing_lilac_px = 0usize;
        let mut wing_vein_normals = 0usize;
        for py in 524..w {
            for px in 448..w {
                let idx = (py * w + px) * 4;
                if a[idx + 2] > a[idx].saturating_add(8) && a[idx] > 65 && a[idx + 1] > 55 && a[idx + 2] > 90 {
                    wing_lilac_px += 1;
                }
                if (p[idx] as i32 - 128).abs() > 18 || (p[idx + 1] as i32 - 128).abs() > 18 {
                    wing_vein_normals += 1;
                }
            }
        }

        assert!(
            fur_charcoal_px > 600_000,
            "expected rich tangled charcoal-slate fur with dusty sheen, got {fur_charcoal_px}"
        );
        assert_eq!(
            void_black_px, 0,
            "Black Lum fur must never crush to pure flat 0,0,0 void black, got {void_black_px}"
        );
        assert!(
            eye_yellow_px > 20_000,
            "expected glowing pale butter-cream/sulphur-yellow eyes, got {eye_yellow_px}"
        );
        assert!(
            eye_emissive_px > 20_000,
            "expected emissive glow mask in albedo.a on demonic eyes, got {eye_emissive_px}"
        );
        assert!(
            lip_slate_px > 4_000,
            "expected smooth curled pale-slate frog-lips & eye collars, got {lip_slate_px}"
        );
        assert!(
            wing_lilac_px > 120_000,
            "expected high-res smoky lilac-lavender veined insect wing membrane, got {wing_lilac_px}"
        );
        assert!(gloss_eye_px > 60_000, "expected glossy low-roughness eyes & pupils, got {gloss_eye_px}");
        assert!(matte_fur_px > 450_000, "expected matte shaggy charcoal fur, got {matte_fur_px}");
        assert!(
            tilted_normals > 500_000,
            "expected rich fur clump, eye rim, frog-lip & wing vein normal relief, got {tilted_normals}"
        );
        assert!(
            wing_vein_normals > 35_000,
            "expected raised branching chitin veins in wing region normal map, got {wing_vein_normals}"
        );
    }

    #[test]
    fn gpu_render_black_lum_closeup() {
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
            label: Some("black_lum_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("BLACK_LUM_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("black_lum_target"),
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
            .find(|i| i.title == "Black Lum" || i.internal_name == "ODA_mDarkLum")
            .expect("Black Lum bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_800..=2_600).contains(&bay.modern_tris) && bay.orig_tris >= 350 && bay.orig_tris <= 800,
            "unexpected Black Lum bay tris: orig={} modern={}",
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save black lum preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(0.38, -1.28, 0.22), c);
        let cam_side = look_at(c + Vec3::new(1.18, -0.35, 0.24), c);

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_black_lum_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_black_lum_side.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_black_lum_classic.png")).as_deref(),
        );

        // Confirm real campaign `intro_15` (`ODA_mDarkLum`) hooks cleanly with GPU shell-fur materials!
        let lvl = r3_data::level::Level::load(&dir, "intro_15").expect("intro_15");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == BLACK_LUM_ALBEDO_TEX_PATH),
            "intro_15 must register the upgraded Black Lum MaterialCraft PBR texture!"
        );
        let fur_mats = lvl_data
            .materials
            .iter()
            .filter(|m| {
                m.fur().is_some()
                    && m.layers
                        .first()
                        .and_then(|l| lvl_data.textures.get(l.texture))
                        .is_some_and(|t| t.path == BLACK_LUM_ALBEDO_TEX_PATH)
            })
            .count();
        assert_eq!(fur_mats, 2, "intro_15 must register both fur_long and fur_short Black Lum materials!");
    }
}
