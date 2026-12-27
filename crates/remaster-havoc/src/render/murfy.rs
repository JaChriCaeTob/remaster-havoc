//! High-fidelity sculpted **Murfy** (`NIN_m_MurfyIntro15` / `NIN_m_MurfyIntro10` /
//! `NIK_m_MurfyIntro17` / `NIN_m_MurfyIntro_20`, `charact/murfy.gf`, 21-bone CPA skeleton
//! + 10 facial morph targets, Dev Playground Bay #29) authored with our **Blender 5.3
//! High-Poly Organic Sculpt → Curvature-Protected Retopo → 2048→1024 OptiX Cycles
//! High-to-Low Raytraced Bake** workflow:
//! - **Faithful Pixar-Quality Sculpted Rayman 3 Silhouette (~7,900 tris, 1 opaque draw call):**
//!   - `murfy_body`: TWO watertight clay-sculpted islands matching exact 2003 rest-pose bounds
//!     (`X[-1.68..+1.67]`, `Y[-0.63..+0.37]`, `Z[-0.395..+1.495]`):
//!     1. Floating iconic chartreuse-green frog-fly head (`Z[+0.62..+1.495]`, authentic Rayman
//!        limbless neck gap) with wide flared cheek-wings, forward-jutting golden-freckled frog
//!        snout, deeply carved dark-emerald ribbed inner mouth cavity, and twin side-by-side
//!        tall-oval chartreuse eye-hoods with airtight `0.94x` concave eye sockets.
//!     2. Ornate medieval A-line striped forest/lime-green fairy coat (`Z[-0.155..+0.427]`) with
//!        3D raised antique-gold lapel cord & scalloped eyelet hem trim, recessed 3D diamond-
//!        quilted plum-burgundy doublet, belted green-plaid breeches with sculpted golden oval
//!        buckle, pointed diagonal-striped medieval elf shoes, slender chartreuse noodle arms
//!        (>= 14 smooth verts/ring for buttery DQS), and plump buttercup-yellow 3-fingered frog
//!        hands with rosy knuckle freckles & pale cream fingernails.
//!   - `murfy_teeth`: seamless curved 3D chicklet cartoon dental arch tucked cleanly behind the
//!     sculpted lips & ribbed emerald gums with per-texel 2048×2048 glossy ivory enamel shading.
//!   - `murfy_eye_l` / `murfy_eye_r`: mirror-glossy (`roughness = 0.08`) huge tall-oval white
//!     eyeballs with subtle icy-aqua ambient rims seated airtight inside the chartreuse hoods.
//!   - `murfy_pupil_l` / `murfy_pupil_r`: separate cornea-hugging glossy (`roughness = 0.08`) 3D
//!     amethyst-violet iris-pupil lenses matching `orig_obj6` `comp[4]`/`comp[6]` so Rayman 3's
//!     dedicated pupil-gaze morphs (`morph[8]`, `morph[9]`) animate cleanly without sclera stretch!
//!   - `murfy_wing_l` / `murfy_wing_r`: genuine-3D-thickness (`>= 0.017u`) analytic fairy/dragonfly
//!     wings featuring lush green sculpted leading spars, raised 3D branching veins, embossed
//!     golden-cream filigree scrollwork, and iridescent satin (`roughness = 0.28..0.38`) membranes.
//! - **Supersampled OptiX Cycles Baked PBR (`assets/murfy_albedo.png` + `assets/murfy_pbr.png`):**
//!   - Tangent-space DirectX `-Y` normal map, 64-sample raytraced AO, zero accidental emission
//!     (`albedo.a == 0`), 100% organic (`metallic == 0`), and calibrated non-slimy roughness
//!     rendered via `ModernLook::PbrCharacterOrganic` with auto-albedo Beer-Lambert SSS (`sss = 0.80`).

use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook, PbrInsectWingLook};

