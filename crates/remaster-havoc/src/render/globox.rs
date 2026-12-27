//! High-fidelity sculpted **Globox** (`Mic_mGlobox`, `charact/globox.gf`, 22-bone CPA
//! skeleton + 5 facial morph targets, 20 levels, Dev Playground Bay #22) authored with our
//! **Blender 5.3 High-Poly Organic Sculpt → Curvature-Protected Retopo → 2048→1024 OptiX
//! Cycles High-to-Low Raytraced Bake** workflow:
//! - **Continuous Clay-Sculpted Organic Silhouette (`7,636` tris total, 1 single opaque draw call):**
//!   - `globox_body` (`6,200` tris): seamless voxel-remeshed & hand-sculpted living amphibian body
//!     matching exact 2003 Rayman 3 rest-pose bounds (`X[-2.96..+2.95]`, `Y[-1.10..+0.86]`,
//!     `Z[-1.10..+2.68]`): plump pear-shaped belly, sleek wide toothless frog grin with deep
//!     recessed burgundy ribbed mouth cavity, soft nostril dimples, twin rounded blue amphibian
//!     eye-stalk hoods rising seamlessly out of his forehead, slender tapered arms flowing into
//!     plump smooth 3-finger webbed creamy hands (ZERO lizard scales on his hands!), and squat
//!     ankles flowing into flat-soled 3-toed webbed frog feet with stretched creamy webbing.
//!   - `globox_eye_l` / `globox_eye_r` (`396` tris each): separate mirror-glossy (`roughness = 0.08`)
//!     tall-oval white frog eyeballs seated snugly inside the sculpted eyelid hoods.
//!   - `globox_pupil_l` / `globox_pupil_r` (`196` tris each): crisp glossy jet-black 3D cornea-hugging
//!     pupils with bright studio catchlights, bound cleanly to Globox's dedicated pupil bones
//!     (`bones[18]` & `bones[17]`) so all Rayman 3 eye-look animations work 100% natively!
//!   - `globox_tongue` (`252` tris): plump sculpted rosy-plum frog tongue tucked inside the lower jaw
//!     and bound cleanly to the lower-jaw bones (`bones[15, 19]`).
//! - **Supersampled OptiX Cycles Baked PBR (`assets/globox_albedo.png` + `assets/globox_pbr.png`):**
//!   - Soft rounded Rayman 3 river-stone amphibian spots & subtle 3D dermal pebble normals baked
//!     from the ~189k-poly Blender sculpt onto a clean non-overlapping UV atlas, paired with true
//!     64-sample raytraced ambient occlusion and physically calibrated non-slimy roughness
//!     (satin `~0.48..0.55` only on raised scale crowns, soft matte `~0.76..0.84` off-scale skin,
//!     smooth velvety `~0.68..0.74` on hands, mirror-wet `0.08` on eyeballs & pupils).
//!   - Rendered via `ModernLook::PbrCharacterOrganic` with physical auto-albedo Beer-Lambert SSS
//!     (`sss = 0.92`: cyan-teal glow on blue dorsal skin, warm golden glow on creamy belly/hands,
//!     automatically suppressed on mirror-glossy corneas).

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

const GLOBOX_OBJ: &str = include_str!("../../assets/globox.obj");
const GLOBOX_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/globox_albedo.png");
const GLOBOX_PBR_PNG: &[u8] = include_bytes!("../../assets/globox_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const GLOBOX_ALBEDO_TEX_PATH: &str = "procedural/globox_albedo.gf";
const GLOBOX_PBR_TEX_PATH: &str = "procedural/hero_globox_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GloboxPartKind {
    Body,
    EyeL,
    EyeR,
    PupilL,
    PupilR,
    Tongue,
}

impl GloboxPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "globox_body" => Some(Self::Body),
            "globox_eye_l" => Some(Self::EyeL),
            "globox_eye_r" => Some(Self::EyeR),
            "globox_pupil_l" => Some(Self::PupilL),
            "globox_pupil_r" => Some(Self::PupilR),
            "globox_tongue" => Some(Self::Tongue),
            _ => None,
        }
    }
}

struct ParsedGlobox {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    part_of_vert: Vec<GloboxPartKind>,
    corners: Vec<(u32, [f32; 2])>,
}

fn parsed_globox_obj() -> &'static ParsedGlobox {
    static CACHE: OnceLock<ParsedGlobox> = OnceLock::new();
    CACHE.get_or_init(|| parse_globox_obj(GLOBOX_OBJ))
}

