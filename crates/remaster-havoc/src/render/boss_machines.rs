//! High-fidelity AAA Boss Contraptions Pack (`boss_machines`):
//! TWO iconic Rayman 3 boss mechanical contraptions sculpted in Blender 5.3 +
//! Cycles OptiX 2048→1024 baked (`DirectX -Y` Tangent Normals + 32-spp dual
//! Raytraced AO + MaterialCraft PBR):
//!
//! 1. **Horrible Machine / Boss Fly** (`SET_mTwinBF` Slot 0, **11 bones**,
//!    `charact/bossfly_body.gf` + `charact/bossfly_propeller.gf`) —
//!    `assets/horrible_machine.obj` + `assets/horrible_machine_{albedo,pbr}.png`:
//!    - `bone 0`: Hammered antique-brass & oxidized-copper bulbous boiler with
//!      riveted battleship-gunmetal skirt belt, glowing louvered side furnace
//!      vents, emerald-ooze copper drain spouts, bolted iron neck collar, twin
//!      backlit auxiliary mini-gauges, and a **hero 3D recessed bolted-copper
//!      backlit pressure gauge** (crisp high-res radial ticks, numerals, green→
//!      amber→crimson overpressure arc + proud 3D crimson-enameled spear needle!).
//!    - `bones 1 & 2`: Smoothly weight-blended corrugated plum-juice fuel hoses.
//!    - `bones 3 & 4`: Turned cast-bronze recoiling twin artillery cannon barrels.
//!    - `bone 5`: Faceted armored rusted-steel diamond rotor gearbox with glowing
//!      perforated plum-energy vents, 4 bent iron exhaust pipes & hinged knee-joint
//!      timber-and-iron support struts (`bones 0 ↔ 5`).
//!    - `bones 6 & 7`: Riveted gunmetal shoulder turret pods with flanged copper
//!      cannon collars, outer louvers & gimbal shoulder bearings.
//!    - `bone 8`: Clockwork bone-enamel Hoodlum skull piston head with copper eye
//!      sockets, glowing crimson optical lenses & vertical-bar jaw teeth grille.
//!    - `bone 9`: Hollow riveted iron drive collar + 12 solid 3D bevel-ground
//!      forged-bronze saw-spikes (exact bind-pose placement).
//!    - `bone 10`: **2D alpha cards converted to 100% solid 3D!** Central brass
//!      rotor spinner hub + 4 solid 3D cambered timber-spar, rope-lashed &
//!      stitched-canvas Hoodlum dragonfly-windmill propeller wings.
//!
//! 2. **Master Kaag Stomping Walker Gantry** (`LAU_mMastercagSnipe` **Slot 0 ONLY**,
//!    **7 bones**, `charact/masterportic.gf`, preserving Slot 12 Hoodlum pilot!) —
//!    `assets/master_kaag_gantry.obj` + `assets/master_kaag_gantry_{albedo,pbr}.png`:
//!    - `bone 0`: Hand-hewn rough-sawn oak timber crossbeam arch, central riveted
//!      forged-iron apex saddle clamp, bolted iron corner gussets, diagonal timber
//!      knee braces, rear-swept upright support posts, solid flared iron hip hoods,
//!      and **mechanically realistic overhead rigging hardware**: wrap-around
//!      through-bolted forged-iron saddle straps, whipped hemp lashing collars,
//!      heavy forged-iron guide eyelet loops & grooved cast-brass pulley sheaves
//!      with curved braided hemp ropes seated physically inside the pulley grooves.
//!    - `bones 0 ↔ 1/2/3/4`: Smoothly skinned 3D 3-strand twisted hemp steering
//!      and leg-hoist rigging ropes + pleated stitched rawhide knee gaiter bellows.
//!    - `bones 1 & 2`: Massive flared verdigris-patinated & rusted patchwork
//!      scrap-iron stomper leg drums with bolted forged-iron hoist yokes, brass
//!      D-shackles, and iconic recessed gothic-arched antique-brass 3-slot visor
//!      windows.
//!    - `bones 3 & 4`: Forged-iron D-stirrup pilot steering handles with turned
//!      oak cross-grips, brass ferrules & braided rope knots.
//!    - `bones 5 & 6`: Massive riveted iron-shod octagonal stomper boots with
//!      bolted front toe-cap armor & radial sole cleats pinned cleanly to the exact
//!      arena floor plane (`z = -12.016`).
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003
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

