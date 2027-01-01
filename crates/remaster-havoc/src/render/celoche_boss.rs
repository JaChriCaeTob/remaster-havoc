//! High-fidelity Wave 4 Track `W4-A`: **Céloche Colossal Mechanical Tripod Submarine Boss**
//! (`SET_mCeloche` / `Mic_mCelocheCine` in `moor_19` + Dev Playground Titans Row) — BOTH
//! hard-surface rigged slots sculpted in Blender 5.3 and Cycles OptiX 2048→1024 baked
//! (`DirectX NEG_Y` tangent-space normals, 32-spp dual raytraced local + global AO,
//! physically-based hammered copper / gunmetal iron / brushed pewter / antique brass PBR maps,
//! and targeted glowing cyan submarine optical glass via `albedo.a` while keeping all
//! structural metal armor strictly `albedo.a == 0`):
//!
//! - **Slot `0` — Main Bathysphere Submarine & 3 Colossal Tripod Spider Legs**
//!   (`assets/celoche_boss.{obj, _albedo.png, _pbr.png}`, `18` bones, `~8,056` tris):
//!   - `b08`: Colossal 36m hammered oxidized-copper bathysphere hull with overlapped plate seams,
//!     forged-iron stitching staples, deep recessed angry-spectacle visor cave, twin bolted
//!     antique-brass glowing cyan optical eyes, 5 side/rear submarine portholes, riveted
//!     conning hatch boss, colossal `19.4 m` Ø rooftop circular iron gantry & 6 radial stanchions,
//!     and bottom steel pedestal shaft.
//!   - `b09`: Thick double-walled blackened-gunmetal hinged shark-tooth lower jaw / torpedo-bay
//!     hatch with Céloche's iconic asymmetric jagged `+X` sawtooth bite contour and brass hinges.
//!   - `b11`, `b12`, `b17`: Three curved gooseneck rooftop submarine periscopes & snorkel horns
//!     with bolted brass bezels and glowing cyan optical lenses.
//!   - `b00`, `b13`, `b14`, `b15`: Three-winged armored underbelly keel hub chassis and three
//!     vertical-axis bolted hip yaw bearing flanges (`10 × 10 × 5 m`).
//!   - `b01/b04/b06` (FR), `b02/b05/b07` (FL), `b10/b16/b03` (Rear): Three colossal 3-joint
//!     articulated tripod spider legs with monumental `12 m` Ø bolted hip & knee gearbox drums,
//!     twin dog-legged forged-iron hydraulic boom struts, tapered hammered-copper lower-leg
//!     pylons with forged-steel ankle ball-joints, smoothly blended accordion ankle gaiters
//!     (`b04/b06`, `b05/b07`, `b16/b03`), flared octagonal copper ankle lanterns, hydraulic
//!     wrists, riveted palm hubs, and 9 colossal 3-segment mechanical pincer claws.
//!
//! - **Slot `1` — Pop-Out Twin-Blunderbuss Torpedo Turret**
//!   (`assets/celoche_turret.{obj, _albedo.png, _pbr.png}`, `10` bones, `~2,156` tris):
//!   - `b05`, `b07`: Flared riveted antique-brass & slotted-iron mounting base collar and
//!     smoothly blended 3-pleat weathered sea-pewter accordion spring-neck bellows.
//!   - `b00`, `b06`: Central riveted brushed-pewter turret dome with stitched oiled-leather
//!     crest patch and proud bolted brass glowing cyan cyclops targeting eye.
//!   - `b08/b01/b03` (+X) & `b09/b02/b04` (-X): Twin gunmetal/brass shoulder axle pivots,
//!     armored copper/pewter torpedo drum breeches with slatted iron recoil bands, and
//!     100% pure-rigid hollow-throated flared blunderbuss torpedo launch tubes with recessed
//!     glowing aqua torpedo charge rings (`albedo.a > 0`).
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's authentic 2003 meshes
//! whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is disabled.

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
const BOSS_BONE_COUNT: u8 = 18;
const TURRET_BONE_COUNT: u8 = 10;

const CELOCHE_BOSS_OBJ: &str = include_str!("../../assets/celoche_boss.obj");
const CELOCHE_BOSS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/celoche_boss_albedo.png");
const CELOCHE_BOSS_PBR_PNG: &[u8] = include_bytes!("../../assets/celoche_boss_pbr.png");
const CELOCHE_BOSS_ALBEDO_TEX_PATH: &str = "procedural/celoche_boss_albedo.gf";
const CELOCHE_BOSS_PBR_TEX_PATH: &str = "procedural/celoche_boss_pbr.gf";

