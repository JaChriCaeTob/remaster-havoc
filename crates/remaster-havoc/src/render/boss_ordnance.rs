//! High-fidelity Boss & Warship Hard-Surface Ordnance Pack (`boss_ordnance`):
//! THREE iconic Rayman 3 combat & boss projectiles authored with lean watertight
//! Sculta silhouettes and ONE shared 1024×1024 MaterialCraft PBR + OpenGL
//! tangent-space normal atlas (`assets/boss_ordnance_{albedo,pbr}.png`, 1 draw call each):
//!
//! 1. **Count Razoff's Barbed Mansion Hunting Harpoon** (`NIN_m_Harpoon obj[1]`,
//!    `Swamp_50`, `sfx/harpoon2.gf`, `bones = 0`) — `assets/razoff_harpoon.sculta` -> `.obj`
//!    (~916 faces: razor-beveled 4-facet bronze spearhead with swept double barbs,
//!    forged iron shoulder tether ring, coiled hemp lashing collar, hand-whittled
//!    gently S-curved walnut shaft & forged rear lanyard ferrule).
//! 2. **Céloche's Underwater Homing Torpedo** (`SET_mTargetTorpedo obj[0]`,
//!    `moor_19`, `charact/celoche03.gf` / `celoche04.gf`, `bones = 0`) —
//!    `assets/celoche_torpedo.obj` + dedicated 2048→1024 Cycles OptiX baked PBR atlas
//!    `assets/celoche_torpedo_{albedo,pbr}.png` (segmented hammered cast-iron pressure
//!    hull with riveted copper repair patch & iron staples, 3 bolted brass/iron rib
//!    collars, bolted brass conical nose cowling & fluted 4-ridge forged-steel ramming
//!    spike, prominent 8-bolt brass submarine viewport bezel + armored brow visor +
//!    mechanical iris + glowing aqua-emerald optical lens, sculpted airfoil dive-planes
//!    with brass leading-edge trim & control linkages, cruciform tail fins, brass Kort
//!    nozzle shroud & 4-blade bronze screw propeller).
//! 3. **Hoodlum Warship Riveted Cannonball** (`NIK_mCanonBall obj[0]`, `Sea_10`,
//!    `charact/celoche02.gf`, `bones = 0`) — `assets/hoodlum_cannonball.obj` +
//!    dedicated 2048→1024 Cycles OptiX baked PBR atlas
//!    `assets/hoodlum_cannonball_{albedo,pbr}.png` (seamless 8-octant cast-iron
//!    bomb sphere with baked patchwork repair plates & forged iron staples,
//!    48-segment layered equatorial/meridian straps with 1:1 conformal arc-length
//!    UVs and Cycles-baked circular domed rivets + crossing gusset plates, bolted
//!    iron & aged naval-brass fuse turret, twin forged lifting lugs & braided
//!    hemp powder-fuse with glowing ember tip).
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003
//! meshes whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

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

const RAZOFF_HARPOON_OBJ: &str = include_str!("../../assets/razoff_harpoon.obj");
const CELOCHE_TORPEDO_OBJ: &str = include_str!("../../assets/celoche_torpedo.obj");
const CELOCHE_TORPEDO_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/celoche_torpedo_albedo.png");
const CELOCHE_TORPEDO_PBR_PNG: &[u8] = include_bytes!("../../assets/celoche_torpedo_pbr.png");
const HOODLUM_CANNONBALL_OBJ: &str = include_str!("../../assets/hoodlum_cannonball.obj");
const HOODLUM_CANNONBALL_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodlum_cannonball_albedo.png");
const HOODLUM_CANNONBALL_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodlum_cannonball_pbr.png");
const ORDNANCE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/boss_ordnance_albedo.png");
const ORDNANCE_PBR_PNG: &[u8] = include_bytes!("../../assets/boss_ordnance_pbr.png");
const ATLAS_SIZE: u32 = 1024;
pub(crate) const ORDNANCE_ALBEDO_TEX_PATH: &str = "procedural/boss_ordnance_albedo.gf";
const ORDNANCE_PBR_TEX_PATH: &str = "procedural/boss_ordnance_pbr.gf";
const CELOCHE_TORPEDO_ALBEDO_TEX_PATH: &str = "procedural/celoche_torpedo_albedo.gf";
const CELOCHE_TORPEDO_PBR_TEX_PATH: &str = "procedural/celoche_torpedo_pbr.gf";
const HOODLUM_CANNONBALL_ALBEDO_TEX_PATH: &str = "procedural/hoodlum_cannonball_albedo.gf";
const HOODLUM_CANNONBALL_PBR_TEX_PATH: &str = "procedural/hoodlum_cannonball_pbr.gf";

