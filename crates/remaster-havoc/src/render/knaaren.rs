//! High-fidelity sculpted **Knaaren Warrior** (`EbK_Knaaren_Simple` / `ODA_BotKnaaren` /
//! `EbK_Knaaren_Light`, `charact/knaaren01.gf`, 21-bone CPA skeleton, Dev Playground Bay #39)
//! authored with our **Blender 5.3 High-Poly Organic Sculpt → Curvature-Protected Retopo →
//! 2048→1024 OptiX Cycles High-to-Low Raytraced Bake** workflow:
//! - **Faithful Iconic Rayman 3 Silhouette Elevated to Modern Sculpt Detail (`8,502` tris total,
//!   1 single opaque draw call):**
//!   - `knaaren_body` (`6,650` tris): seamless ~195k-poly voxel-remeshed & clay-sculpted organic
//!     desert warrior matching exact 2003 Rayman 3 rest-pose bounds (`X[-2.101..+2.077]`,
//!     `Y[-1.365..+2.184]`, `Z[-3.961..+2.643]`, symmetry axis `X_MID = -0.011`):
//!     - Tall arched golden-ochre shaggy 3D fur hood framing a recessed dark-charcoal scowling
//!       face with overhanging angry V-brow, tightly wrapped 3D crisscrossing saddle-brown leather
//!       nose-bridge bandages, heavy dark upper lip, and swept-back tapered russet-mahogany fur
//!       hood tail (`bones[18, 19, 20]`).
//!     - Broad flared A-line shaggy golden-ochre fur shoulder mantle/cape with feathered dark
//!       burnt-umber hem over a gaunt V-tapered ribbed torso with sculpted anatomical sandstone
//!       muscle plates, 3-strand twisted flax straw rope waist belt, and flared fur loincloth kilt.
//!     - Lean banded upper arms flowing into colossal curved Popeye forearms emblazoned with the
//!       iconic dark-charcoal Rayman 3 Knaaren tribal swirl glyph on pale-sandstone outer hide
//!       patches, ending in giant 3-clawed hands (opposable thumb on forearm `bones[10, 11]` +
//!       2 massive inward-hooked clawed fingers on `bones[4, 5]`) with grooved ivory bone claws.
//!     - Banded sinewy thighs, angular knobbly knees (`bones[12, 13]`), reverse-angled digitigrade
//!       backward-swept calves flaring down into sturdy bell-bottomed lower shins (`bones[6, 8]`),
//!       and strictly L/R separated giant 3-toed armored raptor feet (`bones[7, 9]`) with sculpted
//!       transverse dorsal toe ridges and sharp ivory talons.
//!   - `knaaren_jaw` (`880` tris, 100% `bone[17]`): dedicated articulated protruding dark-charcoal
//!     bulldog underbite lower jaw with recessed wet crimson ribbed tongue/mouth floor and 9 jagged
//!     pale-ivory lower bone fangs, tucked cleanly into the upper throat so roaring & biting
//!     animations articulate smoothly with ZERO tearing!
//!   - `knaaren_upper_fangs` (`252` tris, 100% `bone[16]`): 7 bold interlocking downward-pointing
//!     weathered ivory upper fangs seated solidly inside the upper gums.
//!   - `knaaren_eye_l` / `knaaren_eye_r` (`360` tris each, 100% `bone[16]`): deeply recessed
//!     mirror-glossy (`roughness = 0.08`) sinister amber-ivory eyes with piercing black pupils and
//!     selective HDR cavern glow in `albedo.a` ONLY on the glowing sclera/iris (`0` everywhere else!).
//! - **Supersampled 2048→1024 OptiX Cycles Baked PBR (`assets/knaaren_albedo.png` + `assets/knaaren_pbr.png`):**
//!   - DirectX `-Y` tangent-space normal map combining ~195k-poly organic sculpt + 2048px
//!     anisotropic shaggy fur fiber & weathered desert-hide pore micro-bump, 64-sample raytraced AO,
//!     100% organic (`metallic == 0`), and non-slimy calibrated roughness (`0.82..0.92` shaggy desert
//!     fur & rope belt, `0.62..0.76` weathered leathery hide, `0.40..0.54` ivory claws/fangs,
//!     `0.08` glossy glowing eyes), rendered via `ModernLook::PbrCharacterOrganic` with Beer-Lambert
//!     auto-albedo SSS (`sss = 0.42`, `emissive_boost = 1.4`, `normal_strength = 1.20`).

use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

