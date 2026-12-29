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
pub const CHAR_PBR_HI_SIZE: u32 = 1024;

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
    /// Interlocking hammered steel chainmail rings with dark link occlusion (Spinneroo).
    Chainmail,
    /// Hammered antique brass, bronze, copper & 24k gold trim, goggles & sceptres.
    MetalBrassGold,
    /// Hand-hewn rough wood grain (Slapdash paddle, Hoodboom stilts, Grim Keeper shield).
    WoodHewn,
    /// Organic semi-glossy chitin shell or fish scales (Turtle, Piranha, Bayou Fish, Water Bug).
    ChitinShell,
    /// Wet calcified crustacean carapace (Ninja Crab): micro-pitted speckled shell relief,
    /// glossy wet clearcoat (`roughness 0.18..0.28`) on shell crests, matte `0.62` in joint
    /// creases, and subtle marine pearlescent rim sheen.
    CrabChitin,
    /// Glossy overlapping bird/crow feather plumage (`Zozio`): directional V-barbed feather
    /// micro-normals with matte under-plumage roughness (`0.84..0.90`) driving 3D shell feather fur.
    FeatherPlumage,
    /// Directional shaggy fur normals (roughness ~0.90; drives roughness-masked 3D shell fur).
    FurCoat,
    /// Directional silky hair, dreadlock, mane or feather strands.
    HairStrands,
    /// Mirror-smooth wet cornea, pupil, glass lens or gem (strictly flat normal, roughness 0.06).
    EyeGloss,
    /// Rounded enamel teeth, claws, beaks & damp inner mouth/tongue.
    TeethMouth,
    /// HDR self-emissive glowing eyes, runes, fairy light & gauges (roughness=0.01 tag).
    EmissiveGlow,
    /// Frosted faceted ice / glowing crystal (Frozen Globox, Reflux crystals, Padlock gem).
    IceCrystal,
    /// Compacted crystalline snow with fine frost micro-facets (Giant Rolling Snowball).
    SnowPacked,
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

/// Returns the subdivision topology profile (`Organic` vs `HardSurface`) for a character,
/// enemy, creature, or contraption texture path (lowercased).
///
/// Hard-surface mechanical assets keep `90°` corners and flat end-caps razor crisp while
/// still smoothing 6/8/12-sided cylindrical/spherical hulls and domes into true rounds.
pub fn subdiv_profile_for_texture(tex_path: &str) -> super::hero_subdiv::SubdivProfile {
    use super::hero_subdiv::SubdivProfile::{HardSurface, Organic};
    match tex_path {
        "charact/celoche01.gf"
        | "charact/celoche02.gf"
        | "charact/celoche03.gf"
        | "charact/celoche04.gf"
        | "charact/masterportic.gf"
        | "charact/hrolkhelmet.gf"
        | "charact/bossfly_body.gf"
        | "charact/bossfly_propeller.gf"
        | "charact/razorfly01.gf"
        | "charact/razorfly02.gf"
        | "charact/razorfly_gun.gf"
        | "charact/shuttle01.gf"
        | "charact/razoff_gun.gf"
        | "charact/raz_ball.gf"
        | "charact/raz_mine.gf"
        | "charact/raz_padlock.gf"
        | "charact/cagoustic02.gf"
        | "charact/bouclius_shield.gf"
        | "charact/echasses.gf"
        | "charact/cagbaffe_baffe.gf"
        | "charact/railsurf.gf"
        | "charact/gong.gf"
        | "charact/grapmachine.gf"
        | "charact/plum_machine.gf"
        | "charact/beg_chair.gf"
        | "charact/booklet.gf"
        | "charact/cagsniper_card.gf"
        | "charact/skate_guard.gf"
        | "charact/gum_crown.gf"
        | "charact/sceptre.gf"
        | "charact/ref_sceptre.gf"
        | "charact/warny.gf"
        | "charact/iceglob.gf" => HardSurface,
        _ => Organic,
    }
}

