//! High-fidelity sculpted **Hoodmongers** across ALL FOUR classic Rayman 3 variants,
//! authored with our **Blender 5.3 High-Poly Organic Cloth Sculpt → Curvature-Protected Retopo
//! → 2048→1024 Supersampled Cycles High-to-Low PBR Bake** workflow (1 opaque draw call each!):
//!
//! 1. **Standard Hoodmonger** (`YAM_M_CagouSnipeBase`, `charact/cagsniper.gf`, 13 bones) &
//! 2. **Elite Hoodmonger Officer** (`charact/cagsniper_elite.gf`, 13 bones):
//!    - Share ONE sculpted mesh (`assets/hoodmonger.obj`, ~7.1k tris) and ONE shared 1024×1024
//!      DirectX `-Y` normal + metallic + roughness PBR atlas (`assets/hoodmonger_pbr.png`),
//!      paired with two colorway albedos (`assets/hoodmonger_albedo.png` &
//!      `assets/hoodmonger_elite_albedo.png`) preserving runtime `SkinIndex` swaps!
//!    - Unified organic burlap body cloth (sagging A-line cloak sweeping cleanly to `z = -1.312`
//!      with NO invented feet, crisp draped V-collar, bent trumpet bell sleeves with hollow dark
//!      cuffs, pinched snarling stitched mouth, deeply sculpted orbital eye cavities), thick solid
//!      3D wavy floppy wide-brimmed wizard hat (`bone[11]`), glossy glowing deeply inset eyes
//!      (`bone[12]`, emissive glow ONLY in `albedo.a`), and stitched quilted burlap pillow mittens.
//! 3. **Hoodmonger Soldier** (`YAM_M_CagouSnipeBase` in `Wood_50`, `charact/cagsniper2.gf`, 13 bones):
//!    - Dedicated sculpted mesh (`assets/hoodmonger_soldier.obj`, ~6.9k tris) + PBR/albedo atlases
//!      (`assets/hoodmonger_soldier_{albedo,pbr}.png`) matching `Wood_50`'s distinct silhouette:
//!      jaunty slanted 3D orange military beret with yellow emblem medallion & twin solid 3D
//!      fluttering tan cloth ribbon tails (`bone[12]`), sculpted 3D asymmetric leather bullseye
//!      target chest shield bib & cross-back harness straps with metallic brass clasps, horizontal
//!      powder-blue/white stripes, burnt-orange sawtooth hem, orange cuffs & orange mittens.
//! 4. **Leptys L15 Turret Sniper** (`NIN_m_SniperLept_15` in `lept_15`, `charact/cagsniperl15.gf`,
//!    13 bones, Bay #34):
//!    - Dedicated sculpted mesh (`assets/hoodmonger_l15.obj`, ~7.6k tris) + PBR/albedo atlases
//!      (`assets/hoodmonger_l15_{albedo,pbr}.png`) matching exact `orig_obj0.obj` rest bounds
//!      (`X[-2.990..+2.278]`, `Y[-1.327..+1.171]`, `Z[-1.352..+3.317]`): low-pulled wide floppy
//!      hat + head + glowing inset eyes strictly bound to `bone[11]`, and the iconic tall side
//!      **turret blunderbuss & riveted steel pressure canister** (`bone[12]`, with stitched
//!      olive/tan cloth-wrapped buttstock, slatted hardwood receiver, tarnished brass pressure
//!      gauge dial with subtle dial glow, riveted steel canister + copper feed pipe, iron-banded
//!      barrel & flared hammered steel + plum-copper trumpet muzzle)!

use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

const HOODMONGER_STD_OBJ: &str = include_str!("../../assets/hoodmonger.obj");
const HOODMONGER_SOLDIER_OBJ: &str = include_str!("../../assets/hoodmonger_soldier.obj");
const HOODMONGER_L15_OBJ: &str = include_str!("../../assets/hoodmonger_l15.obj");

const HOODMONGER_STD_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_albedo.png");
const HOODMONGER_ELITE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_elite_albedo.png");
const HOODMONGER_STD_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_pbr.png");

const HOODMONGER_SOLDIER_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_soldier_albedo.png");
const HOODMONGER_SOLDIER_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_soldier_pbr.png");

const HOODMONGER_L15_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_l15_albedo.png");
const HOODMONGER_L15_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodmonger_l15_pbr.png");

const ATLAS_SIZE: u32 = 1024;
const STD_PBR_TEX_PATH: &str = "procedural/hoodmonger_pbr.gf";
const SOLDIER_PBR_TEX_PATH: &str = "procedural/hoodmonger_soldier_pbr.gf";
const L15_PBR_TEX_PATH: &str = "procedural/hoodmonger_l15_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoodmongerMeshKind {
    StdElite,
    Soldier,
    LeptysL15,
}