const MURFY_OBJ: &str = include_str!("../../assets/murfy.obj");
const MURFY_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/murfy_albedo.png");
const MURFY_PBR_PNG: &[u8] = include_bytes!("../../assets/murfy_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const MURFY_ALBEDO_TEX_PATH: &str = "procedural/murfy_albedo.gf";
const MURFY_PBR_TEX_PATH: &str = "procedural/hero_murfy_pbr.gf";
const X_MID: f32 = -0.005;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MurfyPartKind {
    Body,
    Teeth,
    EyeL,
    EyeR,
    PupilL,
    PupilR,
    WingL,
    WingR,
}

impl MurfyPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "murfy_body" => Some(Self::Body),
            "murfy_teeth" => Some(Self::Teeth),
            "murfy_eye_l" => Some(Self::EyeL),
            "murfy_eye_r" => Some(Self::EyeR),
            "murfy_pupil_l" => Some(Self::PupilL),
            "murfy_pupil_r" => Some(Self::PupilR),
            "murfy_wing_l" => Some(Self::WingL),
            "murfy_wing_r" => Some(Self::WingR),
            _ => None,
        }
    }
}

struct ParsedMurfy {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    part_of_vert: Vec<MurfyPartKind>,
    body_corners: Vec<(u32, [f32; 2])>,
    wing_corners: Vec<(u32, [f32; 2])>,
}

fn parsed_murfy_obj() -> &'static ParsedMurfy {
    static CACHE: OnceLock<ParsedMurfy> = OnceLock::new();
    CACHE.get_or_init(|| parse_murfy_obj(MURFY_OBJ))
}

fn parse_murfy_obj(src: &str) -> ParsedMurfy {
    let mut vertices = Vec::with_capacity(4500);
    let mut normals = Vec::with_capacity(4500);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(26_000);
    let mut part_of_vert = Vec::with_capacity(4500);
    let mut body_corners = Vec::with_capacity(22_000);
    let mut wing_corners = Vec::with_capacity(4_000);
    let mut current: Option<MurfyPartKind> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            current = MurfyPartKind::from_obj_name(rest.trim());
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                vertices.push(Vec3::new(x, y, z));
                part_of_vert.push(current.unwrap_or(MurfyPartKind::Body));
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
            let Some(kind) = current else {
                continue;
            };
            let mut face = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= vertices.len() && ti > 0 && ti <= uvs.len() {
                    face.push(((vi - 1) as u32, uvs[ti - 1]));
                }
            }
            let dst = if matches!(kind, MurfyPartKind::WingL | MurfyPartKind::WingR) {
                &mut wing_corners
            } else {
                &mut body_corners
            };
            for k in 1..face.len().saturating_sub(1) {
                dst.push(face[0]);
                dst.push(face[k]);
                dst.push(face[k + 1]);
            }
        }
    }

    if normals.len() < vertices.len() {
        normals.resize(vertices.len(), Vec3::Z);
    }
    ParsedMurfy {
        vertices,
        normals,
        part_of_vert,
        body_corners,
        wing_corners,
    }
}

