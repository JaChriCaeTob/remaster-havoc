//! Shared runtime Hero PBR Material Pipeline (`Rayman`, `Globox`, `Teensies`):
//!
//! Keeps the user's installed original `.gf` albedo (`tex0` + ALL `skin_textures`,
//! including all 5 of Rayman's Laser-Washing Powder powerup suit color swaps!) intact
//! while pairing it at load time with a bespoke 1024×1024 MaterialCraft PBR + OpenGL
//! tangent-space normal detail map (`tex1`) RNM-blended with zone-masked multi-scale
//! Scharr/Sobel relief normals extracted directly from the user's own `tex0` luminance!
//!
//! - Zero proprietary game art is ever bundled in the repository: `assets/hero_*_pbr.png`
//!   contains strictly procedural surface micro-detail (normals, metallic, roughness).
//! - Preserves `MaterialData::source` and `MaterialData::skin_textures` so runtime
//!   `ChangeSkin` powerup swaps, texture offsets, and quicksave restores continue to work
//!   seamlessly on both Classic and Modern materials.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use r3_data::gf::Image;

use super::level::{LayerData, LevelSceneData, MaterialData, TextureSlot};
use super::texture::TextureData;
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

pub const HERO_PBR_SIZE: u32 = 1024;

/// Specification for upgrading a hero character's installed `.gf` material into a
/// modern MaterialCraft PBR + RNM Sobel-blended normal + Beer-Lambert SSS material.
#[derive(Clone, Copy)]
pub struct HeroPbrSpec {
    /// Lowercase archive path of the installed hero texture (e.g. `"charact/rayman.gf"`).
    #[allow(dead_code)]
    pub target_tex: &'static str,
    /// Virtual texture slot path for the blended 1024×1024 PBR map.
    pub pbr_tex_path: &'static str,
    /// Embedded 1024×1024 RGBA PNG (`RG` = OpenGL normal XY, `B` = metallic, `A` = roughness).
    pub pbr_png: &'static [u8],
    /// Tangent-space normal perturbation strength passed to `shade_pbr_character`.
    pub normal_strength: f32,
    /// Physical Beer-Lambert Subsurface Scattering strength (`0.0..1.5`).
    pub sss: f32,
    /// Optional custom SSS tint (`[0.0; 3]` = physical auto-albedo Beer-Lambert transmission).
    pub sss_tint: [f32; 3],
    /// Per-UV weight (`0.0` on smooth glassy eyeballs/pupils, `0.4..1.8` on bumps/scales/
    /// cloth folds/embroidery) scaling the multi-scale Scharr/Sobel normal extracted from
    /// the user's installed `tex0` luminance before RNM blending onto `pbr_png`.
    pub sobel_weight: fn(f32, f32) -> f32,
    /// Optional sub-rectangle `[u0, v0, u1, v1]` inside `tex0` where `pbr_png` maps
    /// (used for `charact/raybody_superheli.gf` where Rayman's base atlas sits inside the
    /// top-left quadrant and helmet/visor/strap strips occupy the right/bottom margins).
    pub subrect: Option<[f32; 4]>,
    /// Optional rest-pose 3D per-vertex detail scale (`0.0..=1.0`, `None` = `1.0` everywhere).
    /// Used to mask out scaly normal relief cleanly on parts that share a UV island with the
    /// torso (e.g. Globox's hands reuse the left belly oval UV, so we fade scales to `0.0` at his wrists!).
    pub vertex_detail_scale: Option<fn(glam::Vec3) -> f32>,
    /// Optional uniform base `(metallic, roughness)` used for secondary hero accessories
    /// (such as Rayman's Heavy Metal Fist / LockJaw / Vortex powerup hands) where surface
    /// micro-relief is generated directly from the installed texture's Sobel luminance.
    pub flat_pbr: Option<(f32, f32)>,
}

/// Decodes a 1024×1024 RGBA PNG into raw `[u8]` bytes.
pub fn decode_rgba_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("valid embedded hero PBR PNG");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode hero PBR PNG");
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for c in buf.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        other => panic!("unexpected hero PBR PNG color type: {other:?}"),
    };
    (info.width, info.height, rgba)
}