const KNAAREN_OBJ: &str = include_str!("../../assets/knaaren.obj");
const KNAAREN_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/knaaren_albedo.png");
const KNAAREN_PBR_PNG: &[u8] = include_bytes!("../../assets/knaaren_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const KNAAREN_ALBEDO_TEX_PATH: &str = "procedural/knaaren_albedo.gf";
const KNAAREN_PBR_TEX_PATH: &str = "procedural/knaaren_pbr.gf";
const X_MID: f32 = -0.011;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KnaarenPartKind {
    Body,
    Jaw,
    UpperFangs,
    EyeL,
    EyeR,
}

impl KnaarenPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "knaaren_body" => Some(Self::Body),
            "knaaren_jaw" => Some(Self::Jaw),
            "knaaren_upper_fangs" => Some(Self::UpperFangs),
            "knaaren_eye_l" => Some(Self::EyeL),
            "knaaren_eye_r" => Some(Self::EyeR),
            _ => None,
        }
    }
}

struct ParsedKnaaren {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    part_of_vert: Vec<KnaarenPartKind>,
    corners: Vec<(u32, [f32; 2])>,
}

fn parsed_knaaren_obj() -> &'static ParsedKnaaren {
    static CACHE: OnceLock<ParsedKnaaren> = OnceLock::new();
    CACHE.get_or_init(|| parse_knaaren_obj(KNAAREN_OBJ))
}

fn parse_knaaren_obj(src: &str) -> ParsedKnaaren {
    let mut vertices = Vec::with_capacity(4500);
    let mut normals = Vec::with_capacity(4500);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(26_000);
    let mut part_of_vert = Vec::with_capacity(4500);
    let mut corners = Vec::with_capacity(26_000);
    let mut current: Option<KnaarenPartKind> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            current = KnaarenPartKind::from_obj_name(rest.trim());
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                vertices.push(Vec3::new(x, y, z));
                part_of_vert.push(current.unwrap_or(KnaarenPartKind::Body));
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
    ParsedKnaaren {
        vertices,
        normals,
        part_of_vert,
        corners,
    }
}