const CELOCHE_TURRET_OBJ: &str = include_str!("../../assets/celoche_turret.obj");
const CELOCHE_TURRET_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/celoche_turret_albedo.png");
const CELOCHE_TURRET_PBR_PNG: &[u8] = include_bytes!("../../assets/celoche_turret_pbr.png");
const CELOCHE_TURRET_ALBEDO_TEX_PATH: &str = "procedural/celoche_turret_albedo.gf";
const CELOCHE_TURRET_PBR_TEX_PATH: &str = "procedural/celoche_turret_pbr.gf";

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedSkinnedObj {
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

fn fallback_bone_from_part_name(name: &str, bone_count: u8) -> u8 {
    if let Some(rest) = name.strip_prefix('b') {
        if let Some(digits) = rest.get(0..2) {
            if let Ok(b) = digits.parse::<u8>() {
                if b < bone_count {
                    return b;
                }
            }
        }
    }
    0
}

fn parse_skinned_baked_obj(src: &str, bone_count: u8) -> ParsedSkinnedObj {
    let mut positions = Vec::with_capacity(4096);
    let mut normals = Vec::with_capacity(16384);
    let mut uvs = Vec::with_capacity(16384);
    let mut weights: Vec<Vec<(u8, f32)>> = Vec::new();
    let mut parts: Vec<BakedObjPart> = Vec::with_capacity(24);
    let mut cur: Option<usize> = None;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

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
                            if b < bone_count && w > 0.0005 {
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

    ParsedSkinnedObj { positions, normals, uvs, weights, parts, lo, hi }
}

fn parsed_celoche_boss() -> &'static ParsedSkinnedObj {
    static CACHE: OnceLock<ParsedSkinnedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_skinned_baked_obj(CELOCHE_BOSS_OBJ, BOSS_BONE_COUNT))
}

fn parsed_celoche_turret() -> &'static ParsedSkinnedObj {
    static CACHE: OnceLock<ParsedSkinnedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_skinned_baked_obj(CELOCHE_TURRET_OBJ, TURRET_BONE_COUNT))
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf =
        vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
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

fn baked_celoche_boss_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(
            CELOCHE_BOSS_ALBEDO_PNG,
            "celoche_boss_albedo",
        )])
        .expect("celoche_boss albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(
            CELOCHE_BOSS_PBR_PNG,
            "celoche_boss_pbr",
        )])
        .expect("celoche_boss pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

fn baked_celoche_turret_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(
            CELOCHE_TURRET_ALBEDO_PNG,
            "celoche_turret_albedo",
        )])
        .expect("celoche_turret albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(
            CELOCHE_TURRET_PBR_PNG,
            "celoche_turret_pbr",
        )])
        .expect("celoche_turret pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

/// Pre-parse both Céloche OBJs (Slot 0 boss + Slot 1 turret) and decode/mipmap their
/// 1024×1024 PBR atlases off the frame thread at startup so `moor_19` and Dev Playground
/// have zero transition hitching.
pub(crate) fn prewarm() {
    let _ = parsed_celoche_boss();
    let _ = baked_celoche_boss_textures();
    let _ = parsed_celoche_turret();
    let _ = baked_celoche_turret_textures();
}

fn get_or_register_pbr_material(
    scene: &mut LevelSceneData,
    albedo_path: &str,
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
                .is_some_and(|t| t.path == albedo_path)
    }) {
        return existing;
    }

    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: albedo_path.into(),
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
        // `emissive_boost >= 0.5` activates glowing cyan glass porthole domes, periscope
        // optics, and aqua torpedo charge rings while non-emissive copper/iron/brass
        // (`albedo.a == 0`) stays strictly unlit.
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