/// Reoriented Normal Mapping (RNM — Barré-Brisebois & Hill): cleanly layers detail
/// tangent-space normal `d` over macro base normal `b` without flattening either slope.
#[inline]
pub fn rnm_blend(b: [f32; 3], d: [f32; 3]) -> [f32; 3] {
    let tx = b[0];
    let ty = b[1];
    let tz = (b[2] + 1.0).max(1e-4);
    let ux = -d[0];
    let uy = -d[1];
    let uz = d[2];
    let dot_tu = tx * ux + ty * uy + tz * uz;
    let k = dot_tu / tz;
    let rx = tx * k - ux;
    let ry = ty * k - uy;
    let rz = (tz * k - uz).max(0.05);
    let inv = 1.0 / (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    [rx * inv, ry * inv, rz * inv]
}

/// Bilinearly samples a single-channel float grid with clamped UV edges.
#[inline]
fn sample_bilinear(grid: &[f32], w: usize, h: usize, u: f32, v: f32) -> f32 {
    let fx = (u.clamp(0.0, 1.0) * w as f32 - 0.5).clamp(0.0, (w.saturating_sub(1)) as f32);
    let fy = (v.clamp(0.0, 1.0) * h as f32 - 0.5).clamp(0.0, (h.saturating_sub(1)) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let a = grid[y0 * w + x0] * (1.0 - tx) + grid[y0 * w + x1] * tx;
    let b = grid[y1 * w + x0] * (1.0 - tx) + grid[y1 * w + x1] * tx;
    a * (1.0 - ty) + b * ty
}

/// Bilinearly samples a 4-channel RGBA byte buffer (`0..1` floats).
#[inline]
fn sample_rgba_bilinear(rgba: &[u8], w: usize, h: usize, u: f32, v: f32) -> [f32; 4] {
    let fx = (u.clamp(0.0, 1.0) * w as f32 - 0.5).clamp(0.0, (w.saturating_sub(1)) as f32);
    let fy = (v.clamp(0.0, 1.0) * h as f32 - 0.5).clamp(0.0, (h.saturating_sub(1)) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let mut out = [0.0f32; 4];
    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    for c in 0..4 {
        let a = rgba[i00 + c] as f32 * (1.0 - tx) + rgba[i10 + c] as f32 * tx;
        let b = rgba[i01 + c] as f32 * (1.0 - tx) + rgba[i11 + c] as f32 * tx;
        out[c] = (a * (1.0 - ty) + b * ty) * (1.0 / 255.0);
    }
    out
}

/// Extracts a gently smoothed grayscale luminance heightfield from an installed RGBA texture
/// (`mip 0`) so Sobel gradients capture organic painted relief without 2003 pixel stair-stepping.
fn build_smooth_luma(rgba: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut raw = vec![0.0f32; w * h];
    for i in 0..w * h {
        let o = i * 4;
        raw[i] = (rgba[o] as f32 * 0.299 + rgba[o + 1] as f32 * 0.587 + rgba[o + 2] as f32 * 0.114) * (1.0 / 255.0);
    }
    if w < 4 || h < 4 {
        return raw;
    }
    // Single 3×3 binomial Gaussian smoothing pass removes nearest-texel blockiness cleanly.
    let mut smooth = vec![0.0f32; w * h];
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let v = raw[ym * w + xm]
                + 2.0 * raw[ym * w + x]
                + raw[ym * w + xp]
                + 2.0 * raw[y * w + xm]
                + 4.0 * raw[y * w + x]
                + 2.0 * raw[y * w + xp]
                + raw[yp * w + xm]
                + 2.0 * raw[yp * w + x]
                + raw[yp * w + xp];
            smooth[y * w + x] = v * (1.0 / 16.0);
        }
    }
    smooth
}

/// Produces the final 1024×1024 RGBA Hero PBR texture by RNM-blending multi-scale
/// Scharr/Sobel relief normals from the user's installed `tex0` (`src_rgba`, `src_w × src_h`)
/// underneath the procedural MaterialCraft PBR+Normal detail map (`pbr_png`).
pub fn build_blended_hero_pbr_image(
    spec: &HeroPbrSpec,
    src_rgba: Option<(&[u8], usize, usize)>,
) -> Image {
    let (pw, ph, pbr_rgba) = if spec.flat_pbr.is_some() {
        (0usize, 0usize, Vec::new())
    } else {
        let (w, h, rgba) = decode_rgba_png(spec.pbr_png);
        (w as usize, h as usize, rgba)
    };
    let out_w = HERO_PBR_SIZE as usize;
    let out_h = HERO_PBR_SIZE as usize;

    let luma_opt = src_rgba.and_then(|(bytes, sw, sh)| {
        if sw >= 16 && sh >= 16 && bytes.len() >= sw * sh * 4 {
            Some((build_smooth_luma(bytes, sw, sh), sw, sh))
        } else {
            None
        }
    });

    let mut out = vec![0u8; out_w * out_h * 4];
    for y in 0..out_h {
        let v = (y as f32 + 0.5) / out_h as f32;
        for x in 0..out_w {
            let u = (x as f32 + 0.5) / out_w as f32;

            // 1. Sample procedural MaterialCraft PBR detail map (or uniform `(metallic, roughness)`
            //    base for secondary hero powerup accessories, or optional subrect remap
            //    for `raybody_superheli.gf` whose right/bottom strips are helmet/visor armor).
            let detail_sample = if let Some((met, rough)) = spec.flat_pbr {
                [0.5, 0.5, met, rough]
            } else if let Some([u0, v0, u1, v1]) = spec.subrect {
                if u >= u0 && u <= u1 && v >= v0 && v <= v1 {
                    let su = (u - u0) / (u1 - u0).max(1e-4);
                    let sv = (v - v0) / (v1 - v0).max(1e-4);
                    sample_rgba_bilinear(&pbr_rgba, pw, ph, su, sv)
                } else {
                    // Super-Heli helmet / visor / jetpack metallic-enamel border strips:
                    // glossy brushed metallic helmet & visor finish!
                    let is_visor = u > 0.83 && v > 0.62;
                    let is_orb = u > 0.83 && v > 0.25 && v <= 0.62;
                    let met = if is_visor { 0.82 } else if is_orb { 0.35 } else { 0.42 };
                    let rough = if is_visor { 0.16 } else if is_orb { 0.24 } else { 0.32 };
                    [0.5, 0.5, met, rough]
                }
            } else if pw == out_w && ph == out_h {
                let o = (y * pw + x) * 4;
                [
                    pbr_rgba[o] as f32 * (1.0 / 255.0),
                    pbr_rgba[o + 1] as f32 * (1.0 / 255.0),
                    pbr_rgba[o + 2] as f32 * (1.0 / 255.0),
                    pbr_rgba[o + 3] as f32 * (1.0 / 255.0),
                ]
            } else {
                sample_rgba_bilinear(&pbr_rgba, pw, ph, u, v)
            };

            let dnx = detail_sample[0] * 2.0 - 1.0;
            let dny = detail_sample[1] * 2.0 - 1.0;
            let dnz = (1.0 - dnx * dnx - dny * dny).max(0.06).sqrt();
            let detail_n = [dnx, dny, dnz];
            let metallic = detail_sample[2];
            let roughness = detail_sample[3];

            // 2. Extract zone-weighted two-scale Scharr/Sobel relief normal from installed `tex0`.
            let final_n = if let Some((ref luma, sw, sh)) = luma_opt {
                let w_sobel = (spec.sobel_weight)(u, v);
                if w_sobel > 0.001 {
                    let du1 = 1.0 / sw as f32;
                    let dv1 = 1.0 / sh as f32;
                    let du2 = 2.4 / sw as f32;
                    let dv2 = 2.4 / sh as f32;

                    // Fine/medium Scharr gradient (captures individual painted spots, folds, eyelets)
                    let gx1 = sample_bilinear(luma, sw, sh, u + du1, v) - sample_bilinear(luma, sw, sh, u - du1, v);
                    let gy1 = sample_bilinear(luma, sw, sh, u, v + dv1) - sample_bilinear(luma, sw, sh, u, v - dv1);
                    // Broad form gradient (gives rounded 3D puffiness to large spots, belly pebbles, hood collar)
                    let gx2 = sample_bilinear(luma, sw, sh, u + du2, v) - sample_bilinear(luma, sw, sh, u - du2, v);
                    let gy2 = sample_bilinear(luma, sw, sh, u, v + dv2) - sample_bilinear(luma, sw, sh, u, v - dv2);

                    let gx = (gx1 * 0.62 + gx2 * 0.38) * (w_sobel * 2.4);
                    let gy = (gy1 * 0.62 + gy2 * 0.38) * (w_sobel * 2.4);
                    // Matching `shade_pbr_character` & `pack_atlas.py`: `nx = -dh/du`, `ny = -dh/dv`.
                    let b_inv = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                    let macro_n = [-gx * b_inv, -gy * b_inv, b_inv];
                    rnm_blend(macro_n, detail_n)
                } else {
                    detail_n
                }
            } else {
                detail_n
            };

            let o = (y * out_w + x) * 4;
            out[o] = ((final_n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[o + 1] = ((final_n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[o + 2] = (metallic.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[o + 3] = (roughness.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    Image {
        width: HERO_PBR_SIZE,
        height: HERO_PBR_SIZE,
        rgba: out,
    }
}

/// Returns the [`HeroPbrSpec`] matching an installed character texture path (lowercased),
/// if this texture belongs to one of the active upgraded hero characters (`Rayman`, `Teensies`).
/// Globox currently remains on his pure original 2003 model/texture pending the character
/// texture-only rework pass.
pub fn hero_pbr_spec_for_texture(tex_path: &str) -> Option<HeroPbrSpec> {
    match tex_path {
        "charact/rayman.gf"
        | "charact/raybody_forcefist.gf"
        | "charact/raybody_grappin.gf"
        | "charact/raybody_tornado.gf"
        | "charact/ray_snipingfist.gf" => Some(super::hero_rayman::hero_pbr_spec()),
        "charact/raybody_superheli.gf" => Some(super::hero_rayman::superheli_pbr_spec()),
        "charact/rayhands_forcefist.gf" => Some(super::hero_rayman::forcefist_hands_pbr_spec()),
        "charact/rayhands_grappin.gf" => Some(super::hero_rayman::grappin_hands_pbr_spec()),
        "charact/rayhands_tornado.gf" => Some(super::hero_rayman::tornado_hands_pbr_spec()),
        "charact/teensy.gf" => Some(super::hero_teensie::hero_pbr_spec()),
        _ => None,
    }
}

fn hero_albedo_cache() -> &'static Mutex<HashMap<(String, u32, usize), Arc<TextureData>>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, u32, usize), Arc<TextureData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn hero_pbr_map_cache() -> &'static Mutex<HashMap<(String, u64), Arc<TextureData>>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, u64), Arc<TextureData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fnv1a_u64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Pre-warms the global 1024px enhanced hero albedo cache on a worker thread.
pub fn warm_hero_albedo(orig_path: &str, out_size: u32, src_bytes: &[u8], sw: usize, sh: usize) {
    let key = (orig_path.to_owned(), out_size, src_bytes.len());
    if hero_albedo_cache().lock().ok().is_some_and(|g| g.contains_key(&key)) {
        return;
    }
    let img = super::char_pbr::upscale_enhanced_albedo(src_bytes, sw, sh, out_size, 0.24);
    if let Some(td) = TextureData::from_images(vec![img]) {
        if let Ok(mut g) = hero_albedo_cache().lock() {
            g.insert(key, Arc::new(td));
        }
    }
}

/// Returns a globally cached 1024×1024 blended Hero PBR + mip chain (`TextureData`),
/// eliminating redundant PNG decode, 1M-pixel Sobel/RNM blending, and mip generation
/// on every level transition and quicksave reload.
pub fn cached_blended_hero_pbr(
    spec: &HeroPbrSpec,
    src_info: Option<(&[u8], usize, usize)>,
) -> TextureData {
    let src_hash = src_info.map_or(0u64, |(b, sw, sh)| {
        fnv1a_u64(b) ^ ((sw as u64) << 32) ^ (sh as u64)
    });
    let key = (spec.pbr_tex_path.to_owned(), src_hash);
    if let Some(hit) = hero_pbr_map_cache().lock().ok().and_then(|g| g.get(&key).cloned()) {
        return (*hit).clone();
    }
    let img = build_blended_hero_pbr_image(spec, src_info);
    let td = TextureData::from_images(vec![img]).expect("hero PBR mip chain");
    if let Ok(mut g) = hero_pbr_map_cache().lock() {
        g.insert(key, Arc::new(td.clone()));
    }
    td
}

fn ensure_enhanced_hero_albedo(orig_tex_slot: usize, out_size: u32, scene: &mut LevelSceneData) -> usize {
    let Some((orig_path, orig_transparent, orig_light, src_bytes, sw, sh)) = scene.textures.get(orig_tex_slot).and_then(|t| {
        if t.data.format == egui_wgpu::wgpu::TextureFormat::Rgba8Unorm && t.data.width >= 16 && t.data.height >= 16 {
            t.data.mips.first().map(|m| {
                (
                    t.path.clone(),
                    t.transparent,
                    t.light,
                    m.clone(),
                    t.data.width as usize,
                    t.data.height as usize,
                )
            })
        } else {
            None
        }
    }) else {
        return orig_tex_slot;
    };
    let enh_path = format!("enhanced_hero/{}", orig_path);
    if let Some(pos) = scene.textures.iter().position(|t| t.path == enh_path) {
        return pos;
    }
    let key = (orig_path, out_size, src_bytes.len());
    let data = if let Some(hit) = hero_albedo_cache().lock().ok().and_then(|g| g.get(&key).cloned()) {
        (*hit).clone()
    } else {
        let img = super::char_pbr::upscale_enhanced_albedo(&src_bytes, sw, sh, out_size, 0.24);
        let Some(td) = TextureData::from_images(vec![img]) else {
            return orig_tex_slot;
        };
        if let Ok(mut g) = hero_albedo_cache().lock() {
            g.insert(key, Arc::new(td.clone()));
        }
        td
    };
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: enh_path,
        source: None,
        data,
        transparent: orig_transparent,
        light: orig_light,
    });
    slot
}

fn ensure_redesigned_suit_pair(orig_tex_slot: usize, scene: &mut LevelSceneData) -> Option<(usize, usize)> {
    let (orig_path, orig_transparent, orig_light, src_bytes, sw, sh) = scene.textures.get(orig_tex_slot).and_then(|t| {
        if t.data.format == egui_wgpu::wgpu::TextureFormat::Rgba8Unorm && t.data.width >= 16 && t.data.height >= 16 {
            t.data.mips.first().map(|m| {
                (
                    t.path.clone(),
                    t.transparent,
                    t.light,
                    m.clone(),
                    t.data.width as usize,
                    t.data.height as usize,
                )
            })
        } else {
            None
        }
    })?;
    let alb_path = format!("redesigned_suit_alb/{orig_path}");
    let pbr_path = format!("redesigned_suit_pbr/{orig_path}");
    if let (Some(ap), Some(pp)) = (
        scene.textures.iter().position(|t| t.path == alb_path),
        scene.textures.iter().position(|t| t.path == pbr_path),
    ) {
        return Some((ap, pp));
    }
    let (alb_td, pbr_td) = super::suit_costumes::cached_redesigned_suit_pair(&orig_path, &src_bytes, sw, sh)?;
    let alb_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: alb_path,
        source: None,
        data: alb_td,
        transparent: orig_transparent,
        light: orig_light,
    });
    let pbr_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: pbr_path,
        source: None,
        data: pbr_td,
        transparent: false,
        light: false,
    });
    Some((alb_slot, pbr_slot))
}

/// Clones `orig_mat_idx` into a modern Hero PBR material slot in `scene`, upgrading
/// `tex0` AND ALL `skin_textures` (e.g. Rayman's 5 Laser-Washing Powder powerup suits!)
/// to bespoke redesigned 1024px albedos + per-suit PBR/normal maps while preserving
/// `source`, `animation`, and runtime `ChangeSkin` swaps!
pub fn register_hero_pbr_material(
    orig_mat_idx: usize,
    spec: &HeroPbrSpec,
    scene: &mut LevelSceneData,
) -> usize {
    let (layer0, orig_cull, orig_anim, orig_skins, orig_source, orig_fog) = {
        let orig = &scene.materials[orig_mat_idx];
        let l0 = &orig.layers[0];
        (
            LayerData {
                texture: l0.texture,
                wrap: l0.wrap,
                scroll: l0.scroll,
                sphere_map: l0.sphere_map,
            },
            orig.cull,
            orig.animation.clone(),
            orig.skin_textures.clone(),
            orig.source,
            orig.sector_fog,
        )
    };
    let orig_tex0_slot = layer0.texture;
    let alb_size = if spec.flat_pbr.is_some() { 512 } else { HERO_PBR_SIZE };

    // If `orig_tex0_slot` itself is a redesigned powerup suit (e.g. Throttle Copter
    // `raybody_superheli.gf` or Heavy Metal gauntlets `rayhands_forcefist.gf`), bind its
    // bespoke 1024×1024 redesigned Albedo + PBR/Normal map directly!
    let (tex0_slot, pbr_slot) = if let Some((suit_alb, suit_pbr)) = ensure_redesigned_suit_pair(orig_tex0_slot, scene) {
        (suit_alb, suit_pbr)
    } else {
        let t0 = ensure_enhanced_hero_albedo(orig_tex0_slot, alb_size, scene);
        let pbr = if let Some(pos) = scene.textures.iter().position(|t| t.path == spec.pbr_tex_path) {
            pos
        } else {
            let src_info = scene.textures.get(orig_tex0_slot).and_then(|t| {
                if t.data.format == egui_wgpu::wgpu::TextureFormat::Rgba8Unorm {
                    t.data.mips.first().map(|m| (m.as_slice(), t.data.width as usize, t.data.height as usize))
                } else {
                    None
                }
            });
            let data = cached_blended_hero_pbr(spec, src_info);
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: spec.pbr_tex_path.into(),
                source: None,
                data,
                transparent: false,
                light: false,
            });
            slot
        };
        (t0, pbr)
    };

    // Upgrade every skin in `orig_skins`, pairing each of Rayman's 4 Laser-Washing Powder
    // body skins (`raybody_forcefist`, `raybody_grappin`, `raybody_tornado`, `ray_snipingfist`)
    // with its OWN bespoke 1024×1024 redesigned Albedo + PBR/Normal map via `skin_layer1`!
    let mut enh_skins = Vec::with_capacity(orig_skins.len());
    let mut enh_skin_layer1 = Vec::with_capacity(orig_skins.len());
    let mut any_custom_skin_pbr = false;
    for &sk in &orig_skins {
        if let Some((sa, sp)) = ensure_redesigned_suit_pair(sk, scene) {
            enh_skins.push(sa);
            enh_skin_layer1.push(sp);
            any_custom_skin_pbr = true;
        } else {
            enh_skins.push(ensure_enhanced_hero_albedo(sk, alb_size, scene));
            enh_skin_layer1.push(pbr_slot);
        }
    }
    if !any_custom_skin_pbr {
        enh_skin_layer1.clear();
    }

    let enh_anim: Vec<(usize, f32)> = orig_anim
        .iter()
        .map(|&(an, dur)| (ensure_enhanced_hero_albedo(an, alb_size, scene), dur))
        .collect();

    // Avoid duplicating identical modern hero materials when multiple meshes share `orig_mat_idx`.
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.source == orig_source
            && m.skin_textures == enh_skins
            && m.skin_layer1 == enh_skin_layer1
            && m.layers.len() == 2
            && m.layers[0].texture == tex0_slot
            && m.layers[1].texture == pbr_slot
            && m.pbr_character().is_some()
    }) {
        return existing;
    }

    let pbr_wrap = layer0.wrap;
    let mut l0_upgraded = layer0;
    l0_upgraded.texture = tex0_slot;
    let mat_idx = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            l0_upgraded,
            LayerData {
                texture: pbr_slot,
                wrap: pbr_wrap,
                scroll: [0.0; 2],
                sphere_map: false,
            },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: orig_cull,
        animation: enh_anim,
        skin_textures: enh_skins,
        skin_layer1: enh_skin_layer1,
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 0.0, // installed-albedo PBR mode: never treat tex0.a as emissive glow!
            normal_strength: spec.normal_strength,
            sss: spec.sss,
            sss_tint: spec.sss_tint,
            fur: None,
        })),
        receives_shadow: false,
        source: orig_source,
        sector_fog: orig_fog,
        glitch_wall: false,
    });
    mat_idx
}

