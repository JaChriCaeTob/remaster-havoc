//! High-fidelity Industrial & Summit Hard-Surface Hardware Pack (`industrial_props`):
//! THREE huge-coverage Rayman 3 architectural/mechanical props authored in Blender 5.3
//! with dedicated clean non-overlapping UV unwraps and 2048→1024 Cycles OptiX
//! High-to-Low baked MaterialCraft PBR + DirectX (`-Y`) tangent-space normal maps
//! (1 dedicated 1024×1024 PBR material + 1 draw call each):
//!
//! 1. **Hoodlum HQ Pressurized Steam Vent Grate** (`MAT_mSteamWall obj[0]`, `Fact_34`,
//!    `Fact_55`, `Tower_10` — **14 instances + Dev Playground**, `factory/fac_railings.gf`,
//!    `bones = 0`) — `assets/factory_steam_grate.obj` + `assets/steam_grate_{albedo,pbr}.png`:
//!    heavy beveled forged wrought-iron boiler exhaust casing (`8.0 × 2.08 × 3.08 m`),
//!    8 bolted corner L-gussets, 3 wrap-around riveted rib collars, 3 vertical mullions,
//!    twin hand-forged crisscross bar grilles with slotted carriage bolts at every crossing,
//!    and 4 soot-blackened internal exhaust louver vanes.
//! 2. **Hoodlum Factory Floor Pressure Switch** (static `objets/switch.gf`, `Fact_40`,
//!    `Fact_50`, `Fact_55` — **11+ standalone floor plates + Dev Playground**) —
//!    `assets/factory_floor_switch.obj` + `assets/floor_switch_{albedo,pbr}.png`:
//!    exact `2.506 × 2.524 × 0.216 m` beveled octagonal hammered-copper armor skirt with
//!    mitered corner seams, bolted corner plates, dome rivets & verdigris crevices, recessed
//!    forged-iron spring well, sculpted hand-hewn olive-oak plank tread deck & 9 recessed
//!    slotted hammered-copper dome screws flush at `z = +0.108`.
//! 3. **Summit Mountain Alpine Storm Lantern** (static `mountain/mo_lantern01.gf`,
//!    **31 instances in `Mount_50` + Dev Playground!**) —
//!    `assets/mountain_lantern.obj` + `assets/mountain_lantern_{albedo,pbr}.png`:
//!    stepped riveted forged-iron & carved walnut hexagonal base pan with bolted corner
//!    gussets, 6 canted mortised-walnut stanchions strapped with forged-iron collars &
//!    protective cage hoops, internal turned-brass oil fount + wick-adjuster thumbwheel,
//!    fluted glowing amber storm-glass hurricane mantle with iron wire guards, 2-tier
//!    shingled pagoda roof with weathered-copper eaves, riveted corner hip-ribs, vented
//!    chimney cupola & forged suspension bail ring.
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 meshes
//! whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const STEAM_GRATE_OBJ: &str = include_str!("../../assets/factory_steam_grate.obj");
const STEAM_GRATE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/steam_grate_albedo.png");
const STEAM_GRATE_PBR_PNG: &[u8] = include_bytes!("../../assets/steam_grate_pbr.png");

const FLOOR_SWITCH_OBJ: &str = include_str!("../../assets/factory_floor_switch.obj");
const FLOOR_SWITCH_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/floor_switch_albedo.png");
const FLOOR_SWITCH_PBR_PNG: &[u8] = include_bytes!("../../assets/floor_switch_pbr.png");

const MOUNTAIN_LANTERN_OBJ: &str = include_str!("../../assets/mountain_lantern.obj");
const MOUNTAIN_LANTERN_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/mountain_lantern_albedo.png");
const MOUNTAIN_LANTERN_PBR_PNG: &[u8] = include_bytes!("../../assets/mountain_lantern_pbr.png");

const ATLAS_SIZE: u32 = 1024;
const STEAM_GRATE_ALBEDO_TEX_PATH: &str = "procedural/steam_grate_albedo.gf";
const STEAM_GRATE_PBR_TEX_PATH: &str = "procedural/steam_grate_pbr.gf";
const FLOOR_SWITCH_ALBEDO_TEX_PATH: &str = "procedural/floor_switch_albedo.gf";
const FLOOR_SWITCH_PBR_TEX_PATH: &str = "procedural/floor_switch_pbr.gf";
const MOUNTAIN_LANTERN_ALBEDO_TEX_PATH: &str = "procedural/mountain_lantern_albedo.gf";
const MOUNTAIN_LANTERN_PBR_TEX_PATH: &str = "procedural/mountain_lantern_pbr.gf";

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
    lo: Vec3,
    hi: Vec3,
}

