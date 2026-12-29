//! High-fidelity Boss Inorganic Props Pack — FOUR iconic Rayman 3 boss weapons & gear:
//!
//! 1. **Count Razoff's Victorian Big-Game Sniper Rifle** (`NIN_m_Razoff` `obj[16]`,
//!    `charact/razoff_gun.gf`, `bones = 0`) — sculpted in Blender 5.3 + Cycles baked (`boss_props`).
//! 2. **Bégoniax's Hammered Copper Cauldron Hat** (`SET_mBego` `obj[8]`,
//!    `charact/beg_cauldronheadmember.gf`, `bones = 2`) — sculpted in Blender 5.3 + Cycles baked (`boss_props`).
//! 3. **Bégoniax's Giant Hand-Forged Pitchfork** (`SET_mBego` `obj[1]`,
//!    `charact/beg_clothing.gf`, `bones = 0`, `size.z > 4.0`) — hard-surface authored in
//!    Sculta (`assets/begoniax_fork.sculta` -> `assets/begoniax_fork.obj`) with MaterialCraft
//!    1024×1024 PBR + OpenGL tangent-space normal atlas (`assets/boss_sculta_{albedo,pbr}.png`).
//! 4. **Reflux's Ceremonial Leptys War-Sceptre** (`LAU_mRefluxPremier` `obj[19]` in `Knaar_60`
//!    AND `YAM_mRefluxTow40` `obj[13]` in `Tower_40`, `charact/ref_sceptre.gf` /
//!    `charact/sceptreshine.gf`, `bones = 0`, `lo.z < -4.0 && hi.z > 6.5`) — hard-surface
//!    authored in Sculta (`assets/reflux_sceptre.sculta` -> `assets/reflux_sceptre.obj`) with
//!    MaterialCraft 1024×1024 PBR + OpenGL tangent-space normal atlas (`boss_sculta`).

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

// --- Pack A1: Blender Cycles Sculpted Boss Props (Razoff Rifle + Bégoniax Cauldron) ---
const BOSS_PROPS_OBJ: &str = include_str!("../../assets/boss_props.obj");
const BOSS_PROPS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/boss_props_albedo.png");
const BOSS_PROPS_PBR_PNG: &[u8] = include_bytes!("../../assets/boss_props_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const BOSS_PROPS_ALBEDO_TEX_PATH: &str = "procedural/boss_props_albedo.gf";
const BOSS_PROPS_PBR_TEX_PATH: &str = "procedural/boss_props_pbr.gf";

// --- Pack A2: Sculta Hard-Surface + MaterialCraft Boss Props (Bégoniax Fork + Reflux Sceptre) ---
const BEGONIAX_FORK_OBJ: &str = include_str!("../../assets/begoniax_fork.obj");
const REFLUX_SCEPTRE_OBJ: &str = include_str!("../../assets/reflux_sceptre.obj");
const BOSS_SCULTA_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/boss_sculta_albedo.png");
const BOSS_SCULTA_PBR_PNG: &[u8] = include_bytes!("../../assets/boss_sculta_pbr.png");
const BOSS_SCULTA_ALBEDO_TEX_PATH: &str = "procedural/boss_sculta_albedo.gf";
const BOSS_SCULTA_PBR_TEX_PATH: &str = "procedural/boss_sculta_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BossPropPart {
    RazoffRifle,
    BegoniaxCauldronPot,
    BegoniaxCauldronBail,
}

impl BossPropPart {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "razoff_rifle" => Some(Self::RazoffRifle),
            "begoniax_cauldron_pot" => Some(Self::BegoniaxCauldronPot),
            "begoniax_cauldron_bail" => Some(Self::BegoniaxCauldronBail),
            _ => None,
        }
    }
}

struct ParsedPart {
    kind: BossPropPart,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBossPropsObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<ParsedPart>,
}

