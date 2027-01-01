//! High-fidelity Wave 3 Titan Rework: **Hoodlum Armored Anglerfish Warship**
//! (`NIK_mSubcagSea10` in `Sea_10` [8×] / `SET_mSubCagCeloche` in `moor_19` [1×]
//! + Dev Playground Titans Row) — `assets/hoodlum_warship.{obj,albedo.png,pbr.png}`:
//!
//! Sculpted in Blender 5.3 and Cycles OptiX 2048→1024 baked (`DirectX NEG_Y`
//! tangent-space normals, 32-spp dual raytraced local + global AO, physically-based
//! metallic & roughness maps, and targeted glowing cyan viewport emissive mask):
//! - **Exact 40.2 × 61.8 × 33.7 m Titan Silhouette:** matches `NIK_mSubcagSea10`
//!   Slot 0 (`0` bones, rigid, X-symmetric; jaws `-Y`, stern propeller `+Y`,
//!   dorsal crest `+Z`, lateral ram-spikes `±X`).
//! - **Armored Gunmetal Piranha Skull & Jagged Steel Jaws:** brushed pewter-steel
//!   V-prow skull with prominent sweeping dorsal mohawk keel crest, massive bulldog
//!   underbite lower jaw, recessed pitch-dark submarine maw vault, 12 chunky
//!   interlocking forged-steel sawtooth fangs, and smooth sculpted stitched-leather
//!   cheek & jaw armor patches laced with iron staples (`celoche04.gf`).
//! - **Twin Glowing Cyan-Teal Brass-Bezel Submarine Porthole Eyes:** full circular
//!   antique-brass bolted viewport frames with angry steel brow-visor hoods and
//!   domed optical cyan submarine glass lenses (`albedo.a > 0` crisp emissive mask
//!   strictly on the porthole glass lenses & small bridge/stern running lamps).
//! - **Three Stepped Oxidized-Copper Lobster-Tail Carapaces:** telescoping hammered
//!   copper-rust armor shells (`celoche01.gf`) with iron spine straps, forged-iron
//!   plate-stitching staples, domed brass rivets, cooling louvers, and dark ribbed
//!   gunmetal expansion bellows sealing every overlap.
//! - **Twin Lateral Pectoral Ram-Spikes & Upper Shoulder Conning Horns:** bolted
//!   iron socket collars, ribbed hydraulic sleeves, and ground forged-steel spears
//!   reaching exact `x = ±20.082 m`.
//! - **Swept-Back Armored Kort-Nozzle Shroud & 3-Blade Bronze Screw Propeller:**
//!   tapered iron drive boom, bolted reduction gearbox with stern indicator lights,
//!   4 airfoil stabilizer struts, swept armored duct shroud, and twisted cast-bronze
//!   submarine screw propeller.
//! - **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003
//!   mesh whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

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

const WARSHIP_OBJ: &str = include_str!("../../assets/hoodlum_warship.obj");
const WARSHIP_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodlum_warship_albedo.png");
const WARSHIP_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodlum_warship_pbr.png");
const WARSHIP_ALBEDO_TEX_PATH: &str = "procedural/hoodlum_warship_albedo.gf";
const WARSHIP_PBR_TEX_PATH: &str = "procedural/hoodlum_warship_pbr.gf";

struct BakedObjPart {
    #[cfg_attr(not(test), allow(dead_code))]
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<BakedObjPart>,
    #[cfg_attr(not(test), allow(dead_code))]
    lo: Vec3,
    #[cfg_attr(not(test), allow(dead_code))]
    hi: Vec3,
}

fn parse_baked_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2400);
    let mut normals = Vec::with_capacity(4800);
    let mut uvs = Vec::with_capacity(12800);
    let mut parts: Vec<BakedObjPart> = Vec::with_capacity(24);
    let mut cur: Option<usize> = None;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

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

    ParsedBakedObj { positions, normals, uvs, parts, lo, hi }
}

fn parsed_hoodlum_warship() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(WARSHIP_OBJ))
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

