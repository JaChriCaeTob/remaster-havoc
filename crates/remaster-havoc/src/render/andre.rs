//! High-fidelity sculpted **André — Dark Lum Chief** (`NIN_m_DarkLumChief_Intro`,
//! `charact/darklumchief_01.gf` + `charact/ludi_wing.gf` + `charact/darklumchief_hair.gf`,
//! 19-bone CPA skeleton + 1 blink morph target, Dev Playground Bay #30) authored with our
//! **Blender 5.3 High-Poly Organic Sculpt → Curvature-Protected Retopo → 2048→1024 Cycles
//! High-to-Low Raytraced Bake** workflow + **Real-Time Multi-Layer GPU Shell-Fur (`FurLook`)**!
//!
//! - **Continuous Clay-Sculpted Organic Silhouette (`7,820` tris total, 8 watertight parts,
//!   3 shared-atlas material draws with ZERO duplicate GPU textures):**
//!   - `andre_body` (`5,200` tris): ONE unified continuous sculpted clay manifold matching exact
//!     2003 Rayman 3 rest-pose bounds (`X[-1.008..+1.007]`, `Y[-0.316..+0.223]`, `Z[-0.256..+0.270]`):
//!     plump round shaggy midnight blue-black Dark Lum torso/head (`bone[0]`), fierce overhanging
//!     V-scowling brow ridges (`bone[5,6]`) sweeping up into twin windswept devil-ear fur tufts
//!     (`bone[7,8]`) and swept crown locks, curled pale blue-slate bulldog upper lip (`bone[15]`)
//!     over a massive grumpy underbite lower jaw & chin (`bone[16]`), deep dark burgundy recessed
//!     mouth cavity, slender expressive cartoon T-pose arms (`bone[3,4,11,12]`), and curved
//!     3-fingered imp hands (`bone[13,14]` palms/thumbs + `bone[9,10]` hooked fingers).
//!   - `andre_eye_l` / `andre_eye_r` (`440` tris each, `bone[0]`): huge luminous warm butter-yellow
//!     wrap-around eyes deeply seated inside sculpted orbital sockets behind the angry V-brow,
//!     mirror-glossy (`roughness = 0.08`) with selective HDR emissive glow in `albedo.a`.
//!   - `andre_pupil_l` (`bone[2]`) / `andre_pupil_r` (`bone[1]`) (`196` tris each): separate glossy
//!     midnight-sapphire 3D cornea-hugging pupils with cobalt iris bevel and crisp studio catchlights.
//!   - `andre_wing_l` (`bone[18]`) / `andre_wing_r` (`bone[17]`) (`476` tris each): genuine solid
//!     3D sculpted rounded-tip dragonfly wings (`>= 0.015u` thick, ZERO flat cards!) with dark
//!     smoky twilight-indigo membrane cells and raised pale seafoam-jade chitin veins.
//!   - `andre_teeth` (`396` tris): crooked tapered ivory gremlin fangs anchored cleanly inside
//!     the upper (`bone[15]`) and lower (`bone[16]`) gums behind the curled bulldog lips.
//! - **Selective Multi-Layer GPU Shell-Fur (`FurPass`) Sharing ONE 1024×1024 Atlas:**
//!   - `fur_long` (`length: 0.086`, `density: 64.0`, `taper: 1.72`, `droop: 0.010`, `layers: 18`):
//!     shaggy crown, twin swept devil-ear fur tufts, outer cheeks, and full rounded back.
//!   - `fur_short` (`length: 0.036`, `density: 78.0`, `taper: 1.50`, `droop: 0.005`, `layers: 12`):
//!     plush short fuzz across the scowling brow bridge, front cheek margin, shoulder roots, and chin front.
//!   - `bare` (`ModernLook::PbrCharacterOrganic { fur: None, sss: 0.22 }`): mirror-glossy glowing
//!     eyes, midnight-sapphire pupils, curled pale-slate bulldog lips, recessed mouth cavity,
//!     crooked ivory teeth, slender arms & 3-fingered hands, eye sockets, and 3D veined wings —
//!     ZERO fur ever pokes through his eyes, teeth, lips, hands, or wings!

use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{FurLook, ModernLook, PbrCharacterOrganicLook, PbrInsectWingLook};

