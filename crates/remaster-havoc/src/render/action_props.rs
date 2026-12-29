//! High-fidelity Action & Mansion Hard-Surface Prop Pack (`action_props`):
//! THREE iconic Rayman 3 inorganic props with lean watertight silhouettes and
//! dedicated 1024×1024 Cycles-baked / MaterialCraft PBR + DirectX/OpenGL tangent-space
//! normal atlases (1 draw call each):
//!
//! 1. **Rayman's Jet Funkyboard & Summit Snowboard** (`Mic_mRailsurf obj[0]` & `obj[1]`,
//!    **4 full levels — `sk8_00`, `sk8_10`, `sk8_20`, `mount_4x` + Dev Playground**,
//!    `charact/railsurf.gf`, `bones = 0`) — Blender 5.3 High-Poly Sculpt -> Cycles OptiX
//!    baked (`assets/funkyboard.obj`, `assets/funkyboard_snow.obj`,
//!    `assets/funkyboard_{albedo,pbr}.png`): sculpted curved twin-rocker hoverboard hull
//!    with rolled brushed-steel rub-rails & aerodynamic keel/skegs, 3D-sculpted 4-way
//!    symmetric baroque marquetry deck (recessed bronze-riveted gunmetal turbine medallion,
//!    broad brushed-silver filigree scroll plates, carved olive-gold & rosewood acanthus
//!    leaves with MaterialCraft `crate_wood` grain, plum hardwood frame), and multi-stage
//!    steampunk riveted cast-iron & tarnished-brass rocket thruster with cooling fins,
//!    stator vanes & glowing golden-amber plasma jet core.
//! 2. **Count Razoff's Spiked Harpoon-Mine** (`NIN_m_MineRazoff obj[0]`, **3 levels —
//!    `Swamp_50`, `Swamp_51`, `Tower_40` + Dev Playground**, `charact/raz_mine.gf`,
//!    `bones = 0`) — `assets/razoff_mine.obj` + `assets/action_props_{albedo,pbr}.png`:
//!    hammered cast-pewter spherical sea-mine with chamfered riveted equatorial weld band,
//!    8 octagonal dark-iron firing-port sockets, and 8 forged 4-faceted barbed steel
//!    harpoon spikes aligned to Ubisoft's exact 8 spike vectors.
//! 3. **Count Razoff's Mansion Gothic Wrought-Iron Floor Candelabra** (static
//!    `maraisbego/mar_candel.gf`, **`Swamp_50` + `ten_map` — 9+ standalone floor
//!    candelabra + Dev Playground**) — Blender 5.3 High-Poly Sculpt -> Cycles OptiX baked
//!    (`assets/mansion_candelabra.obj`, `assets/mansion_candelabra_{albedo,pbr}.png`):
//!    ornate tripod claw base with 3-toed talon feet & forged scroll brackets, fluted
//!    baroque wrought-iron & antique-bronze baluster column + gadrooned urn calyx, gothic
//!    3-pronged crown cage cradling a glowing faceted ruby gem orb, 3 swept S-scroll arms
//!    with beveled triangular drip bobèches, and 3 staggered sculpted dripping golden
//!    beeswax pillar candles with melted wax wells & glowing ember wicks.
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 meshes
//! whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

// --- Dedicated Blender 5.3 Cycles OptiX Baked Assets (Funkyboard + Candelabra) ---
const FUNKYBOARD_OBJ: &str = include_str!("../../assets/funkyboard.obj");
const FUNKYBOARD_SNOW_OBJ: &str = include_str!("../../assets/funkyboard_snow.obj");
const FUNKYBOARD_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/funkyboard_albedo.png");
const FUNKYBOARD_PBR_PNG: &[u8] = include_bytes!("../../assets/funkyboard_pbr.png");
pub(crate) const FUNKYBOARD_ALBEDO_TEX_PATH: &str = "procedural/funkyboard_albedo.gf";
const FUNKYBOARD_PBR_TEX_PATH: &str = "procedural/funkyboard_pbr.gf";

const CANDELABRA_OBJ: &str = include_str!("../../assets/mansion_candelabra.obj");
const CANDELABRA_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/mansion_candelabra_albedo.png");
const CANDELABRA_PBR_PNG: &[u8] = include_bytes!("../../assets/mansion_candelabra_pbr.png");
pub(crate) const CANDELABRA_ALBEDO_TEX_PATH: &str = "procedural/mansion_candelabra_albedo.gf";
const CANDELABRA_PBR_TEX_PATH: &str = "procedural/mansion_candelabra_pbr.gf";

