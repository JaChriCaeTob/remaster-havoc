//! High-fidelity Rigged Enemy Gear Pack 2 (`enemy_gear_pack2`) — THREE iconic
//! Rayman 3 Hoodlum weapons, jetpacks, rotors, armor cuirasses & pull-trigger cranes
//! authored in Blender 5.3 + Cycles OptiX 2048→1024 baked (`NEG_Y` tangent normals,
//! 32-spp local + global raytraced AO, MaterialCraft PBR micro-textures):
//!
//! 1. **Leptys L15 Sniper Blunderbuss Rifle** (`NIN_m_SniperLept_15`, Slot 0,
//!    `charact/cagsniperl15.gf`, `bones = 13`) — hybrid rework preserving Ubisoft's
//!    golden-robed Hoodmonger body (`bones 0..11`, upgraded via `char_pbr` + 2-iter
//!    C² Loop subdivision) while replacing the 38-tri `bone 12` rifle with
//!    `assets/leptys_sniper_gun.obj` + `assets/leptys_sniper_gun_{albedo,pbr}.png`:
//!    carved dark-walnut stock with engraved gold buttplate & stitched Hoodlum burlap
//!    wraps, forged blackened-iron octagonal-to-flared blunderbuss barrel with deep
//!    sooted hollow bore & chased antique-gold Leptys ceremonial rings, coiled recoil
//!    spring, brass sniper scope with recessed tinted lenses, side flintlock hammer +
//!    Hoodlum pressure cylinder/dial gauge, and glowing amber-gold Leptys medallions.
//! 2. **Hoodstyler (Hoodstormer) 7-Bone Gear Pack** (`NIN_m_NewStic`, Slot 1 ONLY,
//!    `charact/cagoustic01.gf`, `bones = 7`) — `assets/hoodstyler_gear.obj` +
//!    `assets/hoodstyler_gear_{albedo,pbr}.png` leaving Ubisoft's Slot 0 character
//!    untouched: riveted galvanized-iron & wooden-stave steam boiler jetpack with
//!    twin sooted brass thruster bells & leather harness (`bone 0`), rear-left crank
//!    gearbox + curved wrought-iron starter crane arm & copper conduit (`bone 1`),
//!    pressurized bulbous riveted iron/brass rear cannon breech (`bone 2`), heavy
//!    forward flared blunderbuss cannon barrel with deep hollow bore (`bone 3`),
//!    pulley sheave block + 6 interlocking 3D steel pull-chain links (`bone 4`),
//!    turned oak & brass-ferruled starter pull-handle (`bone 5`), and machined
//!    brass/iron bevel-gear hub with 3 solid 3D timber-and-canvas airfoil rotor
//!    blades lashed with hemp rope (`bone 6`).
//! 3. **Heckler (Hoodlock) 4-Bone Armor, Siege Cannon & Pull-Trigger Crane**
//!    (`NIN_m_Hrolk`, Slot 1 ONLY, `charact/hrolkhelmet.gf`, `bones = 4`) —
//!    `assets/heckler_gear.obj` + `assets/heckler_gear_{albedo,pbr}.png` leaving
//!    Ubisoft's Slot 0 character on its smoothed `char_pbr` mesh: hollow double-walled
//!    hammered pale-steel & riveted copper-hoop barrel cuirass, perforated steel
//!    colander visor helmet dome & bolted right-shoulder cannon turret (`bone 0`),
//!    colossal cast-iron flared siege blunderbuss barrel with deep hollow bore
//!    (`bone 1`), heavy iron-capped oak trigger bob & forged-iron pull-ring handle
//!    (`bone 2`), curved wrought-iron overhead crane jib arm (`bone 3`), and 7 hefty
//!    interlocking 3D forged-steel chain links smoothly Z-blended between `bone 3`
//!    and `bone 2`.
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003
//! meshes whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{MeshPart, ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 1024;