/// Identifies the active character texture layer on `mat` for `char_pbr`:
/// returns `Some((layer_idx, is_chrome_overlay, tex_path))`.
///
/// Normally `layer_idx == 0` (`is_chrome_overlay == false`). For multi-layer
/// sphere-mapped chrome + alpha-masked armor characters (such as **Hoodlum Spinneroo**
/// `sfx/reflet_chrome01.gf + charact/caggarde_bodymul.gf`), returns `layer_idx == 1`
/// with `is_chrome_overlay == true` so the texture's alpha chrome-mask drives physical
/// PBR metallic sheen while keeping the upgraded material 100% opaque!
pub fn char_pbr_target_layer<'a>(
    mat: &MaterialData,
    textures: &'a [TextureSlot],
) -> Option<(usize, bool, &'a str)> {
    // Allow bespoke Character PBR specs to upgrade character meshes that only picked up a
    // generic world `Surface` look (e.g. `mountain/snowball.gf`), while leaving dedicated
    // shader modes (`Water`, `Crystal`, `Bubble`, `LiquidGlass`, `RuneShield`, `InsectWing`, etc.) intact.
    let blocked_modern = mat.modern.is_some_and(|m| !matches!(m, ModernLook::Surface(_)));
    if mat.layers.is_empty() || mat.additive || mat.reflective() || blocked_modern {
        return None;
    }
    if mat.layers[0].sphere_map {
        if mat.layers.len() >= 2 && !mat.layers[1].sphere_map {
            let p = textures.get(mat.layers[1].texture)?.path.as_str();
            return Some((1, true, p));
        }
        return None;
    }
    let p = textures.get(mat.layers[0].texture)?.path.as_str();
    Some((0, false, p))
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

/// Evaluates ultra-detailed procedural micro-surface properties for `kind` at `(u, v)`:
/// returns `(nx, ny, metallic, roughness, albedo_mul, warm_rust_mix)`.
/// Note: `emissive_glow` encodes `roughness = 0.01`, `metallic = intensity` per `level.wgsl`!
#[inline]
fn eval_surface_material(kind: MatKind, u: f32, v: f32, intensity: f32, base_luma: f32) -> (f32, f32, f32, f32, f32, f32) {
    let s = intensity.clamp(0.0, 1.5);
    match kind {
        MatKind::EyeGloss => (0.0, 0.0, 0.0, 0.06, 1.0, 0.0),

        MatKind::EmissiveGlow => (0.0, 0.0, intensity.clamp(0.32, 1.0), 0.01, 1.08, 0.0),

        MatKind::TeethMouth => {
            let (stria, dx, dy) = value_noise_grad(u * 68.0, v * 22.0);
            (dx * 0.07 * s, dy * 0.05 * s, 0.0, (0.18 + (stria - 0.5) * 0.06).clamp(0.14, 0.26), 1.0 + (stria - 0.5) * 0.02, 0.0)
        }

        MatKind::SkinSoft => {
            // Dual-scale silky storybook dermal pores + delicate tension lines + micro-roughness variation.
            let (n1, dx1, dy1) = fbm2_grad(u * 48.0, v * 48.0);
            let (pore, dx2, dy2, _) = voronoi_dome_grad(u * 155.0, v * 155.0, 0.80);
            let (_, lx, ly) = value_noise_grad(u * 26.0 + n1 * 0.6, v * 82.0);
            let nx = (dx1 * 0.055 + dx2 * 0.042 + lx * 0.025) * s;
            let ny = (dy1 * 0.055 + dy2 * 0.042 + ly * 0.025) * s;
            let rough = (0.49 + (1.0 - pore) * 0.06 + (n1 - 0.5) * 0.08).clamp(0.42, 0.62);
            let alb = 0.986 + pore * 0.020 + (n1 - 0.5) * 0.032;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::SkinAmphibian => {
            // Dual-scale organic amphibian pebble-scales: smooth primary tubercles + micro-pebble grain;
            // gentle satin crowns (`rough ~0.46`) + matte grooves (`rough ~0.72`) — NEVER slimy or mosaic!
            let (w1, _, _) = value_noise_grad(u * 14.0, v * 14.0);
            let wu = u * 64.0 + (w1 - 0.5) * 0.85;
            let wv = v * 64.0 + (w1 - 0.5) * 0.85;
            let (dome, dx1, dy1, cid) = voronoi_dome_grad(wu, wv, 0.74);
            let (micro, dx2, dy2, _) = voronoi_dome_grad(u * 165.0 + 3.1, v * 165.0 + 5.7, 0.78);
            let (n_soft, sdx, sdy) = value_noise_grad(u * 22.0 + 3.0, v * 22.0 + 5.0);
            let nx = (dx1 * 0.115 + dx2 * 0.045 + sdx * 0.035) * s;
            let ny = (dy1 * 0.115 + dy2 * 0.045 + sdy * 0.035) * s;
            let crown = smoothstep(0.28, 0.85, dome);
            let rough = (0.71 - crown * 0.22 - micro * 0.04 + (n_soft - 0.5) * 0.05).clamp(0.45, 0.76);
            let alb = 0.976 + crown * 0.036 + (micro - 0.5) * 0.016 + (cid - 0.5) * 0.022;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::SkinDesertHide => {
            // Sun-baked weathered Knaaren/Reflux desert hide: dry matte polygonal dermal plates +
            // anisotropic flexural wrinkle creases + dusty matte crevices (never shiny plastic!).
            let (warp, _, _) = fbm2_grad(u * 16.0, v * 16.0);
            let (plate, dx1, dy1, cid) = voronoi_dome_grad(u * 78.0 + warp * 0.9, v * 78.0 - warp * 0.7, 0.84);
            let (crease, dx2, dy2) = fbm2_grad(u * 30.0 + warp * 1.6, v * 76.0);
            let (fine, dx3, dy3) = value_noise_grad(u * 150.0, v * 150.0);
            let nx = (dx1 * 0.11 + dx2 * 0.10 + dx3 * 0.04) * s;
            let ny = (dy1 * 0.11 + dy2 * 0.10 + dy3 * 0.04) * s;
            let rough = (0.72 + (1.0 - plate) * 0.10 + (crease - 0.5) * 0.08 + (fine - 0.5) * 0.04).clamp(0.65, 0.88);
            let alb = 0.955 + plate * 0.052 + (crease - 0.5) * 0.048 + (cid - 0.5) * 0.028;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::SkinWarty => {
            // Bumpy swamp-witch / toad skin: uneven rounded pustules + porous damp dermis.
            let (wart, dx1, dy1, cid) = voronoi_dome_grad(u * 44.0, v * 44.0, 0.86);
            let (pore, dx2, dy2, _) = voronoi_dome_grad(u * 130.0 + 7.2, v * 130.0 + 2.9, 0.80);
            let (mottle, dx3, dy3) = fbm2_grad(u * 26.0, v * 26.0);
            let nx = (dx1 * 0.15 + dx2 * 0.055 + dx3 * 0.05) * s;
            let ny = (dy1 * 0.15 + dy2 * 0.055 + dy3 * 0.05) * s;
            let rough = (0.50 + (1.0 - wart) * 0.19 + (1.0 - pore) * 0.05 + (mottle - 0.5) * 0.07).clamp(0.42, 0.78);
            let alb = 0.955 + wart * 0.062 + (cid - 0.5) * 0.032 + (mottle - 0.5) * 0.040;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::BurlapCloth => {
            // Authentic hand-loomed rustic linen / Hoodlum sackcloth: fine alternating over/under
            // plain-weave warp & weft threads with organic warp drift, per-yarn thickness slubs,
            // subtle weave-crossing micro-AO shadows, stray fuzzy lint, and soft cloth fold creasing!
            let (wu, _, _) = fbm2_grad(u * 9.0, v * 9.0);
            let (wv, _, _) = fbm2_grad(u * 9.0 + 19.1, v * 9.0 + 7.7);
            let freq = 285.0;
            let uu = u * freq + (wu - 0.5) * 2.1;
            let vv = v * freq + (wv - 0.5) * 2.1;
            let iu = uu.floor() as i32;
            let iv = vv.floor() as i32;
            let fu = uu - iu as f32; // 0..1 across warp cell
            let fv = vv - iv as f32; // 0..1 across weft cell
            let warp_over = ((iu ^ iv) & 1) == 0;

            // Per-yarn natural organic dye & thickness slub variation along each individual thread.
            let slub_u = 0.88 + 0.24 * hash2(iu, 13);
            let slub_v = 0.88 + 0.24 * hash2(37, iv);

            // Cross-section dome across the visible thread (`sin(pi * f)`) + gentle arch along it.
            let pi = std::f32::consts::PI;
            let (hu, du_t, dv_t, slub) = if warp_over {
                let s_cross = (fv * pi).sin();
                let c_cross = (fv * pi).cos();
                let s_along = 0.72 + 0.28 * (fu * pi).sin();
                let c_along = 0.28 * (fu * pi).cos();
                (s_cross * s_along, s_cross * c_along, c_cross * s_along, slub_v)
            } else {
                let s_cross = (fu * pi).sin();
                let c_cross = (fu * pi).cos();
                let s_along = 0.72 + 0.28 * (fv * pi).sin();
                let c_along = 0.28 * (fv * pi).cos();
                (s_cross * s_along, c_cross * s_along, s_cross * c_along, slub_u)
            };

            // Soft fabric fold creases + subtle stray fuzzy fibers.
            let (fold, fdx, fdy) = fbm2_grad(u * 18.0, v * 18.0);
            let (lint, ldx, ldy) = value_noise_grad(u * 110.0, v * 110.0);
            let nx = (du_t * 0.085 + fdx * 0.085 + ldx * 0.035) * s;
            let ny = (dv_t * 0.085 + fdy * 0.085 + ldy * 0.035) * s;
            let rough = (0.83 + (1.0 - hu) * 0.08 + (fold - 0.5) * 0.05 + (lint - 0.5) * 0.03).clamp(0.79, 0.95);
            // Weave micro-AO darkens tiny thread gaps while thread tops catch warm diffuse light!
            let alb = (0.962 + hu * 0.052) * (0.97 + 0.03 * slub) + (fold - 0.5) * 0.042;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::Stitching => {
            // Plump twisted multi-ply hemp cord thread with recessed needle-hole edge AO!
            let freq = 215.0 * std::f32::consts::TAU;
            let ph = u * freq + v * freq * 0.85;
            let twist = ph.sin();
            let dtwist = ph.cos();
            let (fib, dx, dy) = fbm2_grad(u * 52.0, v * 52.0);
            let nx = (dtwist * 0.26 + dx * 0.11) * s;
            let ny = (dtwist * 0.22 + dy * 0.11) * s;
            let rough = (0.80 + (1.0 - (twist * 0.5 + 0.5)) * 0.09 + (fib - 0.5) * 0.06).clamp(0.74, 0.93);
            let alb = 0.965 + twist * 0.052 + (fib - 0.5) * 0.04;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::VelvetCloth => {
            // Fine 2×2 royal diagonal twill / plush velvet pile with velvety nap micro-clusters!
            let (warp, _, _) = value_noise_grad(u * 12.0, v * 12.0);
            let diag = (u * 290.0 + v * 290.0 + warp * 1.4) * std::f32::consts::TAU;
            let cross = (u * 290.0 - v * 290.0) * std::f32::consts::TAU;
            let (nap, ndx, ndy) = fbm2_grad(u * 34.0, v * 34.0);
            let (pile, pdx, pdy) = value_noise_grad(u * 155.0, v * 155.0);
            let nx = (diag.cos() * 0.055 + cross.cos() * 0.025 + ndx * 0.072 + pdx * 0.030) * s;
            let ny = (diag.cos() * 0.055 - cross.cos() * 0.025 + ndy * 0.072 + pdy * 0.030) * s;
            let rough = (0.83 + (nap - 0.5) * 0.075 + (pile - 0.5) * 0.04).clamp(0.77, 0.94);
            let alb = 0.974 + diag.sin() * 0.016 + (nap - 0.5) * 0.042;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::Leather => {
            // Full-grain pebble-hide leather + flexural stress creases + worn rubbed-edge burnishing!
            let (pebble, dx1, dy1, cid) = voronoi_dome_grad(u * 138.0, v * 138.0, 0.84);
            let (crease, dx2, dy2) = fbm2_grad(u * 24.0, v * 54.0);
            let (wear, _, _) = fbm2_grad(u * 12.0 + 7.3, v * 12.0 + 15.1);
            let nx = (dx1 * 0.105 + dx2 * 0.095) * s;
            let ny = (dy1 * 0.105 + dy2 * 0.095) * s;
            let burnish = smoothstep(0.45, 0.80, wear);
            let rough = (0.54 + (1.0 - pebble) * 0.12 - burnish * 0.14 + (crease - 0.5) * 0.08).clamp(0.36, 0.72);
            let alb = 0.955 + pebble * 0.042 + burnish * 0.045 + (cid - 0.5) * 0.025 + (crease - 0.5) * 0.045;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::MetalIron => {
            // Hand-forged brushed weathered iron/steel: fine directional brush grain + subtle
            // micro-scratches + localized oxidized rust/soot in dark crevices & recesses!
            // Dark painted bolt-holes & vent slits (`base_luma < 0.20`) drop metallic cleanly so
            // holes read as deep shadowed cavities instead of bright chrome blobs!
            let (forged, udx, udy) = fbm2_grad(u * 20.0, v * 20.0);
            let (brush, bdx, bdy) = fbm2_grad(u * 26.0, v * 185.0);
            let (scratch, sdx, sdy) = value_noise_grad(u * 165.0 + v * 35.0, v * 18.0);
            let (patina, pdx, pdy) = fbm2_grad(u * 15.0 + 31.4, v * 15.0 + 17.2);
            let hole_mask = smoothstep(0.06, 0.24, base_luma);
            let rust = smoothstep(0.58, 0.82, patina + (1.0 - base_luma) * 0.14);
            let scratch_edge = smoothstep(0.84, 0.96, scratch);
            let nx = (udx * 0.045 + bdx * 0.045 + sdx * 0.065 * scratch_edge + pdx * 0.11 * rust) * s * hole_mask;
            let ny = (udy * 0.045 + bdy * 0.11 + sdy * 0.065 * scratch_edge + pdy * 0.11 * rust) * s * hole_mask;
            let met = ((0.86 - rust * 0.62) * hole_mask).clamp(0.10, 0.90);
            let rough = (0.32 + (forged - 0.5) * 0.07 + (brush - 0.5) * 0.08 + rust * 0.44 - scratch_edge * 0.08 + (1.0 - hole_mask) * 0.46)
                .clamp(0.24, 0.88);
            let alb = 0.96 + (brush - 0.5) * 0.065 + scratch_edge * 0.055 - rust * 0.10;
            (nx, ny, met, rough, alb, rust * 0.28 * hole_mask)
        }

        MatKind::Chainmail => {
            // Forged steel chainmail (Hoodlum Spinneroo): follows Ubisoft's hand-painted ring
            // artwork via `base_luma` + high-pass relief (avoiding double-grid moiré!) so dark
            // inner gaps between links stay matte shadowed cavities while bright painted steel
            // ring crowns gleam with brushed hammered steel metallic luster!
            let ring_crown = smoothstep(0.16, 0.56, base_luma);
            let (brush, bdx, bdy) = fbm2_grad(u * 145.0, v * 145.0);
            let (hammer, hdx, hdy, _) = voronoi_dome_grad(u * 210.0, v * 210.0, 0.72);
            let (wear, wdx, wdy) = fbm2_grad(u * 24.0, v * 24.0);
            let nx = (bdx * 0.065 + hdx * 0.070 + wdx * 0.045) * s * (0.30 + 0.70 * ring_crown);
            let ny = (bdy * 0.065 + hdy * 0.070 + wdy * 0.045) * s * (0.30 + 0.70 * ring_crown);
            let met = (0.24 + ring_crown * 0.66).clamp(0.22, 0.90);
            let rough = (0.76 - ring_crown * 0.50 + (wear - 0.5) * 0.07 + (brush - 0.5) * 0.05).clamp(0.24, 0.80);
            let alb = 0.94 + ring_crown * 0.07 + (hammer - 0.5) * 0.03 + (wear - 0.5) * 0.05;
            (nx, ny, met, rough, alb, (1.0 - ring_crown) * 0.14)
        }

        MatKind::MetalBrassGold => {
            // Satin antique planished copper, bronze, brass & 24k gold: subtle broad hand-planished
            // shimmer + fine brushed polish streaks + warm crevice tarnish (never molten chrome!).
            let (planish, pdx, pdy) = fbm2_grad(u * 18.0, v * 18.0);
            let (brush, bdx, bdy) = fbm2_grad(u * 155.0, v * 28.0);
            let (tarnish, tdx, tdy) = fbm2_grad(u * 16.0 + 9.2, v * 16.0 + 23.8);
            let hole_mask = smoothstep(0.05, 0.20, base_luma);
            let tarn = smoothstep(0.60, 0.85, tarnish + (1.0 - base_luma) * 0.12);
            let nx = (pdx * 0.042 + bdx * 0.082 + tdx * 0.055 * tarn) * s * hole_mask;
            let ny = (pdy * 0.042 + bdy * 0.036 + tdy * 0.055 * tarn) * s * hole_mask;
            let met = ((0.84 - tarn * 0.34) * hole_mask).clamp(0.18, 0.92);
            let rough = (0.29 + (planish - 0.5) * 0.06 + (brush - 0.5) * 0.06 + tarn * 0.32 + (1.0 - hole_mask) * 0.45)
                .clamp(0.22, 0.78);
            let alb = 0.975 + (brush - 0.5) * 0.055 - tarn * 0.08;
            (nx, ny, met, rough, alb, tarn * 0.12 * hole_mask)
        }

        MatKind::WoodHewn => {
            // Deep cathedral growth-ring wood grain + fine longitudinal wood splinters & vessel pores.
            let (warp, _, _) = fbm2_grad(u * 6.5, v * 14.0);
            let (grain, gdx, gdy) = fbm2_grad(u * 105.0 + warp * 5.6, v * 14.0);
            let (splint, sdx, sdy) = value_noise_grad(u * 210.0 + warp * 3.0, v * 28.0);
            let r_arg = (u * 28.0 + warp * 4.2) * std::f32::consts::TAU;
            let rings = r_arg.sin();
            let drings = r_arg.cos();
            let nx = (gdx * 0.22 + sdx * 0.09 + drings * 0.14) * s;
            let ny = (gdy * 0.08 + sdy * 0.04) * s;
            let rough = (0.65 + (grain - 0.5) * 0.16 + (splint - 0.5) * 0.07 - rings * 0.05).clamp(0.48, 0.86);
            let alb = 0.93 + grain * 0.11 + (splint - 0.5) * 0.05 + rings * 0.035;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::ChitinShell => {
            // Overlapping scalloped pearlescent carapace / fish scales + micro-scratches.
            // `metallic = 0.09` activates subtle thin-film iridescence in `level.wgsl`!
            let row = (v * 68.0).floor() as i32;
            let u_stagger = u * 58.0 + if (row & 1) == 0 { 0.0 } else { 0.5 };
            let (dome, dx1, dy1, cid) = voronoi_dome_grad(u_stagger, v * 68.0, 0.45);
            let (mottle, dx2, dy2) = fbm2_grad(u * 20.0, v * 20.0);
            let nx = (dx1 * 0.18 + dx2 * 0.065) * s;
            let ny = (dy1 * 0.18 + dy2 * 0.065) * s;
            let rough = (0.28 + (1.0 - dome) * 0.17 + (mottle - 0.5) * 0.07).clamp(0.20, 0.50);
            let alb = 0.955 + dome * 0.065 + (cid - 0.5) * 0.025;
            (nx, ny, 0.09, rough, alb, 0.0)
        }

        MatKind::CrabChitin => {
            // Wet calcified crustacean crab carapace (Bay #89 Ninja Crab):
            // micro-pitted speckled shell relief, glossy wet clearcoat (`roughness 0.18..0.28`)
            // on raised shell crests, smoothly dropping to matte `0.58..0.64` in dark joint creases!
            let (pit, dx1, dy1, cid) = voronoi_dome_grad(u * 112.0, v * 112.0, 0.84);
            let (calc, dx2, dy2, cid2) = voronoi_dome_grad(u * 48.0 + 4.1, v * 48.0 + 9.7, 0.78);
            let (mottle, dx3, dy3) = fbm2_grad(u * 24.0, v * 24.0);
            let crest = smoothstep(0.16, 0.48, base_luma);
            let nx = (dx1 * 0.11 + dx2 * 0.085 + dx3 * 0.045) * s * (0.40 + 0.60 * crest);
            let ny = (dy1 * 0.11 + dy2 * 0.085 + dy3 * 0.045) * s * (0.40 + 0.60 * crest);
            let rough = (0.62 - crest * 0.40 + (1.0 - pit) * 0.06 + (mottle - 0.5) * 0.05).clamp(0.18, 0.64);
            // `metallic = 0.105` on shell crests triggers wet chitin clearcoat + marine rim sheen!
            let met = 0.105 * crest;
            let speckle = smoothstep(0.76, 0.96, cid2) * 0.06;
            let alb = 0.945 + calc * 0.055 + pit * 0.030 + speckle + (cid - 0.5) * 0.025;
            (nx, ny, met, rough, alb, 0.0)
        }

        MatKind::FeatherPlumage => {
            // Glossy overlapping crow/bird plumage (Bay #97 Zozio):
            // overlapping scalloped feather silhouettes + V-barbed rachis/barbule normals,
            // with matte root roughness (`0.84..0.90`) driving 3D GPU shell feather-fur!
            let row = (v * 52.0).floor() as i32;
            let u_st = u * 44.0 + if (row & 1) == 0 { 0.0 } else { 0.5 };
            let (plume, dx1, dy1, cid) = voronoi_dome_grad(u_st, v * 52.0, 0.36);
            let (barb, dx2, dy2) = fbm2_grad(u * 180.0 + v * 48.0, v * 28.0);
            let nx = (dx1 * 0.22 + dx2 * 0.18) * s;
            let ny = (dy1 * 0.20 + dy2 * 0.09) * s;
            let rough = (0.86 + (1.0 - plume) * 0.05 + (barb - 0.5) * 0.04).clamp(0.81, 0.93);
            let alb = 0.93 + plume * 0.09 + (barb - 0.5) * 0.05 + (cid - 0.5) * 0.03;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::FurCoat => {
            // Multi-scale combed shaggy hair clumping + individual hair strand micro-grooves
            // + high roughness (`0.86..0.95`) driving roughness-masked 3D GPU shell fur!
            let (warp, _, _) = fbm2_grad(u * 12.0, v * 12.0);
            let (strand, dx1, dy1) = fbm2_grad(u * 165.0 + warp * 3.4, v * 26.0);
            let (clump, dx2, dy2) = fbm2_grad(u * 52.0, v * 16.0);
            let nx = (dx1 * 0.30 + dx2 * 0.16) * s;
            let ny = (dy1 * 0.10 + dy2 * 0.08) * s;
            let rough = (0.89 + (strand - 0.5) * 0.06).clamp(0.84, 0.96);
            let alb = 0.91 + strand * 0.14 + (clump - 0.5) * 0.07;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::HairStrands => {
            // Silky combed hair / crow feather barbules with crisp longitudinal grooves + sheen.
            let (warp, _, _) = value_noise_grad(u * 10.0, v * 10.0);
            let (strand, dx1, dy1) = fbm2_grad(u * 155.0 + warp * 2.8, v * 20.0);
            let (fine, dx2, dy2) = value_noise_grad(u * 240.0 + warp * 2.0, v * 30.0);
            let nx = (dx1 * 0.22 + dx2 * 0.09) * s;
            let ny = (dy1 * 0.08 + dy2 * 0.04) * s;
            let rough = (0.43 + (strand - 0.5) * 0.12).clamp(0.34, 0.58);
            let alb = 0.94 + strand * 0.09 + (fine - 0.5) * 0.04;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::IceCrystal => {
            // Faceted translucent glacial ice / magical crystal (`metallic = 0.08` enables subtle iridescence).
            let (facet, dx1, dy1, id) = voronoi_dome_grad(u * 22.0, v * 22.0, 0.88);
            let (frost, dx2, dy2) = fbm2_grad(u * 78.0, v * 78.0);
            let nx = (dx1 * 0.24 + dx2 * 0.10) * s;
            let ny = (dy1 * 0.24 + dy2 * 0.10) * s;
            let rough = (0.14 + frost * 0.16).clamp(0.10, 0.36);
            let alb = 0.95 + facet * 0.07 + (id - 0.5) * 0.055;
            (nx, ny, 0.08, rough, alb, 0.0)
        }

        MatKind::SnowPacked => {
            // Compacted alpine avalanche snow with crisp ice-crystal sparkle grains!
            let (drift, dx1, dy1) = fbm2_grad(u * 18.0, v * 18.0);
            let (gran, dx2, dy2, id) = voronoi_dome_grad(u * 115.0, v * 115.0, 0.85);
            let glint = smoothstep(0.88, 0.98, id);
            let nx = (dx1 * 0.16 + dx2 * 0.11) * s;
            let ny = (dy1 * 0.16 + dy2 * 0.11) * s;
            let rough = (0.64 + (1.0 - gran) * 0.14 - glint * 0.42).clamp(0.18, 0.82);
            let alb = 0.96 + drift * 0.05 + glint * 0.08;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::StoneCarved => {
            // Chiseled ancient Knaaren sandstone / weathered porous bone + micro-pits.
            let (grain, dx1, dy1) = fbm2_grad(u * 56.0, v * 56.0);
            let (pits, dx2, dy2, cid) = voronoi_dome_grad(u * 38.0, v * 38.0, 0.86);
            let (micro, dx3, dy3) = value_noise_grad(u * 145.0, v * 145.0);
            let nx = (dx1 * 0.20 + dx2 * 0.15 + dx3 * 0.07) * s;
            let ny = (dy1 * 0.20 + dy2 * 0.15 + dy3 * 0.07) * s;
            let rough = (0.72 + (1.0 - pits) * 0.14 + (grain - 0.5) * 0.10).clamp(0.58, 0.92);
            let alb = 0.935 + grain * 0.095 + (cid - 0.5) * 0.035 + (micro - 0.5) * 0.03;
            (nx, ny, 0.0, rough, alb, 0.0)
        }

        MatKind::PaperParchment => {
            // Aged fibrous cotton-rag parchment / playing card stock.
            let (fiber, dx1, dy1) = fbm2_grad(u * 82.0, v * 82.0);
            let (grain, dx2, dy2) = value_noise_grad(u * 165.0, v * 48.0);
            let nx = (dx1 * 0.11 + dx2 * 0.05) * s;
            let ny = (dy1 * 0.11 + dy2 * 0.05) * s;
            let rough = (0.76 + (fiber - 0.5) * 0.10).clamp(0.66, 0.88);
            let alb = 0.965 + (fiber - 0.5) * 0.06 + (grain - 0.5) * 0.025;
            (nx, ny, 0.0, rough, alb, 0.0)
        }
    }
}

/// Returns `1024` for all primary hero, companion, Teensie, Hoodlum & boss atlases
/// (`>= 256px` source OR iconic `128px` hero/boss sheets) and `512` for compact
/// secondary/critter/prop sheets, balancing razor-sharp 1024px textile/metal micro-detail
/// with lean VRAM usage even when all 111 Dev Playground models are loaded simultaneously!
fn target_pbr_resolution(key: &str, sw: usize, sh: usize) -> u32 {
    if sw.max(sh) >= 256 {
        return CHAR_PBR_HI_SIZE;
    }
    match key {
        "darklumchief_01"
        | "gum_head"
        | "gum_crown"
        | "sceptre"
        | "tdoc_gestapo"
        | "tdoc_beatnik"
        | "tdoc_zen"
        | "teenmin"
        | "teenmout"
        | "teensi_forest"
        | "skate_guard"
        | "ref_body"
        | "ref_head"
        | "ref_arms"
        | "ref_sceptre"
        | "reflux2_headmember"
        | "celoche01"
        | "celoche02"
        | "celoche03"
        | "razoff_hat"
        | "razoff_gun"
        | "masterperso"
        | "muddy"
        | "ninjacrab"
        | "zozio"
        | "glute"
        | "mouse_body"
        | "flab_body"
        | "ludivine"
        | "piranha"
        | "toad"
        | "tortue"
        | "verdule"
        | "ugly_body" => CHAR_PBR_HI_SIZE,
        _ => CHAR_PBR_SIZE,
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

/// Separable 7-tap binomial blur producing a smooth broad-illumination baseline
/// so subtracting it yields a pure high-pass relief heightfield (rivets, seams,
/// stitches, scales & wrinkles WITHOUT turning 2003 painted specular lighting
/// gradients on curved cauldrons/barrels/helmets into fake lumpy dents!).
fn build_highpass_luma(smooth: &[f32], w: usize, h: usize) -> Vec<f32> {
    if w < 8 || h < 8 {
        return vec![0.0; w * h];
    }
    const K: [f32; 7] = [1.0 / 64.0, 6.0 / 64.0, 15.0 / 64.0, 20.0 / 64.0, 15.0 / 64.0, 6.0 / 64.0, 1.0 / 64.0];
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0f32;
            for (ki, &kw) in K.iter().enumerate() {
                let sx = (x as isize + ki as isize - 3).clamp(0, w as isize - 1) as usize;
                acc += smooth[row + sx] * kw;
            }
            tmp[row + x] = acc;
        }
    }
    let mut hp = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for (ki, &kw) in K.iter().enumerate() {
                let sy = (y as isize + ki as isize - 3).clamp(0, h as isize - 1) as usize;
                acc += tmp[sy * w + x] * kw;
            }
            hp[y * w + x] = smooth[y * w + x] - acc;
        }
    }
    hp
}

/// Public clamped Catmull-Rom + adaptive clarity albedo upscaler (also used by `hero_pbr.rs`
/// so Rayman + all 5 powerup suits & Teensies get crisp 1024px enhanced albedos too!).
pub fn upscale_enhanced_albedo(src_rgba: &[u8], sw: usize, sh: usize, out_size: u32, sharp_strength: f32) -> Image {
    let out_w = out_size as usize;
    let out_h = out_size as usize;
    let valid_src = sw >= 8 && sh >= 8 && src_rgba.len() >= sw * sh * 4;
    let mut out = vec![0u8; out_w * out_h * 4];
    let du_src = 1.0 / sw.max(8) as f32;
    let dv_src = 1.0 / sh.max(8) as f32;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 12);
    let rows_per = out_h.div_ceil(threads);
    std::thread::scope(|s| {
        for (ti, chunk) in out.chunks_mut(rows_per * out_w * 4).enumerate() {
            let y0 = ti * rows_per;
            let row_cnt = chunk.len() / (out_w * 4);
            s.spawn(move || {
                for ly in 0..row_cnt {
                    let y = y0 + ly;
                    let v = (y as f32 + 0.5) / out_h as f32;
                    let row_off = ly * out_w * 4;
                    for x in 0..out_w {
                        let u = (x as f32 + 0.5) / out_w as f32;
                        let base = if valid_src {
                            sample_catmull_rom_rgba(src_rgba, sw, sh, u, v)
                        } else {
                            [0.5, 0.5, 0.5, 1.0]
                        };
                        let mut rgb = [base[0], base[1], base[2]];
                        if valid_src && sharp_strength > 0.01 {
                            let b_l = sample_bilinear_rgba(src_rgba, sw, sh, u - du_src, v);
                            let b_r = sample_bilinear_rgba(src_rgba, sw, sh, u + du_src, v);
                            let b_u = sample_bilinear_rgba(src_rgba, sw, sh, u, v - dv_src);
                            let b_d = sample_bilinear_rgba(src_rgba, sw, sh, u, v + dv_src);
                            for c in 0..3 {
                                let blur = (b_l[c] + b_r[c] + b_u[c] + b_d[c]) * 0.25;
                                let hi = (rgb[c] - blur).clamp(-0.14, 0.14);
                                rgb[c] = (rgb[c] + hi * sharp_strength).clamp(0.0, 1.0);
                            }
                        }
                        let o = row_off + x * 4;
                        chunk[o] = (rgb[0] * 255.0).round() as u8;
                        chunk[o + 1] = (rgb[1] * 255.0).round() as u8;
                        chunk[o + 2] = (rgb[2] * 255.0).round() as u8;
                        chunk[o + 3] = (base[3].clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            });
        }
    });
    Image { width: out_size, height: out_size, rgba: out }
}

/// Synthesizes both the high-resolution enhanced albedo (`tex0`) and the matched
/// procedural PBR + RNM-blended tangent-space normal map (`tex1`) at `512×512` or `1024×1024`,
/// parallelized cleanly across CPU cores with `std::thread::scope`.
#[allow(dead_code)]
pub fn synthesize_char_pbr_pair(
    spec: &CharPbrSpec,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
) -> (Image, Image) {
    synthesize_char_pbr_pair_opts(spec, src_rgba, sw, sh, false)
}

fn synthesize_char_pbr_pair_opts(
    spec: &CharPbrSpec,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
    force_opaque_alpha: bool,
) -> (Image, Image) {
    let valid_src = sw >= 8 && sh >= 8 && src_rgba.len() >= sw * sh * 4;
    let out_size = if valid_src {
        target_pbr_resolution(spec.key, sw, sh)
    } else {
        CHAR_PBR_SIZE
    };
    let out_w = out_size as usize;
    let out_h = out_size as usize;

    let luma_pair = if valid_src {
        let sm = build_smooth_luma(src_rgba, sw, sh);
        let hp = build_highpass_luma(&sm, sw, sh);
        Some((sm, hp))
    } else {
        None
    };

    let mut alb_out = vec![0u8; out_w * out_h * 4];
    let mut pbr_out = vec![0u8; out_w * out_h * 4];

    // Precompute source texel steps for unsharp clarity & multi-scale high-pass relief extraction.
    let du_src = 1.0 / sw.max(8) as f32;
    let dv_src = 1.0 / sh.max(8) as f32;
    let du2_src = 2.15 * du_src;
    let dv2_src = 2.15 * dv_src;

    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 12);
    let rows_per = out_h.div_ceil(threads);
    let luma_ref = luma_pair.as_ref();

    std::thread::scope(|s| {
        for (ti, (alb_chunk, pbr_chunk)) in alb_out
            .chunks_mut(rows_per * out_w * 4)
            .zip(pbr_out.chunks_mut(rows_per * out_w * 4))
            .enumerate()
        {
            let y0 = ti * rows_per;
            let row_cnt = alb_chunk.len() / (out_w * 4);
            s.spawn(move || {
                for ly in 0..row_cnt {
                    let y = y0 + ly;
                    let v = (y as f32 + 0.5) / out_h as f32;
                    let row_off = ly * out_w * 4;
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
                        let base_y = luma(base_rgb);

                        // 2. Classify surface material from exact UV zone + installed pixel color & alpha.
                        let sample = (spec.classify)(u, v, base_rgb, base_a);
                        let (dnx, dny, metallic, roughness, micro_alb, rust_tint) =
                            eval_surface_material(sample.kind, u, v, sample.intensity, base_y);

                        // 3. Adaptive clarity sharpening (lifts painted seams, stitches, rivets, eyes & grain).
                        let sharp_strength = match sample.kind {
                            MatKind::SkinSoft | MatKind::SkinAmphibian | MatKind::TeethMouth => 0.18,
                            MatKind::EyeGloss => 0.34,
                            MatKind::CrabChitin | MatKind::FeatherPlumage => 0.35,
                            MatKind::BurlapCloth | MatKind::Stitching | MatKind::VelvetCloth | MatKind::Leather => 0.36,
                            MatKind::MetalIron | MatKind::Chainmail | MatKind::MetalBrassGold | MatKind::WoodHewn | MatKind::StoneCarved => 0.38,
                            _ => 0.30,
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

                        // 4. Material micro-albedo variation (yarn over/under AO, brushed metal, warm crevice rust).
                        for c in 0..3 {
                            rgb[c] = (rgb[c] * micro_alb).clamp(0.0, 1.0);
                        }
                        if rust_tint > 0.001 {
                            rgb[0] = (rgb[0] * (1.0 - rust_tint) + 0.36 * rust_tint).clamp(0.0, 1.0);
                            rgb[1] = (rgb[1] * (1.0 - rust_tint) + 0.19 * rust_tint).clamp(0.0, 1.0);
                            rgb[2] = (rgb[2] * (1.0 - rust_tint) + 0.10 * rust_tint).clamp(0.0, 1.0);
                        }

                        // 5. Tangent-space normal: RNM-blend band-limited high-pass edge relief from
                        //    installed `tex0` with the continuous procedural micro-surface normal!
                        //    High-pass filtering removes broad 2003 painted specular gradients on smooth
                        //    metals/skin so cauldrons, barrels & helmets NEVER develop lumpy fake dents,
                        //    while rivets, stitches, scales, buckles & panel seams stay razor crisp!
                        let dnz = (1.0 - dnx * dnx - dny * dny).max(0.12).sqrt();
                        let inv_d = 1.0 / (dnx * dnx + dny * dny + dnz * dnz).sqrt();
                        let detail_n = [dnx * inv_d, dny * inv_d, dnz * inv_d];

                        let final_n = if let (Some((sm_grid, hp_grid)), true) = (luma_ref, sample.sobel > 0.001) {
                            let hp_ratio = match sample.kind {
                                MatKind::MetalIron
                                | MatKind::Chainmail
                                | MatKind::MetalBrassGold
                                | MatKind::SkinSoft
                                | MatKind::SkinAmphibian
                                | MatKind::ChitinShell
                                | MatKind::CrabChitin
                                | MatKind::IceCrystal
                                | MatKind::SnowPacked => 0.86,
                                _ => 0.50,
                            };
                            let gx_hp = sample_bilinear_luma(hp_grid, sw, sh, u + du_src, v)
                                - sample_bilinear_luma(hp_grid, sw, sh, u - du_src, v);
                            let gy_hp = sample_bilinear_luma(hp_grid, sw, sh, u, v + dv_src)
                                - sample_bilinear_luma(hp_grid, sw, sh, u, v - dv_src);
                            let gx_sm = (sample_bilinear_luma(sm_grid, sw, sh, u + du_src, v)
                                - sample_bilinear_luma(sm_grid, sw, sh, u - du_src, v))
                                * 0.65
                                + (sample_bilinear_luma(sm_grid, sw, sh, u + du2_src, v)
                                    - sample_bilinear_luma(sm_grid, sw, sh, u - du2_src, v))
                                    * 0.35;
                            let gy_sm = (sample_bilinear_luma(sm_grid, sw, sh, u, v + dv_src)
                                - sample_bilinear_luma(sm_grid, sw, sh, u, v - dv_src))
                                * 0.65
                                + (sample_bilinear_luma(sm_grid, sw, sh, u, v + dv2_src)
                                    - sample_bilinear_luma(sm_grid, sw, sh, u, v - dv2_src))
                                    * 0.35;
                            let raw_gx = (gx_sm * (1.0 - hp_ratio) + gx_hp * (hp_ratio * 1.35)) * (sample.sobel * 2.15);
                            let raw_gy = (gy_sm * (1.0 - hp_ratio) + gy_hp * (hp_ratio * 1.35)) * (sample.sobel * 2.15);
                            // Soft-knee slope limiter prevents dark ink outlines & bolt holes from exploding into craters!
                            let g_len = raw_gx.hypot(raw_gy);
                            let knee = 1.0 / (1.0 + g_len * 0.55);
                            let gx = raw_gx * knee;
                            let gy = raw_gy * knee;
                            let inv_b = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                            let macro_n = [-gx * inv_b, -gy * inv_b, inv_b];
                            rnm_blend(macro_n, detail_n)
                        } else {
                            detail_n
                        };

                        let o = row_off + x * 4;
                        alb_chunk[o] = (rgb[0] * 255.0).round() as u8;
                        alb_chunk[o + 1] = (rgb[1] * 255.0).round() as u8;
                        alb_chunk[o + 2] = (rgb[2] * 255.0).round() as u8;
                        alb_chunk[o + 3] = if force_opaque_alpha { 255 } else { (base_a.clamp(0.0, 1.0) * 255.0).round() as u8 };

                        pbr_chunk[o] = ((final_n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                        pbr_chunk[o + 1] = ((final_n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                        pbr_chunk[o + 2] = (metallic.clamp(0.0, 1.0) * 255.0).round() as u8;
                        pbr_chunk[o + 3] = (roughness.clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            });
        }
    });

    (
        Image { width: out_size, height: out_size, rgba: alb_out },
        Image { width: out_size, height: out_size, rgba: pbr_out },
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

/// Pre-warms the global character PBR synthesis cache (safe to call from parallel worker threads).
pub fn warm_char_pbr_pair(
    spec: &CharPbrSpec,
    src_path: &str,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
    force_opaque_alpha: bool,
) {
    let _ = get_or_synthesize_pair(spec, src_path, src_rgba, sw, sh, force_opaque_alpha);
}

fn get_or_synthesize_pair(
    spec: &CharPbrSpec,
    src_path: &str,
    src_rgba: &[u8],
    sw: usize,
    sh: usize,
    force_opaque_alpha: bool,
) -> Option<Arc<(TextureData, TextureData)>> {
    let hash = fnv1a_bytes(src_rgba) ^ if force_opaque_alpha { 0x9e37_79b9_7f4a_7c15 } else { 0 };
    let cache_key = (spec.key.to_string(), src_path.to_string(), hash);
    if let Ok(guard) = synthesis_cache().lock() {
        if let Some(hit) = guard.get(&cache_key) {
            return Some(Arc::clone(hit));
        }
    }
    let (alb_img, pbr_img) = synthesize_char_pbr_pair_opts(spec, src_rgba, sw, sh, force_opaque_alpha);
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
    force_opaque_alpha: bool,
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

    let enh_path = if force_opaque_alpha {
        format!("enhanced_opaque/{}", orig_path)
    } else {
        format!("enhanced/{}", orig_path)
    };
    let pbr_path = format!("procedural_char_pbr/{}", spec.key);

    let existing_alb = scene.textures.iter().position(|t| t.path == enh_path);
    let existing_pbr = scene.textures.iter().position(|t| t.path == pbr_path);
    if let (Some(a), Some(p)) = (existing_alb, existing_pbr) {
        return Some((a, p));
    }

    let pair = get_or_synthesize_pair(spec, &orig_path, &src_info.0, src_info.1, src_info.2, force_opaque_alpha)?;

    let alb_slot = match existing_alb {
        Some(a) => a,
        None => {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: enh_path,
                source: None,
                data: pair.0.clone(),
                transparent: if force_opaque_alpha { false } else { orig_transparent },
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
/// Enhances the target character layer (layer 0 normally, or layer 1 for sphere-mapped
/// chrome overlays like Hoodlum Spinneroo) AND every `skin_textures` and `animation` frame
/// slot while preserving `layer0_op`, `cull`, `weighted`, `source`, and `sector_fog`!
pub fn register_char_pbr_material(
    orig_mat_idx: usize,
    spec: &CharPbrSpec,
    scene: &mut LevelSceneData,
) -> Option<usize> {
    let (layer0, is_chrome_overlay, orig_layer0_op, orig_cull, orig_weighted, orig_anim, orig_skins, orig_source, orig_fog) = {
        let orig = scene.materials.get(orig_mat_idx)?;
        let (target_layer_idx, is_chrome_overlay, _) = char_pbr_target_layer(orig, &scene.textures)?;
        let l = &orig.layers[target_layer_idx];
        (
            LayerData {
                texture: l.texture,
                wrap: l.wrap,
                scroll: l.scroll,
                sphere_map: false,
            },
            is_chrome_overlay,
            if is_chrome_overlay { 2 } else { orig.layer0_op },
            orig.cull,
            if is_chrome_overlay { false } else { orig.weighted },
            orig.animation.clone(),
            orig.skin_textures.clone(),
            orig.source,
            orig.sector_fog,
        )
    };

    let (enh_tex0_slot, pbr_slot) = ensure_enhanced_slots(layer0.texture, spec, is_chrome_overlay, scene)?;

    // Enhance every skin-swap texture (e.g. Hoodmonger Standard / Elite / Soldier)
    // and texture-animation frame (e.g. blinking eyes) using its own spec when available!
    let mut enh_skins = Vec::with_capacity(orig_skins.len());
    for &sk_slot in &orig_skins {
        let sk_spec = scene
            .textures
            .get(sk_slot)
            .and_then(|t| char_pbr_spec_for_texture(&t.path))
            .unwrap_or(*spec);
        let mapped = ensure_enhanced_slots(sk_slot, &sk_spec, is_chrome_overlay, scene)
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
        let mapped = ensure_enhanced_slots(an_slot, &an_spec, is_chrome_overlay, scene)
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
        skin_layer1: Vec::new(),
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
            "Hoodlum Spinneroo",
            "Teensie Ghost",
            "Bayou Fish",
            "Giant Rolling Snowball",
            "Knaaren Shadow Spirit",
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
            render_bay(&mut renderer, &mut scene, "Rayman", Vec3::new(-0.95, -2.35, 0.25), true, "00_rayman_pbr.png");
            render_bay(&mut renderer, &mut scene, "Teensie", Vec3::new(-0.80, -1.95, 0.20), true, "00_teensie_pbr.png");
            render_bay(&mut renderer, &mut scene, "Globox", Vec3::new(-1.35, -3.1, 0.35), true, "01_globox_pbr.png");
            render_bay(&mut renderer, &mut scene, "Globox", Vec3::new(-1.35, -3.1, 0.35), false, "01_globox_orig.png");
            render_bay(&mut renderer, &mut scene, "Murfy", Vec3::new(-0.9, -2.0, 0.25), true, "02_murfy_pbr.png");
            render_bay(&mut renderer, &mut scene, "André (Dark Lum Chief)", Vec3::new(-0.85, -1.85, 0.20), true, "03_andre_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodmonger (Standard)", Vec3::new(-1.05, -2.55, 0.30), true, "04_hoodmonger_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodmonger (Standard)", Vec3::new(-1.05, -2.55, 0.30), false, "04_hoodmonger_orig.png");
            render_bay(&mut renderer, &mut scene, "Hoodmonger Officer (Elite)", Vec3::new(-1.05, -2.55, 0.30), true, "05_hoodmonger_elite_pbr.png");
            render_bay(&mut renderer, &mut scene, "Slapdash (Hoodblaster)", Vec3::new(-0.95, -2.35, 0.25), true, "06_slapdash_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodsorcerer", Vec3::new(-1.05, -2.55, 0.30), true, "07_hoodsorcerer_pbr.png");
            render_bay(&mut renderer, &mut scene, "Heckler (Hoodlock)", Vec3::new(1.55, -4.65, 0.55), true, "08_heckler_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodlum Spinneroo", Vec3::new(-1.10, -2.75, 0.35), true, "09_spinneroo_pbr.png");
            render_bay(&mut renderer, &mut scene, "Knaaren Warrior", Vec3::new(-1.85, -4.85, 0.65), true, "10_knaaren_pbr.png");
            render_bay(&mut renderer, &mut scene, "Muddibog", Vec3::new(-1.10, -2.55, 0.30), true, "11_muddibog_pbr.png");
            render_bay(&mut renderer, &mut scene, "Bégoniax", Vec3::new(-1.35, -3.45, 0.45), true, "12_begoniax_pbr.png");
            render_bay(&mut renderer, &mut scene, "Count Razoff", Vec3::new(-1.65, -3.95, 0.45), true, "13_razoff_pbr.png");
            render_bay(&mut renderer, &mut scene, "Reflux (Knaaren Champion)", Vec3::new(-2.45, -6.45, 1.05), true, "14_reflux_arena_pbr.png");
            render_bay(&mut renderer, &mut scene, "Céloche", Vec3::ZERO, true, "15_celoche_pbr.png");
            render_bay(&mut renderer, &mut scene, "Ninja Crab", Vec3::new(-0.85, -2.15, 0.30), true, "16_ninjacrab_pbr.png");
            render_bay(&mut renderer, &mut scene, "Horrible Machine (Boss Fly)", Vec3::new(-1.85, -4.55, 0.55), true, "17_bossfly_pbr.png");
            render_bay(&mut renderer, &mut scene, "Master Kaag", Vec3::new(-2.25, -5.85, 0.85), true, "18_master_kaag_pbr.png");
            render_bay(&mut renderer, &mut scene, "Teensie Ghost", Vec3::new(-0.85, -2.05, 0.25), true, "19_teensie_ghost_pbr.png");
            render_bay(&mut renderer, &mut scene, "Gumsi (Knaaren Child King)", Vec3::new(-0.85, -2.15, 0.25), true, "20_gumsi_pbr.png");
            render_bay(&mut renderer, &mut scene, "Teensie Doctor — Otto Psi", Vec3::new(-0.85, -2.15, 0.25), true, "21_otto_psi_pbr.png");
            render_bay(&mut renderer, &mut scene, "Hoodboom (Artilleur)", Vec3::new(-1.15, -2.85, 0.35), true, "22_hoodboom_pbr.png");
            render_bay(&mut renderer, &mut scene, "Swamp Piranha", Vec3::new(-1.05, -2.45, 0.25), true, "23_piranha_pbr.png");
            render_bay(&mut renderer, &mut scene, "Xowar (Secret Monster)", Vec3::ZERO, true, "24_xowar_pbr.png");
            render_bay(&mut renderer, &mut scene, "Ludivine Fairy", Vec3::new(-0.75, -1.75, 0.20), true, "25_ludivine_pbr.png");
            render_bay(&mut renderer, &mut scene, "Swamp Toad", Vec3::new(-1.15, -2.75, 0.30), true, "26_toad_pbr.png");
            render_bay(&mut renderer, &mut scene, "Reflux (Leptys Final — Tower)", Vec3::ZERO, true, "27_reflux_tower_pbr.png");
            render_bay(&mut renderer, &mut scene, "Grim Keeper (Bouclius)", Vec3::ZERO, true, "28_grim_keeper_pbr.png");
            render_bay(&mut renderer, &mut scene, "Knaaren Gong", Vec3::ZERO, true, "29_knaaren_gong_pbr.png");
            render_bay(&mut renderer, &mut scene, "Forest Teensie (Freed)", Vec3::new(-0.80, -2.05, 0.20), true, "30_forest_teensie_pbr.png");
            render_bay(&mut renderer, &mut scene, "Bégoniax", Vec3::new(-1.35, -3.45, 0.45), false, "12_begoniax_orig.png");
            render_bay(&mut renderer, &mut scene, "Count Razoff", Vec3::new(-1.65, -3.95, 0.45), false, "13_razoff_orig.png");
        } else {
            render_bay(&mut renderer, &mut scene, "Globox", Vec3::new(-1.35, -3.1, 0.35), true, "smoke.png");
            render_bay(&mut renderer, &mut scene, "André (Dark Lum Chief)", Vec3::new(-0.85, -1.85, 0.20), true, "smoke2.png");
            render_bay(&mut renderer, &mut scene, "Heckler (Hoodlock)", Vec3::new(-1.45, -3.25, 0.35), true, "smoke3.png");
        }
    }
}