impl HoodmongerMeshKind {
    fn pbr_tex_path(self) -> &'static str {
        match self {
            Self::StdElite => STD_PBR_TEX_PATH,
            Self::Soldier => SOLDIER_PBR_TEX_PATH,
            Self::LeptysL15 => L15_PBR_TEX_PATH,
        }
    }

    fn sss_strength(self) -> f32 {
        match self {
            // Subtle organic cloth wrap-diffuse (slightly dialed back on L15's metallic turret gun)
            Self::LeptysL15 => 0.12,
            Self::StdElite | Self::Soldier => 0.15,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoodmongerVariant {
    Standard,
    Elite,
    Soldier,
    LeptysL15,
}

impl HoodmongerVariant {
    fn from_tex_path(tex_path: &str) -> Self {
        let lower = tex_path.to_ascii_lowercase();
        if lower.contains("cagsniperl15") {
            Self::LeptysL15
        } else if lower.contains("cagsniper_elite") {
            Self::Elite
        } else if lower.contains("cagsniper2") {
            Self::Soldier
        } else {
            Self::Standard
        }
    }

    fn mesh_kind(self) -> HoodmongerMeshKind {
        match self {
            Self::Standard | Self::Elite => HoodmongerMeshKind::StdElite,
            Self::Soldier => HoodmongerMeshKind::Soldier,
            Self::LeptysL15 => HoodmongerMeshKind::LeptysL15,
        }
    }

    fn albedo_tex_path(self) -> &'static str {
        match self {
            Self::Standard => "procedural/hoodmonger_albedo.gf",
            Self::Elite => "procedural/hoodmonger_elite_albedo.gf",
            Self::Soldier => "procedural/hoodmonger_soldier_albedo.gf",
            Self::LeptysL15 => "procedural/hoodmonger_l15_albedo.gf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoodmongerPartKind {
    Body,
    Hat,
    Beret,
    HandL,
    HandR,
    EyeL,
    EyeR,
    TurretGun,
}

impl HoodmongerPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "hoodmonger_body" => Some(Self::Body),
            "hoodmonger_hat" => Some(Self::Hat),
            "hoodmonger_beret" => Some(Self::Beret),
            "hoodmonger_hand_l" => Some(Self::HandL),
            "hoodmonger_hand_r" => Some(Self::HandR),
            "hoodmonger_eye_l" => Some(Self::EyeL),
            "hoodmonger_eye_r" => Some(Self::EyeR),
            "hoodmonger_turret_gun" => Some(Self::TurretGun),
            _ => None,
        }
    }
}

struct ParsedHoodmonger {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    part_of_vert: Vec<HoodmongerPartKind>,
    corners: Vec<(u32, [f32; 2])>,
}

fn parsed_mesh(kind: HoodmongerMeshKind) -> &'static ParsedHoodmonger {
    match kind {
        HoodmongerMeshKind::StdElite => {
            static CACHE: OnceLock<ParsedHoodmonger> = OnceLock::new();
            CACHE.get_or_init(|| parse_hoodmonger_obj(HOODMONGER_STD_OBJ))
        }
        HoodmongerMeshKind::Soldier => {
            static CACHE: OnceLock<ParsedHoodmonger> = OnceLock::new();
            CACHE.get_or_init(|| parse_hoodmonger_obj(HOODMONGER_SOLDIER_OBJ))
        }
        HoodmongerMeshKind::LeptysL15 => {
            static CACHE: OnceLock<ParsedHoodmonger> = OnceLock::new();
            CACHE.get_or_init(|| parse_hoodmonger_obj(HOODMONGER_L15_OBJ))
        }
    }
}

fn parse_hoodmonger_obj(src: &str) -> ParsedHoodmonger {
    let mut vertices = Vec::with_capacity(4200);
    let mut normals = Vec::with_capacity(4200);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(24_000);
    let mut part_of_vert = Vec::with_capacity(4200);
    let mut corners = Vec::with_capacity(24_000);
    let mut current: Option<HoodmongerPartKind> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            current = HoodmongerPartKind::from_obj_name(rest.trim());
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                vertices.push(Vec3::new(x, y, z));
                part_of_vert.push(current.unwrap_or(HoodmongerPartKind::Body));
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
            if current.is_none() {
                continue;
            }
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
                corners.push(face[0]);
                corners.push(face[k]);
                corners.push(face[k + 1]);
            }
        }
    }

    if normals.len() < vertices.len() {
        normals.resize(vertices.len(), Vec3::Z);
    }
    ParsedHoodmonger {
        vertices,
        normals,
        part_of_vert,
        corners,
    }
}

// =============================================================================
// Anatomical-Bucket 13-Bone CPA Skin-Weight Transfer (Zero Cross-Bone Spikes!)
//   Standard / Elite (`orig_obj16.obj`, 282v):
//     bone[0]     torso / upper cloak & collar
//     bone[1,2]   right (+X) & left (-X) upper arms
//     bone[3,4]   sagging lower skirt right (+X) & left/mid (-X)
//     bone[5,6]   right & left hand upper finger blades (`z = +1.58..+1.86`)
//     bone[7,8]   right & left bent elbows & flared bell cuffs
//     bone[9,10]  right & left hand lower palms & thumbs (`z = +1.08..+1.49`)
//     bone[11]    wide sculpted 3D floppy hat
//     bone[12]    stitched hood & deeply inset glowing eyes
//   Soldier (`Wood_50` `orig_obj16.obj`, 308v):
//     bones 0..10 identical to Standard/Elite
//     bone[11]    unused (0 verts)
//     bone[12]    stitched hood, glowing eyes, slanted orange beret & twin ribbons!
//   Leptys L15 (`lept_15` `orig_obj0.obj`, 133v):
//     bones 0..10 identical torso/arms/skirt/hands
//     bone[11]    ENTIRE head + glowing eyes + low-pulled wide floppy hat!
//     bone[12]    EXCLUSIVELY the tall side blunderbuss + riveted pressure canister + gauge!
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn normalize_weights(mut ws: Vec<(u8, f32)>, fallback_bone: u8) -> Vec<(u8, f32)> {
    ws.retain(|&(_, w)| w > 1e-4);
    if ws.is_empty() {
        return vec![(fallback_bone, 1.0)];
    }
    let inv = 1.0 / ws.iter().map(|&(_, w)| w).sum::<f32>();
    for (_, w) in &mut ws {
        *w *= inv;
    }
    ws
}