// --- 1. Bay #66: Leptys L15 Sniper Blunderbuss Rifle ---
const LEPTYS_SNIPER_GUN_OBJ: &str = include_str!("../../assets/leptys_sniper_gun.obj");
const LEPTYS_SNIPER_GUN_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/leptys_sniper_gun_albedo.png");
const LEPTYS_SNIPER_GUN_PBR_PNG: &[u8] = include_bytes!("../../assets/leptys_sniper_gun_pbr.png");
const LEPTYS_SNIPER_GUN_ALBEDO_TEX_PATH: &str = "procedural/leptys_sniper_gun_albedo.gf";
const LEPTYS_SNIPER_GUN_PBR_TEX_PATH: &str = "procedural/leptys_sniper_gun_pbr.gf";

// --- 2. Bay #69: Hoodstyler (Hoodstormer) 7-Bone Gear Pack ---
const HOODSTYLER_GEAR_OBJ: &str = include_str!("../../assets/hoodstyler_gear.obj");
const HOODSTYLER_GEAR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodstyler_gear_albedo.png");
const HOODSTYLER_GEAR_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodstyler_gear_pbr.png");
const HOODSTYLER_GEAR_ALBEDO_TEX_PATH: &str = "procedural/hoodstyler_gear_albedo.gf";
const HOODSTYLER_GEAR_PBR_TEX_PATH: &str = "procedural/hoodstyler_gear_pbr.gf";

// --- 3. Bay #73: Heckler (Hoodlock) 4-Bone Armor, Siege Cannon & Pull-Trigger Crane ---
const HECKLER_GEAR_OBJ: &str = include_str!("../../assets/heckler_gear.obj");
const HECKLER_GEAR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/heckler_gear_albedo.png");
const HECKLER_GEAR_PBR_PNG: &[u8] = include_bytes!("../../assets/heckler_gear_pbr.png");
const HECKLER_GEAR_ALBEDO_TEX_PATH: &str = "procedural/heckler_gear_albedo.gf";
const HECKLER_GEAR_PBR_TEX_PATH: &str = "procedural/heckler_gear_pbr.gf";

// =============================================================================
// Shared Cycles-Baked OBJ & 1024×1024 Atlas Loader (1:1 world_gear.rs pattern)
// =============================================================================

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<BakedObjPart>,
}

fn parse_baked_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs = Vec::with_capacity(8192);
    let mut parts: Vec<BakedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(BakedObjPart { name: rest.trim().to_string(), tris: Vec::new() });
            cur = Some(parts.len() - 1);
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
                uvs.push([u, 1.0 - v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = cur else { continue };
            let mut fv = Vec::with_capacity(4);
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
                    fv.push((vi - 1, ti - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                parts[pi].tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }
    ParsedBakedObj { positions, normals, uvs, parts }
}

fn parsed_leptys_sniper_gun() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(LEPTYS_SNIPER_GUN_OBJ))
}

fn parsed_hoodstyler_gear() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(HOODSTYLER_GEAR_OBJ))
}

fn parsed_heckler_gear() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(HECKLER_GEAR_OBJ))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("enemy_gear_pack2 PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("enemy_gear_pack2 PNG size")];
    let info = reader.next_frame(&mut buf).expect("enemy_gear_pack2 PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected enemy_gear_pack2 PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn load_baked_atlas(albedo_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(albedo_png)])
        .unwrap_or_else(|| panic!("{label} albedo atlas"));
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png)])
        .unwrap_or_else(|| panic!("{label} pbr atlas"));
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_leptys_sniper_gun_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(LEPTYS_SNIPER_GUN_ALBEDO_PNG, LEPTYS_SNIPER_GUN_PBR_PNG, "leptys_sniper_gun")
    })
}

fn baked_hoodstyler_gear_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(HOODSTYLER_GEAR_ALBEDO_PNG, HOODSTYLER_GEAR_PBR_PNG, "hoodstyler_gear")
    })
}

