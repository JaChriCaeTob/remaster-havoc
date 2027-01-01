//! High-fidelity Wave 3 Track `W3-B`: **Hoodlum Plum-Juice Dispenser Machine**
//! (`NIK_mPlum` / `NIK_mPlumMagnet` / `NIK_mPlumTarget`, Slot `2`, `charact/plum_machine.gf`,
//! 8-bone 100% pure rigid mechanical Jack-in-the-Box across `wood_10`, `moor_00`, `moor_60`
//! [9 campaign instances] + Dev Playground bay):
//!
//! Sculpted in Blender 5.3 and Cycles OptiX 2048→1024 baked (`DirectX NEG_Y` tangent-space
//! normals, 32-spp dual raytraced local + global AO, physically-based metallic & roughness
//! maps, strictly non-emissive `albedo.a == 0`):
//! - `b00_crate_base` (`bone 0`): Tapered weathered oak Hoodlum shipping crate with recessed
//!   inner well, heavy forged-iron riveted top rim collar, vertical iron corner L-brackets,
//!   iconic stenciled Hoodlum Black Lum grin emblem, twin rear forged barrel hinge knuckles,
//!   and internal cast-iron floor anchor pedestal.
//! - `b01_upper_jaw_hood` (`bone 1`): Chomping Hoodlum mechanical monster-head upper hood
//!   with arched timber roof slats, riveted rusted copper-iron cheek armor, heavy 3D sculpted
//!   riveted steel oval porthole brow, pitch-black recessed visor & vaulted inner mouth cavity,
//!   6 jagged asymmetric forged-steel upper fangs, and twin expressive asymmetric bolted
//!   antique-brass googly eyes with glossy white ceramic eyeballs & jet-black pupils.
//! - `b02_pistons_upper` (`bone 2`): Twin gleaming brushed-chrome telescoping upper hydraulic
//!   piston rods, forged-iron upper clevis knuckle heads with pyramidal steel finial caps,
//!   and inward machined steel/brass upper-hood hinge axles.
//! - `b03_lower_jaw` (`bone 3`): Heavy cast-iron U-shaped lower serrated chomping jaw, cupped
//!   plum-chute scoop tray, lower neck pivot cradle, lateral axle bearings, and 7 sharp
//!   forged-steel serrated lower fangs.
//! - `b04_pistons_lower` (`bone 4`): Horizontal steel pivot crossbar axle, twin forged-iron
//!   lower knuckle housings, and twin antique-brass-collared lower hydraulic cylinder sleeves.
//! - `b05_hinged_lid` (`bone 5`): Beveled weathered wooden crate lid framed by a heavy riveted
//!   forged-iron perimeter rim, twin exterior forged strap hinges with brass carriage bolts,
//!   and front latch hasp aligned precisely to `b05`'s hinge axis.
//! - `b06_stalk_lower` (`bone 6`): Lower articulated forged-steel jack-in-the-box scissor/coil
//!   spring stalk with bolted cheek struts & bronze-bushed elbow knuckle.
//! - `b07_stalk_upper` (`bone 7`): Upper articulated forged-steel jack-in-the-box scissor/coil
//!   spring stalk with counterweight elbow housing & upper jaw-cradle pivot barrel.
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's authentic 2003 520-tri
//! mesh whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is disabled.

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
const BONE_COUNT: u8 = 8;

const PLUM_MACHINE_OBJ: &str = include_str!("../../assets/plum_machine.obj");
const PLUM_MACHINE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/plum_machine_albedo.png");
const PLUM_MACHINE_PBR_PNG: &[u8] = include_bytes!("../../assets/plum_machine_pbr.png");

const PLUM_MACHINE_ALBEDO_TEX_PATH: &str = "procedural/plum_machine_albedo.gf";
const PLUM_MACHINE_PBR_TEX_PATH: &str = "procedural/plum_machine_pbr.gf";

struct BakedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedBakedObj {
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

fn parse_plum_machine_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(8192);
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
        if let Some(rest) = line.strip_prefix("# bw ") {
            let mut it = rest.split_whitespace();
            if let Some(vi) = it.next().and_then(|s| s.parse::<usize>().ok()) {
                let mut ws: Vec<(u8, f32)> = Vec::new();
                for pair in it {
                    if let Some((bs, ws_str)) = pair.split_once(':') {
                        if let (Ok(b), Ok(w)) = (bs.parse::<u8>(), ws_str.parse::<f32>()) {
                            if b < BONE_COUNT && w > 0.001 {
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

    ParsedBakedObj { positions, normals, uvs, weights, parts, lo, hi }
}

fn parsed_plum_machine() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_plum_machine_obj(PLUM_MACHINE_OBJ))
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

fn baked_plum_machine_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(
            PLUM_MACHINE_ALBEDO_PNG,
            "plum_machine_albedo",
        )])
        .expect("plum_machine albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(
            PLUM_MACHINE_PBR_PNG,
            "plum_machine_pbr",
        )])
        .expect("plum_machine pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

/// Pre-parse the Plum Machine OBJ and decode/mipmap its 1024×1024 PBR atlases off the
/// frame thread at startup so level transitions have zero hitching.
pub(crate) fn prewarm() {
    let _ = parsed_plum_machine();
    let _ = baked_plum_machine_textures();
}

fn get_or_register_plum_machine_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == PLUM_MACHINE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_plum_machine_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: PLUM_MACHINE_ALBEDO_TEX_PATH.into(),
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
        path: PLUM_MACHINE_PBR_TEX_PATH.into(),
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
            emissive_boost: 0.65,
            normal_strength: 1.22,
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

fn build_skinned_plum_machine(
    parsed: &ParsedBakedObj,
    material: usize,
) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris + 16);
    let mut normals = Vec::with_capacity(total_tris + 16);
    let mut weights = Vec::with_capacity(total_tris + 16);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(usize, usize, usize), u32> = HashMap::with_capacity(total_tris);