struct WeightBucket {
    verts: Vec<Vec3>,
    weights: Vec<Vec<(u8, f32)>>,
}

impl WeightBucket {
    fn from_filtered(
        orig_verts: &[Vec3],
        orig_weights: &[Vec<(u8, f32)>],
        pos_pred: impl Fn(Vec3) -> bool,
        bone_allow: impl Fn(u8) -> bool,
        fallback_bone: u8,
    ) -> Self {
        let n = orig_verts.len().min(orig_weights.len());
        let mut verts = Vec::new();
        let mut weights = Vec::new();
        for i in 0..n {
            if !pos_pred(orig_verts[i]) {
                continue;
            }
            let clean: Vec<(u8, f32)> = orig_weights[i]
                .iter()
                .copied()
                .filter(|&(b, w)| bone_allow(b) && w > 1e-4)
                .collect();
            if clean.is_empty() {
                continue;
            }
            verts.push(orig_verts[i]);
            weights.push(normalize_weights(clean, fallback_bone));
        }
        Self { verts, weights }
    }

    fn apply(
        &self,
        idxs: &[usize],
        pts: &[Vec3],
        fallback: impl Fn(Vec3) -> Vec<(u8, f32)>,
        dst: &mut [Vec<(u8, f32)>],
    ) {
        if pts.is_empty() {
            return;
        }
        if self.verts.len() < 2 {
            for (&qi, &p) in idxs.iter().zip(pts) {
                dst[qi] = fallback(p);
            }
            return;
        }
        let transferred = crate::rework_mesh::transfer_skin_weights(&self.verts, &self.weights, pts);
        for ((&qi, &p), w) in idxs.iter().zip(pts).zip(transferred) {
            dst[qi] = if w.is_empty() { fallback(p) } else { w };
        }
    }
}

fn analytical_body_weight(kind: HoodmongerMeshKind, p: Vec3) -> Vec<(u8, f32)> {
    let cx = if kind == HoodmongerMeshKind::LeptysL15 { -0.015 } else { -0.0188 };
    let head_bone = if kind == HoodmongerMeshKind::LeptysL15 { 11u8 } else { 12u8 };
    let dx = p.x - cx;

    // Sleeves (-X left: bones 2,8; +X right: bones 1,7)
    if dx < -0.66 && p.z >= 0.40 && p.z <= 1.08 {
        let t_sh = smoothstep(-0.66, -0.84, dx);
        let t_el = smoothstep(-1.10, -1.62, p.x).max(smoothstep(0.08, -0.25, p.y));
        return normalize_weights(
            vec![
                (0, 1.0 - t_sh),
                (2, t_sh * (1.0 - t_el)),
                (8, t_sh * t_el),
            ],
            2,
        );
    }
    if dx > 0.66 && p.z >= 0.40 && p.z <= 1.08 {
        let t_sh = smoothstep(0.66, 0.84, dx);
        let t_el = smoothstep(1.06, 1.58, p.x).max(smoothstep(0.08, -0.25, p.y));
        return normalize_weights(
            vec![
                (0, 1.0 - t_sh),
                (1, t_sh * (1.0 - t_el)),
                (7, t_sh * t_el),
            ],
            1,
        );
    }
    // Hood & smooth neck transition into torso (`bone[0]`)
    let neck_lo = if kind == HoodmongerMeshKind::LeptysL15 { 1.00 } else { 1.06 };
    let neck_hi = if kind == HoodmongerMeshKind::LeptysL15 { 1.15 } else { 1.20 };
    if p.z > neck_lo {
        let t_head = smoothstep(neck_lo, neck_hi, p.z);
        return normalize_weights(vec![(0, 1.0 - t_head), (head_bone, t_head)], head_bone);
    }
    // Lower sagging skirt (`bones 3,4`) vs upper torso (`bone 0`)
    if p.z < -0.22 {
        let t_low = smoothstep(-0.22, -0.58, p.z);
        let t_r = smoothstep(-0.10, 0.24, dx);
        return normalize_weights(
            vec![
                (0, 1.0 - t_low),
                (3, t_low * t_r),
                (4, t_low * (1.0 - t_r)),
            ],
            0,
        );
    }
    vec![(0, 1.0)]
}

fn analytical_part_weight(kind: HoodmongerMeshKind, part: HoodmongerPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match part {
        HoodmongerPartKind::TurretGun => vec![(12, 1.0)],
        HoodmongerPartKind::Hat => vec![(11, 1.0)],
        HoodmongerPartKind::Beret => vec![(12, 1.0)],
        HoodmongerPartKind::EyeL | HoodmongerPartKind::EyeR => {
            vec![(if kind == HoodmongerMeshKind::LeptysL15 { 11 } else { 12 }, 1.0)]
        }
        HoodmongerPartKind::HandL => {
            let t_tip = smoothstep(1.48, 1.62, p.z);
            normalize_weights(vec![(10, 1.0 - t_tip), (6, t_tip)], 10)
        }
        HoodmongerPartKind::HandR => {
            let t_tip = smoothstep(1.48, 1.62, p.z);
            normalize_weights(vec![(9, 1.0 - t_tip), (5, t_tip)], 9)
        }
        HoodmongerPartKind::Body => analytical_body_weight(kind, p),
    }
}

