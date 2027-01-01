//! High-fidelity Wave 3 Hero Gear Pack (`hero_props_wave3`):
//! TWO iconic camera-front Rayman 3 hero props sculpted in Blender 5.3 and
//! Cycles OptiX 2048→1024 baked (`DirectX NEG_Y` tangent-space normals,
//! 32-spp dual raytraced local + global AO, physically-based roughness and
//! metallic maps, strictly non-emissive `albedo.a == 0`):
//!
//! 1. **First-Person Razorfly Gunner Turret** (`Mic_mRazorFly` / `YAM_mRflyCine` /
//!    `NIN_m_SpaceFight` / `Mic_mFabShuttle`, Slot `22`, `0` bones,
//!    `charact/razorfly_gun.gf` — `tower_30`, `tower_40`, `lept_15`, `ship_map`) —
//!    `assets/razorfly_turret.{obj,albedo.png,pbr.png}`:
//!    - Spherical hammered-gunmetal riveted turret breech with draped olive-khaki
//!      stitched canvas flank strips, recessed copper-bezeled side trunnion ports,
//!      bolted top cast-brass ring-aperture gunner sight, and an ultra-detailed
//!      cockpit-facing rear armored hatch (`-Y`) featuring crossed forged-iron
//!      reinforcement straps, 12 hex flange bolts, copper inspection plates, and a
//!      recessed antique-brass pressure dial with a proud crimson indicator needle.
//!    - Scalloped 8-petal riveted oxidized-copper armor collar with subtle crevice
//!      verdigris patina and vent perforations.
//!    - Tapered hammered-steel & copper-rooted flared blunderbuss cannon barrel
//!      (`+Y`) with 3 riveted bronze barrel hoops, rolled forged muzzle lip, and a
//!      deep recessed matte soot-blackened bore.
//!    - Twin curved forged-iron control handlebars with bolted brass elbow knuckles,
//!      leather-wrapped grips, brass firing triggers, and flared bronze pommels,
//!      gripped cleanly by **Rayman's sculpted plump white cartoon fabric gloves**
//!      (4 curled fingers + opposable thumb + rolled plush wrist cuff welt + stitched
//!      back-of-hand darts).
//!
//! 2. **Murfy's Instruction Manual** (`NIN_m_MurfyIntro10` / `15` / `17` / `20` &
//!    `NIK_NIN_m_MurfyMenu00`, Slot `12`, `4` bones, `charact/booklet.gf` —
//!    `intro_10`, `intro_15`, `intro_17`, `intro_20`, `menu_00`) —
//!    `assets/murfy_booklet.{obj,albedo.png,pbr.png}`:
//!    - Solid beveled royal plum-purple pebble-grain embossed leather hardcover
//!      boards with gold-foil double border tooling, 5 raised ribbed leather spine
//!      hub bands, 4 chamfered antique gilded-brass corner clasps with tiny rivets,
//!      crisp front-cover Rayman portrait artwork, and razor-sharp pearl-white `"O"`
//!      back-cover emblem.
//!    - Recessed curved antique cream-parchment layered page block featuring a crisp
//!      hand-printed illustrated manual spread (rubric banner, instruction icon boxes,
//!      action diagram, and center spine-gutter AO) plus gilt-edged stacked page
//!      striations along all outer margins.
//!    - Smooth normalized 4-bone skinning (`# bw` across bones `0, 1, 2, 3`)
//!      preserving exact rest V-fold geometry and clean open-spread deformation
//!      across Murfy's reading and flipping states (`states 11–13`).
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's authentic 2003
//! meshes whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 1024;

// --- 1. First-Person Razorfly Gunner Turret (`charact/razorfly_gun.gf`, Slot 22, 0 bones) ---
const RAZORFLY_TURRET_OBJ: &str = include_str!("../../assets/razorfly_turret.obj");
const RAZORFLY_TURRET_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/razorfly_turret_albedo.png");
const RAZORFLY_TURRET_PBR_PNG: &[u8] = include_bytes!("../../assets/razorfly_turret_pbr.png");
const RAZORFLY_TURRET_ALBEDO_TEX_PATH: &str = "procedural/razorfly_turret_albedo.gf";
const RAZORFLY_TURRET_PBR_TEX_PATH: &str = "procedural/razorfly_turret_pbr.gf";

// --- 2. Murfy's Instruction Manual (`charact/booklet.gf`, Slot 12, 4 bones) ---
const MURFY_BOOKLET_OBJ: &str = include_str!("../../assets/murfy_booklet.obj");
const MURFY_BOOKLET_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/murfy_booklet_albedo.png");
const MURFY_BOOKLET_PBR_PNG: &[u8] = include_bytes!("../../assets/murfy_booklet_pbr.png");
const MURFY_BOOKLET_ALBEDO_TEX_PATH: &str = "procedural/murfy_booklet_albedo.gf";
const MURFY_BOOKLET_PBR_TEX_PATH: &str = "procedural/murfy_booklet_pbr.gf";

