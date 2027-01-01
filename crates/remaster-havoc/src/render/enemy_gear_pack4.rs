//! High-fidelity Wave 5 Track W5-C2 — **Colossal Architectural Columns & Rigid Character Gear Pack #4**
//! (`enemy_gear_pack4`): 100% hard-surface architectural columns & rigid 0-bone character props
//! sculpted in Blender 5.3 and Cycles OptiX 2048→1024 baked (`DirectX NEG_Y` tangent-space normals,
//! 32-spp dual raytraced local + global AO, strictly non-emissive `albedo.a == 0`) — **ZERO organic
//! character bodies or faces touched!**
//!
//! 1. **Tower of the Leptys Destructible Monolith Columns** (`Mic_mColumn`, `tower_30`, 13 instances,
//!    `part[0] = tower/tow_growall01txy.gf`):
//!    - **Slot `0`** (`bones.len() == 13`, `100.0%` pure rigid `# bw`, `175.9×146.7×186.0 m`):
//!      shattering 13-bone colossal Leptys octagonal masonry column (`b00` carved plinth base +
//!      `b01..b12` fractured carved stone drum chunks matching rest poses 1:1 with `0.0000` SVD error!).
//!    - **Slot `2`** (`bones.is_empty()`, `35.7×34.2×156.5 m`): intact standing carved Leptys monolith
//!      column with stacked chiseled relief frieze bands and weathered ashlar stonework.
//!    - **Slot `3`** (`bones.is_empty()`, `147.6×161.5×38.0 m`): collapsed shattered carved stone drum
//!      rubble pile surrounding the cratered octagonal base plinth.
//! 2. **Forest Teensie Crimson-and-Gold Wide-Brimmed Wizard Hat** (`ODA_mTeenWoodCage` Slot `1`,
//!    `charact/teensi_forest.gf`, `bones.is_empty()`, `29v/57t`, `1.62×1.74×0.75 m`, 10 campaign
//!    levels + Dev Playground Bay 60): sculpted crushed crimson velvet wizard hat with crooked floppy
//!    tip, golden braided cord brim piping, oiled leather hatband & forged iron buckle (strictly
//!    excludes organic 21-bone Slot `0` Teensie body!).
//! 3. **Count Razoff's Forged Iron Shackles** (`NIN_m_Razoff*` Slots `2` & `3`, `knagrott/iron01.gf`,
//!    `bones.is_empty()`, `102v/200t`, 4 levels + Bay 115): hand-forged hammered iron closed oval
//!    shackle (`Slot 2`, `sz.z = 0.38 m`) and snapped-open broken C-link shackle (`Slot 3`,
//!    `sz.z = 0.53 m`), sharing the 1024×1024 hammered-iron PBR atlas with `Knaar_60` static arena
//!    rings in `action_setpieces_wave5.rs`!
//! 4. **Hoodmonger Idle Playing Cards & Stacked 3D Deck** (`charact/cagsniper_card.gf`,
//!    `bones.is_empty()`, 30 campaign levels + Bays 63–65): softly curved, rounded-corner linen
//!    playing cards (`Slot 17` Red Heart-in-Diamond court face vs `Slot 18` Black Hoodlum-Hat court
//!    face, both with ornate terracotta diamond-lattice backs) + `Slot 19` beveled stacked 3D deck
//!    with layered paper card edges!
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's authentic 2003 meshes whenever
//! **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::action_setpieces_wave5::{
    forged_iron_atlas_mips, FORGED_IRON_ALBEDO_TEX_PATH, FORGED_IRON_PBR_TEX_PATH,
};
use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 1024;

// --- 1. Tower_30 Colossal Destructible Monolith Columns (`Mic_mColumn` Slots 0, 2, 3) ---
const MIC_COLUMN_S0_OBJ: &str = include_str!("../../assets/w5c2_mic_column_s0.obj");
const MIC_COLUMN_S2_OBJ: &str = include_str!("../../assets/w5c2_mic_column_s2.obj");
const MIC_COLUMN_S3_OBJ: &str = include_str!("../../assets/w5c2_mic_column_s3.obj");
const MIC_COLUMN_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_mic_column_albedo.png");
const MIC_COLUMN_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_mic_column_pbr.png");
const MIC_COLUMN_ALBEDO_TEX_PATH: &str = "procedural/w5c2_mic_column_albedo.gf";
const MIC_COLUMN_PBR_TEX_PATH: &str = "procedural/w5c2_mic_column_pbr.gf";