// --- Bay #111: Horrible Machine / Boss Fly (`SET_mTwinBF`, 11 bones) ---
const HORRIBLE_MACHINE_OBJ: &str = include_str!("../../assets/horrible_machine.obj");
const HORRIBLE_MACHINE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/horrible_machine_albedo.png");
const HORRIBLE_MACHINE_PBR_PNG: &[u8] = include_bytes!("../../assets/horrible_machine_pbr.png");
const HORRIBLE_MACHINE_ALBEDO_TEX_PATH: &str = "procedural/horrible_machine_albedo.gf";
const HORRIBLE_MACHINE_PBR_TEX_PATH: &str = "procedural/horrible_machine_pbr.gf";

// --- Bay #115: Master Kaag Contraption (`LAU_mMastercagSnipe` Slot 0, 7 bones) ---
const MASTER_KAAG_OBJ: &str = include_str!("../../assets/master_kaag_gantry.obj");
const MASTER_KAAG_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/master_kaag_gantry_albedo.png");
const MASTER_KAAG_PBR_PNG: &[u8] = include_bytes!("../../assets/master_kaag_gantry_pbr.png");
const MASTER_KAAG_ALBEDO_TEX_PATH: &str = "procedural/master_kaag_gantry_albedo.gf";
const MASTER_KAAG_PBR_TEX_PATH: &str = "procedural/master_kaag_gantry_pbr.gf";

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedSkinnedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    weights: Vec<Vec<(u8, f32)>>,
    parts: Vec<BakedObjPart>,
}

fn fallback_bone_from_part_name(name: &str) -> u8 {
    if let Some(rest) = name.strip_prefix('b') {
        if let Some(digits) = rest.get(0..2) {
            if let Ok(b) = digits.parse::<u8>() {
                return b;
            }
        }
    }
    0
}

fn parse_skinned_baked_obj(src: &str, bone_count: u8) -> ParsedSkinnedBakedObj {
    let mut positions = Vec::with_capacity(4096);
    let mut normals = Vec::with_capacity(8192);
    let mut uvs = Vec::with_capacity(12288);
    let mut weights: Vec<Vec<(u8, f32)>> = Vec::with_capacity(4096);
    let mut parts: Vec<BakedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("# bw ") {
            let mut it = rest.split_whitespace();
            if let Some(vi) = it.next().and_then(|s| s.parse::<usize>().ok()) {
                let mut ws: Vec<(u8, f32)> = Vec::new();
                for pair in it {
                    if let Some((bs, ws_str)) = pair.split_once(':') {
                        if let (Ok(b), Ok(w)) = (bs.parse::<u8>(), ws_str.parse::<f32>()) {
                            if b < bone_count && w > 0.001 {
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
        if line.starts_with('#') {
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

    if weights.len() < positions.len() {
        weights.resize_with(positions.len(), Vec::new);
    }
    for part in &parts {
        let fb = fallback_bone_from_part_name(&part.name).min(bone_count.saturating_sub(1));
        for tri in &part.tris {
            for &(vi, _, _) in tri {
                if weights[vi].is_empty() {
                    weights[vi] = vec![(fb, 1.0)];
                }
            }
        }
    }

    ParsedSkinnedBakedObj { positions, normals, uvs, weights, parts }
}

fn parsed_horrible_machine() -> &'static ParsedSkinnedBakedObj {
    static CACHE: OnceLock<ParsedSkinnedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_skinned_baked_obj(HORRIBLE_MACHINE_OBJ, 11))
}

fn parsed_master_kaag_gantry() -> &'static ParsedSkinnedBakedObj {
    static CACHE: OnceLock<ParsedSkinnedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_skinned_baked_obj(MASTER_KAAG_OBJ, 7))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("boss_machines PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("boss_machines PNG size")];
    let info = reader.next_frame(&mut buf).expect("boss_machines PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected boss_machines PNG color type {other:?}"),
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

fn baked_horrible_machine_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(HORRIBLE_MACHINE_ALBEDO_PNG, HORRIBLE_MACHINE_PBR_PNG, "horrible_machine")
    })
}

fn baked_master_kaag_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        load_baked_atlas(MASTER_KAAG_ALBEDO_PNG, MASTER_KAAG_PBR_PNG, "master_kaag_gantry")
    })
}