fn parse_baked_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(8192);
    let mut uvs = Vec::with_capacity(8192);
    let mut tris = Vec::with_capacity(3072);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                let p = Vec3::new(x, y, z);
                lo = lo.min(p);
                hi = hi.max(p);
                positions.push(p);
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

    ParsedBakedObj { positions, normals, uvs, tris, lo, hi }
}

fn parsed_steam_grate() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(STEAM_GRATE_OBJ))
}

fn parsed_floor_switch() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(FLOOR_SWITCH_OBJ))
}

fn parsed_mountain_lantern() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(MOUNTAIN_LANTERN_OBJ))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("industrial_props PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("industrial_props PNG size")];
    let info = reader.next_frame(&mut buf).expect("industrial_props PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected industrial_props PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn decode_texture_pair(alb_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(alb_png)])
        .unwrap_or_else(|| panic!("{label} albedo atlas"));
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png)])
        .unwrap_or_else(|| panic!("{label} pbr atlas"));
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_steam_grate_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| decode_texture_pair(STEAM_GRATE_ALBEDO_PNG, STEAM_GRATE_PBR_PNG, "steam_grate"))
}

fn baked_floor_switch_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| decode_texture_pair(FLOOR_SWITCH_ALBEDO_PNG, FLOOR_SWITCH_PBR_PNG, "floor_switch"))
}

fn baked_mountain_lantern_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| decode_texture_pair(MOUNTAIN_LANTERN_ALBEDO_PNG, MOUNTAIN_LANTERN_PBR_PNG, "mountain_lantern"))
}

pub(crate) fn prewarm() {
    let _ = parsed_steam_grate();
    let _ = parsed_floor_switch();
    let _ = parsed_mountain_lantern();
    let _ = baked_steam_grate_textures();
    let _ = baked_floor_switch_textures();
    let _ = baked_mountain_lantern_textures();
}

fn get_or_register_prop_material(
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

fn get_or_register_steam_grate_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_prop_material(
        scene,
        STEAM_GRATE_ALBEDO_TEX_PATH,
        STEAM_GRATE_PBR_TEX_PATH,
        baked_steam_grate_textures(),
        1.0,
        1.25,
    )
}

fn get_or_register_floor_switch_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_prop_material(
        scene,
        FLOOR_SWITCH_ALBEDO_TEX_PATH,
        FLOOR_SWITCH_PBR_TEX_PATH,
        baked_floor_switch_textures(),
        1.0,
        1.25,
    )
}

fn get_or_register_mountain_lantern_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_prop_material(
        scene,
        MOUNTAIN_LANTERN_ALBEDO_TEX_PATH,
        MOUNTAIN_LANTERN_PBR_TEX_PATH,
        baked_mountain_lantern_textures(),
        2.35,
        1.22,
    )
}

fn mesh_bounds(mesh: &Mesh) -> Option<(Vec3, Vec3)> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &v in &mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    Some((lo, hi))
}

/// Hoodlum HQ Pressurized Steam Vent Grate (`MAT_mSteamWall obj[0]`, `factory/fac_railings.gf`, `bones = 0`).
pub(super) fn try_build_factory_steam_grate_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() > 64 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh)?;
    let sz = hi - lo;
    // Exact `MAT_mSteamWall` box bounds (`8.0 x 2.0 x 3.0 m`)!
    if sz.x < 6.0 || sz.x > 10.0 || sz.y < 1.2 || sz.y > 3.0 || sz.z < 2.0 || sz.z > 4.2 {
        return None;
    }

    let material = get_or_register_steam_grate_material(scene);
    let parsed = parsed_steam_grate();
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