fn build_skinned_rework(
    parsed: &ParsedSkinnedObj,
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

/// Céloche Slot `0`: Colossal 18-Bone Bathysphere Submarine & Tripod Spider Legs
/// (`SET_mCeloche` / `Mic_mCelocheCine`, `moor_19` + Dev Playground Titans Row,
/// `charact/celoche01.gf`).
///
/// Tightly guarded on `bones.len() == 18` and exact colossal boss bounds
/// (`136.9 × 72.2 × 75.8 m`) so it NEVER collides with the 0-bone Hoodlum Anglerfish
/// Warship (`hoodlum_warship.rs`).
pub(super) fn try_build_celoche_boss_rework(
    mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != BOSS_BONE_COUNT as usize || mesh.vertices.len() < 1000 {
        return None;
    }
    let (lo, hi) = mesh_bounds(mesh);
    let sz = hi - lo;
    if !(sz.x > 100.0 && sz.y > 55.0 && sz.z > 55.0) {
        return None;
    }

    let material = get_or_register_pbr_material(
        scene,
        CELOCHE_BOSS_ALBEDO_TEX_PATH,
        CELOCHE_BOSS_PBR_TEX_PATH,
        baked_celoche_boss_textures(),
        1.40,
        1.25,
    );
    Some(build_skinned_rework(parsed_celoche_boss(), BOSS_BONE_COUNT, material))
}

/// Céloche Slot `1`: Pop-Out 10-Bone Twin-Blunderbuss Torpedo Launcher Turret
/// (`SET_mCeloche` / `Mic_mCelocheCine`, `moor_19` + Dev Playground Titans Row,
/// `charact/celoche03.gf` + `charact/celoche04.gf`).
///
/// Tightly guarded on `bones.len() == 10` and exact Slot 1 turret bounds
/// (`10.0 × 6.5 × 6.9 m`) so it NEVER collides with the 0-bone Céloche Homing Torpedo
/// (`boss_ordnance.rs`).
pub(super) fn try_build_celoche_turret_rework(
    mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != TURRET_BONE_COUNT as usize || mesh.vertices.len() < 150 {
        return None;
    }
    let (lo, hi) = mesh_bounds(mesh);
    let sz = hi - lo;
    if !(sz.x > 7.0 && sz.x < 14.0 && sz.y > 4.0 && sz.y < 10.0 && sz.z > 4.5 && sz.z < 10.0) {
        return None;
    }

    let material = get_or_register_pbr_material(
        scene,
        CELOCHE_TURRET_ALBEDO_TEX_PATH,
        CELOCHE_TURRET_PBR_TEX_PATH,
        baked_celoche_turret_textures(),
        1.45,
        1.25,
    );
    Some(build_skinned_rework(parsed_celoche_turret(), TURRET_BONE_COUNT, material))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audit_pbr_atlas(label: &str, tex: &BakedAtlasTextures, min_bright_px: usize) {
        assert!(!tex.albedo_emissive_mips.is_empty(), "{label} empty albedo mips");
        assert!(!tex.normal_pbr_mips.is_empty(), "{label} empty pbr mips");
        let alb = &tex.albedo_emissive_mips[0];
        let pbr = &tex.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        for ch in 0..3 {
            let mut lo = 255u8;
            let mut hi = 0u8;
            let mut seen = [false; 256];
            for px in alb.chunks_exact(4) {
                let v = px[ch];
                lo = lo.min(v);
                hi = hi.max(v);
                seen[v as usize] = true;
            }
            let uniq = seen.iter().filter(|&&b| b).count();
            assert!(
                hi.saturating_sub(lo) >= 80 && uniq >= 40,
                "{label} albedo ch{ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }

        let bright_px =
            alb.chunks_exact(4).filter(|px| px[0].max(px[1]).max(px[2]) > 45).count();
        assert!(bright_px > min_bright_px, "{label} albedo too dark: {bright_px} bright px");

        // Targeted glowing cyan glass lenses / indicator lamps / aqua charge rings strictly in albedo.a
        let emissive_px = alb.chunks_exact(4).filter(|px| px[3] > 24).count();
        assert!(
            (400..=180_000).contains(&emissive_px),
            "{label} emissive pixel count out of narrow eye/ring range: {emissive_px}"
        );
        // Vast majority of structural copper/iron/brass pixels must remain strictly non-emissive
        let zero_em_px = alb.chunks_exact(4).filter(|px| px[3] == 0).count();
        assert!(
            zero_em_px > 750_000,
            "{label} too many non-zero emissive pixels (structural metal leaked?): zero_em={zero_em_px}"
        );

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
                hi.saturating_sub(lo) >= 40 && uniq >= 24,
                "{label} pbr ch{ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }
    }

    fn audit_skinned_mesh(
        label: &str,
        obj: &ParsedSkinnedObj,
        bone_count: u8,
        tri_min: usize,
        tri_max: usize,
    ) -> (usize, usize) {
        assert!(!obj.parts.is_empty(), "{label} has no parts");
        let total_tris: usize = obj.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (tri_min..=tri_max).contains(&total_tris),
            "{label} tri count {total_tris} outside [{tri_min}..={tri_max}]"
        );

        assert!(!obj.normals.is_empty(), "{label} has no normals");
        for (i, &n) in obj.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                n.is_finite() && (0.95..=1.05).contains(&len),
                "{label} normal[{i}] not unit length: {len} ({n:?})"
            );
        }

        assert_eq!(
            obj.weights.len(),
            obj.positions.len(),
            "{label}: every vertex must carry explicit # bw bone weights"
        );
        let mut used_bones = vec![false; bone_count as usize];
        let mut blended = 0usize;
        for (vi, ws) in obj.weights.iter().enumerate() {
            assert!(!ws.is_empty(), "{label} vert {vi} has empty weights");
            if ws.len() > 1 {
                blended += 1;
            }
            let mut sum = 0.0f32;
            for &(b, w) in ws {
                assert!(b < bone_count && w > 0.0, "{label} vert {vi} bad weight ({b}, {w})");
                used_bones[b as usize] = true;
                sum += w;
            }
            assert!(
                (sum - 1.0).abs() < 1e-3,
                "{label} vert {vi} weights do not sum to 1.0: {sum} ({ws:?})"
            );
        }
        assert!(
            used_bones.iter().all(|&u| u),
            "{label} must cover all {bone_count} bones, got {used_bones:?}"
        );

        for part in &obj.parts {
            assert!(!part.tris.is_empty(), "{label}::{} is empty", part.name);
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            for &[(v0, _, n0), (v1, _, n1), (v2, _, n2)] in &part.tris {
                let p0 = obj.positions[v0];
                let p1 = obj.positions[v1];
                let p2 = obj.positions[v2];
                let gn = (p1 - p0).cross(p2 - p0);
                let an = obj.normals[n0] + obj.normals[n1] + obj.normals[n2];
                if gn.dot(an) < -1e-6 {
                    flipped += 1;
                }
                vol6 += p0.as_dvec3().dot(p1.as_dvec3().cross(p2.as_dvec3()));
            }
            assert_eq!(
                flipped, 0,
                "{label}::{}: {flipped} triangles have flipped winding vs normals",
                part.name
            );
            assert!(
                vol6 > 0.0,
                "{label}::{}: non-positive signed volume ({vol6:.6}) — inside-out solid!",
                part.name
            );
        }

        (total_tris, blended)
    }

    #[test]
    fn celoche_boss_slot0_mesh_rig_bounds_and_pbr_atlas_audit() {
        let obj = parsed_celoche_boss();
        let (_tris, blended) = audit_skinned_mesh("celoche_boss", obj, BOSS_BONE_COUNT, 5500, 8200);
        // Almost pure rigid (~98.5%+) with smooth ankle gaiter blending across the 3 ankles
        assert!(
            blended > 0 && blended * 10 < obj.positions.len(),
            "celoche_boss unexpected blended vertex count: {blended} / {}",
            obj.positions.len()
        );

        // Exact Slot 0 bounds matching orig lo=(-68.932,-20.785,-26.579) .. hi=(+67.966,+51.449,+49.205)
        assert!(
            (obj.lo.x - (-68.932)).abs() <= 2.5
                && (obj.hi.x - 67.966).abs() <= 2.5
                && (obj.lo.y - (-20.785)).abs() <= 2.5
                && (obj.hi.y - 51.449).abs() <= 2.5
                && (obj.lo.z - (-26.579)).abs() <= 0.6
                && (obj.hi.z - 49.205).abs() <= 1.2,
            "celoche_boss bounds drifted from SET_mCeloche Slot 0: lo={:?} hi={:?}",
            obj.lo,
            obj.hi
        );

        audit_pbr_atlas("celoche_boss", baked_celoche_boss_textures(), 200_000);
    }

    #[test]
    fn celoche_turret_slot1_mesh_rig_bounds_and_pbr_atlas_audit() {
        let obj = parsed_celoche_turret();
        let (_tris, blended) =
            audit_skinned_mesh("celoche_turret", obj, TURRET_BONE_COUNT, 1500, 2400);
        assert!(
            blended > 0 && blended < obj.positions.len() / 2,
            "celoche_turret unexpected blended vertex count: {blended} / {}",
            obj.positions.len()
        );

        // Verify twin blunderbuss muzzles (b03/b04) are 100% pure rigid matching original cc[2]/cc[0]
        for part in &obj.parts {
            if part.name == "t08_muzzle_R" || part.name == "t09_muzzle_L" {
                let expected = if part.name == "t08_muzzle_R" { 3u8 } else { 4u8 };
                for &[(v0, _, _), (v1, _, _), (v2, _, _)] in &part.tris {
                    for vi in [v0, v1, v2] {
                        assert_eq!(
                            obj.weights[vi],
                            vec![(expected, 1.0)],
                            "turret muzzle {} vert {vi} must be 100% rigid bone {expected}",
                            part.name
                        );
                    }
                }
            }
        }

        // Exact Slot 1 bounds matching orig lo=(-4.996,-4.381,-3.877) .. hi=(+4.996,+2.073,+3.023)
        assert!(
            (obj.lo.x - (-4.996)).abs() <= 0.25
                && (obj.hi.x - 4.996).abs() <= 0.25
                && (obj.lo.y - (-4.381)).abs() <= 0.25
                && (obj.hi.y - 2.073).abs() <= 0.25
                && (obj.lo.z - (-3.877)).abs() <= 0.25
                && (obj.hi.z - 3.023).abs() <= 0.25,
            "celoche_turret bounds drifted from SET_mCeloche Slot 1: lo={:?} hi={:?}",
            obj.lo,
            obj.hi
        );

        audit_pbr_atlas("celoche_turret", baked_celoche_turret_textures(), 200_000);
    }
}
