//! High-fidelity Enemy & World Inorganic Gear Pack — SEVEN iconic Rayman 3 inorganic
//! enemy weapons, shields, stilts, crowns, staves & gongs:
//!
//! **Sculta Hard-Surface + MaterialCraft 1024×1024 Atlas (`gear_sculta_{albedo,pbr}.png`):**
//! 1. **Grim Keeper's Battle-Scarred Timber Shield** (`MAT_mBouclius` `obj[1]`,
//!    `charact/bouclius_shield.gf`, `bones = 0`) — `assets/bouclius_shield.sculta` -> `.obj`
//! 2. **Knaaren Ceremonial Cast-Bronze Acoustic Gong** (`ODA_mGong` `obj[0]`,
//!    `charact/gong.gf`, `bones = 0`) — `assets/knaaren_gong.sculta` -> `.obj`
//! 3. **Forest Teensie's Carved Woodland Crook Staff** (`ODA_mTeenWoodCage` `obj[2]`,
//!    `charact/twood_stick.gf`, `bones = 0`) — `assets/teensie_staff.sculta` -> `.obj`
//!
//! **Blender 5.3 Sculpt + OptiX Cycles Atlas (`enemy_gear_{albedo,pbr}.png`):**
//! 4. **Hoodlum Spinneroo's Cast-Iron Wrecking Kettlebell** (`Mic_mCaggarde` `obj[1]`, `bones = 0`)
//! 5. **Hoodboom's Iron-Banded Wooden Stilts** (`LAU_mCagArtilleur` `obj[2]`, `bones = 6`)
//! 6. **Child-King Gumsi's Tribal Stone & Gold Crown** (`LAU_mGumsi` `obj[1]`, `bones = 0`)
//! 7. **Child-King Gumsi's Ceremonial Leptys Sceptre** (`LAU_mGumsi` `obj[3]`, `bones = 0`)

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

// --- Pack B1: Blender Cycles Sculpted Gear (Spinneroo Kettlebell, Hoodboom Stilts, Gumsi Crown/Sceptre) ---
const ENEMY_GEAR_OBJ: &str = include_str!("../../assets/enemy_gear.obj");
const ENEMY_GEAR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/enemy_gear_albedo.png");
const ENEMY_GEAR_PBR_PNG: &[u8] = include_bytes!("../../assets/enemy_gear_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const ENEMY_GEAR_ALBEDO_TEX_PATH: &str = "procedural/enemy_gear_albedo.gf";
const ENEMY_GEAR_PBR_TEX_PATH: &str = "procedural/enemy_gear_pbr.gf";

// --- Pack B2: Sculta Hard-Surface + MaterialCraft Gear (Shield, Gong, Teensie Staff) ---
const BOUCLIUS_SHIELD_OBJ: &str = include_str!("../../assets/bouclius_shield.obj");
const KNAAREN_GONG_OBJ: &str = include_str!("../../assets/knaaren_gong.obj");
const TEENSIE_STAFF_OBJ: &str = include_str!("../../assets/teensie_staff.obj");
const GEAR_SCULTA_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/gear_sculta_albedo.png");
const GEAR_SCULTA_PBR_PNG: &[u8] = include_bytes!("../../assets/gear_sculta_pbr.png");
const GEAR_SCULTA_ALBEDO_TEX_PATH: &str = "procedural/gear_sculta_albedo.gf";
const GEAR_SCULTA_PBR_TEX_PATH: &str = "procedural/gear_sculta_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnemyGearPart {
    SpinnerooKettlebell,
    HoodboomStilts,
    GumsiCrown,
    GumsiSceptre,
}

impl EnemyGearPart {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "spinneroo_kettlebell" => Some(Self::SpinnerooKettlebell),
            "hoodboom_stilts" => Some(Self::HoodboomStilts),
            "gumsi_crown" => Some(Self::GumsiCrown),
            "gumsi_sceptre" => Some(Self::GumsiSceptre),
            _ => None,
        }
    }
}

struct ParsedPart {
    kind: EnemyGearPart,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedEnemyGearObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<ParsedPart>,
}