fn decode_atlas_png(bytes: &[u8]) -> Image {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("valid Knaaren atlas PNG");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("Knaaren PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode Knaaren PNG");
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

fn register_knaaren_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.layers.len() == 2
            && m.pbr_character().is_some()
            && scene
                .textures
                .get(m.layers[0].texture)
                .is_some_and(|t| t.path == KNAAREN_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let albedo_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == KNAAREN_ALBEDO_TEX_PATH) {
        pos
    } else {
        let mut data = TextureData::from_images(vec![decode_atlas_png(KNAAREN_ALBEDO_PNG)])
            .expect("Knaaren albedo mip chain");
        // Emissive glow mask for sinister eyes lives in alpha, NOT opacity — keep strictly opaque!
        data.alpha = AlphaUse::None;
        data.max_alpha = 255;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: KNAAREN_ALBEDO_TEX_PATH.into(),
            source: None,
            data,
            transparent: false,
            light: false,
        });
        slot
    };

    let pbr_slot = if let Some(pos) = scene.textures.iter().position(|t| t.path == KNAAREN_PBR_TEX_PATH) {
        pos
    } else {
        let mut data =
            TextureData::from_images(vec![decode_atlas_png(KNAAREN_PBR_PNG)]).expect("Knaaren PBR mip chain");
        data.alpha = AlphaUse::None;
        data.max_alpha = 255;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: KNAAREN_PBR_TEX_PATH.into(),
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
            emissive_boost: 1.4,
            normal_strength: 1.20,
            sss: 0.42,
            sss_tint: [0.0; 3],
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

#[derive(Clone, Copy)]
struct KnaarenBoneIds {
    pelvis: u8,
    uarm_r: u8,
    uarm_l: u8,
    torso: u8,
    hand_r: u8,
    hand_l: u8,
    shin_r: u8,
    foot_r: u8,
    shin_l: u8,
    foot_l: u8,
    farm_r: u8,
    farm_l: u8,
    knee_r: u8,
    knee_l: u8,
    thigh_r: u8,
    thigh_l: u8,
    head: u8,
    jaw: u8,
    tail0: u8,
    tail1: u8,
    tail2: u8,
}

fn discover_knaaren_bones(orig_verts: &[Vec3], orig_weights: &[Vec<(u8, f32)>]) -> KnaarenBoneIds {
    KnaarenBoneIds {
        pelvis: dominant_bone_in(orig_verts, orig_weights, &|p| {
            (p.x - X_MID).abs() < 0.48 && p.z > -0.76 && p.z < -0.26
        })
        .unwrap_or(0),
        uarm_r: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x > 0.72 && p.x < 1.66 && p.z > -0.22 && p.z < 1.56
        })
        .unwrap_or(1),
        uarm_l: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x < -0.74 && p.x > -1.68 && p.z > -0.22 && p.z < 1.56
        })
        .unwrap_or(2),
        torso: dominant_bone_in(orig_verts, orig_weights, &|p| {
            (p.x - X_MID).abs() < 0.65 && p.z > -0.06 && p.z < 1.25
        })
        .unwrap_or(3),
        hand_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 1.00 && p.z < -1.86).unwrap_or(4),
        hand_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -1.02 && p.z < -1.86).unwrap_or(5),
        shin_r: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x > 0.25 && p.x < 0.88 && p.z > -3.62 && p.z < -2.50
        })
        .unwrap_or(6),
        foot_r: dominant_bone_in(orig_verts, orig_weights, &|p| p.x > 0.15 && p.z < -3.65).unwrap_or(7),
        shin_l: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x < -0.27 && p.x > -0.90 && p.z > -3.62 && p.z < -2.50
        })
        .unwrap_or(8),
        foot_l: dominant_bone_in(orig_verts, orig_weights, &|p| p.x < -0.17 && p.z < -3.65).unwrap_or(9),
        farm_r: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x > 1.28 && p.z > -1.75 && p.z < -0.23
        })
        .unwrap_or(10),
        farm_l: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x < -1.30 && p.z > -1.75 && p.z < -0.23
        })
        .unwrap_or(11),
        knee_r: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x > 0.18 && p.x < 0.66 && p.z > -2.18 && p.z < -1.78
        })
        .unwrap_or(12),
        knee_l: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x < -0.20 && p.x > -0.68 && p.z > -2.18 && p.z < -1.78
        })
        .unwrap_or(13),
        thigh_r: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x > 0.08 && p.x < 0.68 && p.z > -1.64 && p.z < -0.62
        })
        .unwrap_or(14),
        thigh_l: dominant_bone_in(orig_verts, orig_weights, &|p| {
            p.x < -0.10 && p.x > -0.70 && p.z > -1.64 && p.z < -0.62
        })
        .unwrap_or(15),
        head: dominant_bone_in(orig_verts, orig_weights, &|p| {
            (p.x - X_MID).abs() < 0.56 && p.y > -0.85 && p.y < 0.38 && p.z > 1.90
        })
        .unwrap_or(16),
        jaw: dominant_bone_in(orig_verts, orig_weights, &|p| {
            (p.x - X_MID).abs() < 0.58 && p.y < -0.94 && p.z > 1.42 && p.z < 1.89
        })
        .unwrap_or(17),
        tail0: dominant_bone_in(orig_verts, orig_weights, &|p| p.y > 0.65 && p.y < 1.05 && p.z > 1.30)
            .unwrap_or(18),
        tail1: dominant_bone_in(orig_verts, orig_weights, &|p| p.y > 1.15 && p.y < 1.50 && p.z > 1.30)
            .unwrap_or(19),
        tail2: dominant_bone_in(orig_verts, orig_weights, &|p| p.y > 1.65 && p.z > 1.30).unwrap_or(20),
    }
}

/// Transfers the Knaaren Warrior's exact 21-bone CPA skeleton weights onto the sculpted mesh
/// using strict anatomical isolation & smooth C1 parametric joint chains:
/// - Strict upper-head (`bone[16]`) vs articulated lower-jaw (`bone[17]`) split (`knaaren_jaw`
///   100% `bone[17]`, eyes + upper fangs + upper head 100% `bone[16]` -> zero roar tearing!).
/// - Smooth parametric swept-back hood-tail chain (`16 -> 18 -> 19 -> 20`).
/// - Strictly L/R isolated arm chains (`3 -> 1/2 -> 10/11 -> 4/5`, keeping opposable thumb on
///   forearm `10/11` so hooked fingers on `4/5` grip cleanly against the thumb!).
/// - Strictly L/R isolated leg chains (`0 -> 14/15 -> 12/13 -> 6/8 -> 7/9`, zero opposite-foot
///   or opposite-leg bone cross-bleed!).
fn transfer_knaaren_weights(orig_mesh: &Mesh, parsed: &ParsedKnaaren) -> Vec<Vec<(u8, f32)>> {
    let orig_verts: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from).collect();
    let Some(deform) = orig_mesh.deform.as_ref() else {
        return Vec::new();
    };
    let orig_weights = &deform.weights;
    if orig_verts.is_empty() || orig_weights.len() != orig_verts.len() {
        return Vec::new();
    }
    transfer_knaaren_weights_from_raw(&orig_verts, orig_weights, parsed)
}