fn parsed_boss_props_obj() -> &'static ParsedBossPropsObj {
    static CACHE: OnceLock<ParsedBossPropsObj> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut positions = Vec::with_capacity(4096);
        let mut normals = Vec::with_capacity(8192);
        let mut uvs = Vec::with_capacity(16_384);
        let mut parts: Vec<ParsedPart> = Vec::new();
        let mut current: Option<usize> = None;

        for raw in BOSS_PROPS_OBJ.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("o ") {
                if let Some(kind) = BossPropPart::from_obj_name(rest.trim()) {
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
        ParsedBossPropsObj { positions, normals, uvs, parts }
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

    // Crease-aware per-part smooth normals (preserves sharp beveled/fluted ridges while smoothing curved surfaces!)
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

fn parsed_begoniax_fork() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(BEGONIAX_FORK_OBJ, 0.68))
}

fn parsed_reflux_sceptre() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(REFLUX_SCEPTRE_OBJ, 0.72))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("boss_props PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("boss_props PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("boss_props PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected boss_props PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_boss_props_obj();
    let _ = baked_boss_props_textures();
    let _ = baked_boss_sculta_textures();
}

fn baked_boss_props_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(BOSS_PROPS_ALBEDO_PNG)])
            .expect("boss_props albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(BOSS_PROPS_PBR_PNG)])
            .expect("boss_props pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

fn baked_boss_sculta_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(BOSS_SCULTA_ALBEDO_PNG)])
            .expect("boss_sculta albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(BOSS_SCULTA_PBR_PNG)])
            .expect("boss_sculta pbr atlas");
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

fn get_or_register_boss_props_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        BOSS_PROPS_ALBEDO_TEX_PATH,
        BOSS_PROPS_PBR_TEX_PATH,
        baked_boss_props_textures(),
        2.2,
        1.15,
    )
}

fn get_or_register_boss_sculta_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        BOSS_SCULTA_ALBEDO_TEX_PATH,
        BOSS_SCULTA_PBR_TEX_PATH,
        baked_boss_sculta_textures(),
        2.3,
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

