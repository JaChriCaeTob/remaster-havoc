//! High-fidelity World Mechanical & Relic Hard-Surface Gear Pack (`world_gear`):
//! THREE iconic recurring Rayman 3 props:
//!
//! 1. **LockJaw Flying Grapple-Ring Drone** (`LAU_mLumGrappin obj[0]`, **39 levels ·
//!    860+ instances + Dev Playground!**, `charact/grapmachine.gf`, `bones = 4`) —
//!    sculpted in Blender 5.3 + Cycles OptiX 2048→1024 baked (`assets/grapple_ring.obj`
//!    + `assets/grapple_ring_{albedo,pbr}.png`): 4-bone articulated riveted blued-steel
//!    & tarnished-brass turbine chassis capped strictly below `z = +0.285` with radial
//!    cooling louvers, bolted cheek cowls & underside glowing cyan-aqua LockJaw magnetic
//!    core lens (`bone 0`), contoured swept I-beam forged-steel pincer calipers with
//!    riveted brass elbow knuckles & interlocking sawtooth grip fangs (`bones 1 & 2`),
//!    machined brass/gunmetal vented turbine spinner cap with domed hex locknut & twin
//!    cambered brass-edged blades (`bone 3`), plus Ubisoft's original translucent spinning
//!    rotor-blur disc (`charact/grapmachine_blur.gf`) preserved cleanly on `bone 3`!
//! 2. **Chased 24K Royal Teensie Crown Relic** (`LAU_mKey obj[0]`, `Flash_20` Longest
//!    Shortcut · 3 levels + Dev Playground, `sfx/gold02_txy_reflect.gf`, `bones = 0`) —
//!    sculpted in Blender 5.3 + Cycles OptiX 2048→1024 baked (`assets/golden_key.obj`
//!    + `assets/golden_key_{albedo,pbr}.png`): hollow stepped hammered 24K royal circlet
//!    with embossed beaded pearl-wire moldings, deeply recessed antique-patinated baroque
//!    arabesque filigree scrollwork, 4 sculpted gothic fleur-de-lis spires with curling
//!    volute petals & scalloped lotus calyx finials, 4 faceted cushion-cut royal sapphire
//!    cabochons in 4-prong chased gold bezels, 4 diagonal imperial ruby pilaster studs,
//!    and 4 pierced pointed baroque corner eyelet loops!
//! 3. **Hoodlum Warship & Summit Timber Flagpole Mast** (`MAT_mFlag obj[6]`, `Sea_10` +
//!    `Mount_50` + Dev Playground, `mountain/mo_boisetcorde.gf`, `bones = 0`) —
//!    `assets/flagpole_mast.sculta` -> `.obj` + `assets/world_gear_{albedo,pbr}.png`:
//!    wind-bowed hand-hewn frost-dusted cedar spar, bolted iron socket base, 3 snow-
//!    crusted 3-ply twisted hemp lashings & forged-iron masthead finial cap (leaving
//!    waving cloth flags untouched!).
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003
//! meshes whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{MeshPart, ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

// --- Dedicated Blender 5.3 Cycles-Baked Hero Props (Grapple Ring + Royal Teensie Crown) ---
const GRAPPLE_RING_OBJ: &str = include_str!("../../assets/grapple_ring.obj");
const GRAPPLE_RING_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/grapple_ring_albedo.png");
const GRAPPLE_RING_PBR_PNG: &[u8] = include_bytes!("../../assets/grapple_ring_pbr.png");
const GRAPPLE_RING_ALBEDO_TEX_PATH: &str = "procedural/grapple_ring_albedo.gf";
const GRAPPLE_RING_PBR_TEX_PATH: &str = "procedural/grapple_ring_pbr.gf";

const GOLDEN_KEY_OBJ: &str = include_str!("../../assets/golden_key.obj");
const GOLDEN_KEY_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/golden_key_albedo.png");
const GOLDEN_KEY_PBR_PNG: &[u8] = include_bytes!("../../assets/golden_key_pbr.png");
const GOLDEN_KEY_ALBEDO_TEX_PATH: &str = "procedural/golden_key_albedo.gf";
const GOLDEN_KEY_PBR_TEX_PATH: &str = "procedural/golden_key_pbr.gf";