fn baked_heckler_gear_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(HECKLER_GEAR_ALBEDO_PNG, HECKLER_GEAR_PBR_PNG, "heckler_gear")
    })
}

pub(crate) fn prewarm() {
    let _ = parsed_leptys_sniper_gun();
    let _ = parsed_hoodstyler_gear();
    let _ = parsed_heckler_gear();
    let _ = baked_leptys_sniper_gun_textures();
    let _ = baked_hoodstyler_gear_textures();
    let _ = baked_heckler_gear_textures();
}

fn get_or_register_atlas_material(
    scene: &mut LevelSceneData,
    alb_path: &str,
    pbr_path: &str,
    baked: &BakedAtlasTextures,
    emissive_boost: f32,
    normal_strength: f32,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: alb_path.into(),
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
        path: pbr_path.into(),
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
        // `emissive_boost >= 0.5` required by `level.wgsl::shade_pbr_character`
        // (non-emissive pixels stay strictly unlit because `albedo.a == 0`).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: emissive_boost.max(0.5),
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn mesh_size(orig_mesh: &Mesh) -> Vec3 {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &v in &orig_mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    hi - lo
}

// =============================================================================
// 1. Bay #66: Leptys L15 Hoodmonger + Cycles-Baked Sniper Blunderbuss Rifle
// =============================================================================

/// Hybrid rework for the **Leptys L15 Hoodmonger** (`NIN_m_SniperLept_15`, Slot 0,
/// `charact/cagsniperl15.gf`, `bones = 13`):
/// - Preserves 100% of Ubisoft's golden-robed character body (`bones 0..11`) with full
///   `char_pbr` material upgrade + 2-iteration morph-preserving C² Loop subdivision.
/// - Replaces the 38-tri `bone 12` rifle with our Cycles-baked `leptys_sniper_gun.obj`
///   skinned 100% to `bone 12` (`vec![(12u8, 1.0)]`).
pub(super) fn try_build_sniper_lept15_rework(
    orig_mesh: &Mesh,
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    orig_parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 13
        || orig_mesh.vertices.len() < 100
        || orig_weights.len() != orig_verts.len()
        || orig_parts.is_empty()
    {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 3.5 || sz.x > 7.5 || sz.z < 3.2 || sz.z > 6.5 {
        return None;
    }

    let is_gun_vert = |vi: u16| -> bool {
        orig_weights
            .get(vi as usize)
            .is_some_and(|ws| ws.iter().any(|&(b, w)| b == 12 && w >= 0.5))
    };

    // Separate non-gun body triangles (`bones 0..11`) from the original `bone 12` rifle triangles.
    let mut filtered_corners: Vec<Vec<(u16, [f32; 2], [f32; 2])>> = Vec::with_capacity(orig_parts.len());
    let mut body_tri_count = 0usize;
    let mut stripped_gun_tris = 0usize;
    for op in orig_parts {
        let mut kept = Vec::with_capacity(op.corners.len());
        for tri in op.corners.chunks_exact(3) {
            let gun_hits = tri.iter().filter(|&&(vi, _, _)| is_gun_vert(vi)).count();
            if gun_hits >= 2 {
                stripped_gun_tris += 1;
            } else {
                kept.extend_from_slice(tri);
                body_tri_count += 1;
            }
        }
        filtered_corners.push(kept);
    }
    if stripped_gun_tris < 12 || body_tri_count < 40 {
        return None;
    }

    // Upgrade the Leptys Hoodmonger body (`bones 0..11`) with `char_pbr` + 2-iter Loop subdivision!
    let mut mat_overrides = Vec::with_capacity(orig_parts.len());
    let mut part_is_hero = Vec::with_capacity(orig_parts.len());
    let mut part_profiles = Vec::with_capacity(orig_parts.len());
    let mut detail_scale_fn: Option<fn(Vec3) -> f32> = None;

    for op in orig_parts {
        let tex_path = scene
            .materials
            .get(op.material)
            .and_then(|m| m.layers.first())
            .and_then(|l| scene.textures.get(l.texture))
            .map(|t| t.path.clone())
            .unwrap_or_default();
        if let Some(spec) = super::char_pbr::char_pbr_spec_for_texture(&tex_path) {
            if let Some(up_mat) = super::char_pbr::register_char_pbr_material(op.material, &spec, scene) {
                mat_overrides.push(up_mat);
                part_is_hero.push(true);
                part_profiles.push(super::char_pbr::subdiv_profile_for_texture(&tex_path));
                if detail_scale_fn.is_none() {
                    detail_scale_fn = spec.vertex_detail_scale;
                }
                continue;
            }
        }
        mat_overrides.push(op.material);
        part_is_hero.push(false);
        part_profiles.push(super::hero_subdiv::SubdivProfile::Organic);
    }

    let subdiv_inputs: Vec<super::hero_subdiv::HeroSubdivPartInput<'_>> = orig_parts
        .iter()
        .enumerate()
        .map(|(i, op)| super::hero_subdiv::HeroSubdivPartInput {
            material: op.material,
            diffuse: op.diffuse,
            ambient: op.ambient,
            unlit_additive: op.unlit_additive,
            corners: &filtered_corners[i],
            smoothable: op.smoothable && part_is_hero[i],
            is_liquid_glass: op.is_liquid_glass,
            is_rune_shield: op.is_rune_shield,
            profile: part_profiles[i],
            use_uv1_as_uv0: false,
        })
        .collect();

    let mut vertices: Vec<Vec3>;
    let mut normals: Vec<Vec3>;
    let mut weights: Vec<Vec<(u8, f32)>>;
    let mut out_parts: Vec<ReworkedCharPart> = Vec::with_capacity(orig_parts.len() + 1);

    if let Some(refined) = super::hero_subdiv::subdivide_hero_mesh_iters(
        orig_verts,
        orig_weights,
        &subdiv_inputs,
        &mat_overrides,
        &part_is_hero,
        detail_scale_fn,
        2,
    ) {
        vertices = refined.vertices;
        normals = refined.normals;
        weights = refined.weights;
        for rp in refined.parts {
            if rp.corners.is_empty() {
                continue;
            }
            out_parts.push(ReworkedCharPart {
                material: rp.material,
                diffuse: rp.diffuse,
                ambient: rp.ambient,
                unlit_additive: rp.unlit_additive,
                corners: rp.corners.into_iter().map(|(vi, uv0, _)| (vi as u32, uv0)).collect(),
                is_liquid_glass: rp.is_liquid_glass,
            });
        }
    } else {
        // Safe fallback preserving body geometry with smooth area-weighted normals.
        vertices = orig_verts.to_vec();
        normals = vec![Vec3::ZERO; orig_verts.len()];
        weights = orig_weights.to_vec();
        for (i, op) in orig_parts.iter().enumerate() {
            let kept = &filtered_corners[i];
            if kept.is_empty() {
                continue;
            }
            for tri in kept.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
                let an = (vertices[i1] - vertices[i0]).cross(vertices[i2] - vertices[i0]);
                normals[i0] += an;
                normals[i1] += an;
                normals[i2] += an;
            }
            out_parts.push(ReworkedCharPart {
                material: mat_overrides[i],
                diffuse: op.diffuse,
                ambient: op.ambient,
                unlit_additive: op.unlit_additive,
                corners: kept.iter().map(|&(vi, uv0, _)| (vi as u32, uv0)).collect(),
                is_liquid_glass: op.is_liquid_glass,
            });
        }
        for n in &mut normals {
            *n = n.normalize_or(Vec3::Z);
        }
    }

    // Append Cycles-baked Leptys Sniper Blunderbuss Rifle skinned 100% to `bone 12`.
    let gun_mat = get_or_register_atlas_material(
        scene,
        LEPTYS_SNIPER_GUN_ALBEDO_TEX_PATH,
        LEPTYS_SNIPER_GUN_PBR_TEX_PATH,
        baked_leptys_sniper_gun_textures(),
        1.50,
        1.22,
    );
    let gun = parsed_leptys_sniper_gun();
    let gun_tris: usize = gun.parts.iter().map(|p| p.tris.len()).sum();
    let mut gun_corners = Vec::with_capacity(gun_tris * 3);
    let mut gun_vmap: HashMap<(usize, usize), u32> = HashMap::with_capacity(gun_tris);

    for part in &gun.parts {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *gun_vmap.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(gun.positions[vi]);
                    normals.push(gun.normals[ni]);
                    weights.push(vec![(12u8, 1.0)]);
                    idx
                });
                gun_corners.push((out_idx, gun.uvs[ti]));
            }
        }
    }

    out_parts.push(ReworkedCharPart {
        material: gun_mat,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners: gun_corners,
        is_liquid_glass: false,
    });

    Some(ReworkedCharacterMesh { vertices, normals, weights, parts: out_parts })
}