fn mesh_bounds(mesh: &Mesh) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &v in &mesh.vertices {
        let p = Vec3::from_array(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn build_parts_mesh(
    select: &[(BossPropPart, Option<u8>)],
    material: usize,
) -> ReworkedCharacterMesh {
    let parsed = parsed_boss_props_obj();
    let skinned = select.iter().any(|(_, b)| b.is_some());
    let total_tris: usize = parsed
        .parts
        .iter()
        .filter(|p| select.iter().any(|(k, _)| *k == p.kind))
        .map(|p| p.tris.len())
        .sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut weights = if skinned { Vec::with_capacity(total_tris) } else { Vec::new() };
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let Some(&(_, bone_opt)) = select.iter().find(|(k, _)| *k == part.kind) else {
            continue;
        };
        let btag = bone_opt.unwrap_or(0);
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((btag, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    if skinned {
                        weights.push(vec![(btag, 1.0)]);
                    }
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

/// Count Razoff's Victorian Big-Game Sniper Rifle (`charact/razoff_gun.gf`, `bones = 0`).
pub(super) fn try_build_razoff_rifle_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 80 {
        return None;
    }
    let material = get_or_register_boss_props_material(scene);
    Some(build_parts_mesh(&[(BossPropPart::RazoffRifle, None)], material))
}

/// Bégoniax's Giant Hand-Forged Pitchfork (`charact/beg_clothing.gf`, `bones = 0`, tall pole) — Sculta + MaterialCraft!
pub(super) fn try_build_begoniax_fork_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 20 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    if (hi.z - lo.z) < 4.0 {
        return None;
    }
    let material = get_or_register_boss_sculta_material(scene);
    const TILE_OAK: (f32, f32, f32, f32) = (0.004, 0.484, 0.004, 0.484);
    const TILE_TINE: (f32, f32, f32, f32) = (0.516, 0.996, 0.004, 0.316);
    const TILE_IRON: (f32, f32, f32, f32) = (0.516, 0.742, 0.348, 0.484);
    const TILE_ROPE: (f32, f32, f32, f32) = (0.770, 0.996, 0.348, 0.484);

    let fork_cx = |z: f32| 0.007 + 0.044 * ((z + 2.30) / 3.80).clamp(0.0, 1.0);
    let fork_cy = |z: f32| {
        -0.048
            + 0.026 * ((z + 2.30) / 2.50).clamp(0.0, 1.0)
            + 0.190 * ((z - 0.18) / 0.74).clamp(0.0, 1.0)
            + 0.295 * ((z - 0.92) / 0.56).clamp(0.0, 1.0)
    };

    Some(build_sculta_mesh(parsed_begoniax_fork(), material, |part, p, fn_tri| {
        if part == "fork_shaft" {
            let dx = p.x - fork_cx(p.z);
            let dy = p.y - fork_cy(p.z);
            let u = (dy.atan2(dx).abs() / PI).clamp(0.0, 1.0);
            let v = ((1.46 - p.z) / 3.64).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_OAK)
        } else if part == "fork_yoke" || part.starts_with("fork_tine_") {
            // Heat-stained crimson-copper forged tines: v=0 sharp tip (z=3.07) -> v=1 blackened root (z=1.36)
            let raw_u = if fn_tri.x.abs() > fn_tri.y.abs() {
                (p.y - 0.38) * 5.0
            } else {
                (p.x + 0.45) / 0.96
            };
            let v = ((3.08 - p.z) / 1.72).clamp(0.0, 1.0);
            remap_tile(ping_pong(raw_u), v, TILE_TINE)
        } else if part.starts_with("fork_lash_") {
            // Cylindrical mapping across each lashing cuff so all 5 baked rope coils & 3-ply twists wrap cleanly!
            let dx = p.x - fork_cx(p.z);
            let dy = p.y - fork_cy(p.z);
            let u = (dy.atan2(dx).abs() / PI).clamp(0.0, 1.0);
            let (z0, z1) = match part {
                "fork_lash_top" => (0.76, 1.12),
                "fork_lash_mid" => (-0.28, 0.00),
                _ => (-1.32, -1.02),
            };
            let v = ((z1 - p.z) / (z1 - z0)).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_ROPE)
        } else if part == "fork_socket" || part == "fork_butt_cap" {
            // Cylindrical collar mapping so baked blacksmith rivets ring the socket & butt ferrule!
            let dx = p.x - fork_cx(p.z);
            let dy = p.y - fork_cy(p.z);
            let u = (dy.atan2(dx).abs() / PI).clamp(0.0, 1.0);
            let (z0, z1) = if part == "fork_socket" { (1.06, 1.58) } else { (-2.30, -2.04) };
            let v = ((z1 - p.z) / (z1 - z0)).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_IRON)
        } else {
            triplanar_uv(p, fn_tri, 1.85, TILE_IRON)
        }
    }))
}

/// Bégoniax's Hammered Copper Cauldron Hat (`charact/beg_cauldronheadmember.gf`, `bones = 2`:
/// bone 0 = hammered pot/rivets/tripod/lugs, bone 1 = swinging wrought-iron bail handle).
pub(super) fn try_build_begoniax_cauldron_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 2 || orig_mesh.vertices.len() < 90 {
        return None;
    }
    let material = get_or_register_boss_props_material(scene);
    Some(build_parts_mesh(
        &[
            (BossPropPart::BegoniaxCauldronPot, Some(0)),
            (BossPropPart::BegoniaxCauldronBail, Some(1)),
        ],
        material,
    ))
}