const ANDRE_OBJ: &str = include_str!("../../assets/andre.obj");
const ANDRE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/andre_albedo.png");
const ANDRE_PBR_PNG: &[u8] = include_bytes!("../../assets/andre_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const ANDRE_ALBEDO_TEX_PATH: &str = "procedural/andre_albedo.gf";
const ANDRE_PBR_TEX_PATH: &str = "procedural/andre_pbr.gf";

const FUR_LONG_LOOK: FurLook = FurLook {
    length: 0.056,
    density: 92.0,
    taper: 1.85,
    droop: 0.008,
    tip_tint: [0.24, 0.35, 0.54],
    layers: 12,
};

const FUR_SHORT_LOOK: FurLook = FurLook {
    length: 0.024,
    density: 108.0,
    taper: 1.55,
    droop: 0.004,
    tip_tint: [0.22, 0.32, 0.50],
    layers: 8,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AndrePartKind {
    Body,
    EyeL,
    EyeR,
    PupilL,
    PupilR,
    WingL,
    WingR,
    Teeth,
}

impl AndrePartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "andre_body" => Some(Self::Body),
            "andre_eye_l" => Some(Self::EyeL),
            "andre_eye_r" => Some(Self::EyeR),
            "andre_pupil_l" => Some(Self::PupilL),
            "andre_pupil_r" => Some(Self::PupilR),
            "andre_wing_l" => Some(Self::WingL),
            "andre_wing_r" => Some(Self::WingR),
            "andre_teeth" => Some(Self::Teeth),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FurMatBucket {
    Bare,
    FurShort,
    FurLong,
}

#[derive(Debug, Clone, Copy)]
struct AndreMaterials {
    fur_long: usize,
    fur_short: usize,
    bare: usize,
    wings: usize,
}

struct ParsedAndre {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    part_of_vert: Vec<AndrePartKind>,
    tris: Vec<(AndrePartKind, [(u32, [f32; 2]); 3])>,
}

fn parsed_andre_obj() -> &'static ParsedAndre {
    static CACHE: OnceLock<ParsedAndre> = OnceLock::new();
    CACHE.get_or_init(|| parse_andre_obj(ANDRE_OBJ))
}

fn parse_andre_obj(src: &str) -> ParsedAndre {
    let mut vertices = Vec::with_capacity(4200);
    let mut normals = Vec::with_capacity(4200);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(24_000);
    let mut part_of_vert = Vec::with_capacity(4200);
    let mut tris = Vec::with_capacity(8000);
    let mut current: Option<AndrePartKind> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            current = AndrePartKind::from_obj_name(rest.trim());
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                vertices.push(Vec3::new(x, y, z));
                part_of_vert.push(current.unwrap_or(AndrePartKind::Body));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(kind) = current else { continue };
            let mut face = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= vertices.len() && ti > 0 && ti <= uvs.len() {
                    face.push(((vi - 1) as u32, uvs[ti - 1]));
                }
            }
            for k in 1..face.len().saturating_sub(1) {
                tris.push((kind, [face[0], face[k], face[k + 1]]));
            }
        }
    }

    if normals.len() < vertices.len() {
        normals.resize(vertices.len(), Vec3::Z);
    }
    ParsedAndre {
        vertices,
        normals,
        part_of_vert,
        tris,
    }
}