// =============================================================================
// 2. Bay #69: Hoodstyler (Hoodstormer) 7-Bone Gear Pack (Slot 1 ONLY)
// =============================================================================

/// 7-bone Cycles-baked rework for the **Hoodstyler (Hoodstormer) Gear Pack**
/// (`NIN_m_NewStic`, Slot 1 ONLY, `charact/cagoustic01.gf`, `bones = 7`),
/// leaving Ubisoft's Slot 0 character body untouched.
pub(super) fn try_build_hoodstyler_gear_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 7 || orig_mesh.vertices.len() < 150 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 1.8 || sz.x > 3.8 || sz.y < 1.8 || sz.y > 4.0 || sz.z < 1.0 || sz.z > 2.5 {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        HOODSTYLER_GEAR_ALBEDO_TEX_PATH,
        HOODSTYLER_GEAR_PBR_TEX_PATH,
        baked_hoodstyler_gear_textures(),
        1.40,
        1.22,
    );
    let parsed = parsed_hoodstyler_gear();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let bone_idx: u8 = if part.name.starts_with("b01_") {
            1
        } else if part.name.starts_with("b02_") {
            2
        } else if part.name.starts_with("b03_") {
            3
        } else if part.name.starts_with("b04_") {
            4
        } else if part.name.starts_with("b05_") {
            5
        } else if part.name.starts_with("b06_") {
            6
        } else {
            0
        };
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((bone_idx, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    weights.push(vec![(bone_idx, 1.0)]);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
        }
    }

    Some(ReworkedCharacterMesh {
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
    })
}