fn transfer_hoodmonger_weights(
    kind: HoodmongerMeshKind,
    parsed: &ParsedHoodmonger,
    orig_mesh: Option<&Mesh>,
) -> Vec<Vec<(u8, f32)>> {
    let n = parsed.vertices.len();
    let mut out: Vec<Vec<(u8, f32)>> = vec![Vec::new(); n];

    let live_src = orig_mesh.and_then(|m| {
        let d = m.deform.as_ref()?;
        if m.vertices.is_empty() || d.weights.is_empty() {
            return None;
        }
        let ov: Vec<Vec3> = m.vertices.iter().copied().map(Vec3::from_array).collect();
        Some((ov, d.weights.as_slice()))
    });

    let Some((orig_v, orig_w)) = live_src else {
        for i in 0..n {
            out[i] = analytical_part_weight(kind, parsed.part_of_vert[i], parsed.vertices[i]);
        }
        return out;
    };

    let head_bone = if kind == HoodmongerMeshKind::LeptysL15 { 11u8 } else { 12u8 };
    let cx = if kind == HoodmongerMeshKind::LeptysL15 { -0.015 } else { -0.0188 };

    // Strict anatomical buckets (filtered by BOTH position AND allowed bone IDs — zero cross-bone spikes!)
    let cloak_bucket = WeightBucket::from_filtered(
        &orig_v,
        orig_w,
        |v| (v.x - cx).abs() < 1.15 && v.z < 1.12,
        |b| b == 0 || b == 3 || b == 4,
        0,
    );
    let hood_bucket = WeightBucket::from_filtered(
        &orig_v,
        orig_w,
        |v| (v.x - cx).abs() < 0.55 && v.z >= 1.02 && v.z <= 1.62,
        |b| b == 0 || b == head_bone,
        head_bone,
    );
    let sleeve_l_bucket = WeightBucket::from_filtered(
        &orig_v,
        orig_w,
        |v| v.x > -2.38 && v.x < -0.58 && v.z >= 0.40 && v.z <= 1.08,
        |b| b == 0 || b == 2 || b == 8,
        2,
    );
    let sleeve_r_bucket = WeightBucket::from_filtered(
        &orig_v,
        orig_w,
        |v| v.x > 0.54 && v.z >= 0.40 && v.z <= 1.08,
        |b| b == 0 || b == 1 || b == 7,
        1,
    );
    let hand_l_bucket = WeightBucket::from_filtered(
        &orig_v,
        orig_w,
        |v| v.x > -2.15 && v.x < -1.22 && v.z > 1.02,
        |b| b == 6 || b == 10,
        10,
    );
    let hand_r_bucket = WeightBucket::from_filtered(
        &orig_v,
        orig_w,
        |v| v.x > 1.20 && v.z > 1.02,
        |b| b == 5 || b == 9,
        9,
    );

    let (mut cloak_i, mut cloak_p) = (Vec::new(), Vec::new());
    let (mut hood_i, mut hood_p) = (Vec::new(), Vec::new());
    let (mut sl_l_i, mut sl_l_p) = (Vec::new(), Vec::new());
    let (mut sl_r_i, mut sl_r_p) = (Vec::new(), Vec::new());
    let (mut hl_i, mut hl_p) = (Vec::new(), Vec::new());
    let (mut hr_i, mut hr_p) = (Vec::new(), Vec::new());

    let hood_cut_z = if kind == HoodmongerMeshKind::LeptysL15 { 1.06 } else { 1.12 };

    for i in 0..n {
        let p = parsed.vertices[i];
        match parsed.part_of_vert[i] {
            // Strictly rigid accessories & inset eyes — ZERO detachment or shear during animation!
            HoodmongerPartKind::TurretGun => out[i] = vec![(12, 1.0)],
            HoodmongerPartKind::Hat => out[i] = vec![(11, 1.0)],
            HoodmongerPartKind::Beret => out[i] = vec![(12, 1.0)],
            HoodmongerPartKind::EyeL | HoodmongerPartKind::EyeR => out[i] = vec![(head_bone, 1.0)],
            HoodmongerPartKind::HandL => {
                hl_i.push(i);
                hl_p.push(p);
            }
            HoodmongerPartKind::HandR => {
                hr_i.push(i);
                hr_p.push(p);
            }
            HoodmongerPartKind::Body => {
                let dx = p.x - cx;
                if dx < -0.68 && p.z >= 0.40 && p.z <= 1.08 {
                    sl_l_i.push(i);
                    sl_l_p.push(p);
                } else if dx > 0.68 && p.z >= 0.40 && p.z <= 1.08 {
                    sl_r_i.push(i);
                    sl_r_p.push(p);
                } else if p.z > hood_cut_z {
                    hood_i.push(i);
                    hood_p.push(p);
                } else {
                    cloak_i.push(i);
                    cloak_p.push(p);
                }
            }
        }
    }

    cloak_bucket.apply(&cloak_i, &cloak_p, |p| analytical_body_weight(kind, p), &mut out);
    hood_bucket.apply(&hood_i, &hood_p, |p| analytical_body_weight(kind, p), &mut out);
    sleeve_l_bucket.apply(&sl_l_i, &sl_l_p, |p| analytical_body_weight(kind, p), &mut out);
    sleeve_r_bucket.apply(&sl_r_i, &sl_r_p, |p| analytical_body_weight(kind, p), &mut out);
    hand_l_bucket.apply(&hl_i, &hl_p, |p| analytical_part_weight(kind, HoodmongerPartKind::HandL, p), &mut out);
    hand_r_bucket.apply(&hr_i, &hr_p, |p| analytical_part_weight(kind, HoodmongerPartKind::HandR, p), &mut out);

    out
}

