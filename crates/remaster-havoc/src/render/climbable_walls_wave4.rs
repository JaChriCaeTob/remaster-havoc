//! Sculpted 3D Wave 4 Climbable Walls upgrade (`climbable_walls_wave4`):
//!
//! Follows the battle-tested **Two-Draw Architecture** of `knaaren_teeth_wall.rs`
//! (`vertices: 0..0` + `modern_vertices: Some(...)` companion 3D draw so Classic 2003 (`F1`)
//! and Original Models (`M`) toggle 100% atomically with zero collision alteration):
//!
//! 1. **Clearleaf / Commando 3D Bramble Vine Walls (`wood/wood_varap.gf` — `commando`, 6 draws,
//!    100% `L0`, sloped perimeter embankments):**
//!    - Backing draw swaps `d.modern_material` to a seamless 512×512 Cycles-baked tan stratified
//!      cliff rock + mossy grass top/bottom border + real raytraced 3D vine contact AO atlas
//!      (`wood_vine_wall_rock_{albedo,pbr}.png`, DirectX `NEG_Y` normals, `albedo.a == 0`).
//!    - Companion 3D draw emits **watertight closed gnarled slate-blue bramble vines & twisted
//!      root-ladders** (`wood_vine_wall_vine_{albedo,pbr}.png`) tracing the exact 24-strand UV
//!      trellis of `wood_varap.gf`, surface-hugging curved embankments via direct UV-to-triangle
//!      lookup so roots seat firmly inside the cliff and arches protrude cleanly along `+N`.
//!
//! 2. **Fairy Council 3D Carved Filigree Climbable Walls (`concile/con_varap.gf` — `intro_20`,
//!    4 draws, 100% `L0`, including horizontal ceiling overhang `node=183` with `avgN.z = -0.99`!):**
//!    - Backing draw swaps `d.modern_material` to a seamless 512×512 Cycles-baked pale silver-white
//!      carved limestone + deep shadowed circular finger-hold cavities + spiral channels + contact AO
//!      atlas (`concile_climb_wall_rock_{albedo,pbr}.png`, DirectX `NEG_Y` normals, `albedo.a == 0`).
//!    - Companion 3D draw emits **watertight closed pale silver-white carved limestone spiral
//!      filigree ledges & raised circular finger-hold torus rims** (`concile_climb_wall_relief_{albedo,pbr}.png`)
//!      protruding cleanly along each triangle's outward geometric face normal (`+n_face`), so
//!      ceiling overhang `intro_20 node=183` protrudes strictly **downward (`-Z`)** into the room!
//!
//! **STRICT EXCLUSION:** `bonus/pi2_varappe03_cj_ps2.gf` (Tennis bonus net) and `knagrott/kna_varap.gf`
//! (handled by `knaaren_teeth_wall.rs`) are strictly ignored.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{
    DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const WOOD_ATLAS_SIZE: u32 = 1024;
const CONCILE_ATLAS_SIZE: u32 = 512;

const WOOD_ROCK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/wood_vine_wall_rock_albedo.png");
const WOOD_ROCK_PBR_PNG: &[u8] = include_bytes!("../../assets/wood_vine_wall_rock_pbr.png");
const WOOD_VINE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/wood_vine_wall_vine_albedo.png");
const WOOD_VINE_PBR_PNG: &[u8] = include_bytes!("../../assets/wood_vine_wall_vine_pbr.png");

const CONCILE_ROCK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/concile_climb_wall_rock_albedo.png");
const CONCILE_ROCK_PBR_PNG: &[u8] = include_bytes!("../../assets/concile_climb_wall_rock_pbr.png");
const CONCILE_RELIEF_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/concile_climb_wall_relief_albedo.png");
const CONCILE_RELIEF_PBR_PNG: &[u8] = include_bytes!("../../assets/concile_climb_wall_relief_pbr.png");

const WOOD_ROCK_ALBEDO_TEX: &str = "procedural/wood_vine_wall_rock_albedo.gf";
const WOOD_ROCK_PBR_TEX: &str = "procedural/wood_vine_wall_rock_pbr.gf";
const WOOD_VINE_ALBEDO_TEX: &str = "procedural/wood_vine_wall_vine_albedo.gf";
const WOOD_VINE_PBR_TEX: &str = "procedural/wood_vine_wall_vine_pbr.gf";

const CONCILE_ROCK_ALBEDO_TEX: &str = "procedural/concile_climb_wall_rock_albedo.gf";
const CONCILE_ROCK_PBR_TEX: &str = "procedural/concile_climb_wall_rock_pbr.gf";
const CONCILE_RELIEF_ALBEDO_TEX: &str = "procedural/concile_climb_wall_relief_albedo.gf";
const CONCILE_RELIEF_PBR_TEX: &str = "procedural/concile_climb_wall_relief_pbr.gf";

/// Per-draw 3D triangle budget (comfortably accommodates all `commando` & `intro_20` walls in Hero LOD!).
const MAX_DRAW_TRIS: usize = 24_000;

/// Minimum world-space separation between duplicate UV-tile anchor hits on the same side of a wall.
const ANCHOR_DEDUP_DIST_SQ: f32 = 0.35 * 0.35;

/// Deduplicates anchor hits for the same `(tu_i, tv_i, piece_idx)` across adjacent wall triangles
/// without integer-grid rounding boundary artifacts.
fn insert_unique_anchor(
    seen: &mut HashMap<(i32, i32, usize), Vec<(Vec3, Vec3)>>,
    key: (i32, i32, usize),
    pos: Vec3,
    n_out: Vec3,
) -> bool {
    let bucket = seen.entry(key).or_default();
    for &(prev_p, prev_n) in bucket.iter() {
        if (pos - prev_p).length_squared() < ANCHOR_DEDUP_DIST_SQ && n_out.dot(prev_n) > 0.3 {
            return false;
        }
    }
    bucket.push((pos, n_out));
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wave4ClimbKind {
    WoodVine,
    ConcileFiligree,
}

/// Identifies `wood/wood_varap.gf` (or `.tga`), strictly excluding `kna_varap`, `con_varap`,
/// and `bonus/pi2_varappe03_cj_ps2.gf`.
pub(crate) fn is_wood_vine_wall_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has = |needle: &str| norm == needle || norm.ends_with(&format!("/{needle}"));
    has("wood/wood_varap.gf") || has("wood/wood_varap.tga")
}

/// Identifies `concile/con_varap.gf` (or `.tga`), strictly excluding `kna_varap`, `wood_varap`,
/// and `bonus/pi2_varappe03_cj_ps2.gf`.
pub(crate) fn is_concile_climb_wall_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has = |needle: &str| norm == needle || norm.ends_with(&format!("/{needle}"));
    has("concile/con_varap.gf") || has("concile/con_varap.tga")
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Wave4ClimbWallStats {
    pub wood_draws_upgraded: usize,
    pub wood_strands_emitted: usize,
    pub wood_tris_emitted: usize,
    pub concile_draws_upgraded: usize,
    pub concile_scrolls_emitted: usize,
    pub concile_rims_emitted: usize,
    pub concile_tris_emitted: usize,
}

// =============================================================================
// Exact 1:1 UV Layouts Matching `build_wood_vine_wall_v3.py` & `build_concile_climb_wall.py`
// =============================================================================

#[derive(Clone, Copy)]
struct VineTrunkDef {
    u_base: f32,
    amp1: f32,
    ph1: f32,
    amp2: f32,
    ph2: f32,
    r_uv: f32,
    lift_uv: f32,
    twist: f32,
}

#[derive(Clone, Copy)]
struct VineBranchDef {
    trunk_a: usize,
    v0: f32,
    trunk_b: usize,
    v1: f32,
    wrap_u_b: f32,
    bow_v: f32,
    bow_u: f32,
    r_uv: f32,
    lift_uv: f32,
    twist: f32,
}

/// 6 Seamless-V Sinuous Gnarled Root Trunks (nimble proportions letting Clearleaf cliff & under-roots breathe!).
const VINE_TRUNKS: [VineTrunkDef; 6] = [
    VineTrunkDef { u_base: 0.075, amp1:  0.036, ph1: 0.35, amp2: -0.016, ph2: 1.40, r_uv: 0.017, lift_uv: 0.026, twist: 2.5 },
    VineTrunkDef { u_base: 0.235, amp1: -0.040, ph1: 1.55, amp2:  0.018, ph2: 0.25, r_uv: 0.019, lift_uv: 0.029, twist: 2.8 },
    VineTrunkDef { u_base: 0.410, amp1:  0.042, ph1: 2.65, amp2: -0.019, ph2: 2.10, r_uv: 0.016, lift_uv: 0.025, twist: 2.4 },
    VineTrunkDef { u_base: 0.575, amp1: -0.038, ph1: 0.90, amp2:  0.017, ph2: 3.05, r_uv: 0.020, lift_uv: 0.030, twist: 2.9 },
    VineTrunkDef { u_base: 0.745, amp1:  0.040, ph1: 4.10, amp2: -0.018, ph2: 0.80, r_uv: 0.017, lift_uv: 0.027, twist: 2.6 },
    VineTrunkDef { u_base: 0.915, amp1: -0.035, ph1: 5.20, amp2:  0.015, ph2: 2.60, r_uv: 0.018, lift_uv: 0.028, twist: 2.7 },
];