    for (pi, part) in parsed.parts.iter().enumerate() {
        let fb_bone = fallback_bone_from_part_name(&part.name).min(BONE_COUNT - 1);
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

/// Hoodlum Plum-Juice Dispenser Machine (`NIK_mPlum` / `NIK_mPlumMagnet` / `NIK_mPlumTarget`,
/// Slot `2`, `8` rigid bones, `charact/plum_machine.gf` in `wood_10`, `moor_00`, `moor_60`).
pub(super) fn try_replace_plum_machine(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != BONE_COUNT as usize || orig_mesh.vertices.len() < 180 {
        return None;
    }
    let (lo, hi) = mesh_bounds(orig_mesh);
    let sz = hi - lo;
    if !(sz.x > 1.8 && sz.y > 2.4 && sz.z > 3.2) {
        return None;
    }

    let material = get_or_register_plum_machine_material(scene);
    Some(build_skinned_plum_machine(parsed_plum_machine(), material))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plum_machine_mesh_rig_winding_bounds_and_pbr_atlas_audit() {
        let obj = parsed_plum_machine();
        assert_eq!(obj.parts.len(), BONE_COUNT as usize, "expected 8 rigid mechanical parts");

        let total_tris: usize = obj.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (2000..=3000).contains(&total_tris),
            "plum_machine tri budget out of range (2000..=3000): {total_tris}"
        );

        // Exact overall bounds matching orig lo=(-1.289,-1.272,-0.799) .. hi=(+1.252,+2.173,+3.608)
        assert!(
            obj.lo.x >= -1.30 && obj.lo.x <= -1.20
                && obj.hi.x >= 1.20 && obj.hi.x <= 1.27
                && obj.lo.y >= -1.28 && obj.lo.y <= -1.20
                && obj.hi.y >= 2.05 && obj.hi.y <= 2.19
                && obj.lo.z >= -0.81 && obj.lo.z <= -0.78
                && obj.hi.z >= 3.55 && obj.hi.z <= 3.62,
            "plum_machine bounds drifted: lo={:?} hi={:?}",
            obj.lo,
            obj.hi
        );

        // Every vertex normal must be finite and unit length
        assert!(!obj.normals.is_empty(), "plum_machine has no normals");
        for (i, &n) in obj.normals.iter().enumerate() {
            let len = n.length();
            assert!(
                n.is_finite() && (0.95..=1.05).contains(&len),
                "plum_machine normal[{i}] not unit length: {len} ({n:?})"
            );
        }

        // Strict per-part watertightness (vol6 > 0), zero flipped normals, and 100% rigid 8-bone coverage
        assert_eq!(
            obj.weights.len(),
            obj.positions.len(),
            "every plum_machine vertex must carry explicit # bw bone weights"
        );
        let mut used_bones = [false; BONE_COUNT as usize];
        for (vi, ws) in obj.weights.iter().enumerate() {
            assert_eq!(
                ws.len(),
                1,
                "plum_machine vert {vi} must be 100% pure rigid (1 bone weight), got {ws:?}"
            );
            let (b, w) = ws[0];
            assert!(
                b < BONE_COUNT && (w - 1.0).abs() < 1e-4,
                "invalid rigid bone weight ({b}, {w}) on vert {vi}"
            );
            used_bones[b as usize] = true;
        }
        assert!(
            used_bones.iter().all(|&u| u),
            "plum_machine must weight all 8 bones 0..8, got {used_bones:?}"
        );

        for part in &obj.parts {
            assert!(!part.tris.is_empty(), "empty part {}", part.name);
            let expected_bone = fallback_bone_from_part_name(&part.name);
            let mut flipped = 0usize;
            let mut vol6 = 0.0f64;
            for &[(v0, _, n0), (v1, _, n1), (v2, _, n2)] in &part.tris {
                for vi in [v0, v1, v2] {
                    assert_eq!(
                        obj.weights[vi][0].0, expected_bone,
                        "part {} vertex {vi} weighted to bone {} instead of {expected_bone}",
                        part.name, obj.weights[vi][0].0
                    );
                }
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
                "plum_machine::{}: {flipped} triangles have flipped winding vs vertex normals",
                part.name
            );
            assert!(
                vol6 > 0.0,
                "plum_machine::{}: non-positive signed volume ({vol6:.6}) — inside-out solid will backface-cull in Vulkan",
                part.name
            );
        }

        // Full 4-channel Albedo & PBR atlas audit (guard against blank/OOM bakes and stray emissive alpha!)
        let tex = baked_plum_machine_textures();
        assert!(!tex.albedo_emissive_mips.is_empty(), "empty albedo mips");
        assert!(!tex.normal_pbr_mips.is_empty(), "empty pbr mips");
        let alb = &tex.albedo_emissive_mips[0];
        let pbr = &tex.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        // Strictly non-emissive: albedo.a == 0 on 100% of pixels
        let max_em_alpha = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
        assert_eq!(
            max_em_alpha, 0,
            "plum_machine must be strictly non-emissive (albedo.a == 0), got max alpha {max_em_alpha}"
        );

        // Verify rich non-black albedo across RGB channels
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
                "plum_machine albedo channel {ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }
        let bright_px = alb
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 45)
            .count();
        assert!(bright_px > 250_000, "plum_machine albedo too dark: {bright_px} bright px");

        // Verify ALL 4 PBR channels (Nx, Ny, Metallic, Roughness) have rich baked contrast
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
                "plum_machine pbr channel {ch} too flat: range={lo}..{hi}, uniq={uniq}"
            );
        }
    }
}