fn parsed_enemy_gear_obj() -> &'static ParsedEnemyGearObj {
    static CACHE: OnceLock<ParsedEnemyGearObj> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut positions = Vec::with_capacity(6144);
        let mut normals = Vec::with_capacity(12_288);
        let mut uvs = Vec::with_capacity(24_576);
        let mut parts: Vec<ParsedPart> = Vec::new();
        let mut current: Option<usize> = None;

        for raw in ENEMY_GEAR_OBJ.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("o ") {
                if let Some(kind) = EnemyGearPart::from_obj_name(rest.trim()) {
                    parts.push(ParsedPart { kind, tris: Vec::new() });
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
                    uvs.push([u, 1.0 - v]);
                }
            } else if let Some(rest) = line.strip_prefix("f ") {
                let Some(pi) = current else { continue };
                let mut fv = Vec::with_capacity(4);
                for tok in rest.split_whitespace() {
                    let mut segs = tok.split('/');
                    let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    if vi > 0 && vi <= positions.len() && ti > 0 && ti <= uvs.len() && ni > 0 && ni <= normals.len() {
                        fv.push((vi - 1, ti - 1, ni - 1));
                    }
                }
                for k in 1..fv.len().saturating_sub(1) {
                    parts[pi].tris.push([fv[0], fv[k], fv[k + 1]]);
                }
            }
        }
        ParsedEnemyGearObj { positions, normals, uvs, parts }
    })
}

struct ScultaObjPart {
    name: String,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedScultaObj {
    positions: Vec<Vec3>,
    parts: Vec<ScultaObjPart>,
}

fn parse_sculta_obj(src: &str, smooth_cos: f32) -> ParsedScultaObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(4096);
    let mut raw_parts: Vec<(String, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut cur: Option<usize> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            raw_parts.push((rest.trim().to_string(), Vec::new()));
            cur = Some(raw_parts.len() - 1);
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
            let Some(pi) = cur else { continue };
            let mut fv = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    fv.push((vi - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                raw_parts[pi].1.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    let mut parts = Vec::with_capacity(raw_parts.len());
    for (name, rtris) in raw_parts {
        let mut acc: HashMap<(i32, i32, i32), Vec3> = HashMap::with_capacity(rtris.len());
        let pkey = |p: Vec3| ((p.x * 5000.0).round() as i32, (p.y * 5000.0).round() as i32, (p.z * 5000.0).round() as i32);
        for tri in &rtris {
            let (p0, p1, p2) = (positions[tri[0].0], positions[tri[1].0], positions[tri[2].0]);
            let an = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *acc.entry(pkey(positions[vi])).or_insert(Vec3::ZERO) += an;
            }
        }
        let mut tris = Vec::with_capacity(rtris.len());
        for tri in rtris {
            let mut out = [(0usize, Vec3::Z); 3];
            for (ci, (vi, ni)) in tri.into_iter().enumerate() {
                let rn = normals[ni];
                let sn = acc.get(&pkey(positions[vi])).copied().unwrap_or(rn).normalize_or(rn);
                let n = if rn.dot(sn) > smooth_cos { sn } else { rn };
                out[ci] = (vi, n);
            }
            tris.push(out);
        }
        parts.push(ScultaObjPart { name, tris });
    }
    ParsedScultaObj { positions, parts }
}

fn parsed_bouclius_shield() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(BOUCLIUS_SHIELD_OBJ, 0.74))
}

fn parsed_knaaren_gong() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(KNAAREN_GONG_OBJ, 0.74))
}

fn parsed_teensie_staff() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(TEENSIE_STAFF_OBJ, 0.66))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("enemy_gear PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("enemy_gear PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("enemy_gear PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected enemy_gear PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_enemy_gear_obj();
    let _ = baked_enemy_gear_textures();
    let _ = baked_gear_sculta_textures();
}

fn baked_enemy_gear_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(ENEMY_GEAR_ALBEDO_PNG)])
            .expect("enemy_gear albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(ENEMY_GEAR_PBR_PNG)])
            .expect("enemy_gear pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

fn baked_gear_sculta_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(GEAR_SCULTA_ALBEDO_PNG)])
            .expect("gear_sculta albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(GEAR_SCULTA_PBR_PNG)])
            .expect("gear_sculta pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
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
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost,
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn get_or_register_enemy_gear_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        ENEMY_GEAR_ALBEDO_TEX_PATH,
        ENEMY_GEAR_PBR_TEX_PATH,
        baked_enemy_gear_textures(),
        1.85,
        1.15,
    )
}