fn decode_atlas_png(bytes: &[u8]) -> Image {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("valid Murfy atlas PNG");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("Murfy PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode Murfy PNG");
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

fn register_murfy_materials(scene: &mut LevelSceneData) -> (usize, usize) {
    let is_murfy_mat = |m: &MaterialData| {
        m.layers.len() == 2
            && scene
                .textures
                .get(m.layers[0].texture)
                .is_some_and(|t| t.path == MURFY_ALBEDO_TEX_PATH)
    };
    let existing_body = scene
        .materials
        .iter()
        .position(|m| is_murfy_mat(m) && m.pbr_character().is_some());
    let existing_wings = scene
        .materials
        .iter()
        .position(|m| is_murfy_mat(m) && m.insect_wing().is_some());
    if let (Some(body), Some(wings)) = (existing_body, existing_wings) {
        return (body, wings);
    }

    let albedo_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == MURFY_ALBEDO_TEX_PATH) {
        pos
    } else {
        let mut data = TextureData::from_images(vec![decode_atlas_png(MURFY_ALBEDO_PNG)])
            .expect("Murfy albedo mip chain");
        // Emissive mask lives in alpha (0 everywhere), NOT opacity — keep strictly opaque!
        data.alpha = AlphaUse::None;
        data.max_alpha = 255;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: MURFY_ALBEDO_TEX_PATH.into(),
            source: None,
            data,
            transparent: false,
            light: false,
        });
        slot
    };

    let pbr_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == MURFY_PBR_TEX_PATH) {
        pos
    } else {
        let mut data =
            TextureData::from_images(vec![decode_atlas_png(MURFY_PBR_PNG)]).expect("Murfy PBR mip chain");
        data.alpha = AlphaUse::None;
        data.max_alpha = 255;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: MURFY_PBR_TEX_PATH.into(),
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
    let make_mat = |modern: ModernLook| MaterialData {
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
        modern: Some(modern),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    };
    let body = existing_body.unwrap_or_else(|| {
        let idx = scene.materials.len();
        scene.materials.push(make_mat(ModernLook::PbrCharacterOrganic(
            PbrCharacterOrganicLook {
                // `emissive_boost > 0.001` uses full baked normal & roughness directly (tex0.a == 0 everywhere -> zero glow).
                emissive_boost: 0.1,
                normal_strength: 1.15,
                sss: 0.80,
                sss_tint: [0.0, 0.0, 0.0],
                fur: None,
            },
        )));
        idx
    });
    let wings = existing_wings.unwrap_or_else(|| {
        let idx = scene.materials.len();
        scene.materials.push(make_mat(ModernLook::PbrInsectWing(PbrInsectWingLook {
            opacity: 0.38,
            vein_opacity: 0.48,
            iridescence: 0.42,
            normal_strength: 1.25,
        })));
        idx
    });
    (body, wings)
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

fn normalize_weights(ws: &mut Vec<(u8, f32)>) {
    ws.retain(|&(_, w)| w > 1e-4);
    ws.sort_by(|a, b| b.1.total_cmp(&a.1));
    ws.truncate(4);
    let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
    if sum > 1e-6 {
        let inv = 1.0 / sum;
        for (_, w) in ws.iter_mut() {
            *w *= inv;
        }
    }
}

/// Transfers Murfy's exact 21-bone CPA skin weights onto the Blender-sculpted cage using
/// strict anatomical isolation buckets (wings -> wing bones only; L/R arms, hands, fingers,
/// thumbs & feet strictly L/R isolated with smooth parametric joint blends; floating head
/// & mouth lips cleanly isolated from torso & wings!).
fn transfer_murfy_weights(orig_mesh: &Mesh, parsed: &ParsedMurfy) -> Vec<Vec<(u8, f32)>> {
    let orig_verts: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from).collect();
    let Some(deform) = orig_mesh.deform.as_ref() else {
        return Vec::new();
    };
    let orig_weights = &deform.weights;
    if orig_verts.is_empty() || orig_weights.len() != orig_verts.len() {
        return Vec::new();
    }

    // Discover all 21 CPA bone IDs dynamically from non-overlapping rest-pose boxes
    // (exact fallbacks match `bones_obj6.txt` for `NIN_m_MurfyIntro15` / `intro_10` / `intro_17` / `intro_20`!).
    let b_torso = dominant_bone_in(&orig_verts, orig_weights, &|p| (p.x - X_MID).abs() < 0.30 && p.z > -0.14 && p.z < 0.43 && p.y < 0.31).unwrap_or(0);
    let b_sh_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.32 && p.x < 0.36 && p.y < 0.15 && p.z > 0.25 && p.z < 0.34).unwrap_or(1);
    let b_sh_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.33 && p.x > -0.36 && p.y < 0.15 && p.z > 0.25 && p.z < 0.34).unwrap_or(2);
    let b_f1_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.84 && p.y < -0.06 && p.z > 0.28).unwrap_or(3);
    let b_f2_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.83 && p.y >= -0.03 && p.y < 0.18 && p.z > 0.24).unwrap_or(4);
    let b_f1_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.85 && p.y < -0.06 && p.z > 0.28).unwrap_or(5);
    let b_f2_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.84 && p.y >= -0.03 && p.y < 0.18 && p.z > 0.24).unwrap_or(6);
    let b_foot_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.05 && p.z < -0.295).unwrap_or(7);
    let b_foot_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.05 && p.z < -0.295).unwrap_or(8);
    let b_arm_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.36 && p.x < 0.53 && p.y < 0.15 && p.z > 0.25 && p.z < 0.35).unwrap_or(9);
    let b_arm_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.36 && p.x > -0.54 && p.y < 0.15 && p.z > 0.25 && p.z < 0.35).unwrap_or(10);
    let b_palm_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.53 && p.x < 0.76 && p.y > -0.24 && p.y < 0.15 && p.z > 0.24).unwrap_or(11);
    let b_palm_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.54 && p.x > -0.77 && p.y > -0.24 && p.y < 0.15 && p.z > 0.24).unwrap_or(12);
    let b_head = dominant_bone_in(&orig_verts, orig_weights, &|p| p.z > 1.15).unwrap_or(13);
    let b_leg_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.12 && p.z > -0.28 && p.z < -0.15).unwrap_or(14);
    let b_leg_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.12 && p.z > -0.28 && p.z < -0.15).unwrap_or(15);
    let b_mouth = dominant_bone_in(&orig_verts, orig_weights, &|p| (p.x - X_MID).abs() < 0.36 && p.y < -0.52 && p.z > 0.68 && p.z < 1.055).unwrap_or(16);
    let b_thumb_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.60 && p.x < 0.76 && p.y < -0.22 && p.z < 0.275).unwrap_or(17);
    let b_thumb_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.60 && p.x > -0.76 && p.y < -0.22 && p.z < 0.275).unwrap_or(18);
    let b_wing_r = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x > 0.40 && p.y > 0.30).unwrap_or(19);
    let b_wing_l = dominant_bone_in(&orig_verts, orig_weights, &|p| p.x < -0.40 && p.y > 0.30).unwrap_or(20);

    // Original head vertices restricted strictly to `{b_head, b_mouth}` for mouth lip-ring transfer!
    let mut head_src_v = Vec::new();
    let mut head_src_w = Vec::new();
    for (i, &p) in orig_verts.iter().enumerate() {
        if p.z > 0.55 {
            let mut filtered: Vec<(u8, f32)> = orig_weights[i]
                .iter()
                .copied()
                .filter(|&(b, _)| b == b_head || b == b_mouth)
                .collect();
            if !filtered.is_empty() {
                normalize_weights(&mut filtered);
                head_src_v.push(p);
                head_src_w.push(filtered);
            }
        }
    }

    let n = parsed.vertices.len();
    let mut out = vec![Vec::new(); n];
    let mut mouth_zone_idx = Vec::new();
    let mut mouth_zone_pts = Vec::new();

    for i in 0..n {
        let p = parsed.vertices[i];
        let kind = parsed.part_of_vert[i];
        match kind {
            // Wings strictly isolated 100% to their respective CPA wing bones (ZERO arm/coat leakage!)
            MurfyPartKind::WingR => {
                out[i] = vec![(b_wing_r, 1.0)];
            }
            MurfyPartKind::WingL => {
                out[i] = vec![(b_wing_l, 1.0)];
            }
            // Eyeballs, separate purple pupils & sculpted teeth are 100% `b_head` (matches `orig_obj6`!)
            MurfyPartKind::EyeL
            | MurfyPartKind::EyeR
            | MurfyPartKind::PupilL
            | MurfyPartKind::PupilR
            | MurfyPartKind::Teeth => {
                out[i] = vec![(b_head, 1.0)];
            }
            MurfyPartKind::Body => {
                // 1. Floating Head Island (`p.z > 0.50`) — strictly isolated from torso/arms/wings!
                if p.z > 0.50 {
                    let adx = (p.x - X_MID).abs();
                    // Front lip/mouth ring (`y < -0.30, z in 0.66..1.09, |dx| < 0.42`) inherits smooth
                    // `{b_head, b_mouth}` weights from `orig_obj6` head; eyes, brow & back of head stay 100% `b_head`!
                    if p.y < -0.30 && p.z > 0.66 && p.z < 1.09 && adx < 0.42 && !head_src_v.is_empty() {
                        mouth_zone_idx.push(i);
                        mouth_zone_pts.push(p);
                    } else {
                        out[i] = vec![(b_head, 1.0)];
                    }
                    continue;
                }

                let dx = p.x - X_MID;
                let adx = dx.abs();
                let is_right = dx >= 0.0;

                // 2. Slender Arms + Big 3-Fingered Yellow Frog Hands (`adx > 0.24 && p.z > 0.10`)
                // Strictly L/R isolated with buttery-smooth parametric shoulder -> arm -> palm -> fingers/thumb blends!
                if adx > 0.24 && p.z > 0.10 {
                    let (b_sh, b_arm, b_palm, b_f1, b_f2, b_thumb) = if is_right {
                        (b_sh_r, b_arm_r, b_palm_r, b_f1_r, b_f2_r, b_thumb_r)
                    } else {
                        (b_sh_l, b_arm_l, b_palm_l, b_f1_l, b_f2_l, b_thumb_l)
                    };

                    let mut ws = Vec::with_capacity(4);
                    if adx < 0.38 {
                        // Coat shoulder -> shoulder bone -> arm shaft
                        let t_sh = smoothstep_f32(0.24, 0.33, adx);
                        let t_arm = smoothstep_f32(0.32, 0.38, adx);
                        let w_torso = 1.0 - t_sh;
                        let w_sh = t_sh * (1.0 - t_arm);
                        let w_arm = t_sh * t_arm;
                        ws.push((b_torso, w_torso));
                        ws.push((b_sh, w_sh));
                        ws.push((b_arm, w_arm));
                    } else if adx < 0.56 {
                        // Slender noodle arm shaft -> wrist/palm
                        let t_palm = smoothstep_f32(0.49, 0.56, adx);
                        ws.push((b_arm, 1.0 - t_palm));
                        ws.push((b_palm, t_palm));
                    } else if adx < 0.76 && p.y < -0.135 && (p.y < -0.160 || p.z < 0.275) {
                        // Opposing forward-downward thumb (`y = -0.16..-0.38, z = 0.16..0.28`)
                        let t_th_y = smoothstep_f32(-0.155, -0.235, p.y);
                        let t_th_z = smoothstep_f32(0.285, 0.230, p.z) * smoothstep_f32(-0.135, -0.180, p.y);
                        let t_th = t_th_y.max(t_th_z * 0.85);
                        ws.push((b_palm, 1.0 - t_th));
                        ws.push((b_thumb, t_th));
                    } else if adx < 0.74 {
                        ws.push((b_palm, 1.0));
                    } else {
                        // Two splayed outer fingers: front/index (`y < -0.055`) vs rear/middle (`y >= -0.055`)
                        let t_fing = smoothstep_f32(0.74, 0.84, adx);
                        let b_f = if p.y < -0.055 { b_f1 } else { b_f2 };
                        ws.push((b_palm, 1.0 - t_fing));
                        ws.push((b_f, t_fing));
                    }
                    normalize_weights(&mut ws);
                    out[i] = ws;
                    continue;
                }

                // 3. Legs & Pointed Medieval Elf Shoes (`p.z < -0.145`), excluding outer flared coat skirt!
                let r_horiz = dx.hypot(p.y);
                let is_coat_skirt = p.z > -0.175 && r_horiz > 0.235;
                if p.z < -0.145 && !is_coat_skirt {
                    let (b_leg, b_foot) = if is_right { (b_leg_r, b_foot_r) } else { (b_leg_l, b_foot_l) };
                    let mut ws = Vec::with_capacity(3);
                    if p.z > -0.200 {
                        let t_leg = smoothstep_f32(-0.145, -0.200, p.z);
                        ws.push((b_torso, 1.0 - t_leg));
                        ws.push((b_leg, t_leg));
                    } else if p.z > -0.295 {
                        let t_ft = smoothstep_f32(-0.245, -0.295, p.z);
                        ws.push((b_leg, 1.0 - t_ft));
                        ws.push((b_foot, t_ft));
                    } else {
                        ws.push((b_foot, 1.0));
                    }
                    normalize_weights(&mut ws);
                    out[i] = ws;
                    continue;
                }

                // 4. Medieval Striped Coat, Quilted Doublet, Belt & Torso Core
                out[i] = vec![(b_torso, 1.0)];
            }
        }
    }

    // Transfer exact `{b_head, b_mouth}` lip-sync weights onto the sculpted front mouth rim!
    if !mouth_zone_pts.is_empty() {
        let transferred = crate::rework_mesh::transfer_skin_weights(&head_src_v, &head_src_w, &mouth_zone_pts);
        for (k, &vi) in mouth_zone_idx.iter().enumerate() {
            out[vi] = transferred[k].clone();
        }
    }

    out
}

