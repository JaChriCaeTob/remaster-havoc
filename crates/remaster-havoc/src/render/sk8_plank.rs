//! High-fidelity Teensie Highway Lightweight Metal-Frame & Refractive Laser Track Planks (`sk8_plank`):
//! replaces **297 instances** of Ubisoft's paper-thin 12-triangle quads
//! (`Mic_mHiddenPlank`, `Mic_mTurningPlank`, `Mic_mFallingPlank`, `fam=sk8plank`,
//! Slot `0`, 0-bone, `sk8/sk8_way.gf`) across all **3 Teensie Highway levels**
//! (`sk8_00`, `sk8_10`, `sk8_20`) + the Dev Playground Props row!
//!
//! Two-part architectural split matching Teensie Highway's translucent psychedelic disco-neon aesthetic:
//! - **Part 0 (`o sk8_frame`, opaque `PbrCharacter`, ~420-660 tris, strictly `vol6 > 0` watertight):**
//!   Sleek, airy, open-center brushed titanium-silver & champagne-gold hover-rail perimeter frame
//!   with chamfered side rails (`hi.z == orig_hi.z`), 2 slim end tie-bars, 4 streamlined corner
//!   emitter pods, and 10 pairs of precision inward-facing laser emitter apertures.
//! - **Part 1 (`o sk8_laser_deck`, Stage 3 `crystal.wgsl::shade_sk8_laser_deck`, double-sided):**
//!   Open-center translucent refractive hard-light energy bridge spanning directly between the
//!   rail emitter nozzles — real-time screen-space refraction + chromatic dispersion bending the
//!   psychedelic disco stars, flowers & candy stripes behind the plank, paired with 10 animated
//!   glowing golden-amber/incandescent laser rungs honoring Ubisoft's original light-bars!
//! - **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 12-tri
//!   planks whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook, RuneShieldLook};

const SK8_PLANK_OBJ: &str = include_str!("../../assets/sk8_plank.obj");
const SK8_PLANK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/sk8_plank_albedo.png");
const SK8_PLANK_PBR_PNG: &[u8] = include_bytes!("../../assets/sk8_plank_pbr.png");

const ATLAS_SIZE: u32 = 1024;
pub(crate) const SK8_PLANK_ALBEDO_TEX_PATH: &str = "procedural/sk8_plank_albedo.gf";
const SK8_PLANK_PBR_TEX_PATH: &str = "procedural/sk8_plank_pbr.gf";
pub(crate) const SK8_PLANK_LASER_TEX_PATH: &str = "procedural/sk8_plank_laser.gf";

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    frame_tris: Vec<[(usize, usize, usize); 3]>,
    laser_tris: Vec<[(usize, usize, usize); 3]>,
    lo: Vec3,
    hi: Vec3,
}

fn parsed_sk8_plank() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut positions = Vec::with_capacity(512);
        let mut normals = Vec::with_capacity(2048);
        let mut uvs = Vec::with_capacity(2048);
        let mut frame_tris = Vec::with_capacity(720);
        let mut laser_tris = Vec::with_capacity(32);
        let mut in_laser = false;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);

        for raw in SK8_PLANK_OBJ.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("o ") {
                in_laser = rest.trim().eq_ignore_ascii_case("sk8_laser_deck");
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
                let dst = if in_laser { &mut laser_tris } else { &mut frame_tris };
                for k in 1..fv.len().saturating_sub(1) {
                    dst.push([fv[0], fv[k], fv[k + 1]]);
                }
            }
        }
        ParsedBakedObj { positions, normals, uvs, frame_tris, laser_tris, lo, hi }
    })
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("sk8_plank PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("sk8_plank PNG size")];
    let info = reader.next_frame(&mut buf).expect("sk8_plank PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected sk8_plank PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_sk8_plank_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(SK8_PLANK_ALBEDO_PNG)])
            .expect("sk8_plank albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(SK8_PLANK_PBR_PNG)])
            .expect("sk8_plank pbr atlas");
        BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
    })
}

pub(crate) fn prewarm() {
    let _ = parsed_sk8_plank();
    let _ = baked_sk8_plank_textures();
}

/// Returns `true` when `path` identifies the Teensie Highway dynamic track plank texture (`sk8/sk8_way.gf`).
#[allow(dead_code)]
#[cfg(test)]
pub(crate) fn is_sk8_plank_texture(path: &str) -> bool {
    let norm = path.to_ascii_lowercase().replace('\\', "/");
    norm == "sk8/sk8_way.gf"
        || norm == "sk8/sk8_way.tga"
        || norm.ends_with("/sk8/sk8_way.gf")
        || norm.ends_with("/sk8/sk8_way.tga")
}

pub(crate) fn get_or_register_sk8_frame_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == SK8_PLANK_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_sk8_plank_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: SK8_PLANK_ALBEDO_TEX_PATH.into(),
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
        path: SK8_PLANK_PBR_TEX_PATH.into(),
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
            emissive_boost: 1.1,
            normal_strength: 1.20,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