// =============================================================================
// Shared Cycles-Baked OBJ (Rigid + `# bw` Skinned) & 1024×1024 Atlas Loader
// =============================================================================

struct BakedObjPart {
    #[allow(dead_code)]
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    weights: Vec<Vec<(u8, f32)>>,
    parts: Vec<BakedObjPart>,
    #[allow(dead_code)]
    lo: Vec3,
    #[allow(dead_code)]
    hi: Vec3,
}

fn parse_baked_obj(src: &str, bone_count: u8) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs = Vec::with_capacity(8192);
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

    ParsedBakedObj { positions, normals, uvs, weights, parts, lo, hi }
}

fn parsed_razorfly_turret() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(RAZORFLY_TURRET_OBJ, 0))
}

fn parsed_murfy_booklet() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(MURFY_BOOKLET_OBJ, 4))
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

fn baked_razorfly_turret_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(RAZORFLY_TURRET_ALBEDO_PNG, RAZORFLY_TURRET_PBR_PNG, "razorfly_turret")
    })
}

fn baked_murfy_booklet_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(MURFY_BOOKLET_ALBEDO_PNG, MURFY_BOOKLET_PBR_PNG, "murfy_booklet")
    })
}

/// Pre-parse both Wave 3 Hero Gear OBJs and decode/mipmap their 1024×1024 PBR atlases
/// off the frame thread at startup so level transitions have zero hitching.
pub(crate) fn prewarm() {
    let _ = parsed_razorfly_turret();
    let _ = parsed_murfy_booklet();
    let _ = baked_razorfly_turret_textures();
    let _ = baked_murfy_booklet_textures();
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
        // `emissive_boost >= 0.5` is required by `level.wgsl::shade_pbr_character`
        // (all pixels remain strictly non-emissive because `albedo.a == 0`).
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

fn build_skinned_mesh(parsed: &ParsedBakedObj, material: usize) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for (pi, part) in parsed.parts.iter().enumerate() {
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
                        .unwrap_or_else(|| vec![(0, 1.0)]);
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
// 1. First-Person Razorfly Gunner Turret (`charact/razorfly_gun.gf`, Slot 22)
// =============================================================================

/// First-Person Razorfly Gunner Turret viewmodel (`Mic_mRazorFly`, `YAM_mRflyCine`,
/// `NIN_m_SpaceFight`, `Mic_mFabShuttle`, Slot `22`, `0` bones, `charact/razorfly_gun.gf`
/// across `tower_30`, `tower_40`, `lept_15`, `ship_map`).
pub(super) fn try_replace_razorfly_turret(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 100 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 22 bounds: 2.193 × 2.353 × 1.091 m
    if !(1.50..=3.20).contains(&sz.x)
        || !(1.60..=3.40).contains(&sz.y)
        || !(0.65..=1.80).contains(&sz.z)
    {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        RAZORFLY_TURRET_ALBEDO_TEX_PATH,
        RAZORFLY_TURRET_PBR_TEX_PATH,
        baked_razorfly_turret_textures(),
        0.65,
        1.18,
    );
    Some(build_rigid_mesh(parsed_razorfly_turret(), material))
}

// =============================================================================
// 2. Murfy's Instruction Manual (`charact/booklet.gf`, Slot 12, 4 bones)
// =============================================================================

/// Murfy's Instruction Manual (`charact/booklet.gf`, Slot `12`, `4` bones across all 5
/// Murfy intro/menu models in `intro_10`, `intro_15`, `intro_17`, `intro_20`, `menu_00`).
pub(super) fn try_replace_murfy_booklet(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 4 || orig_mesh.vertices.len() < 12 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    // Exact Slot 12 rest bounds: 0.654 × 0.504 × 0.953 m
    if !(0.35..=1.10).contains(&sz.x)
        || !(0.25..=0.95).contains(&sz.y)
        || !(0.55..=1.50).contains(&sz.z)
    {
        return None;
    }

    let material = get_or_register_atlas_material(
        scene,
        MURFY_BOOKLET_ALBEDO_TEX_PATH,
        MURFY_BOOKLET_PBR_TEX_PATH,
        baked_murfy_booklet_textures(),
        0.65,
        1.15,
    );
    Some(build_skinned_mesh(parsed_murfy_booklet(), material))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_watertight_unit_normals(label: &str, obj: &ParsedBakedObj) {
        assert!(!obj.normals.is_empty(), "{label} has no normals");
        for (i, &n) in obj.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                n.is_finite() && (0.95..=1.05).contains(&len),
                "{label} normal[{i}] not unit length: {len} ({n:?})"
            );
        }

        // Guard against inside-out solids, flipped winding, or open/non-manifold edges
        // that Vulkan (`cull: true`) would backface-cull or silhouette-tear!
        for part in &obj.parts {
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            let mut edge_counts: HashMap<(usize, usize), usize> =
                HashMap::with_capacity(part.tris.len() * 2);

            for &[(v0, _, n0), (v1, _, n1), (v2, _, n2)] in &part.tris {
                let p0 = obj.positions[v0];
                let p1 = obj.positions[v1];
                let p2 = obj.positions[v2];
                let gn = (p1 - p0).cross(p2 - p0);
                let an = obj.normals[n0] + obj.normals[n1] + obj.normals[n2];
                if gn.dot(an) < -1e-6 {
                    flipped += 1;
                }
                let a = p0.as_dvec3();
                let b = p1.as_dvec3();
                let c = p2.as_dvec3();
                vol6 += a.dot(b.cross(c));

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

    fn assert_pbr_atlas_valid(label: &str, tex: &BakedAtlasTextures) {
        assert!(!tex.albedo_emissive_mips.is_empty(), "{label} empty albedo mips");
        assert!(!tex.normal_pbr_mips.is_empty(), "{label} empty pbr mips");
        let alb = &tex.albedo_emissive_mips[0];
        let pbr = &tex.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        // Strictly non-emissive guard (`albedo.a == 0` everywhere!)
        let max_alpha = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
        assert_eq!(
            max_alpha, 0,
            "{label} albedo must be strictly non-emissive (albedo.a == 0), got max={max_alpha}"
        );

        // Guard against blank/black/OOM bakes on EVERY PBR channel (Nx, Ny, Metallic, Roughness)
        for ch in 0..4 {
            let mut lo = 255u8;
            let mut hi = 0u8;
            let mut seen = [false; 256];
            for px in pbr.chunks_exact(4) {
                let v = px[ch];
                lo = lo.min(v);
                hi = hi.max(v);
                seen[v as usize] = true;
            }
            let uniq = seen.iter().filter(|&&b| b).count();
            assert!(
                hi.saturating_sub(lo) >= 40 && uniq >= 20,
                "{label} pbr channel {ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }

        // Verify rich non-black albedo coverage
        let bright_px = alb
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 45)
            .count();
        assert!(bright_px > 200_000, "{label} albedo too dark: {bright_px} bright px");
    }

    #[test]
    fn wave3_hero_gear_meshes_weights_and_atlases_valid() {
        // 1. First-Person Razorfly Gunner Turret (Slot 22, 0-bone rigid)
        let turret = parsed_razorfly_turret();
        let turret_tris: usize = turret.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (1900..=2700).contains(&turret_tris),
            "razorfly_turret tri budget out of range (1900..=2700): {turret_tris}"
        );
        assert_watertight_unit_normals("razorfly_turret", turret);
        assert!(
            turret.lo.x >= -1.12 && turret.hi.x <= 1.12
                && turret.lo.y >= -0.73 && turret.hi.y <= 1.67
                && turret.lo.z >= -0.28 && turret.hi.z <= 0.85,
            "razorfly_turret bounds drifted: lo={:?} hi={:?}",
            turret.lo,
            turret.hi
        );

        // 2. Murfy's Instruction Manual (Slot 12, 4-bone skinned)
        let booklet = parsed_murfy_booklet();
        let booklet_tris: usize = booklet.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (650..=1100).contains(&booklet_tris),
            "murfy_booklet tri budget out of range (650..=1100): {booklet_tris}"
        );
        assert_watertight_unit_normals("murfy_booklet", booklet);
        assert!(
            booklet.lo.x >= -0.025 && booklet.hi.x <= 0.675
                && booklet.lo.y >= -0.525 && booklet.hi.y <= 0.025
                && booklet.lo.z >= -0.495 && booklet.hi.z <= 0.495,
            "murfy_booklet bounds drifted: lo={:?} hi={:?}",
            booklet.lo,
            booklet.hi
        );

        // Every vertex of murfy_booklet must carry normalized 4-bone weights, using all 4 bones!
        assert_eq!(
            booklet.weights.len(),
            booklet.positions.len(),
            "every murfy_booklet vertex must carry explicit 4-bone weights"
        );
        let mut used_bones = [false; 4];
        for (vi, ws) in booklet.weights.iter().enumerate() {
            assert!(!ws.is_empty(), "murfy_booklet vert {vi} has empty weights");
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!(
                (sum - 1.0).abs() < 1e-3,
                "murfy_booklet vert {vi} weight sum={sum} != 1.0"
            );
            for &(b, w) in ws {
                assert!(b < 4 && w > 0.0, "invalid bone weight ({b}, {w}) on vert {vi}");
                used_bones[b as usize] = true;
            }
        }
        assert!(
            used_bones.iter().all(|&u| u),
            "murfy_booklet must weight all 4 bones, got {used_bones:?}"
        );

        // Audit both 1024×1024 Cycles-baked non-emissive PBR atlases
        assert_pbr_atlas_valid("razorfly_turret", baked_razorfly_turret_textures());
        assert_pbr_atlas_valid("murfy_booklet", baked_murfy_booklet_textures());
    }
}