// Atlas tile rects (with 4px inner inset margins so bilinear filtering never bleeds)
const TILE_HARP_BLADE: (f32, f32, f32, f32) = (0.004, 0.336, 0.504, 0.754);
const TILE_WOOD: (f32, f32, f32, f32) = (0.344, 0.676, 0.504, 0.754);
const TILE_IRON_BAND: (f32, f32, f32, f32) = (0.684, 0.996, 0.504, 0.754);
const TILE_ROPE: (f32, f32, f32, f32) = (0.344, 0.676, 0.762, 0.996);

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

    let pkey = |p: Vec3| {
        (
            (p.x * 5000.0).round() as i32,
            (p.y * 5000.0).round() as i32,
            (p.z * 5000.0).round() as i32,
        )
    };
    let mut parts = Vec::with_capacity(raw_parts.len());
    for (name, rtris) in raw_parts {
        let mut acc: HashMap<(i32, i32, i32), Vec3> = HashMap::with_capacity(rtris.len());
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

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
}

fn parse_baked_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(8192);
    let mut uvs = Vec::with_capacity(8192);
    let mut tris = Vec::with_capacity(3072);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, 1.0 - v]);
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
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
                tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }
    ParsedBakedObj { positions, normals, uvs, tris }
}

fn parsed_razoff_harpoon() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(RAZOFF_HARPOON_OBJ, 0.72))
}

fn parsed_celoche_torpedo() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(CELOCHE_TORPEDO_OBJ))
}

fn parsed_hoodlum_cannonball() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(HOODLUM_CANNONBALL_OBJ))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("boss_ordnance PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("boss_ordnance PNG size")];
    let info = reader.next_frame(&mut buf).expect("boss_ordnance PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected boss_ordnance PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_ordnance_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(ORDNANCE_ALBEDO_PNG)])
            .expect("boss_ordnance albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(ORDNANCE_PBR_PNG)])
            .expect("boss_ordnance pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

fn baked_celoche_torpedo_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(CELOCHE_TORPEDO_ALBEDO_PNG)])
            .expect("celoche_torpedo albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(CELOCHE_TORPEDO_PBR_PNG)])
            .expect("celoche_torpedo pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

fn baked_hoodlum_cannonball_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(HOODLUM_CANNONBALL_ALBEDO_PNG)])
            .expect("hoodlum_cannonball albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(HOODLUM_CANNONBALL_PBR_PNG)])
            .expect("hoodlum_cannonball pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

pub(crate) fn prewarm() {
    let _ = parsed_razoff_harpoon();
    let _ = parsed_celoche_torpedo();
    let _ = parsed_hoodlum_cannonball();
    let _ = baked_ordnance_textures();
    let _ = baked_celoche_torpedo_textures();
    let _ = baked_hoodlum_cannonball_textures();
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

fn get_or_register_ordnance_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        ORDNANCE_ALBEDO_TEX_PATH,
        ORDNANCE_PBR_TEX_PATH,
        baked_ordnance_textures(),
        1.65,
        1.18,
    )
}

fn get_or_register_celoche_torpedo_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        CELOCHE_TORPEDO_ALBEDO_TEX_PATH,
        CELOCHE_TORPEDO_PBR_TEX_PATH,
        baked_celoche_torpedo_textures(),
        2.35,
        1.24,
    )
}

fn get_or_register_hoodlum_cannonball_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        HOODLUM_CANNONBALL_ALBEDO_TEX_PATH,
        HOODLUM_CANNONBALL_PBR_TEX_PATH,
        baked_hoodlum_cannonball_textures(),
        2.00,
        1.24,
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
                let nk = (
                    (n.x * 1000.0).round() as i32,
                    (n.y * 1000.0).round() as i32,
                    (n.z * 1000.0).round() as i32,
                );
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

/// Count Razoff's Barbed Mansion Hunting Harpoon (`NIN_m_Harpoon obj[1]`, `sfx/harpoon2.gf`, `bones = 0`).
pub(super) fn try_build_razoff_harpoon_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 30 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.y < 2.2 || sz.y > 5.0 || sz.x > 0.8 {
        return None;
    }
    let material = get_or_register_ordnance_material(scene);
    Some(build_sculta_mesh(parsed_razoff_harpoon(), material, |part, p, fn_tri| {
        match part {
            "harpoon_head" => {
                // Map cutting edges cleanly to bright bevel bands at u=0 / u=1, fuller along center!
                let u = ((p.z + 0.25) / 0.50).clamp(0.0, 1.0);
                let v = (p.y / 1.06).clamp(0.0, 1.0);
                remap_tile(u, v, TILE_HARP_BLADE)
            }
            "harpoon_lashing" => {
                let ang = p.z.atan2(p.x);
                let u = ping_pong((ang + PI) / PI);
                let v = ((p.y - 0.87) / 0.36).clamp(0.0, 1.0);
                remap_tile(u, v, TILE_ROPE)
            }
            "harpoon_shaft" => {
                let ang = (p.z + 0.01).atan2(p.x + 0.03);
                let u = ping_pong((ang + PI) / PI);
                let v = ping_pong((p.y - 0.98) * 1.15);
                remap_tile(u, v, TILE_WOOD)
            }
            _ => triplanar_uv(p, fn_tri, 4.5, TILE_IRON_BAND),
        }
    }))
}