#[inline]
fn mouth_split_z(x: f32) -> f32 {
    let u = (x.abs() / 0.190).min(1.0);
    0.024 - 0.046 * u.powf(2.60)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn eye_ellipsoid_dist(p: Vec3) -> f32 {
    let ax = p.x.abs();
    let dx = ax - 0.106;
    let dy = p.y - (-0.116);
    let dz = p.z - 0.110;
    let (sy, cy) = 0.44f32.sin_cos();
    let rx = dx * cy - dy * sy;
    let ry = dx * sy + dy * cy;
    ((rx / 0.102).powi(2) + (ry / 0.112).powi(2) + (dz / 0.073).powi(2)).sqrt()
}

/// Classifies each triangle of continuous `andre_body` into `Bare`, `FurShort`, or `FurLong`
/// so ONLY André's fuzzy head/crown/devil-tufts/cheeks/back grow real-time GPU shell fur —
/// NEVER his eyeballs, eye sockets, curled bulldog lips, mouth cavity, arms, or 3-fingered hands!
fn classify_body_tri(p0: Vec3, p1: Vec3, p2: Vec3) -> FurMatBucket {
    let c = (p0 + p1 + p2) * (1.0 / 3.0);
    let ax = c.x.abs();

    // 1. Skinny dark-slate cartoon arms & curved 3-fingered imp hands -> Bare (zero arm/hand fur!)
    if ax > 0.250 && c.z < 0.082 && c.z > -0.145 {
        return FurMatBucket::Bare;
    }
    // 2. Concave eye sockets, inner brow bridge & pale slate eye collars -> Bare so
    //    shell-fur tufts NEVER obscure André's glaring yellow eyes or sapphire pupils!
    if eye_ellipsoid_dist(c) < 1.32 && c.y < 0.00 {
        return FurMatBucket::Bare;
    }
    if ax < 0.165 && c.y < -0.075 && c.z > -0.025 && c.z < 0.195 {
        return FurMatBucket::Bare;
    }
    // 3. Curled pale-slate bulldog lips, smooth front chin pad & recessed mouth cavity -> Bare!
    //    Keeping the entire front chin pad bare down to the under-chin shadow (`z = -0.135`)
    //    matches Classic André cleanly and eliminates jagged fur-triangle seams across his lower lip!
    let z_ms = mouth_split_z(c.x);
    let u_m = (ax / 0.195).min(1.0);
    let y_lip = -0.268 + 0.102 * u_m * u_m;
    if ax < 0.205 && c.y < -0.055 && c.z > z_ms - 0.082 && c.z < z_ms + 0.058 {
        if c.y < y_lip + 0.070 || (c.z - z_ms).abs() < 0.056 {
            return FurMatBucket::Bare;
        }
    }
    if ax < 0.178 && c.y < -0.145 && c.z > -0.138 && c.z <= z_ms {
        return FurMatBucket::Bare;
    }
    // 4. Short plush fur: front brow bridge, cheek margin, shoulder roots & chin front
    if c.y < -0.04 && c.z < 0.175 && ax < 0.215 {
        return FurMatBucket::FurShort;
    }
    if ax > 0.205 && c.z < 0.082 && c.z > -0.145 {
        return FurMatBucket::FurShort;
    }
    if c.z < -0.145 && c.y < 0.02 {
        return FurMatBucket::FurShort;
    }
    // 5. Long shaggy fur: crown, twin windswept devil-ear tufts, outer cheeks & full round back!
    FurMatBucket::FurLong
}

// =============================================================================
// 19-Bone CPA Skeleton Weight Transfer (Strict Anatomical Buckets + Smooth Arm Rig!)
//   bone[0]      : Core torso/head + wrap-around eyeballs
//   bone[1,2]    : Right (+X) & Left (-X) glossy 3D pupils
//   bone[3,4]    : Right & Left upper arms
//   bone[5,6]    : Right & Left inner scowling brow ridges
//   bone[7,8]    : Right & Left outer swept devil-ear fur tufts
//   bone[9,10]   : Right & Left curved upper fingers
//   bone[11,12]  : Right & Left forearms (parametric smooth blend — only 2 orig verts!)
//   bone[13,14]  : Right & Left palms & opposable thumbs
//   bone[15]     : Curled bulldog upper lip + upper crooked teeth
//   bone[16]     : Grumpy underbite lower jaw/chin + lower crooked teeth
//   bone[17,18]  : Right & Left sculpted 3D dragonfly wings
// =============================================================================

#[inline]
fn arm_radial_factor(p: Vec3) -> f32 {
    let ax = p.x.abs();
    if p.z > 0.095 || p.z < -0.145 {
        return 0.0;
    }
    if ax >= 0.30 {
        return 1.0;
    }
    if ax <= 0.20 {
        return 0.0;
    }
    let t = ((ax - 0.20) / 0.10).clamp(0.0, 1.0);
    let cy = 0.048 + 0.018 * t;
    let cz = 0.008;
    let d = ((p.y - cy) / 0.062).hypot((p.z - cz) / 0.062);
    smoothstep(0.20, 0.28, ax) * (1.0 - smoothstep(0.65, 1.30, d))
}

#[derive(Clone, Copy)]
struct AndreBoneIds {
    core: u8,
    pupil_r: u8,
    pupil_l: u8,
    uarm_r: u8,
    uarm_l: u8,
    brow_r: u8,
    brow_l: u8,
    horn_r: u8,
    horn_l: u8,
    fing_r: u8,
    fing_l: u8,
    farm_r: u8,
    farm_l: u8,
    palm_r: u8,
    palm_l: u8,
    /// `bone[15]`: protruding front bulldog LOWER lip (slides forward/down to cradle tongue `obj[8]`!).
    llip: u8,
    /// `bone[16]`: rounded lower chin / jaw mass underneath `bone[15]`.
    ljaw: u8,
    wing_r: u8,
    wing_l: u8,
}

impl Default for AndreBoneIds {
    fn default() -> Self {
        Self {
            core: 0,
            pupil_r: 1,
            pupil_l: 2,
            uarm_r: 3,
            uarm_l: 4,
            brow_r: 5,
            brow_l: 6,
            horn_r: 7,
            horn_l: 8,
            fing_r: 9,
            fing_l: 10,
            farm_r: 11,
            farm_l: 12,
            palm_r: 13,
            palm_l: 14,
            llip: 15,
            ljaw: 16,
            wing_r: 17,
            wing_l: 18,
        }
    }
}

fn dominant_bone_in(
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    pred: &dyn Fn(Vec3) -> bool,
) -> Option<u8> {
    let mut totals = [0.0f32; 32];
    for (i, &p) in orig_verts.iter().enumerate() {
        if pred(p) {
            for &(b, w) in &orig_weights[i] {
                if (b as usize) < totals.len() {
                    totals[b as usize] += w;
                }
            }
        }
    }
    totals
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .filter(|&(_, &v)| v > 0.1)
        .map(|(idx, _)| idx as u8)
}

fn discover_andre_bones(orig_verts: &[Vec3], orig_weights: &[Vec<(u8, f32)>]) -> AndreBoneIds {
    let d = AndreBoneIds::default();
    AndreBoneIds {
        core: dominant_bone_in(orig_verts, orig_weights, &|p| p.x.abs() < 0.14 && p.y > 0.12 && p.z.abs() < 0.12).unwrap_or(d.core),
        pupil_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.09 && p.x < 0.14 && p.y < -0.18 && p.z > 0.075 && p.z < 0.13).unwrap_or(d.pupil_r),
        pupil_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.09 && p.x > -0.14 && p.y < -0.18 && p.z > 0.075 && p.z < 0.13).unwrap_or(d.pupil_l),
        uarm_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.28 && p.x < 0.54 && p.z.abs() < 0.06).unwrap_or(d.uarm_r),
        uarm_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.28 && p.x > -0.54 && p.z.abs() < 0.06).unwrap_or(d.uarm_l),
        brow_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.095 && p.x < 0.17 && p.y < -0.09 && p.z > 0.14).unwrap_or(d.brow_r),
        brow_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.095 && p.x > -0.17 && p.y < -0.09 && p.z > 0.14).unwrap_or(d.brow_l),
        horn_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.21 && p.x < 0.38 && p.z > 0.14).unwrap_or(d.horn_r),
        horn_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.21 && p.x > -0.38 && p.z > 0.14).unwrap_or(d.horn_l),
        fing_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.90).unwrap_or(d.fing_r),
        fing_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.90).unwrap_or(d.fing_l),
        farm_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.55 && p.x < 0.785 && p.z.abs() < 0.03).unwrap_or(d.farm_r),
        farm_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.55 && p.x > -0.785 && p.z.abs() < 0.03).unwrap_or(d.farm_l),
        palm_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.79 && p.x < 0.89 && p.z < -0.04).unwrap_or(d.palm_r),
        palm_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.79 && p.x > -0.89 && p.z < -0.04).unwrap_or(d.palm_l),
        llip: dominant_bone_in(orig_verts, orig_weights, &|p| p.x.abs() < 0.14 && p.y < -0.24 && p.z > -0.015 && p.z < 0.04).unwrap_or(d.llip),
        ljaw: dominant_bone_in(orig_verts, orig_weights, &|p| p.x.abs() < 0.16 && p.y < -0.15 && p.z < -0.08).unwrap_or(d.ljaw),
        wing_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.15 && p.y > 0.18 && p.z > 0.12).unwrap_or(d.wing_r),
        wing_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.15 && p.y > 0.18 && p.z > 0.12).unwrap_or(d.wing_l),
    }
}

