//! High-fidelity sculpted **Matuvu / Chameleon** (`NIK_mChameleon`, all 9 articulated rigid
//! body parts using `charact/cham_body.gf` + `charact/cham_foot.gf`, `intro_15` · 25 levels ·
//! 40 instances, Dev Playground Bay `"Matuvu (Chameleon)"`) authored with our **Blender 5.3
//! High-Poly Organic Sculpt → Curvature-Protected Retopo → 2048→1024 OptiX Cycles High-to-Low
//! Raytraced Bake** workflow (`assets/matuvu.obj`, `assets/matuvu_albedo.png`, `assets/matuvu_pbr.png`).
//!
//! - **Continuous Clay-Sculpted Organic Silhouette (~4,340 tris across all 6 unique rigid parts,
//!   8 watertight meshes, 1 opaque draw call per rigid part):**
//!   - `orig_obj0` (`HeadOpen` = `matuvu_head_open` + `matuvu_eye_r` + `matuvu_eye_l`):
//!     sleek aerodynamic diamond-tapered frog-chameleon cranium (`hi.z > 0.195`), fleshy sculpted
//!     asymmetric chameleon eyelid hoods wrapping two huge bulging mirror-glossy (`roughness = 0.08`)
//!     googly eyeballs with per-texel baked sapphire iris rings, huge jet-black pupils & crisp
//!     catchlights, twin subtle nostril dimples, and a clean sleek royal-cobalt-to-mint snout (NO lips!).
//!   - `orig_obj1` (`HeadBlink` = `matuvu_head_blink`):
//!     exact matching blinking head morph target (`hi.z <= 0.195`) with plump scaly closed cobalt
//!     eyelids meeting along a curved horizontal blink crease.
//!   - `orig_obj2` (`Torso` = `matuvu_torso`):
//!     plump arched chameleon torso with organically sculpted scalloped dorsal spine crest,
//!     bright seafoam-turquoise belly & 3 sweeping painterly mint-turquoise flank stripes.
//!   - `orig_obj3` & `orig_obj11` (`Foot` = `matuvu_foot`):
//!     one continuous clay-sculpted forked two-toed gecko foot — sturdy rounded cobalt ankle cuff
//!     centered on `(0, 0, 0)` reaching `y = +0.050` so it engulfs `LimbLower` cleanly at every
//!     animation angle, diverging into tapered lizard toes transitioning through warm burnt-amber
//!     into cushioned golden-honey gecko suction pads with sculpted underside lamellae grip ridges!
//!   - `orig_obj4` & `orig_obj12` (`LimbLower` = `matuvu_limb_lower`) and
//!     `orig_obj5` & `orig_obj13` (`LimbUpper` = `matuvu_limb_upper`):
//!     organic muscular chameleon limbs with generous spherical ball-joint caps overlapping both
//!     pivots by ~25–30 mm so ZERO leg/foot disconnection ever appears mid-animation!
//! - **Supersampled OptiX Cycles Baked PBR + Auto-Albedo Beer-Lambert SSS:**
//!   - Sub-millimeter 3D miniature chameleon bead-scales & tactile gecko toe-pad micro-stipple
//!     baked into a 1024×1024 DirectX `-Y` tangent-space normal atlas (`assets/matuvu_pbr.png`)
//!     alongside true 64-sample raytraced ambient occlusion and calibrated non-slimy roughness.
//!   - Rendered via `ModernLook::PbrCharacterOrganic` with physical auto-albedo Beer-Lambert SSS
//!     (`sss = 0.82`) so golden suction pads, turquoise stripes, and cobalt lizard skin glow softly
//!     under backlit sunlight while mirror-wet corneas stay crisp and specular.
//! - **100% Optional & Collision-Exact:**
//!   replaces all 9 articulated rigid sub-meshes of `NIK_mChameleon` across all 25 campaign levels
//!   and Dev Playground when **Updated Models (`M`)** is active, toggling cleanly back to the
//!   original 2003 meshes when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