/// Returns `true` when `mesh` is a standalone Hoodlum Factory floor pressure switch
/// (`objets/switch.gf`, `1` part, `<= 96` tris, flat square plate `~2.5 x 2.5 x 0.22 m`).
pub(super) fn is_standalone_factory_floor_switch(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_sw = norm == "objets/switch.gf"
        || norm == "objets/switch.tga"
        || norm.ends_with("/objets/switch.gf")
        || norm.ends_with("/objets/switch.tga");
    if !is_sw || mesh.parts.len() != 1 {
        return false;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.len() < 16 || tris.len() > 96 {
        return false;
    }
    let Some((lo, hi)) = mesh_bounds(mesh) else { return false };
    let sz = hi - lo;
    sz.x >= 1.8 && sz.x <= 3.4 && sz.y >= 1.8 && sz.y <= 3.4 && sz.z >= 0.08 && sz.z <= 0.60
}

/// Appends the Cycles-baked Hoodlum Factory Floor Pressure Switch aligned 1:1 with `orig_mesh`'s AABB.
pub(super) fn append_factory_floor_switch_modern_geometry(
    out: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    avg_lit: [f32; 4],
) -> (Range<u32>, usize) {
    let mat_slot = get_or_register_floor_switch_material(out);
    let parsed = parsed_floor_switch();
    let (orig_lo, orig_hi) = mesh_bounds(orig_mesh).unwrap_or((parsed.lo, parsed.hi));
    let orig_ctr = (orig_lo + orig_hi) * 0.5;
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.05));
    let mod_ctr = (parsed.lo + parsed.hi) * 0.5;
    let mod_sz = (parsed.hi - parsed.lo).max(Vec3::splat(0.05));
    let scale = orig_sz / mod_sz;
    let fit = Mat4::from_translation(orig_ctr) * Mat4::from_scale(scale) * Mat4::from_translation(-mod_ctr);
    let world = inst_mat * fit;
    let n_mat = Mat3::from_mat4(world).inverse().transpose();

    let start = out.vertices.len() as u32;
    for &tri in &parsed.tris {
        for &(vi, ti, ni) in &tri {
            let p = parsed.positions[vi];
            let n_loc = parsed.normals[ni];
            let uv = parsed.uvs[ti];
            let wp = world.transform_point3(p);
            let wn = (n_mat * n_loc).normalize_or(Vec3::Z);
            out.vertices.push(Vertex {
                position: wp.into(),
                color: avg_lit,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
    let end = out.vertices.len() as u32;
    (start..end, mat_slot)
}

/// Returns `true` when `mesh` is a standalone Summit Mountain Alpine Lantern
/// (`mountain/mo_lantern01.gf`, `1` part, `80..=260` tris, upright lantern `~1.8 x 1.8 x 2.4 m`).
pub(super) fn is_standalone_mountain_lantern(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_lan = norm == "mountain/mo_lantern01.gf"
        || norm == "mountain/mo_lantern01.tga"
        || norm.ends_with("/mountain/mo_lantern01.gf")
        || norm.ends_with("/mountain/mo_lantern01.tga");
    if !is_lan || mesh.parts.len() != 1 {
        return false;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.len() < 80 || tris.len() > 260 {
        return false;
    }
    let Some((lo, hi)) = mesh_bounds(mesh) else { return false };
    let sz = hi - lo;
    // Reject horizontal hanging poles (`size=(3.2, 0.7, 1.5), 15 tris`); match upright lantern bodies!
    sz.x >= 1.1 && sz.x <= 2.6 && sz.y >= 1.1 && sz.y <= 2.6 && sz.z >= 1.6 && sz.z <= 3.4
}

/// Appends the Cycles-baked Summit Mountain Alpine Lantern aligned 1:1 with `orig_mesh`'s AABB.
pub(super) fn append_mountain_lantern_modern_geometry(
    out: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    avg_lit: [f32; 4],
) -> (Range<u32>, usize) {
    let mat_slot = get_or_register_mountain_lantern_material(out);
    let parsed = parsed_mountain_lantern();
    let (orig_lo, orig_hi) = mesh_bounds(orig_mesh).unwrap_or((parsed.lo, parsed.hi));
    let orig_ctr = Vec3::new((orig_lo.x + orig_hi.x) * 0.5, (orig_lo.y + orig_hi.y) * 0.5, orig_lo.z);
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.1));
    let mod_ctr = Vec3::new((parsed.lo.x + parsed.hi.x) * 0.5, (parsed.lo.y + parsed.hi.y) * 0.5, parsed.lo.z);
    let mod_sz = (parsed.hi - parsed.lo).max(Vec3::splat(0.1));
    let xy_scale = ((orig_sz.x / mod_sz.x) + (orig_sz.y / mod_sz.y)) * 0.5;
    let z_scale = orig_sz.z / mod_sz.z;
    let fit = Mat4::from_translation(orig_ctr)
        * Mat4::from_scale(Vec3::new(xy_scale, xy_scale, z_scale))
        * Mat4::from_translation(-mod_ctr);
    let world = inst_mat * fit;
    let n_mat = Mat3::from_mat4(world).inverse().transpose();

    let start = out.vertices.len() as u32;
    for &tri in &parsed.tris {
        for &(vi, ti, ni) in &tri {
            let p = parsed.positions[vi];
            let n_loc = parsed.normals[ni];
            let uv = parsed.uvs[ti];
            let wp = world.transform_point3(p);
            let wn = (n_mat * n_loc).normalize_or(Vec3::Z);
            out.vertices.push(Vertex {
                position: wp.into(),
                color: avg_lit,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
    let end = out.vertices.len() as u32;
    (start..end, mat_slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_wgpu::wgpu;

    #[test]
    fn industrial_props_sculta_meshes_and_atlas_valid() {
        let g = parsed_steam_grate();
        let s = parsed_floor_switch();
        let l = parsed_mountain_lantern();
        let gt = g.tris.len();
        let st = s.tris.len();
        let lt = l.tris.len();
        assert!((1200..=3200).contains(&gt), "steam_grate tris={gt}");
        assert!((500..=1400).contains(&st), "floor_switch tris={st}");
        assert!((1600..=3600).contains(&lt), "mountain_lantern tris={lt}");

        for (label, tex) in [
            ("steam_grate", baked_steam_grate_textures()),
            ("floor_switch", baked_floor_switch_textures()),
            ("mountain_lantern", baked_mountain_lantern_textures()),
        ] {
            assert!(!tex.albedo_emissive_mips.is_empty(), "{label} albedo mips");
            assert!(!tex.normal_pbr_mips.is_empty(), "{label} pbr mips");
            assert_eq!(
                tex.albedo_emissive_mips[0].len(),
                (ATLAS_SIZE * ATLAS_SIZE * 4) as usize,
                "{label} albedo size"
            );
        }
    }

    #[test]
    fn industrial_props_live_vulkan_verification() {
        let Some(dir) = r3_data::install::guess() else { return };
        let preview_dir = std::env::var_os("PACK3_PREVIEW_DIR").map(std::path::PathBuf::from);
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("industrial_props_test"),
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
            label: Some("ind_target"),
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

        let bay_grate = data.dev_showcase.iter().find(|i| i.internal_name == "MAT_mSteamWall").expect("Steam Grate bay").clone();
        let bay_sw = data.dev_showcase.iter().find(|i| i.title == "Factory Floor Switch").expect("Floor Switch bay").clone();
        let bay_ml = data.dev_showcase.iter().find(|i| i.title == "Summit Mountain Lantern").expect("Mountain Lantern bay").clone();

        for bay in [&bay_grate, &bay_sw, &bay_ml] {
            assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn, "{} must be BuiltIn", bay.title);
            assert!(
                bay.modern_tris > bay.orig_tris + 500,
                "{} expected higher modern tris: orig={} modern={}",
                bay.title,
                bay.orig_tris,
                bay.modern_tris
            );
            eprintln!("Bay #{}: {} | orig={} -> modern={}", bay.bay, bay.title, bay.orig_tris, bay.modern_tris);
        }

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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save ind shot");
            }
        };

        if let Some(pdir) = preview_dir.as_deref() {
            std::fs::create_dir_all(pdir).unwrap();
            let configs = [
                (&bay_grate, "steam_grate", Vec3::new(3.80, -7.20, 1.85)),
                (&bay_sw, "floor_switch", Vec3::new(1.50, -2.50, 2.05)),
                (&bay_ml, "mountain_lantern", Vec3::new(1.85, -3.10, 0.75)),
            ];
            for (bay, tag, off) in configs {
                let cam = look_at(bay.focus + off, bay.focus);
                render_shot(&mut renderer, &mut scene, &cam, true, Some(&pdir.join(format!("{tag}_modern.png"))));
                render_shot(&mut renderer, &mut scene, &cam, false, Some(&pdir.join(format!("{tag}_orig.png"))));
            }
        } else {
            let cam = look_at(bay_grate.focus + Vec3::new(3.8, -7.2, 1.85), bay_grate.focus);
            render_shot(&mut renderer, &mut scene, &cam, true, None);
        }

        // Verify real campaign levels (`Fact_55`, `Fact_40`, `Mount_50`) register each dedicated 1024×1024 PBR atlas!
        for (lvl_name, expected_tex) in [
            ("Fact_55", STEAM_GRATE_ALBEDO_TEX_PATH),
            ("Fact_40", FLOOR_SWITCH_ALBEDO_TEX_PATH),
            ("Mount_50", MOUNTAIN_LANTERN_ALBEDO_TEX_PATH),
        ] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut ldata, &modern, &mut lookup);
            assert!(
                ldata.textures.iter().any(|t| t.path == expected_tex),
                "{lvl_name} must register dedicated Cycles-baked PBR atlas `{expected_tex}`!"
            );
        }
    }
}