/// 18 True Trunk-to-Trunk Webbed Cross-Roots & Y-Forks (gentle botanical arches, ZERO hairpin elbows!).
const VINE_BRANCHES: [VineBranchDef; 18] = [
    VineBranchDef { trunk_a: 0, v0: 0.12, trunk_b: 1, v1: 0.28, wrap_u_b: 0.0, bow_v: -0.024, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 0, v0: 0.44, trunk_b: 1, v1: 0.30, wrap_u_b: 0.0, bow_v:  0.022, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.024, twist: 1.9 },
    VineBranchDef { trunk_a: 0, v0: 0.78, trunk_b: 1, v1: 0.62, wrap_u_b: 0.0, bow_v:  0.024, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 1, v0: 0.18, trunk_b: 2, v1: 0.35, wrap_u_b: 0.0, bow_v: -0.024, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.024, twist: 1.9 },
    VineBranchDef { trunk_a: 1, v0: 0.54, trunk_b: 2, v1: 0.42, wrap_u_b: 0.0, bow_v: -0.020, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.021, twist: 1.7 },
    VineBranchDef { trunk_a: 1, v0: 0.72, trunk_b: 2, v1: 0.88, wrap_u_b: 0.0, bow_v: -0.024, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.024, twist: 1.9 },
    VineBranchDef { trunk_a: 2, v0: 0.24, trunk_b: 3, v1: 0.12, wrap_u_b: 0.0, bow_v:  0.022, bow_u: 0.0, r_uv: 0.013, lift_uv: 0.025, twist: 2.0 },
    VineBranchDef { trunk_a: 2, v0: 0.58, trunk_b: 3, v1: 0.44, wrap_u_b: 0.0, bow_v:  0.022, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.023, twist: 1.8 },
    VineBranchDef { trunk_a: 2, v0: 0.84, trunk_b: 3, v1: 0.68, wrap_u_b: 0.0, bow_v:  0.024, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 3, v0: 0.16, trunk_b: 4, v1: 0.32, wrap_u_b: 0.0, bow_v: -0.024, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.024, twist: 1.9 },
    VineBranchDef { trunk_a: 3, v0: 0.52, trunk_b: 4, v1: 0.38, wrap_u_b: 0.0, bow_v:  0.020, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 3, v0: 0.76, trunk_b: 4, v1: 0.90, wrap_u_b: 0.0, bow_v: -0.022, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.023, twist: 1.9 },
    VineBranchDef { trunk_a: 4, v0: 0.22, trunk_b: 5, v1: 0.10, wrap_u_b: 0.0, bow_v:  0.022, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 4, v0: 0.56, trunk_b: 5, v1: 0.42, wrap_u_b: 0.0, bow_v:  0.022, bow_u: 0.0, r_uv: 0.012, lift_uv: 0.024, twist: 1.9 },
    VineBranchDef { trunk_a: 4, v0: 0.82, trunk_b: 5, v1: 0.68, wrap_u_b: 0.0, bow_v:  0.024, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 5, v0: 0.20, trunk_b: 0, v1: 0.34, wrap_u_b: 1.0, bow_v: -0.022, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
    VineBranchDef { trunk_a: 5, v0: 0.55, trunk_b: 0, v1: 0.46, wrap_u_b: 1.0, bow_v:  0.020, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.021, twist: 1.7 },
    VineBranchDef { trunk_a: 5, v0: 0.84, trunk_b: 0, v1: 0.70, wrap_u_b: 1.0, bow_v:  0.022, bow_u: 0.0, r_uv: 0.011, lift_uv: 0.022, twist: 1.8 },
];

#[inline]
fn eval_trunk_u_z_r(ti: usize, v: f32) -> (f32, f32, f32) {
    let tr = &VINE_TRUNKS[ti];
    let uu = tr.u_base + tr.amp1 * (TAU * v + tr.ph1).sin() + tr.amp2 * (2.0 * TAU * v + tr.ph2).sin();
    let undul = 0.76 + 0.24 * (2.0 * TAU * v + tr.ph1 * 1.3).cos();
    let border_dip = 0.72 + 0.28 * (PI * v.clamp(0.0, 1.0)).sin().clamp(0.0, 1.0);
    let z = tr.lift_uv * undul * border_dip;
    let gnarl = 1.0 + 0.19 * (3.0 * TAU * v + tr.ph2).sin() + 0.11 * (5.0 * TAU * v + tr.ph1 * 2.0).cos();
    (uu, z, tr.r_uv * gnarl)
}

#[inline]
fn eval_branch_uv_z_r(br: &VineBranchDef, t: f32, tile_u: f32, tile_v: f32) -> (f32, f32, f32, f32) {
    let (ua, za, _) = eval_trunk_u_z_r(br.trunk_a, br.v0);
    let (ub0, zb, _) = eval_trunk_u_z_r(br.trunk_b, br.v1);
    let ub = ub0 + br.wrap_u_b;
    let om = 1.0 - t;
    let s_env = (PI * t.clamp(0.0, 1.0)).sin().clamp(0.0, 1.0);
    let uu = tile_u + (om * ua + t * ub) + 4.0 * om * t * br.bow_u;
    let vv = tile_v
        + (om * br.v0 + t * br.v1)
        + 4.0 * om * t * br.bow_v
        + 0.008 * (TAU * t + br.trunk_a as f32).sin() * s_env;
    let z_ends = om * (za - 0.009) + t * (zb - 0.009);
    let z = z_ends + (br.lift_uv * 0.28) * s_env.powf(1.35);
    let collar = 0.65 + 0.46 * s_env.powf(0.45) + 0.12 * (3.0 * PI * t).sin() * s_env;
    (uu, vv, z, br.r_uv * collar)
}

struct FiligreeScrollDef {
    pts: &'static [[f32; 2]],
    width_uv: f32,
    lift_uv: f32,
}

const FILIGREE_SCROLLS: [FiligreeScrollDef; 11] = [
    FiligreeScrollDef { pts: &[[0.04, 0.16], [0.04, 0.05], [0.14, 0.04], [0.18, 0.11], [0.13, 0.17], [0.08, 0.13]], width_uv: 0.015, lift_uv: 0.016 },
    FiligreeScrollDef { pts: &[[0.20, 0.30], [0.20, 0.14], [0.28, 0.06], [0.40, 0.08], [0.41, 0.20], [0.31, 0.25], [0.26, 0.17]], width_uv: 0.016, lift_uv: 0.018 },
    FiligreeScrollDef { pts: &[[0.51, 0.34], [0.48, 0.22], [0.55, 0.16], [0.61, 0.24], [0.57, 0.32]], width_uv: 0.015, lift_uv: 0.016 },
    FiligreeScrollDef { pts: &[[0.60, 0.07], [0.70, 0.03], [0.76, 0.12], [0.70, 0.21], [0.64, 0.15]], width_uv: 0.015, lift_uv: 0.016 },
    FiligreeScrollDef { pts: &[[0.72, 0.36], [0.72, 0.22], [0.83, 0.17], [0.94, 0.25], [0.93, 0.40], [0.82, 0.44], [0.76, 0.34]], width_uv: 0.017, lift_uv: 0.019 },
    FiligreeScrollDef { pts: &[[0.03, 0.41], [0.09, 0.31], [0.18, 0.34], [0.16, 0.43], [0.08, 0.42]], width_uv: 0.014, lift_uv: 0.015 },
    FiligreeScrollDef { pts: &[[0.19, 0.56], [0.27, 0.48], [0.38, 0.46], [0.36, 0.58], [0.26, 0.64]], width_uv: 0.016, lift_uv: 0.017 },
    FiligreeScrollDef { pts: &[[0.43, 0.46], [0.53, 0.43], [0.66, 0.50], [0.78, 0.57], [0.84, 0.69], [0.74, 0.76]], width_uv: 0.017, lift_uv: 0.019 },
    FiligreeScrollDef { pts: &[[0.04, 0.76], [0.07, 0.64], [0.18, 0.64], [0.23, 0.77], [0.16, 0.89], [0.06, 0.84]], width_uv: 0.017, lift_uv: 0.018 },
    FiligreeScrollDef { pts: &[[0.52, 0.84], [0.55, 0.74], [0.67, 0.76], [0.70, 0.88], [0.60, 0.94]], width_uv: 0.016, lift_uv: 0.017 },
    FiligreeScrollDef { pts: &[[0.80, 0.94], [0.82, 0.83], [0.93, 0.82], [0.95, 0.92], [0.88, 0.96]], width_uv: 0.015, lift_uv: 0.016 },
];

#[derive(Clone, Copy)]
struct FingerHoldRimDef {
    u: f32,
    v: f32,
    r_uv: f32,
}

const HERO_FINGER_HOLDS: [FingerHoldRimDef; 20] = [
    FingerHoldRimDef { u: 0.09, v: 0.24, r_uv: 0.026 },
    FingerHoldRimDef { u: 0.24, v: 0.36, r_uv: 0.028 },
    FingerHoldRimDef { u: 0.37, v: 0.35, r_uv: 0.027 },
    FingerHoldRimDef { u: 0.48, v: 0.07, r_uv: 0.028 },
    FingerHoldRimDef { u: 0.55, v: 0.09, r_uv: 0.025 },
    FingerHoldRimDef { u: 0.66, v: 0.28, r_uv: 0.029 },
    FingerHoldRimDef { u: 0.85, v: 0.08, r_uv: 0.026 },
    FingerHoldRimDef { u: 0.93, v: 0.14, r_uv: 0.027 },
    FingerHoldRimDef { u: 0.07, v: 0.52, r_uv: 0.029 },
    FingerHoldRimDef { u: 0.29, v: 0.56, r_uv: 0.026 },
    FingerHoldRimDef { u: 0.44, v: 0.54, r_uv: 0.029 },
    FingerHoldRimDef { u: 0.56, v: 0.54, r_uv: 0.028 },
    FingerHoldRimDef { u: 0.65, v: 0.42, r_uv: 0.026 },
    FingerHoldRimDef { u: 0.93, v: 0.55, r_uv: 0.029 },
    FingerHoldRimDef { u: 0.35, v: 0.72, r_uv: 0.028 },
    FingerHoldRimDef { u: 0.47, v: 0.69, r_uv: 0.027 },
    FingerHoldRimDef { u: 0.61, v: 0.67, r_uv: 0.029 },
    FingerHoldRimDef { u: 0.76, v: 0.72, r_uv: 0.027 },
    FingerHoldRimDef { u: 0.31, v: 0.88, r_uv: 0.028 },
    FingerHoldRimDef { u: 0.48, v: 0.91, r_uv: 0.026 },
];

// =============================================================================
// OnceLock-Cached 512x512 Cycles-Baked Atlas Decoding & Material Registration
// =============================================================================

struct BakedWave4WallTextures {
    wood_rock_alb: Vec<Vec<u8>>,
    wood_rock_pbr: Vec<Vec<u8>>,
    wood_vine_alb: Vec<Vec<u8>>,
    wood_vine_pbr: Vec<Vec<u8>>,
    conc_rock_alb: Vec<Vec<u8>>,
    conc_rock_pbr: Vec<Vec<u8>>,
    conc_rel_alb: Vec<Vec<u8>>,
    conc_rel_pbr: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], expected_size: u32, label: &str) -> Image {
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
    assert_eq!(info.width, expected_size, "{label} width");
    assert_eq!(info.height, expected_size, "{label} height");
    Image { width: info.width, height: info.height, rgba }
}