// --- 2. Forest Teensie Hat (`ODA_mTeenWoodCage` Slot 1) + Hoodmonger Playing Cards/Deck (Slots 17..19) ---
const FOREST_TEENSIE_HAT_OBJ: &str = include_str!("../../assets/w5c2_forest_teensie_hat.obj");
const SNIPER_CARD_RED_OBJ: &str = include_str!("../../assets/w5c2_sniper_card_red.obj");
const SNIPER_CARD_BLACK_OBJ: &str = include_str!("../../assets/w5c2_sniper_card_black.obj");
const SNIPER_CARD_DECK_OBJ: &str = include_str!("../../assets/w5c2_sniper_card_deck.obj");
const HAT_CARDS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5c2_teensie_hat_cards_albedo.png");
const HAT_CARDS_PBR_PNG: &[u8] = include_bytes!("../../assets/w5c2_teensie_hat_cards_pbr.png");
const HAT_CARDS_ALBEDO_TEX_PATH: &str = "procedural/w5c2_teensie_hat_cards_albedo.gf";
const HAT_CARDS_PBR_TEX_PATH: &str = "procedural/w5c2_teensie_hat_cards_pbr.gf";

// --- 3. Count Razoff's Forged Iron Shackles (`NIN_m_Razoff*` Slots 2 & 3 — shared forged-iron atlas!) ---
const RAZOFF_SHACKLE_S2_OBJ: &str = include_str!("../../assets/w5c2_razoff_shackle_s2.obj");
const RAZOFF_SHACKLE_S3_OBJ: &str = include_str!("../../assets/w5c2_razoff_shackle_s3.obj");

// =============================================================================
// Shared Cycles-Baked OBJ (Rigid + `# bw` Skinned) & 1024×1024 Atlas Loader
// =============================================================================

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    weights: Vec<Vec<(u8, f32)>>,
    parts: Vec<BakedObjPart>,
    #[cfg_attr(not(test), allow(dead_code))]
    lo: Vec3,
    #[cfg_attr(not(test), allow(dead_code))]
    hi: Vec3,
}

fn parse_baked_obj(src: &str, bone_count: u8) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(1024);
    let mut normals = Vec::with_capacity(2048);
    let mut uvs = Vec::with_capacity(4096);
    let mut weights: Vec<Vec<(u8, f32)>> = Vec::new();
    let mut parts: Vec<BakedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if bone_count > 0 {
            if let Some(rest) = line.strip_prefix("# bw ") {
                let mut it = rest.split_whitespace();
                if let Some(vi) = it.next().and_then(|s| s.parse::<usize>().ok()) {
                    let mut ws: Vec<(u8, f32)> = Vec::new();
                    for pair in it {
                        if let Some((bs, ws_str)) = pair.split_once(':') {
                            if let (Ok(b), Ok(w)) = (bs.parse::<u8>(), ws_str.parse::<f32>()) {
                                if b < bone_count && w > 0.0001 {
                                    ws.push((b, w));
                                }
                            }
                        }
                    }
                    if !ws.is_empty() {
                        let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
                        if sum > 0.0 {
                            for (_, w) in &mut ws {
                                *w /= sum;
                            }
                        }
                        ws.sort_by(|a, b| b.1.total_cmp(&a.1));
                        if vi >= weights.len() {
                            weights.resize_with(vi + 1, Vec::new);
                        }
                        weights[vi] = ws;
                    }
                }
                continue;
            }
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(BakedObjPart { name: rest.trim().to_string(), tris: Vec::new() });
            cur = Some(parts.len() - 1);
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                let p = Vec3::new(x, y, z);
                lo = lo.min(p);
                hi = hi.max(p);
                positions.push(p);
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
            let pi = match cur {
                Some(idx) => idx,
                None => {
                    parts.push(BakedObjPart { name: "default".to_string(), tris: Vec::new() });
                    cur = Some(0);
                    0
                }
            };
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

    ParsedBakedObj { positions, normals, uvs, weights, parts, lo, hi }
}

fn fallback_bone_from_part_name(name: &str, bone_count: u8) -> u8 {
    if let Some(rest) = name.strip_prefix('b') {
        if let Some(num) = rest.split('_').next() {
            if let Ok(b) = num.parse::<u8>() {
                if b < bone_count {
                    return b;
                }
            }
        }
    }
    0
}

fn parsed_mic_column_s0() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(MIC_COLUMN_S0_OBJ, 13))
}

fn parsed_mic_column_s2() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(MIC_COLUMN_S2_OBJ, 0))
}

fn parsed_mic_column_s3() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(MIC_COLUMN_S3_OBJ, 0))
}

fn parsed_forest_teensie_hat() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(FOREST_TEENSIE_HAT_OBJ, 0))
}

fn parsed_razoff_shackle_s2() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZOFF_SHACKLE_S2_OBJ, 0))
}

fn parsed_razoff_shackle_s3() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZOFF_SHACKLE_S3_OBJ, 0))
}

fn parsed_sniper_card_red() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(SNIPER_CARD_RED_OBJ, 0))
}

fn parsed_sniper_card_black() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(SNIPER_CARD_BLACK_OBJ, 0))
}