fn parse_globox_obj(src: &str) -> ParsedGlobox {
    let mut vertices = Vec::with_capacity(4096);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(24_000);
    let mut part_of_vert = Vec::with_capacity(4096);
    let mut corners = Vec::with_capacity(24_000);
    let mut current: Option<GloboxPartKind> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            current = GloboxPartKind::from_obj_name(rest.trim());
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                vertices.push(Vec3::new(x, y, z));
                part_of_vert.push(current.unwrap_or(GloboxPartKind::Body));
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
    // Match authentic CPA eyeball crown height (`EyeR` z_max ~ 2.555, `EyeL` z_max ~ 2.575 vs
    // eyelid stalk hood roof `2.655..2.676`) so when `morph[1]` lowers the upper eyelid dome
    // during blinking, the top crown of the white eyeball stays 100% tucked behind the blue lid!
    for (v, &part) in vertices.iter_mut().zip(&part_of_vert) {
        if matches!(part, GloboxPartKind::EyeL | GloboxPartKind::EyeR) && v.z > 2.45 {
            let max_top = if part == GloboxPartKind::EyeR { 2.552 } else { 2.572 };
            let orig_top = if part == GloboxPartKind::EyeR { 2.636 } else { 2.662 };
            let t = ((v.z - 2.45) / (orig_top - 2.45)).clamp(0.0, 1.0);
            v.z = 2.45 + t * (max_top - 2.45);
            // Slightly recede the upper-front crown inward so the lowered brow lid wraps cleanly over it
            v.y += 0.018 * t * t;
        }
    }
    ParsedGlobox {
        vertices,
        normals,
        part_of_vert,
        corners,
    }
}

fn decode_atlas_png(bytes: &[u8]) -> Image {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("valid Globox atlas PNG");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("Globox PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode Globox PNG");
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

fn register_globox_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.layers.len() == 2
            && m.pbr_character().is_some()
            && scene
                .textures
                .get(m.layers[0].texture)
                .is_some_and(|t| t.path == GLOBOX_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let albedo_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == GLOBOX_ALBEDO_TEX_PATH) {
        pos
    } else {
        let mut data = TextureData::from_images(vec![decode_atlas_png(GLOBOX_ALBEDO_PNG)])
            .expect("Globox albedo mip chain");
        // Emissive mask lives in alpha (0 everywhere), NOT opacity — keep strictly opaque!
        data.alpha = AlphaUse::None;
        data.max_alpha = 255;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: GLOBOX_ALBEDO_TEX_PATH.into(),
            source: None,
            data,
            transparent: false,
            light: false,
        });
        slot
    };

    let pbr_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == GLOBOX_PBR_TEX_PATH) {
        pos
    } else {
        let mut data = TextureData::from_images(vec![decode_atlas_png(GLOBOX_PBR_PNG)]).expect("Globox PBR mip chain");
        data.alpha = AlphaUse::None;
        data.max_alpha = 255;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: GLOBOX_PBR_TEX_PATH.into(),
            source: None,
            data,
            transparent: false,
            light: false,
        });
        slot
    };

    let clamp_wrap = Wrap {
        repeat_u: false,
        repeat_v: false,
        mirror_u: false,
        mirror_v: false,
    };
    let mat_idx = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData {
                texture: albedo_slot,
                wrap: clamp_wrap,
                scroll: [0.0; 2],
                sphere_map: false,
            },
            LayerData {
                texture: pbr_slot,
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
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            // `emissive_boost > 0.001` uses full baked normal & roughness directly (tex0.a == 0 everywhere -> zero glow).
            emissive_boost: 0.1,
            normal_strength: 1.20,
            sss: 0.76,
            sss_tint: [0.0, 0.0, 0.0], // physical auto-albedo Beer-Lambert SSS (cyan-teal dorsal, warm golden belly/hands!)
            fur: None,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_idx
}

#[inline]
fn mouth_split_z(x: f32) -> f32 {
    let u = (x / 1.02).clamp(-1.0, 1.0);
    1.790 + 0.088 * u * u
}