fn get_or_register_gear_sculta_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        GEAR_SCULTA_ALBEDO_TEX_PATH,
        GEAR_SCULTA_PBR_TEX_PATH,
        baked_gear_sculta_textures(),
        0.05,
        1.20,
    )
}

#[inline]
fn ping_pong(t: f32) -> f32 {
    let m = t.rem_euclid(2.0);
    if m <= 1.0 { m } else { 2.0 - m }
}

#[inline]
fn remap_tile(u: f32, v: f32, rect: (f32, f32, f32, f32)) -> [f32; 2] {
    let (u0, u1, v0, v1) = rect;
    [
        u0 + u.clamp(0.0, 1.0) * (u1 - u0),
        v0 + v.clamp(0.0, 1.0) * (v1 - v0),
    ]
}

fn triplanar_uv(p: Vec3, n: Vec3, scale: f32, rect: (f32, f32, f32, f32)) -> [f32; 2] {
    let an = n.abs();
    let (raw_u, raw_v) = if an.z >= an.x && an.z >= an.y {
        (p.x * scale, p.y * scale)
    } else if an.x >= an.y {
        (p.y * scale, -p.z * scale)
    } else {
        (p.x * scale, -p.z * scale)
    };
    remap_tile(ping_pong(raw_u), ping_pong(raw_v), rect)
}

fn build_gear_mesh(
    kind: EnemyGearPart,
    material: usize,
    skin_src: Option<(&[Vec3], &[Vec<(u8, f32)>])>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_enemy_gear_obj();
    let total_tris: usize = parsed
        .parts
        .iter()
        .filter(|p| p.kind == kind)
        .map(|p| p.tris.len())
        .sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in parsed.parts.iter().filter(|p| p.kind == kind) {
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

    let weights = match skin_src {
        Some((orig_v, orig_w)) => crate::rework_mesh::transfer_skin_weights(orig_v, orig_w, &vertices),
        None => Vec::new(),
    };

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

fn build_sculta_mesh<F>(
    parsed: &ParsedScultaObj,
    material: usize,
    mut uv_fn: F,
) -> ReworkedCharacterMesh
where
    F: FnMut(&str, Vec3, Vec3) -> [f32; 2],
{
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris);

    for (pi, part) in parsed.parts.iter().enumerate() {
        for &tri in &part.tris {
            let fn_tri = (parsed.positions[tri[1].0] - parsed.positions[tri[0].0])
                .cross(parsed.positions[tri[2].0] - parsed.positions[tri[0].0])
                .normalize_or(tri[0].1);
            for &(vi, n) in &tri {
                let p = parsed.positions[vi];
                let nk = ((n.x * 1000.0).round() as i32, (n.y * 1000.0).round() as i32, (n.z * 1000.0).round() as i32);
                let out_idx = *vert_map.entry((pi, vi, nk.0, nk.1, nk.2)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(p);
                    normals.push(n);
                    idx
                });
                corners.push((out_idx, uv_fn(&part.name, p, fn_tri)));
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

/// Grim Keeper's Battle-Scarred Iron-Banded Timber Shield (`charact/bouclius_shield.gf`, `bones = 0`) — Sculta + MaterialCraft!
pub(super) fn try_build_bouclius_shield_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 30 {
        return None;
    }
    let material = get_or_register_gear_sculta_material(scene);
    const TILE_OAK: (f32, f32, f32, f32) = (0.004, 0.484, 0.004, 0.484);
    const TILE_UMBO: (f32, f32, f32, f32) = (0.004, 0.155, 0.516, 0.740);
    const TILE_STRAP: (f32, f32, f32, f32) = (0.176, 0.324, 0.516, 0.625);
    const TILE_IRON: (f32, f32, f32, f32) = (0.176, 0.324, 0.640, 0.740);

    Some(build_sculta_mesh(parsed_bouclius_shield(), material, |part, p, fn_tri| {
        if part.starts_with("shield_plank_") {
            // Map the 5 planks 1:1 onto Tile C1's 5 board lanes (`u = (x+1.75)/3.50`, `v = (1.72-z)/3.44`)!
            let u = if fn_tri.x.abs() > 0.72 {
                let lane = match part {
                    "shield_plank_1" => 0.08,
                    "shield_plank_2" => 0.28,
                    "shield_plank_3" => 0.48,
                    "shield_plank_4" => 0.68,
                    _ => 0.88,
                };
                (lane + p.y * 0.28).clamp(0.0, 1.0)
            } else {
                ((p.x + 1.75) / 3.50).clamp(0.0, 1.0)
            };
            let v = ((1.72 - p.z) / 3.44).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_OAK)
        } else if part.starts_with("shield_batten_") {
            let u = ping_pong((p.z + 1.1) * 0.65);
            let v = ((p.x + 1.40) / 2.80).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_OAK)
        } else if part == "shield_umbo" {
            // Exact 1:1 polar mapping onto Tile C3a -> all 8 baked forged flange rivets & collar groove align!
            let u = (0.5 + (p.x / 0.675) * 0.49).clamp(0.0, 1.0);
            let v = (0.5 - (p.z / 0.675) * 0.49).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_UMBO)
        } else if part == "shield_strap_top" || part == "shield_strap_bot" {
            // Exact 1:1 horizontal mapping onto Tile C3b top -> all 5 baked square-washer carriage bolts align!
            let zc = if part == "shield_strap_top" { 0.84 } else { -0.84 };
            let u = ((p.x + 1.46) / 2.92).clamp(0.0, 1.0);
            let v = ((zc + 0.145 - p.z) / 0.29).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_STRAP)
        } else {
            // Rim clips & curved forged rear handle
            triplanar_uv(p, fn_tri, 1.1, TILE_IRON)
        }
    }))
}