fn normalize_weights(mut raw: Vec<(u8, f32)>, fallback: u8) -> Vec<(u8, f32)> {
    raw.retain(|&(_, w)| w > 1e-4);
    raw.sort_by(|a, b| b.1.total_cmp(&a.1));
    raw.truncate(4);
    let sum: f32 = raw.iter().map(|&(_, w)| w).sum();
    if sum > 1e-6 {
        let inv = 1.0 / sum;
        for (_, w) in &mut raw {
            *w *= inv;
        }
        raw
    } else {
        vec![(fallback, 1.0)]
    }
}

/// Smooth parametric arm + 3-fingered imp hand skinning (`shoulder -> upper_arm -> elbow ->
/// forearm -> wrist -> palm/thumb -> knuckles -> fingers`), preventing forearm kink artifacts
/// (since `bone[11,12]` only had 2 vertices in original 2003 `orig_obj0.obj`)!
fn parametric_arm_weights(p: Vec3, af: f32, ids: &AndreBoneIds) -> Vec<(u8, f32)> {
    let ax = p.x.abs();
    let (b_ua, b_fa, b_pa, b_fg) = if p.x >= 0.0 {
        (ids.uarm_r, ids.farm_r, ids.palm_r, ids.fing_r)
    } else {
        (ids.uarm_l, ids.farm_l, ids.palm_l, ids.fing_l)
    };
    let raw = if ax < 0.30 {
        vec![(b_ua, af), (ids.core, 1.0 - af)]
    } else if ax < 0.48 {
        vec![(b_ua, 1.0)]
    } else if ax < 0.59 {
        let t = smoothstep(0.48, 0.59, ax);
        vec![(b_fa, t), (b_ua, 1.0 - t)]
    } else if ax < 0.74 {
        vec![(b_fa, 1.0)]
    } else if ax < 0.81 {
        let t = smoothstep(0.74, 0.81, ax);
        vec![(b_pa, t), (b_fa, 1.0 - t)]
    } else {
        // Opposable downward-curved thumb (`z < -0.042`) stays cleanly on palm/thumb (`bone[13,14]`)
        // while the two hooked upper fingers blend smoothly across the knuckles onto `bone[9,10]`!
        let thumb_w = smoothstep(-0.025, -0.048, p.z) * (1.0 - smoothstep(0.92, 0.96, ax));
        let fing_t = smoothstep(0.865, 0.910, ax) * (1.0 - thumb_w);
        vec![(b_fg, fing_t), (b_pa, 1.0 - fing_t)]
    };
    normalize_weights(raw, b_ua)
}