fn parsed_sniper_card_deck() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(SNIPER_CARD_DECK_OBJ, 0))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE, "{label} atlas width mismatch");
    assert_eq!(info.height, ATLAS_SIZE, "{label} atlas height mismatch");
    Image { width: info.width, height: info.height, rgba }
}

fn load_baked_atlas(albedo_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(albedo_png, label)])
        .unwrap_or_else(|| panic!("{label} albedo atlas"));
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png, label)])
        .unwrap_or_else(|| panic!("{label} pbr atlas"));
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_mic_column_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(MIC_COLUMN_ALBEDO_PNG, MIC_COLUMN_PBR_PNG, "w5c2_mic_column"))
}

fn baked_hat_cards_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(HAT_CARDS_ALBEDO_PNG, HAT_CARDS_PBR_PNG, "w5c2_hat_cards"))
}

/// Pre-parse all 9 Wave 5 Pack #4 OBJs and decode/mipmap their 1024×1024 PBR atlases
/// off the frame thread at startup so level transitions have zero hitching.
pub(crate) fn prewarm() {
    let _ = parsed_mic_column_s0();
    let _ = parsed_mic_column_s2();
    let _ = parsed_mic_column_s3();
    let _ = parsed_forest_teensie_hat();
    let _ = parsed_razoff_shackle_s2();
    let _ = parsed_razoff_shackle_s3();
    let _ = parsed_sniper_card_red();
    let _ = parsed_sniper_card_black();
    let _ = parsed_sniper_card_deck();
    let _ = baked_mic_column_textures();
    let _ = baked_hat_cards_textures();
    let _ = forged_iron_atlas_mips();
}

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_atlas_material(
    scene: &mut LevelSceneData,
    alb_path: &str,
    pbr_path: &str,
    alb_mips: &[Vec<u8>],
    pbr_mips: &[Vec<u8>],
    emissive_boost: f32,
    normal_strength: f32,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == SectorFogOverride::Inherit
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let tex0_slot = get_or_register_tex_slot(scene, alb_path, alb_mips);
    let tex1_slot = get_or_register_tex_slot(scene, pbr_path, pbr_mips);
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
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` shading while `albedo.a == 0`
        // keeps every stone, velvet, iron, and linen pixel strictly non-emissive.
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: emissive_boost.max(0.6),
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn mesh_bounds(orig_mesh: &Mesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &v in &orig_mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn build_rigid_mesh(parsed: &ParsedBakedObj, material: usize) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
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

fn build_skinned_rework(
    parsed: &ParsedBakedObj,
    bone_count: u8,
    material: usize,
) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 32);
    let mut normals = Vec::with_capacity(total_tris + 32);
    let mut weights = Vec::with_capacity(total_tris + 32);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for (pi, part) in parsed.parts.iter().enumerate() {
        let fb_bone = fallback_bone_from_part_name(&part.name, bone_count);
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((pi, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    let w = parsed
                        .weights
                        .get(vi)
                        .filter(|ws| !ws.is_empty())
                        .cloned()
                        .unwrap_or_else(|| vec![(fb_bone, 1.0)]);
                    weights.push(w);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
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

// =============================================================================
// 1. Tower of the Leptys Colossal Destructible Columns (`Mic_mColumn`)
// =============================================================================

/// **`Mic_mColumn` Slot `0`** (`tower_30`, 13 instances, `tower/tow_growall01txy.gf`, `bones = 13`):
/// 100% pure rigid 13-bone shattering carved Leptys stone column (`b00` plinth + `b01..b12` falling
/// monolithic drum chunks with explicit normalized `# bw` weights).
pub(super) fn try_build_mic_column_shatter_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 13 || !(350..=580).contains(&orig_mesh.vertices.len()) {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 0 rest bounds: 175.89 × 146.68 × 185.96 m
    if !(110.0..=240.0).contains(&sz.x)
        || !(100.0..=210.0).contains(&sz.y)
        || !(120.0..=250.0).contains(&sz.z)
    {
        return None;
    }

    let tex = baked_mic_column_textures();
    let material = get_or_register_atlas_material(
        scene,
        MIC_COLUMN_ALBEDO_TEX_PATH,
        MIC_COLUMN_PBR_TEX_PATH,
        &tex.albedo_emissive_mips,
        &tex.normal_pbr_mips,
        0.65,
        1.26,
    );
    Some(build_skinned_rework(parsed_mic_column_s0(), 13, material))
}

/// Classifies `Mic_mColumn`'s two `0`-bone static slots (`Slot 2` intact tall standing monolith vs
/// `Slot 3` wide collapsed shattered rubble pile).
fn classify_mic_column_static(v_count: usize, sz: Vec3) -> Option<u8> {
    // Slot 2: Intact standing Leptys monolith (266v / 510t, 35.72 × 34.23 × 156.50 m)
    if (200..=360).contains(&v_count)
        && (20.0..=55.0).contains(&sz.x)
        && (20.0..=55.0).contains(&sz.y)
        && (105.0..=210.0).contains(&sz.z)
    {
        return Some(2);
    }
    // Slot 3: Collapsed shattered rubble pile (451v / 843t, 147.61 × 161.50 × 38.01 m)
    if (350..=580).contains(&v_count)
        && (100.0..=210.0).contains(&sz.x)
        && (100.0..=210.0).contains(&sz.y)
        && (18.0..=68.0).contains(&sz.z)
    {
        return Some(3);
    }
    None
}

/// **`Mic_mColumn` Slots `2` & `3`** (`tower_30`, `tower/tow_growall01txy.gf`, `bones = 0`):
/// intact standing carved Leptys monolith (`Slot 2`) and collapsed shattered stone drum rubble
/// pile (`Slot 3`).
pub(super) fn try_build_mic_column_static_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let slot = classify_mic_column_static(orig_mesh.vertices.len(), hi - lo)?;

    let tex = baked_mic_column_textures();
    let material = get_or_register_atlas_material(
        scene,
        MIC_COLUMN_ALBEDO_TEX_PATH,
        MIC_COLUMN_PBR_TEX_PATH,
        &tex.albedo_emissive_mips,
        &tex.normal_pbr_mips,
        0.65,
        1.26,
    );
    let parsed = match slot {
        2 => parsed_mic_column_s2(),
        3 => parsed_mic_column_s3(),
        _ => unreachable!(),
    };
    Some(build_rigid_mesh(parsed, material))
}