// --- Untouched Razoff Spiked Harpoon-Mine (Sculta + MaterialCraft) ---
const RAZOFF_MINE_OBJ: &str = include_str!("../../assets/razoff_mine.obj");
const ACTION_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/action_props_albedo.png");
const ACTION_PBR_PNG: &[u8] = include_bytes!("../../assets/action_props_pbr.png");
const ATLAS_SIZE: u32 = 1024;
pub(crate) const ACTION_ALBEDO_TEX_PATH: &str = "procedural/action_props_albedo.gf";
const ACTION_PBR_TEX_PATH: &str = "procedural/action_props_pbr.gf";

const TILE_PEWTER: (f32, f32, f32, f32) = (0.504, 0.996, 0.004, 0.496);
const TILE_IRON: (f32, f32, f32, f32) = (0.004, 0.371, 0.504, 0.754);
const TILE_STEEL: (f32, f32, f32, f32) = (0.754, 0.996, 0.504, 0.754);

// =============================================================================
// Parsers: Cycles-Baked OBJ (v/vt/vn with [u, 1 - v]) + Sculta OBJ (razoff_mine)
// =============================================================================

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
    let mut normals = Vec::with_capacity(4096);
    let mut uvs = Vec::with_capacity(8192);
    let mut tris = Vec::with_capacity(2560);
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

struct ScultaObjPart {
    name: String,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedScultaObj {
    positions: Vec<Vec3>,
    parts: Vec<ScultaObjPart>,
    lo: Vec3,
    hi: Vec3,
}

fn parse_sculta_obj(src: &str, smooth_cos: f32) -> ParsedScultaObj {
    let mut positions = Vec::with_capacity(1024);
    let mut normals = Vec::with_capacity(2048);
    let mut raw_parts: Vec<(String, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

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
    ParsedScultaObj { positions, parts, lo, hi }
}

fn parsed_funkyboard() -> &'static ParsedBakedObj {
    static C: OnceLock<ParsedBakedObj> = OnceLock::new();
    C.get_or_init(|| parse_baked_obj(FUNKYBOARD_OBJ))
}

fn parsed_funkyboard_snow() -> &'static ParsedBakedObj {
    static C: OnceLock<ParsedBakedObj> = OnceLock::new();
    C.get_or_init(|| parse_baked_obj(FUNKYBOARD_SNOW_OBJ))
}

fn parsed_razoff_mine() -> &'static ParsedScultaObj {
    static C: OnceLock<ParsedScultaObj> = OnceLock::new();
    C.get_or_init(|| parse_sculta_obj(RAZOFF_MINE_OBJ, 0.65))
}

fn parsed_candelabra() -> &'static ParsedBakedObj {
    static C: OnceLock<ParsedBakedObj> = OnceLock::new();
    C.get_or_init(|| parse_baked_obj(CANDELABRA_OBJ))
}

// =============================================================================
// Embedded 1024×1024 Baked Atlases & Material Registration
// =============================================================================

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("embedded action_props PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf).expect("embedded action_props PNG decode");
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for ch in buf.chunks_exact(3) {
                out.extend_from_slice(&[ch[0], ch[1], ch[2], 255]);
            }
            out
        }
        _ => panic!("unexpected color type {:?}", info.color_type),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn decode_atlas_pair(alb_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(alb_png)]).expect(label);
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png)]).expect(label);
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_action_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| decode_atlas_pair(ACTION_ALBEDO_PNG, ACTION_PBR_PNG, "action_props atlas"))
}

fn baked_funkyboard_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| decode_atlas_pair(FUNKYBOARD_ALBEDO_PNG, FUNKYBOARD_PBR_PNG, "funkyboard atlas"))
}

fn baked_candelabra_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| decode_atlas_pair(CANDELABRA_ALBEDO_PNG, CANDELABRA_PBR_PNG, "mansion_candelabra atlas"))
}

pub(crate) fn prewarm() {
    let _ = parsed_funkyboard();
    let _ = parsed_funkyboard_snow();
    let _ = parsed_razoff_mine();
    let _ = parsed_candelabra();
    let _ = baked_action_textures();
    let _ = baked_funkyboard_textures();
    let _ = baked_candelabra_textures();
}