/// Céloche's Underwater Homing Torpedo (`SET_mTargetTorpedo obj[0]`, `charact/celoche03.gf` / `celoche04.gf`, `bones = 0`).
pub(super) fn try_build_celoche_torpedo_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 30 || orig_mesh.vertices.len() > 200 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    // Strict torpedo footprint guard (3.30m long along Y, 1.59m wingspan) so Céloche himself never matches!
    if sz.y < 2.2 || sz.y > 4.5 || sz.x < 1.0 || sz.x > 2.4 {
        return None;
    }
    let material = get_or_register_celoche_torpedo_material(scene);
    let parsed = parsed_celoche_torpedo();
    let total_tris = parsed.tris.len();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for &tri in &parsed.tris {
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

    Some(ReworkedCharacterMesh {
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
    })
}

/// Hoodlum Warship Riveted Cannonball (`NIK_mCanonBall obj[0]`, `charact/celoche02.gf`, `bones = 0`).
pub(super) fn try_build_hoodlum_cannonball_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 30 || orig_mesh.vertices.len() > 200 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    // Strict spherical warship bomb guard (`~4.82m` cube) so Céloche's own armor parts never match!
    if sz.x < 3.6 || sz.x > 6.0 || (sz.x - sz.y).abs() > 0.6 || (sz.x - sz.z).abs() > 0.6 {
        return None;
    }
    let material = get_or_register_hoodlum_cannonball_material(scene);
    let parsed = parsed_hoodlum_cannonball();
    let total_tris = parsed.tris.len();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for &tri in &parsed.tris {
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

    Some(ReworkedCharacterMesh {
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_wgpu::wgpu;

    #[test]
    fn boss_ordnance_sculta_meshes_and_atlas_valid() {
        let h = parsed_razoff_harpoon();
        let t = parsed_celoche_torpedo();
        let c = parsed_hoodlum_cannonball();
        let ht: usize = h.parts.iter().map(|p| p.tris.len()).sum();
        let tt = t.tris.len();
        let ct = c.tris.len();
        assert!((800..=1400).contains(&ht), "harpoon tris={ht}");
        assert!((1600..=3400).contains(&tt), "torpedo tris={tt}");
        assert!((1800..=3600).contains(&ct), "cannonball tris={ct}");

        for (label, tex) in [
            ("boss_ordnance", baked_ordnance_textures()),
            ("celoche_torpedo", baked_celoche_torpedo_textures()),
            ("hoodlum_cannonball", baked_hoodlum_cannonball_textures()),
        ] {
            assert!(!tex.albedo_emissive_mips.is_empty(), "{label} albedo mips");
            assert!(!tex.normal_pbr_mips.is_empty(), "{label} pbr mips");
            assert_eq!(
                tex.albedo_emissive_mips[0].len(),
                (ATLAS_SIZE * ATLAS_SIZE * 4) as usize,
                "{label} albedo size"
            );
            let pbr = &tex.normal_pbr_mips[0];
            for ch in 0..4 {
                let mut lo = 255u8;
                let mut hi = 0u8;
                for px in pbr.chunks_exact(4) {
                    lo = lo.min(px[ch]);
                    hi = hi.max(px[ch]);
                }
                assert!(hi.saturating_sub(lo) >= 40, "{label} pbr ch {ch} flat: {lo}..{hi}");
            }
        }
    }

    #[test]
    fn boss_ordnance_live_vulkan_verification() {
        let Some(dir) = r3_data::install::guess() else { return };
        let preview_dir = std::env::var_os("PACK1_PREVIEW_DIR").map(std::path::PathBuf::from);
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("boss_ordnance_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ordnance_target"),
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

        for name in ["NIN_m_Harpoon", "SET_mTargetTorpedo", "NIK_mCanonBall"] {
            let bay = data
                .dev_showcase
                .iter()
                .find(|i| i.internal_name == name)
                .unwrap_or_else(|| panic!("missing Dev Playground bay {name}"));
            assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn, "{name} must be BuiltIn");
            assert!(
                bay.modern_tris > bay.orig_tris + 600,
                "{name} expected high-res Sculta tris: orig={} modern={}",
                bay.orig_tris,
                bay.modern_tris
            );
            eprintln!("Bay #{}: {} | orig={} -> modern={}", bay.bay, bay.title, bay.orig_tris, bay.modern_tris);
        }

        let bays: Vec<_> = ["NIN_m_Harpoon", "SET_mTargetTorpedo", "NIK_mCanonBall"]
            .into_iter()
            .map(|n| data.dev_showcase.iter().find(|i| i.internal_name == n).unwrap().clone())
            .collect();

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
                           out_file: Option<&std::path::Path>| {
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save ordnance shot");
            }
        };

        if let Some(pdir) = preview_dir.as_deref() {
            std::fs::create_dir_all(pdir).unwrap();
            let configs = [
                (&bays[0], "harpoon", Vec3::new(1.80, -3.10, 0.65)),
                (&bays[1], "torpedo", Vec3::new(1.90, -2.75, 0.75)),
                (&bays[2], "cannonball", Vec3::new(3.20, -6.20, 1.90)),
            ];
            for (bay, tag, off) in configs {
                let cam = look_at(bay.focus + off, bay.focus);
                render_shot(&mut renderer, &mut scene, &cam, true, Some(&pdir.join(format!("{tag}_modern.png"))));
                render_shot(&mut renderer, &mut scene, &cam, false, Some(&pdir.join(format!("{tag}_orig.png"))));
            }
        } else {
            let cam = look_at(bays[1].focus + Vec3::new(1.9, -2.75, 0.75), bays[1].focus);
            render_shot(&mut renderer, &mut scene, &cam, true, None);
        }

        // Verify real campaign levels (`Swamp_50`, `moor_19`, `Sea_10`) register their respective PBR atlases!
        for (lvl_name, expected_tex) in [
            ("Swamp_50", ORDNANCE_ALBEDO_TEX_PATH),
            ("moor_19", CELOCHE_TORPEDO_ALBEDO_TEX_PATH),
            ("Sea_10", HOODLUM_CANNONBALL_ALBEDO_TEX_PATH),
        ] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut ldata, &modern, &mut lookup);
            assert!(
                ldata.textures.iter().any(|t| t.path == expected_tex),
                "{lvl_name} must register PBR atlas `{expected_tex}`!"
            );
        }
    }
}