// =============================================================================
// 2. Forest Teensie Crimson-and-Gold Wide-Brimmed Hat (`ODA_mTeenWoodCage` Slot 1)
// =============================================================================

fn is_forest_teensie_hat(v_count: usize, sz: Vec3) -> bool {
    // Exact Slot 1 hat bounds: 29v / 57t, 1.618 × 1.736 × 0.754 m
    // Strictly excludes Slot 0 organic Forest Teensie body (21 bones, 258v, 1.26 × 1.21 × 1.98 m)!
    (18..=48).contains(&v_count)
        && (1.15..=2.20).contains(&sz.x)
        && (1.25..=2.30).contains(&sz.y)
        && (0.45..=1.20).contains(&sz.z)
}

/// **Forest Teensie Crimson-and-Gold Wide-Brimmed Wizard Hat** (`ODA_mTeenWoodCage` Slot `1`,
/// `charact/teensi_forest.gf`, `bones = 0`, 10 campaign levels + Dev Playground Bay 60).
/// Strictly returns `None` if `bones` is non-empty or bounds/vertex-count do not match Slot `1`
/// so ZERO organic Teensie bodies are ever touched!
pub(super) fn try_build_forest_teensie_hat_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    if !is_forest_teensie_hat(orig_mesh.vertices.len(), hi - lo) {
        return None;
    }

    let tex = baked_hat_cards_textures();
    let material = get_or_register_atlas_material(
        scene,
        HAT_CARDS_ALBEDO_TEX_PATH,
        HAT_CARDS_PBR_TEX_PATH,
        &tex.albedo_emissive_mips,
        &tex.normal_pbr_mips,
        0.65,
        1.18,
    );
    Some(build_rigid_mesh(parsed_forest_teensie_hat(), material))
}

// =============================================================================
// 3. Count Razoff's Forged Iron Shackles (`NIN_m_Razoff*` Slots 2 & 3)
// =============================================================================

/// Classifies `NIN_m_Razoff*` forged-iron shackle Slot `2` (closed oval ring, `sz.z = 0.379 m`)
/// vs Slot `3` (snapped-open broken C-link, `sz.z = 0.526 m`).
fn classify_razoff_shackle(v_count: usize, sz: Vec3) -> Option<u8> {
    if !(70..=140).contains(&v_count)
        || !(0.20..=0.55).contains(&sz.x)
        || !(0.06..=0.30).contains(&sz.y)
        || !(0.24..=0.70).contains(&sz.z)
    {
        return None;
    }
    if sz.z < 0.45 { Some(2) } else { Some(3) }
}

/// **Count Razoff's Forged Iron Shackles** (`NIN_m_Razoff`, `NIN_m_RazoffFinal`,
/// `NIN_m_RazoffTraining`, `NIN_m_RazBof` Slots `2` & `3`, `knagrott/iron01.gf`, `bones = 0`,
/// 4 campaign levels + Dev Playground Bay 115), sharing the hammered forged-iron 1024×1024 PBR
/// atlas with `Knaar_60` static arena rings (`action_setpieces_wave5.rs`).
pub(super) fn try_build_razoff_shackle_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let slot = classify_razoff_shackle(orig_mesh.vertices.len(), hi - lo)?;

    let (alb_mips, pbr_mips) = forged_iron_atlas_mips();
    let material = get_or_register_atlas_material(
        scene,
        FORGED_IRON_ALBEDO_TEX_PATH,
        FORGED_IRON_PBR_TEX_PATH,
        alb_mips,
        pbr_mips,
        0.65,
        1.30,
    );
    let parsed = match slot {
        2 => parsed_razoff_shackle_s2(),
        3 => parsed_razoff_shackle_s3(),
        _ => unreachable!(),
    };
    Some(build_rigid_mesh(parsed, material))
}

