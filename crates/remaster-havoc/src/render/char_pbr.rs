//! Procedural Character & Enemy Texture Enhancement + PBR Material Pipeline.
//!
//! Keeps every character, companion, Teensie, Hoodlum, creature, and boss on its
//! authentic original 2003 geometry (zero geometry replacement, preserving 100%
//! of original bones, animations, facial morph targets, and runtime skin swaps),
//! while upgrading its installed `.gf` texture at load time into:
//! 1. **Enhanced 512×512 Albedo (`tex0`)**: clamped Catmull-Rom bicubic upscaling
//!    of the user's installed `.gf` texture + adaptive edge clarity sharpening +
//!    subtle, non-mosaic material-specific micro-surface grain (woven burlap yarn,
//!    hammered metal patina, leather pores, hewn wood fibers, silky hair strands)
//!    with crisp alpha-cutout preservation.
//! 2. **Procedural 512×512 PBR + Normal Map (`tex1`)**: `RG` = OpenGL tangent-space
//!    normal RNM-blended from multi-scale Scharr/Sobel luminance relief + continuous
//!    band-limited procedural micro-normals, `B` = metallic (or emissive strength
//!    when emissive-tagged), `A` = roughness (`0.08..0.96`, or `0.01` reserved
//!    emissive tag for glowing Hoodlum eyes, arcane runes, and fairy bioluminescence).
//! 3. **Per-Character Shader Attributes**: Beer-Lambert SSS, Charlie microfiber
//!    cloth sheen (in `level.wgsl`), imperfect conductor metal cavity patina,
//!    mirror-glossy eye catchlights, and roughness-masked 3D GPU shell fur (`fur.wgsl`).
//!
//! Zero proprietary Ubisoft assets are bundled in the repository; every enhanced
//! texture is synthesized purely in memory from the user's own installed game files
//! and cached globally for instant reuse across level loads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::hero_pbr::rnm_blend;
use super::level::{LayerData, LevelSceneData, MaterialData, TextureSlot};
use super::texture::TextureData;
use crate::modern::{FurLook, ModernLook, PbrCharacterOrganicLook};

pub const CHAR_PBR_SIZE: u32 = 512;

/// Physical surface material archetype assigned per texel by each character's
/// UV-zone + color-signature classifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatKind {
    /// Soft organic storybook skin (Murfy, Fairies, Teensie noses, Razoff, Ly).
    SkinSoft,
    /// Subtle damp amphibian pebble-scales (Globox, Swamp Toad, Verdule, Glute) —
    /// satin scale crowns + matte non-scale grooves, low specular ceiling (never slimy!).
    SkinAmphibian,
    /// Dry weathered leathery desert hide (Knaaren, Gumsi, Reflux).
    SkinDesertHide,
    /// Bumpy swamp-witch / warty amphibian skin (Bégoniax, Toad warts).
    SkinWarty,
    /// Coarse hand-woven rustic burlap / sackcloth (Hoodlum hoods & cloaks).
    BurlapCloth,
    /// Thick crude hand-sewn hemp stitching & patchwork seams on Hoodlums.
    Stitching,
    /// Plush royal velvet / brocade / heavy twill cloth (Hoodsorcerer, Razoff coat, Teensies).
    VelvetCloth,
    /// Worn pebble-grain leather straps, boots, belts, pouches & gloves.
    Leather,
    /// Hammered & scratched weathered iron/steel with subtle rust/patina variation.
    MetalIron,
    /// Hammered antique brass, bronze, copper & 24k gold trim, goggles & sceptres.
    MetalBrassGold,
    /// Hand-hewn rough wood grain (Slapdash paddle, Hoodboom stilts, Grim Keeper shield).
    WoodHewn,
    /// Organic semi-glossy chitin shell or fish scales (Crab, Turtle, Piranha, Water Bug).
    ChitinShell,
    /// Directional shaggy fur normals (roughness ~0.90; drives roughness-masked 3D shell fur).
    FurCoat,
    /// Directional silky hair, dreadlock, mane or feather strands.
    HairStrands,
    /// Mirror-smooth wet cornea, pupil, glass lens or gem (strictly flat normal, roughness 0.08).
    EyeGloss,
    /// Rounded enamel teeth, claws, beaks & damp inner mouth/tongue.
    TeethMouth,
    /// HDR self-emissive glowing eyes, runes, fairy light & gauges (roughness=0.01 tag).
    EmissiveGlow,
    /// Frosted faceted ice / glowing crystal (Frozen Globox, Reflux crystals).
    IceCrystal,
    /// Carved ancient sandstone, bone or weathered masonry (Gumsi crown, Knaaren stone).
    StoneCarved,
    /// Fibrous parchment manual / playing card (Murfy booklet, Hoodmonger card).
    PaperParchment,
}

/// Per-texel material evaluation produced by a character's classifier.
#[derive(Debug, Clone, Copy)]
pub struct MatSample {
    pub kind: MatKind,
    /// Weight scaling the multi-scale Scharr/Sobel relief normal from installed `tex0`.
    pub sobel: f32,
    /// Micro-normal intensity multiplier (`1.0` default), or glow strength (`0.3..1.0`) for `EmissiveGlow`.
    pub intensity: f32,
}

impl MatSample {
    #[inline]
    pub const fn new(kind: MatKind, sobel: f32) -> Self {
        Self { kind, sobel, intensity: 1.0 }
    }

    #[inline]
    pub const fn with_intensity(kind: MatKind, sobel: f32, intensity: f32) -> Self {
        Self { kind, sobel, intensity }
    }

    #[inline]
    pub const fn eye() -> Self {
        Self { kind: MatKind::EyeGloss, sobel: 0.0, intensity: 0.0 }
    }

    #[inline]
    pub const fn glow(strength: f32) -> Self {
        Self { kind: MatKind::EmissiveGlow, sobel: 0.0, intensity: strength }
    }
}

/// Complete procedural PBR & albedo-enhancement specification for one character or enemy texture.
#[derive(Clone, Copy)]
pub struct CharPbrSpec {
    /// Unique stable key used for virtual texture paths & cache entries.
    pub key: &'static str,
    /// Tangent-space normal perturbation strength passed to `shade_pbr_character`.
    pub normal_strength: f32,
    /// Physical Beer-Lambert Subsurface Scattering strength (`0.0..1.2`).
    pub sss: f32,
    /// Optional custom SSS tint (`[0.0; 3]` = physical per-texel auto-albedo Beer-Lambert SSS).
    pub sss_tint: [f32; 3],
    /// Optional 3D instanced GPU shell-fur coat (automatically masked to `FurCoat` zones via `tex1`).
    pub fur: Option<FurLook>,
    /// Optional rest-pose 3D per-vertex detail scale (`0.0..=1.0`), e.g. masking scales off Globox's hands.
    pub vertex_detail_scale: Option<fn(glam::Vec3) -> f32>,
    /// Per-texel `(u, v, rgb_01, alpha_01) -> MatSample` material classifier.
    pub classify: fn(f32, f32, [f32; 3], f32) -> MatSample,
}

/// Looks up the procedural PBR + texture-enhancement specification for any character,
/// companion, Teensie, Hoodlum, enemy, creature, or boss texture path (lowercased).
pub fn char_pbr_spec_for_texture(tex_path: &str) -> Option<CharPbrSpec> {
    super::char_pbr_allies::spec_for_texture(tex_path)
        .or_else(|| super::char_pbr_hoodlums::spec_for_texture(tex_path))
        .or_else(|| super::char_pbr_bosses::spec_for_texture(tex_path))
}