pub(super) fn try_build_spinneroo_kettlebell_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 30 {
        return None;
    }
    let material = get_or_register_enemy_gear_material(scene);
    Some(build_gear_mesh(EnemyGearPart::SpinnerooKettlebell, material, None))
}

pub(super) fn try_build_hoodboom_stilts_rework(
    orig_mesh: &Mesh,
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 6 || orig_mesh.vertices.len() < 80 || orig_weights.is_empty() {
        return None;
    }
    let material = get_or_register_enemy_gear_material(scene);
    Some(build_gear_mesh(
        EnemyGearPart::HoodboomStilts,
        material,
        Some((orig_verts, orig_weights)),
    ))
}

/// Knaaren Ceremonial Cast-Bronze Acoustic Gong (`charact/gong.gf`, `bones = 0`) — Sculta + MaterialCraft!
pub(super) fn try_build_knaaren_gong_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 40 {
        return None;
    }
    let (mut lo_x, mut hi_x) = (f32::INFINITY, f32::NEG_INFINITY);
    for &v in &orig_mesh.vertices {
        lo_x = lo_x.min(v[0]);
        hi_x = hi_x.max(v[0]);
    }
    if (hi_x - lo_x) < 3.0 {
        return None;
    }
    let material = get_or_register_gear_sculta_material(scene);
    const TILE_GONG: (f32, f32, f32, f32) = (0.516, 0.996, 0.004, 0.484);
    const TILE_IRON: (f32, f32, f32, f32) = (0.176, 0.324, 0.640, 0.740);
    const TILE_ROPE: (f32, f32, f32, f32) = (0.692, 0.996, 0.516, 0.740);

    Some(build_sculta_mesh(parsed_knaaren_gong(), material, |part, p, fn_tri| {
        if part == "gong_disc" {
            // Exact 1:1 polar planar mapping centered on gong disc (-0.065, -3.620, r=2.148):
            // all 16 baked diamond bronze studs, stepped acoustic channels, hammer craters,
            // engraved tribal zigzags & burnished boss align to the sub-millimeter!
            let dx = (p.x + 0.065) / 2.16;
            let dz = (p.z + 3.620) / 2.16;
            let u = (0.5 + dx * 0.49).clamp(0.0, 1.0);
            let v = (0.5 - dz * 0.49).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_GONG)
        } else if part.starts_with("gong_rope_") {
            let u = ping_pong((p.x + p.y) * 2.4);
            let v = ping_pong(p.z * 1.45);
            remap_tile(u, v, TILE_ROPE)
        } else {
            triplanar_uv(p, fn_tri, 1.25, TILE_IRON)
        }
    }))
}