fn get_or_register_pbr_material(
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

fn get_or_register_action_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_pbr_material(
        scene,
        ACTION_ALBEDO_TEX_PATH,
        ACTION_PBR_TEX_PATH,
        baked_action_textures(),
        1.85,
        1.15,
    )
}

fn get_or_register_funkyboard_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_pbr_material(
        scene,
        FUNKYBOARD_ALBEDO_TEX_PATH,
        FUNKYBOARD_PBR_TEX_PATH,
        baked_funkyboard_textures(),
        1.85,
        1.24,
    )
}

fn get_or_register_candelabra_material(scene: &mut LevelSceneData) -> usize {
    get_or_register_pbr_material(
        scene,
        CANDELABRA_ALBEDO_TEX_PATH,
        CANDELABRA_PBR_TEX_PATH,
        baked_candelabra_textures(),
        1.55,
        1.22,
    )
}

#[inline]
fn ping_pong(v: f32) -> f32 {
    let m = v.rem_euclid(2.0);
    if m <= 1.0 { m } else { 2.0 - m }
}

#[inline]
fn remap_tile(u: f32, v: f32, tile: (f32, f32, f32, f32)) -> [f32; 2] {
    [
        tile.0 + u.clamp(0.0, 1.0) * (tile.1 - tile.0),
        tile.2 + v.clamp(0.0, 1.0) * (tile.3 - tile.2),
    ]
}

fn triplanar_uv(p: Vec3, n: Vec3, scale: f32, tile: (f32, f32, f32, f32)) -> [f32; 2] {
    let a = n.abs();
    let (u, v) = if a.z >= a.x && a.z >= a.y {
        (p.x * scale, p.y * scale)
    } else if a.x >= a.y {
        (p.y * scale, -p.z * scale)
    } else {
        (p.x * scale, -p.z * scale)
    };
    remap_tile(ping_pong(u + 0.5), ping_pong(v + 0.5), tile)
}

fn mesh_bounds(mesh: &Mesh) -> Option<(Vec3, Vec3)> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for p in &mesh.parts {
        for tri in &p.triangles {
            for &vi in tri {
                if let Some(&raw) = mesh.vertices.get(vi as usize) {
                    let v = Vec3::from(raw);
                    lo = lo.min(v);
                    hi = hi.max(v);
                    any = true;
                }
            }
        }
    }
    any.then_some((lo, hi))
}

fn fit_matrix_bounds(orig: &Mesh, mod_lo: Vec3, mod_hi: Vec3) -> (Mat4, Mat3) {
    let (orig_lo, orig_hi) = mesh_bounds(orig).unwrap_or((mod_lo, mod_hi));
    let orig_ctr = (orig_lo + orig_hi) * 0.5;
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.05));
    let mod_ctr = (mod_lo + mod_hi) * 0.5;
    let mod_sz = (mod_hi - mod_lo).max(Vec3::splat(0.05));
    let scale = orig_sz / mod_sz;
    let m = Mat4::from_translation(orig_ctr) * Mat4::from_scale(scale) * Mat4::from_translation(-mod_ctr);
    let nm = Mat3::from_mat4(m).inverse().transpose();
    (m, nm)
}

// =============================================================================
// 1. RAYMAN'S JET FUNKYBOARD & SUMMIT SNOWBOARD (`Mic_mRailsurf obj[0]` & `obj[1]`)
// =============================================================================