// --- Untouched Hoodlum Warship & Summit Timber Flagpole Mast (`world_gear` Sculta + Atlas) ---
const FLAGPOLE_MAST_OBJ: &str = include_str!("../../assets/flagpole_mast.obj");
const WORLD_GEAR_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/world_gear_albedo.png");
const WORLD_GEAR_PBR_PNG: &[u8] = include_bytes!("../../assets/world_gear_pbr.png");
const ATLAS_SIZE: u32 = 1024;
pub(crate) const WORLD_GEAR_ALBEDO_TEX_PATH: &str = "procedural/world_gear_albedo.gf";
const WORLD_GEAR_PBR_TEX_PATH: &str = "procedural/world_gear_pbr.gf";

const TILE_DARK_TRIM: (f32, f32, f32, f32) = (0.004, 0.336, 0.504, 0.754);
const TILE_CEDAR: (f32, f32, f32, f32) = (0.344, 0.676, 0.504, 0.754);
const TILE_SNOW_ROPE: (f32, f32, f32, f32) = (0.684, 0.996, 0.504, 0.754);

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

fn parsed_grapple_ring() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(GRAPPLE_RING_OBJ))
}

fn parsed_golden_key() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(GOLDEN_KEY_OBJ))
}

fn parsed_flagpole_mast() -> &'static ParsedScultaObj {
    static CACHE: OnceLock<ParsedScultaObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_sculta_obj(FLAGPOLE_MAST_OBJ, 0.64))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("world_gear PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("world_gear PNG size")];
    let info = reader.next_frame(&mut buf).expect("world_gear PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected world_gear PNG color type {other:?}"),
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

fn baked_grapple_ring_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(GRAPPLE_RING_ALBEDO_PNG, GRAPPLE_RING_PBR_PNG, "grapple_ring"))
}

fn baked_golden_key_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(GOLDEN_KEY_ALBEDO_PNG, GOLDEN_KEY_PBR_PNG, "golden_key"))
}

fn baked_world_gear_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| load_baked_atlas(WORLD_GEAR_ALBEDO_PNG, WORLD_GEAR_PBR_PNG, "world_gear"))
}

pub(crate) fn prewarm() {
    let _ = parsed_grapple_ring();
    let _ = parsed_golden_key();
    let _ = parsed_flagpole_mast();
    let _ = baked_grapple_ring_textures();
    let _ = baked_golden_key_textures();
    let _ = baked_world_gear_textures();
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

fn get_or_register_grapple_ring_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        GRAPPLE_RING_ALBEDO_TEX_PATH,
        GRAPPLE_RING_PBR_TEX_PATH,
        baked_grapple_ring_textures(),
        2.40,
        1.25,
    )
}

fn get_or_register_golden_key_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        GOLDEN_KEY_ALBEDO_TEX_PATH,
        GOLDEN_KEY_PBR_TEX_PATH,
        baked_golden_key_textures(),
        1.85,
        1.25,
    )
}