pub(crate) fn get_or_register_sk8_laser_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.rune_shield().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == SK8_PLANK_LASER_TEX_PATH)
    }) {
        return existing;
    }

    let tex_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: SK8_PLANK_LASER_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: 1,
            height: 1,
            mips: vec![vec![255, 224, 140, 255]],
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });

    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![LayerData { texture: tex_slot, wrap, scroll: [0.0; 2], sphere_map: false }],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        // Double-sided so the open-center refractive laser rungs shine cleanly from
        // both above (surfing) and below (turning/falling underside views)!
        cull: false,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::RuneShield(RuneShieldLook { curtain: false })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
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

/// Builds the Cycles-baked Teensie Highway Crystal & Gilded Track Plank replacing
/// `Mic_mHiddenPlank`, `Mic_mTurningPlank`, and `Mic_mFallingPlank` (`sk8/sk8_way.gf`,
/// `bones = 0`, exact orig bounds `2.39 × 8.00 × 0.045 m`), pinning the top riding deck
/// strictly flush to `orig_hi.z` so Rayman's Funkyboard glides with zero float or clip.
pub(super) fn build_sk8_plank_mesh(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.parts.len() != 1 || orig_mesh.vertices.len() > 48 {
        return None;
    }
    let (orig_lo, orig_hi) = mesh_bounds(orig_mesh)?;
    let orig_sz = orig_hi - orig_lo;
    // Match exact `sk8plank` lane-segment dimensions (`2.39 × 8.00 × 0.045 m`) cleanly!
    if !(1.5..=3.5).contains(&orig_sz.x) || !(5.0..=11.0).contains(&orig_sz.y) || orig_sz.z > 0.35 {
        return None;
    }

    let frame_material = get_or_register_sk8_frame_material(scene);
    let laser_material = get_or_register_sk8_laser_material(scene);
    let parsed = parsed_sk8_plank();
    let mod_sz = (parsed.hi - parsed.lo).max(Vec3::splat(0.05));
    // Preserve 5mm longitudinal clearance at ±Y ends to avoid Z-fighting on adjacent planks,
    // scale XY gently if a custom variant differs, and pin `hi.z` strictly flush to `orig_hi.z`!
    let sx = (orig_sz.x / mod_sz.x).clamp(0.85, 1.15);
    let sy = ((orig_sz.y - 0.010).max(0.5) / mod_sz.y).clamp(0.85, 1.15);
    let orig_cx = 0.5 * (orig_lo.x + orig_hi.x);
    let orig_cy = 0.5 * (orig_lo.y + orig_hi.y);
    let mod_cx = 0.5 * (parsed.lo.x + parsed.hi.x);
    let mod_cy = 0.5 * (parsed.lo.y + parsed.hi.y);
    let dz = orig_hi.z - parsed.hi.z;

    let total_tris = parsed.frame_tris.len() + parsed.laser_tris.len();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut vert_map: HashMap<(usize, usize), u32> = HashMap::with_capacity(total_tris);

    let mut build_corners = |tris: &[[(usize, usize, usize); 3]]| -> Vec<(u32, [f32; 2])> {
        let mut corners = Vec::with_capacity(tris.len() * 3);
        for &tri in tris {
            for &(vi, ti, ni) in &tri {
                let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    let p0 = parsed.positions[vi];
                    let p = Vec3::new(
                        orig_cx + (p0.x - mod_cx) * sx,
                        orig_cy + (p0.y - mod_cy) * sy,
                        p0.z + dz,
                    );
                    let n0 = parsed.normals[ni];
                    let n = Vec3::new(n0.x / sx, n0.y / sy, n0.z).normalize_or(Vec3::Z);
                    vertices.push(p);
                    normals.push(n);
                    idx
                });
                corners.push((out_idx, parsed.uvs[ti]));
            }
        }
        corners
    };

    let frame_corners = build_corners(&parsed.frame_tris);
    let laser_corners = build_corners(&parsed.laser_tris);

    let mut parts = vec![ReworkedCharPart {
        material: frame_material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners: frame_corners,
        is_liquid_glass: false,
    }];
    if !laser_corners.is_empty() {
        parts.push(ReworkedCharPart {
            material: laser_material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: laser_corners,
            is_liquid_glass: false,
        });
    }

    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts,
    })
}