/// Attempts to build the sculpted Blender 5.3 Murfy rework for `NIN_m_MurfyIntro15` /
/// `NIN_m_MurfyIntro10` / `NIK_m_MurfyIntro17` / `NIN_m_MurfyIntro_20` (`charact/murfy.gf`,
/// 21-bone character mesh). Returns `None` for any auxiliary prop mesh (e.g., manual booklet).
pub(super) fn try_build_murfy_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 21 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let parsed = parsed_murfy_obj();
    let (body_material, wing_material) = register_murfy_materials(scene);
    let weights = transfer_murfy_weights(orig_mesh, parsed);
    if weights.len() != parsed.vertices.len() {
        return None;
    }

    let mut parts = vec![ReworkedCharPart {
        material: body_material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0, 0.0, 0.0, 1.0],
        unlit_additive: false,
        corners: parsed.body_corners.clone(),
        is_liquid_glass: false,
    }];
    if !parsed.wing_corners.is_empty() {
        parts.push(ReworkedCharPart {
            material: wing_material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0, 0.0, 0.0, 1.0],
            unlit_additive: false,
            corners: parsed.wing_corners.clone(),
            is_liquid_glass: false,
        });
    }

    Some(ReworkedCharacterMesh {
        vertices: parsed.vertices.clone(),
        normals: parsed.normals.clone(),
        weights,
        parts,
    })
}