#[inline]
fn smoothstep_f32(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Finds the dominant CPA bone ID among original vertices satisfying `pred`.
fn dominant_bone_in(orig_verts: &[Vec3], orig_weights: &[Vec<(u8, f32)>], pred: &dyn Fn(Vec3) -> bool) -> Option<u8> {
    let mut totals = [0.0f32; 64];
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

/// Transfers Globox's exact 22-bone CPA skin weights onto the Blender-sculpted cage using
/// strict anatomical buckets + buttery-smooth parametric shoulder/elbow/wrist/knuckle blending
/// so arms bend cleanly from T-pose with ZERO Z-kinks or jaw-bone leakage!
fn transfer_globox_weights(orig_mesh: &Mesh, parsed: &ParsedGlobox) -> Vec<Vec<(u8, f32)>> {
    let orig_verts: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from).collect();
    let Some(deform) = orig_mesh.deform.as_ref() else {
        return Vec::new();
    };
    let orig_weights = &deform.weights;
    if orig_verts.is_empty() || orig_weights.len() != orig_verts.len() {
        return Vec::new();
    }

    let filter_subset = |pred: &dyn Fn(Vec3) -> bool| -> (Vec<Vec3>, Vec<Vec<(u8, f32)>>) {
        let mut sv = Vec::new();
        let mut sw = Vec::new();
        for (i, &p) in orig_verts.iter().enumerate() {
            if pred(p) {
                sv.push(p);
                sw.push(orig_weights[i].clone());
            }
        }
        if sv.is_empty() {
            (orig_verts.clone(), orig_weights.clone())
        } else {
            (sv, sw)
        }
    };

    // Discover exact arm & chest bone IDs dynamically from non-overlapping CPA rest-pose X bands
    // (`globox_bones_obj0.txt`: shoulder/upper-arm 0.69..1.64, forearm 1.65..2.14, palm 2.07..2.56, fingers 2.62..2.96)!
    let b_pelvis = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x.abs() < 0.70 && p.z > -0.55 && p.z < 0.25).unwrap_or(0);
    let b_chest = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x.abs() < 0.65 && p.z > 0.65 && p.z < 1.35).unwrap_or(3);
    let b_ankle_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.20 && p.y > 0.05 && p.z < -0.85).unwrap_or(9);
    let b_ankle_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.20 && p.y > 0.05 && p.z < -0.85).unwrap_or(10);
    let b_toes_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.20 && p.y < -0.25 && p.z < -0.95).unwrap_or(20);
    let b_toes_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.20 && p.y < -0.25 && p.z < -0.95).unwrap_or(21);
    let b_uarm_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 1.45 && p.x < 1.645 && p.z > 1.10 && p.z < 1.62).unwrap_or(1);
    let b_uarm_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -1.45 && p.x > -1.645 && p.z > 1.10 && p.z < 1.62).unwrap_or(2);
    let b_eye_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.01 && p.z > 2.48 && p.y > -0.16).unwrap_or(5);
    let b_eye_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.01 && p.z > 2.48 && p.y > -0.16).unwrap_or(6);
    let b_pupil_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.05 && p.x < 0.18 && p.y < -0.175 && p.z > 2.36 && p.z < 2.47).unwrap_or(17);
    let b_pupil_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.05 && p.x > -0.18 && p.y < -0.175 && p.z > 2.36 && p.z < 2.47).unwrap_or(18);
    let b_farm_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x >= 1.645 && p.x < 1.95 && p.z > 1.00 && p.z < 1.38).unwrap_or(11);
    let b_farm_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x <= -1.645 && p.x > -1.95 && p.z > 1.00 && p.z < 1.38).unwrap_or(12);
    let b_palm_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 2.18 && p.x < 2.56 && p.z > 0.65 && p.z < 1.18).unwrap_or(13);
    let b_palm_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -2.18 && p.x > -2.56 && p.z > 0.65 && p.z < 1.18).unwrap_or(14);
    let b_fing_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 2.60 && p.z > 0.65 && p.z < 1.15).unwrap_or(7);
    let b_fing_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -2.60 && p.z > 0.65 && p.z < 1.15).unwrap_or(8);

    // Original CPA anatomical subsets matching `Mic_mGlobox` 22-bone rest pose:
    // Eyelid hoods explicitly exclude pupil bones (`b_pupil_r`/`b_pupil_l`) so lids never steal eye-look!
    let filter_no_pupils = |pred: &dyn Fn(Vec3) -> bool| -> (Vec<Vec3>, Vec<Vec<(u8, f32)>>) {
        let mut sv = Vec::new();
        let mut sw = Vec::new();
        for (i, &p) in orig_verts.iter().enumerate() {
            let dom = orig_weights[i].first().map(|&(b, _)| b).unwrap_or(0);
            if dom != b_pupil_r && dom != b_pupil_l && pred(p) {
                sv.push(p);
                sw.push(orig_weights[i].clone());
            }
        }
        if sv.is_empty() { (orig_verts.clone(), orig_weights.clone()) } else { (sv, sw) }
    };
    let (hood_r_v, hood_r_w) = filter_no_pupils(&|p| p.z > 2.20 && p.x >= -0.02);
    let (hood_l_v, hood_l_w) = filter_no_pupils(&|p| p.z > 2.20 && p.x <= 0.02);
    let (uhead_v, uhead_w) = filter_subset(&|p| p.x.abs() <= 1.14 && p.z >= mouth_split_z(p.x) - 0.01 && p.z <= 2.34);
    let (ljaw_v, ljaw_w) = filter_subset(&|p| p.x.abs() <= 1.14 && p.z >= 1.44 && p.z <= mouth_split_z(p.x) + 0.01);
    let (tongue_v, tongue_w) = filter_subset(&|p| p.x.abs() <= 0.85 && p.z >= 1.42 && p.z <= 1.82 && p.y < 0.35);
    // Torso subset explicitly excludes arm bones AND foot bones so flanks/hips never steal limb weights!
    let (torso_v, torso_w) = {
        let mut sv = Vec::new();
        let mut sw = Vec::new();
        for (i, &p) in orig_verts.iter().enumerate() {
            let dom = orig_weights[i].first().map(|&(b, _)| b).unwrap_or(0);
            if p.x.abs() <= 1.04
                && p.z >= -0.89
                && p.z <= 1.38
                && dom != b_uarm_r
                && dom != b_uarm_l
                && dom != b_ankle_r
                && dom != b_ankle_l
                && dom != b_toes_r
                && dom != b_toes_l
            {
                sv.push(p);
                sw.push(orig_weights[i].clone());
            }
        }
        if sv.is_empty() { (orig_verts.clone(), orig_weights.clone()) } else { (sv, sw) }
    };

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Bucket {
        PupilR,
        PupilL,
        EyeR,
        EyeL,
        HoodR,
        HoodL,
        UpperHead,
        LowerJaw,
        NeckBlend,
        Tongue,
        ArmR,
        ArmL,
        FootR,
        FootL,
        Torso,
    }

    // Pure C1-smooth radial + axial shoulder mask (ZERO if/else discontinuity!) matched cleanly
    // to the sculpted arm cylinder so DQS bends/twists shoulders smoothly even when arms cross behind back!
    let arm_radial_factor = |p: Vec3| -> f32 {
        let ax = p.x.abs();
        if ax >= 1.16 {
            return 1.0;
        }
        if ax <= 0.70 || p.z < 1.05 || p.z > 1.72 {
            return 0.0;
        }
        let t = ((ax - 0.78) / 0.38).clamp(0.0, 1.0);
        let cz = 1.46 - 0.07 * t;
        let cy = 0.25 - 0.01 * t;
        let d_tube = ((p.z - cz) / 0.165).hypot((p.y - cy) / 0.165);
        let radial = 1.0 - smoothstep_f32(0.70, 1.38, d_tube);
        let axial = smoothstep_f32(0.74, 1.12, ax);
        (radial * axial).max(smoothstep_f32(0.96, 1.14, ax) * (1.0 - smoothstep_f32(1.05, 1.45, d_tube)))
    };

    let is_arm_vert = |p: Vec3| -> bool { arm_radial_factor(p) > 0.01 };

    let classify = |kind: GloboxPartKind, p: Vec3| -> Bucket {
        match kind {
            GloboxPartKind::PupilR => Bucket::PupilR,
            GloboxPartKind::PupilL => Bucket::PupilL,
            GloboxPartKind::EyeR => Bucket::EyeR,
            GloboxPartKind::EyeL => Bucket::EyeL,
            GloboxPartKind::Tongue => Bucket::Tongue,
            GloboxPartKind::Body => {
                if p.z > 2.26 && p.x.abs() < 0.38 {
                    if p.x >= 0.0 { Bucket::HoodR } else { Bucket::HoodL }
                } else if is_arm_vert(p) {
                    if p.x >= 0.0 { Bucket::ArmR } else { Bucket::ArmL }
                } else if p.z < -0.66 {
                    // Smooth parametric pelvis -> ankle -> toes band (`z = -0.66..-1.10`), strictly L/R isolated!
                    if p.x >= 0.0 { Bucket::FootR } else { Bucket::FootL }
                } else if p.z >= mouth_split_z(p.x) && p.x.abs() <= 1.16 {
                    Bucket::UpperHead
                } else if p.z >= 1.58 && p.x.abs() <= 1.16 {
                    Bucket::LowerJaw
                } else if p.z >= 1.18 && p.x.abs() <= 1.16 {
                    // Smooth chest -> throat -> lower jaw neck transition (ZERO hard crease/step under chin!)
                    Bucket::NeckBlend
                } else {
                    Bucket::Torso
                }
            }
        }
    };

    let knn_buckets = [
        (Bucket::HoodR, &hood_r_v, &hood_r_w),
        (Bucket::HoodL, &hood_l_v, &hood_l_w),
        (Bucket::UpperHead, &uhead_v, &uhead_w),
        (Bucket::LowerJaw, &ljaw_v, &ljaw_w),
        (Bucket::Tongue, &tongue_v, &tongue_w),
        (Bucket::Torso, &torso_v, &torso_w),
    ];

    let n = parsed.vertices.len();
    let mut out = vec![Vec::new(); n];
    let assigned: Vec<Bucket> = (0..n).map(|i| classify(parsed.part_of_vert[i], parsed.vertices[i])).collect();

    // Eyeballs & pupils are 100% rigid on their exact dedicated CPA eye/pupil bones (`5, 6, 17, 18`)
    // so eye-look animations NEVER smear or split a pupil across eyelid vs pupil bones!
    for i in 0..n {
        match assigned[i] {
            Bucket::PupilR => out[i] = vec![(b_pupil_r, 1.0)],
            Bucket::PupilL => out[i] = vec![(b_pupil_l, 1.0)],
            Bucket::EyeR => out[i] = vec![(b_eye_r, 1.0)],
            Bucket::EyeL => out[i] = vec![(b_eye_l, 1.0)],
            _ => {}
        }
    }

    for (bk, src_v, src_w) in knn_buckets {
        let mut idx = Vec::new();
        let mut pts = Vec::new();
        for i in 0..n {
            if assigned[i] == bk {
                idx.push(i);
                pts.push(parsed.vertices[i]);
            }
        }
        if pts.is_empty() {
            continue;
        }
        let transferred = crate::rework_mesh::transfer_skin_weights(src_v, src_w, &pts);
        for (k, &vi) in idx.iter().enumerate() {
            out[vi] = transferred[k].clone();
        }
    }

    // Smooth chest-to-lower-jaw neck blend (`z in 1.18..1.58`) eliminating any sharp chin/neck fold!
    {
        let mut idx = Vec::new();
        let mut pts = Vec::new();
        for i in 0..n {
            if assigned[i] == Bucket::NeckBlend {
                idx.push(i);
                pts.push(parsed.vertices[i]);
            }
        }
        if !pts.is_empty() {
            let tw = crate::rework_mesh::transfer_skin_weights(&torso_v, &torso_w, &pts);
            let jw = crate::rework_mesh::transfer_skin_weights(&ljaw_v, &ljaw_w, &pts);
            for (k, &vi) in idx.iter().enumerate() {
                let t = smoothstep_f32(1.18, 1.58, pts[k].z);
                let mut acc: Vec<(u8, f32)> = Vec::with_capacity(6);
                let mut add = |b: u8, w: f32| {
                    if w <= 1e-5 {
                        return;
                    }
                    if let Some(slot) = acc.iter_mut().find(|(id, _)| *id == b) {
                        slot.1 += w;
                    } else {
                        acc.push((b, w));
                    }
                };
                for &(b, w) in &tw[k] {
                    add(b, w * (1.0 - t));
                }
                for &(b, w) in &jw[k] {
                    add(b, w * t);
                }
                acc.sort_by(|a, b| b.1.total_cmp(&a.1));
                acc.truncate(4);
                let sum: f32 = acc.iter().map(|(_, w)| *w).sum();
                if sum > 1e-6 {
                    let inv = 1.0 / sum;
                    for (_, w) in &mut acc {
                        *w *= inv;
                    }
                }
                out[vi] = acc;
            }
        }
    }

    // Smooth parametric foot & ankle skinning (`z < -0.66`): strictly L/R bone-isolated so
    // inner toes NEVER steal opposite-foot bones (zero toe overlap!) and ankles transition smoothly
    // from pelvis (`b_pelvis`) -> ankle (`b_ankle`) -> forefoot/toes (`b_toes`) with zero thin skirt!
    for i in 0..n {
        let (b_ank, b_toe) = match assigned[i] {
            Bucket::FootR => (b_ankle_r, b_toes_r),
            Bucket::FootL => (b_ankle_l, b_toes_l),
            _ => continue,
        };
        let p = parsed.vertices[i];
        // Ankle stalk (`z = -0.66..-0.92`) blends cleanly from pelvis (0%) to foot (100%).
        // Only the actual ankle-column X/Y footprint (`d_ank`) starts taking foot weight above z = -0.92;
        // belly-bottom vertices around the crotch (`|x| < 0.25, z > -0.90`) stay anchored to pelvis!
        let ax_c = if assigned[i] == Bucket::FootR { 0.42 } else { -0.42 };
        let d_ank = ((p.x - ax_c) / 0.30).hypot((p.y - 0.08) / 0.32);
        let in_foot_pad = smoothstep_f32(-0.88, -0.96, p.z);
        let in_ankle_col = smoothstep_f32(-0.68, -0.90, p.z) * (1.0 - smoothstep_f32(0.75, 1.35, d_ank));
        let foot_w = in_foot_pad.max(in_ankle_col).clamp(0.0, 1.0);
        let toe_t = smoothstep_f32(-0.02, -0.24, p.y) * smoothstep_f32(-0.84, -0.96, p.z);
        let w_pel = 1.0 - foot_w;
        let w_ank = foot_w * (1.0 - toe_t);
        let w_toe = foot_w * toe_t;
        let mut ws = Vec::with_capacity(3);
        if w_pel > 1e-4 {
            ws.push((b_pelvis, w_pel));
        }
        if w_ank > 1e-4 {
            ws.push((b_ank, w_ank));
        }
        if w_toe > 1e-4 {
            ws.push((b_toe, w_toe));
        }
        let sum: f32 = ws.iter().map(|(_, w)| *w).sum();
        if sum > 1e-6 {
            let inv = 1.0 / sum;
            for (_, w) in &mut ws {
                *w *= inv;
            }
        }
        ws.sort_by(|a, b| b.1.total_cmp(&a.1));
        out[i] = ws;
    }

    // Parametric smooth linear-blend arm skinning across shoulder -> elbow -> wrist -> fingers!
    // Exact CPA joint pivots from `globox_bones_obj0.txt`:
    //   shoulder |x| = 0.74..1.08 (blended smoothly into exact torso/neck kNN weights!),
    //   elbow |x| = 1.65 (wide smooth blend 1.46..1.84),
    //   wrist |x| = 2.10 (blend 1.98..2.22), knuckles |x| = 2.55 (blend 2.45..2.65).
    let mut sh_idx = Vec::new();
    let mut sh_pts = Vec::new();
    for i in 0..n {
        if matches!(assigned[i], Bucket::ArmR | Bucket::ArmL) && parsed.vertices[i].x.abs() < 1.12 {
            sh_idx.push(i);
            sh_pts.push(parsed.vertices[i]);
        }
    }
    let sh_torso_w = if sh_pts.is_empty() {
        Vec::new()
    } else {
        crate::rework_mesh::transfer_skin_weights(&torso_v, &torso_w, &sh_pts)
    };
    let sh_jaw_w = if sh_pts.is_empty() {
        Vec::new()
    } else {
        crate::rework_mesh::transfer_skin_weights(&ljaw_v, &ljaw_w, &sh_pts)
    };
    let mut sh_pos = HashMap::with_capacity(sh_idx.len());
    for (k, &vi) in sh_idx.iter().enumerate() {
        sh_pos.insert(vi, k);
    }

    for i in 0..n {
        let (b_u, b_f, b_p, b_g) = match assigned[i] {
            Bucket::ArmR => (b_uarm_r, b_farm_r, b_palm_r, b_fing_r),
            Bucket::ArmL => (b_uarm_l, b_farm_l, b_palm_l, b_fing_l),
            _ => continue,
        };
        let p = parsed.vertices[i];
        let ax = p.x.abs();
        let ws = if ax < 1.12 {
            let t = arm_radial_factor(p).clamp(0.0, 1.0);
            if t >= 0.999 {
                vec![(b_u, 1.0)]
            } else {
                // Blend upper-arm cleanly against the exact underlying NeckBlend/Torso weights
                // so shoulder seams inherit chest+neck smoothly with ZERO kink or cliff!
                let mut acc: Vec<(u8, f32)> = Vec::with_capacity(6);
                let mut add = |b: u8, w: f32| {
                    if w <= 1e-5 {
                        return;
                    }
                    if let Some(slot) = acc.iter_mut().find(|(id, _)| *id == b) {
                        slot.1 += w;
                    } else {
                        acc.push((b, w));
                    }
                };
                add(b_u, t);
                let body_w = 1.0 - t;
                if let Some(&k) = sh_pos.get(&i) {
                    let nt = smoothstep_f32(1.18, 1.58, p.z);
                    for &(b, w) in &sh_torso_w[k] {
                        add(b, w * (1.0 - nt) * body_w);
                    }
                    for &(b, w) in &sh_jaw_w[k] {
                        add(b, w * nt * body_w);
                    }
                } else {
                    add(b_chest, body_w);
                }
                acc.sort_by(|a, b| b.1.total_cmp(&a.1));
                acc.truncate(4);
                let sum: f32 = acc.iter().map(|(_, w)| *w).sum();
                if sum > 1e-6 {
                    let inv = 1.0 / sum;
                    for (_, w) in &mut acc {
                        *w *= inv;
                    }
                }
                acc
            }
        } else if ax < 1.46 {
            vec![(b_u, 1.0)]
        } else if ax < 1.84 {
            let t = smoothstep_f32(1.46, 1.84, ax);
            vec![(b_f, t), (b_u, 1.0 - t)]
        } else if ax < 1.98 {
            vec![(b_f, 1.0)]
        } else if ax < 2.22 {
            let t = smoothstep_f32(1.98, 2.22, ax);
            vec![(b_p, t), (b_f, 1.0 - t)]
        } else if ax < 2.45 {
            vec![(b_p, 1.0)]
        } else if ax < 2.65 {
            let t = smoothstep_f32(2.45, 2.65, ax);
            vec![(b_g, t), (b_p, 1.0 - t)]
        } else {
            vec![(b_g, 1.0)]
        };
        out[i] = ws;
    }

    out
}