// =============================================================================
// 1024×1024 Supersampled Cycles Atlas Loader (OnceLock) + Material Registration
// =============================================================================

struct BakedHoodmongerTextures {
    standard_albedo_mips: Vec<Vec<u8>>,
    elite_albedo_mips: Vec<Vec<u8>>,
    std_pbr_mips: Vec<Vec<u8>>,
    soldier_albedo_mips: Vec<Vec<u8>>,
    soldier_pbr_mips: Vec<Vec<u8>>,
    l15_albedo_mips: Vec<Vec<u8>>,
    l15_pbr_mips: Vec<Vec<u8>>,
}

impl BakedHoodmongerTextures {
    fn albedo_mips(&self, variant: HoodmongerVariant) -> &Vec<Vec<u8>> {
        match variant {
            HoodmongerVariant::Standard => &self.standard_albedo_mips,
            HoodmongerVariant::Elite => &self.elite_albedo_mips,
            HoodmongerVariant::Soldier => &self.soldier_albedo_mips,
            HoodmongerVariant::LeptysL15 => &self.l15_albedo_mips,
        }
    }

    fn pbr_mips(&self, kind: HoodmongerMeshKind) -> &Vec<Vec<u8>> {
        match kind {
            HoodmongerMeshKind::StdElite => &self.std_pbr_mips,
            HoodmongerMeshKind::Soldier => &self.soldier_pbr_mips,
            HoodmongerMeshKind::LeptysL15 => &self.l15_pbr_mips,
        }
    }
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodmonger PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodmonger png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodmonger png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodmonger PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_hoodmonger_textures() -> &'static BakedHoodmongerTextures {
    static CACHE: OnceLock<BakedHoodmongerTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let load = |bytes: &[u8], label: &str| {
            TextureData::from_images(vec![decode_rgba_png(bytes)]).expect(label).mips
        };
        BakedHoodmongerTextures {
            standard_albedo_mips: load(HOODMONGER_STD_ALBEDO_PNG, "hoodmonger standard albedo"),
            elite_albedo_mips: load(HOODMONGER_ELITE_ALBEDO_PNG, "hoodmonger elite albedo"),
            std_pbr_mips: load(HOODMONGER_STD_PBR_PNG, "hoodmonger standard/elite pbr"),
            soldier_albedo_mips: load(HOODMONGER_SOLDIER_ALBEDO_PNG, "hoodmonger soldier albedo"),
            soldier_pbr_mips: load(HOODMONGER_SOLDIER_PBR_PNG, "hoodmonger soldier pbr"),
            l15_albedo_mips: load(HOODMONGER_L15_ALBEDO_PNG, "hoodmonger l15 albedo"),
            l15_pbr_mips: load(HOODMONGER_L15_PBR_PNG, "hoodmonger l15 pbr"),
        }
    })
}

fn get_or_register_hoodmonger_albedo_tex(
    variant: HoodmongerVariant,
    scene: &mut LevelSceneData,
) -> usize {
    let albedo_path = variant.albedo_tex_path();
    if let Some(existing) = scene.textures.iter().position(|t| t.path == albedo_path) {
        return existing;
    }
    let baked = baked_hoodmonger_textures();
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: albedo_path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.albedo_mips(variant).clone(),
            // Emissive mask lives in alpha (glowing eyes / L15 pressure dial ONLY), NOT opacity!
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_hoodmonger_pbr_tex(
    kind: HoodmongerMeshKind,
    scene: &mut LevelSceneData,
) -> usize {
    let pbr_path = kind.pbr_tex_path();
    if let Some(existing) = scene.textures.iter().position(|t| t.path == pbr_path) {
        return existing;
    }
    let baked = baked_hoodmonger_textures();
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: pbr_path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.pbr_mips(kind).clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

/// Registers (or reuses) the `ModernLook::PbrCharacterOrganic` material slot for `variant`.
/// Standard and Elite share ONE `hoodmonger_pbr.png` GPU texture and preserve CPA `source` +
/// mapped `skin_textures` so runtime `SkinIndex` swaps dynamically between Standard and Elite!
fn get_or_register_hoodmonger_material(
    variant: HoodmongerVariant,
    orig_source: Option<r3_data::level::memory::Ptr>,
    orig_skin_variants: &[HoodmongerVariant],
    scene: &mut LevelSceneData,
) -> usize {
    let kind = variant.mesh_kind();
    let tex0_slot = get_or_register_hoodmonger_albedo_tex(variant, scene);
    // Keep runtime SkinIndex swaps strictly within compatible UV-layout variants (Standard <-> Elite)!
    let mapped_skins: Vec<usize> = orig_skin_variants
        .iter()
        .copied()
        .map(|v| if v.mesh_kind() == kind { v } else { variant })
        .map(|v| get_or_register_hoodmonger_albedo_tex(v, scene))
        .collect();

    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.source == orig_source
            && m.skin_textures == mapped_skins
            && m.layers.first().is_some_and(|l| l.texture == tex0_slot)
    }) {
        return existing;
    }

    let tex1_slot = get_or_register_hoodmonger_pbr_tex(kind, scene);
    let clamp_wrap = Wrap {
        repeat_u: false,
        repeat_v: false,
        mirror_u: false,
        mirror_v: false,
    };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0_slot, wrap: clamp_wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1_slot, wrap: clamp_wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: mapped_skins,
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.8,
            normal_strength: 1.15,
            sss: kind.sss_strength(),
            sss_tint: [0.0; 3],
            fur: None,
        })),
        receives_shadow: true,
        source: orig_source,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call sculpted Blender 5.3 + Cycles PBR `ReworkedCharacterMesh`