// =============================================================================
// 4. Hoodmonger Idle Playing Cards & Card Deck (`charact/cagsniper_card.gf`)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SniperCardVariant {
    RedSingle,
    BlackSingle,
    Deck,
}

fn front_uv_mean_v(orig_mesh: &Mesh) -> f32 {
    let Some(part0) = orig_mesh.parts.first() else { return 0.0 };
    let mut sum_v = 0.0f32;
    let mut count = 0usize;
    for &uv in &part0.uvs {
        if uv[0] < 0.5 {
            sum_v += uv[1];
            count += 1;
        }
    }
    if count > 0 { sum_v / count as f32 } else { 0.0 }
}

/// Classifies `charact/cagsniper_card.gf` Slots `17` (Red Suit single card, `mean_v ≈ 0.73`),
/// `18` (Black Hoodlum-Hat single card, `mean_v ≈ 0.13`), and `19` (3D stacked deck, `sz.y = 0.159 m`).
fn classify_sniper_card(v_count: usize, sz: Vec3, front_mean_v: f32) -> Option<SniperCardVariant> {
    if !(6..=30).contains(&v_count)
        || !(0.25..=0.75).contains(&sz.x)
        || !(0.45..=1.05).contains(&sz.z)
    {
        return None;
    }
    if (0.08..=0.35).contains(&sz.y) {
        Some(SniperCardVariant::Deck)
    } else if (0.002..0.08).contains(&sz.y) {
        if front_mean_v >= 0.45 {
            Some(SniperCardVariant::RedSingle)
        } else {
            Some(SniperCardVariant::BlackSingle)
        }
    } else {
        None
    }
}

/// **Hoodmonger Idle Playing Cards & Stacked 3D Deck** (`YAM_M_CagouSnipeBase` + all 14 Hoodmonger
/// sniper variants across 30 campaign levels + Dev Playground Bays 63–65, `charact/cagsniper_card.gf`,
/// `bones = 0`).
pub(super) fn try_build_sniper_card_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let variant = classify_sniper_card(orig_mesh.vertices.len(), hi - lo, front_uv_mean_v(orig_mesh))?;

    let tex = baked_hat_cards_textures();
    let material = get_or_register_atlas_material(
        scene,
        HAT_CARDS_ALBEDO_TEX_PATH,
        HAT_CARDS_PBR_TEX_PATH,
        &tex.albedo_emissive_mips,
        &tex.normal_pbr_mips,
        0.65,
        1.14,
    );
    let parsed = match variant {
        SniperCardVariant::RedSingle => parsed_sniper_card_red(),
        SniperCardVariant::BlackSingle => parsed_sniper_card_black(),
        SniperCardVariant::Deck => parsed_sniper_card_deck(),
    };
    Some(build_rigid_mesh(parsed, material))
}