fn baked_hoodlum_warship_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(
            WARSHIP_ALBEDO_PNG,
            "hoodlum_warship_albedo",
        )])
        .expect("hoodlum_warship albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(
            WARSHIP_PBR_PNG,
            "hoodlum_warship_pbr",
        )])
        .expect("hoodlum_warship pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

/// Pre-parse the Hoodlum Warship OBJ and decode/mipmap its 1024×1024 PBR atlases
/// off the frame thread at startup so `Sea_10`, `moor_19`, and Dev Playground have zero stutter.
pub(crate) fn prewarm() {
    let _ = parsed_hoodlum_warship();
    let _ = baked_hoodlum_warship_textures();
}

fn get_or_register_warship_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == WARSHIP_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_hoodlum_warship_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: WARSHIP_ALBEDO_TEX_PATH.into(),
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
        path: WARSHIP_PBR_TEX_PATH.into(),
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
        // `emissive_boost: 1.35` illuminates the glowing cyan submarine porthole eye lenses
        // and small bridge/stern indicator lamps while keeping non-emissive hull armor (`albedo.a == 0`) strictly unlit.
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 1.35,
            normal_strength: 1.25,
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

fn build_rigid_warship_mesh(parsed: &ParsedBakedObj, material: usize) -> ReworkedCharacterMesh {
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

/// Hoodlum Armored Anglerfish Warship (`NIK_mSubcagSea10` in `Sea_10` /
/// `SET_mSubCagCeloche` in `moor_19`, Slot `0`, `0` bones, `charact/celoche01.gf`).
///
/// Tightly guarded on `bones.is_empty()`, `orig_mesh.parts.len() == 4`, and exact
/// colossal Titan dimensions (`sz.x > 30.0 && sz.y > 50.0 && sz.z > 25.0`) so it
/// NEVER collides with Céloche boss (`bones = 18`) or boss projectiles.
pub(super) fn try_replace_hoodlum_warship(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.parts.len() != 4 || orig_mesh.vertices.len() < 200 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    if !(sz.x > 30.0 && sz.y > 50.0 && sz.z > 25.0) {
        return None;
    }

    let material = get_or_register_warship_material(scene);
    Some(build_rigid_warship_mesh(parsed_hoodlum_warship(), material))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hoodlum_warship_mesh_watertight_bounds_and_pbr_atlas_valid() {
        let ship = parsed_hoodlum_warship();
        let total_tris: usize = ship.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (3200..=4600).contains(&total_tris),
            "hoodlum_warship tri budget out of range [3200..=4600]: {total_tris}"
        );
        assert!(!ship.parts.is_empty(), "hoodlum_warship has no sub-parts");

        // Exact original NIK_mSubcagSea10 Slot 0 bounds:
        // lo = (-20.082, -24.284, -16.835), hi = (+20.082, +37.554, +16.835)
        assert!(
            (ship.lo.x - (-20.082)).abs() <= 0.25
                && (ship.hi.x - 20.082).abs() <= 0.25
                && (ship.lo.y - (-24.284)).abs() <= 0.35
                && (ship.hi.y - 37.554).abs() <= 0.35
                && (ship.lo.z - (-16.835)).abs() <= 0.35
                && (ship.hi.z - 16.835).abs() <= 0.35,
            "hoodlum_warship bounds drifted from original NIK_mSubcagSea10: lo={:?} hi={:?}",
            ship.lo,
            ship.hi
        );
        // X-symmetry check
        assert!(
            (ship.lo.x + ship.hi.x).abs() <= 0.05,
            "hoodlum_warship not X-symmetric: lo.x={} hi.x={}",
            ship.lo.x,
            ship.hi.x
        );

        // Unit normal check
        assert!(!ship.normals.is_empty(), "hoodlum_warship has no normals");
        for (i, &n) in ship.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                (0.95..=1.05).contains(&len),
                "hoodlum_warship normal[{i}] not unit length: {len}"
            );
        }

        // Strict per-part watertight positive signed volume (`vol6 > 0`) & zero flipped normals!
        for part in &ship.parts {
            assert!(!part.tris.is_empty(), "hoodlum_warship::{} is empty", part.name);
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            for &[(v0, _, n0), (v1, _, n1), (v2, _, n2)] in &part.tris {
                let p0 = ship.positions[v0];
                let p1 = ship.positions[v1];
                let p2 = ship.positions[v2];
                let gn = (p1 - p0).cross(p2 - p0);
                let an = ship.normals[n0] + ship.normals[n1] + ship.normals[n2];
                if gn.dot(an) < -1e-6 {
                    flipped += 1;
                }
                let a = p0.as_dvec3();
                let b = p1.as_dvec3();
                let c = p2.as_dvec3();
                vol6 += a.dot(b.cross(c));
            }
            assert_eq!(
                flipped, 0,
                "hoodlum_warship::{}: {flipped} triangles have flipped winding vs vertex normals!",
                part.name
            );
            assert!(
                vol6 > 0.0,
                "hoodlum_warship::{}: negative signed volume ({vol6:.6}) — inside-out solid will backface-cull in Vulkan!",
                part.name
            );
        }

        // Validate all 4 PBR atlas channels (Nx, Ny, Metallic, Roughness) & Albedo+Emissive channels!
        let tex = baked_hoodlum_warship_textures();
        assert!(!tex.albedo_emissive_mips.is_empty(), "hoodlum_warship empty albedo mips");
        assert!(!tex.normal_pbr_mips.is_empty(), "hoodlum_warship empty pbr mips");
        let alb = &tex.albedo_emissive_mips[0];
        let pbr = &tex.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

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
                "hoodlum_warship pbr channel {ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }

        let bright_px = alb
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 45)
            .count();
        assert!(bright_px > 200_000, "hoodlum_warship albedo too dark: {bright_px} bright px");

        // Targeted glowing cyan porthole eyes & running indicator lamps strictly in albedo.a
        let emissive_px = alb.chunks_exact(4).filter(|px| px[3] > 24).count();
        assert!(
            (400..=160_000).contains(&emissive_px),
            "hoodlum_warship emissive mask pixel count out of expected narrow eye/lamp range: {emissive_px}"
        );
    }
}