/// for ALL FOUR 13-bone Hoodmonger variants:
/// - Standard (`charact/cagsniper.gf`, 282v)
/// - Elite Officer (`charact/cagsniper_elite.gf`, 282v)
/// - Hoodmonger Soldier (`charact/cagsniper2.gf`, 308v)
/// - Leptys L15 Turret Sniper (`charact/cagsniperl15.gf`, 133v)
pub(super) fn try_build_hoodmonger_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    tex_path: &str,
    orig_mat_idx: Option<usize>,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 13 {
        return None;
    }
    let variant = HoodmongerVariant::from_tex_path(tex_path);
    let min_verts = match variant {
        HoodmongerVariant::LeptysL15 => 100,
        _ => 180,
    };
    if orig_mesh.vertices.len() < min_verts {
        return None;
    }

    let (orig_source, orig_skin_variants) = orig_mat_idx
        .and_then(|idx| scene.materials.get(idx))
        .map(|m| {
            let skins: Vec<HoodmongerVariant> = m
                .skin_textures
                .iter()
                .filter_map(|&ti| scene.textures.get(ti))
                .map(|t| HoodmongerVariant::from_tex_path(&t.path))
                .collect();
            (m.source, skins)
        })
        .unwrap_or((None, Vec::new()));

    let material = get_or_register_hoodmonger_material(variant, orig_source, &orig_skin_variants, scene);
    Some(build_hoodmonger_geometry(variant.mesh_kind(), material, Some(orig_mesh)))
}