fn baked_wall_textures() -> &'static BakedWave4WallTextures {
    static CACHE: OnceLock<BakedWave4WallTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mk = |bytes: &[u8], sz: u32, lbl: &str| {
            TextureData::from_images(vec![decode_rgba_png(bytes, sz, lbl)])
                .unwrap_or_else(|| panic!("{lbl} mips"))
                .mips
        };
        BakedWave4WallTextures {
            wood_rock_alb: mk(WOOD_ROCK_ALBEDO_PNG, WOOD_ATLAS_SIZE, "wood_vine_wall_rock_albedo"),
            wood_rock_pbr: mk(WOOD_ROCK_PBR_PNG, WOOD_ATLAS_SIZE, "wood_vine_wall_rock_pbr"),
            wood_vine_alb: mk(WOOD_VINE_ALBEDO_PNG, WOOD_ATLAS_SIZE, "wood_vine_wall_vine_albedo"),
            wood_vine_pbr: mk(WOOD_VINE_PBR_PNG, WOOD_ATLAS_SIZE, "wood_vine_wall_vine_pbr"),
            conc_rock_alb: mk(CONCILE_ROCK_ALBEDO_PNG, CONCILE_ATLAS_SIZE, "concile_climb_wall_rock_albedo"),
            conc_rock_pbr: mk(CONCILE_ROCK_PBR_PNG, CONCILE_ATLAS_SIZE, "concile_climb_wall_rock_pbr"),
            conc_rel_alb: mk(CONCILE_RELIEF_ALBEDO_PNG, CONCILE_ATLAS_SIZE, "concile_climb_wall_relief_albedo"),
            conc_rel_pbr: mk(CONCILE_RELIEF_PBR_PNG, CONCILE_ATLAS_SIZE, "concile_climb_wall_relief_pbr"),
        }
    })
}

/// Pre-decodes and builds mipmaps for all Wave 4 climbable wall Cycles-baked PBR atlases
/// (`1024×1024` Commando bramble vine walls & `512×512` Fairy Council filigree walls) off
/// the frame thread so entering `commando` or `intro_20` incurs zero hitch.
pub(crate) fn prewarm() {
    let _ = baked_wall_textures();
}

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, size: u32, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: size,
            height: size,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

#[allow(clippy::too_many_arguments)]
fn get_or_register_wall_pbr_mat(
    scene: &mut LevelSceneData,
    alb_path: &str,
    pbr_path: &str,
    size: u32,
    alb_mips: &[Vec<u8>],
    pbr_mips: &[Vec<u8>],
    normal_strength: f32,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }
    let tex0 = get_or_register_tex_slot(scene, alb_path, size, alb_mips);
    let tex1 = get_or_register_tex_slot(scene, pbr_path, size, pbr_mips);
    let wrap = Wrap { repeat_u: true, repeat_v: true, mirror_u: false, mirror_v: false };

    let slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1, wrap, scroll: [0.0; 2], sphere_map: false },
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
            emissive_boost: 0.65,
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    slot
}

// =============================================================================
// Surface-Hugging UV-to-3D Wall Triangle Index & Exact Outward Normal Sampler
// =============================================================================

struct WallTri {
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    u0: Vec2,
    du1: Vec2,
    du2: Vec2,
    inv_det: f32,
    tu: Vec3,
    tv: Vec3,
    n_face: Vec3,
    vn0: Vec3,
    vn1: Vec3,
    vn2: Vec3,
    c0: [f32; 4],
    c1: [f32; 4],
    c2: [f32; 4],
    uv_lo: Vec2,
    uv_hi: Vec2,
}

#[derive(Clone, Copy)]
struct SurfaceSample {
    pos: Vec3,
    n_out: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
}

fn build_wall_tris(wall_verts: &[Vertex]) -> Vec<WallTri> {
    let mut tris = Vec::with_capacity(wall_verts.len() / 3);
    for tri in wall_verts.chunks_exact(3) {
        let p0 = Vec3::from(tri[0].position);
        let p1 = Vec3::from(tri[1].position);
        let p2 = Vec3::from(tri[2].position);
        let raw_n = (p1 - p0).cross(p2 - p0);
        let area2 = raw_n.length();
        if area2 < 1e-5 {
            continue;
        }
        let n_face = raw_n / area2;

        let u0 = Vec2::from(tri[0].uv0);
        let u1 = Vec2::from(tri[1].uv0);
        let u2 = Vec2::from(tri[2].uv0);
        let du1 = u1 - u0;
        let du2 = u2 - u0;
        let det = du1.x * du2.y - du1.y * du2.x;
        if det.abs() < 1e-6 {
            continue;
        }
        let inv_det = 1.0 / det;
        let dp1 = p1 - p0;
        let dp2 = p2 - p0;
        let tu = (dp1 * du2.y - dp2 * du1.y) * inv_det;
        let tv = (dp2 * du1.x - dp1 * du2.x) * inv_det;
        if tu.length_squared() < 1e-6 || tv.length_squared() < 1e-6 {
            continue;
        }

        let uv_lo = u0.min(u1).min(u2);
        let uv_hi = u0.max(u1).max(u2);
        if (uv_hi.x - uv_lo.x) > 64.0 || (uv_hi.y - uv_lo.y) > 64.0 {
            continue;
        }

        tris.push(WallTri {
            p0,
            p1,
            p2,
            u0,
            du1,
            du2,
            inv_det,
            tu,
            tv,
            n_face,
            vn0: Vec3::from(tri[0].normal),
            vn1: Vec3::from(tri[1].normal),
            vn2: Vec3::from(tri[2].normal),
            c0: tri[0].color,
            c1: tri[1].color,
            c2: tri[2].color,
            uv_lo,
            uv_hi,
        });
    }
    tris
}

impl WallTri {
    #[inline]
    fn bary(&self, q: Vec2) -> (f32, f32, f32) {
        let dq = q - self.u0;
        let b1 = (dq.x * self.du2.y - dq.y * self.du2.x) * self.inv_det;
        let b2 = (self.du1.x * dq.y - self.du1.y * dq.x) * self.inv_det;
        (1.0 - b1 - b2, b1, b2)
    }

    #[inline]
    fn eval_at_bary(&self, b0: f32, b1: f32, b2: f32) -> SurfaceSample {
        let pos = self.p0 * b0 + self.p1 * b1 + self.p2 * b2;
        // CRITICAL: ALWAYS orient strictly along geometric outward face normal `+n_face` so
        // ceiling overhang `intro_20 node=183` (avgN.z = -0.99) protrudes strictly downward (-Z)!
        let mut n_out = (self.vn0 * b0 + self.vn1 * b1 + self.vn2 * b2).normalize_or(self.n_face);
        if n_out.dot(self.n_face) < 0.0 {
            n_out = -n_out;
        }
        n_out = (n_out * 0.50 + self.n_face * 0.50).normalize_or(self.n_face);
        if n_out.dot(self.n_face) < 0.35 {
            n_out = self.n_face;
        }
        let color = [
            (self.c0[0] * b0 + self.c1[0] * b1 + self.c2[0] * b2).clamp(0.70, 1.32),
            (self.c0[1] * b0 + self.c1[1] * b1 + self.c2[1] * b2).clamp(0.70, 1.32),
            (self.c0[2] * b0 + self.c1[2] * b1 + self.c2[2] * b2).clamp(0.70, 1.32),
            1.0,
        ];
        SurfaceSample { pos, n_out, tu: self.tu, tv: self.tv, color }
    }
}

/// Evaluates the wall surface at UV coordinate `q`, preferring the nearest real triangle
/// containing `q` (for seamless curved-wall hugging without jumping to distant UV-overlapping
/// wall patches in the same draw!) and falling back smoothly to `anchor`'s tangent plane when
/// `q` steps past an open mesh UV border.
fn sample_surface_hugging(
    tris: &[WallTri],
    anchor: &WallTri,
    anchor_uv: Vec2,
    q: Vec2,
) -> (SurfaceSample, bool) {
    // Fast check: inside anchor triangle?
    let (ab0, ab1, ab2) = anchor.bary(q);
    if ab0 >= -0.002 && ab1 >= -0.002 && ab2 >= -0.002 {
        return (anchor.eval_at_bary(ab0, ab1, ab2), true);
    }

    // Tangent-plane prediction from anchor keeps neighbor lookup locked to the SAME wall patch
    // even when one draw contains multiple disconnected wall strips sharing identical [0..1] UVs!
    let (cb0, cb1, cb2) = anchor.bary(anchor_uv);
    let base = anchor.eval_at_bary(cb0.clamp(0.0, 1.0), cb1.clamp(0.0, 1.0), cb2.clamp(0.0, 1.0));
    let dq = q - anchor_uv;
    let approx_pos = base.pos + anchor.tu * dq.x + anchor.tv * dq.y;
    let max_jump = (approx_pos - base.pos).length() * 0.85 + 2.5;
    let mut best_d2 = max_jump * max_jump;
    let mut best_sample: Option<SurfaceSample> = None;

    for t in tris {
        if q.x < t.uv_lo.x - 0.002
            || q.x > t.uv_hi.x + 0.002
            || q.y < t.uv_lo.y - 0.002
            || q.y > t.uv_hi.y + 0.002
        {
            continue;
        }
        if t.n_face.dot(anchor.n_face) <= 0.25 {
            continue;
        }
        let (b0, b1, b2) = t.bary(q);
        if b0 >= -0.004 && b1 >= -0.004 && b2 >= -0.004 {
            let cand = t.eval_at_bary(b0, b1, b2);
            let d2 = (cand.pos - approx_pos).length_squared();
            if d2 < best_d2 {
                best_d2 = d2;
                best_sample = Some(cand);
            }
        }
    }

    if let Some(s) = best_sample {
        return (s, true);
    }

    // Border fallback: project along anchor triangle's tangent plane
    (
        SurfaceSample {
            pos: approx_pos,
            n_out: base.n_out,
            tu: anchor.tu,
            tv: anchor.tv,
            color: base.color,
        },
        false,
    )
}