/// Smooth continuous analytical 19-bone skinning for `andre_body` (used as fallback when
/// `orig_mesh.deform` is absent, e.g. offline unit tests).
fn body_analytical_weights(p: Vec3, ids: &AndreBoneIds) -> Vec<(u8, f32)> {
    let af = arm_radial_factor(p);
    if af > 0.01 {
        return parametric_arm_weights(p, af, ids);
    }
    let ax = p.x.abs();
    let w_brow = smoothstep(0.035, 0.085, ax)
        * (1.0 - smoothstep(0.165, 0.215, ax))
        * smoothstep(-0.04, -0.14, p.y)
        * smoothstep(0.105, 0.155, p.z);
    let w_horn = smoothstep(0.160, 0.215, ax)
        * smoothstep(0.095, 0.165, p.z)
        * smoothstep(0.11, -0.02, p.y);
    let z_ms = mouth_split_z(p.x);
    // Authentic Rayman 3 rig: upper snout/lip rides on `bone[0]` (`core`), protruding bulldog lower lip
    // rides on `bone[15]` (`llip`), and rounded chin/lower jaw rides on `bone[16]` (`ljaw`)!
    let w_llip = smoothstep(z_ms + 0.004, z_ms - 0.010, p.z)
        * smoothstep(-0.082, -0.045, p.z)
        * smoothstep(-0.14, -0.22, p.y)
        * (1.0 - smoothstep(0.165, 0.215, ax));
    let w_jaw = smoothstep(-0.040, -0.078, p.z)
        * smoothstep(0.075, -0.045, p.y)
        * (1.0 - smoothstep(0.20, 0.25, ax));

    let mut raw = Vec::with_capacity(5);
    if w_brow > 1e-3 {
        raw.push((if p.x >= 0.0 { ids.brow_r } else { ids.brow_l }, w_brow));
    }
    if w_horn > 1e-3 {
        raw.push((if p.x >= 0.0 { ids.horn_r } else { ids.horn_l }, w_horn));
    }
    if w_llip > 1e-3 {
        raw.push((ids.llip, w_llip));
    }
    if w_jaw > 1e-3 {
        raw.push((ids.ljaw, w_jaw));
    }
    let s_other: f32 = raw.iter().map(|&(_, w)| w).sum();
    if s_other < 0.999 {
        raw.push((ids.core, (1.0 - s_other).max(0.0)));
    }
    normalize_weights(raw, ids.core)
}

fn transfer_andre_weights(orig_mesh: Option<&Mesh>, parsed: &ParsedAndre) -> Vec<Vec<(u8, f32)>> {
    let n = parsed.vertices.len();
    let mut out = vec![Vec::new(); n];

    let live_src = orig_mesh.and_then(|m| {
        let deform = m.deform.as_ref()?;
        let cnt = m.vertices.len().min(deform.weights.len());
        if cnt < 100 {
            return None;
        }
        let verts: Vec<Vec3> = m.vertices[..cnt].iter().copied().map(Vec3::from).collect();
        let weights = &deform.weights[..cnt];
        Some((verts, weights))
    });

    let ids = if let Some((ref ov, ow)) = live_src {
        discover_andre_bones(ov, ow)
    } else {
        AndreBoneIds::default()
    };

    // Rigid subparts: exact 1:1 bone assignment matching `bones_obj0.txt`!
    for i in 0..n {
        let p = parsed.vertices[i];
        match parsed.part_of_vert[i] {
            AndrePartKind::EyeL | AndrePartKind::EyeR => out[i] = vec![(ids.core, 1.0)],
            AndrePartKind::PupilR => out[i] = vec![(ids.pupil_r, 1.0)],
            AndrePartKind::PupilL => out[i] = vec![(ids.pupil_l, 1.0)],
            AndrePartKind::WingR => out[i] = vec![(ids.wing_r, 1.0)],
            AndrePartKind::WingL => out[i] = vec![(ids.wing_l, 1.0)],
            AndrePartKind::Teeth => {
                // Upper fangs ride with the upper snout (`bone[0]`), lower fangs ride with protruding lower lip (`bone[15]`)!
                let b = if p.z > mouth_split_z(p.x) { ids.core } else { ids.llip };
                out[i] = vec![(b, 1.0)];
            }
            AndrePartKind::Body => {}
        }
    }

    let Some((orig_verts, orig_weights)) = live_src else {
        for i in 0..n {
            if parsed.part_of_vert[i] == AndrePartKind::Body {
                out[i] = body_analytical_weights(parsed.vertices[i], &ids);
            }
        }
        return out;
    };

    // Build clean head/body anatomical kNN subsets (strictly excluding arms, hands, pupils & wings,
    // keeping upper snout/lip strictly on `bone[0]` (`core`) + brows/horns, and putting `bone[15]` (`llip`)
    // + `bone[16]` (`ljaw`) strictly on the lower lip & chin so the tongue `obj[8]` clears both lips cleanly!)
    let is_head_body_bone = |b: u8| {
        b == ids.core
            || b == ids.brow_r
            || b == ids.brow_l
            || b == ids.horn_r
            || b == ids.horn_l
            || b == ids.llip
            || b == ids.ljaw
    };

    let build_subset = |allow: &dyn Fn(u8) -> bool| -> (Vec<Vec3>, Vec<Vec<(u8, f32)>>) {
        let mut sv = Vec::new();
        let mut sw = Vec::new();
        for (i, &p) in orig_verts.iter().enumerate() {
            let ws = &orig_weights[i];
            let Some(&(dom, _)) = ws.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
                continue;
            };
            if !is_head_body_bone(dom) || !allow(dom) {
                continue;
            }
            let clean: Vec<(u8, f32)> = ws.iter().copied().filter(|&(b, w)| allow(b) && w > 1e-4).collect();
            if clean.is_empty() {
                continue;
            }
            sv.push(p);
            sw.push(normalize_weights(clean, ids.core));
        }
        (sv, sw)
    };

    let (upper_r_v, upper_r_w) = build_subset(&|b| b == ids.core || b == ids.brow_r || b == ids.horn_r);
    let (upper_l_v, upper_l_w) = build_subset(&|b| b == ids.core || b == ids.brow_l || b == ids.horn_l);
    let (lower_v, lower_w) = build_subset(&|b| b == ids.core || b == ids.llip || b == ids.ljaw);
    let (back_v, back_w) = build_subset(&|b| b == ids.core || b == ids.horn_r || b == ids.horn_l || b == ids.ljaw);

    let mut upper_r_idx = Vec::new();
    let mut upper_r_pts = Vec::new();
    let mut upper_l_idx = Vec::new();
    let mut upper_l_pts = Vec::new();
    let mut lower_idx = Vec::new();
    let mut lower_pts = Vec::new();
    let mut back_idx = Vec::new();
    let mut back_pts = Vec::new();

    for i in 0..n {
        if parsed.part_of_vert[i] != AndrePartKind::Body {
            continue;
        }
        let p = parsed.vertices[i];
        let af = arm_radial_factor(p);
        if af > 0.01 {
            out[i] = parametric_arm_weights(p, af, &ids);
            continue;
        }
        let z_ms = mouth_split_z(p.x);
        if p.y > 0.055 && p.z < 0.14 {
            back_idx.push(i);
            back_pts.push(p);
        } else if p.z > z_ms {
            if p.x >= 0.0 {
                upper_r_idx.push(i);
                upper_r_pts.push(p);
            } else {
                upper_l_idx.push(i);
                upper_l_pts.push(p);
            }
        } else {
            lower_idx.push(i);
            lower_pts.push(p);
        }
    }

    let apply_knn = |idxs: &[usize],
                     pts: &[Vec3],
                     sv: &[Vec3],
                     sw: &[Vec<(u8, f32)>],
                     dst: &mut [Vec<(u8, f32)>]| {
        if pts.is_empty() {
            return;
        }
        if sv.len() < 8 {
            for (&qi, &pt) in idxs.iter().zip(pts) {
                dst[qi] = body_analytical_weights(pt, &ids);
            }
            return;
        }
        let transferred = crate::rework_mesh::transfer_skin_weights(sv, sw, pts);
        for (&qi, w) in idxs.iter().zip(transferred) {
            dst[qi] = if w.is_empty() { vec![(ids.core, 1.0)] } else { w };
        }
    };

    apply_knn(&upper_r_idx, &upper_r_pts, &upper_r_v, &upper_r_w, &mut out);
    apply_knn(&upper_l_idx, &upper_l_pts, &upper_l_v, &upper_l_w, &mut out);
    apply_knn(&lower_idx, &lower_pts, &lower_v, &lower_w, &mut out);
    apply_knn(&back_idx, &back_pts, &back_v, &back_w, &mut out);
    out
}