fn build_hoodmonger_geometry(
    kind: HoodmongerMeshKind,
    material: usize,
    orig_mesh: Option<&Mesh>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_mesh(kind);
    let weights = transfer_hoodmonger_weights(kind, parsed, orig_mesh);

    ReworkedCharacterMesh {
        vertices: parsed.vertices.clone(),
        normals: parsed.normals.clone(),
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: parsed.corners.clone(),
            is_liquid_glass: false,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_routing_selects_all_four_variants() {
        assert_eq!(HoodmongerVariant::from_tex_path("charact/cagsniper.gf"), HoodmongerVariant::Standard);
        assert_eq!(HoodmongerVariant::from_tex_path("CHARACT/CAGSNIPER_ELITE.GF"), HoodmongerVariant::Elite);
        assert_eq!(HoodmongerVariant::from_tex_path("charact/cagsniper2.gf"), HoodmongerVariant::Soldier);
        assert_eq!(HoodmongerVariant::from_tex_path("charact/cagsniperl15.gf"), HoodmongerVariant::LeptysL15);
        assert_eq!(HoodmongerVariant::Standard.mesh_kind(), HoodmongerVariant::Elite.mesh_kind());
        assert_ne!(HoodmongerVariant::Soldier.mesh_kind(), HoodmongerVariant::Standard.mesh_kind());
        assert_ne!(HoodmongerVariant::LeptysL15.mesh_kind(), HoodmongerVariant::Standard.mesh_kind());
    }

    fn assert_valid_hoodmonger_mesh(
        kind: HoodmongerMeshKind,
        expected_lo: Vec3,
        expected_hi: Vec3,
        required_parts: &[HoodmongerPartKind],
        active_bones: &[usize],
    ) {
        let parsed = parsed_mesh(kind);
        let mesh = build_hoodmonger_geometry(kind, 0, None);
        assert_eq!(mesh.parts.len(), 1, "{kind:?} must render in ONE single opaque draw call");
        let tri_count = mesh.parts[0].corners.len() / 3;
        assert!(
            (3_000..=5_200).contains(&tri_count),
            "expected lean sculpted 3,000..5,200-tri cage for {kind:?}, got {tri_count}"
        );
        assert_eq!(mesh.vertices.len(), mesh.normals.len());
        assert_eq!(mesh.vertices.len(), mesh.weights.len());

        for &req in required_parts {
            assert!(
                parsed.part_of_vert.contains(&req),
                "{kind:?} missing required sculpted part {req:?}"
            );
        }

        // Validate UV range inside [0..1]^2
        for &(vi, uv) in &mesh.parts[0].corners {
            assert!((vi as usize) < mesh.vertices.len());
            assert!(
                uv[0] >= -0.01 && uv[0] <= 1.01 && uv[1] >= -0.01 && uv[1] <= 1.01,
                "{kind:?} out-of-atlas UV {uv:?}"
            );
        }

        let mut bone_hits = [0usize; 13];
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in mesh.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "{kind:?} weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 13, "{kind:?} invalid bone index {b}");
                if w > 0.20 {
                    bone_hits[b as usize] += 1;
                }
            }
            assert!((mesh.normals[i].length() - 1.0).abs() < 1e-2, "{kind:?} non-unit normal at {i}");
            lo = lo.min(mesh.vertices[i]);
            hi = hi.max(mesh.vertices[i]);
        }

        for &b in active_bones {
            assert!(
                bone_hits[b] >= 15,
                "{kind:?} bone {b} must influence >=15 verts, got {}",
                bone_hits[b]
            );
        }

        assert!((lo.x - expected_lo.x).abs() < 0.05, "{kind:?} min X {} vs {}", lo.x, expected_lo.x);
        assert!((hi.x - expected_hi.x).abs() < 0.05, "{kind:?} max X {} vs {}", hi.x, expected_hi.x);
        assert!((lo.y - expected_lo.y).abs() < 0.05, "{kind:?} min Y {} vs {}", lo.y, expected_lo.y);
        assert!((hi.y - expected_hi.y).abs() < 0.05, "{kind:?} max Y {} vs {}", hi.y, expected_hi.y);
        assert!((lo.z - expected_lo.z).abs() < 0.04, "{kind:?} min Z {} vs {}", lo.z, expected_lo.z);
        assert!((hi.z - expected_hi.z).abs() < 0.04, "{kind:?} max Z {} vs {}", hi.z, expected_hi.z);
    }

    #[test]
    fn sculpted_hoodmonger_meshes_match_bounds_topology_and_13_bones() {
        // 1. Standard & Elite Officer (`orig_obj16.obj`, all 13 bones active)
        assert_valid_hoodmonger_mesh(
            HoodmongerMeshKind::StdElite,
            Vec3::new(-2.355, -1.327, -1.312),
            Vec3::new(2.318, 1.247, 2.175),
            &[
                HoodmongerPartKind::Body,
                HoodmongerPartKind::Hat,
                HoodmongerPartKind::HandL,
                HoodmongerPartKind::HandR,
                HoodmongerPartKind::EyeL,
                HoodmongerPartKind::EyeR,
            ],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        );

        // Confirm thick 3D sculpted hat brim is NOT a flat sheet!
        let parsed_std = parsed_mesh(HoodmongerMeshKind::StdElite);
        let (mut brim_lo_z, mut brim_hi_z) = (f32::INFINITY, f32::NEG_INFINITY);
        for (&v, &p) in parsed_std.vertices.iter().zip(&parsed_std.part_of_vert) {
            if p == HoodmongerPartKind::Hat && v.y < -0.72 {
                brim_lo_z = brim_lo_z.min(v.z);
                brim_hi_z = brim_hi_z.max(v.z);
            }
        }
        assert!(
            brim_hi_z - brim_lo_z >= 0.065,
            "3D hat brim front edge must have genuine thickness >=0.065u, got {:.4}",
            brim_hi_z - brim_lo_z
        );

        // 2. Hoodmonger Soldier (`Wood_50` `orig_obj16.obj`: beret+ribbons+head on bone[12], bone[11] unused)
        assert_valid_hoodmonger_mesh(
            HoodmongerMeshKind::Soldier,
            Vec3::new(-2.355, -1.327, -1.312),
            Vec3::new(2.318, 0.871, 1.886),
            &[
                HoodmongerPartKind::Body,
                HoodmongerPartKind::Beret,
                HoodmongerPartKind::HandL,
                HoodmongerPartKind::HandR,
                HoodmongerPartKind::EyeL,
                HoodmongerPartKind::EyeR,
            ],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12],
        );

        // 3. Leptys L15 Turret Sniper (`lept_15` `orig_obj0.obj`: head+hat on bone[11], side blunderbuss+tank on bone[12])
        assert_valid_hoodmonger_mesh(
            HoodmongerMeshKind::LeptysL15,
            Vec3::new(-2.990, -1.327, -1.352),
            Vec3::new(2.278, 1.171, 3.317),
            &[
                HoodmongerPartKind::Body,
                HoodmongerPartKind::Hat,
                HoodmongerPartKind::HandL,
                HoodmongerPartKind::HandR,
                HoodmongerPartKind::TurretGun,
                HoodmongerPartKind::EyeL,
                HoodmongerPartKind::EyeR,
            ],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        );

        // Strictly verify L15 turret gun is 100% isolated on bone[12] and hat/eyes on bone[11]!
        let parsed_l15 = parsed_mesh(HoodmongerMeshKind::LeptysL15);
        let l15_mesh = build_hoodmonger_geometry(HoodmongerMeshKind::LeptysL15, 0, None);
        for (i, &part) in parsed_l15.part_of_vert.iter().enumerate() {
            match part {
                HoodmongerPartKind::TurretGun => {
                    assert_eq!(l15_mesh.weights[i], vec![(12, 1.0)], "L15 turret gun vert {i} must bind strictly to bone[12]");
                }
                HoodmongerPartKind::Hat | HoodmongerPartKind::EyeL | HoodmongerPartKind::EyeR => {
                    assert_eq!(l15_mesh.weights[i], vec![(11, 1.0)], "L15 hat/eye vert {i} must bind strictly to bone[11]");
                }
                _ => {
                    assert!(
                        l15_mesh.weights[i].iter().all(|&(b, _)| b != 12),
                        "L15 non-gun vert {i} ({part:?}) must NEVER bleed onto turret canister bone[12]"
                    );
                }
            }
        }
    }

    #[test]
    fn baked_cycles_hoodmonger_atlases_validate_all_four_variants() {
        let baked = baked_hoodmonger_textures();
        let expected_len = (ATLAS_SIZE * ATLAS_SIZE * 4) as usize;
        for mip in [
            &baked.standard_albedo_mips[0],
            &baked.elite_albedo_mips[0],
            &baked.std_pbr_mips[0],
            &baked.soldier_albedo_mips[0],
            &baked.soldier_pbr_mips[0],
            &baked.l15_albedo_mips[0],
            &baked.l15_pbr_mips[0],
        ] {
            assert_eq!(mip.len(), expected_len);
        }

        // 1. Standard colorway: warm burnt orange + oatmeal cream + selective glowing eyes in alpha
        let std_a = &baked.standard_albedo_mips[0];
        let std_orange = std_a.chunks_exact(4).filter(|p| p[0] > 120 && p[1] > 50 && p[1] < 155 && p[2] < 80).count();
        let std_eye_glow = std_a.chunks_exact(4).filter(|p| p[3] > 20).count();
        assert!(std_orange > 140_000, "expected burnt-orange standard burlap, got {std_orange}");
        assert!((500..=15_000).contains(&std_eye_glow), "expected selective eye glow ONLY, got {std_eye_glow}");

        // 2. Elite Officer colorway: slate-blue cloak + crimson cowl/sleeves + golden-yellow chevrons
        let eli_a = &baked.elite_albedo_mips[0];
        let eli_slate = eli_a.chunks_exact(4).filter(|p| p[2] > p[0] + 8 && p[2] > 55).count();
        let eli_crimson = eli_a.chunks_exact(4).filter(|p| p[0] > 115 && p[1] < 65 && p[2] < 60).count();
        let eli_yellow = eli_a.chunks_exact(4).filter(|p| p[0] > 165 && p[1] > 130 && p[2] < 75).count();
        assert!(eli_slate > 140_000, "expected slate-blue Elite cloak/hat/mittens, got {eli_slate}");
        assert!(eli_crimson > 80_000, "expected crimson Elite collar/sleeves/crown, got {eli_crimson}");
        assert!(eli_yellow > 6_000, "expected golden-yellow Elite chevrons & cuff trim, got {eli_yellow}");

        // 3. Soldier colorway: powder-blue/white stripes + orange beret/hem/mittens + metallic brass studs
        let sol_a = &baked.soldier_albedo_mips[0];
        let sol_pbr = &baked.soldier_pbr_mips[0];
        let sol_blue_w = sol_a.chunks_exact(4).filter(|p| p[2] >= p[0] && p[2] > 90).count();
        let sol_orange = sol_a.chunks_exact(4).filter(|p| p[0] > 130 && p[1] > 50 && p[1] < 145 && p[2] < 70).count();
        let sol_eye_glow = sol_a.chunks_exact(4).filter(|p| p[3] > 20).count();
        let sol_brass = sol_pbr.chunks_exact(4).filter(|p| p[2] > 140).count();
        assert!(sol_blue_w > 120_000, "expected powder-blue/white Soldier stripes, got {sol_blue_w}");
        assert!(sol_orange > 120_000, "expected orange Soldier beret/hem/cuffs/mittens, got {sol_orange}");
        assert!((500..=15_000).contains(&sol_eye_glow), "expected selective Soldier eye glow, got {sol_eye_glow}");
        assert!(sol_brass > 1_500, "expected metallic brass Soldier harness studs/badge, got {sol_brass}");

        // 4. Leptys L15 colorway & PBR: burnt-orange burlap + riveted metallic steel canister & brass gauge!
        let l15_a = &baked.l15_albedo_mips[0];
        let l15_pbr = &baked.l15_pbr_mips[0];
        let l15_glow = l15_a.chunks_exact(4).filter(|p| p[3] > 20).count();
        let l15_metal = l15_pbr.chunks_exact(4).filter(|p| p[2] > 140).count();
        let l15_tilted = l15_pbr
            .chunks_exact(4)
            .filter(|p| (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10)
            .count();
        assert!((1_500..=20_000).contains(&l15_glow), "expected selective L15 eye + gauge glow, got {l15_glow}");
        assert!(l15_metal > 35_000, "expected metallic L15 riveted steel canister, barrel & brass gauge, got {l15_metal}");
        assert!(l15_tilted > 200_000, "expected rich Cycles-baked normal relief on L15, got {l15_tilted}");

        // 5. Shared Standard/Elite PBR normal + matte burlap + glossy eye calibration
        let std_pbr = &baked.std_pbr_mips[0];
        let std_tilted = std_pbr
            .chunks_exact(4)
            .filter(|p| (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10)
            .count();
        let std_gloss = std_pbr.chunks_exact(4).filter(|p| p[3] < 45).count();
        let std_matte = std_pbr.chunks_exact(4).filter(|p| p[3] > 180).count();
        assert!(std_tilted > 200_000, "expected rich Cycles-baked burlap/stitch normals, got {std_tilted}");
        assert!(std_gloss > 2_000, "expected glossy low-roughness eyeballs, got {std_gloss}");
        assert!(std_matte > 500_000, "expected matte coarse burlap fabric, got {std_matte}");
    }
}