// =============================================================================
// Shared Color & UV Helper Utilities (used by allies / hoodlums / bosses modules)
// =============================================================================

#[inline]
pub(super) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(super) fn luma(rgb: [f32; 3]) -> f32 {
    rgb[0] * 0.299 + rgb[1] * 0.587 + rgb[2] * 0.114
}

#[inline]
pub(super) fn saturation(rgb: [f32; 3]) -> f32 {
    let mx = rgb[0].max(rgb[1]).max(rgb[2]);
    let mn = rgb[0].min(rgb[1]).min(rgb[2]);
    if mx <= 1e-4 { 0.0 } else { (mx - mn) / mx }
}

/// Detects bright warm yellow/amber/orange/white glowing eyes inside dark Hoodlum hoods.
#[inline]
pub(super) fn is_hoodlum_glow_eye(rgb: [f32; 3]) -> bool {
    let y = luma(rgb);
    let warm_yellow = rgb[0] > 0.72 && rgb[1] > 0.55 && rgb[2] < 0.45 && (rgb[0] - rgb[2]) > 0.35;
    let bright_amber = rgb[0] > 0.80 && rgb[1] > 0.34 && rgb[2] < 0.25;
    let bright_white = y > 0.88 && saturation(rgb) < 0.18;
    warm_yellow || bright_amber || bright_white
}

/// Detects bright white sclera or eye highlight circles in an eye sub-region.
#[inline]
pub(super) fn is_white_eye_pixel(rgb: [f32; 3]) -> bool {
    luma(rgb) > 0.58 && saturation(rgb) < 0.32
}

/// Detects neutral cool-gray/silver metallic armor pixels vs warm cloth/leather/wood.
#[inline]
pub(super) fn is_cool_metal_pixel(rgb: [f32; 3]) -> bool {
    let sat = saturation(rgb);
    let y = luma(rgb);
    sat < 0.24 && y > 0.18 && rgb[2] >= rgb[0] * 0.84
}

/// Detects warm golden/brass metallic trim or rivets.
#[inline]
pub(super) fn is_gold_brass_pixel(rgb: [f32; 3]) -> bool {
    rgb[0] > 0.48 && rgb[1] > 0.34 && rgb[0] > rgb[2] * 1.45 && (rgb[0] - rgb[1]).abs() < 0.30
}

/// Detects hand-sewn bright tan/cream/yellow thread stitches crossing darker cloth.
#[inline]
pub(super) fn is_stitch_accent(rgb: [f32; 3]) -> bool {
    let y = luma(rgb);
    y > 0.62 && rgb[0] > 0.64 && rgb[1] > 0.54 && rgb[2] > 0.32 && rgb[0] >= rgb[2]
}

// =============================================================================
// Fast Continuous Band-Limited Procedural Noise & Micro-Surface Generators
// =============================================================================