/// Helper for tests that inspect decoded hero PBR PNGs without re-decoding repeatedly.
#[allow(dead_code)]
pub fn cached_decode_once(slot: &'static OnceLock<(u32, u32, Vec<u8>)>, bytes: &[u8]) -> &'static (u32, u32, Vec<u8>) {
    slot.get_or_init(|| decode_rgba_png(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rnm_blend_preserves_identity_and_combines_slopes_cleanly() {
        let up = [0.0, 0.0, 1.0];
        let tilted = [0.4, -0.3, (1.0f32 - 0.16 - 0.09).sqrt()];
        let r1 = rnm_blend(up, tilted);
        let r2 = rnm_blend(tilted, up);
        for k in 0..3 {
            assert!((r1[k] - tilted[k]).abs() < 1e-4, "RNM(up, tilted) mismatch on axis {k}");
            assert!((r2[k] - tilted[k]).abs() < 1e-4, "RNM(tilted, up) mismatch on axis {k}");
        }
        // Combining two positive-X slopes produces a steeper positive-X unit normal.
        let both = rnm_blend([0.3, 0.0, 0.9539], [0.3, 0.0, 0.9539]);
        let len = (both[0] * both[0] + both[1] * both[1] + both[2] * both[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-4);
        assert!(both[0] > 0.45, "combined slope should steepen cleanly, got {:?}", both);
    }

    #[test]
    fn gpu_render_hero_upgrades_closeup() {
        use std::path::Path;
        use egui_wgpu::wgpu;
        use glam::Vec3;

        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };

        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("hero_upgrades_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("HERO_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1280, 720) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hero_upgrades_target"),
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

        let modern = crate::modern::ModernMaterials::load(Path::new("/nonexistent"));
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
        .expect("build_dev_playground");

        // Verify Rayman & Teensie bays upgraded cleanly, Globox stays pure original,
        // and Rayman preserves all 5 powerup skin swaps!
        let rayman_bay = data.dev_showcase.iter().find(|i| i.title == "Rayman").expect("Rayman bay").clone();
        let globox_bay = data.dev_showcase.iter().find(|i| i.title == "Globox").expect("Globox bay").clone();
        let teensie_bay = data.dev_showcase.iter().find(|i| i.title == "Teensie").expect("Teensie bay").clone();
        let hoodstyler_bay = data.dev_showcase.iter().find(|i| i.title.contains("Hoodstyler")).expect("Hoodstyler bay").clone();

        for (name, bay) in [("Rayman", &rayman_bay), ("Teensie", &teensie_bay)] {
            assert_eq!(
                bay.status,
                super::super::dev_playground::UpgradeStatus::BuiltIn,
                "{name} must be BuiltIn upgraded"
            );
            assert!(
                bay.modern_tris > bay.orig_tris * 3,
                "{name} must be Loop-subdivided hi-poly: orig={} modern={}",
                bay.orig_tris,
                bay.modern_tris
            );
        }
        assert_eq!(
            globox_bay.status,
            super::super::dev_playground::UpgradeStatus::BuiltIn,
            "Globox must be upgraded via the original-geometry Character PBR pipeline"
        );

        // Verify Rayman & Teensie Hero PBR maps, Teensie Crown atlas, and Globox's
        // original-geometry Character PBR + enhanced albedo maps are registered,
        // and Rayman's PBR material preserves all 5 powerup suit skin_textures!
        for p in [
            "procedural/hero_rayman_pbr.gf",
            "enhanced_hero/charact/rayman.gf",
            "procedural/hero_teensie_pbr.gf",
            "procedural/teensie_crown_albedo.gf",
            "procedural_char_pbr/globox",
            "enhanced/charact/globox.gf",
        ] {
            assert!(
                data.textures.iter().any(|t| t.path == p),
                "expected character upgrade texture {p} to be registered"
            );
        }
        let max_rayman_skins = data
            .materials
            .iter()
            .filter(|m| {
                m.pbr_character().is_some()
                    && m.layers
                        .first()
                        .and_then(|l| data.textures.get(l.texture))
                        .is_some_and(|t| t.path == "enhanced_hero/charact/rayman.gf")
            })
            .map(|m| m.skin_textures.len())
            .max()
            .unwrap_or(0);
        assert!(
            max_rayman_skins >= 5,
            "Rayman Hero PBR material must preserve all powerup suit skin_textures, got {max_rayman_skins}"
        );

        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let make_cam = |eye: Vec3, tgt: Vec3| -> super::super::FlyCamera {
            let d = (tgt - eye).normalize();
            super::super::FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };

        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           eye: Vec3,
                           tgt: Vec3,
                           updated_models: bool,
                           dt: f32,
                           name: &str| {
            let cam = make_cam(eye, tgt);
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, dt, &cam, false);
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
            if let Some(dir_out) = preview_dir.as_deref() {
                let _ = std::fs::create_dir_all(dir_out);
                crate::capture::save_png(&device, &queue, &tex, &dir_out.join(name)).expect("save hero closeup");
            }
        };

        // 1. Globox (front 3/4, tight face+skin macro, armpits back, feet/ankles macro, arms-behind-back anim, and original 2003 toggle)
        let gf = globox_bay.focus;
        render_shot(&mut renderer, &mut scene, gf + Vec3::new(-1.3, -3.6, 0.5), gf + Vec3::new(0.0, 0.0, 0.05), true, 0.0, "globox_front.png");
        if preview_dir.is_some() {
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(-0.65, -1.85, 0.55), gf + Vec3::new(0.0, -0.1, 0.45), true, 0.0, "globox_skin_macro.png");
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(0.0, -2.55, -0.55), gf + Vec3::new(0.0, -0.15, -1.05), true, 0.0, "globox_feet_macro.png");
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(0.3, 2.35, 0.50), gf + Vec3::new(0.0, 0.25, 0.20), true, 0.0, "globox_back.png");
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(-1.3, -3.6, 0.5), gf + Vec3::new(0.0, 0.0, 0.05), false, 0.0, "globox_orig.png");
            // Scan Globox's wood_11 idle animation (`state=0`) to find his exact peak blink frame
            // AND arms-behind-back frame so we visually verify both in live Vulkan!
            let (blink_t, back_t) = {
                let mut best_blink = (2.2f32, 0.0f32);
                let mut best_back = (4.5f32, f32::NEG_INFINITY);
                if let Ok(w11) = r3_data::level::Level::load(&dir, "wood_11") {
                    if let Ok(chars) = r3_data::level::character::Characters::read(&w11) {
                        if let Some(gb) = chars.characters.iter().find(|c| {
                            w11.scene.nodes.get(c.node).and_then(|n| n.character.as_ref()).and_then(|ch| ch.model.as_deref()) == Some("Mic_mGlobox")
                        }) {
                            if let Some(bank) = chars.banks.get(gb.bank) {
                                let mut pose = r3_data::level::anim::Pose::default();
                                let mut scratch = r3_data::level::anim::PoseScratch::default();
                                let mut best_st_back = (0u16, 0.0f32, f32::NEG_INFINITY);
                                let mut best_st_blink = (0u16, 0.0f32, 0.0f32);
                                for st in gb.states.values() {
                                    let fps = (st.speed as f32).max(1.0);
                                    if let Some(ai) = st.animation {
                                        if let Some(a3d) = bank.a3d.get(ai as usize) {
                                            for fi in 0..a3d.num_only_frames {
                                                if bank.pose_with_into(ai as usize, fi as f32, &[], None, &mut pose, &mut scratch).is_err() {
                                                    continue;
                                                }
                                                for ch in &pose.channels {
                                                    for &(mobj, mval) in &ch.morphs {
                                                        if mobj == 1 {
                                                            if st.index == 0 && mval > best_blink.1 {
                                                                best_blink = (fi as f32 / fps, mval);
                                                            }
                                                            if mval > best_st_blink.2 {
                                                                best_st_blink = (st.index, fi as f32 / fps, mval);
                                                            }
                                                        }
                                                    }
                                                }
                                                let mut y_hands = 0.0f32;
                                                let mut n_h = 0;
                                                for &bi in &[13usize, 14usize] {
                                                    if let Some(t) = pose.channels.get(bi) {
                                                        y_hands += t.world[3][1];
                                                        n_h += 1;
                                                    }
                                                }
                                                if n_h == 2 {
                                                    if st.index == 0 && y_hands > best_back.1 {
                                                        best_back = (fi as f32 / fps, y_hands);
                                                    }
                                                    if y_hands > best_st_back.2 {
                                                        best_st_back = (st.index, fi as f32 / fps, y_hands);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                eprintln!(
                                    "Globox wood_11 scan: st0 blink t={:.2}s(w={:.2}) all-st blink st={} t={:.2}s(w={:.2}) | st0 back t={:.2}s(y={:.2}) all-st back st={} t={:.2}s(y={:.2})",
                                    best_blink.0, best_blink.1, best_st_blink.0, best_st_blink.1, best_st_blink.2,
                                    best_back.0, best_back.1, best_st_back.0, best_st_back.1, best_st_back.2
                                );
                            }
                        }
                    }
                }
                (best_blink.0, best_back.0)
            };
            // Render exact blink frame (close-up eyes) + arms-back frame + eye-glance frame!
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(-0.45, -1.55, 1.35), gf + Vec3::new(0.0, -0.1, 1.10), true, blink_t, "globox_blink_closed.png");
            let dt_back = (back_t - blink_t).rem_euclid(10.0);
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(0.3, 2.35, 0.50), gf + Vec3::new(0.0, 0.25, 0.20), true, dt_back, "globox_back_anim.png");
            render_shot(&mut renderer, &mut scene, gf + Vec3::new(-0.45, -1.55, 1.35), gf + Vec3::new(0.0, -0.1, 1.10), true, 0.8, "globox_eyes_anim.png");
            let hf = hoodstyler_bay.focus;
            render_shot(&mut renderer, &mut scene, hf + Vec3::new(0.55, -2.20, 0.35), hf + Vec3::new(0.40, -0.75, 0.10), true, 0.0, "hoodstyler_barrel_macro.png");
        }

        // 2. Rayman (front 3/4, tight face/hoodie/sneaker macro, and original 2003 toggle)
        let rf = rayman_bay.focus;
        render_shot(&mut renderer, &mut scene, rf + Vec3::new(-0.9, -2.5, 0.35), rf + Vec3::new(0.0, 0.0, 0.05), true, 0.0, "rayman_front.png");
        if preview_dir.is_some() {
            render_shot(&mut renderer, &mut scene, rf + Vec3::new(-0.48, -1.35, 0.28), rf + Vec3::new(0.0, 0.0, 0.16), true, 0.0, "rayman_macro.png");
            render_shot(&mut renderer, &mut scene, rf + Vec3::new(-0.9, -2.5, 0.35), rf + Vec3::new(0.0, 0.0, 0.05), false, 0.0, "rayman_orig.png");
        }

        // 3. Teensie (front 3/4, tight 3D crown + brocade gold trim + nose SSS macro, and original 2003 toggle)
        let tf = teensie_bay.focus;
        render_shot(&mut renderer, &mut scene, tf + Vec3::new(-0.75, -2.15, 0.35), tf + Vec3::new(0.0, 0.0, 0.12), true, 0.0, "teensie_front.png");
        if preview_dir.is_some() {
            render_shot(&mut renderer, &mut scene, tf + Vec3::new(-0.42, -1.15, 0.32), tf + Vec3::new(0.0, 0.0, 0.24), true, 0.0, "teensie_crown_macro.png");
            render_shot(&mut renderer, &mut scene, tf + Vec3::new(-0.75, -2.15, 0.35), tf + Vec3::new(0.0, 0.0, 0.12), false, 0.0, "teensie_orig.png");
        }
    }
}