pub(super) fn try_build_funkyboard_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.parts.len() != 1 {
        return None;
    }
    let tris = orig_mesh.parts[0].triangles.len();
    if !(24..=450).contains(&tris) {
        return None;
    }
    let is_jet = tris > 120;
    let parsed = if is_jet { parsed_funkyboard() } else { parsed_funkyboard_snow() };
    let (fit, n_fit) = fit_matrix_bounds(orig_mesh, parsed.lo, parsed.hi);
    let material = get_or_register_funkyboard_material(scene);

    let total_tris = parsed.tris.len();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for &tri in &parsed.tris {
        for &(vi, ti, ni) in &tri {
            let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                let idx = vertices.len() as u32;
                vertices.push(fit.transform_point3(parsed.positions[vi]));
                normals.push((n_fit * parsed.normals[ni]).normalize_or(Vec3::Z));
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

// =============================================================================
// 2. COUNT RAZOFF'S SPIKED HARPOON-MINE (`NIN_m_MineRazoff obj[0]`) — UNTOUCHED!
// =============================================================================

pub(super) fn try_build_razoff_mine_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.parts.len() != 1 {
        return None;
    }
    let tris = orig_mesh.parts[0].triangles.len();
    if !(120..=1200).contains(&tris) {
        return None;
    }
    let parsed = parsed_razoff_mine();
    let (fit, n_fit) = fit_matrix_bounds(orig_mesh, parsed.lo, parsed.hi);
    let material = get_or_register_action_material(scene);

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
            for &(vi, n_loc) in &tri {
                let p = parsed.positions[vi];
                let n = (n_fit * n_loc).normalize_or(Vec3::Z);
                let nk = (
                    (n.x * 1000.0).round() as i32,
                    (n.y * 1000.0).round() as i32,
                    (n.z * 1000.0).round() as i32,
                );
                let out_idx = *vert_map.entry((pi, vi, nk.0, nk.1, nk.2)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(fit.transform_point3(p));
                    normals.push(n);
                    idx
                });
                let uv = if part.name == "mine_hull" {
                    let u = ping_pong((p.y.atan2(p.x) + PI) / PI * 2.0);
                    let v = (p.z / 0.50 * 0.5 + 0.5).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_PEWTER)
                } else if part.name == "mine_band" {
                    let u = ping_pong((p.y.atan2(p.x) + PI) / PI * 3.0);
                    let v = ((p.z + 0.058) / 0.116).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_IRON)
                } else if part.name.starts_with("mine_spike") {
                    let r = p.length();
                    let u = ping_pong((p.y.atan2(p.x) + PI) / PI * 2.0);
                    let v = ((r - 0.45) / 0.80).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_STEEL)
                } else {
                    triplanar_uv(p, fn_tri, 3.2, TILE_IRON)
                };
                corners.push((out_idx, uv));
            }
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

// =============================================================================
// 3. COUNT RAZOFF'S MANSION GOTHIC WROUGHT-IRON FLOOR CANDELABRA (`mar_candel.gf`)
// =============================================================================

/// Returns `true` when `mesh` is a standalone upright Mansion Gothic Floor Candelabra
/// (`maraisbego/mar_candel.gf`, `1` part, `30..=360` tris, `~1.0..2.4m` wide × `~3.4..5.2m` tall).
pub(super) fn is_standalone_mansion_candelabra(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_c = norm == "maraisbego/mar_candel.gf"
        || norm == "maraisbego/mar_candel.tga"
        || norm.ends_with("/maraisbego/mar_candel.gf")
        || norm.ends_with("/maraisbego/mar_candel.tga");
    if !is_c || mesh.parts.len() != 1 {
        return false;
    }
    let tris = mesh.parts[0].triangles.len();
    if !(30..=360).contains(&tris) {
        return false;
    }
    let Some((lo, hi)) = mesh_bounds(mesh) else { return false };
    let sz = hi - lo;
    sz.x >= 0.80 && sz.x <= 2.60 && sz.y >= 0.80 && sz.y <= 2.60 && sz.z >= 3.20 && sz.z <= 5.50
}