pub(crate) fn prewarm() {
    let _ = parsed_horrible_machine();
    let _ = parsed_master_kaag_gantry();
    let _ = baked_horrible_machine_textures();
    let _ = baked_master_kaag_textures();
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

fn build_skinned_baked(parsed: &ParsedSkinnedBakedObj, material: usize) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut weights = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        for &tri in &part.tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(parsed.normals[ni]);
                    weights.push(parsed.weights[vi].clone());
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

/// Bay #111 — Horrible Machine / Boss Fly (`SET_mTwinBF` Slot 0, `charact/bossfly_body.gf`, 11 bones).
pub(super) fn try_build_horrible_machine_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 11 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 5.0 || sz.x > 12.0 || sz.z < 8.0 || sz.z > 15.0 {
        return None;
    }
    let material = get_or_register_atlas_material(
        scene,
        HORRIBLE_MACHINE_ALBEDO_TEX_PATH,
        HORRIBLE_MACHINE_PBR_TEX_PATH,
        baked_horrible_machine_textures(),
        1.40,
        1.22,
    );
    Some(build_skinned_baked(parsed_horrible_machine(), material))
}

/// Bay #115 — Master Kaag Contraption (`LAU_mMastercagSnipe` Slot 0 ONLY, `charact/masterportic.gf`, 7 bones).
pub(super) fn try_build_master_kaag_gantry_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 7 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let sz = mesh_size(orig_mesh);
    if sz.x < 7.5 || sz.x > 14.0 || sz.z < 9.5 || sz.z > 16.0 {
        return None;
    }
    let material = get_or_register_atlas_material(
        scene,
        MASTER_KAAG_ALBEDO_TEX_PATH,
        MASTER_KAAG_PBR_TEX_PATH,
        baked_master_kaag_textures(),
        0.50,
        1.22,
    );
    Some(build_skinned_baked(parsed_master_kaag_gantry(), material))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_machines_meshes_weights_and_atlases_valid() {
        let hm = parsed_horrible_machine();
        let mk = parsed_master_kaag_gantry();
        let hm_tris: usize = hm.parts.iter().map(|p| p.tris.len()).sum();
        let mk_tris: usize = mk.parts.iter().map(|p| p.tris.len()).sum();
        assert!((2500..=7500).contains(&hm_tris), "horrible_machine tris={hm_tris}");
        assert!((2500..=7500).contains(&mk_tris), "master_kaag_gantry tris={mk_tris}");

        // Verify all 11 bones on Horrible Machine and all 7 bones on Master Kaag are weighted!
        let mut hm_bones = [false; 11];
        for ws in &hm.weights {
            assert!(!ws.is_empty());
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 0.01, "hm weight sum={sum}");
            for &(b, _) in ws {
                hm_bones[b as usize] = true;
            }
        }
        assert!(hm_bones.iter().all(|&used| used), "missing bone in horrible_machine: {hm_bones:?}");

        let mut mk_bones = [false; 7];
        for ws in &mk.weights {
            assert!(!ws.is_empty());
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 0.01, "mk weight sum={sum}");
            for &(b, _) in ws {
                mk_bones[b as usize] = true;
            }
        }
        assert!(mk_bones.iter().all(|&used| used), "missing bone in master_kaag_gantry: {mk_bones:?}");

        // Verify Master Kaag boots stay planted squarely on z = -12.016!
        let mk_min_z = mk.positions.iter().map(|p| p.z).fold(f32::INFINITY, f32::min);
        assert!((mk_min_z - (-12.016)).abs() < 0.01, "master_kaag min_z={mk_min_z}");

        for tex in [baked_horrible_machine_textures(), baked_master_kaag_textures()] {
            assert!(!tex.albedo_emissive_mips.is_empty());
            assert!(!tex.normal_pbr_mips.is_empty());
            assert_eq!(tex.albedo_emissive_mips[0].len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        }
    }
}