/// Reflux's Ceremonial Leptys War-Sceptre (`charact/ref_sceptre.gf` / `charact/sceptreshine.gf`,
/// `bones = 0`, full intact sceptre `lo.z < -4.0 && hi.z > 6.5` in both `Knaar_60` & `Tower_40`) — Sculta + MaterialCraft!
pub(super) fn try_build_reflux_sceptre_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 60 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    if lo.z > -4.0 || hi.z < 6.5 {
        return None;
    }
    let material = get_or_register_boss_sculta_material(scene);
    const TILE_SHAFT: (f32, f32, f32, f32) = (0.004, 0.316, 0.516, 0.996);
    const TILE_BRONZE: (f32, f32, f32, f32) = (0.348, 0.660, 0.516, 0.740);
    const TILE_GOLD: (f32, f32, f32, f32) = (0.348, 0.660, 0.772, 0.996);
    const TILE_ORB: (f32, f32, f32, f32) = (0.692, 0.996, 0.516, 0.996);

    let sc_cx = |z: f32| -0.04 + 0.10 * ((z + 4.65) / 11.2).clamp(0.0, 1.0);
    let sc_cy = |z: f32| 0.04 + 0.06 * ((z + 4.65) / 11.2).clamp(0.0, 1.0);

    Some(build_sculta_mesh(parsed_reflux_sceptre(), material, |part, p, fn_tri| {
        if part.starts_with("sceptre_shaft_") {
            let dx = p.x - sc_cx(p.z);
            let dy = p.y - sc_cy(p.z);
            let u = (dy.atan2(dx).abs() / PI).clamp(0.0, 1.0);
            let v = ((5.90 - p.z) / 9.60).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_SHAFT)
        } else if part == "sceptre_orb" || part.starts_with("sceptre_gem_") {
            let center = if part == "sceptre_orb" {
                Vec3::new(0.035, 0.080, 1.380)
            } else if part == "sceptre_gem_f" {
                Vec3::new(sc_cx(6.48), sc_cy(6.48) - 0.52, 6.48)
            } else {
                Vec3::new(sc_cx(6.48), sc_cy(6.48) + 0.52, 6.48)
            };
            let d = (p - center).normalize_or(Vec3::Z);
            let u = (d.y.atan2(d.x).abs() / PI).clamp(0.0, 1.0);
            let v = (d.z.clamp(-1.0, 1.0).acos() / PI).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_ORB)
        } else if part.starts_with("sceptre_collar_") && !part.starts_with("sceptre_collar_studs_") {
            // Cylindrical mapping so the chased Knaaren chevron engraving wraps right around each collar!
            let dx = p.x - sc_cx(p.z);
            let dy = p.y - sc_cy(p.z);
            let u = (dy.atan2(dx).abs() / PI).clamp(0.0, 1.0);
            let zc = match part {
                "sceptre_collar_1" => -3.55,
                "sceptre_collar_2" => -1.75,
                "sceptre_collar_3" => -0.12,
                "sceptre_collar_4" => 2.88,
                "sceptre_collar_5" => 4.35,
                _ => 5.62,
            };
            let v = ((p.z - (zc - 0.28)) / 0.56).clamp(0.0, 1.0);
            remap_tile(u, v, TILE_GOLD)
        } else if part == "sceptre_astrolabe"
            || part.starts_with("sceptre_cage_")
            || part == "sceptre_finial_rim"
            || part.starts_with("sceptre_horn_")
            || part.starts_with("sceptre_collar_studs_")
            || part.starts_with("sceptre_astro_studs_")
        {
            triplanar_uv(p, fn_tri, 0.52, TILE_GOLD)
        } else {
            // Patinated ancient Knaaren cast bronze: butt blade, sickle claws, finial goblet core
            triplanar_uv(p, fn_tri, 0.55, TILE_BRONZE)
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_props_obj_and_baked_atlases_parse_cleanly_in_bounds() {
        let parsed = parsed_boss_props_obj();
        for kind in [
            BossPropPart::RazoffRifle,
            BossPropPart::BegoniaxCauldronPot,
            BossPropPart::BegoniaxCauldronBail,
        ] {
            let tris: usize = parsed.parts.iter().filter(|p| p.kind == kind).map(|p| p.tris.len()).sum();
            assert!(tris >= 200, "expected sculpted geometry for {kind:?}, got {tris} tris");
        }
        let fork_tris: usize = parsed_begoniax_fork().parts.iter().map(|p| p.tris.len()).sum();
        let scep_tris: usize = parsed_reflux_sceptre().parts.iter().map(|p| p.tris.len()).sum();
        assert!((900..=3000).contains(&fork_tris), "expected lean performance-baked Sculta pitchfork, got {fork_tris} tris");
        assert!((1200..=3200).contains(&scep_tris), "expected lean performance-baked Sculta sceptre, got {scep_tris} tris");

        for tex in [baked_boss_props_textures(), baked_boss_sculta_textures()] {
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