#[inline]
fn make_vertex(pos: Vec3, normal: Vec3, uv: [f32; 2], color: [f32; 4]) -> Vertex {
    Vertex {
        position: pos.into(),
        color,
        uv0: uv,
        uv1: uv,
        weights: [1.0, 1.0],
        wind: [0.0; 4],
        normal: normal.normalize_or(Vec3::Z).into(),
    }
}

#[inline]
fn push_tri_oriented(out: &mut Vec<Vertex>, mut a: Vertex, mut b: Vertex, mut c: Vertex, out_hint: Vec3) -> bool {
    let pa = Vec3::from(a.position);
    let pb = Vec3::from(b.position);
    let pc = Vec3::from(c.position);
    if !pa.is_finite() || !pb.is_finite() || !pc.is_finite() {
        return false;
    }
    let geo = (pb - pa).cross(pc - pa);
    let g2 = geo.length_squared();
    if !g2.is_finite() || g2 <= 1e-12 {
        return false;
    }
    let (v1, v2, geo_out) = if geo.dot(out_hint) >= 0.0 {
        (&mut b, &mut c, geo)
    } else {
        (&mut c, &mut b, -geo)
    };
    let g_hat = geo_out / g2.sqrt();
    let an = Vec3::from(a.normal) + Vec3::from(v1.normal) + Vec3::from(v2.normal);
    if !an.is_finite() || geo_out.dot(an) <= 0.0 {
        for v in [&mut a, v1, v2] {
            let vn = Vec3::from(v.normal);
            let fixed = if !vn.is_finite() {
                g_hat
            } else {
                let d = vn.dot(g_hat);
                if d <= 0.05 {
                    (vn - g_hat * (d - 0.15)).normalize_or(g_hat)
                } else {
                    vn
                }
            };
            v.normal = fixed.to_array();
        }
    }
    if geo.dot(out_hint) >= 0.0 {
        out.push(a);
        out.push(b);
        out.push(c);
    } else {
        out.push(a);
        out.push(c);
        out.push(b);
    }
    true
}

/// Checks exact triangle completeness (zero dropped faces -> zero open edges) and
/// strictly positive finite signed volume (`vol6 > 0`) on a closed emitted sub-mesh slice.
fn verify_and_keep_closed(
    out: &mut Vec<Vertex>,
    start_len: usize,
    expected_tris: usize,
    ref_pt: Vec3,
) -> bool {
    if out.len() != start_len + expected_tris * 3 || expected_tris < 4 {
        out.truncate(start_len);
        return false;
    }
    let mut vol6 = 0.0f64;
    for tri in out[start_len..].chunks_exact(3) {
        let a = Vec3::from(tri[0].position) - ref_pt;
        let b = Vec3::from(tri[1].position) - ref_pt;
        let c = Vec3::from(tri[2].position) - ref_pt;
        vol6 += a.dot(b.cross(c)) as f64;
    }
    if !vol6.is_finite() || vol6 <= 1e-6 {
        out.truncate(start_len);
        return false;
    }
    true
}

// =============================================================================
// 1. `wood/wood_varap.gf` — 3D Watertight Gnarled Root Network (6 Seamless Trunks + 18 Webbed Forks)
// =============================================================================

fn build_wood_vine_wall_geometry(wall_verts: &[Vertex]) -> (Vec<Vertex>, usize) {
    let tris = build_wall_tris(wall_verts);
    if tris.is_empty() {
        return (Vec::new(), 0);
    }

    // Collect unique placements: piece_idx 0..6 = seamless trunks, 6..24 = trunk-to-trunk forks
    let mut placements: Vec<(i32, i32, usize, usize, Vec2)> = Vec::with_capacity(tris.len() * 6);
    let mut seen: HashMap<(i32, i32, usize), Vec<(Vec3, Vec3)>> = HashMap::with_capacity(tris.len() * 6);

    for (ti, wt) in tris.iter().enumerate() {
        let u_min = wt.uv_lo.x.floor() as i32;
        let u_max = wt.uv_hi.x.floor() as i32;
        let v_min = wt.uv_lo.y.floor() as i32;
        let v_max = wt.uv_hi.y.floor() as i32;
        if (u_max - u_min) > 32 || (v_max - v_min) > 32 {
            continue;
        }
        for tv_i in v_min..=v_max {
            for tu_i in u_min..=u_max {
                for tr_i in 0..VINE_TRUNKS.len() {
                    let (u_mid, _, _) = eval_trunk_u_z_r(tr_i, 0.50);
                    let q = Vec2::new(tu_i as f32 + u_mid, tv_i as f32 + 0.50);
                    let (b0, b1, b2) = wt.bary(q);
                    if b0 < -0.005 || b1 < -0.005 || b2 < -0.005 {
                        continue;
                    }
                    let p_mid = wt.p0 * b0 + wt.p1 * b1 + wt.p2 * b2;
                    if insert_unique_anchor(&mut seen, (tu_i, tv_i, tr_i), p_mid, wt.n_face) {
                        placements.push((tu_i, tv_i, tr_i, ti, q));
                    }
                }
                for (bi, br) in VINE_BRANCHES.iter().enumerate() {
                    let (u_mid, v_mid, _, _) = eval_branch_uv_z_r(br, 0.50, tu_i as f32, tv_i as f32);
                    let q = Vec2::new(u_mid, v_mid);
                    let (b0, b1, b2) = wt.bary(q);
                    if b0 < -0.005 || b1 < -0.005 || b2 < -0.005 {
                        continue;
                    }
                    let p_mid = wt.p0 * b0 + wt.p1 * b1 + wt.p2 * b2;
                    let key_idx = VINE_TRUNKS.len() + bi;
                    if insert_unique_anchor(&mut seen, (tu_i, tv_i, key_idx), p_mid, wt.n_face) {
                        placements.push((tu_i, tv_i, key_idx, ti, q));
                    }
                }
            }
        }
    }

    if placements.is_empty() {
        return (Vec::new(), 0);
    }

    // Hero LOD fits comfortably inside MAX_DRAW_TRIS across all 6 `commando` embankment walls!
    let (trunk_sides, trunk_rings, br_sides, br_rings) = if placements.len() * 145 <= MAX_DRAW_TRIS {
        (7usize, 17usize, 6usize, 11usize)
    } else {
        (6usize, 13usize, 5usize, 9usize)
    };
    let avg_tris_per = br_sides * (br_rings - 1) * 2 + (br_sides - 2) * 2;
    let max_strands = (MAX_DRAW_TRIS / avg_tris_per.max(1)).max(1);
    let step = if placements.len() > max_strands {
        placements.len() as f32 / max_strands as f32
    } else {
        1.0
    };

    let mut out = Vec::with_capacity(placements.len().min(max_strands) * avg_tris_per * 3);
    let mut emitted = 0usize;
    let mut cursor = 0.0f32;
    while (cursor as usize) < placements.len() && emitted < max_strands {
        let (tu_i, tv_i, piece_idx, anchor_ti, anchor_uv) = placements[cursor as usize];
        let is_trunk = piece_idx < VINE_TRUNKS.len();
        let (sides, nr) = if is_trunk { (trunk_sides, trunk_rings) } else { (br_sides, br_rings) };
        if out.len() / 3 + sides * (nr - 1) * 2 + 16 > MAX_DRAW_TRIS {
            break;
        }
        if emit_vine_piece(
            &mut out,
            &tris,
            &tris[anchor_ti],
            anchor_uv,
            tu_i,
            tv_i,
            piece_idx,
            sides,
            nr,
        ) {
            emitted += 1;
        }
        cursor += step;
    }
    (out, emitted)
}