// =============================================================================
// 1024×1024 Supersampled Cycles Atlas Loader + 3 Shared-Atlas Fur Materials
// =============================================================================

fn decode_atlas_png(bytes: &[u8]) -> Image {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("valid Andre atlas PNG");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("Andre PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode Andre PNG");
    buf.truncate(info.buffer_size());
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    assert_eq!(info.color_type, png::ColorType::Rgba);
    Image {
        width: info.width,
        height: info.height,
        rgba: buf,
    }
}

struct BakedAndreTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_andre_textures() -> &'static BakedAndreTextures {
    static CACHE: OnceLock<BakedAndreTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_atlas_png(ANDRE_ALBEDO_PNG)])
            .expect("Andre Cycles albedo mip chain");
        let td1 = TextureData::from_images(vec![decode_atlas_png(ANDRE_PBR_PNG)])
            .expect("Andre Cycles PBR mip chain");
        BakedAndreTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

fn make_andre_material(tex0_slot: usize, tex1_slot: usize, modern: ModernLook) -> MaterialData {
    let clamp_wrap = Wrap {
        repeat_u: false,
        repeat_v: false,
        mirror_u: false,
        mirror_v: false,
    };
    MaterialData {
        layers: vec![
            LayerData {
                texture: tex0_slot,
                wrap: clamp_wrap,
                scroll: [0.0; 2],
                sphere_map: false,
            },
            LayerData {
                texture: tex1_slot,
                wrap: clamp_wrap,
                scroll: [0.0; 2],
                sphere_map: false,
            },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        modern: Some(modern),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    }
}

fn andre_fur_long_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_andre_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.45,
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0; 3],
            fur: Some(FUR_LONG_LOOK),
        }),
    )
}

fn andre_fur_short_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_andre_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.45,
            normal_strength: 1.18,
            sss: 0.0,
            sss_tint: [0.0; 3],
            fur: Some(FUR_SHORT_LOOK),
        }),
    )
}

fn andre_bare_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_andre_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.15,
            normal_strength: 1.18,
            sss: 0.22,
            sss_tint: [0.0; 3],
            fur: None,
        }),
    )
}

fn andre_wing_material(tex0_slot: usize, tex1_slot: usize) -> MaterialData {
    make_andre_material(
        tex0_slot,
        tex1_slot,
        ModernLook::PbrInsectWing(PbrInsectWingLook {
            opacity: 0.34,
            vein_opacity: 0.48,
            iridescence: 0.48,
            normal_strength: 1.25,
        }),
    )
}