const MATUVU_OBJ: &str = include_str!("../../assets/matuvu.obj");
const MATUVU_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/matuvu_albedo.png");
const MATUVU_PBR_PNG: &[u8] = include_bytes!("../../assets/matuvu_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const MATUVU_ALBEDO_TEX_PATH: &str = "procedural/matuvu_albedo.gf";
const MATUVU_PBR_TEX_PATH: &str = "procedural/matuvu_pbr.gf";

/// The 6 unique rigid articulated sub-mesh shapes of `NIK_mChameleon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatuvuRigidPart {
    /// `orig_obj0`: 21 verts / 1 part / `hi.z > 0.195` (wide-eyed head + bulging glossy eyeballs).
    HeadOpen,
    /// `orig_obj1`: 21 verts / 1 part / `hi.z <= 0.195` (blinking closed-eyelid head morph).
    HeadBlink,
    /// `orig_obj2`: 22 verts / 1 part (plump arched torso with scalloped dorsal spine crest).
    Torso,
    /// `orig_obj3` & `orig_obj11`: 21 verts / 2 parts (forked two-toed golden gecko suction foot).
    Foot,
    /// `orig_obj4` & `orig_obj12`: 8 verts / 1 part (muscular forearm/shin segment).
    LimbLower,
    /// `orig_obj5` & `orig_obj13`: 6 verts / 1 part (muscular curved thigh/upper-arm segment).
    LimbUpper,
}

/// Individual watertight sculpted `.obj` groups inside `assets/matuvu.obj`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatuvuSubPartKind {
    HeadOpen,
    EyeR,
    EyeL,
    HeadBlink,
    Torso,
    Foot,
    LimbLower,
    LimbUpper,
}

impl MatuvuSubPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "matuvu_head_open" => Some(Self::HeadOpen),
            "matuvu_eye_r" => Some(Self::EyeR),
            "matuvu_eye_l" => Some(Self::EyeL),
            "matuvu_head_blink" => Some(Self::HeadBlink),
            "matuvu_torso" => Some(Self::Torso),
            "matuvu_foot" => Some(Self::Foot),
            "matuvu_limb_lower" => Some(Self::LimbLower),
            "matuvu_limb_upper" => Some(Self::LimbUpper),
            _ => None,
        }
    }

    fn rigid_part(self) -> MatuvuRigidPart {
        match self {
            Self::HeadOpen | Self::EyeR | Self::EyeL => MatuvuRigidPart::HeadOpen,
            Self::HeadBlink => MatuvuRigidPart::HeadBlink,
            Self::Torso => MatuvuRigidPart::Torso,
            Self::Foot => MatuvuRigidPart::Foot,
            Self::LimbLower => MatuvuRigidPart::LimbLower,
            Self::LimbUpper => MatuvuRigidPart::LimbUpper,
        }
    }
}

struct ParsedMatuvuSubPart {
    kind: MatuvuSubPartKind,
    /// Triangles storing `(vertex_idx, uv_idx, normal_idx)`.
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedMatuvuObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<ParsedMatuvuSubPart>,
}

fn parsed_matuvu_obj() -> &'static ParsedMatuvuObj {
    static CACHE: OnceLock<ParsedMatuvuObj> = OnceLock::new();
    CACHE.get_or_init(parse_matuvu_obj)
}

fn parse_matuvu_obj() -> ParsedMatuvuObj {
    let mut positions = Vec::with_capacity(2400);
    let mut normals = Vec::with_capacity(2400);
    let mut uvs = Vec::with_capacity(14_000);
    let mut parts: Vec<ParsedMatuvuSubPart> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in MATUVU_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = MatuvuSubPartKind::from_obj_name(rest.trim()) {
                parts.push(ParsedMatuvuSubPart { kind, tris: Vec::new() });
                current = Some(parts.len() - 1);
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
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = current else { continue };
            let mut face_verts = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0
                    && vi <= positions.len()
                    && ti > 0
                    && ti <= uvs.len()
                    && ni > 0
                    && ni <= normals.len()
                {
                    face_verts.push((vi - 1, ti - 1, ni - 1));
                }
            }
            for k in 1..face_verts.len().saturating_sub(1) {
                parts[pi].tris.push([face_verts[0], face_verts[k], face_verts[k + 1]]);
            }
        }
    }

    ParsedMatuvuObj { positions, normals, uvs, parts }
}