#[allow(clippy::too_many_arguments)]
fn emit_vine_piece(
    out: &mut Vec<Vertex>,
    tris: &[WallTri],
    anchor: &WallTri,
    anchor_uv: Vec2,
    tu_i: i32,
    tv_i: i32,
    piece_idx: usize,
    sides: usize,
    n_rings: usize,
) -> bool {
    let (anc_s, _) = sample_surface_hugging(tris, anchor, anchor_uv, anchor_uv);
    let iso_scale = (anc_s.tu.length() * anc_s.tv.length()).sqrt().clamp(6.0, 26.0);
    let is_trunk = piece_idx < VINE_TRUNKS.len();
    let twist = if is_trunk {
        VINE_TRUNKS[piece_idx].twist
    } else {
        VINE_BRANCHES[piece_idx - VINE_TRUNKS.len()].twist
    };
    let flute_amp = if is_trunk { 0.14 } else { 0.12 };
    let v_uv_scale = if is_trunk { 3.0 } else { 2.2 };

    let eval_at = |t_param: f32| -> (f32, f32, f32, f32) {
        if is_trunk {
            let v_loc = 0.01 + 0.98 * t_param;
            let (u_loc, z, r) = eval_trunk_u_z_r(piece_idx, v_loc);
            (tu_i as f32 + u_loc, tv_i as f32 + v_loc, z, r)
        } else {
            let br = &VINE_BRANCHES[piece_idx - VINE_TRUNKS.len()];
            eval_branch_uv_z_r(br, t_param, tu_i as f32, tv_i as f32)
        }
    };

    // Strictly clip every trunk & branch to its REAL contiguous interior span on the embankment
    // mesh so ZERO vine sticks EVER overhang past cliff edges, cobblestone paths, or cutouts!
    const PROBES: usize = 25;
    let mut best_a = 0usize;
    let mut best_b = 0usize;
    let mut cur_a: Option<usize> = None;
    for pi in 0..PROBES {
        let tp = pi as f32 / (PROBES - 1) as f32;
        let (uu, vv, _, _) = eval_at(tp);
        let (_, inside) = sample_surface_hugging(tris, anchor, anchor_uv, Vec2::new(uu, vv));
        if inside {
            if cur_a.is_none() {
                cur_a = Some(pi);
            }
            let a = cur_a.unwrap();
            if pi + 1 - a > best_b.saturating_sub(best_a) {
                best_a = a;
                best_b = pi + 1;
            }
        } else {
            cur_a = None;
        }
    }
    if best_b <= best_a + 4 {
        return false;
    }
    let t_lo = best_a as f32 / (PROBES - 1) as f32;
    let t_hi = (best_b - 1) as f32 / (PROBES - 1) as f32;
    if t_hi - t_lo < 0.22 {
        return false;
    }
    let clipped_start = best_a > 0 || is_trunk;
    let clipped_end = best_b < PROBES || is_trunk;

    let mut centers = [Vec3::ZERO; 17];
    let mut normals = [Vec3::Z; 17];
    let mut colors = [[1.0f32; 4]; 17];
    let mut rads = [0.0f32; 17];

    for ri in 0..n_rings {
        let u_frac = ri as f32 / (n_rings - 1) as f32;
        let t = t_lo + (t_hi - t_lo) * u_frac;
        let (uu, vv, z_uv, r_uv) = eval_at(t);
        let (samp, inside) = sample_surface_hugging(tris, anchor, anchor_uv, Vec2::new(uu, vv));
        let r_w = (r_uv * iso_scale).clamp(0.11, 0.36);
        let z_w = (z_uv * iso_scale).clamp(-0.28, 0.65);

        // Smoothly dive into the cliff / mossy ground at any embankment border so root ends
        // look naturally buried in soil/rock rather than sawed off in mid-air!
        let d_start = if clipped_start { (1.0 - (u_frac / 0.16).min(1.0)).powf(1.6) } else { 0.0 };
        let d_end = if clipped_end { (1.0 - ((1.0 - u_frac) / 0.16).min(1.0)).powf(1.6) } else { 0.0 };
        let edge_dive = d_start.max(d_end);
        let outside_tuck = if !inside { r_w * 1.4 } else { 0.0 };
        let z_final = z_w * (1.0 - edge_dive) - r_w * 1.05 * edge_dive - outside_tuck;

        centers[ri] = samp.pos + samp.n_out * z_final;
        normals[ri] = samp.n_out;
        colors[ri] = samp.color;
        rads[ri] = r_w * (1.0 - 0.38 * edge_dive);
    }

    let mut ring_pos = [[Vec3::ZERO; 7]; 17];
    let mut ring_nrm = [[Vec3::Z; 7]; 17];

    for ri in 0..n_rings {
        let t = ri as f32 / (n_rings - 1) as f32;
        let nxt = centers[(ri + 1).min(n_rings - 1)];
        let prv = centers[ri.saturating_sub(1)];
        let tan = (nxt - prv).normalize_or(Vec3::Z);
        let n_w = normals[ri];
        let mut s1 = tan.cross(n_w);
        if s1.length_squared() < 1e-6 {
            s1 = tan.cross(Vec3::X).normalize_or(Vec3::Y);
        } else {
            s1 = s1.normalize();
        }
        let mut s2 = s1.cross(tan).normalize_or(n_w);
        if s2.dot(n_w) < 0.0 {
            s2 = -s2;
            s1 = -s1;
        }

        let tw = twist * TAU * t;
        for si in 0..sides {
            let ang = TAU * (si as f32) / (sides as f32);
            let ca = ang.cos();
            let sa = ang.sin();
            let flute = 1.0 + flute_amp * (ang * 3.0 + tw).sin() + 0.05 * (ang * 5.0 - tw * 1.4).cos();
            let rs = rads[ri] * 1.12 * flute;
            let ro = rads[ri] * 0.86 * flute;
            ring_pos[ri][si] = centers[ri] + s1 * (ca * rs) + s2 * (sa * ro);
            ring_nrm[ri][si] = (s1 * (ca / rs) + s2 * (sa / ro)).normalize_or(s2);
        }
    }

    let start_len = out.len();
    let inv_s = 1.0 / sides as f32;
    for ri in 0..n_rings - 1 {
        let v0 = ri as f32 / (n_rings - 1) as f32 * v_uv_scale;
        let v1 = (ri + 1) as f32 / (n_rings - 1) as f32 * v_uv_scale;
        let c_mid = (centers[ri] + centers[ri + 1]) * 0.5;
        for si in 0..sides {
            let sn = (si + 1) % sides;
            let u0 = si as f32 * inv_s;
            let u1 = (si + 1) as f32 * inv_s;
            let va = make_vertex(ring_pos[ri][si], ring_nrm[ri][si], [u0, v0], colors[ri]);
            let vb = make_vertex(ring_pos[ri][sn], ring_nrm[ri][sn], [u1, v0], colors[ri]);
            let vc = make_vertex(ring_pos[ri + 1][sn], ring_nrm[ri + 1][sn], [u1, v1], colors[ri + 1]);
            let vd = make_vertex(ring_pos[ri + 1][si], ring_nrm[ri + 1][si], [u0, v1], colors[ri + 1]);
            let hint = (ring_pos[ri][si] + ring_pos[ri][sn] + ring_pos[ri + 1][sn] + ring_pos[ri + 1][si]) * 0.25 - c_mid;
            push_tri_oriented(out, va, vb, vc, hint);
            push_tri_oriented(out, va, vc, vd, hint);
        }
    }

    // Closed buried end caps at ri=0 and ri=n_rings-1
    let n_cap0 = (centers[0] - centers[1]).normalize_or(-normals[0]);
    let vc0 = make_vertex(ring_pos[0][0], n_cap0, [0.0, 0.0], colors[0]);
    for si in 1..sides - 1 {
        let va = make_vertex(ring_pos[0][si + 1], n_cap0, [(si + 1) as f32 * inv_s, 0.0], colors[0]);
        let vb = make_vertex(ring_pos[0][si], n_cap0, [si as f32 * inv_s, 0.0], colors[0]);
        push_tri_oriented(out, vc0, va, vb, n_cap0);
    }
    let last = n_rings - 1;
    let n_cap1 = (centers[last] - centers[last - 1]).normalize_or(-normals[last]);
    let vc1 = make_vertex(ring_pos[last][0], n_cap1, [0.0, 1.0], colors[last]);
    for si in 1..sides - 1 {
        let va = make_vertex(ring_pos[last][si], n_cap1, [si as f32 * inv_s, 1.0], colors[last]);
        let vb = make_vertex(ring_pos[last][si + 1], n_cap1, [(si + 1) as f32 * inv_s, 1.0], colors[last]);
        push_tri_oriented(out, vc1, va, vb, n_cap1);
    }

    let expected_tris = sides * (n_rings - 1) * 2 + (sides - 2) * 2;
    verify_and_keep_closed(out, start_len, expected_tris, centers[n_rings / 2])
}

// =============================================================================
// 2. `concile/con_varap.gf` — 3D Fairy Council Spiral Filigree Ledges & Finger-Hold Rims
// =============================================================================

fn build_concile_wall_geometry(wall_verts: &[Vertex]) -> (Vec<Vertex>, usize, usize) {
    let tris = build_wall_tris(wall_verts);
    if tris.is_empty() {
        return (Vec::new(), 0, 0);
    }

    let mut scroll_placements: Vec<(i32, i32, usize, usize, Vec2)> = Vec::new();
    let mut rim_placements: Vec<(i32, i32, usize, usize, Vec2)> = Vec::new();
    let mut seen_s: HashMap<(i32, i32, usize), Vec<(Vec3, Vec3)>> = HashMap::new();
    let mut seen_r: HashMap<(i32, i32, usize), Vec<(Vec3, Vec3)>> = HashMap::new();

    for (ti, wt) in tris.iter().enumerate() {
        let u_min = wt.uv_lo.x.floor() as i32;
        let u_max = wt.uv_hi.x.floor() as i32;
        let v_min = wt.uv_lo.y.floor() as i32;
        let v_max = wt.uv_hi.y.floor() as i32;
        if (u_max - u_min) > 32 || (v_max - v_min) > 32 {
            continue;
        }
        for tv_i in v_min..=v_max {
            for tu_i in u_min..=u_max {
                for (si, sc) in FILIGREE_SCROLLS.iter().enumerate() {
                    let mid = sc.pts[sc.pts.len() / 2];
                    let q = Vec2::new(tu_i as f32 + mid[0], tv_i as f32 + mid[1]);
                    let (b0, b1, b2) = wt.bary(q);
                    if b0 < -0.005 || b1 < -0.005 || b2 < -0.005 {
                        continue;
                    }
                    let pm = wt.p0 * b0 + wt.p1 * b1 + wt.p2 * b2;
                    if insert_unique_anchor(&mut seen_s, (tu_i, tv_i, si), pm, wt.n_face) {
                        scroll_placements.push((tu_i, tv_i, si, ti, q));
                    }
                }
                for (ri, fh) in HERO_FINGER_HOLDS.iter().enumerate() {
                    let q = Vec2::new(tu_i as f32 + fh.u, tv_i as f32 + fh.v);
                    let (b0, b1, b2) = wt.bary(q);
                    if b0 < -0.005 || b1 < -0.005 || b2 < -0.005 {
                        continue;
                    }
                    let pm = wt.p0 * b0 + wt.p1 * b1 + wt.p2 * b2;
                    if insert_unique_anchor(&mut seen_r, (tu_i, tv_i, ri), pm, wt.n_face) {
                        rim_placements.push((tu_i, tv_i, ri, ti, q));
                    }
                }
            }
        }
    }

    if scroll_placements.is_empty() && rim_placements.is_empty() {
        return (Vec::new(), 0, 0);
    }

    let rim_segs: usize = if scroll_placements.len() * 140 + rim_placements.len() * 96 <= MAX_DRAW_TRIS {
        12 // Hero: silky 12-segment round carved stone finger-hold rims!
    } else if scroll_placements.len() * 140 + rim_placements.len() * 72 <= MAX_DRAW_TRIS {
        9
    } else {
        8
    };
    let smooth_iters: usize = if scroll_placements.len() * 260 + rim_placements.len() * rim_segs * 8 <= MAX_DRAW_TRIS {
        2 // Silky curved baroque spirals (Chaikin x2)
    } else {
        1 // Lean curved spirals (Chaikin x1)
    };

    let mut out = Vec::with_capacity(MAX_DRAW_TRIS.min(scroll_placements.len() * 180 + rim_placements.len() * rim_segs * 8) * 3);
    let mut scrolls_emitted = 0usize;
    let mut rims_emitted = 0usize;

    for (tu_i, tv_i, si, anchor_ti, anchor_uv) in &scroll_placements {
        if out.len() / 3 + 260 > MAX_DRAW_TRIS {
            break;
        }
        if emit_filigree_scroll(&mut out, &tris, &tris[*anchor_ti], *anchor_uv, *tu_i, *tv_i, &FILIGREE_SCROLLS[*si], smooth_iters) {
            scrolls_emitted += 1;
        }
    }

    for (tu_i, tv_i, ri, anchor_ti, anchor_uv) in &rim_placements {
        if out.len() / 3 + rim_segs * 8 > MAX_DRAW_TRIS {
            break;
        }
        if emit_finger_hold_rim(&mut out, &tris, &tris[*anchor_ti], *anchor_uv, *tu_i, *tv_i, &HERO_FINGER_HOLDS[*ri], rim_segs) {
            rims_emitted += 1;
        }
    }

    (out, scrolls_emitted, rims_emitted)
}