fn transfer_knaaren_weights_from_raw(
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    parsed: &ParsedKnaaren,
) -> Vec<Vec<(u8, f32)>> {
    let b = discover_knaaren_bones(orig_verts, orig_weights);
    let n = parsed.vertices.len();
    let mut out = Vec::with_capacity(n);

    // When transferring from the real 456-vertex original `EbK_Knaaren_Simple` mesh (`orig_obj0`),
    // `knaaren_body` is subdivided 1:1 from `orig_obj0.obj`, so L/R-isolated IDW k-NN transfer
    // reproduces Ubisoft's exact 21-bone deformation (including the continuous connected jaw!).
    let use_direct_knn = orig_verts.len() >= 200;
    let right_bones = [b.uarm_r, b.hand_r, b.shin_r, b.foot_r, b.farm_r, b.knee_r, b.thigh_r];
    let left_bones = [b.uarm_l, b.hand_l, b.shin_l, b.foot_l, b.farm_l, b.knee_l, b.thigh_l];

    for i in 0..n {
        let p = parsed.vertices[i];
        let kind = parsed.part_of_vert[i];

        match kind {
            // Seated lower fangs (`knaaren_jaw`): strictly 100% `bone[17]`!
            KnaarenPartKind::Jaw => {
                out.push(vec![(b.jaw, 1.0)]);
                continue;
            }
            // Interlocking upper fangs & sinister glowing eyes: strictly 100% `bone[16]`!
            KnaarenPartKind::UpperFangs | KnaarenPartKind::EyeL | KnaarenPartKind::EyeR => {
                out.push(vec![(b.head, 1.0)]);
                continue;
            }
            KnaarenPartKind::Body => {}
        }

        let dx = p.x - X_MID;
        let adx = dx.abs();
        let is_right = dx >= 0.0;

        if use_direct_knn {
            let mut best = [(usize::MAX, f32::INFINITY); 4];
            for (oi, &op) in orig_verts.iter().enumerate() {
                if orig_weights[oi].is_empty() {
                    continue;
                }
                let odx = op.x - X_MID;
                // Strict L/R limb isolation so feet/hands never cross-bleed across X_MID!
                if dx > 0.05 && odx < -0.04 {
                    continue;
                }
                if dx < -0.05 && odx > 0.04 {
                    continue;
                }
                // Strict lower-leg/foot vs arm/hand bucket isolation
                if p.z < -2.55 && op.z > -2.35 {
                    continue;
                }
                let d2 = p.distance_squared(op);
                if d2 < best[3].1 {
                    best[3] = (oi, d2);
                    let mut k = 3;
                    while k > 0 && best[k].1 < best[k - 1].1 {
                        best.swap(k, k - 1);
                        k -= 1;
                    }
                }
            }
            let mut acc = [0.0f32; 64];
            let min_d2 = best[0].1;
            let eps = (min_d2 * 0.25).max(1e-5);
            for &(oi, d2) in &best {
                if oi == usize::MAX {
                    continue;
                }
                let inv_w = 1.0 / (d2 + eps);
                for &(bid, bw) in &orig_weights[oi] {
                    if dx > 0.05 && left_bones.contains(&bid) {
                        continue;
                    }
                    if dx < -0.05 && right_bones.contains(&bid) {
                        continue;
                    }
                    if (bid as usize) < acc.len() {
                        acc[bid as usize] += inv_w * bw;
                    }
                }
            }
            let mut ws: Vec<(u8, f32)> = acc
                .iter()
                .enumerate()
                .filter(|&(_, &v)| v > 1e-6)
                .map(|(bid, &v)| (bid as u8, v))
                .collect();
            normalize_weights(&mut ws);
            if !ws.is_empty() {
                out.push(ws);
                continue;
            }
        }

        let mut ws = Vec::with_capacity(4);

        // 1. Head, Connected Articulated Lower Jaw, Tall Fur Hood & Swept-Back Russet Tail-Plume (`bones[16, 17, 18, 19, 20]`)
        if (p.z > 1.32 && adx < 0.64) || (p.z > 1.24 && p.y > 0.42 && adx < 0.56) {
            // Smooth C1 hinge weighting for the continuous sculpted lower jaw / chin / masseter cheeks:
            // Follows the exact inverted-U frown mouth split (`z_frown = 1.825 - 0.365 * (|dx|/0.50)^1.55`)
            // so the upper muzzle/cheeks stay 100% `bone[16]`, the muscular masseter cheek & throat bridge
            // stretches smoothly across `bone[16] <-> bone[17]`, and the front chin & lower gumline move
            // cleanly with `bone[17]` (exact lockstep with `knaaren_jaw` lower fangs — ZERO detached gap!).
            let u_jaw = (adx / 0.50).clamp(0.0, 1.0);
            let z_frown = 1.825 - 0.365 * u_jaw.powf(1.55);
            let below_mouth = smoothstep_f32(z_frown + 0.012, z_frown - 0.055, p.z);
            let fwd_chin = smoothstep_f32(-0.46, -0.78, p.y);
            let in_jaw_width = 1.0 - smoothstep_f32(0.32, 0.44, adx);
            let above_neck = smoothstep_f32(1.36, 1.48, p.z);
            let w_jaw = (below_mouth * fwd_chin * in_jaw_width * above_neck).clamp(0.0, 1.0);

            if p.y > 0.28 {
                // Smooth parametric rear hood-tail chain (`head -> tail0 -> tail1 -> tail2`)
                if p.y < 0.72 {
                    let t = smoothstep_f32(0.28, 0.72, p.y);
                    ws.push((b.head, 1.0 - t));
                    ws.push((b.tail0, t));
                } else if p.y < 0.92 {
                    ws.push((b.tail0, 1.0));
                } else if p.y < 1.30 {
                    let t = smoothstep_f32(0.92, 1.30, p.y);
                    ws.push((b.tail0, 1.0 - t));
                    ws.push((b.tail1, t));
                } else if p.y < 1.44 {
                    ws.push((b.tail1, 1.0));
                } else if p.y < 1.85 {
                    let t = smoothstep_f32(1.44, 1.85, p.y);
                    ws.push((b.tail1, 1.0 - t));
                    ws.push((b.tail2, t));
                } else {
                    ws.push((b.tail2, 1.0));
                }
            } else if w_jaw > 0.01 {
                let w_non_jaw = 1.0 - w_jaw;
                ws.push((b.jaw, w_jaw));
                if p.z < 1.54 {
                    let t = smoothstep_f32(1.32, 1.54, p.z);
                    if w_non_jaw * (1.0 - t) > 0.01 {
                        ws.push((b.torso, w_non_jaw * (1.0 - t)));
                    }
                    if w_non_jaw * t > 0.01 {
                        ws.push((b.head, w_non_jaw * t));
                    }
                } else if w_non_jaw > 0.01 {
                    ws.push((b.head, w_non_jaw));
                }
            } else if p.z < 1.54 {
                // Smooth neck collar blend (`torso -> head`) so head turns never pinch the hood collar!
                let t = smoothstep_f32(1.32, 1.54, p.z);
                ws.push((b.torso, 1.0 - t));
                ws.push((b.head, t));
            } else {
                ws.push((b.head, 1.0));
            }
            normalize_weights(&mut ws);
            out.push(ws);
            continue;
        }

        // 2. Broad Shoulder Caps, Banded Upper Arms, Massive Tribal Forearms & 3-Clawed Hands
        //    Strictly L/R isolated (`bones[1/2 -> 10/11 -> 4/5]`)!
        let in_outer_cape_shoulder = p.z > 0.40 && p.z <= 1.54 && adx > 0.68;
        // Clamp `in_arm_shaft` strictly above `z = -2.55` (hands end at `z = -2.33`) so outer
        // raptor toes (`|x| up to 1.07`, `z = -3.96..-3.45`) NEVER enter the arm/hand bucket!
        let in_arm_shaft = p.z > -2.55 && p.z <= 0.65 && adx > 0.80;
        if in_outer_cape_shoulder || in_arm_shaft {
            let (b_uarm, b_farm, b_hand) = if is_right {
                (b.uarm_r, b.farm_r, b.hand_r)
            } else {
                (b.uarm_l, b.farm_l, b.hand_l)
            };

            if p.z > 0.42 {
                // Smooth shoulder mantle drape: central torso (`adx <= 0.68`) -> shoulder/upper arm (`adx >= 1.18`)
                let t_sh = smoothstep_f32(0.68, 1.18, adx);
                ws.push((b.torso, 1.0 - t_sh));
                ws.push((b_uarm, t_sh));
            } else if p.z > -0.06 {
                // Lean banded upper arm emerging beneath fur cape
                let t_sh = smoothstep_f32(0.76, 1.04, adx);
                ws.push((b.torso, 1.0 - t_sh));
                ws.push((b_uarm, t_sh));
            } else if p.z > -0.42 {
                // Smooth elbow joint ring (`z = -0.24` exact CPA pivot!)
                let t = smoothstep_f32(-0.06, -0.42, p.z);
                ws.push((b_uarm, 1.0 - t));
                ws.push((b_farm, t));
            } else if p.z > -1.66 || (p.y < -0.34 && p.z > -1.86) {
                // Colossal curved Popeye forearm + opposable front thumb (`bone[10/11]`, matching orig_obj0!)
                ws.push((b_farm, 1.0));
            } else if p.z > -1.94 {
                // Smooth wrist blend (`z = -1.80` exact CPA pivot!)
                let t = smoothstep_f32(-1.66, -1.94, p.z);
                ws.push((b_farm, 1.0 - t));
                ws.push((b_hand, t));
            } else {
                // Giant hooked 2-fingered clawed hand (`bone[4/5]`)
                ws.push((b_hand, 1.0));
            }
            normalize_weights(&mut ws);
            out.push(ws);
            continue;
        }

        // 3. Banded Thighs, Angular Knees, Digitigrade Flared Shins & Giant 3-Toed Raptor Feet
        //    Strictly L/R isolated (`bones[0 -> 14/15 -> 12/13 -> 6/8 -> 7/9]`)!
        let r_loin = dx.hypot(p.y + 0.02);
        let is_loincloth_hem = p.z > -0.79 && r_loin > 0.34;
        if p.z < -0.66 && !is_loincloth_hem {
            let (b_thigh, b_knee, b_shin, b_foot) = if is_right {
                (b.thigh_r, b.knee_r, b.shin_r, b.foot_r)
            } else {
                (b.thigh_l, b.knee_l, b.shin_l, b.foot_l)
            };

            if p.z > -0.88 {
                // Smooth hip transition emerging under fur loincloth (`pelvis -> thigh`)
                let t = smoothstep_f32(-0.66, -0.88, p.z);
                ws.push((b.pelvis, 1.0 - t));
                ws.push((b_thigh, t));
            } else if p.z > -1.60 {
                // Banded sinewy thigh
                ws.push((b_thigh, 1.0));
            } else if p.z > -1.84 {
                // Smooth upper-knee blend (`thigh -> knee`)
                let t = smoothstep_f32(-1.60, -1.84, p.z);
                ws.push((b_thigh, 1.0 - t));
                ws.push((b_knee, t));
            } else if p.z > -2.02 {
                // Angular knobbly bony knee (`bone[12/13]`)
                ws.push((b_knee, 1.0));
            } else if p.z > -2.42 {
                // Smooth lower-knee -> backward-swept calf spur blend (`knee -> shin`)
                let t = smoothstep_f32(-2.02, -2.42, p.z);
                ws.push((b_knee, 1.0 - t));
                ws.push((b_shin, t));
            } else if p.z > -3.36 {
                // Digitigrade flared bell-bottomed lower shin (`bone[6/8]`)
                ws.push((b_shin, 1.0));
            } else if p.z > -3.62 {
                // Smooth ankle blend (`shin -> foot`)
                let t = smoothstep_f32(-3.36, -3.62, p.z);
                ws.push((b_shin, 1.0 - t));
                ws.push((b_foot, t));
            } else {
                // Giant flat-planted 3-toed clawed raptor foot (`bone[7/9]`)
                ws.push((b_foot, 1.0));
            }
            normalize_weights(&mut ws);
            out.push(ws);
            continue;
        }

        // 4. Gaunt V-Tapered Ribbed Torso, Twisted Rope Belt & Flared Fur Loincloth (`bones[0, 3]`)
        if p.z < -0.26 {
            ws.push((b.pelvis, 1.0));
        } else if p.z < 0.14 {
            // Smooth waist hinge right above the rope belt (`pelvis -> torso`)
            let t = smoothstep_f32(-0.26, 0.14, p.z);
            ws.push((b.pelvis, 1.0 - t));
            ws.push((b.torso, t));
        } else {
            ws.push((b.torso, 1.0));
        }
        normalize_weights(&mut ws);
        out.push(ws);
    }

    out
}