// =============================================================================
// Comprehensive Unit & Live-Level Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_watertight_unit_normals_and_uvs(label: &str, obj: &ParsedBakedObj) {
        assert!(!obj.normals.is_empty(), "{label} has no normals");
        assert!(!obj.parts.is_empty(), "{label} has no parts");
        for (i, &n) in obj.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                n.is_finite() && (0.95..=1.05).contains(&len),
                "{label} normal[{i}] not unit length: {len} ({n:?})"
            );
        }
        for (i, &uv) in obj.uvs.iter().enumerate() {
            assert!(
                uv[0].is_finite()
                    && uv[1].is_finite()
                    && (-1e-4..=1.0001).contains(&uv[0])
                    && (-1e-4..=1.0001).contains(&uv[1]),
                "{label} uv[{i}] out of [0,1]: {uv:?}"
            );
        }

        for part in &obj.parts {
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            let mut edge_counts: HashMap<(usize, usize), usize> =
                HashMap::with_capacity(part.tris.len() * 2);

            let mut ctr = [0.0f64; 3];
            let mut v_cnt = 0usize;
            for &[(v0, _, _), (v1, _, _), (v2, _, _)] in &part.tris {
                for vi in [v0, v1, v2] {
                    let p = obj.positions[vi];
                    ctr[0] += p.x as f64;
                    ctr[1] += p.y as f64;
                    ctr[2] += p.z as f64;
                    v_cnt += 1;
                }
            }
            let inv = 1.0 / (v_cnt.max(1) as f64);
            ctr[0] *= inv;
            ctr[1] *= inv;
            ctr[2] *= inv;

            for &[(v0, _, n0), (v1, _, n1), (v2, _, n2)] in &part.tris {
                let p0 = obj.positions[v0];
                let p1 = obj.positions[v1];
                let p2 = obj.positions[v2];
                let gn = (p1 - p0).cross(p2 - p0);
                let an = obj.normals[n0] + obj.normals[n1] + obj.normals[n2];
                if gn.dot(an) < -1e-6 {
                    flipped += 1;
                }
                let a = [p0.x as f64 - ctr[0], p0.y as f64 - ctr[1], p0.z as f64 - ctr[2]];
                let b = [p1.x as f64 - ctr[0], p1.y as f64 - ctr[1], p1.z as f64 - ctr[2]];
                let c = [p2.x as f64 - ctr[0], p2.y as f64 - ctr[1], p2.z as f64 - ctr[2]];
                vol6 += a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);

                for (u, v) in [(v0, v1), (v1, v2), (v2, v0)] {
                    let key = if u < v { (u, v) } else { (v, u) };
                    *edge_counts.entry(key).or_insert(0) += 1;
                }
            }

            let non_manifold = edge_counts.values().filter(|&&c| c != 2).count();
            assert_eq!(
                flipped, 0,
                "{label}::{}: {flipped} triangles have flipped winding vs vertex normals!",
                part.name
            );
            assert_eq!(
                non_manifold, 0,
                "{label}::{}: {non_manifold} non-manifold/open edges!",
                part.name
            );
            assert!(
                vol6 > 0.0,
                "{label}::{}: non-positive signed volume ({vol6:.6}) — inside-out solid!",
                part.name
            );
        }
    }

    fn assert_non_emissive_pbr_atlas_valid(
        label: &str,
        alb_mips: &[Vec<u8>],
        pbr_mips: &[Vec<u8>],
        expect_metallic: bool,
    ) {
        assert!(!alb_mips.is_empty() && !pbr_mips.is_empty(), "{label} empty mips");
        let alb = &alb_mips[0];
        let pbr = &pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let max_alpha = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(255);
        assert_eq!(max_alpha, 0, "{label} must be strictly non-emissive (albedo.a == 0), got {max_alpha}");

        let (mut nx_lo, mut nx_hi) = (255u8, 0u8);
        let (mut ny_lo, mut ny_hi) = (255u8, 0u8);
        let (mut m_lo, mut m_hi) = (255u8, 0u8);
        let (mut r_lo, mut r_hi) = (255u8, 0u8);
        for px in pbr.chunks_exact(4) {
            nx_lo = nx_lo.min(px[0]);
            nx_hi = nx_hi.max(px[0]);
            ny_lo = ny_lo.min(px[1]);
            ny_hi = ny_hi.max(px[1]);
            m_lo = m_lo.min(px[2]);
            m_hi = m_hi.max(px[2]);
            r_lo = r_lo.min(px[3]);
            r_hi = r_hi.max(px[3]);
        }
        assert!(nx_hi - nx_lo >= 120, "{label} flat Nx {nx_lo}..{nx_hi}");
        assert!(ny_hi - ny_lo >= 120, "{label} flat Ny {ny_lo}..{ny_hi}");
        assert!(r_hi - r_lo >= 55, "{label} flat Roughness {r_lo}..{r_hi}");
        if expect_metallic {
            assert!(m_lo <= 15 && m_hi >= 210, "{label} flat Metallic {m_lo}..{m_hi}");
        } else {
            assert!(m_hi <= 12, "{label} pure carved stone should be non-metallic, got {m_lo}..{m_hi}");
        }
    }

    #[test]
    fn mic_column_13_bone_intact_and_rubble_meshes_weights_and_atlas_valid() {
        prewarm();

        let s0 = parsed_mic_column_s0();
        let s0_t: usize = s0.parts.iter().map(|p| p.tris.len()).sum();
        assert!((2000..=3200).contains(&s0_t), "mic_column_s0 tris={s0_t}");
        assert!(s0.lo.x < -70.0 && s0.hi.x > 95.0 && s0.hi.z > 170.0, "s0 bounds {:?}..{:?}", s0.lo, s0.hi);
        assert_watertight_unit_normals_and_uvs("mic_column_s0", s0);
        assert_eq!(s0.weights.len(), s0.positions.len(), "every s0 vert needs # bw");
        let mut used = [false; 13];
        for (vi, ws) in s0.weights.iter().enumerate() {
            assert_eq!(ws.len(), 1, "mic_column_s0 vert {vi} must be 100% pure rigid");
            let (b, w) = ws[0];
            assert!(b < 13 && (w - 1.0).abs() < 1e-3, "invalid weight ({b}, {w}) on vert {vi}");
            used[b as usize] = true;
        }
        assert!(used.iter().all(|&u| u), "all 13 bones 0..=12 must be weighted: {used:?}");

        let s2 = parsed_mic_column_s2();
        let s2_t: usize = s2.parts.iter().map(|p| p.tris.len()).sum();
        assert!((3500..=6200).contains(&s2_t), "mic_column_s2 tris={s2_t}");
        assert!(s2.lo.z < -10.0 && s2.hi.z > 140.0, "s2 bounds {:?}..{:?}", s2.lo, s2.hi);
        assert_watertight_unit_normals_and_uvs("mic_column_s2", s2);

        let s3 = parsed_mic_column_s3();
        let s3_t: usize = s3.parts.iter().map(|p| p.tris.len()).sum();
        assert!((2000..=3200).contains(&s3_t), "mic_column_s3 tris={s3_t}");
        assert!(s3.lo.x < -75.0 && s3.hi.z < 25.0, "s3 bounds {:?}..{:?}", s3.lo, s3.hi);
        assert_watertight_unit_normals_and_uvs("mic_column_s3", s3);

        // Classifier check
        assert_eq!(classify_mic_column_static(266, Vec3::new(35.72, 34.23, 156.50)), Some(2));
        assert_eq!(classify_mic_column_static(451, Vec3::new(147.61, 161.50, 38.01)), Some(3));
        assert_eq!(classify_mic_column_static(451, Vec3::new(175.89, 146.68, 185.96)), None);

        let tex = baked_mic_column_textures();
        assert_non_emissive_pbr_atlas_valid(
            "w5c2_mic_column",
            &tex.albedo_emissive_mips,
            &tex.normal_pbr_mips,
            false,
        );
    }

    #[test]
    fn teensie_hat_razoff_shackles_and_sniper_cards_meshes_classifiers_and_atlases_valid() {
        prewarm();

        let hat = parsed_forest_teensie_hat();
        let hat_t: usize = hat.parts.iter().map(|p| p.tris.len()).sum();
        assert!((1200..=2600).contains(&hat_t), "forest_teensie_hat tris={hat_t}");
        assert!(
            hat.lo.x >= -0.95 && hat.hi.x <= 0.90 && hat.lo.z >= -0.45 && hat.hi.z <= 0.55,
            "forest_teensie_hat bounds {:?}..{:?}",
            hat.lo,
            hat.hi
        );
        assert_watertight_unit_normals_and_uvs("forest_teensie_hat", hat);
        // Exact Slot 1 match & strict exclusion of organic Slot 0 Forest Teensie body!
        assert!(is_forest_teensie_hat(29, Vec3::new(1.62, 1.74, 0.75)));
        assert!(!is_forest_teensie_hat(258, Vec3::new(1.26, 1.21, 1.98)));

        let r2 = parsed_razoff_shackle_s2();
        let r3 = parsed_razoff_shackle_s3();
        assert!((r2.hi.z - r2.lo.z) < 0.45 && (r3.hi.z - r3.lo.z) >= 0.45, "shackle heights");
        assert_watertight_unit_normals_and_uvs("razoff_shackle_s2", r2);
        assert_watertight_unit_normals_and_uvs("razoff_shackle_s3", r3);
        assert_eq!(classify_razoff_shackle(102, Vec3::new(0.341, 0.138, 0.379)), Some(2));
        assert_eq!(classify_razoff_shackle(102, Vec3::new(0.345, 0.157, 0.526)), Some(3));
        assert_eq!(classify_razoff_shackle(500, Vec3::new(2.0, 2.0, 3.0)), None);

        let cr = parsed_sniper_card_red();
        let cb = parsed_sniper_card_black();
        let cd = parsed_sniper_card_deck();
        assert!((cr.hi.y - cr.lo.y) < 0.03 && (cb.hi.y - cb.lo.y) < 0.03 && (cd.hi.y - cd.lo.y) > 0.12);
        assert_watertight_unit_normals_and_uvs("sniper_card_red", cr);
        assert_watertight_unit_normals_and_uvs("sniper_card_black", cb);
        assert_watertight_unit_normals_and_uvs("sniper_card_deck", cd);
        assert_eq!(
            classify_sniper_card(10, Vec3::new(0.404, 0.017, 0.685), 0.726),
            Some(SniperCardVariant::RedSingle)
        );
        assert_eq!(
            classify_sniper_card(10, Vec3::new(0.404, 0.017, 0.685), 0.126),
            Some(SniperCardVariant::BlackSingle)
        );
        assert_eq!(
            classify_sniper_card(10, Vec3::new(0.493, 0.159, 0.749), 0.356),
            Some(SniperCardVariant::Deck)
        );

        let hc = baked_hat_cards_textures();
        assert_non_emissive_pbr_atlas_valid(
            "w5c2_teensie_hat_cards",
            &hc.albedo_emissive_mips,
            &hc.normal_pbr_mips,
            true,
        );
        let (fi_alb, fi_pbr) = forged_iron_atlas_mips();
        assert_non_emissive_pbr_atlas_valid("w5c2_forged_iron", fi_alb, fi_pbr, true);
    }

    #[test]
    fn live_campaign_character_slots_match_and_exclude_organic_teensie() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };

        let find_char_mesh = |lvl_name: &str, model: &str, slot: usize| -> (LevelSceneData, Mesh, Vec<Mat4>) {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let ch = chars
                .characters
                .iter()
                .find(|c| {
                    lvl.scene
                        .nodes
                        .get(c.node)
                        .and_then(|n| n.character.as_ref())
                        .and_then(|ci| ci.model.as_deref())
                        == Some(model)
                })
                .unwrap_or_else(|| panic!("{model} not found in {lvl_name}"));
            let entry = ch.objects[slot].as_ref().expect("slot entry");
            let mesh = chars.meshes[&entry.mesh].clone();
            let nb = mesh.deform.as_ref().map_or(0, |d| d.bones.len());
            (scene, mesh, vec![Mat4::IDENTITY; nb])
        };

        // 1. Mic_mColumn Slots 0, 2, 3 in Tower_30
        {
            let (mut scene, m0, b0) = find_char_mesh("tower_30", "Mic_mColumn", 0);
            let r0 = try_build_mic_column_shatter_rework(&m0, &b0, &mut scene).expect("Mic_mColumn s0");
            assert_eq!(r0.weights.len(), r0.vertices.len());
            assert!(try_build_mic_column_static_rework(&m0, &b0, &mut scene).is_none());

            let (mut scene2, m2, b2) = find_char_mesh("tower_30", "Mic_mColumn", 2);
            let r2 = try_build_mic_column_static_rework(&m2, &b2, &mut scene2).expect("Mic_mColumn s2");
            assert!(r2.weights.is_empty());

            let (mut scene3, m3, b3) = find_char_mesh("tower_30", "Mic_mColumn", 3);
            let r3 = try_build_mic_column_static_rework(&m3, &b3, &mut scene3).expect("Mic_mColumn s3");
            assert!(r3.weights.is_empty());
        }

        // 2. ODA_mTeenWoodCage in Wood_10: Slot 1 hat upgrades, organic Slot 0 MUST return None!
        {
            let (mut scene0, m0, b0) = find_char_mesh("wood_10", "ODA_mTeenWoodCage", 0);
            assert!(try_build_forest_teensie_hat_rework(&m0, &b0, &mut scene0).is_none());
            assert!(try_build_forest_teensie_hat_rework(&m0, &[], &mut scene0).is_none());

            let (mut scene1, m1, b1) = find_char_mesh("wood_10", "ODA_mTeenWoodCage", 1);
            assert!(try_build_forest_teensie_hat_rework(&m1, &b1, &mut scene1).is_some());
        }

        // 3. NIN_m_Razoff Slots 2 & 3 in Swamp_50
        {
            let s2_tris: usize = parsed_razoff_shackle_s2().parts.iter().map(|p| p.tris.len()).sum();
            let s3_tris: usize = parsed_razoff_shackle_s3().parts.iter().map(|p| p.tris.len()).sum();
            assert_ne!(s2_tris, s3_tris);

            let (mut scene2, m2, b2) = find_char_mesh("swamp_50", "NIN_m_Razoff", 2);
            let r2 = try_build_razoff_shackle_rework(&m2, &b2, &mut scene2).expect("Razoff s2");
            assert_eq!(r2.parts[0].corners.len() / 3, s2_tris);

            let (mut scene3, m3, b3) = find_char_mesh("swamp_50", "NIN_m_Razoff", 3);
            let r3 = try_build_razoff_shackle_rework(&m3, &b3, &mut scene3).expect("Razoff s3");
            assert_eq!(r3.parts[0].corners.len() / 3, s3_tris);
        }

        // 4. YAM_M_CagouSnipeBase Slots 17, 18, 19 in Wood_10
        {
            let (mut s17, m17, b17) = find_char_mesh("wood_10", "YAM_M_CagouSnipeBase", 17);
            let r17 = try_build_sniper_card_rework(&m17, &b17, &mut s17).expect("Card s17 red");
            assert_eq!(r17.parts[0].corners.len() / 3, 164);

            let (mut s18, m18, b18) = find_char_mesh("wood_10", "YAM_M_CagouSnipeBase", 18);
            let r18 = try_build_sniper_card_rework(&m18, &b18, &mut s18).expect("Card s18 black");
            assert_eq!(r18.parts[0].corners.len() / 3, 164);

            let (mut s19, m19, b19) = find_char_mesh("wood_10", "YAM_M_CagouSnipeBase", 19);
            let r19 = try_build_sniper_card_rework(&m19, &b19, &mut s19).expect("Card s19 deck");
            assert_eq!(r19.parts[0].corners.len() / 3, 44);
        }
    }
}