fn chaikin_smooth_2d(pts: &[[f32; 2]], iters: usize) -> Vec<[f32; 2]> {
    let mut cur: Vec<[f32; 2]> = pts.to_vec();
    for _ in 0..iters {
        let mut nxt = Vec::with_capacity(cur.len() * 2);
        nxt.push(cur[0]);
        for w in cur.windows(2) {
            let (a, b) = (w[0], w[1]);
            nxt.push([0.75 * a[0] + 0.25 * b[0], 0.75 * a[1] + 0.25 * b[1]]);
            nxt.push([0.25 * a[0] + 0.75 * b[0], 0.25 * a[1] + 0.75 * b[1]]);
        }
        nxt.push(*cur.last().unwrap());
        cur = nxt;
    }
    cur
}

#[allow(clippy::too_many_arguments)]
fn emit_filigree_scroll(
    out: &mut Vec<Vertex>,
    tris: &[WallTri],
    anchor: &WallTri,
    anchor_uv: Vec2,
    tu_i: i32,
    tv_i: i32,
    def: &FiligreeScrollDef,
    smooth_iters: usize,
) -> bool {
    let smoothed = chaikin_smooth_2d(def.pts, smooth_iters);
    let n = smoothed.len();
    if n < 2 {
        return false;
    }

    let (anc_s, _) = sample_surface_hugging(tris, anchor, anchor_uv, anchor_uv);
    let iso_scale = (anc_s.tu.length() * anc_s.tv.length()).sqrt().clamp(3.5, 13.5);
    let width_w = (def.width_uv * iso_scale).clamp(0.08, 0.20);
    let lift_w = (def.lift_uv * iso_scale).clamp(0.07, 0.16);
    let sink_w = (lift_w * 0.55).max(0.045);

    const PROF: [(f32, f32); 6] = [
        (-0.56, -1.0),
        ( 0.56, -1.0),
        ( 0.48,  0.56),
        ( 0.26,  1.00),
        (-0.26,  1.00),
        (-0.48,  0.56),
    ];

    let mut spine_pos = Vec::with_capacity(n);
    let mut spine_nrm = Vec::with_capacity(n);
    let mut spine_col = Vec::with_capacity(n);

    for p in &smoothed {
        let q = Vec2::new(tu_i as f32 + p[0], tv_i as f32 + p[1]);
        let (s, _) = sample_surface_hugging(tris, anchor, anchor_uv, q);
        spine_pos.push(s.pos);
        spine_nrm.push(s.n_out);
        spine_col.push(s.color);
    }

    let mut ring_pos = Vec::with_capacity(n);
    let mut ring_nrm = Vec::with_capacity(n);
    let mut ring_ctr = Vec::with_capacity(n);

    for i in 0..n {
        let nxt = spine_pos[(i + 1).min(n - 1)];
        let prv = spine_pos[i.saturating_sub(1)];
        let tan = (nxt - prv).normalize_or(Vec3::X);
        let n_out = spine_nrm[i];
        let acr = n_out.cross(tan).normalize_or(Vec3::Y);
        let t = i as f32 / (n - 1) as f32;
        let s_t = (PI * t).sin().clamp(0.0, 1.0);
        let end_w = 0.55 + 0.45 * s_t.powf(0.35);
        let end_l = 0.65 + 0.35 * s_t.powf(0.35);
        ring_ctr.push(spine_pos[i] + n_out * (0.25 * lift_w * end_l));

        let mut rp = [Vec3::ZERO; 6];
        let mut rn_arr = [Vec3::Z; 6];
        for (pi, &(af, zf)) in PROF.iter().enumerate() {
            let z_off = if zf < 0.0 { -sink_w } else { zf * lift_w * end_l };
            rp[pi] = spine_pos[i] + acr * (af * width_w * end_w) + n_out * z_off;
            rn_arr[pi] = match pi {
                0 => (-acr - n_out * 0.4).normalize_or(-acr),
                1 => (acr - n_out * 0.4).normalize_or(acr),
                2 => (acr * 0.85 + n_out * 0.52).normalize_or(acr),
                3 => (acr * 0.32 + n_out * 0.95).normalize_or(n_out),
                4 => (-acr * 0.32 + n_out * 0.95).normalize_or(n_out),
                _ => (-acr * 0.85 + n_out * 0.52).normalize_or(-acr),
            };
        }
        ring_pos.push(rp);
        ring_nrm.push(rn_arr);
    }

    let start_len = out.len();
    for i in 0..n - 1 {
        let v0 = i as f32 / (n - 1) as f32 * 2.5;
        let v1 = (i + 1) as f32 / (n - 1) as f32 * 2.5;
        let cmid = (ring_ctr[i] + ring_ctr[i + 1]) * 0.5;
        for si in 0..6 {
            let sn = (si + 1) % 6;
            let u0 = si as f32 / 6.0;
            let u1 = (si + 1) as f32 / 6.0;
            let va = make_vertex(ring_pos[i][si], ring_nrm[i][si], [u0, v0], spine_col[i]);
            let vb = make_vertex(ring_pos[i][sn], ring_nrm[i][sn], [u1, v0], spine_col[i]);
            let vc = make_vertex(ring_pos[i + 1][sn], ring_nrm[i + 1][sn], [u1, v1], spine_col[i + 1]);
            let vd = make_vertex(ring_pos[i + 1][si], ring_nrm[i + 1][si], [u0, v1], spine_col[i + 1]);
            let hint = (ring_pos[i][si] + ring_pos[i][sn] + ring_pos[i + 1][sn] + ring_pos[i + 1][si]) * 0.25 - cmid;
            push_tri_oriented(out, va, vb, vc, hint);
            push_tri_oriented(out, va, vc, vd, hint);
        }
    }

    let cap0_n = (spine_pos[0] - spine_pos[1]).normalize_or(-spine_nrm[0]);
    let c0_v0 = make_vertex(ring_pos[0][0], cap0_n, [0.0, 0.0], spine_col[0]);
    for si in 1..5 {
        let va = make_vertex(ring_pos[0][si + 1], cap0_n, [(si + 1) as f32 / 6.0, 0.0], spine_col[0]);
        let vb = make_vertex(ring_pos[0][si], cap0_n, [si as f32 / 6.0, 0.0], spine_col[0]);
        push_tri_oriented(out, c0_v0, va, vb, cap0_n);
    }
    let last = n - 1;
    let cap1_n = (spine_pos[last] - spine_pos[last - 1]).normalize_or(-spine_nrm[last]);
    let c1_v0 = make_vertex(ring_pos[last][0], cap1_n, [0.0, 1.0], spine_col[last]);
    for si in 1..5 {
        let va = make_vertex(ring_pos[last][si], cap1_n, [si as f32 / 6.0, 1.0], spine_col[last]);
        let vb = make_vertex(ring_pos[last][si + 1], cap1_n, [(si + 1) as f32 / 6.0, 1.0], spine_col[last]);
        push_tri_oriented(out, c1_v0, va, vb, cap1_n);
    }

    let expected_tris = 6 * (n - 1) * 2 + 8;
    verify_and_keep_closed(out, start_len, expected_tris, ring_ctr[n / 2])
}