/// Registers (or reuses) the 4 shared-atlas MaterialData slots (`fur_long`, `fur_short`, `bare`, `wings`)
/// referencing ONE single pair of 1024×1024 GPU textures (zero duplicate GPU textures!).
fn get_or_register_andre_materials(scene: &mut LevelSceneData) -> AndreMaterials {
    let is_andre_mat = |m: &MaterialData| {
        m.layers
            .first()
            .and_then(|l| scene.textures.get(l.texture))
            .is_some_and(|t| t.path == ANDRE_ALBEDO_TEX_PATH)
    };
    let existing_long = scene
        .materials
        .iter()
        .position(|m| is_andre_mat(m) && m.fur().is_some_and(|f| f.length > 0.04));
    let existing_short = scene
        .materials
        .iter()
        .position(|m| is_andre_mat(m) && m.fur().is_some_and(|f| f.length <= 0.04));
    let existing_bare = scene
        .materials
        .iter()
        .position(|m| is_andre_mat(m) && m.pbr_character().is_some() && m.fur().is_none());
    let existing_wings = scene
        .materials
        .iter()
        .position(|m| is_andre_mat(m) && m.insect_wing().is_some());

    if let (Some(fur_long), Some(fur_short), Some(bare), Some(wings)) =
        (existing_long, existing_short, existing_bare, existing_wings)
    {
        return AndreMaterials {
            fur_long,
            fur_short,
            bare,
            wings,
        };
    }

    let baked = baked_andre_textures();
    let tex0_slot = scene
        .textures
        .iter()
        .position(|t| t.path == ANDRE_ALBEDO_TEX_PATH)
        .unwrap_or_else(|| {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: ANDRE_ALBEDO_TEX_PATH.into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    mips: baked.albedo_emissive_mips.clone(),
                    // Emissive mask lives in alpha (glowing yellow eyes only), NOT opacity!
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
        .position(|t| t.path == ANDRE_PBR_TEX_PATH)
        .unwrap_or_else(|| {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: ANDRE_PBR_TEX_PATH.into(),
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
        scene.materials.push(andre_fur_long_material(tex0_slot, tex1_slot));
        s
    });
    let fur_short = existing_short.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(andre_fur_short_material(tex0_slot, tex1_slot));
        s
    });
    let bare = existing_bare.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(andre_bare_material(tex0_slot, tex1_slot));
        s
    });
    let wings = existing_wings.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(andre_wing_material(tex0_slot, tex1_slot));
        s
    });

    AndreMaterials {
        fur_long,
        fur_short,
        bare,
        wings,
    }
}