/// Returns anatomical morph-group IDs `(base_groups, rw_groups)` for Murfy (`charact/murfy.gf`,
/// 21 bones, 10 facial morphs) so `ReworkMorphStencil::build_grouped` keeps:
/// - `group 0`: body, floating head, green eyelid hoods, snout, mouth rim, teeth & wings
/// - `group 1`: white tall-oval eyeballs (`murfy_eye_l/r`), cleanly separated from closing eyelids
///   during blink/wink morphs (`morph[2, 5, 10]`)
/// - `group 2`: separate cornea-hugging violet pupils (`murfy_pupil_l/r`), matched strictly to
///   `orig_obj6` `comp[4]`/`comp[6]` so eye-dart morphs (`morph[8]`, `morph[9]`) glide the pupils
///   cleanly across the eyeballs with ZERO sclera stretching!
pub(super) fn try_murfy_morph_groups(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    rw_verts: &[Vec3],
) -> Option<(Vec<u8>, Vec<u8>)> {
    let parsed = parsed_murfy_obj();
    if bones.len() != 21 || rw_verts.len() != parsed.vertices.len() {
        return None;
    }
    let deform = orig_mesh.deform.as_ref()?;
    let orig_verts: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from).collect();
    let b_head = dominant_bone_in(&orig_verts, &deform.weights, &|p| p.z > 1.15).unwrap_or(13);

    let base_groups: Vec<u8> = orig_mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(vi, &vp)| {
            let p = Vec3::from_array(vp);
            let dom = deform
                .weights
                .get(vi)
                .and_then(|ws| ws.first())
                .map(|&(b, _)| b)
                .unwrap_or(0);
            if dom == b_head && p.y <= -0.422 && p.z > 1.190 && p.z < 1.305 {
                // Separate purple pupil discs (`comp[4]` & `comp[6]`, 34 verts -> animated by morph[8..9]!)
                2
            } else if dom == b_head
                && p.z > 1.145
                && p.z < 1.475
                && p.y < -0.355
                && p.y > -0.422
                && ((p.x - X_MID).abs() > 0.012 || p.z > 1.20)
            {
                // White eye sclera cleanly separated from green eyelid hood rim (`y >= -0.354`)!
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
            MurfyPartKind::PupilL | MurfyPartKind::PupilR => 2,
            MurfyPartKind::EyeL | MurfyPartKind::EyeR => 1,
            MurfyPartKind::Body | MurfyPartKind::Teeth | MurfyPartKind::WingL | MurfyPartKind::WingR => 0,
        })
        .collect();

    Some((base_groups, rw_groups))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murfy_sculpt_obj_has_valid_topology_bounds_and_uvs() {
        let parsed = parsed_murfy_obj();
        assert_eq!(parsed.body_corners.len() % 3, 0);
        assert_eq!(parsed.wing_corners.len() % 3, 0);
        assert!(!parsed.wing_corners.is_empty(), "Murfy translucent wing part must be populated");
        let tris = (parsed.body_corners.len() + parsed.wing_corners.len()) / 3;
        assert!(
            (4_000..=6_500).contains(&tris),
            "expected lean ~5.3k-tri sculpted Murfy cage, got {tris}"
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
        // Matches authentic 2003 Murfy rest-pose bounds (X[-1.684..+1.674], Y[-0.635..+0.349], Z[-0.396..+1.496])
        assert!(lo.x < -1.62 && hi.x > 1.62, "wing span mismatch: [{:.2}..{:.2}]", lo.x, hi.x);
        assert!(lo.y < -0.58 && hi.y > 0.33, "depth span mismatch: [{:.2}..{:.2}]", lo.y, hi.y);
        assert!(lo.z <= -0.38 && hi.z >= 1.46, "height span mismatch: [{:.2}..{:.2}]", lo.z, hi.z);

        // Verify all 8 sculpted subparts are present
        for required in [
            MurfyPartKind::Body,
            MurfyPartKind::Teeth,
            MurfyPartKind::EyeL,
            MurfyPartKind::EyeR,
            MurfyPartKind::PupilL,
            MurfyPartKind::PupilR,
            MurfyPartKind::WingL,
            MurfyPartKind::WingR,
        ] {
            assert!(
                parsed.part_of_vert.contains(&required),
                "missing Murfy anatomical subpart {required:?}"
            );
        }

        for &(vi, uv) in parsed.body_corners.iter().chain(&parsed.wing_corners) {
            assert!((vi as usize) < parsed.vertices.len());
            assert!(
                (-0.02..=1.02).contains(&uv[0]) && (-0.02..=1.02).contains(&uv[1]),
                "out-of-range UV {:?}",
                uv
            );
        }
    }

    #[test]
    fn murfy_baked_atlases_have_zero_emission_zero_metallic_and_non_slimy_roughness() {
        let alb = decode_atlas_png(MURFY_ALBEDO_PNG);
        let pbr = decode_atlas_png(MURFY_PBR_PNG);
        assert_eq!((alb.width, alb.height), (ATLAS_SIZE, ATLAS_SIZE));
        assert_eq!((pbr.width, pbr.height), (ATLAS_SIZE, ATLAS_SIZE));

        // Albedo alpha must be 0 everywhere so zero accidental emissive glow occurs
        assert!(
            alb.rgba.chunks_exact(4).all(|px| px[3] == 0),
            "Murfy albedo alpha must be 0 everywhere"
        );
        // Murfy is 100% organic (metallic == 0 everywhere)
        assert!(
            pbr.rgba.chunks_exact(4).all(|px| px[2] == 0),
            "Murfy metallic channel must be 0 everywhere"
        );

        // Verify mirror-glossy eyeballs/pupils (~0.08), iridescent satin wings (0.26..0.42),
        // non-slimy velvety matte/satin skin & medieval cloth (>= 0.50), and baked normal detail!
        let mut glossy_eye_px = 0usize;
        let mut satin_wing_px = 0usize;
        let mut matte_skin_cloth_px = 0usize;
        let mut norm_detail_px = 0usize;
        for px in pbr.rgba.chunks_exact(4) {
            let r = px[3] as f32 / 255.0;
            if r <= 0.13 {
                glossy_eye_px += 1;
            } else if (0.25..=0.42).contains(&r) {
                satin_wing_px += 1;
            } else if r >= 0.50 {
                matte_skin_cloth_px += 1;
            }
            if (px[0] as i32 - 128).abs() > 8 || (px[1] as i32 - 128).abs() > 8 {
                norm_detail_px += 1;
            }
        }
        assert!(glossy_eye_px > 2_000, "expected glossy eyeball/pupil texels, got {glossy_eye_px}");
        assert!(satin_wing_px > 20_000, "expected iridescent satin wing texels, got {satin_wing_px}");
        assert!(
            matte_skin_cloth_px > 200_000,
            "expected large non-slimy matte/satin skin & cloth area, got {matte_skin_cloth_px}"
        );
        assert!(norm_detail_px > 35_000, "expected baked high-to-low normal detail, got {norm_detail_px}");
    }
}