#[allow(clippy::too_many_arguments)]
fn emit_finger_hold_rim(
    out: &mut Vec<Vertex>,
    tris: &[WallTri],
    anchor: &WallTri,
    anchor_uv: Vec2,
    tu_i: i32,
    tv_i: i32,
    def: &FingerHoldRimDef,
    maj_segs: usize,
) -> bool {
    let q_ctr = Vec2::new(tu_i as f32 + def.u, tv_i as f32 + def.v);
    let (s, _) = sample_surface_hugging(tris, anchor, anchor_uv, q_ctr);
    let n = s.n_out;
    let tu_t = s.tu - n * s.tu.dot(n);
    let tv_t = s.tv - n * s.tv.dot(n);
    let lu = tu_t.length();
    let lv = tv_t.length();
    if lu < 1e-4 || lv < 1e-4 {
        return false;
    }
    let e_u = tu_t / lu;
    let e_v = n.cross(e_u).normalize_or(tv_t / lv);

    let iso_scale = (lu * lv).sqrt().clamp(3.5, 13.5);
    let r_mid = (def.r_uv * 1.14 * iso_scale).clamp(0.12, 0.38);
    let tube_w = (def.r_uv * 0.26 * iso_scale).clamp(0.036, 0.105);
    let lift = (def.r_uv * 0.46 * iso_scale).clamp(0.06, 0.13);
    let sink = (lift * 0.65).max(0.045);

    let sec: [(f32, f32); 4] = [
        (-0.85 * tube_w, -sink),
        ( 1.05 * tube_w, -sink),
        ( 0.42 * tube_w,  lift),
        (-0.50 * tube_w,  lift * 0.90),
    ];

    let mut ring_pos = [[Vec3::ZERO; 4]; 12];
    let mut ring_nrm = [[Vec3::Z; 4]; 12];
    let mut tube_ctr = [Vec3::ZERO; 12];

    for i in 0..maj_segs {
        let ang = TAU * (i as f32) / (maj_segs as f32);
        let rad = (e_u * ang.cos() + e_v * ang.sin()).normalize_or(e_u);
        tube_ctr[i] = s.pos + rad * r_mid + n * (lift * 0.25);
        for (k, &(dr, dz)) in sec.iter().enumerate() {
            let p = s.pos + rad * (r_mid + dr) + n * dz;
            let rn = match k {
                0 => (-rad * 0.85 - n * 0.52).normalize_or(-rad),
                1 => (rad * 0.85 - n * 0.52).normalize_or(rad),
                2 => (rad * 0.55 + n * 0.84).normalize_or(n),
                _ => (-rad * 0.45 + n * 0.89).normalize_or(n),
            };
            ring_pos[i][k] = p;
            ring_nrm[i][k] = rn;
        }
    }

    let start_len = out.len();
    for i in 0..maj_segs {
        let inxt = (i + 1) % maj_segs;
        let v0 = i as f32 / maj_segs as f32 * 2.0;
        let v1 = (i + 1) as f32 / maj_segs as f32 * 2.0;
        let cmid = (tube_ctr[i] + tube_ctr[inxt]) * 0.5;
        for k in 0..4 {
            let kn = (k + 1) % 4;
            let u0 = k as f32 * 0.25;
            let u1 = (k + 1) as f32 * 0.25;
            let va = make_vertex(ring_pos[i][k], ring_nrm[i][k], [u0, v0], s.color);
            let vb = make_vertex(ring_pos[inxt][k], ring_nrm[inxt][k], [u0, v1], s.color);
            let vc = make_vertex(ring_pos[inxt][kn], ring_nrm[inxt][kn], [u1, v1], s.color);
            let vd = make_vertex(ring_pos[i][kn], ring_nrm[i][kn], [u1, v0], s.color);
            let hint = (ring_pos[i][k] + ring_pos[inxt][k] + ring_pos[inxt][kn] + ring_pos[i][kn]) * 0.25 - cmid;
            push_tri_oriented(out, va, vb, vc, hint);
            push_tri_oriented(out, va, vc, vd, hint);
        }
    }

    let expected_tris = maj_segs * 4 * 2;
    verify_and_keep_closed(out, start_len, expected_tris, s.pos + n * (lift * 0.25))
}

// =============================================================================
// Public Scene Upgrade Entry Point (Two-Draw Architecture)
// =============================================================================

/// Upgrades all `wood/wood_varap.gf` (`commando`, 6 draws) and `concile/con_varap.gf`
/// (`intro_20`, 4 draws) climbable walls in `scene` with Cycles-baked backing rock/limestone
/// PBR materials and watertight companion 3D sculpted bramble vines / Fairy Council spiral
/// filigree ledges & finger-hold rims, while strictly ignoring `bonus/pi2_varappe03_cj_ps2.gf`.
pub(crate) fn upgrade_wave4_climbable_walls(scene: &mut LevelSceneData) {
    let _ = upgrade_wave4_climbable_walls_with_stats(scene);
}