#[inline]
fn hash2(ix: i32, iy: i32) -> f32 {
    let mut n = (ix as u32).wrapping_mul(374_761_393).wrapping_add((iy as u32).wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 * (1.0 / 65535.0)
}

#[inline]
fn hash2_vec(ix: i32, iy: i32) -> (f32, f32) {
    let a = hash2(ix, iy);
    let b = hash2(ix.wrapping_add(57), iy.wrapping_add(131));
    (a, b)
}

/// Smooth C¹ value noise returning `(value, d/dx, d/dy)` with zero high-frequency aliasing.
#[inline]
fn value_noise_grad(x: f32, y: f32) -> (f32, f32, f32) {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let dux = 6.0 * fx * (1.0 - fx);
    let duy = 6.0 * fy * (1.0 - fy);

    let a = hash2(ix, iy);
    let b = hash2(ix + 1, iy);
    let c = hash2(ix, iy + 1);
    let d = hash2(ix + 1, iy + 1);

    let k0 = a;
    let k1 = b - a;
    let k2 = c - a;
    let k3 = a - b - c + d;

    let val = k0 + k1 * ux + k2 * uy + k3 * ux * uy;
    let dx = (k1 + k3 * uy) * dux;
    let dy = (k2 + k3 * ux) * duy;
    (val, dx, dy)
}

/// 2-octave smooth fBm returning `(value_01, d/dx, d/dy)`.
#[inline]
fn fbm2_grad(x: f32, y: f32) -> (f32, f32, f32) {
    let (v0, dx0, dy0) = value_noise_grad(x, y);
    let (v1, dx1, dy1) = value_noise_grad(x * 2.07 + 13.7, y * 2.07 + 9.3);
    (
        v0 * 0.68 + v1 * 0.32,
        dx0 * 0.68 + dx1 * 0.32 * 2.07,
        dy0 * 0.68 + dy1 * 0.32 * 2.07,
    )
}

/// Smooth rounded cellular Voronoi dome returning `(dome_height_01, d/dx, d/dy, cell_id)`
/// — produces organic reptile/amphibian pebble-scales, hammered metal dings, and leather
/// pebbles with ZERO jagged pixel edges or mosaic dark speckles.
#[inline]
fn voronoi_dome_grad(x: f32, y: f32, jitter: f32) -> (f32, f32, f32, f32) {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let mut best_d2 = 10.0f32;
    let mut best_dx = 0.0f32;
    let mut best_dy = 0.0f32;
    let mut best_id = 0.5f32;
    let mut second_d2 = 10.0f32;

    for oy in -1..=1 {
        for ox in -1..=1 {
            let (rx, ry) = hash2_vec(ix + ox, iy + oy);
            let px = ox as f32 + 0.5 + (rx - 0.5) * jitter;
            let py = oy as f32 + 0.5 + (ry - 0.5) * jitter;
            let dx = fx - px;
            let dy = fy - py;
            let d2 = dx * dx + dy * dy;
            if d2 < best_d2 {
                second_d2 = best_d2;
                best_d2 = d2;
                best_dx = dx;
                best_dy = dy;
                best_id = rx;
            } else if d2 < second_d2 {
                second_d2 = d2;
            }
        }
    }

    let d1 = best_d2.sqrt();
    let d2 = second_d2.sqrt();
    // Smooth border distance keeps cell seams gently rounded instead of razor-sharp cracks.
    let edge = (d2 - d1).clamp(0.0, 0.55) / 0.55;
    let dome = (1.0 - (d1 * 1.45).clamp(0.0, 1.0).powi(2)).max(0.0) * smoothstep(0.0, 0.45, edge);
    let slope_scale = -2.4 * smoothstep(0.0, 0.35, edge);
    (dome, best_dx * slope_scale, best_dy * slope_scale, best_id)
}

/// Evaluates procedural micro-surface properties for `kind` at `(u, v)`:
/// returns `(nx, ny, metallic, roughness, albedo_mul, warm_rust_mix)`.
/// Note: `emissive_glow` encodes `roughness = 0.01`, `metallic = intensity` per `level.wgsl`!
#[inline]
fn eval_surface_material(kind: MatKind, u: f32, v: f32, intensity: f32) -> (f32, f32, f32, f32, f32, f32) {
    let s = intensity.clamp(0.0, 1.5);
    match kind {
        MatKind::EyeGloss => (0.0, 0.0, 0.0, 0.08, 1.0, 0.0),

        MatKind::EmissiveGlow => (0.0, 0.0, intensity.clamp(0.32, 1.0), 0.01, 1.06, 0.0),

        MatKind::TeethMouth => {
            let (_, dx, dy) = value_noise_grad(u * 26.0, v * 26.0);
            (dx * 0.08 * s, dy * 0.08 * s, 0.0, 0.21, 1.0, 0.0)
        }

        MatKind::SkinSoft => {
            // Silky organic micro-pores with zero mosaic noise.
            let (n1, dx1, dy1) = fbm2_grad(u * 42.0, v * 42.0);
            let (_, dx2, dy2) = value_noise_grad(u * 96.0 + 4.1, v * 96.0 + 7.3);
            let nx = (dx1 * 0.07 + dx2 * 0.04) * s;
            let ny = (dy1 * 0.07 + dy2 * 0.04) * s;
            let rough = 0.50 + (n1 - 0.5) * 0.08;
            let alb = 1.0 + (n1 - 0.5) * 0.035;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::SkinAmphibian => {
            // Subtle fine smooth pebble-scales: crown is gently satin (`rough ~0.48`),
            // non-scale grooves are matte (`rough ~0.70`) — NEVER slimy, ZERO dark mosaic noise!
            let (w1, _, _) = value_noise_grad(u * 14.0, v * 14.0);
            let wu = u * 62.0 + (w1 - 0.5) * 0.75;
            let wv = v * 62.0 + (w1 - 0.5) * 0.75;
            let (dome, dx, dy, cid) = voronoi_dome_grad(wu, wv, 0.72);
            let (n_soft, sdx, sdy) = value_noise_grad(u * 20.0 + 3.0, v * 20.0 + 5.0);
            let nx = (dx * 0.10 + sdx * 0.04) * s;
            let ny = (dy * 0.10 + sdy * 0.04) * s;
            let crown = smoothstep(0.30, 0.86, dome);
            let rough = 0.70 - crown * 0.20 + (n_soft - 0.5) * 0.05;
            let alb = 0.988 + crown * 0.026 + (cid - 0.5) * 0.016;
            (nx, ny, 0.0, rough.clamp(0.46, 0.76), alb, 0.0)
        }

        MatKind::SkinDesertHide => {
            // Dry weathered desert hide with subtle sun-baked creases and matte dermal grain (never waxy!).
            let (warp, _, _) = fbm2_grad(u * 14.0, v * 14.0);
            let (dome, dx1, dy1, _) = voronoi_dome_grad(u * 64.0 + warp * 0.8, v * 64.0 - warp * 0.6, 0.80);
            let (crease, dx2, dy2) = fbm2_grad(u * 26.0 + warp * 1.4, v * 58.0);
            let nx = (dx1 * 0.09 + dx2 * 0.09) * s;
            let ny = (dy1 * 0.09 + dy2 * 0.09) * s;
            let rough = 0.68 + (1.0 - dome) * 0.09 + (crease - 0.5) * 0.08;
            let alb = 0.975 + dome * 0.03 + (crease - 0.5) * 0.04;
            (nx, ny, 0.0, rough.clamp(0.60, 0.82), alb, 0.0)
        }

        MatKind::SkinWarty => {
            // Bumpy swamp hide with organic nodules & damp pores.
            let (dome, dx1, dy1, _) = voronoi_dome_grad(u * 42.0, v * 42.0, 0.85);
            let (fine, dx2, dy2) = fbm2_grad(u * 68.0, v * 68.0);
            let nx = (dx1 * 0.14 + dx2 * 0.07) * s;
            let ny = (dy1 * 0.14 + dy2 * 0.07) * s;
            let rough = 0.54 + (1.0 - dome) * 0.16 + (fine - 0.5) * 0.08;
            let alb = 0.97 + dome * 0.045 + (fine - 0.5) * 0.035;
            (nx, ny, 0.0, rough.clamp(0.46, 0.76), alb, 0.0)
        }

        MatKind::BurlapCloth => {
            // Authentic Rayman 3 Hoodlum rustic sackcloth: fine, slightly wonky hand-loomed
            // linen/burlap warp & weft fibers + soft organic fold creasing + high matte roughness
            // so `level.wgsl`'s Charlie microfiber cloth sheen pops along hood & cloak folds
            // without looking like a chunky waffle grid!
            let (warp_u, _, _) = fbm2_grad(u * 10.0, v * 10.0);
            let (warp_v, _, _) = fbm2_grad(u * 10.0 + 19.1, v * 10.0 + 7.7);
            let freq = 185.0 * std::f32::consts::TAU;
            let pu = u * freq + (warp_u - 0.5) * 4.2;
            let pv = v * freq + (warp_v - 0.5) * 4.2;
            let su = pu.sin();
            let cu = pu.cos();
            let sv = pv.sin();
            let cv = pv.cos();
            let (wear, wdx, wdy) = fbm2_grad(u * 22.0, v * 22.0);
            let weave_h = (su * 0.5 + 0.5) * 0.5 + (sv * 0.5 + 0.5) * 0.5;
            let nx = (cu * 0.12 + cu * sv * 0.04 + wdx * 0.10) * s;
            let ny = (cv * 0.12 + su * cv * 0.04 + wdy * 0.10) * s;
            let rough = 0.85 + (1.0 - weave_h) * 0.06 + (wear - 0.5) * 0.05;
            let alb = 0.972 + weave_h * 0.048 + (wear - 0.5) * 0.045;
            (nx, ny, 0.0, rough.clamp(0.80, 0.95), alb, 0.0)
        }

        MatKind::Stitching => {
            // Plump twisted hemp-cord thread relief along Hoodlum patchwork seams.
            let freq = 190.0 * std::f32::consts::TAU;
            let twist = (u * freq + v * freq * 0.8).sin();
            let dtwist = (u * freq + v * freq * 0.8).cos();
            let (n, dx, dy) = fbm2_grad(u * 42.0, v * 42.0);
            let nx = (dtwist * 0.22 + dx * 0.10) * s;
            let ny = (dtwist * 0.18 + dy * 0.10) * s;
            let rough = 0.82 + (n - 0.5) * 0.07;
            let alb = 0.985 + twist * 0.035;
            (nx, ny, 0.0, rough.clamp(0.76, 0.92), alb, 0.0)
        }

        MatKind::VelvetCloth => {
            // Fine diagonal royal twill / plush velvet weave (`rough ~0.82..0.90`) -> triggers velvet sheen!
            let (warp, _, _) = value_noise_grad(u * 11.0, v * 11.0);
            let diag = (u * 196.0 + v * 196.0 + warp * 1.6) * std::f32::consts::TAU;
            let cross = (u * 196.0 - v * 196.0) * std::f32::consts::TAU;
            let (nap, dx, dy) = fbm2_grad(u * 30.0, v * 30.0);
            let nx = (diag.cos() * 0.085 + cross.cos() * 0.04 + dx * 0.07) * s;
            let ny = (diag.cos() * 0.085 - cross.cos() * 0.04 + dy * 0.07) * s;
            let rough = 0.84 + (nap - 0.5) * 0.07;
            let alb = 0.982 + diag.sin() * 0.018 + (nap - 0.5) * 0.038;
            (nx, ny, 0.0, rough.clamp(0.78, 0.93), alb, 0.0)
        }

        MatKind::Leather => {
            // Fine supple pebble-grain leather straps, boots & harnesses with worn crease patina.
            let (dome, dx1, dy1, _) = voronoi_dome_grad(u * 118.0, v * 118.0, 0.82);
            let (wear, dx2, dy2) = fbm2_grad(u * 22.0, v * 22.0);
            let nx = (dx1 * 0.09 + dx2 * 0.09) * s;
            let ny = (dy1 * 0.09 + dy2 * 0.09) * s;
            let rough = 0.48 + (1.0 - dome) * 0.10 + (wear - 0.5) * 0.12;
            let alb = 0.975 + dome * 0.028 + (wear - 0.5) * 0.06;
            (nx, ny, 0.0, rough.clamp(0.40, 0.68), alb, 0.0)
        }

        MatKind::MetalIron => {
            // Hand-forged brushed & subtly hammered weathered iron/steel with mottled rust/grime patina
            // (refined low-amplitude dings + fine brushed grain — never cobbly golf-ball facets!).
            let (ding, ddx, ddy, _) = voronoi_dome_grad(u * 36.0, v * 36.0, 0.78);
            let (undul, udx, udy) = fbm2_grad(u * 18.0, v * 18.0);
            let (brush, bdx, bdy) = fbm2_grad(u * 22.0, v * 140.0);
            let (patina, pdx, pdy) = fbm2_grad(u * 14.0 + 31.4, v * 14.0 + 17.2);
            let rust = smoothstep(0.62, 0.84, patina);
            let nx = (ddx * 0.042 + udx * 0.055 + bdx * 0.04 + pdx * 0.10 * rust) * s;
            let ny = (ddy * 0.042 + udy * 0.055 + bdy * 0.10 + pdy * 0.10 * rust) * s;
            let met = (0.84 - rust * 0.58).clamp(0.20, 0.90);
            let rough = (0.31 + (1.0 - ding) * 0.05 + (undul - 0.5) * 0.07 + (brush - 0.5) * 0.09 + rust * 0.40).clamp(0.22, 0.82);
            let alb = 0.97 + (brush - 0.5) * 0.06 - rust * 0.09;
            (nx, ny, met, rough, alb, rust * 0.30)
        }

        MatKind::MetalBrassGold => {
            // Satin-aged antique bronze, copper & gold with subtle brushed wear & warm crevice tarnish.
            let (ding, ddx, ddy, _) = voronoi_dome_grad(u * 40.0, v * 40.0, 0.75);
            let (undul, udx, udy) = fbm2_grad(u * 16.0, v * 16.0);
            let (brush, bdx, bdy) = fbm2_grad(u * 118.0, v * 24.0);
            let (tarnish, _, _) = fbm2_grad(u * 16.0 + 9.2, v * 16.0 + 23.8);
            let tarn = smoothstep(0.64, 0.86, tarnish);
            let nx = (ddx * 0.036 + udx * 0.048 + bdx * 0.075) * s;
            let ny = (ddy * 0.036 + udy * 0.048 + bdy * 0.035) * s;
            let met = (0.82 - tarn * 0.30).clamp(0.45, 0.90);
            let rough = (0.28 + (1.0 - ding) * 0.05 + (undul - 0.5) * 0.06 + tarn * 0.28 + (brush - 0.5) * 0.05).clamp(0.22, 0.64);
            let alb = 0.982 + (brush - 0.5) * 0.048 - tarn * 0.07;
            (nx, ny, met, rough, alb, tarn * 0.10)
        }

        MatKind::WoodHewn => {
            // Wonky hand-hewn wood grain with warped anisotropic fibers & plank roughness.
            let (warp, _, _) = fbm2_grad(u * 6.5, v * 14.0);
            let (grain, gdx, gdy) = fbm2_grad(u * 78.0 + warp * 5.2, v * 12.0);
            let rings = ((u * 26.0 + warp * 3.8) * std::f32::consts::TAU).sin();
            let drings = ((u * 26.0 + warp * 3.8) * std::f32::consts::TAU).cos();
            let nx = (gdx * 0.24 + drings * 0.14) * s;
            let ny = (gdy * 0.08) * s;
            let rough = (0.66 + (grain - 0.5) * 0.16 - rings * 0.04).clamp(0.50, 0.84);
            let alb = 0.94 + grain * 0.11 + rings * 0.03;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::ChitinShell => {
            // Semi-glossy organic shell/scales with subtle scalloped ridge patterns.
            let (dome, dx1, dy1, _) = voronoi_dome_grad(u * 48.0, v * 58.0, 0.62);
            let (mottle, dx2, dy2) = fbm2_grad(u * 18.0, v * 18.0);
            let nx = (dx1 * 0.22 + dx2 * 0.08) * s;
            let ny = (dy1 * 0.22 + dy2 * 0.08) * s;
            let rough = (0.30 + (1.0 - dome) * 0.16 + (mottle - 0.5) * 0.08).clamp(0.22, 0.52);
            let alb = 0.97 + dome * 0.05;
            (nx, ny, 0.08, rough, alb, 0.0)
        }

        MatKind::FurCoat => {
            // Combed shaggy hair normal fibers + high roughness (`0.88..0.94`) to enable 3D shell fur!
            let (warp, _, _) = fbm2_grad(u * 12.0, v * 12.0);
            let (strand, dx, dy) = fbm2_grad(u * 124.0 + warp * 3.2, v * 24.0);
            let (clump, cdx, cdy) = fbm2_grad(u * 44.0, v * 14.0);
            let nx = (dx * 0.30 + cdx * 0.16) * s;
            let ny = (dy * 0.10 + cdy * 0.08) * s;
            let rough = (0.89 + (strand - 0.5) * 0.06).clamp(0.84, 0.95);
            let alb = 0.93 + strand * 0.12 + (clump - 0.5) * 0.06;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::HairStrands => {
            // Silky combed hair / feather grooves with soft directional sheen.
            let (warp, _, _) = value_noise_grad(u * 9.0, v * 9.0);
            let (strand, dx, dy) = fbm2_grad(u * 116.0 + warp * 2.8, v * 18.0);
            let nx = (dx * 0.24) * s;
            let ny = (dy * 0.08) * s;
            let rough = (0.46 + (strand - 0.5) * 0.12).clamp(0.36, 0.62);
            let alb = 0.95 + strand * 0.09;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::IceCrystal => {
            // Frosted crystalline facets with slick refractive highlight.
            let (facet, dx, dy, id) = voronoi_dome_grad(u * 18.0, v * 18.0, 0.88);
            let (frost, fdx, fdy) = fbm2_grad(u * 52.0, v * 52.0);
            let nx = (dx * 0.26 + fdx * 0.10) * s;
            let ny = (dy * 0.26 + fdy * 0.10) * s;
            let rough = (0.14 + frost * 0.14).clamp(0.10, 0.34);
            let alb = 0.96 + facet * 0.06 + (id - 0.5) * 0.05;
            (nx, ny, 0.06, rough, alb, 0.0)
        }

        MatKind::StoneCarved => {
            // Chiseled ancient sandstone / weathered bone grain.
            let (grain, dx1, dy1) = fbm2_grad(u * 46.0, v * 46.0);
            let (pits, dx2, dy2, _) = voronoi_dome_grad(u * 30.0, v * 30.0, 0.86);
            let nx = (dx1 * 0.22 + dx2 * 0.16) * s;
            let ny = (dy1 * 0.22 + dy2 * 0.16) * s;
            let rough = (0.72 + (1.0 - pits) * 0.14 + (grain - 0.5) * 0.10).clamp(0.58, 0.90);
            let alb = 0.95 + grain * 0.09;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::PaperParchment => {
            // Aged fibrous paper / playing card parchment.
            let (fiber, dx, dy) = fbm2_grad(u * 64.0, v * 64.0);
            let nx = (dx * 0.12) * s;
            let ny = (dy * 0.12) * s;
            let rough = (0.76 + (fiber - 0.5) * 0.10).clamp(0.66, 0.86);
            let alb = 0.97 + (fiber - 0.5) * 0.06;
            (nx, ny, 0.0, rough, alb, 0.0)
        }
    }
}

// =============================================================================
// Clamped Catmull-Rom Bicubic Upscaling + Adaptive Clarity + RNM PBR Synthesis
// =============================================================================

#[inline]
fn catmull_rom_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

/// Samples `src` (`sw × sh` RGBA8) with clamped Catmull-Rom bicubic filtering so
/// 64–256px 2003 textures upscale cleanly to 512px with smooth curves and zero ringing halos.
#[inline]
fn sample_catmull_rom_rgba(src: &[u8], sw: usize, sh: usize, u: f32, v: f32) -> [f32; 4] {
    let fx = u.clamp(0.0, 1.0) * sw as f32 - 0.5;
    let fy = v.clamp(0.0, 1.0) * sh as f32 - 0.5;
    let ix = fx.floor() as isize;
    let iy = fy.floor() as isize;
    let wx = catmull_rom_weights(fx - ix as f32);
    let wy = catmull_rom_weights(fy - iy as f32);

    let max_x = sw as isize - 1;
    let max_y = sh as isize - 1;

    let mut acc = [0.0f32; 4];
    let mut cmin = [1.0f32; 4];
    let mut cmax = [0.0f32; 4];

    for j in 0..4isize {
        let sy = (iy + j - 1).clamp(0, max_y) as usize;
        let wyj = wy[j as usize];
        let row = sy * sw;
        for i in 0..4isize {
            let sx = (ix + i - 1).clamp(0, max_x) as usize;
            let w = wx[i as usize] * wyj;
            let o = (row + sx) * 4;
            let in_center = (i == 1 || i == 2) && (j == 1 || j == 2);
            for c in 0..4 {
                let val = src[o + c] as f32 * (1.0 / 255.0);
                acc[c] += val * w;
                if in_center {
                    if val < cmin[c] { cmin[c] = val; }
                    if val > cmax[c] { cmax[c] = val; }
                }
            }
        }
    }
    // Anti-ringing clamp to the immediate 2×2 texel neighborhood envelope.
    for c in 0..4 {
        acc[c] = acc[c].clamp(cmin[c], cmax[c]);
    }
    acc
}

/// Fast bilinear sample of a 4-channel RGBA8 buffer (`0..1`).
#[inline]
fn sample_bilinear_rgba(src: &[u8], sw: usize, sh: usize, u: f32, v: f32) -> [f32; 4] {
    let fx = (u.clamp(0.0, 1.0) * sw as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * sh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let i00 = (y0 * sw + x0) * 4;
    let i10 = (y0 * sw + x1) * 4;
    let i01 = (y1 * sw + x0) * 4;
    let i11 = (y1 * sw + x1) * 4;
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let a = src[i00 + c] as f32 * (1.0 - tx) + src[i10 + c] as f32 * tx;
        let b = src[i01 + c] as f32 * (1.0 - tx) + src[i11 + c] as f32 * tx;
        out[c] = (a * (1.0 - ty) + b * ty) * (1.0 / 255.0);
    }
    out
}

#[inline]
fn sample_bilinear_luma(grid: &[f32], w: usize, h: usize, u: f32, v: f32) -> f32 {
    let fx = (u.clamp(0.0, 1.0) * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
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

fn build_smooth_luma(rgba: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut raw = vec![0.0f32; w * h];
    for i in 0..w * h {
        let o = i * 4;
        raw[i] = (rgba[o] as f32 * 0.299 + rgba[o + 1] as f32 * 0.587 + rgba[o + 2] as f32 * 0.114) * (1.0 / 255.0);
    }
    if w < 4 || h < 4 {
        return raw;
    }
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

/// Synthesizes both the high-resolution enhanced albedo (`tex0`) and the matched
/// procedural PBR + RNM-blended tangent-space normal map (`tex1`) at `512×512`.
pub fn synthesize_char_pbr_pair(
    spec: &CharPbrSpec,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
) -> (Image, Image) {
    let out_w = CHAR_PBR_SIZE as usize;
    let out_h = CHAR_PBR_SIZE as usize;
    let valid_src = sw >= 8 && sh >= 8 && src_rgba.len() >= sw * sh * 4;

    let smooth_luma = if valid_src {
        Some(build_smooth_luma(src_rgba, sw, sh))
    } else {
        None
    };

    let mut alb_out = vec![0u8; out_w * out_h * 4];
    let mut pbr_out = vec![0u8; out_w * out_h * 4];

    // Precompute source texel steps for unsharp clarity & multi-scale Sobel extraction.
    let du_src = 1.0 / sw.max(8) as f32;
    let dv_src = 1.0 / sh.max(8) as f32;
    let du2_src = 2.35 * du_src;
    let dv2_src = 2.35 * dv_src;

    for y in 0..out_h {
        let v = (y as f32 + 0.5) / out_h as f32;
        for x in 0..out_w {
            let u = (x as f32 + 0.5) / out_w as f32;

            // 1. Clamped Catmull-Rom bicubic upscale of the user's installed `.gf` albedo.
            let base = if valid_src {
                sample_catmull_rom_rgba(src_rgba, sw, sh, u, v)
            } else {
                [0.5, 0.5, 0.5, 1.0]
            };
            let base_rgb = [base[0], base[1], base[2]];
            let base_a = base[3];

            // 2. Classify surface material from exact UV zone + installed pixel color.
            let sample = (spec.classify)(u, v, base_rgb, base_a);
            let (dnx, dny, metallic, roughness, micro_alb, rust_tint) =
                eval_surface_material(sample.kind, u, v, sample.intensity);

            // 3. Adaptive clarity sharpening (subtle unsharp mask lifts painted seams,
            //    stitches, rivets, eyes & outlines without ringing on smooth skin!).
            let sharp_strength = match sample.kind {
                MatKind::SkinSoft | MatKind::SkinAmphibian | MatKind::TeethMouth => 0.18,
                MatKind::EyeGloss => 0.32,
                MatKind::BurlapCloth | MatKind::Stitching | MatKind::VelvetCloth | MatKind::Leather => 0.34,
                MatKind::MetalIron | MatKind::MetalBrassGold | MatKind::WoodHewn | MatKind::StoneCarved => 0.36,
                _ => 0.28,
            };
            let mut rgb = base_rgb;
            if valid_src && sharp_strength > 0.01 {
                let b_l = sample_bilinear_rgba(src_rgba, sw, sh, u - du_src, v);
                let b_r = sample_bilinear_rgba(src_rgba, sw, sh, u + du_src, v);
                let b_u = sample_bilinear_rgba(src_rgba, sw, sh, u, v - dv_src);
                let b_d = sample_bilinear_rgba(src_rgba, sw, sh, u, v + dv_src);
                for c in 0..3 {
                    let blur = (b_l[c] + b_r[c] + b_u[c] + b_d[c]) * 0.25;
                    let hi = (base_rgb[c] - blur).clamp(-0.14, 0.14);
                    rgb[c] = (base_rgb[c] + hi * sharp_strength).clamp(0.0, 1.0);
                }
            }

            // 4. Subtle material micro-albedo variation (yarn weave, brushed metal, warm iron rust).
            for c in 0..3 {
                rgb[c] = (rgb[c] * micro_alb).clamp(0.0, 1.0);
            }
            if rust_tint > 0.001 {
                // Warm oxidized iron patina tint blended softly onto weathered iron patches.
                rgb[0] = (rgb[0] * (1.0 - rust_tint) + 0.36 * rust_tint).clamp(0.0, 1.0);
                rgb[1] = (rgb[1] * (1.0 - rust_tint) + 0.19 * rust_tint).clamp(0.0, 1.0);
                rgb[2] = (rgb[2] * (1.0 - rust_tint) + 0.10 * rust_tint).clamp(0.0, 1.0);
            }

            // 5. Tangent-space normal: RNM-blend multi-scale Scharr/Sobel relief from installed
            //    `tex0` luminance with the continuous procedural micro-surface normal!
            let dnz = (1.0 - dnx * dnx - dny * dny).max(0.12).sqrt();
            let inv_d = 1.0 / (dnx * dnx + dny * dny + dnz * dnz).sqrt();
            let detail_n = [dnx * inv_d, dny * inv_d, dnz * inv_d];

            let final_n = if let (Some(ref luma_grid), true) = (&smooth_luma, sample.sobel > 0.001) {
                let gx1 = sample_bilinear_luma(luma_grid, sw, sh, u + du_src, v)
                    - sample_bilinear_luma(luma_grid, sw, sh, u - du_src, v);
                let gy1 = sample_bilinear_luma(luma_grid, sw, sh, u, v + dv_src)
                    - sample_bilinear_luma(luma_grid, sw, sh, u, v - dv_src);
                let gx2 = sample_bilinear_luma(luma_grid, sw, sh, u + du2_src, v)
                    - sample_bilinear_luma(luma_grid, sw, sh, u - du2_src, v);
                let gy2 = sample_bilinear_luma(luma_grid, sw, sh, u, v + dv2_src)
                    - sample_bilinear_luma(luma_grid, sw, sh, u, v - dv2_src);
                let gx = (gx1 * 0.62 + gx2 * 0.38) * (sample.sobel * 2.25);
                let gy = (gy1 * 0.62 + gy2 * 0.38) * (sample.sobel * 2.25);
                let inv_b = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                let macro_n = [-gx * inv_b, -gy * inv_b, inv_b];
                rnm_blend(macro_n, detail_n)
            } else {
                detail_n
            };

            let o = (y * out_w + x) * 4;
            alb_out[o] = (rgb[0] * 255.0).round() as u8;
            alb_out[o + 1] = (rgb[1] * 255.0).round() as u8;
            alb_out[o + 2] = (rgb[2] * 255.0).round() as u8;
            alb_out[o + 3] = (base_a.clamp(0.0, 1.0) * 255.0).round() as u8;

            pbr_out[o] = ((final_n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr_out[o + 1] = ((final_n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr_out[o + 2] = (metallic.clamp(0.0, 1.0) * 255.0).round() as u8;
            pbr_out[o + 3] = (roughness.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    (
        Image { width: CHAR_PBR_SIZE, height: CHAR_PBR_SIZE, rgba: alb_out },
        Image { width: CHAR_PBR_SIZE, height: CHAR_PBR_SIZE, rgba: pbr_out },
    )
}

fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    // Sample strided for large buffers while remaining sensitive to every row & channel.
    let step = (bytes.len() / 2048).max(1);
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x100000001b3);
        i += step;
    }
    h ^ (bytes.len() as u64)
}

/// Global session cache of synthesized `(enhanced_albedo, pbr_normal)` `TextureData` pairs
/// keyed by `(spec_key, src_tex_path, src_hash)` so repeated level loads & Dev Playground
/// builds complete in microseconds.
fn synthesis_cache() -> &'static Mutex<HashMap<(String, String, u64), Arc<(TextureData, TextureData)>>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, String, u64), Arc<(TextureData, TextureData)>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_or_synthesize_pair(
    spec: &CharPbrSpec,
    src_path: &str,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
) -> Option<Arc<(TextureData, TextureData)>> {
    let hash = fnv1a_bytes(src_rgba);
    let cache_key = (spec.key.to_string(), src_path.to_string(), hash);
    if let Ok(guard) = synthesis_cache().lock() {
        if let Some(hit) = guard.get(&cache_key) {
            return Some(Arc::clone(hit));
        }
    }
    let (alb_img, pbr_img) = synthesize_char_pbr_pair(spec, src_rgba, sw, sh);
    let alb_data = TextureData::from_images(vec![alb_img])?;
    let pbr_data = TextureData::from_images(vec![pbr_img])?;
    let pair = Arc::new((alb_data, pbr_data));
    if let Ok(mut guard) = synthesis_cache().lock() {
        guard.insert(cache_key, Arc::clone(&pair));
    }
    Some(pair)
}

/// Registers an enhanced-albedo texture slot (and returns `(enh_albedo_slot, pbr_slot)`)
/// for a single installed texture slot in `scene`, reusing existing slots in the same level.
fn ensure_enhanced_slots(
    orig_tex_slot: usize,
    spec: &CharPbrSpec,
    scene: &mut LevelSceneData,
) -> Option<(usize, usize)> {
    let (orig_path, orig_transparent, orig_light, src_info) = {
        let t = scene.textures.get(orig_tex_slot)?;
        let src = if t.data.format == egui_wgpu::wgpu::TextureFormat::Rgba8Unorm {
            t.data
                .mips
                .first()
                .map(|m| (m.clone(), t.data.width as usize, t.data.height as usize))
        } else {
            None
        };
        (t.path.clone(), t.transparent, t.light, src?)
    };

    let enh_path = format!("enhanced/{}", orig_path);
    let pbr_path = format!("procedural_char_pbr/{}", spec.key);

    let existing_alb = scene.textures.iter().position(|t| t.path == enh_path);
    let existing_pbr = scene.textures.iter().position(|t| t.path == pbr_path);
    if let (Some(a), Some(p)) = (existing_alb, existing_pbr) {
        return Some((a, p));
    }

    let pair = get_or_synthesize_pair(spec, &orig_path, &src_info.0, src_info.1, src_info.2)?;

    let alb_slot = match existing_alb {
        Some(a) => a,
        None => {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: enh_path,
                source: None,
                data: pair.0.clone(),
                transparent: orig_transparent,
                light: orig_light,
            });
            slot
        }
    };
    let pbr_slot = match existing_pbr {
        Some(p) => p,
        None => {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: pbr_path,
                source: None,
                data: pair.1.clone(),
                transparent: false,
                light: false,
            });
            slot
        }
    };
    Some((alb_slot, pbr_slot))
}

/// Clones `orig_mat_idx` into a modern Character PBR material slot in `scene`, leaving
/// `orig_mat_idx` 100% untouched for Classic 2003 mode & A/B comparison.
///
/// Enhances `layers[0].texture` AND every `skin_textures` and `animation` frame slot
/// (using each skin's own [`CharPbrSpec`] when distinct, e.g. Standard vs Elite Hoodmonger!)
/// while preserving `layer0_op`, `cull`, `weighted`, `source`, and `sector_fog` so
/// opaque, alpha-cutout, and alpha-blended silhouettes all render identically!
pub fn register_char_pbr_material(
    orig_mat_idx: usize,
    spec: &CharPbrSpec,
    scene: &mut LevelSceneData,
) -> Option<usize> {
    let (layer0, orig_layer0_op, orig_cull, orig_weighted, orig_anim, orig_skins, orig_source, orig_fog) = {
        let orig = scene.materials.get(orig_mat_idx)?;
        if orig.layers.is_empty() || orig.additive || orig.reflective() || orig.modern.is_some() {
            return None;
        }
        let l0 = &orig.layers[0];
        if l0.sphere_map {
            return None;
        }
        (
            LayerData {
                texture: l0.texture,
                wrap: l0.wrap,
                scroll: l0.scroll,
                sphere_map: l0.sphere_map,
            },
            orig.layer0_op,
            orig.cull,
            orig.weighted,
            orig.animation.clone(),
            orig.skin_textures.clone(),
            orig.source,
            orig.sector_fog,
        )
    };

    let (enh_tex0_slot, pbr_slot) = ensure_enhanced_slots(layer0.texture, spec, scene)?;

    // Enhance every skin-swap texture (e.g. Hoodmonger Standard / Elite / Soldier)
    // and texture-animation frame (e.g. blinking eyes) using its own spec when available!
    let mut enh_skins = Vec::with_capacity(orig_skins.len());
    for &sk_slot in &orig_skins {
        let sk_spec = scene
            .textures
            .get(sk_slot)
            .and_then(|t| char_pbr_spec_for_texture(&t.path))
            .unwrap_or(*spec);
        let mapped = ensure_enhanced_slots(sk_slot, &sk_spec, scene)
            .map(|(a, _)| a)
            .unwrap_or(sk_slot);
        enh_skins.push(mapped);
    }
    let mut enh_anim = Vec::with_capacity(orig_anim.len());
    for &(an_slot, dur) in &orig_anim {
        let an_spec = scene
            .textures
            .get(an_slot)
            .and_then(|t| char_pbr_spec_for_texture(&t.path))
            .unwrap_or(*spec);
        let mapped = ensure_enhanced_slots(an_slot, &an_spec, scene)
            .map(|(a, _)| a)
            .unwrap_or(an_slot);
        enh_anim.push((mapped, dur));
    }

    // Deduplicate identical upgraded materials shared across multiple meshes in one level.
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.source == orig_source
            && m.layer0_op == orig_layer0_op
            && m.cull == orig_cull
            && m.weighted == orig_weighted
            && m.skin_textures == enh_skins
            && m.layers.len() == 2
            && m.layers[0].texture == enh_tex0_slot
            && m.layers[1].texture == pbr_slot
            && m.pbr_character().is_some()
    }) {
        return Some(existing);
    }

    let mut l0_upgraded = layer0;
    l0_upgraded.texture = enh_tex0_slot;
    let pbr_wrap = Wrap {
        repeat_u: l0_upgraded.wrap.repeat_u,
        repeat_v: l0_upgraded.wrap.repeat_v,
        mirror_u: l0_upgraded.wrap.mirror_u,
        mirror_v: l0_upgraded.wrap.mirror_v,
    };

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
        layer0_op: orig_layer0_op,
        operation: 0,
        additive: false,
        weighted: orig_weighted,
        cull: orig_cull,
        animation: enh_anim,
        skin_textures: enh_skins,
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 0.0, // installed-albedo PBR mode (preserves alpha cutouts & enables cloth sheen / glow tags!)
            normal_strength: spec.normal_strength,
            sss: spec.sss,
            sss_tint: spec.sss_tint,
            fur: spec.fur,
        })),
        receives_shadow: false,
        source: orig_source,
        sector_fog: orig_fog,
        glitch_wall: false,
    });
    Some(mat_idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_pbr_covers_all_companions_hoodlums_creatures_and_bosses() {
        let required = [
            // Companions, Fairies, Teensies & Gumsi
            "charact/globox.gf",
            "charact/globox_eyes.gf",
            "charact/murfy.gf",
            "charact/darklumchief_01.gf",
            "charact/ludivine.gf",
            "charact/luisanes.gf",
            "charact/fairylum.gf",
            "charact/tdoc_gestapo.gf",
            "charact/tdoc_beatnik.gf",
            "charact/tdoc_zen.gf",
            "charact/teenmin.gf",
            "charact/teenmout.gf",
            "charact/teensi_forest.gf",
            "charact/skate_guard.gf",
            "charact/gum_head.gf",
            "charact/gum_crown.gf",
            // All Hoodlums
            "charact/cagsniper.gf",
            "charact/cagsniper_elite.gf",
            "charact/cagsniper2.gf",
            "charact/cagsniperl15.gf",
            "charact/cagbaffe.gf",
            "charact/cagbaffe_baffe.gf",
            "charact/cagartilleur.gf",
            "charact/echasses.gf",
            "charact/cagoustic01.gf",
            "charact/cagoustic02.gf",
            "charact/cagsorcier.gf",
            "charact/bouclius_body.gf",
            "charact/bouclius_shield.gf",
            "charact/hrolkbody.gf",
            "charact/hrolkhelmet.gf",
            "charact/caggarde_bodymul.gf",
            "charact/cagflap_body.gf",
            "charact/cagflap_wing.gf",
            "charact/cagoufiole.gf",
            // Knaaren, Creatures & All Bosses
            "charact/knaaren01.gf",
            "charact/muddy.gf",
            "charact/ninjacrab.gf",
            "charact/piranha.gf",
            "charact/toad.gf",
            "charact/tortue.gf",
            "charact/bat_body.gf",
            "charact/verdule.gf",
            "charact/ugly_body.gf",
            "charact/beg_cauldronheadmember.gf",
            "charact/beg_clothing.gf",
            "charact/razoff_body.gf",
            "charact/razoff_hat.gf",
            "charact/razoff_gun.gf",
            "charact/masterperso.gf",
            "charact/masterportic.gf",
            "charact/celoche01.gf",
            "charact/celoche03.gf",
            "charact/bossfly_body.gf",
            "charact/xowar01.gf",
            "charact/ref_body.gf",
            "charact/ref_head.gf",
            "charact/reflux2_headmember.gf",
            "charact/reflux_blob.gf",
        ];
        for tex in required {
            assert!(
                char_pbr_spec_for_texture(tex).is_some(),
                "expected Character PBR spec for {tex}"
            );
        }
        // Globox eyes must stay mirror-smooth (roughness ~0.08), skin satin-matte (never slimy!),
        // and hands masked cleanly to 0 detail.
        let gspec = char_pbr_spec_for_texture("charact/globox.gf").unwrap();
        let eye = (gspec.classify)(0.273, 0.055, [0.95, 0.95, 0.95], 1.0);
        assert_eq!(eye.kind, MatKind::EyeGloss);
        assert_eq!(eye.sobel, 0.0);
        let hand_fn = gspec.vertex_detail_scale.expect("Globox hand scale mask");
        assert!(hand_fn(glam::Vec3::new(0.0, 0.0, 0.0)) > 0.99);
        assert!(hand_fn(glam::Vec3::new(1.95, 0.0, 0.0)) < 0.01);

        // André must have 3D fur shells enabled on body while eye stays smooth EyeGloss (fur-free!).
        let aspec = char_pbr_spec_for_texture("charact/darklumchief_01.gf").unwrap();
        assert!(aspec.fur.is_some());
        assert_eq!((aspec.classify)(0.30, 0.30, [0.90, 0.90, 0.70], 1.0).kind, MatKind::EyeGloss);
        assert_eq!((aspec.classify)(0.80, 0.50, [0.05, 0.07, 0.14], 1.0).kind, MatKind::FurCoat);
    }

    #[test]
    fn gpu_render_char_pbr_lineup() {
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
            label: Some("char_pbr_lineup_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("CHAR_PBR_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1280, 720) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("char_pbr_target"),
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

        // Every major character, Hoodlum, creature & boss bay in Dev Playground must be BuiltIn upgraded!
        let upgraded_total = data
            .dev_showcase
            .iter()
            .filter(|i| i.status == super::super::dev_playground::UpgradeStatus::BuiltIn)
            .count();
        assert!(
            upgraded_total >= 60,
            "expected >= 60 Dev Playground bays upgraded after full character/enemy PBR pass, got {upgraded_total}/{}",
            data.dev_showcase.len()
        );
        for title in [
            "Globox",
            "Murfy",
            "André (Dark Lum Chief)",
            "Hoodmonger (Standard)",
            "Hoodmonger Officer (Elite)",
            "Hoodmonger Soldier",
            "Hoodmonger (Leptys L15)",
            "Slapdash (Hoodblaster)",
            "Hoodboom (Artilleur)",
            "Hoodstyler (Hoodstormer)",
            "Hoodsorcerer",
            "Knaaren Warrior",
            "Grim Keeper (Bouclius)",
            "Heckler (Hoodlock)",
            "Muddibog",
            "Bégoniax",
            "Count Razoff",
            "Master Kaag",
            "Céloche",
            "Reflux (Knaaren Champion)",
            "Reflux (Leptys Final — Tower)",
            "Xowar (Secret Monster)",
        ] {
            let bay = data
                .dev_showcase
                .iter()
                .find(|i| i.title == title)
                .unwrap_or_else(|| panic!("missing bay {title}"));
            assert_eq!(
                bay.status,
                super::super::dev_playground::UpgradeStatus::BuiltIn,
                "bay {title:?} must be BuiltIn upgraded via char_pbr"
            );
        }

        let showcase = data.dev_showcase.clone();
        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let make_cam = |eye: Vec3, tgt: Vec3| -> super::super::FlyCamera {
            let d = (tgt - eye).normalize();
            super::super::FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };

        let render_bay = |renderer: &mut super::super::Renderer,
                          scene: &mut super::super::LevelScene,
                          title: &str,
                          yaw_off: Vec3,
                          updated: bool,
                          fname: &str| {
            let Some(bay) = showcase.iter().find(|i| i.title == title) else {
                return;
            };
            let eye = if yaw_off == Vec3::ZERO { bay.inspect_eye } else { bay.focus + yaw_off };
            let cam = make_cam(eye, bay.focus);
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, &cam, false);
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
            let mut cmds = renderer.draw(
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
            cmds.push(enc.finish());
            queue.submit(cmds);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());

            if let Some(out_dir) = &preview_dir {
                let _ = std::fs::create_dir_all(out_dir);
                let bpr = (size.0 * 4).div_ceil(256) * 256;
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("char_pbr_readback"),
                    size: (bpr * size.1) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let mut cp = device.create_command_encoder(&Default::default());
                cp.copy_texture_to_buffer(
                    tex.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(size.1) },
                    },
                    wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                );
                queue.submit([cp.finish()]);
                let slice = buf.slice(..);
                slice.map_async(wgpu::MapMode::Read, |_| {});
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
                let mapped = slice.get_mapped_range().expect("map readback buffer");
                let mut rgba = Vec::with_capacity((size.0 * size.1 * 4) as usize);
                for row in 0..size.1 as usize {
                    let s = row * bpr as usize;
                    rgba.extend_from_slice(&mapped[s..s + (size.0 * 4) as usize]);
                }
                drop(mapped);
                buf.unmap();
                let path = out_dir.join(fname);
                let file = std::fs::File::create(&path).expect("create preview PNG");
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
            }
        };

        if preview_dir.is_some() {
            render_bay(&mut renderer, &mut scene, "Globox", Vec3::new(-1.35, -3.1, 0.35), true, "01_globox_pbr.png");
            render_bay(&mut renderer, &mut scene, "Globox", Vec3::new(-1.35, -3.1, 0.35), false, "01_globox_orig.png");
            render_bay(&mut renderer, &mut scene, "Murfy", Vec3::new(-0.9, -2.0, 0.25), true, "02_murfy_pbr.png");
            render_bay(&mut renderer, &mut scene, "André (Dark Lum Chief)", Vec3::new(-0.85, -1.85, 0.20), true, "03_andre_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodmonger (Standard)", Vec3::new(-1.05, -2.55, 0.30), true, "04_hoodmonger_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodmonger Officer (Elite)", Vec3::new(-1.05, -2.55, 0.30), true, "05_hoodmonger_elite_pbr.png");
            render_bay(&mut renderer, &mut scene, "Slapdash (Hoodblaster)", Vec3::new(-0.95, -2.35, 0.25), true, "06_slapdash_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodsorcerer", Vec3::new(-1.05, -2.55, 0.30), true, "07_hoodsorcerer_pbr.png");
            render_bay(&mut renderer, &mut scene, "Heckler (Hoodlock)", Vec3::new(1.55, -4.65, 0.55), true, "08_heckler_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodoctor / Grenadier Carrier", Vec3::new(-1.10, -2.65, 0.30), true, "09_hoodoctor_pbr.png");
            render_bay(&mut renderer, &mut scene, "Knaaren Warrior", Vec3::new(-1.85, -4.85, 0.65), true, "10_knaaren_pbr.png");
            render_bay(&mut renderer, &mut scene, "Muddibog", Vec3::new(-1.10, -2.55, 0.30), true, "11_muddibog_pbr.png");
            render_bay(&mut renderer, &mut scene, "Bégoniax", Vec3::new(-1.35, -3.45, 0.45), true, "12_begoniax_pbr.png");
            render_bay(&mut renderer, &mut scene, "Count Razoff", Vec3::new(-1.65, -3.95, 0.45), true, "13_razoff_pbr.png");
            render_bay(&mut renderer, &mut scene, "Reflux (Knaaren Champion)", Vec3::new(-2.45, -6.45, 1.05), true, "14_reflux_arena_pbr.png");
            render_bay(&mut renderer, &mut scene, "Céloche", Vec3::ZERO, true, "15_celoche_pbr.png");
        } else {
            render_bay(&mut renderer, &mut scene, "Globox", Vec3::new(-1.35, -3.1, 0.35), true, "smoke.png");
            render_bay(&mut renderer, &mut scene, "André (Dark Lum Chief)", Vec3::new(-0.85, -1.85, 0.20), true, "smoke2.png");
            render_bay(&mut renderer, &mut scene, "Heckler (Hoodlock)", Vec3::new(-1.45, -3.25, 0.35), true, "smoke3.png");
        }
    }
}