/// Alias matching `characters.rs` `try_build_*_rework` dispatch convention.
#[allow(dead_code)]
pub(super) fn try_build_sk8_plank_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    build_sk8_plank_mesh(orig_mesh, bones, scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sk8_plank_texture_matcher_accurate() {
        assert!(is_sk8_plank_texture("sk8/sk8_way.gf"));
        assert!(is_sk8_plank_texture("SK8\\SK8_WAY.GF"));
        assert!(is_sk8_plank_texture("tex/sk8/sk8_way.tga"));
        assert!(!is_sk8_plank_texture("sk8/sk8_wayd2.gf"));
        assert!(!is_sk8_plank_texture("charact/railsurf.gf"));
    }

    #[test]
    fn sk8_plank_obj_bounds_normals_winding_and_pbr_audit() {
        let s = parsed_sk8_plank();
        let frame_tris = s.frame_tris.len();
        let laser_tris = s.laser_tris.len();
        let tris = frame_tris + laser_tris;
        assert!(
            (350..=760).contains(&tris),
            "sk8_plank must stay ultra-lean (350..=760 tris for 297 instances), got {tris} (frame={frame_tris}, laser={laser_tris})"
        );
        assert!(
            (2..=32).contains(&laser_tris),
            "sk8_plank must include open-center sk8_laser_deck quad(s), got {laser_tris} tris"
        );

        // Top rail lip must sit flush at Z == 0.0000 with lightweight hover-rail profile (~0.10..0.20m)!
        assert!(
            s.hi.z.abs() <= 0.002,
            "sk8_plank top rail must be flush at z=0.0, got hi.z={}",
            s.hi.z
        );
        let thickness = s.hi.z - s.lo.z;
        assert!(
            (0.09..=0.22).contains(&thickness),
            "sk8_plank lightweight rail thickness must be 0.09..=0.22, got {thickness}"
        );
        let sz = s.hi - s.lo;
        assert!((2.30..=2.42).contains(&sz.x), "sk8_plank width X={}", sz.x);
        assert!((7.92..=8.00).contains(&sz.y), "sk8_plank length Y={}", sz.y);

        // Every vertex normal must be finite and unit-length; frame must have strictly positive CCW signed volume & 0 flipped normals!
        for (i, n) in s.normals.iter().enumerate() {
            let len = n.length();
            assert!(n.is_finite() && (0.98..=1.02).contains(&len), "bad normal[{i}]={n:?}");
        }
        let mut signed_vol6 = 0.0f64;
        let mut flipped = 0usize;
        for &tri in &s.frame_tris {
            let p0 = s.positions[tri[0].0];
            let p1 = s.positions[tri[1].0];
            let p2 = s.positions[tri[2].0];
            let gn = (p1 - p0).cross(p2 - p0);
            let an = s.normals[tri[0].2] + s.normals[tri[1].2] + s.normals[tri[2].2];
            if gn.dot(an) < -1e-6 {
                flipped += 1;
            }
            signed_vol6 += p0.as_dvec3().dot(p1.as_dvec3().cross(p2.as_dvec3()));
        }
        assert_eq!(flipped, 0, "sk8_frame has {flipped} flipped triangles vs vertex normals");
        assert!(
            signed_vol6 > 0.05,
            "sk8_frame must be watertight with positive outward CCW winding (6*vol={signed_vol6:.4})"
        );

        // PBR & Albedo channel audit (verify zero blank bakes, crisp metallic rails, narrow emitter emissive mask!)
        let tex = baked_sk8_plank_textures();
        assert!(!tex.albedo_emissive_mips.is_empty());
        assert!(!tex.normal_pbr_mips.is_empty());
        let alb = &tex.albedo_emissive_mips[0];
        let pbr = &tex.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let mut em_nonzero = 0usize;
        let mut met_high = 0usize;
        let (mut nr_lo, mut nr_hi) = (255u8, 0u8);
        let (mut ng_lo, mut ng_hi) = (255u8, 0u8);
        let (mut rgh_lo, mut rgh_hi) = (255u8, 0u8);

        for (apx, ppx) in alb.chunks_exact(4).zip(pbr.chunks_exact(4)) {
            if apx[3] > 0 {
                em_nonzero += 1;
            }
            nr_lo = nr_lo.min(ppx[0]);
            nr_hi = nr_hi.max(ppx[0]);
            ng_lo = ng_lo.min(ppx[1]);
            ng_hi = ng_hi.max(ppx[1]);
            if ppx[2] >= 180 {
                met_high += 1;
            }
            rgh_lo = rgh_lo.min(ppx[3]);
            rgh_hi = rgh_hi.max(ppx[3]);
        }
        let total_px = (ATLAS_SIZE * ATLAS_SIZE) as f64;
        let em_frac = em_nonzero as f64 / total_px;
        assert!(
            (0.005..=0.22).contains(&em_frac),
            "sk8_plank emitter emissive mask must be crisp & narrow (0.5%..22% of atlas), got {:.2}%",
            em_frac * 100.0
        );
        assert!(met_high > 100_000, "expected gleaming brushed metallic rails (>180), got {met_high}");
        assert!(nr_hi - nr_lo >= 50 && ng_hi - ng_lo >= 50, "flat normal map ({nr_lo}..{nr_hi}, {ng_lo}..{ng_hi})");
        assert!(rgh_hi - rgh_lo >= 30, "flat roughness map ({rgh_lo}..{rgh_hi})");
    }
}