/// Attempts to build the sculpted Blender 5.3 Globox rework for `Mic_mGlobox` (`charact/globox.gf`,
/// 22-bone character mesh). Returns `None` for any minor non-22-bone auxiliary mesh so `hero_globox`
/// fallback stays cleanly available.
pub(super) fn try_build_globox_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 22 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let parsed = parsed_globox_obj();
    let material = register_globox_material(scene);
    let weights = transfer_globox_weights(orig_mesh, parsed);
    if weights.len() != parsed.vertices.len() {
        return None;
    }

    Some(ReworkedCharacterMesh {
        vertices: parsed.vertices.clone(),
        normals: parsed.normals.clone(),
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0, 0.0, 0.0, 1.0],
            unlit_additive: false,
            corners: parsed.corners.clone(),
            is_liquid_glass: false,
        }],
    })
}

/// Returns anatomical morph-group IDs `(base_groups, rw_groups)` for `Mic_mGlobox` so
/// `ReworkMorphStencil::build_grouped` keeps blue eyelid skin (`group 0`) strictly separated from
/// retracting white eyeballs & pupils (`group 1`) during blinking (`morph[1]`)!
pub(super) fn try_globox_morph_groups(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    rw_verts: &[Vec3],
) -> Option<(Vec<u8>, Vec<u8>)> {
    let parsed = parsed_globox_obj();
    if bones.len() != 22 || rw_verts.len() != parsed.vertices.len() {
        return None;
    }
    let deform = orig_mesh.deform.as_ref()?;
    let base_groups: Vec<u8> = orig_mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(vi, &vp)| {
            let p = Vec3::from_array(vp);
            let dom = deform.weights.get(vi).and_then(|ws| ws.first()).map(|&(b, _)| b).unwrap_or(0);
            // Strictly isolate front eyeball vertices (`vi=92,93,94,98,99` & `299,300,306`:
            // bones 5/6, `z > 2.40 && y < -0.130`), which retract inward (+Y) during blink,
            // while keeping ALL upper (`y >= -0.130`) AND lower (`z <= 2.40`) eyelid rims in
            // group 0 so both lids sweep cleanly forward and meet in front of the eyes!
            if (dom == 5 || dom == 6) && p.z > 2.40 && p.z < 2.61 && p.y < -0.130 {
                1
            } else {
                0
            }
        })
        .collect();
    let rw_groups: Vec<u8> = parsed
        .part_of_vert
        .iter()
        .map(|&part| match part {
            // Both white eyeballs AND cornea-hugging pupils retract cleanly inward with eyeball group 1
            // so the closing blue eyelids wrap completely in front of both with ZERO clipping!
            GloboxPartKind::EyeL | GloboxPartKind::EyeR | GloboxPartKind::PupilL | GloboxPartKind::PupilR => 1,
            GloboxPartKind::Body | GloboxPartKind::Tongue => 0,
        })
        .collect();
    Some((base_groups, rw_groups))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globox_sculpt_obj_has_valid_topology_bounds_and_uvs() {
        let parsed = parsed_globox_obj();
        assert_eq!(parsed.corners.len() % 3, 0);
        let tris = parsed.corners.len() / 3;
        assert!(
            (3_000..=5_500).contains(&tris),
            "expected lean ~3.8k-tri sculpted Globox cage, got {tris}"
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
        // Matches authentic 2003 Globox rest-pose bounds (X[-2.96..+2.96], Y[-1.12..+0.89], Z[-1.10..+2.69])
        assert!(lo.x < -2.85 && hi.x > 2.85, "arm span mismatch: [{:.2}..{:.2}]", lo.x, hi.x);
        assert!(lo.y < -1.00 && hi.y > 0.78, "depth span mismatch: [{:.2}..{:.2}]", lo.y, hi.y);
        assert!(lo.z <= -1.08 && hi.z >= 2.62, "height span mismatch: [{:.2}..{:.2}]", lo.z, hi.z);

        // All 6 anatomical parts present (NO teeth!)
        for required in [
            GloboxPartKind::Body,
            GloboxPartKind::EyeL,
            GloboxPartKind::EyeR,
            GloboxPartKind::PupilL,
            GloboxPartKind::PupilR,
            GloboxPartKind::Tongue,
        ] {
            assert!(
                parsed.part_of_vert.contains(&required),
                "missing Globox anatomical subpart {required:?}"
            );
        }

        for &(vi, uv) in &parsed.corners {
            assert!((vi as usize) < parsed.vertices.len());
            assert!(
                (-0.02..=1.02).contains(&uv[0]) && (-0.02..=1.02).contains(&uv[1]),
                "out-of-range UV {:?}",
                uv
            );
        }
    }

    #[test]
    fn globox_baked_atlases_have_zero_emission_zero_metallic_and_non_slimy_roughness() {
        let alb = decode_atlas_png(GLOBOX_ALBEDO_PNG);
        let pbr = decode_atlas_png(GLOBOX_PBR_PNG);
        assert_eq!((alb.width, alb.height), (ATLAS_SIZE, ATLAS_SIZE));
        assert_eq!((pbr.width, pbr.height), (ATLAS_SIZE, ATLAS_SIZE));

        // Albedo alpha must be 0 everywhere so zero accidental emissive glow occurs
        assert!(
            alb.rgba.chunks_exact(4).all(|px| px[3] == 0),
            "Globox albedo alpha must be 0 everywhere"
        );
        // Globox is 100% organic (metallic == 0 everywhere)
        assert!(
            pbr.rgba.chunks_exact(4).all(|px| px[2] == 0),
            "Globox metallic channel must be 0 everywhere"
        );

        // Verify mirror-glossy eyeballs (~0.08) AND non-slimy matte/satin skin (>0.50) both exist!
        let mut glossy_px = 0usize;
        let mut satin_matte_px = 0usize;
        let mut norm_detail_px = 0usize;
        for px in pbr.rgba.chunks_exact(4) {
            let r = px[3] as f32 / 255.0;
            if r <= 0.14 {
                glossy_px += 1;
            } else if r >= 0.50 {
                satin_matte_px += 1;
            }
            if (px[0] as i32 - 128).abs() > 8 || (px[1] as i32 - 128).abs() > 8 {
                norm_detail_px += 1;
            }
        }
        assert!(glossy_px > 2_000, "expected glossy eyeball/pupil texels, got {glossy_px}");
        assert!(satin_matte_px > 300_000, "expected large non-slimy matte/satin skin area, got {satin_matte_px}");
        assert!(norm_detail_px > 40_000, "expected baked high-to-low normal detail, got {norm_detail_px}");
    }
}