fn get_or_register_world_gear_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_atlas_material(
        scene,
        WORLD_GEAR_ALBEDO_TEX_PATH,
        WORLD_GEAR_PBR_TEX_PATH,
        baked_world_gear_textures(),
        1.55,
        1.15,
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

/// LockJaw Flying Grapple-Ring Drone (`LAU_mLumGrappin obj[0]`, `charact/grapmachine.gf`, `bones = 4`).
/// Preserves Ubisoft's translucent spinning motion-blur rotor disc (`grapmachine_blur.gf`) cleanly on `bone 3`!
pub(super) fn try_build_grapple_ring_rework(
    orig_mesh: &Mesh,
    orig_verts: &[Vec3],
    orig_parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 4 || orig_mesh.vertices.len() < 50 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 1.6 || sz.x > 3.2 || sz.z < 1.1 || sz.z > 2.5 {
        return None;
    }

    let material = get_or_register_grapple_ring_material(scene);
    let parsed = parsed_grapple_ring();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 8);
    let mut normals = Vec::with_capacity(total_tris + 8);
    let mut weights = Vec::with_capacity(total_tris + 8);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let bone_idx: u8 = match part.name.as_str() {
            "gr_jaw_r" | "gr_pin_r" => 1,
            "gr_jaw_l" | "gr_pin_l" => 2,
            "gr_rotor_cap" | "gr_rotor" => 3,
            _ => 0,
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

    let mut out_parts = vec![ReworkedCharPart {
        material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners,
        is_liquid_glass: false,
    }];

    // Preserve Ubisoft's original translucent spinning rotor motion-blur disc (`grapmachine_blur.gf`)
    // cleanly skinned to `bone 3` so rotor motion looks authentically fluid in Modern mode!
    for op in orig_parts {
        let is_blur = scene
            .materials
            .get(op.material)
            .and_then(|m| m.layers.first())
            .and_then(|l| scene.textures.get(l.texture))
            .is_some_and(|t| t.path == "charact/grapmachine_blur.gf");
        if !is_blur || op.corners.is_empty() {
            continue;
        }
        let mut blur_corners = Vec::with_capacity(op.corners.len());
        let mut blur_map: HashMap<u16, u32> = HashMap::new();
        for &(vi, uv0, _) in &op.corners {
            let Some(&pos) = orig_verts.get(vi as usize) else { continue };
            let out_idx = *blur_map.entry(vi).or_insert_with(|| {
                let idx = vertices.len() as u32;
                vertices.push(pos);
                normals.push(Vec3::Z);
                weights.push(vec![(3u8, 1.0)]);
                idx
            });
            blur_corners.push((out_idx, uv0));
        }
        if !blur_corners.is_empty() {
            out_parts.push(ReworkedCharPart {
                material: op.material,
                diffuse: op.diffuse,
                ambient: op.ambient,
                unlit_additive: op.unlit_additive,
                corners: blur_corners,
                is_liquid_glass: false,
            });
        }
    }

    Some(ReworkedCharacterMesh { vertices, normals, weights, parts: out_parts })
}

fn build_rigid_baked(parsed: &ParsedBakedObj, material: usize) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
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

fn build_rigid_sculta<F>(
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

/// Chased 24K Royal Teensie Crown Relic (`LAU_mKey obj[0]`, `Flash_20`, `sfx/gold02_txy_reflect.gf`, `bones = 0`).
pub(super) fn try_build_golden_key_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 30 || orig_mesh.vertices.len() > 200 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 0.65 || sz.x > 1.25 || sz.z < 0.70 || sz.z > 1.35 {
        return None;
    }
    let material = get_or_register_golden_key_material(scene);
    Some(build_rigid_baked(parsed_golden_key(), material))
}

/// Hoodlum Warship & Summit Timber Flagpole Mast (`MAT_mFlag obj[6]`, `mountain/mo_boisetcorde.gf`, `bones = 0`).
pub(super) fn try_build_flagpole_mast_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 40 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.z < 4.2 || sz.z > 6.5 || sz.x > 0.9 || sz.y > 0.9 {
        return None;
    }
    let material = get_or_register_world_gear_material(scene);
    Some(build_rigid_sculta(parsed_flagpole_mast(), material, |part, p, fn_tri| {
        match part {
            "mast_pole" => {
                let ang = p.y.atan2(p.x - 0.08);
                let u = ping_pong((ang + PI) / PI);
                let v = ping_pong(p.z * 0.72);
                remap_tile(u, v, TILE_CEDAR)
            }
            "mast_rope_low" | "mast_rope_mid" | "mast_rope_top" => {
                let ang = p.y.atan2(p.x - 0.08);
                let u = ping_pong((ang + PI) / PI);
                let v = ping_pong(p.z * 2.2);
                remap_tile(u, v, TILE_SNOW_ROPE)
            }
            _ => triplanar_uv(p, fn_tri, 3.2, TILE_DARK_TRIM),
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_wgpu::wgpu;

    #[test]
    fn world_gear_sculta_meshes_and_atlas_valid() {
        let g = parsed_grapple_ring();
        let k = parsed_golden_key();
        let m = parsed_flagpole_mast();
        let gt: usize = g.parts.iter().map(|p| p.tris.len()).sum();
        let kt: usize = k.parts.iter().map(|p| p.tris.len()).sum();
        let mt: usize = m.parts.iter().map(|p| p.tris.len()).sum();
        assert!((1400..=2800).contains(&gt), "grapple_ring tris={gt}");
        assert!((1600..=3600).contains(&kt), "golden_key tris={kt}");
        assert!((600..=1600).contains(&mt), "flagpole_mast tris={mt}");

        // Verify all 4 bone-assigned grapple_ring objects exist and gr_hub stays strictly <= z +0.285!
        for req in ["gr_hub", "gr_jaw_r", "gr_jaw_l", "gr_rotor_cap"] {
            assert!(g.parts.iter().any(|p| p.name == req && !p.tris.is_empty()), "missing grapple_ring part {req}");
        }
        let hub = g.parts.iter().find(|p| p.name == "gr_hub").unwrap();
        let hub_max_z = hub
            .tris
            .iter()
            .flat_map(|t| t.iter().map(|&(vi, _, _)| g.positions[vi].z))
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(hub_max_z <= 0.2855, "gr_hub max_z={hub_max_z} must stay <= +0.285");
        assert!(!g.uvs.is_empty() && !k.uvs.is_empty());

        for tex in [baked_grapple_ring_textures(), baked_golden_key_textures(), baked_world_gear_textures()] {
            assert!(!tex.albedo_emissive_mips.is_empty());
            assert!(!tex.normal_pbr_mips.is_empty());
            assert_eq!(tex.albedo_emissive_mips[0].len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        }
    }

    #[test]
    fn world_gear_live_vulkan_verification() {
        let Some(dir) = r3_data::install::guess() else { return };
        let preview_dir = std::env::var_os("PACK2_PREVIEW_DIR").map(std::path::PathBuf::from);
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("world_gear_test"),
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
            label: Some("world_gear_target"),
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

        let bay_gr = data.dev_showcase.iter().find(|i| i.title == "LockJaw Grapple Ring").expect("Grapple Ring bay").clone();
        let bay_key = data.dev_showcase.iter().find(|i| i.internal_name == "LAU_mKey").expect("Golden Key bay").clone();

        for bay in [&bay_gr, &bay_key] {
            assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn, "{} must be BuiltIn", bay.title);
            assert!(
                bay.modern_tris > bay.orig_tris + 400,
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save world_gear shot");
            }
        };

        if let Some(pdir) = preview_dir.as_deref() {
            std::fs::create_dir_all(pdir).unwrap();
            let configs = [
                (&bay_gr, "grapple_ring", Vec3::new(1.55, -2.55, 0.70)),
                (&bay_key, "golden_key", Vec3::new(0.82, -1.32, 0.44)),
            ];
            for (bay, tag, off) in configs {
                let cam = look_at(bay.focus + off, bay.focus);
                render_shot(&mut renderer, &mut scene, &cam, true, Some(&pdir.join(format!("{tag}_modern.png"))));
                render_shot(&mut renderer, &mut scene, &cam, false, Some(&pdir.join(format!("{tag}_orig.png"))));
            }
        } else {
            let cam = look_at(bay_gr.focus + Vec3::new(1.55, -2.55, 0.70), bay_gr.focus);
            render_shot(&mut renderer, &mut scene, &cam, true, None);
        }

        // Verify real campaign levels (`wood_10`, `Flash_20`, `Sea_10`) register their dedicated PBR atlases!
        for (lvl_name, expected_tex) in [
            ("wood_10", GRAPPLE_RING_ALBEDO_TEX_PATH),
            ("Flash_20", GOLDEN_KEY_ALBEDO_TEX_PATH),
            ("Sea_10", WORLD_GEAR_ALBEDO_TEX_PATH),
        ] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut ldata, &modern, &mut lookup);
            assert!(
                ldata.textures.iter().any(|t| t.path == expected_tex),
                "{lvl_name} must register {expected_tex} PBR atlas!"
            );
        }
    }
}