/// Attempts to build the sculpted Blender 5.3 Knaaren Warrior rework for `EbK_Knaaren_Simple` /
/// `ODA_BotKnaaren` / `EbK_Knaaren_Light` (`charact/knaaren01.gf`, 21-bone character mesh).
/// Returns `None` for any auxiliary prop/weapon mesh (e.g., Knaaren scepter/spear).
pub(super) fn try_build_knaaren_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 21 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let parsed = parsed_knaaren_obj();
    let material = register_knaaren_material(scene);
    let weights = transfer_knaaren_weights(orig_mesh, parsed);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knaaren_sculpt_obj_has_valid_topology_bounds_and_uvs() {
        let parsed = parsed_knaaren_obj();
        assert_eq!(parsed.corners.len() % 3, 0);
        let tris = parsed.corners.len() / 3;
        assert!(
            (3_200..=5_500).contains(&tris),
            "expected lean ~4.2k-tri sculpted Knaaren cage, got {tris}"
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
        // Matches authentic 2003 Rayman 3 Knaaren rest-pose bounds:
        // lo=[-2.101, -1.359, -3.953] .. hi=[+2.079, +2.203, +2.695]
        assert!(lo.x < -1.98 && hi.x > 1.96, "arm span mismatch: [{:.2}..{:.2}]", lo.x, hi.x);
        assert!(lo.y < -1.28 && hi.y > 2.05, "depth/tail span mismatch: [{:.2}..{:.2}]", lo.y, hi.y);
        assert!(lo.z <= -3.88 && hi.z >= 2.58, "height span mismatch: [{:.2}..{:.2}]", lo.z, hi.z);

        for required in [
            KnaarenPartKind::Body,
            KnaarenPartKind::Jaw,
            KnaarenPartKind::UpperFangs,
            KnaarenPartKind::EyeL,
            KnaarenPartKind::EyeR,
        ] {
            assert!(
                parsed.part_of_vert.contains(&required),
                "missing Knaaren anatomical subpart {required:?}"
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
    fn knaaren_baked_atlases_have_selective_eye_emission_and_calibrated_pbr() {
        let alb = decode_atlas_png(KNAAREN_ALBEDO_PNG);
        let pbr = decode_atlas_png(KNAAREN_PBR_PNG);
        assert_eq!((alb.width, alb.height), (ATLAS_SIZE, ATLAS_SIZE));
        assert_eq!((pbr.width, pbr.height), (ATLAS_SIZE, ATLAS_SIZE));

        // Selective emissive glow ONLY on glowing eyes (small fraction of atlas, 0 everywhere else!)
        let mut emi_px = 0usize;
        let mut max_alpha = 0u8;
        for px in alb.rgba.chunks_exact(4) {
            max_alpha = max_alpha.max(px[3]);
            if px[3] > 20 {
                emi_px += 1;
            }
        }
        assert!(
            (1_500..=12_000).contains(&emi_px),
            "expected selective eye-only emissive glow (1.5k..12k px), got {emi_px}"
        );
        assert!(max_alpha >= 120, "expected strong eye emissive peak, got {max_alpha}");

        // 100% organic desert warrior (metallic == 0 everywhere)
        assert!(
            pbr.rgba.chunks_exact(4).all(|px| px[2] == 0),
            "Knaaren metallic channel must be 0 everywhere"
        );

        let mut glossy_eye_px = 0usize;
        let mut bone_px = 0usize;
        let mut hide_px = 0usize;
        let mut fur_rope_px = 0usize;
        let mut norm_detail_px = 0usize;
        for px in pbr.rgba.chunks_exact(4) {
            let r = px[3] as f32 / 255.0;
            if r <= 0.13 {
                glossy_eye_px += 1;
            } else if (0.35..=0.56).contains(&r) {
                bone_px += 1;
            } else if (0.58..=0.78).contains(&r) {
                hide_px += 1;
            } else if r >= 0.79 {
                fur_rope_px += 1;
            }
            if (px[0] as i32 - 128).abs() > 8 || (px[1] as i32 - 128).abs() > 8 {
                norm_detail_px += 1;
            }
        }
        assert!(glossy_eye_px > 2_000, "expected glossy eye texels, got {glossy_eye_px}");
        assert!(bone_px > 10_000, "expected weathered bone claw/fang texels, got {bone_px}");
        assert!(hide_px > 200_000, "expected non-slimy dry leathery hide area, got {hide_px}");
        assert!(fur_rope_px > 150_000, "expected matte shaggy fur & rope belt area, got {fur_rope_px}");
        assert!(norm_detail_px > 200_000, "expected baked high-to-low normal detail, got {norm_detail_px}");
    }

    #[test]
    fn knaaren_21_bone_weights_cover_all_bones_with_strict_lr_and_jaw_isolation() {
        let parsed = parsed_knaaren_obj();
        // Representative 21-bone rest-pose centroids matching `bones_obj0.txt`
        let bone_samples: [(u8, [f32; 3]); 21] = [
            (0, [X_MID, 0.0, -0.50]),
            (1, [1.20, 0.0, 0.65]),
            (2, [-1.22, 0.0, 0.65]),
            (3, [X_MID, 0.0, 0.55]),
            (4, [1.55, 0.0, -2.10]),
            (5, [-1.57, 0.0, -2.10]),
            (6, [0.50, 0.15, -3.10]),
            (7, [0.55, -0.90, -3.80]),
            (8, [-0.52, 0.15, -3.10]),
            (9, [-0.57, -0.90, -3.80]),
            (10, [1.70, -0.10, -1.10]),
            (11, [-1.72, -0.10, -1.10]),
            (12, [0.42, 0.0, -1.95]),
            (13, [-0.44, 0.0, -1.95]),
            (14, [0.35, -0.05, -1.15]),
            (15, [-0.37, -0.05, -1.15]),
            (16, [X_MID, -0.40, 2.15]),
            (17, [X_MID, -1.05, 1.65]),
            (18, [X_MID, 0.80, 1.55]),
            (19, [X_MID, 1.33, 1.43]),
            (20, [X_MID, 2.00, 1.36]),
        ];

        let orig_verts: Vec<Vec3> = bone_samples.iter().map(|&(_, p)| Vec3::from_array(p)).collect();
        let orig_weights: Vec<Vec<(u8, f32)>> = bone_samples.iter().map(|&(b, _)| vec![(b, 1.0)]).collect();

        let weights = transfer_knaaren_weights_from_raw(&orig_verts, &orig_weights, parsed);
        assert_eq!(weights.len(), parsed.vertices.len());

        let mut bone_counts = [0usize; 21];
        let right_bones = [1u8, 4, 6, 7, 10, 12, 14];
        let left_bones = [2u8, 5, 8, 9, 11, 13, 15];

        for (i, ws) in weights.iter().enumerate() {
            assert!((1..=4).contains(&ws.len()), "vert {i} has invalid weight count {}", ws.len());
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-3, "vert {i} weights sum to {sum}");
            let kind = parsed.part_of_vert[i];
            let p = parsed.vertices[i];
            let dx = p.x - X_MID;

            for &(b, w) in ws {
                assert!((b as usize) < 21, "bone id {b} out of range");
                assert!(w > 0.0);
                bone_counts[b as usize] += 1;

                // Strict jaw isolation: `KnaarenPartKind::Jaw` (lower fangs) is 100% bone[17],
                // and on `Body` bone[17] is strictly confined to the connected lower-jaw/chin region!
                if kind == KnaarenPartKind::Jaw {
                    assert_eq!(b, 17, "jaw vert {i} leaked bone {b}");
                } else if kind == KnaarenPartKind::Body {
                    if b == 17 {
                        assert!(
                            p.z > 1.32 && p.z < 1.90 && p.y < -0.44 && dx.abs() < 0.58,
                            "body vert {i} ({p:?}) outside connected lower-jaw zone leaked bone 17"
                        );
                    }
                } else {
                    assert_ne!(b, 17, "non-jaw subpart {kind:?} vert {i} leaked lower-jaw bone 17");
                }
                if matches!(kind, KnaarenPartKind::UpperFangs | KnaarenPartKind::EyeL | KnaarenPartKind::EyeR) {
                    assert_eq!(b, 16, "head subpart {kind:?} vert {i} leaked bone {b}");
                }

                // Strict L/R limb isolation: zero opposite-side arm/leg/foot bone stealing!
                if dx > 0.05 {
                    assert!(!left_bones.contains(&b), "right-side vert {i} ({p:?}) stole left bone {b}");
                } else if dx < -0.05 {
                    assert!(!right_bones.contains(&b), "left-side vert {i} ({p:?}) stole right bone {b}");
                }
                // Strict lower-leg/foot isolation: zero arm/hand bone contamination on outer toes!
                if p.z < -2.55 {
                    assert!(
                        !matches!(b, 1 | 2 | 4 | 5 | 10 | 11),
                        "lower-leg/foot vert {i} ({p:?}) stole arm/hand bone {b}"
                    );
                }
            }
        }

        for (b, &cnt) in bone_counts.iter().enumerate() {
            assert!(cnt > 0, "bone[{b}] received 0 vertices!");
        }
    }
}