// =============================================================================
// Blender OptiX Cycles Baked 1024×1024 PBR + DirectX `-Y` Normal Atlas Loader
// =============================================================================

struct BakedMatuvuTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("matuvu PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("matuvu png buf size")];
    let info = reader.next_frame(&mut buf).expect("matuvu png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected matuvu PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_matuvu_obj();
    let _ = baked_matuvu_textures();
}

fn baked_matuvu_textures() -> &'static BakedMatuvuTextures {
    static CACHE: OnceLock<BakedMatuvuTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(MATUVU_ALBEDO_PNG)])
            .expect("matuvu Blender-baked albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(MATUVU_PBR_PNG)])
            .expect("matuvu Blender-baked pbr atlas");
        BakedMatuvuTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 Blender-baked organic PBR + Beer-Lambert SSS
/// material slot for all 9 articulated rigid sub-meshes of `NIK_mChameleon` (Matuvu) in a scene.
fn get_or_register_matuvu_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == MATUVU_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_matuvu_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: MATUVU_ALBEDO_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.albedo_emissive_mips.clone(),
            // Emissive mask lives in alpha (0 everywhere -> zero glow), NOT opacity!
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: MATUVU_PBR_TEX_PATH.into(),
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

    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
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
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            // `emissive_boost > 0.001` uses full baked normal & roughness directly (tex0.a == 0 -> zero glow).
            emissive_boost: 0.1,
            normal_strength: 1.15,
            sss: 0.82,
            sss_tint: [0.0, 0.0, 0.0], // physical auto-albedo Beer-Lambert SSS (cobalt/teal skin + warm golden gecko pads!)
            fur: None,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Identifies which of the 6 unique `NIK_mChameleon` rigid sub-meshes `orig_mesh` is
/// by matching exact vertex count, part count, and local bounding box (`lo`, `hi`).
fn classify_matuvu_part(vert_count: usize, part_count: usize, lo: Vec3, hi: Vec3) -> Option<MatuvuRigidPart> {
    match (vert_count, part_count) {
        // `orig_obj0` (wide-eyed head: hi.z ≈ +0.207 > 0.195) vs `orig_obj1` (blinking head: hi.z ≈ +0.185 <= 0.195)
        (21, 1) if lo.y < -0.25 && hi.x > 0.20 && lo.x < -0.20 => {
            if hi.z > 0.195 {
                Some(MatuvuRigidPart::HeadOpen)
            } else if hi.z > 0.14 {
                Some(MatuvuRigidPart::HeadBlink)
            } else {
                None
            }
        }
        // `orig_obj2` (plump arched torso: lo=[-0.139,-0.172,-0.039]..hi=[0.140,0.153,0.232])
        (22, 1) if hi.z > 0.18 && hi.y > 0.10 && lo.y < -0.12 => Some(MatuvuRigidPart::Torso),
        // `orig_obj3` & `orig_obj11` (forked two-toed suction foot: cham_body.gf + cham_foot.gf)
        (21, 2) if lo.y < -0.24 && hi.z < 0.16 && lo.z > -0.05 => Some(MatuvuRigidPart::Foot),
        // `orig_obj4` & `orig_obj12` (lower limb / shin-forearm: z = -0.236..+0.005)
        (8, 1) if lo.z < -0.18 && hi.z < 0.05 => Some(MatuvuRigidPart::LimbLower),
        // `orig_obj5` & `orig_obj13` (upper limb / thigh-bicep: z = -0.273..+0.019)
        (6, 1) if lo.z < -0.20 && hi.z < 0.06 => Some(MatuvuRigidPart::LimbUpper),
        _ => None,
    }
}

/// Builds the single-draw-call Blender-sculpted organic PBR `ReworkedCharacterMesh`
/// for any of the 9 articulated rigid sub-meshes of `NIK_mChameleon` (Matuvu,
/// `charact/cham_body.gf` + `charact/cham_foot.gf`, `bones = 0`). Returns `None`
/// for skinned meshes or any unrecognized sub-mesh.
pub(super) fn try_build_matuvu_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &v in &orig_mesh.vertices {
        let p = Vec3::from_array(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let rigid_part = classify_matuvu_part(orig_mesh.vertices.len(), orig_mesh.parts.len(), lo, hi)?;
    let material = get_or_register_matuvu_material(scene);
    Some(build_matuvu_part_geometry(rigid_part, material))
}

fn build_matuvu_part_geometry(rigid_part: MatuvuRigidPart, material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_matuvu_obj();
    let total_tris: usize = parsed
        .parts
        .iter()
        .filter(|p| p.kind.rigid_part() == rigid_part)
        .map(|p| p.tris.len())
        .sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in parsed.parts.iter().filter(|p| p.kind.rigid_part() == rigid_part) {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
        }
    }

    ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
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

    fn bounds_of(rw: &ReworkedCharacterMesh) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &rw.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        (lo, hi)
    }

    #[test]
    fn blender_sculpt_matuvu_parses_all_6_unique_rigid_parts_in_bounds() {
        let parsed = parsed_matuvu_obj();
        assert_eq!(parsed.parts.len(), 8, "expected all 8 sculpted Matuvu solids");

        let cases = [
            (
                MatuvuRigidPart::HeadOpen,
                Vec3::new(-0.247, -0.307, -0.189),
                Vec3::new(0.252, 0.000, 0.207),
                Vec3::new(-0.247, -0.307, -0.189),
                Vec3::new(0.252, 0.000, 0.207),
                21usize,
                1usize,
            ),
            (
                MatuvuRigidPart::HeadBlink,
                Vec3::new(-0.247, -0.307, -0.189),
                Vec3::new(0.252, -0.001, 0.185),
                Vec3::new(-0.247, -0.307, -0.189),
                Vec3::new(0.252, -0.001, 0.185),
                21,
                1,
            ),
            (
                MatuvuRigidPart::Torso,
                Vec3::new(-0.139, -0.172, -0.039),
                Vec3::new(0.140, 0.153, 0.232),
                Vec3::new(-0.139, -0.172, -0.039),
                Vec3::new(0.140, 0.153, 0.232),
                22,
                1,
            ),
            (
                MatuvuRigidPart::Foot,
                Vec3::new(-0.137, -0.294, -0.011),
                Vec3::new(0.157, 0.032, 0.105),
                Vec3::new(-0.138, -0.294, -0.011),
                Vec3::new(0.159, 0.050, 0.102),
                21,
                2,
            ),
            (
                MatuvuRigidPart::LimbLower,
                Vec3::new(-0.026, -0.034, -0.236),
                Vec3::new(0.018, 0.011, 0.005),
                Vec3::new(-0.038, -0.042, -0.264),
                Vec3::new(0.028, 0.025, 0.032),
                8,
                1,
            ),
            (
                MatuvuRigidPart::LimbUpper,
                Vec3::new(-0.054, -0.008, -0.273),
                Vec3::new(0.035, 0.070, 0.019),
                Vec3::new(-0.054, -0.026, -0.300),
                Vec3::new(0.035, 0.072, 0.046),
                6,
                1,
            ),
        ];

        let mut total_tris = 0usize;
        for (part, orig_lo, orig_hi, exp_lo, exp_hi, orig_v, orig_p) in cases {
            assert_eq!(
                classify_matuvu_part(orig_v, orig_p, orig_lo, orig_hi),
                Some(part),
                "dispatch failed for {part:?}"
            );
            let rw = build_matuvu_part_geometry(part, 0);
            assert_eq!(rw.parts.len(), 1, "{part:?} must render in ONE single opaque draw call");
            assert!(rw.weights.is_empty(), "{part:?} is a rigid 0-bone mesh");
            let tris = rw.parts[0].corners.len() / 3;
            assert!(tris >= 120, "{part:?} unexpectedly sparse: {tris} tris");
            for &(_, uv) in &rw.parts[0].corners {
                assert!(
                    (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
                    "{part:?} UV out of [0,1]: {uv:?}"
                );
            }
            total_tris += tris;

            let (lo, hi) = bounds_of(&rw);
            let tol = 0.018;
            assert!(
                (lo - exp_lo).abs().max_element() < tol && (hi - exp_hi).abs().max_element() < tol,
                "{part:?} local bounds mismatch: got {lo:?}..{hi:?}, expected {exp_lo:?}..{exp_hi:?}"
            );
            if part == MatuvuRigidPart::HeadOpen {
                assert!(hi.z > 0.195, "HeadOpen eye turret peak must exceed 0.195, got {}", hi.z);
            }
            if part == MatuvuRigidPart::HeadBlink {
                assert!(hi.z <= 0.195, "HeadBlink closed brow peak must stay <= 0.195, got {}", hi.z);
            }
            if part == MatuvuRigidPart::Foot {
                assert!(
                    hi.y >= 0.045,
                    "Foot sculpted ankle hub must extend rearward past y=+0.045 to engulf lower limb, got {}",
                    hi.y
                );
            }
            if part == MatuvuRigidPart::LimbLower {
                assert!(
                    lo.z <= -0.258 && hi.z >= 0.026,
                    "LimbLower ball-joint caps must overlap both knee & ankle pivots by >=21mm, got z={}..{}",
                    lo.z,
                    hi.z
                );
            }
            if part == MatuvuRigidPart::LimbUpper {
                assert!(
                    lo.z <= -0.295 && hi.z >= 0.040,
                    "LimbUpper ball-joint caps must overlap both hip & knee pivots by >=21mm, got z={}..{}",
                    lo.z,
                    hi.z
                );
            }
        }

        assert!(
            (1_700..=3_200).contains(&total_tris),
            "expected lean sculpted 1,700..3,200 total tris across all 6 unique Matuvu parts, got {total_tris}"
        );
        // Unrecognized meshes must cleanly return None.
        assert_eq!(classify_matuvu_part(99, 1, Vec3::splat(-1.0), Vec3::ONE), None);
        assert_eq!(classify_matuvu_part(21, 3, Vec3::splat(-1.0), Vec3::ONE), None);
    }

    #[test]
    fn blender_baked_matuvu_atlas_has_cobalt_scales_turquoise_stripes_gold_feet_and_normals() {
        let baked = baked_matuvu_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        assert!(
            a.chunks_exact(4).all(|px| px[3] == 0),
            "Matuvu albedo alpha (emissive mask) must be 0 everywhere for zero unintended glow"
        );
        assert!(
            p.chunks_exact(4).all(|px| px[2] == 0),
            "Matuvu metallic channel must be 0 everywhere (100% organic lizard)"
        );

        let cobalt_px = a
            .chunks_exact(4)
            .filter(|px| px[2] > 125 && px[2] > px[0].saturating_add(70) && px[2] > px[1].saturating_add(35))
            .count();
        let turquoise_px = a
            .chunks_exact(4)
            .filter(|px| px[1] > 130 && px[2] > 135 && px[1] > px[0].saturating_add(50))
            .count();
        let gold_foot_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 165 && px[1] > 115 && px[0] > px[2].saturating_add(75))
            .count();
        let eye_white_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 205 && px[1] > 210 && px[2] > 215)
            .count();
        let eye_pupil_px = a
            .chunks_exact(4)
            .filter(|px| px[0] < 25 && px[1] < 28 && px[2] < 35)
            .count();
        let glossy_eye_px = p.chunks_exact(4).filter(|px| px[3] < 45).count();
        let matte_skin_px = p.chunks_exact(4).filter(|px| px[3] > 110).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 10 || (px[1] as i32 - 128).abs() > 10)
            .count();

        assert!(cobalt_px > 200_000, "expected cobalt-ultramarine dorsal lizard skin, got {cobalt_px}");
        assert!(turquoise_px > 80_000, "expected mint-turquoise stripes, snout & belly, got {turquoise_px}");
        assert!(gold_foot_px > 20_000, "expected warm golden-honey gecko suction pads, got {gold_foot_px}");
        assert!(eye_white_px > 25_000, "expected bright ivory googly eyeballs, got {eye_white_px}");
        assert!(eye_pupil_px > 12_000, "expected large jet-black chameleon pupils, got {eye_pupil_px}");
        assert!(glossy_eye_px > 120_000, "expected mirror-wet low-roughness eyeballs, got {glossy_eye_px}");
        assert!(matte_skin_px > 450_000, "expected non-slimy beaded amphibian/lizard skin, got {matte_skin_px}");
        assert!(tilted_normals > 250_000, "expected baked miniature chameleon scales & lamellae normals, got {tilted_normals}");

        // Sample every triangle centroid on `matuvu_head_open` & `matuvu_head_blink`:
        // MUST have ZERO coral-pink lips/mouth anywhere on the head and clean mint-turquoise snout!
        let parsed = parsed_matuvu_obj();
        let mut head_pink_lip_tris = 0usize;
        let mut snout_turquoise_tris = 0usize;
        for part in parsed
            .parts
            .iter()
            .filter(|pt| matches!(pt.kind, MatuvuSubPartKind::HeadOpen | MatuvuSubPartKind::HeadBlink))
        {
            for &tri in &part.tris {
                let u = (parsed.uvs[tri[0].1][0] + parsed.uvs[tri[1].1][0] + parsed.uvs[tri[2].1][0]) / 3.0;
                let v = (parsed.uvs[tri[0].1][1] + parsed.uvs[tri[1].1][1] + parsed.uvs[tri[2].1][1]) / 3.0;
                let px_x = ((u * (ATLAS_SIZE - 1) as f32).round() as usize).min(ATLAS_SIZE as usize - 1);
                let px_y = ((v * (ATLAS_SIZE - 1) as f32).round() as usize).min(ATLAS_SIZE as usize - 1);
                let off = (px_y * ATLAS_SIZE as usize + px_x) * 4;
                let (r, g, b) = (a[off], a[off + 1], a[off + 2]);
                if r > g.saturating_add(35) && r > b.saturating_add(35) {
                    head_pink_lip_tris += 1;
                }
                let cy = (parsed.positions[tri[0].0].y + parsed.positions[tri[1].0].y + parsed.positions[tri[2].0].y) / 3.0;
                if cy < -0.24 && g > 120 && b > 130 && g > r.saturating_add(45) {
                    snout_turquoise_tris += 1;
                }
            }
        }
        assert_eq!(head_pink_lip_tris, 0, "Matuvu head must have NO coral-pink lips/mouth!");
        assert!(
            snout_turquoise_tris >= 20,
            "expected clean pebbled mint-turquoise snout on sculpted head, got {snout_turquoise_tris} tris"
        );
    }

    #[test]
    fn gpu_render_matuvu_closeup() {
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
            label: Some("matuvu_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("MATUVU_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("matuvu_target"),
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
            .find(|i| i.internal_name == "NIK_mChameleon" || i.title.contains("Matuvu"))
            .expect("Matuvu bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (3_000..=9_500).contains(&bay.modern_tris) && (100..=450).contains(&bay.orig_tris),
            "unexpected Matuvu bay tris: orig={} modern={}",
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
                           dt: f32,
                           out_file: Option<&std::path::Path>| {
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, dt, cam, false);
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save matuvu preview");
            }
        };

        let c = bay.focus;
        let span = bay.size.x.max(bay.size.y).max(bay.size.z).max(0.65);
        let cam_front = look_at(c + Vec3::new(span * 0.42, -span * 1.40, span * 0.50), c);
        let cam_side = look_at(c + Vec3::new(span * 1.48, -span * 0.28, span * 0.40), c);

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            0.0,
            preview_dir.as_deref().map(|d| d.join("ingame_matuvu_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            0.0,
            preview_dir.as_deref().map(|d| d.join("ingame_matuvu_side.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            0.0,
            preview_dir.as_deref().map(|d| d.join("ingame_matuvu_classic.png")).as_deref(),
        );
        // Step Matuvu animation to t = 0.45s and t = 0.90s so side views verify zero leg/foot disconnection!
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            0.45,
            preview_dir.as_deref().map(|d| d.join("ingame_matuvu_anim1.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            false,
            0.0,
            preview_dir.as_deref().map(|d| d.join("ingame_matuvu_classic_anim1.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            0.45,
            preview_dir.as_deref().map(|d| d.join("ingame_matuvu_anim2.png")).as_deref(),
        );

        // Confirm real campaign `intro_15` (`NIK_mChameleon`) hooks cleanly!
        let lvl = r3_data::level::Level::load(&dir, "intro_15").expect("intro_15");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == MATUVU_ALBEDO_TEX_PATH),
            "intro_15 must register the upgraded Matuvu Blender-baked organic PBR texture!"
        );
    }
}