// =============================================================================
// 3. Bay #73: Heckler (Hoodlock) 4-Bone Armor, Cannon & Pull-Trigger Crane
// =============================================================================

/// 4-bone Cycles-baked rework for the **Heckler (Hoodlock) Armor, Siege Cannon &
/// Pull-Trigger Crane** (`NIN_m_Hrolk`, Slot 1 ONLY, `charact/hrolkhelmet.gf`,
/// `bones = 4`), leaving Ubisoft's Slot 0 character body on its smoothed `char_pbr` mesh.
///
/// The 3D forged-steel pull-chain (`b03_pull_chain`) smoothly blends skin weights along
/// Z between `bone 3` (crane eyelet at `z = +4.38`) and `bone 2` (pull-handle shackle
/// at `z = +2.36`) so pulling and swinging animations keep every link anchored seamlessly.
pub(super) fn try_build_heckler_gear_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 4 || orig_mesh.vertices.len() < 80 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 3.4 || sz.x > 7.2 || sz.y < 3.8 || sz.y > 8.0 || sz.z < 5.0 || sz.z > 9.5 {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        HECKLER_GEAR_ALBEDO_TEX_PATH,
        HECKLER_GEAR_PBR_TEX_PATH,
        baked_heckler_gear_textures(),
        1.40,
        1.24,
    );
    let parsed = parsed_heckler_gear();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let is_pull_chain = part.name == "b03_pull_chain";
        let part_tag: u8 = if is_pull_chain {
            10
        } else if part.name.starts_with("b01_") {
            1
        } else if part.name.starts_with("b02_") {
            2
        } else if part.name.starts_with("b03_") {
            3
        } else {
            0
        };

        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((part_tag, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    let pos = parsed.positions[vi];
                    vertices.push(pos);
                    normals.push(parsed.normals[ni]);
                    let w = if is_pull_chain {
                        let t = ((pos.z - 2.36) / (4.38 - 2.36)).clamp(0.0, 1.0);
                        if t >= 0.995 {
                            vec![(3u8, 1.0)]
                        } else if t <= 0.005 {
                            vec![(2u8, 1.0)]
                        } else {
                            vec![(3u8, t), (2u8, 1.0 - t)]
                        }
                    } else {
                        vec![(part_tag, 1.0)]
                    };
                    weights.push(w);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
        }
    }

    Some(ReworkedCharacterMesh {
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enemy_gear_pack2_meshes_and_atlases_valid() {
        let sniper = parsed_leptys_sniper_gun();
        let styler = parsed_hoodstyler_gear();
        let heckler = parsed_heckler_gear();

        let st: usize = sniper.parts.iter().map(|p| p.tris.len()).sum();
        let ht: usize = styler.parts.iter().map(|p| p.tris.len()).sum();
        let kt: usize = heckler.parts.iter().map(|p| p.tris.len()).sum();
        assert!((1000..=3200).contains(&st), "leptys_sniper_gun tris={st}");
        assert!((1800..=4200).contains(&ht), "hoodstyler_gear tris={ht}");
        assert!((1800..=4200).contains(&kt), "heckler_gear tris={kt}");

        for req in ["b12_stock", "b12_barrel", "b12_receiver", "b12_scope"] {
            assert!(sniper.parts.iter().any(|p| p.name == req && !p.tris.is_empty()), "missing sniper part {req}");
        }
        for req in [
            "b00_jetpack",
            "b01_crane_arm",
            "b02_cannon_breech",
            "b03_cannon_barrel",
            "b04_pulley_chain",
            "b05_pull_handle",
            "b06_rotor_assembly",
        ] {
            assert!(styler.parts.iter().any(|p| p.name == req && !p.tris.is_empty()), "missing hoodstyler part {req}");
        }
        for req in [
            "b00_armor_cuirass",
            "b00_colander_helm",
            "b00_cannon_turret",
            "b01_cannon_barrel",
            "b02_pull_handle",
            "b03_crane_mast",
            "b03_pull_chain",
        ] {
            assert!(heckler.parts.iter().any(|p| p.name == req && !p.tris.is_empty()), "missing heckler part {req}");
        }

        for (label, tex) in [
            ("leptys_sniper_gun", baked_leptys_sniper_gun_textures()),
            ("hoodstyler_gear", baked_hoodstyler_gear_textures()),
            ("heckler_gear", baked_heckler_gear_textures()),
        ] {
            assert!(!tex.albedo_emissive_mips.is_empty(), "{label} empty albedo mips");
            assert!(!tex.normal_pbr_mips.is_empty(), "{label} empty pbr mips");
            let pbr = &tex.normal_pbr_mips[0];
            assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            // Verify non-constant tangent normal X/Y, metallic, roughness channels (guards against GPU OOM blank bake)
            for ch in 0..4 {
                let mut lo = 255u8;
                let mut hi = 0u8;
                for px in pbr.chunks_exact(4) {
                    lo = lo.min(px[ch]);
                    hi = hi.max(px[ch]);
                }
                assert!(hi.saturating_sub(lo) >= 40, "{label} pbr channel {ch} range too flat: {lo}..{hi}");
            }
        }
    }
}