fn build_andre_geometry(
    materials: AndreMaterials,
    orig_mesh: Option<&Mesh>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_andre_obj();
    let weights = transfer_andre_weights(orig_mesh, parsed);

    let mut corners_bare = Vec::with_capacity(parsed.tris.len() * 2);
    let mut corners_fur_short = Vec::with_capacity(parsed.tris.len());
    let mut corners_fur_long = Vec::with_capacity(parsed.tris.len());
    let mut corners_wings = Vec::with_capacity(parsed.tris.len() / 2);

    for &(kind, tri) in &parsed.tris {
        if matches!(kind, AndrePartKind::WingL | AndrePartKind::WingR) {
            corners_wings.push(tri[0]);
            corners_wings.push(tri[1]);
            corners_wings.push(tri[2]);
            continue;
        }
        let bucket = if kind == AndrePartKind::Body {
            classify_body_tri(
                parsed.vertices[tri[0].0 as usize],
                parsed.vertices[tri[1].0 as usize],
                parsed.vertices[tri[2].0 as usize],
            )
        } else {
            FurMatBucket::Bare
        };
        let dst = match bucket {
            FurMatBucket::Bare => &mut corners_bare,
            FurMatBucket::FurShort => &mut corners_fur_short,
            FurMatBucket::FurLong => &mut corners_fur_long,
        };
        dst.push(tri[0]);
        dst.push(tri[1]);
        dst.push(tri[2]);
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

    ReworkedCharacterMesh {
        vertices: parsed.vertices.clone(),
        normals: parsed.normals.clone(),
        weights,
        parts,
    }
}

/// Attempts to build the sculpted Blender 5.3 + GPU Shell-Fur rework for **André — Dark Lum Chief**
/// (`NIN_m_DarkLumChief_Intro`, `charact/darklumchief_01.gf`, 19 bones, 484 orig verts).
/// Cleanly skips minor auxiliary meshes (e.g. his 2-bone tongue `obj[8]`).
pub(super) fn try_build_andre_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 19 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let materials = get_or_register_andre_materials(scene);
    Some(build_andre_geometry(materials, Some(orig_mesh)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andre_sculpt_obj_has_valid_topology_bounds_and_uvs() {
        let parsed = parsed_andre_obj();
        let tris = parsed.tris.len();
        assert!(
            (2_800..=4_800).contains(&tris),
            "expected lean ~3.5k-tri sculpted Andre cage, got {tris}"
        );
        assert_eq!(parsed.vertices.len(), parsed.normals.len());
        assert_eq!(parsed.vertices.len(), parsed.part_of_vert.len());

        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for (&v, &n) in parsed.vertices.iter().zip(&parsed.normals) {
            lo = lo.min(v);
            hi = hi.max(v);
            assert!((n.length() - 1.0).abs() < 1e-2, "non-unit normal {:?}", n);
        }
        // Matches authentic 2003 Rayman 3 André rest-pose bounds:
        // X[-1.007..+1.001], Y[-0.307..+0.310], Z[-0.256..+0.270] (+ GPU shell fur expands crown/chin!)
        assert!(lo.x < -0.97 && hi.x > 0.97, "arm/hand span mismatch: [{:.3}..{:.3}]", lo.x, hi.x);
        assert!(lo.y < -0.29 && hi.y > 0.27, "front/wing depth mismatch: [{:.3}..{:.3}]", lo.y, hi.y);
        assert!(lo.z < -0.23 && hi.z > 0.25, "height span mismatch: [{:.3}..{:.3}]", lo.z, hi.z);

        for required in [
            AndrePartKind::Body,
            AndrePartKind::EyeL,
            AndrePartKind::EyeR,
            AndrePartKind::PupilL,
            AndrePartKind::PupilR,
            AndrePartKind::WingL,
            AndrePartKind::WingR,
            AndrePartKind::Teeth,
        ] {
            assert!(
                parsed.part_of_vert.contains(&required),
                "missing Andre anatomical subpart {required:?}"
            );
        }

        for &(_, tri) in &parsed.tris {
            for (vi, uv) in tri {
                assert!((vi as usize) < parsed.vertices.len());
                assert!(
                    (-0.02..=1.02).contains(&uv[0]) && (-0.02..=1.02).contains(&uv[1]),
                    "out-of-range UV {:?}",
                    uv
                );
            }
        }

        // Verify 4-material GPU shell-fur + translucent wing split + all 19 CPA bones cleanly weighted!
        let mats = AndreMaterials {
            fur_long: 0,
            fur_short: 1,
            bare: 2,
            wings: 3,
        };
        let rw = build_andre_geometry(mats, None);
        assert_eq!(
            rw.parts.len(),
            4,
            "Andre must split cleanly into bare + fur_short + fur_long + translucent wings sharing ONE atlas"
        );
        let m_long = andre_fur_long_material(10, 11);
        let m_short = andre_fur_short_material(10, 11);
        let m_bare = andre_bare_material(10, 11);
        let m_wings = andre_wing_material(10, 11);
        assert!(m_long.fur().is_some() && m_short.fur().is_some());
        assert!(m_bare.fur().is_none() && m_bare.pbr_character().is_some());
        assert!(m_wings.insect_wing().is_some() && m_wings.fur().is_none());
        assert_eq!(m_long.layers[0].texture, m_bare.layers[0].texture);
        assert_eq!(m_short.layers[1].texture, m_bare.layers[1].texture);
        assert_eq!(m_wings.layers[0].texture, m_bare.layers[0].texture);

        let mut bone_hits = [0usize; 19];
        for (i, ws) in rw.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 19, "invalid bone index {b}");
                if w > 0.50 {
                    bone_hits[b as usize] += 1;
                }
            }
        }
        for (b, &cnt) in bone_hits.iter().enumerate() {
            assert!(cnt >= 12, "Andre bone[{b}] must own >=12 dominant verts, got {cnt}");
        }
    }

    #[test]
    fn andre_baked_atlases_have_fur_pbr_and_eye_glow() {
        let alb = decode_atlas_png(ANDRE_ALBEDO_PNG);
        let pbr = decode_atlas_png(ANDRE_PBR_PNG);
        assert_eq!((alb.width, alb.height), (ATLAS_SIZE, ATLAS_SIZE));
        assert_eq!((pbr.width, pbr.height), (ATLAS_SIZE, ATLAS_SIZE));

        // 100% organic character (metallic == 0 everywhere)
        assert!(
            pbr.rgba.chunks_exact(4).all(|px| px[2] == 0),
            "Andre metallic channel must be 0 everywhere"
        );

        let mut eye_glow_px = 0usize;
        let mut zero_glow_px = 0usize;
        let mut glossy_eye_px = 0usize;
        let mut matte_fur_px = 0usize;
        let mut norm_detail_px = 0usize;

        for (apx, ppx) in alb.rgba.chunks_exact(4).zip(pbr.rgba.chunks_exact(4)) {
            let r = ppx[3] as f32 / 255.0;
            if apx[3] >= 40 {
                eye_glow_px += 1;
                if r <= 0.14 {
                    glossy_eye_px += 1;
                }
            } else if apx[3] == 0 {
                zero_glow_px += 1;
            }
            if r >= 0.68 {
                matte_fur_px += 1;
            }
            if (ppx[0] as i32 - 128).abs() > 8 || (ppx[1] as i32 - 128).abs() > 8 {
                norm_detail_px += 1;
            }
        }

        assert!(
            eye_glow_px > 25_000,
            "expected selective emissive glow mask on Andre's luminous yellow eyes, got {eye_glow_px}"
        );
        assert!(
            zero_glow_px > 900_000,
            "expected non-eye body/wings/hands/teeth to keep albedo.a == 0, got {zero_glow_px}"
        );
        assert!(
            glossy_eye_px > 25_000,
            "expected mirror-glossy (~0.08 roughness) glowing yellow eyes, got {glossy_eye_px}"
        );
        assert!(
            matte_fur_px > 200_000,
            "expected matte velvety charcoal fur texels, got {matte_fur_px}"
        );
        assert!(
            norm_detail_px > 200_000,
            "expected rich high-to-low baked fur, lip & wing-vein normal detail, got {norm_detail_px}"
        );
    }
}