/// Forest Teensie's Carved Woodland Crook Staff (`charact/twood_stick.gf`, `bones = 0`) — Sculta + MaterialCraft!
pub(super) fn try_build_teensie_staff_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 24 {
        return None;
    }
    let material = get_or_register_gear_sculta_material(scene);
    const TILE_BARK: (f32, f32, f32, f32) = (0.004, 0.484, 0.772, 0.880);
    const TILE_CROOK: (f32, f32, f32, f32) = (0.004, 0.484, 0.892, 0.996);
    const TILE_LEATHER: (f32, f32, f32, f32) = (0.516, 0.996, 0.772, 0.996);
    const TILE_BRASS: (f32, f32, f32, f32) = (0.348, 0.660, 0.516, 0.740);

    Some(build_sculta_mesh(parsed_teensie_staff(), material, |part, p, fn_tri| {
        if part == "staff_shaft" || part == "staff_twig" {
            let u = ((p.z + 0.60) / 1.85).clamp(0.0, 1.0);
            let v = ((p.y + 0.06).atan2(p.x).abs() / PI).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_BARK)
        } else if part == "staff_crook" {
            // Warmer carved golden-walnut heartwood along the spiraling shepherd's crook scroll!
            let s = (p.x * 0.76 - p.y * 0.65) + (p.z - 1.20);
            let u = ping_pong(s * 1.45);
            let v = ping_pong((p.x * 0.65 + p.y * 0.76) * 5.0 + 0.5);
            remap_tile(u, v, TILE_CROOK)
        } else if part == "staff_grip" {
            let u = ((p.y + 0.08).atan2(p.x - 0.01).abs() / PI).clamp(0.0, 1.0);
            let v = ((p.z - 0.02) / 0.38).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_LEATHER)
        } else if part == "staff_collar" {
            // Cylindrical mapping so all 4 baked brass collar pins & twin chased grooves wrap cleanly!
            let u = ((p.y + 0.06).atan2(p.x).abs() / PI).clamp(0.0, 1.0);
            let v = ((1.252 - p.z) / 0.144).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_BRASS)
        } else {
            triplanar_uv(p, fn_tri, 4.2, TILE_BRASS)
        }
    }))
}

pub(super) fn try_build_gumsi_crown_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 50 {
        return None;
    }
    let material = get_or_register_enemy_gear_material(scene);
    Some(build_gear_mesh(EnemyGearPart::GumsiCrown, material, None))
}

pub(super) fn try_build_gumsi_sceptre_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 40 {
        return None;
    }
    let material = get_or_register_enemy_gear_material(scene);
    Some(build_gear_mesh(EnemyGearPart::GumsiSceptre, material, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enemy_gear_obj_and_baked_atlases_parse_cleanly() {
        let parsed = parsed_enemy_gear_obj();
        for kind in [
            EnemyGearPart::SpinnerooKettlebell,
            EnemyGearPart::HoodboomStilts,
            EnemyGearPart::GumsiCrown,
            EnemyGearPart::GumsiSceptre,
        ] {
            let tris: usize = parsed.parts.iter().filter(|p| p.kind == kind).map(|p| p.tris.len()).sum();
            assert!(tris >= 200, "expected sculpted geometry for {kind:?}, got {tris} tris");
        }
        let sh_tris: usize = parsed_bouclius_shield().parts.iter().map(|p| p.tris.len()).sum();
        let go_tris: usize = parsed_knaaren_gong().parts.iter().map(|p| p.tris.len()).sum();
        let st_tris: usize = parsed_teensie_staff().parts.iter().map(|p| p.tris.len()).sum();
        assert!((800..=2200).contains(&sh_tris), "expected lean performance-baked Sculta shield, got {sh_tris} tris");
        assert!((900..=2600).contains(&go_tris), "expected lean performance-baked Sculta gong, got {go_tris} tris");
        assert!((600..=1800).contains(&st_tris), "expected lean performance-baked Sculta staff, got {st_tris} tris");

        for tex in [baked_enemy_gear_textures(), baked_gear_sculta_textures()] {
            assert!(!tex.albedo_emissive_mips.is_empty());
            assert!(!tex.normal_pbr_mips.is_empty());
            let alb = &tex.albedo_emissive_mips[0];
            let colored = alb
                .chunks_exact(4)
                .filter(|px| {
                    let mx = px[0].max(px[1]).max(px[2]);
                    let mn = px[0].min(px[1]).min(px[2]);
                    mx > 75 && (mx - mn) > 30
                })
                .count();
            assert!(colored > 80_000, "expected rich saturated PBR albedo pixels, got {colored}");
        }
    }
}