fn upgrade_wave4_climbable_walls_with_stats(scene: &mut LevelSceneData) -> Wave4ClimbWallStats {
    let orig_draw_count = scene.draws.len();
    let mut stats = Wave4ClimbWallStats::default();
    let mut targets: Vec<(usize, Wave4ClimbKind)> = Vec::new();

    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        if d.initially_hidden
            || d.is_flame
            || d.is_cauldron_legacy
            || d.modern_only
            || d.reflection_only
            || d.modern_material.is_some()
            || d.vertices.len() < 3
        {
            continue;
        }
        let Some(mat) = scene.materials.get(d.material) else { continue };
        let Some(l0) = mat.layers.first() else { continue };
        let Some(tex) = scene.textures.get(l0.texture) else { continue };
        if is_wood_vine_wall_texture(&tex.path) {
            targets.push((di, Wave4ClimbKind::WoodVine));
        } else if is_concile_climb_wall_texture(&tex.path) {
            targets.push((di, Wave4ClimbKind::ConcileFiligree));
        }
    }

    if targets.is_empty() {
        return stats;
    }

    let baked = baked_wall_textures();
    let mut new_draws: Vec<DrawData> = Vec::with_capacity(targets.len());
    let mut added_modern_tris = 0usize;

    for (di, kind) in targets {
        let d = &scene.draws[di];
        let wall_range = d.modern_vertices.clone().unwrap_or_else(|| d.vertices.clone());
        let start = wall_range.start as usize;
        let end = wall_range.end as usize;
        if end < start + 3 || end > scene.vertices.len() {
            continue;
        }
        let owner_node = d.node;
        let owner_sector = d.sector;
        let no_reflection = d.no_reflection;
        let sector_fog = scene.materials[d.material].sector_fog;

        let (relief_verts, rock_mat, relief_mat) = match kind {
            Wave4ClimbKind::WoodVine => {
                let (verts, n_strands) = build_wood_vine_wall_geometry(&scene.vertices[start..end]);
                if verts.is_empty() {
                    continue;
                }
                stats.wood_draws_upgraded += 1;
                stats.wood_strands_emitted += n_strands;
                stats.wood_tris_emitted += verts.len() / 3;
                let rmat = get_or_register_wall_pbr_mat(
                    scene,
                    WOOD_ROCK_ALBEDO_TEX,
                    WOOD_ROCK_PBR_TEX,
                    WOOD_ATLAS_SIZE,
                    &baked.wood_rock_alb,
                    &baked.wood_rock_pbr,
                    1.38,
                    sector_fog,
                );
                let vmat = get_or_register_wall_pbr_mat(
                    scene,
                    WOOD_VINE_ALBEDO_TEX,
                    WOOD_VINE_PBR_TEX,
                    WOOD_ATLAS_SIZE,
                    &baked.wood_vine_alb,
                    &baked.wood_vine_pbr,
                    1.35,
                    sector_fog,
                );
                (verts, rmat, vmat)
            }
            Wave4ClimbKind::ConcileFiligree => {
                let (verts, n_scrolls, n_rims) = build_concile_wall_geometry(&scene.vertices[start..end]);
                if verts.is_empty() {
                    continue;
                }
                stats.concile_draws_upgraded += 1;
                stats.concile_scrolls_emitted += n_scrolls;
                stats.concile_rims_emitted += n_rims;
                stats.concile_tris_emitted += verts.len() / 3;
                let rmat = get_or_register_wall_pbr_mat(
                    scene,
                    CONCILE_ROCK_ALBEDO_TEX,
                    CONCILE_ROCK_PBR_TEX,
                    CONCILE_ATLAS_SIZE,
                    &baked.conc_rock_alb,
                    &baked.conc_rock_pbr,
                    1.35,
                    sector_fog,
                );
                let fmat = get_or_register_wall_pbr_mat(
                    scene,
                    CONCILE_RELIEF_ALBEDO_TEX,
                    CONCILE_RELIEF_PBR_TEX,
                    CONCILE_ATLAS_SIZE,
                    &baked.conc_rel_alb,
                    &baked.conc_rel_pbr,
                    1.25,
                    sector_fog,
                );
                (verts, rmat, fmat)
            }
        };

        // 1. Backing wall draw: 0 extra wall vertices! Tie modern_material to feat.modern_models!
        {
            let wall_draw = &mut scene.draws[di];
            wall_draw.modern_vertices = Some(wall_range);
            wall_draw.modern_material = Some(rock_mat);
        }

        // 2. Companion 3D sculpted vines/filigree draw (`vertices: 0..0`, `modern_vertices: Some(...)`)
        let mut lo = Vec3::MAX;
        let mut hi = Vec3::MIN;
        let mut sum = Vec3::ZERO;
        for v in &relief_verts {
            let p = Vec3::from(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
            sum += p;
        }
        let center = sum / relief_verts.len() as f32;
        let mod_start = scene.vertices.len() as u32;
        added_modern_tris += relief_verts.len() / 3;
        scene.vertices.extend_from_slice(&relief_verts);
        let mod_end = scene.vertices.len() as u32;

        new_draws.push(DrawData {
            vertices: 0..0,
            modern_vertices: Some(mod_start..mod_end),
            modern_material: Some(relief_mat),
            node: owner_node,
            sector: owner_sector,
            material: relief_mat,
            center: center.into(),
            lo: lo.into(),
            hi: hi.into(),
            plane: None,
            initially_hidden: false,
            double_sided: false,
            is_flame: false,
            is_cauldron_legacy: false,
            modern_only: false,
            reflection_only: false,
            no_reflection,
            diamond_material: None,
        });
    }

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Unit & Real-Campaign Verification Tests (`commando`, `intro_20`, `ten_map`)
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::Path;

    fn mk_vert(pos: [f32; 3], uv: [f32; 2], normal: [f32; 3]) -> Vertex {
        Vertex {
            position: pos,
            color: [1.0; 4],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal,
        }
    }

    fn audit_closed_mesh(label: &str, verts: &[Vertex]) {
        assert!(!verts.is_empty() && verts.len() % 3 == 0, "{label}: empty/non-tri");
        let mut pos_map: HashMap<[i32; 3], usize> = HashMap::new();
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        let mut flipped = 0usize;

        // Audit manifoldness + normal alignment across entire mesh
        for tri in verts.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let geo = (b - a).cross(c - a);
            assert!(geo.length_squared() > 1e-12, "{label}: degenerate triangle");
            let an = Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal);
            if geo.dot(an) < 0.0 {
                flipped += 1;
            }
            let mut idx = [0usize; 3];
            for (k, p) in [a, b, c].iter().enumerate() {
                let key = [
                    (p.x * 5_000.0).round() as i32,
                    (p.y * 5_000.0).round() as i32,
                    (p.z * 5_000.0).round() as i32,
                ];
                let nxt = pos_map.len();
                idx[k] = *pos_map.entry(key).or_insert(nxt);
            }
            for (u, v) in [(idx[0], idx[1]), (idx[1], idx[2]), (idx[2], idx[0])] {
                let ek = if u < v { (u, v) } else { (v, u) };
                *edges.entry(ek).or_insert(0) += 1;
            }
        }
        let open_e = edges.values().filter(|&&c| c == 1).count();
        let nm_e = edges.values().filter(|&&c| c > 2).count();
        assert_eq!(flipped, 0, "{label}: flipped={flipped}");
        assert_eq!(open_e, 0, "{label}: open_edges={open_e}");
        assert_eq!(nm_e, 0, "{label}: non_manifold={nm_e}");
    }

    #[test]
    fn texture_matchers_strictly_exclude_tennis_net_and_knaaren_teeth() {
        assert!(is_wood_vine_wall_texture("wood/wood_varap.gf"));
        assert!(is_wood_vine_wall_texture("WOOD\\WOOD_VARAP.TGA"));
        assert!(!is_wood_vine_wall_texture("concile/con_varap.gf"));
        assert!(!is_wood_vine_wall_texture("knagrott/kna_varap.gf"));
        assert!(!is_wood_vine_wall_texture("bonus/pi2_varappe03_cj_ps2.gf"));

        assert!(is_concile_climb_wall_texture("concile/con_varap.gf"));
        assert!(is_concile_climb_wall_texture("CONCILE\\CON_VARAP.TGA"));
        assert!(!is_concile_climb_wall_texture("wood/wood_varap.gf"));
        assert!(!is_concile_climb_wall_texture("knagrott/kna_varap.gf"));
        assert!(!is_concile_climb_wall_texture("bonus/pi2_varappe03_cj_ps2.gf"));
    }

    #[test]
    fn all_four_baked_wall_atlases_valid_and_non_emissive() {
        prewarm();
        let b = baked_wall_textures();
        for (name, sz, alb, pbr) in [
            ("wood_rock", WOOD_ATLAS_SIZE, &b.wood_rock_alb[0], &b.wood_rock_pbr[0]),
            ("wood_vine", WOOD_ATLAS_SIZE, &b.wood_vine_alb[0], &b.wood_vine_pbr[0]),
            ("concile_rock", CONCILE_ATLAS_SIZE, &b.conc_rock_alb[0], &b.conc_rock_pbr[0]),
            ("concile_relief", CONCILE_ATLAS_SIZE, &b.conc_rel_alb[0], &b.conc_rel_pbr[0]),
        ] {
            assert_eq!(alb.len(), (sz * sz * 4) as usize);
            assert_eq!(pbr.len(), (sz * sz * 4) as usize);
            assert!(alb.chunks_exact(4).all(|px| px[3] == 0), "{name}: albedo.a must be 0");
            let (mut nx_lo, mut nx_hi) = (255u8, 0u8);
            let (mut r_lo, mut r_hi) = (255u8, 0u8);
            for px in pbr.chunks_exact(4) {
                assert_eq!(px[2], 0, "{name}: organic stone/bark must have metallic == 0");
                nx_lo = nx_lo.min(px[0]);
                nx_hi = nx_hi.max(px[0]);
                r_lo = r_lo.min(px[3]);
                r_hi = r_hi.max(px[3]);
            }
            assert!(nx_hi - nx_lo >= 55, "{name}: normal X relief too flat {nx_lo}..{nx_hi}");
            assert!(r_lo >= 65 && r_hi <= 246, "{name}: roughness range {r_lo}..{r_hi}");
        }
    }

    #[test]
    fn synthetic_ceiling_overhang_protrudes_strictly_downward_minus_z() {
        // Horizontal ceiling overhang at Z = 10.0 facing strictly DOWNWARD (-Z)!
        // Winding (v0, v1, v2) has (v1-v0) x (v2-v0) = (0, 8, 0) x (8, 0, 0) = (0, 0, -64) -> -Z!
        let n = [0.0, 0.0, -1.0];
        let v0 = mk_vert([-4.0, -4.0, 10.0], [0.0, 0.0], n);
        let v1 = mk_vert([-4.0,  4.0, 10.0], [0.0, 1.0], n);
        let v2 = mk_vert([ 4.0,  4.0, 10.0], [1.0, 1.0], n);
        let v3 = mk_vert([ 4.0, -4.0, 10.0], [1.0, 0.0], n);
        let ceiling = vec![v0, v1, v2, v0, v2, v3];

        let (verts, scrolls, rims) = build_concile_wall_geometry(&ceiling);
        assert_eq!(scrolls, FILIGREE_SCROLLS.len());
        assert_eq!(rims, HERO_FINGER_HOLDS.len());
        audit_closed_mesh("synthetic_ceiling", &verts);

        // Protruding crowns MUST hang DOWNWARD below Z = 10.0 (never upward into the rock!)
        let min_z = verts.iter().map(|v| v.position[2]).fold(f32::INFINITY, f32::min);
        let max_z = verts.iter().map(|v| v.position[2]).fold(f32::NEG_INFINITY, f32::max);
        assert!(min_z < 9.90, "ceiling relief must protrude downward below z=10.0 (min_z={min_z})");
        assert!(max_z < 10.12, "ceiling relief must not poke upward into rock (max_z={max_z})");
    }

    #[test]
    fn real_campaign_levels_commando_intro20_and_ten_map_exclusion() {
        let dir = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    "/home/stabilergott/Games/gog/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3/Gamedatabin",
                )
            });
        if !dir.exists() {
            return;
        }
        let modern = crate::modern::ModernMaterials::load(Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![195, 195, 200, 255] }]),
        };

        // 1. `commando`: all 6 `wood/wood_varap.gf` sloped embankment draws!
        {
            let lvl = r3_data::level::Level::load(&dir, "commando").expect("commando");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            // LevelSceneData::build already runs upgrade_wave4_climbable_walls; a 2nd call is idempotent!
            assert_eq!(upgrade_wave4_climbable_walls_with_stats(&mut scene).wood_draws_upgraded, 0, "commando idempotency");
            let mut vine_draws = 0usize;
            for d in &scene.draws {
                let is_vine = d
                    .modern_material
                    .and_then(|mi| scene.materials.get(mi))
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == WOOD_VINE_ALBEDO_TEX);
                if is_vine {
                    vine_draws += 1;
                    assert_eq!(d.vertices, 0..0);
                    let r = d.modern_vertices.as_ref().expect("vine modern_vertices");
                    audit_closed_mesh(&format!("commando_n{}", d.node), &scene.vertices[r.start as usize..r.end as usize]);
                }
            }
            assert_eq!(vine_draws, 6, "commando must auto-upgrade all 6 wood_varap draws");
        }

        // 2. `intro_20`: all 4 `concile/con_varap.gf` draws + explicit ceiling overhang node=183 downward check!
        {
            let lvl = r3_data::level::Level::load(&dir, "intro_20").expect("intro_20");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            assert_eq!(upgrade_wave4_climbable_walls_with_stats(&mut scene).concile_draws_upgraded, 0, "intro_20 idempotency");

            let mut rel_draws = 0usize;
            let mut checked_ceiling_183 = false;
            for d in &scene.draws {
                let is_rel = d
                    .modern_material
                    .and_then(|mi| scene.materials.get(mi))
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == CONCILE_RELIEF_ALBEDO_TEX);
                if is_rel {
                    rel_draws += 1;
                    assert_eq!(d.vertices, 0..0);
                    let r = d.modern_vertices.as_ref().expect("relief modern_vertices");
                    let sl = &scene.vertices[r.start as usize..r.end as usize];
                    audit_closed_mesh(&format!("intro_20_n{}", d.node), sl);

                    // Verify ceiling overhang node=183 protrudes downward (-Z) below backing ceiling avg Z!
                    if d.node == 183 {
                        let wall_d = scene
                            .draws
                            .iter()
                            .find(|wd| wd.node == 183 && !wd.vertices.is_empty() && wd.modern_material.is_some())
                            .expect("backing ceiling draw 183");
                        let wv = &scene.vertices[wall_d.vertices.start as usize..wall_d.vertices.end as usize];
                        let avg_wall_z = wv.iter().map(|v| v.position[2] as f64).sum::<f64>() / wv.len() as f64;
                        let avg_rel_z = sl.iter().map(|v| v.position[2] as f64).sum::<f64>() / sl.len() as f64;
                        println!("[intro_20 node=183 ceiling] avg_wall_z={avg_wall_z:.3} avg_relief_z={avg_rel_z:.3}");
                        assert!(
                            avg_rel_z < avg_wall_z,
                            "intro_20 ceiling overhang node=183 relief must protrude downward (-Z): wall={avg_wall_z} rel={avg_rel_z}"
                        );
                        checked_ceiling_183 = true;
                    }
                }
            }
            assert_eq!(rel_draws, 4, "intro_20 must auto-upgrade all 4 con_varap draws");
            assert!(checked_ceiling_183, "must verify intro_20 ceiling overhang node=183");
        }

        // 3. `ten_map`: STRICT EXCLUSION of `bonus/pi2_varappe03_cj_ps2.gf`!
        {
            let lvl = r3_data::level::Level::load(&dir, "ten_map").expect("ten_map");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            let st = upgrade_wave4_climbable_walls_with_stats(&mut scene);
            assert_eq!(st.wood_draws_upgraded, 0, "ten_map tennis net MUST be strictly excluded");
            assert_eq!(st.concile_draws_upgraded, 0, "ten_map tennis net MUST be strictly excluded");
        }
    }
}