/// Appends the Cycles-baked Mansion Gothic Wrought-Iron Floor Candelabra aligned 1:1 with `orig_mesh`
/// (tripod claw feet pinned flush to `orig_lo.z`!).
pub(super) fn append_mansion_candelabra_modern_geometry(
    out: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    avg_lit: [f32; 4],
) -> (Range<u32>, usize) {
    let mat_slot = get_or_register_candelabra_material(out);
    let parsed = parsed_candelabra();
    let (orig_lo, orig_hi) = mesh_bounds(orig_mesh).unwrap_or((parsed.lo, parsed.hi));
    let orig_ctr = Vec3::new((orig_lo.x + orig_hi.x) * 0.5, (orig_lo.y + orig_hi.y) * 0.5, orig_lo.z);
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.10));
    let mod_ctr = Vec3::new((parsed.lo.x + parsed.hi.x) * 0.5, (parsed.lo.y + parsed.hi.y) * 0.5, parsed.lo.z);
    let mod_sz = (parsed.hi - parsed.lo).max(Vec3::splat(0.10));
    let xy_scale = ((orig_sz.x / mod_sz.x) + (orig_sz.y / mod_sz.y)) * 0.5;
    let scale = Vec3::new(xy_scale, xy_scale, orig_sz.z / mod_sz.z);
    let fit = Mat4::from_translation(orig_ctr) * Mat4::from_scale(scale) * Mat4::from_translation(-mod_ctr);
    let world = inst_mat * fit;
    let n_mat = Mat3::from_mat4(world).inverse().transpose();

    let start = out.vertices.len() as u32;
    for &tri in &parsed.tris {
        for &(vi, ti, ni) in &tri {
            let wp = world.transform_point3(parsed.positions[vi]);
            let wn = (n_mat * parsed.normals[ni]).normalize_or(Vec3::Z);
            let uv = parsed.uvs[ti];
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
    fn action_props_sculta_meshes_and_atlas_valid() {
        let fb = parsed_funkyboard();
        let fbs = parsed_funkyboard_snow();
        let mn = parsed_razoff_mine();
        let cd = parsed_candelabra();
        let fbt = fb.tris.len();
        let fbst = fbs.tris.len();
        let mnt: usize = mn.parts.iter().map(|p| p.tris.len()).sum();
        let cdt = cd.tris.len();
        assert!((1600..=3000).contains(&fbt), "funkyboard tris={fbt}");
        assert!((700..=1600).contains(&fbst), "funkyboard_snow tris={fbst}");
        assert!((1000..=2600).contains(&mnt), "razoff_mine tris={mnt}");
        assert!((1400..=2800).contains(&cdt), "mansion_candelabra tris={cdt}");

        for tex in [baked_action_textures(), baked_funkyboard_textures(), baked_candelabra_textures()] {
            assert!(!tex.albedo_emissive_mips.is_empty());
            assert!(!tex.normal_pbr_mips.is_empty());
            assert_eq!(tex.albedo_emissive_mips[0].len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        }
    }

    #[test]
    fn action_props_live_vulkan_verification() {
        let Some(dir) = r3_data::install::guess() else { return };
        let preview_dir = std::env::var_os("PACK5_PREVIEW_DIR").map(std::path::PathBuf::from);
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("action_props_test"),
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
            label: Some("action_target"),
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

        let bay_fb = data.dev_showcase.iter().find(|i| i.internal_name == "Mic_mRailsurf").expect("Funkyboard bay").clone();
        let bay_mn = data.dev_showcase.iter().find(|i| i.internal_name == "NIN_m_MineRazoff").expect("Razoff Mine bay").clone();
        let bay_cd = data.dev_showcase.iter().find(|i| i.title == "Mansion Gothic Candelabra").expect("Candelabra bay").clone();

        for bay in [&bay_fb, &bay_mn, &bay_cd] {
            assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn, "{} must be BuiltIn", bay.title);
            assert!(
                bay.modern_tris > bay.orig_tris + 200,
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save action shot");
            }
        };

        if let Some(pdir) = preview_dir.as_deref() {
            std::fs::create_dir_all(pdir).unwrap();
            let configs = [
                (&bay_fb, "funkyboard", Vec3::new(2.00, -2.50, 1.40)),
                (&bay_mn, "razoff_mine", Vec3::new(1.85, -2.35, 0.85)),
                (&bay_cd, "mansion_candelabra", Vec3::new(2.20, -4.60, 1.30)),
            ];
            for (bay, tag, off) in configs {
                let cam = look_at(bay.focus + off, bay.focus);
                render_shot(&mut renderer, &mut scene, &cam, true, Some(&pdir.join(format!("{tag}_modern.png"))));
                render_shot(&mut renderer, &mut scene, &cam, false, Some(&pdir.join(format!("{tag}_orig.png"))));
            }
        } else {
            let cam = look_at(bay_fb.focus + Vec3::new(2.0, -2.5, 1.4), bay_fb.focus);
            render_shot(&mut renderer, &mut scene, &cam, true, None);
        }

        // Verify real campaign levels (`sk8_00`, `Swamp_50`, `Tower_40`) all hook their dedicated PBR atlases!
        for (lvl_name, expected_paths) in [
            ("sk8_00",   &[FUNKYBOARD_ALBEDO_TEX_PATH][..]),
            ("Swamp_50", &[CANDELABRA_ALBEDO_TEX_PATH, ACTION_ALBEDO_TEX_PATH][..]),
            ("Tower_40", &[ACTION_ALBEDO_TEX_PATH][..]),
        ] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let mut ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut ldata, &modern, &mut lookup);
            for &tex_path in expected_paths {
                assert!(
                    ldata.textures.iter().any(|t| t.path == tex_path),
                    "{lvl_name} must register {tex_path} PBR atlas!"
                );
            }
        }
    }
}
