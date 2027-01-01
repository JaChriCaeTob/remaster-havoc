//! High-fidelity Cycles-baked **Wave 5 Track W5-A: Hoodlum HQ Armory & Industrial Props Kit**
//! (`factory_props_wave5`): upgrades static industrial props and armory weapon racks across
//! `Fact_22`, `Fact_40`, `Fact_50`, and `Fact_55` referencing:
//!
//! 1. **`factory/fac_lantern1.gf`** (`Fact_40`, `Fact_50` — 9 hanging lanterns):
//!    - Sculpted weathered-oak & riveted black cast-iron pentagonal industrial lantern with
//!      wall-mount timber boom arm and 5 recessed glowing crimson-red slits (`albedo.a > 0`
//!      strictly on slits only, `0` on timber/iron!).
//!    - **Critical Safety Guard:** strictly gated on `n_tris % 169 == 0`, the exact 10-CC
//!      sorted signature `[7, 8, 16, 16, 16, 16, 16, 18, 22, 34]`, and exact `3×4` affine
//!      fit (`norm_rms < 0.08`) so flat red warning glow strips (`Fact_40 nodes 290/291`)
//!      remain 100% untouched!
//! 2. **`Fact_50` Static Armory Weapon Racks (55 weapons — zero-sculpt reuse of existing PBR assets!):**
//!    - `charact/bouclius_shield.gf` (14 wall shields `52v/100t`): exact `3×4` affine fit
//!      reusing `assets/bouclius_shield.obj` + `assets/gear_sculta_{albedo,pbr}.png`.
//!    - `charact/cagsniper_gun.gf` (29 rifle racks & stacked clusters across 7 exact templates
//!      `60t`, `62t`, `74t`, `124t_a/b`, `216t`, `408t`): exact `3×4` affine fit placing
//!      1..7 aligned `assets/hoodlum_blunderbuss.obj` instances + `assets/hoodlum_weapons_{albedo,pbr}.png`.
//!    - `charact/cagbaffe_baffe.gf` (12 split `36t handle + 72t head` slap-paddles): paired
//!      into `108t` and affine-fitted to `assets/slapdash_paddle.obj` + `assets/slapdash_paddle_{albedo,pbr}.png`.
//! 3. **`factory/fac_truck.gf`** (`Fact_55` — 16 aerial hanging hexagonal bomb-bottle carts):
//!    - Sculpted walkable hexagonal timber-framed cart packed with recessed glossy 3D purple
//!      Hoodboom bomb flasks, antique-gold harness bands & tattered linen lashings, plus
//!      riveted overhead C-yoke crane hanger (`64t` carts + `41t`/`39t` yokes = 16/16 carts!).
//! 4. **`factory/fac_brasero.gf`** (`Fact_22` — 4 pierced cast-iron fire braziers):
//!    - Hammered blackened cast-iron fire urn on 4 splayed forged legs with glowing ember
//!      bed and 10 pierced firelight pinholes (`albedo.a > 0` on embers/pinholes only!).
//! 5. **`factory/fac_target.gf`** (`Fact_50` — 7 shooting-range target boards):
//!    - Beveled weathered oak plank target board with forged iron corner brackets & rear
//!      mounting rail clamp, dynamically selecting all 4 authentic Rayman 3 target quadrants
//!      (Q0 Rayman spiky hair, Q1 Globox, Q2 Bégoniax decoy, Q3 Floppy-eared Rayman) by
//!      inspecting each draw's top-down UV quadrant `(u_mid >= 0.5, v_mid >= 0.5)`!
//! 6. **`factory/fac_boxguns.gf` & `factory/fac_boxguns_02.gf`** (`Fact_55` 20 tapered
//!    frustums + `Fact_50` 49 slatted rifle crates):
//!    - Exact 8-corner trilinear hexahedral warp (`fac_boxguns.gf`) and 4-fold vertical-wall
//!      OBB fit (`fac_boxguns_02.gf`, skipping tiny `2t` planar scraps cleanly via hybrid
//!      draw!) with multi-bay horizontal/vertical subdivision so slats & packed 3D
//!      blunderbuss barrels never stretch on wide or tall warehouse crates!
//! 7. **Industrial Hardware Kit (`fac_steemwall.gf`, `fac_dipstick.gf`, `fac_controlboard.gf`):**
//!    - `fac_steemwall.gf` (`Fact_55`, 12/12 hammered-copper 4-slat louvered exhaust cowls
//!      with verdigris patina, supporting both `n159` and Y-mirrored `n160` orientations).
//!    - `fac_dipstick.gf` (`Fact_50`, 9 complete antique-brass pressure gauges + standpipes
//!      with crisp porcelain dials & crimson needles, leaving non-gauge `n165`/`n210` intact).
//!    - `fac_controlboard.gf` (`Fact_55 node=163`, hero 3-wing Hoodlum HQ control console
//!      with giant red panic button, speaker grille, rubber horn, spiral dial, bolted floor
//!      treadplate & 4×4 bank of glowing orange-red indicator lamps in `albedo.a`!).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{
    DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

// --- Kit 1: Hanging Industrial Lantern & Aerial Bomb-Bottle Cart ---
const LANTERN_OBJ: &str = include_str!("../../assets/w5a_fac_lantern1.obj");
const TRUCK_CART_OBJ: &str = include_str!("../../assets/w5a_fac_truck_cart.obj");
const TRUCK_YOKE_OBJ: &str = include_str!("../../assets/w5a_fac_truck_yoke.obj");
const LANTERN_TRUCK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5a_lantern_truck_albedo.png");
const LANTERN_TRUCK_PBR_PNG: &[u8] = include_bytes!("../../assets/w5a_lantern_truck_pbr.png");

// --- Kit 2: Industrial Hardware Kit (Brazier, Copper Vent, Brass Gauge, Control Console) ---
const BRASERO_OBJ: &str = include_str!("../../assets/w5a_fac_brasero.obj");
const STEEMWALL_OBJ: &str = include_str!("../../assets/w5a_fac_steemwall.obj");
const DIPSTICK_HEAD_OBJ: &str = include_str!("../../assets/w5a_fac_dipstick_head.obj");
const DIPSTICK_STEM_OBJ: &str = include_str!("../../assets/w5a_fac_dipstick_stem.obj");
const CONTROLBOARD_OBJ: &str = include_str!("../../assets/w5a_fac_controlboard.obj");
const HARDWARE_KIT_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5a_hardware_kit_albedo.png");
const HARDWARE_KIT_PBR_PNG: &[u8] = include_bytes!("../../assets/w5a_hardware_kit_pbr.png");

// --- Kit 3: 4-Quadrant Shooting-Range Target Board ---
const TARGET_OBJ: &str = include_str!("../../assets/w5a_fac_target.obj");
const TARGET_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5a_target_albedo.png");
const TARGET_PBR_PNG: &[u8] = include_bytes!("../../assets/w5a_target_pbr.png");

// --- Kit 4: Slatted Blunderbuss Shipping Crate ---
const BOXGUNS_CRATE_OBJ: &str = include_str!("../../assets/w5a_boxguns_crate.obj");
const BOXGUNS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/w5a_boxguns_albedo.png");
const BOXGUNS_PBR_PNG: &[u8] = include_bytes!("../../assets/w5a_boxguns_pbr.png");

// --- Zero-Sculpt Reused Existing Armory Weapon Assets (Fact_50 Racks) ---
const BOUCLIUS_SHIELD_OBJ: &str = include_str!("../../assets/bouclius_shield.obj");
const GEAR_SCULTA_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/gear_sculta_albedo.png");
const GEAR_SCULTA_PBR_PNG: &[u8] = include_bytes!("../../assets/gear_sculta_pbr.png");

const BLUNDERBUSS_OBJ: &str = include_str!("../../assets/hoodlum_blunderbuss.obj");
const WEAPONS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodlum_weapons_albedo.png");
const WEAPONS_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodlum_weapons_pbr.png");

const SLAPDASH_PADDLE_OBJ: &str = include_str!("../../assets/slapdash_paddle.obj");
const SLAPDASH_PADDLE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/slapdash_paddle_albedo.png");
const SLAPDASH_PADDLE_PBR_PNG: &[u8] = include_bytes!("../../assets/slapdash_paddle_pbr.png");

const ATLAS_SIZE: u32 = 1024;

// Dedicated W5-A static-scene texture paths (keeps static PBR materials, sector fog,
// and whole-scene idempotency cleanly isolated from dynamic character slots).
const W5A_LANTERN_TRUCK_ALBEDO_PATH: &str = "procedural/w5a_lantern_truck_albedo.gf";
const W5A_LANTERN_TRUCK_PBR_PATH: &str = "procedural/w5a_lantern_truck_pbr.gf";
const W5A_HARDWARE_KIT_ALBEDO_PATH: &str = "procedural/w5a_hardware_kit_albedo.gf";
const W5A_HARDWARE_KIT_PBR_PATH: &str = "procedural/w5a_hardware_kit_pbr.gf";
const W5A_TARGET_ALBEDO_PATH: &str = "procedural/w5a_target_albedo.gf";
const W5A_TARGET_PBR_PATH: &str = "procedural/w5a_target_pbr.gf";
const W5A_BOXGUNS_ALBEDO_PATH: &str = "procedural/w5a_boxguns_albedo.gf";
const W5A_BOXGUNS_PBR_PATH: &str = "procedural/w5a_boxguns_pbr.gf";
const W5A_ARMORY_SHIELD_ALBEDO_PATH: &str = "procedural/w5a_armory_shield_albedo.gf";
const W5A_ARMORY_SHIELD_PBR_PATH: &str = "procedural/w5a_armory_shield_pbr.gf";
const W5A_ARMORY_GUN_ALBEDO_PATH: &str = "procedural/w5a_armory_gun_albedo.gf";
const W5A_ARMORY_GUN_PBR_PATH: &str = "procedural/w5a_armory_gun_pbr.gf";
const W5A_ARMORY_PADDLE_ALBEDO_PATH: &str = "procedural/w5a_armory_paddle_albedo.gf";
const W5A_ARMORY_PADDLE_PBR_PATH: &str = "procedural/w5a_armory_paddle_pbr.gf";

const ALL_W5A_ALBEDO_PATHS: [&str; 7] = [
    W5A_LANTERN_TRUCK_ALBEDO_PATH,
    W5A_HARDWARE_KIT_ALBEDO_PATH,
    W5A_TARGET_ALBEDO_PATH,
    W5A_BOXGUNS_ALBEDO_PATH,
    W5A_ARMORY_SHIELD_ALBEDO_PATH,
    W5A_ARMORY_GUN_ALBEDO_PATH,
    W5A_ARMORY_PADDLE_ALBEDO_PATH,
];

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
const MAX_NORMALIZED_RMS: f64 = 0.08;
/// Minimum absolute affine linear determinant rejecting collapsed fits.
const MIN_ABS_DET: f64 = 1e-4;
/// Position-welding quantization scale (`5mm` = `200.0` ticks/unit) for CC decomposition.
const CC_WELD_SCALE: f32 = 200.0;
/// Exact sorted 10-CC triangle signature for a genuine `fac_lantern1.gf` lantern (169 tris).
const LANTERN_CC_SIG: [usize; 10] = [7, 8, 16, 16, 16, 16, 16, 18, 22, 34];

#[inline]
fn matches_gf_or_tga(path: &str, stem: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    for ext in [".gf", ".tga"] {
        let tail = format!("{stem}{ext}");
        if norm == tail || norm.ends_with(&format!("/{tail}")) {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PropFamily {
    Lantern,
    ArmoryShield,
    ArmoryGun,
    ArmoryPaddle,
    Truck,
    Brasero,
    Target,
    BoxGunsHex,
    BoxGunsObb,
    Steemwall,
    Dipstick,
    Controlboard,
}

impl PropFamily {
    fn from_tex_path(path: &str) -> Option<Self> {
        if matches_gf_or_tga(path, "factory/fac_lantern1") {
            Some(Self::Lantern)
        } else if matches_gf_or_tga(path, "charact/bouclius_shield") {
            Some(Self::ArmoryShield)
        } else if matches_gf_or_tga(path, "charact/cagsniper_gun") {
            Some(Self::ArmoryGun)
        } else if matches_gf_or_tga(path, "charact/cagbaffe_baffe") {
            Some(Self::ArmoryPaddle)
        } else if matches_gf_or_tga(path, "factory/fac_truck") {
            Some(Self::Truck)
        } else if matches_gf_or_tga(path, "factory/fac_brasero") {
            Some(Self::Brasero)
        } else if matches_gf_or_tga(path, "factory/fac_target") {
            Some(Self::Target)
        } else if matches_gf_or_tga(path, "factory/fac_boxguns") {
            Some(Self::BoxGunsHex)
        } else if matches_gf_or_tga(path, "factory/fac_boxguns_02") {
            Some(Self::BoxGunsObb)
        } else if matches_gf_or_tga(path, "factory/fac_steemwall") {
            Some(Self::Steemwall)
        } else if matches_gf_or_tga(path, "factory/fac_dipstick") {
            Some(Self::Dipstick)
        } else if matches_gf_or_tga(path, "factory/fac_controlboard") {
            Some(Self::Controlboard)
        } else {
            None
        }
    }

    fn atlas(self) -> AtlasKind {
        match self {
            Self::Lantern | Self::Truck => AtlasKind::LanternTruck,
            Self::Brasero | Self::Steemwall | Self::Dipstick | Self::Controlboard => {
                AtlasKind::HardwareKit
            }
            Self::Target => AtlasKind::Target,
            Self::BoxGunsHex | Self::BoxGunsObb => AtlasKind::BoxGuns,
            Self::ArmoryShield => AtlasKind::ArmoryShield,
            Self::ArmoryGun => AtlasKind::ArmoryGun,
            Self::ArmoryPaddle => AtlasKind::ArmoryPaddle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtlasKind {
    LanternTruck,
    HardwareKit,
    Target,
    BoxGuns,
    ArmoryShield,
    ArmoryGun,
    ArmoryPaddle,
}

impl AtlasKind {
    fn paths(self) -> (&'static str, &'static str) {
        match self {
            Self::LanternTruck => (W5A_LANTERN_TRUCK_ALBEDO_PATH, W5A_LANTERN_TRUCK_PBR_PATH),
            Self::HardwareKit => (W5A_HARDWARE_KIT_ALBEDO_PATH, W5A_HARDWARE_KIT_PBR_PATH),
            Self::Target => (W5A_TARGET_ALBEDO_PATH, W5A_TARGET_PBR_PATH),
            Self::BoxGuns => (W5A_BOXGUNS_ALBEDO_PATH, W5A_BOXGUNS_PBR_PATH),
            Self::ArmoryShield => (W5A_ARMORY_SHIELD_ALBEDO_PATH, W5A_ARMORY_SHIELD_PBR_PATH),
            Self::ArmoryGun => (W5A_ARMORY_GUN_ALBEDO_PATH, W5A_ARMORY_GUN_PBR_PATH),
            Self::ArmoryPaddle => (W5A_ARMORY_PADDLE_ALBEDO_PATH, W5A_ARMORY_PADDLE_PBR_PATH),
        }
    }

    fn look(self) -> (f32, f32, bool) {
        // (emissive_boost, normal_strength, repeat_u)
        // Note: `emissive_boost >= 0.5` activates baked `PbrCharacter` shading on static
        // level draws; non-emissive atlases carry strictly `albedo.a == 0`.
        match self {
            Self::LanternTruck => (2.4, 1.25, false),
            Self::HardwareKit => (2.5, 1.25, false),
            Self::Target => (0.65, 1.22, false),
            Self::BoxGuns => (0.65, 1.25, false),
            Self::ArmoryShield => (0.65, 1.20, false),
            // Blunderbuss strips A/B1/B2 wrap periodically in U via `unwrap_tri_u`.
            Self::ArmoryGun => (0.65, 1.15, true),
            Self::ArmoryPaddle => (0.65, 1.18, false),
        }
    }
}

// =============================================================================
// Baked OBJ & Analytical Sculta OBJ Parsers
// =============================================================================

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
}

fn parse_baked_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(512);
    let mut normals = Vec::with_capacity(1536);
    let mut uvs = Vec::with_capacity(2048);
    let mut tris = Vec::with_capacity(1024);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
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
                tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    ParsedBakedObj { positions, normals, uvs, tris }
}

/// Flattened tri-soup with precomputed analytical UVs for zero-sculpt reused Sculta assets
/// (`bouclius_shield.obj` & `hoodlum_blunderbuss.obj`).
struct PrecomputedMesh {
    /// Per-triangle corners: `(position, normal, uv)`.
    tris: Vec<[(Vec3, Vec3, [f32; 2]); 3]>,
}

#[inline]
fn ping_pong(t: f32) -> f32 {
    let m = t.rem_euclid(2.0);
    if m <= 1.0 { m } else { 2.0 - m }
}

#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

#[inline]
fn remap_tile(u: f32, v: f32, rect: (f32, f32, f32, f32)) -> [f32; 2] {
    let (u0, u1, v0, v1) = rect;
    [
        u0 + u.clamp(0.0, 1.0) * (u1 - u0),
        v0 + v.clamp(0.0, 1.0) * (v1 - v0),
    ]
}

fn triplanar_uv(p: Vec3, n: Vec3, scale: f32, rect: (f32, f32, f32, f32)) -> [f32; 2] {
    let an = n.abs();
    let (raw_u, raw_v) = if an.z >= an.x && an.z >= an.y {
        (p.x * scale, p.y * scale)
    } else if an.x >= an.y {
        (p.y * scale, -p.z * scale)
    } else {
        (p.x * scale, -p.z * scale)
    };
    remap_tile(ping_pong(raw_u), ping_pong(raw_v), rect)
}

fn parse_sculta_shield() -> PrecomputedMesh {
    const TILE_OAK: (f32, f32, f32, f32) = (0.004, 0.484, 0.004, 0.484);
    const TILE_UMBO: (f32, f32, f32, f32) = (0.004, 0.155, 0.516, 0.740);
    const TILE_STRAP: (f32, f32, f32, f32) = (0.176, 0.324, 0.516, 0.625);
    const TILE_IRON: (f32, f32, f32, f32) = (0.176, 0.324, 0.640, 0.740);

    let mut positions = Vec::with_capacity(800);
    let mut normals = Vec::with_capacity(1600);
    let mut raw_parts: Vec<(String, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut cur: Option<usize> = None;

    for raw in BOUCLIUS_SHIELD_OBJ.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(r) = line.strip_prefix("o ") {
            raw_parts.push((r.trim().to_string(), Vec::new()));
            cur = Some(raw_parts.len() - 1);
        } else if let Some(r) = line.strip_prefix("v ") {
            let mut it = r.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(r) = line.strip_prefix("vn ") {
            let mut it = r.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(r) = line.strip_prefix("f ") {
            let Some(pi) = cur else { continue };
            let mut fv = Vec::with_capacity(4);
            for tok in r.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    fv.push((vi - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                raw_parts[pi].1.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    let pkey = |p: Vec3| {
        (
            (p.x * 5000.0).round() as i32,
            (p.y * 5000.0).round() as i32,
            (p.z * 5000.0).round() as i32,
        )
    };
    let smooth_cos = 0.62f32;
    let mut tris = Vec::with_capacity(1500);

    for (name, rtris) in raw_parts {
        let mut acc: HashMap<(i32, i32, i32), Vec3> = HashMap::with_capacity(rtris.len());
        for tri in &rtris {
            let (p0, p1, p2) = (positions[tri[0].0], positions[tri[1].0], positions[tri[2].0]);
            let an = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *acc.entry(pkey(positions[vi])).or_insert(Vec3::ZERO) += an;
            }
        }
        for tri in rtris {
            let p0 = positions[tri[0].0];
            let p1 = positions[tri[1].0];
            let p2 = positions[tri[2].0];
            let fn_tri = (p1 - p0).cross(p2 - p0).normalize_or(normals[tri[0].1]);
            let mut out = [(Vec3::ZERO, Vec3::Z, [0.0; 2]); 3];
            for (ci, (vi, ni)) in tri.into_iter().enumerate() {
                let p = positions[vi];
                let rn = normals[ni];
                let sn = acc.get(&pkey(p)).copied().unwrap_or(rn).normalize_or(rn);
                let n = if rn.dot(sn) > smooth_cos { sn } else { rn };
                let uv = if name.starts_with("shield_plank_") {
                    let u = if fn_tri.x.abs() > 0.72 {
                        let lane = match name.as_str() {
                            "shield_plank_1" => 0.08,
                            "shield_plank_2" => 0.28,
                            "shield_plank_3" => 0.48,
                            "shield_plank_4" => 0.68,
                            _ => 0.88,
                        };
                        (lane + p.y * 0.28).clamp(0.0, 1.0)
                    } else {
                        ((p.x + 1.75) / 3.50).clamp(0.0, 1.0)
                    };
                    let v = ((1.72 - p.z) / 3.44).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_OAK)
                } else if name.starts_with("shield_batten_") {
                    let u = ping_pong((p.z + 1.1) * 0.65);
                    let v = ((p.x + 1.40) / 2.80).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_OAK)
                } else if name == "shield_umbo" {
                    let u = (0.5 + (p.x / 0.675) * 0.49).clamp(0.0, 1.0);
                    let v = (0.5 - (p.z / 0.675) * 0.49).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_UMBO)
                } else if name == "shield_strap_top" || name == "shield_strap_bot" {
                    let zc = if name == "shield_strap_top" { 0.84 } else { -0.84 };
                    let u = ((p.x + 1.46) / 2.92).clamp(0.0, 1.0);
                    let v = ((zc + 0.145 - p.z) / 0.29).clamp(0.0, 1.0);
                    remap_tile(u, v, TILE_STRAP)
                } else {
                    triplanar_uv(p, fn_tri, 1.1, TILE_IRON)
                };
                out[ci] = (p, n, uv);
            }
            tris.push(out);
        }
    }
    PrecomputedMesh { tris }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GunPartKind {
    Stock,
    BurlapWrap,
    BurlapForend,
    FunnelBarrel,
    MuzzleCollar,
    SpringCollar,
    Gauge,
    PressureCyl,
    TriggerGuard,
    SidePlate,
}

impl GunPartKind {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "gun_stock" => Some(Self::Stock),
            "gun_burlap_wrap" => Some(Self::BurlapWrap),
            "gun_burlap_forend" => Some(Self::BurlapForend),
            "gun_funnel_barrel" => Some(Self::FunnelBarrel),
            "gun_muzzle_collar" => Some(Self::MuzzleCollar),
            "gun_spring_collar" => Some(Self::SpringCollar),
            "gun_gauge" => Some(Self::Gauge),
            "gun_pressure_cyl" => Some(Self::PressureCyl),
            "gun_trigger_guard" => Some(Self::TriggerGuard),
            "gun_side_plate" => Some(Self::SidePlate),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::Stock | Self::TriggerGuard => 0.68,
            Self::FunnelBarrel | Self::MuzzleCollar | Self::PressureCyl => 0.48,
            _ => 0.56,
        }
    }
}

#[inline]
fn unwrap_tri_u(uvs: &mut [[f32; 2]; 3]) {
    let lo = uvs[0][0].min(uvs[1][0]).min(uvs[2][0]);
    let hi = uvs[0][0].max(uvs[1][0]).max(uvs[2][0]);
    if hi - lo > 0.5 {
        for uv in uvs.iter_mut() {
            if uv[0] < 0.5 {
                uv[0] += 1.0;
            }
        }
    }
}

#[inline]
fn barrel_axis_y(z: f32) -> f32 {
    0.148 - (z - 0.660) * 0.02094
}

fn compute_blunderbuss_tri_uvs(kind: GunPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        GunPartKind::FunnelBarrel => {
            let cy = barrel_axis_y(c.z);
            let radial = Vec3::new(c.x, c.y - cy, 0.0);
            let is_bore = c.z > 2.48
                && (navg.z > 0.72
                    || (radial.length_squared() > 1e-8
                        && navg.dot(radial.normalize()) < -0.25));
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let ya = barrel_axis_y(p[i].z);
                let dx = p[i].x;
                let dy = p[i].y - ya;
                if dx.hypot(dy) < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = (dx.atan2(-dy) / TAU).rem_euclid(1.0);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
                out[i][1] = if is_bore {
                    let t = ((p[i].z - 2.51) / 0.60).clamp(0.0, 1.0);
                    0.004 + t * 0.056
                } else {
                    let t = ((3.112 - p[i].z) / 1.35).clamp(0.0, 1.0);
                    0.150 + t * 0.096
                };
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        GunPartKind::MuzzleCollar => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u = (p[i].x.atan2(-(p[i].y - 0.102)) / TAU).rem_euclid(1.0);
                let t = ((3.09 - p[i].z) / 0.41).clamp(0.0, 1.0);
                out[i] = [u, 0.068 + t * 0.073];
            }
            unwrap_tri_u(&mut out);
            out
        }
        GunPartKind::Stock => {
            if c.z < -1.495 || (c.z < -1.44 && navg.z < -0.70) {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let tu = ((p[i].x + 0.17) / 0.34).clamp(0.05, 0.95);
                    let tv = ((p[i].y + 0.43) / 0.40).clamp(0.05, 0.95);
                    out[i] = [0.766 + tu * 0.230, 0.523 + tv * 0.231];
                }
                return out;
            }
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let y_mid = if p[i].z < -1.1 {
                    -0.23
                } else if p[i].z < -0.5 {
                    -0.04
                } else {
                    0.10
                };
                let u = (p[i].x.atan2(-(p[i].y - y_mid)) / TAU).rem_euclid(1.0);
                let t = ((0.88 - p[i].z) / 2.44).clamp(0.0, 1.0);
                out[i] = [u, 0.265 + t * 0.111];
            }
            unwrap_tri_u(&mut out);
            out
        }
        GunPartKind::BurlapWrap | GunPartKind::BurlapForend => {
            let is_fore = kind == GunPartKind::BurlapForend;
            let (z_lo, z_hi) = if is_fore { (0.255, 0.680) } else { (-1.370, -0.700) };
            let y_mid = if is_fore { 0.12 } else { -0.14 };
            let u_shift = if is_fore { 0.34 } else { 0.0 };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u = ((p[i].x.atan2(-(p[i].y - y_mid)) / TAU) + u_shift).rem_euclid(1.0);
                let t = ((z_hi - p[i].z) / (z_hi - z_lo)).clamp(0.0, 1.0);
                out[i] = [u, 0.394 + t * 0.111];
            }
            unwrap_tri_u(&mut out);
            out
        }
        GunPartKind::Gauge => {
            let (cy, cz) = (0.105f32, -0.175f32);
            let on_front = navg.x < -0.55;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let dz = (p[i].z - cz) / 0.118;
                let dy = -(p[i].y - cy) / 0.118;
                let (dx_c, dy_c) = if on_front {
                    (dz.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0))
                } else {
                    let r = dz.hypot(dy).max(1e-4);
                    ((dz / r) * 0.88, (dy / r) * 0.88)
                };
                out[i] = [0.11914 + dx_c * 0.11133, 0.63867 + dy_c * 0.11133];
            }
            out
        }
        GunPartKind::PressureCyl => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u_ang = ((p[i].x + 0.168).atan2(p[i].y - 0.105) / TAU).rem_euclid(1.0);
                let ut = ping_pong_u(u_ang, 2.0);
                let vt = ((p[i].z + 0.055) / 0.715).clamp(0.02, 0.98);
                out[i] = [0.254 + ut * 0.242, 0.523 + vt * 0.231];
            }
            out
        }
        GunPartKind::SpringCollar => {
            let is_ivory = c.z < 1.078 || (c.z > 1.316 && c.z < 1.446) || c.z > 1.682;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ya = barrel_axis_y(p[i].z);
                let u_ang = (p[i].x.atan2(-(p[i].y - ya)) / TAU).rem_euclid(1.0);
                let ut = ping_pong_u(u_ang, 4.0);
                if is_ivory {
                    let vt = if c.z < 1.15 {
                        ((p[i].z - 0.940) / 0.135).clamp(0.04, 0.96)
                    } else if c.z < 1.55 {
                        ((p[i].z - 1.318) / 0.125).clamp(0.04, 0.96)
                    } else {
                        ((p[i].z - 1.685) / 0.120).clamp(0.04, 0.96)
                    };
                    out[i] = [0.516 + ut * 0.230, 0.646 + vt * 0.108];
                } else {
                    let vt = if c.z < 1.35 {
                        ((p[i].z - 1.072) / 0.246).clamp(0.01, 0.99)
                    } else {
                        ((p[i].z - 1.442) / 0.246).clamp(0.01, 0.99)
                    };
                    out[i] = [0.516 + ut * 0.230, 0.523 + vt * 0.106];
                }
            }
            out
        }
        GunPartKind::TriggerGuard => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let tu = ((p[i].z + 0.58) / 0.32).clamp(0.22, 0.78);
                let tv = ((p[i].y + 0.28) / 0.22).clamp(0.24, 0.76);
                out[i] = [0.766 + tu * 0.230, 0.523 + tv * 0.231];
            }
            out
        }
        GunPartKind::SidePlate => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let tu = ((p[i].z + 0.26) / 0.65).clamp(0.04, 0.96);
                let tv = ((0.21 - p[i].y) / 0.20).clamp(0.04, 0.96);
                out[i] = [0.766 + tu * 0.230, 0.523 + tv * 0.231];
            }
            out
        }
    }
}

fn parse_sculta_blunderbuss() -> PrecomputedMesh {
    let mut positions = Vec::with_capacity(1100);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(GunPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut cur: Option<usize> = None;

    for raw in BLUNDERBUSS_OBJ.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(r) = line.strip_prefix("o ") {
            if let Some(kind) = GunPartKind::from_name(r.trim()) {
                raw_parts.push((kind, Vec::new()));
                cur = Some(raw_parts.len() - 1);
            } else {
                cur = None;
            }
        } else if let Some(r) = line.strip_prefix("v ") {
            let mut it = r.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(r) = line.strip_prefix("vn ") {
            let mut it = r.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(r) = line.strip_prefix("f ") {
            let Some(pi) = cur else { continue };
            let mut fv = Vec::with_capacity(4);
            for tok in r.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    fv.push((vi - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                raw_parts[pi].1.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    let pos_key = |p: Vec3| {
        (
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        )
    };
    let mut tris = Vec::with_capacity(2100);

    for (kind, rtris) in raw_parts {
        let mut smooth_acc: HashMap<(i32, i32, i32), Vec3> = HashMap::new();
        for tri in &rtris {
            let (p0, p1, p2) = (positions[tri[0].0], positions[tri[1].0], positions[tri[2].0]);
            let an = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *smooth_acc.entry(pos_key(positions[vi])).or_insert(Vec3::ZERO) += an;
            }
        }
        let crease = kind.crease_cos();
        for tri in rtris {
            let ps = [positions[tri[0].0], positions[tri[1].0], positions[tri[2].0]];
            let mut ns = [Vec3::Z; 3];
            for k in 0..3 {
                let rn = normals[tri[k].1];
                let sn = smooth_acc
                    .get(&pos_key(ps[k]))
                    .copied()
                    .unwrap_or(rn)
                    .normalize_or(rn);
                ns[k] = if rn.dot(sn) > crease { sn } else { rn };
            }
            let uvs = compute_blunderbuss_tri_uvs(kind, ps, ns);
            tris.push([(ps[0], ns[0], uvs[0]), (ps[1], ns[1], uvs[1]), (ps[2], ns[2], uvs[2])]);
        }
    }
    PrecomputedMesh { tris }
}

// =============================================================================
// Cached Parsed Meshes & Decoded 1024×1024 PBR Atlases (OnceLock)
// =============================================================================

struct ParsedFactoryMeshes {
    lantern: ParsedBakedObj,
    truck_cart: ParsedBakedObj,
    truck_yoke: ParsedBakedObj,
    brasero: ParsedBakedObj,
    steemwall: ParsedBakedObj,
    dipstick_head: ParsedBakedObj,
    dipstick_stem: ParsedBakedObj,
    controlboard: ParsedBakedObj,
    target: ParsedBakedObj,
    boxguns_crate: ParsedBakedObj,
    slapdash_paddle: ParsedBakedObj,
    bouclius_shield: PrecomputedMesh,
    hoodlum_blunderbuss: PrecomputedMesh,
}

fn parsed_meshes() -> &'static ParsedFactoryMeshes {
    static CACHE: OnceLock<ParsedFactoryMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedFactoryMeshes {
        lantern: parse_baked_obj(LANTERN_OBJ),
        truck_cart: parse_baked_obj(TRUCK_CART_OBJ),
        truck_yoke: parse_baked_obj(TRUCK_YOKE_OBJ),
        brasero: parse_baked_obj(BRASERO_OBJ),
        steemwall: parse_baked_obj(STEEMWALL_OBJ),
        dipstick_head: parse_baked_obj(DIPSTICK_HEAD_OBJ),
        dipstick_stem: parse_baked_obj(DIPSTICK_STEM_OBJ),
        controlboard: parse_baked_obj(CONTROLBOARD_OBJ),
        target: parse_baked_obj(TARGET_OBJ),
        boxguns_crate: parse_baked_obj(BOXGUNS_CRATE_OBJ),
        slapdash_paddle: parse_baked_obj(SLAPDASH_PADDLE_OBJ),
        bouclius_shield: parse_sculta_shield(),
        hoodlum_blunderbuss: parse_sculta_blunderbuss(),
    })
}

struct AtlasMips {
    albedo: Vec<Vec<u8>>,
    pbr: Vec<Vec<u8>>,
}

struct BakedAtlases {
    lantern_truck: AtlasMips,
    hardware_kit: AtlasMips,
    target: AtlasMips,
    boxguns: AtlasMips,
    armory_shield: AtlasMips,
    armory_gun: AtlasMips,
    armory_paddle: AtlasMips,
}

impl BakedAtlases {
    fn get(&self, kind: AtlasKind) -> &AtlasMips {
        match kind {
            AtlasKind::LanternTruck => &self.lantern_truck,
            AtlasKind::HardwareKit => &self.hardware_kit,
            AtlasKind::Target => &self.target,
            AtlasKind::BoxGuns => &self.boxguns,
            AtlasKind::ArmoryShield => &self.armory_shield,
            AtlasKind::ArmoryGun => &self.armory_gun,
            AtlasKind::ArmoryPaddle => &self.armory_paddle,
        }
    }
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
        png::ColorType::Rgb => {
            raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect()
        }
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE, "{label} width");
    assert_eq!(info.height, ATLAS_SIZE, "{label} height");
    Image { width: info.width, height: info.height, rgba }
}

fn decode_atlas(alb: &[u8], pbr: &[u8], label: &str) -> AtlasMips {
    let td0 = TextureData::from_images(vec![decode_rgba_png(alb, label)])
        .unwrap_or_else(|| panic!("{label} albedo mips"));
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr, label)])
        .unwrap_or_else(|| panic!("{label} pbr mips"));
    AtlasMips { albedo: td0.mips, pbr: td1.mips }
}

fn baked_atlases() -> &'static BakedAtlases {
    static CACHE: OnceLock<BakedAtlases> = OnceLock::new();
    CACHE.get_or_init(|| BakedAtlases {
        lantern_truck: decode_atlas(LANTERN_TRUCK_ALBEDO_PNG, LANTERN_TRUCK_PBR_PNG, "w5a_lantern_truck"),
        hardware_kit: decode_atlas(HARDWARE_KIT_ALBEDO_PNG, HARDWARE_KIT_PBR_PNG, "w5a_hardware_kit"),
        target: decode_atlas(TARGET_ALBEDO_PNG, TARGET_PBR_PNG, "w5a_target"),
        boxguns: decode_atlas(BOXGUNS_ALBEDO_PNG, BOXGUNS_PBR_PNG, "w5a_boxguns"),
        armory_shield: decode_atlas(GEAR_SCULTA_ALBEDO_PNG, GEAR_SCULTA_PBR_PNG, "w5a_armory_shield"),
        armory_gun: decode_atlas(WEAPONS_ALBEDO_PNG, WEAPONS_PBR_PNG, "w5a_armory_gun"),
        armory_paddle: decode_atlas(SLAPDASH_PADDLE_ALBEDO_PNG, SLAPDASH_PADDLE_PBR_PNG, "w5a_armory_paddle"),
    })
}

/// Pre-parses all Wave 5 Track W5-A Hoodlum HQ industrial prop & armory weapon OBJs and
/// decodes their 1024×1024 PBR atlases off the render thread for hitch-free level loads.
pub(crate) fn prewarm() {
    let _ = parsed_meshes();
    let _ = baked_atlases();
}

// =============================================================================
// Exact Centered f64 3×4 Least-Squares Affine Fit
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct AffineFit {
    a: [[f64; 3]; 3],
    t: [f64; 3],
    normal_mat: [[f64; 3]; 3],
    det: f64,
    norm_rms: f64,
}

impl AffineFit {
    #[inline]
    fn transform_point(&self, p: Vec3) -> Vec3 {
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        Vec3::new(
            (self.a[0][0] * x + self.a[0][1] * y + self.a[0][2] * z + self.t[0]) as f32,
            (self.a[1][0] * x + self.a[1][1] * y + self.a[1][2] * z + self.t[1]) as f32,
            (self.a[2][0] * x + self.a[2][1] * y + self.a[2][2] * z + self.t[2]) as f32,
        )
    }

    #[inline]
    fn transform_normal(&self, n: Vec3) -> Vec3 {
        let (x, y, z) = (n.x as f64, n.y as f64, n.z as f64);
        let nx = self.normal_mat[0][0] * x + self.normal_mat[0][1] * y + self.normal_mat[0][2] * z;
        let ny = self.normal_mat[1][0] * x + self.normal_mat[1][1] * y + self.normal_mat[1][2] * z;
        let nz = self.normal_mat[2][0] * x + self.normal_mat[2][1] * y + self.normal_mat[2][2] * z;
        Vec3::new(nx as f32, ny as f32, nz as f32).normalize_or(Vec3::Z)
    }

    /// Composes `self` (`template -> world`) with a row-major `3×4` local placement
    /// (`local_asset -> template`).
    fn compose_local(&self, m: &[[f32; 4]; 3]) -> Option<Self> {
        let mut a = [[0.0f64; 3]; 3];
        let mut t = self.t;
        for r in 0..3 {
            for c in 0..3 {
                a[r][c] = self.a[r][0] * m[0][c] as f64
                    + self.a[r][1] * m[1][c] as f64
                    + self.a[r][2] * m[2][c] as f64;
            }
            t[r] += self.a[r][0] * m[0][3] as f64
                + self.a[r][1] * m[1][3] as f64
                + self.a[r][2] * m[2][3] as f64;
        }
        let (normal_mat, det) = inv_transpose3(&a)?;
        Some(Self { a, t, normal_mat, det, norm_rms: self.norm_rms })
    }
}

fn local_yaw_scale_offset(yaw_deg: f32, scale: Vec3, offset: Vec3) -> [[f32; 4]; 3] {
    let (s, c) = yaw_deg.to_radians().sin_cos();
    [
        [c * scale.x, -s * scale.y, 0.0, offset.x],
        [s * scale.x, c * scale.y, 0.0, offset.y],
        [0.0, 0.0, scale.z, offset.z],
    ]
}

fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn inv_transpose3(m: &[[f64; 3]; 3]) -> Option<([[f64; 3]; 3], f64)> {
    let d = det3(m);
    if !d.is_finite() || d.abs() < MIN_ABS_DET {
        return None;
    }
    let inv_d = 1.0 / d;
    let c00 = (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv_d;
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]) * inv_d;
    let c02 = (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv_d;
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv_d;
    let c11 = (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_d;
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv_d;
    let c20 = (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_d;
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv_d;
    let c22 = (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_d;
    let nt = [[c00, c01, c02], [c10, c11, c12], [c20, c21, c22]];
    if nt.iter().flatten().all(|v| v.is_finite()) {
        Some((nt, d))
    } else {
        None
    }
}

fn solve_3x3_multi(mut lhs: [[f64; 3]; 3], mut rhs: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    for col in 0..3 {
        let mut piv = col;
        let mut best = lhs[col][col].abs();
        for r in (col + 1)..3 {
            let v = lhs[r][col].abs();
            if v > best {
                best = v;
                piv = r;
            }
        }
        if !best.is_finite() || best < 1e-12 {
            return None;
        }
        if piv != col {
            lhs.swap(col, piv);
            rhs.swap(col, piv);
        }
        let diag = lhs[col][col];
        for j in col..3 {
            lhs[col][j] /= diag;
        }
        for j in 0..3 {
            rhs[col][j] /= diag;
        }
        for r in 0..3 {
            if r == col {
                continue;
            }
            let f = lhs[r][col];
            for j in col..3 {
                lhs[r][j] -= f * lhs[col][j];
            }
            for j in 0..3 {
                rhs[r][j] -= f * rhs[col][j];
            }
        }
    }
    if rhs.iter().flatten().all(|v| v.is_finite()) {
        Some(rhs)
    } else {
        None
    }
}

fn fit_affine_with_order(
    tmpl_verts: &[[f32; 3]],
    tmpl_tris: &[[u8; 3]],
    dst_verts: &[Vertex],
    swap_12: bool,
) -> Option<AffineFit> {
    let n = dst_verts.len();
    if n != tmpl_tris.len() * 3 || n < 12 {
        return None;
    }
    let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };

    let mut s_mean = [0.0f64; 3];
    let mut d_mean = [0.0f64; 3];
    let mut d_lo = [f64::INFINITY; 3];
    let mut d_hi = [f64::NEG_INFINITY; 3];

    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            for axis in 0..3 {
                let sv = sp[axis] as f64;
                let dv = dp[axis] as f64;
                if !dv.is_finite() {
                    return None;
                }
                s_mean[axis] += sv;
                d_mean[axis] += dv;
                if dv < d_lo[axis] {
                    d_lo[axis] = dv;
                }
                if dv > d_hi[axis] {
                    d_hi[axis] = dv;
                }
            }
        }
    }
    let inv_n = 1.0 / (n as f64);
    for axis in 0..3 {
        s_mean[axis] *= inv_n;
        d_mean[axis] *= inv_n;
    }
    let dst_diag = ((d_hi[0] - d_lo[0]).powi(2)
        + (d_hi[1] - d_lo[1]).powi(2)
        + (d_hi[2] - d_lo[2]).powi(2))
    .sqrt();
    if !dst_diag.is_finite() || dst_diag < 1e-3 {
        return None;
    }

    let mut sts = [[0.0f64; 3]; 3];
    let mut std = [[0.0f64; 3]; 3];
    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            let sc = [
                sp[0] as f64 - s_mean[0],
                sp[1] as f64 - s_mean[1],
                sp[2] as f64 - s_mean[2],
            ];
            let dc = [
                dp[0] as f64 - d_mean[0],
                dp[1] as f64 - d_mean[1],
                dp[2] as f64 - d_mean[2],
            ];
            for r in 0..3 {
                for c_idx in 0..3 {
                    sts[r][c_idx] += sc[r] * sc[c_idx];
                    std[r][c_idx] += sc[r] * dc[c_idx];
                }
            }
        }
    }

    let x = solve_3x3_multi(sts, std)?;
    let a = [
        [x[0][0], x[1][0], x[2][0]],
        [x[0][1], x[1][1], x[2][1]],
        [x[0][2], x[1][2], x[2][2]],
    ];
    let (normal_mat, det) = inv_transpose3(&a)?;

    for col in 0..3 {
        let col_len = (a[0][col].powi(2) + a[1][col].powi(2) + a[2][col].powi(2)).sqrt();
        if !col_len.is_finite() || !(1e-3..=250.0).contains(&col_len) {
            return None;
        }
    }

    let t = [
        d_mean[0] - (a[0][0] * s_mean[0] + a[0][1] * s_mean[1] + a[0][2] * s_mean[2]),
        d_mean[1] - (a[1][0] * s_mean[0] + a[1][1] * s_mean[1] + a[1][2] * s_mean[2]),
        d_mean[2] - (a[2][0] * s_mean[0] + a[2][1] * s_mean[1] + a[2][2] * s_mean[2]),
    ];

    let mut err_sq_sum = 0.0f64;
    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            let (sx, sy, sz) = (sp[0] as f64, sp[1] as f64, sp[2] as f64);
            let px = a[0][0] * sx + a[0][1] * sy + a[0][2] * sz + t[0];
            let py = a[1][0] * sx + a[1][1] * sy + a[1][2] * sz + t[1];
            let pz = a[2][0] * sx + a[2][1] * sy + a[2][2] * sz + t[2];
            let ex = px - dp[0] as f64;
            let ey = py - dp[1] as f64;
            let ez = pz - dp[2] as f64;
            err_sq_sum += ex * ex + ey * ey + ez * ez;
        }
    }
    let norm_rms = (err_sq_sum * inv_n).sqrt() / dst_diag;
    if !norm_rms.is_finite() || norm_rms >= MAX_NORMALIZED_RMS {
        return None;
    }

    Some(AffineFit { a, t, normal_mat, det, norm_rms })
}

fn fit_best_order(
    tmpl_verts: &[[f32; 3]],
    tmpl_tris: &[[u8; 3]],
    dst_verts: &[Vertex],
) -> Option<AffineFit> {
    let direct = fit_affine_with_order(tmpl_verts, tmpl_tris, dst_verts, false);
    if let Some(fit) = direct {
        if fit.norm_rms < 0.01 {
            return Some(fit);
        }
    }
    let swapped = fit_affine_with_order(tmpl_verts, tmpl_tris, dst_verts, true);
    match (direct, swapped) {
        (Some(a), Some(b)) => Some(if a.norm_rms <= b.norm_rms { a } else { b }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn split_connected_components(verts: &[Vertex]) -> Vec<Vec<usize>> {
    let n_tris = verts.len() / 3;
    if n_tris == 0 {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..n_tris).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut first_tri_by_vkey: HashMap<[i64; 3], usize> = HashMap::with_capacity(n_tris * 2);
    for ti in 0..n_tris {
        for k in 0..3 {
            let p = verts[ti * 3 + k].position;
            let key = [
                (p[0] * CC_WELD_SCALE).round() as i64,
                (p[1] * CC_WELD_SCALE).round() as i64,
                (p[2] * CC_WELD_SCALE).round() as i64,
            ];
            if let Some(&prev_ti) = first_tri_by_vkey.get(&key) {
                let ra = find(&mut parent, ti);
                let rb = find(&mut parent, prev_ti);
                if ra != rb {
                    parent[ra] = rb;
                }
            } else {
                first_tri_by_vkey.insert(key, ti);
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    for ti in 0..n_tris {
        let r = find(&mut parent, ti);
        let entry = by_root.entry(r).or_insert_with(|| {
            order.push(r);
            Vec::new()
        });
        entry.push(ti);
    }
    order.into_iter().filter_map(|r| by_root.remove(&r)).collect()
}

fn component_vertex_color(verts: &[Vertex]) -> [f32; 4] {
    if verts.is_empty() {
        return [1.0; 4];
    }
    let mut sum = [0.0f64; 3];
    for v in verts {
        sum[0] += v.color[0] as f64;
        sum[1] += v.color[1] as f64;
        sum[2] += v.color[2] as f64;
    }
    let inv = 1.0 / (verts.len() as f64);
    [
        ((sum[0] * inv) as f32).clamp(0.74, 1.24),
        ((sum[1] * inv) as f32).clamp(0.74, 1.24),
        ((sum[2] * inv) as f32).clamp(0.74, 1.24),
        1.0,
    ]
}

// =============================================================================
// Geometry Emitters (Affine Baked OBJ, UV-Shifted Target, Precomputed Weapons,
// Trilinear 8-Corner Tapered Crate, 4-Fold Normal OBB Multi-Bay Crate)
// =============================================================================

fn append_baked_obj(
    out: &mut Vec<Vertex>,
    mesh: &ParsedBakedObj,
    fit: &AffineFit,
    color: [f32; 4],
    target_quad_shift: Option<[f32; 2]>,
) {
    out.reserve(mesh.tris.len() * 3);
    let order = if fit.det < 0.0 { [0usize, 2, 1] } else { [0, 1, 2] };
    for &tri in &mesh.tris {
        for &k in &order {
            let (vi, ti, ni) = tri[k];
            let wp = fit.transform_point(mesh.positions[vi]);
            let wn = fit.transform_normal(mesh.normals[ni]);
            let mut uv = mesh.uvs[ti];
            if let Some([du, dv]) = target_quad_shift {
                // Q0 painted plank island lives strictly inside top-down `[0..0.38, 0..0.38]`.
                if uv[0] < 0.38 && uv[1] < 0.38 {
                    uv[0] += du;
                    uv[1] += dv;
                }
            }
            out.push(Vertex {
                position: wp.into(),
                color,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
}

fn append_precomputed_mesh(
    out: &mut Vec<Vertex>,
    mesh: &PrecomputedMesh,
    fit: &AffineFit,
    color: [f32; 4],
) {
    out.reserve(mesh.tris.len() * 3);
    let order = if fit.det < 0.0 { [0usize, 2, 1] } else { [0, 1, 2] };
    for &tri in &mesh.tris {
        for &k in &order {
            let (lp, ln, uv) = tri[k];
            let wp = fit.transform_point(lp);
            let wn = fit.transform_normal(ln);
            out.push(Vertex {
                position: wp.into(),
                color,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
}

/// Detects top-down UV quadrant `(du, dv)` for a `fac_target.gf` board draw:
/// - Q0 (`u < 0.5, v < 0.5`): Rayman spiky hair -> `(0.00, 0.00)`
/// - Q1 (`u >= 0.5, v < 0.5`): Globox           -> `(0.38, 0.00)`
/// - Q2 (`u < 0.5, v >= 0.5`): Bégoniax decoy   -> `(0.00, 0.38)`
/// - Q3 (`u >= 0.5, v >= 0.5`): Floppy Rayman   -> `(0.38, 0.38)`
fn detect_target_quadrant_shift(verts: &[Vertex]) -> [f32; 2] {
    let (mut u_lo, mut u_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut v_lo, mut v_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in verts {
        if v.uv0[0].is_finite() && v.uv0[1].is_finite() {
            u_lo = u_lo.min(v.uv0[0]);
            u_hi = u_hi.max(v.uv0[0]);
            v_lo = v_lo.min(v.uv0[1]);
            v_hi = v_hi.max(v.uv0[1]);
        }
    }
    let u_mid = 0.5 * (u_lo + u_hi);
    let v_mid = 0.5 * (v_lo + v_hi);
    let du = if u_mid >= 0.5 { 0.38 } else { 0.0 };
    let dv = if v_mid >= 0.5 { 0.38 } else { 0.0 };
    [du, dv]
}

/// Fits an 8-corner tapered frustum (`factory/fac_boxguns.gf`, `8v/10t`) into an ordered
/// hexahedron `[c000, c100, c110, c010, c001, c101, c111, c011]` with positive Jacobian
/// and long horizontal edge along `U`, returning `(corners, nx_bays)`.
fn fit_tapered_hex8(cc_verts: &[Vertex]) -> Option<([Vec3; 8], usize)> {
    let mut umap: HashMap<[i64; 3], Vec3> = HashMap::new();
    for v in cc_verts {
        let p = Vec3::from(v.position);
        if !p.is_finite() {
            return None;
        }
        let key = [
            (p.x * 50.0).round() as i64,
            (p.y * 50.0).round() as i64,
            (p.z * 50.0).round() as i64,
        ];
        umap.insert(key, p);
    }
    if umap.len() != 8 {
        return None;
    }
    let mut pts: Vec<Vec3> = umap.into_values().collect();
    pts.sort_by(|a, b| a.z.total_cmp(&b.z));
    let mut bot = [pts[0], pts[1], pts[2], pts[3]];
    let top = [pts[4], pts[5], pts[6], pts[7]];

    let bc = (bot[0] + bot[1] + bot[2] + bot[3]) * 0.25;
    let tc = (top[0] + top[1] + top[2] + top[3]) * 0.25;
    bot.sort_by(|a, b| {
        (a.y - bc.y).atan2(a.x - bc.x).total_cmp(&(b.y - bc.y).atan2(b.x - bc.x))
    });
    if (bot[2] - bot[1]).length() > (bot[1] - bot[0]).length() {
        bot.rotate_left(1);
    }

    let mut top_ord = [Vec3::ZERO; 4];
    let mut used = [false; 4];
    for i in 0..4 {
        let mut best_j = 0;
        let mut best_d = f32::INFINITY;
        for j in 0..4 {
            if used[j] {
                continue;
            }
            let dx = top[j].x - bot[i].x;
            let dy = top[j].y - bot[i].y;
            let d = dx * dx + dy * dy;
            if d < best_d {
                best_d = d;
                best_j = j;
            }
        }
        used[best_j] = true;
        top_ord[i] = top[best_j];
    }

    let h = [bot[0], bot[1], bot[2], bot[3], top_ord[0], top_ord[1], top_ord[2], top_ord[3]];
    let du = ((h[1] - h[0]) + (h[2] - h[3]) + (h[5] - h[4]) + (h[6] - h[7])) * 0.25;
    let dv = ((h[3] - h[0]) + (h[2] - h[1]) + (h[7] - h[4]) + (h[6] - h[5])) * 0.25;
    let dw = tc - bc;
    if du.cross(dv).dot(dw) <= 1e-3 {
        return None;
    }
    let nx = ((du.length() / dv.length().max(0.1)).round() as usize).clamp(1, 3);
    Some((h, nx))
}

fn append_trilinear_hex_crate(
    out: &mut Vec<Vertex>,
    mesh: &ParsedBakedObj,
    h: &[Vec3; 8],
    nx: usize,
    color: [f32; 4],
) {
    out.reserve(mesh.tris.len() * 3 * nx);
    let inv_nx = 1.0 / nx as f32;
    for bi in 0..nx {
        let u_base = bi as f32 * inv_nx;
        for &tri in &mesh.tris {
            for &(vi, ti, ni) in &tri {
                let lp = mesh.positions[vi];
                let ln = mesh.normals[ni];
                let u = u_base + (lp.x * 0.5 + 0.5) * inv_nx;
                let v = lp.y * 0.5 + 0.5;
                let w = lp.z * 0.5 + 0.5;

                let p00 = h[0].lerp(h[1], u);
                let p10 = h[3].lerp(h[2], u);
                let p01 = h[4].lerp(h[5], u);
                let p11 = h[7].lerp(h[6], u);
                let p0 = p00.lerp(p10, v);
                let p1 = p01.lerp(p11, v);
                let wp = p0.lerp(p1, w);

                // Exact trilinear Jacobian cofactor normal transform (guaranteed outward!).
                let du = (h[1] - h[0]).lerp(h[2] - h[3], v).lerp((h[5] - h[4]).lerp(h[6] - h[7], v), w)
                    * (0.5 * inv_nx);
                let dv = (p10 - p00).lerp(p11 - p01, w) * 0.5;
                let dw = (p1 - p0) * 0.5;
                let wn = (dv.cross(dw) * ln.x + dw.cross(du) * ln.y + du.cross(dv) * ln.z)
                    .normalize_or(Vec3::Z);

                let uv = mesh.uvs[ti];
                out.push(Vertex {
                    position: wp.into(),
                    color,
                    uv0: uv,
                    uv1: uv,
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: wn.into(),
                });
            }
        }
    }
}

/// 4-fold vertical-wall-normal OBB fitter for `factory/fac_boxguns_02.gf` slatted crates:
/// recovers exact box yaw to `0.01°` even on perfect square crates, skips tiny `< 1.2m` /
/// `2t` planar scraps, and subdivides wide or double-stacked crates into square-proportioned
/// abutting crate bays flush to original bounds!
fn append_obb_boxguns_crate(
    out: &mut Vec<Vertex>,
    mesh: &ParsedBakedObj,
    cc_verts: &[Vertex],
    color: [f32; 4],
) -> bool {
    if cc_verts.len() < 24 {
        return false;
    }
    let (mut s4, mut c4, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
    for tri in cc_verts.chunks_exact(3) {
        let a = Vec3::from(tri[0].position);
        let b = Vec3::from(tri[1].position);
        let c = Vec3::from(tri[2].position);
        let g = (b - a).cross(c - a);
        let area2 = g.length();
        if area2 < 1e-5 {
            continue;
        }
        let n = g / area2;
        if n.z.abs() < 0.30 {
            let th = (n.y as f64).atan2(n.x as f64);
            let w = area2 as f64;
            s4 += w * (4.0 * th).sin();
            c4 += w * (4.0 * th).cos();
            wsum += w;
        }
    }
    if wsum < 1e-3 {
        return false;
    }
    let ang = 0.25 * s4.atan2(c4);
    let (sa, ca) = (ang.sin() as f32, ang.cos() as f32);
    let ex = Vec3::new(ca, sa, 0.0);
    let ey = Vec3::new(-sa, ca, 0.0);
    let ez = Vec3::Z;

    let (mut u0, mut u1) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut v0, mut v1) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut z0, mut z1) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in cc_verts {
        let p = Vec3::from(v.position);
        let u = p.dot(ex);
        let vv = p.dot(ey);
        u0 = u0.min(u);
        u1 = u1.max(u);
        v0 = v0.min(vv);
        v1 = v1.max(vv);
        z0 = z0.min(p.z);
        z1 = z1.max(p.z);
    }
    let (su, sv, sz) = (u1 - u0, v1 - v0, z1 - z0);
    if !su.is_finite() || !sv.is_finite() || !sz.is_finite() || su.min(sv).min(sz) < 1.2 {
        return false;
    }

    let (nx_u, nx_v) = if su >= sv {
        (((su / sv).round() as usize).clamp(1, 3), 1)
    } else {
        (1, ((sv / su).round() as usize).clamp(1, 3))
    };
    let short_h = su.min(sv);
    let nz = if sz > 4.6 && sz / short_h > 1.45 { 2 } else { 1 };

    let du_bay = su / nx_u as f32;
    let dv_bay = sv / nx_v as f32;
    let dz_bay = sz / nz as f32;
    let hu = du_bay * 0.5;
    let hv = dv_bay * 0.5;
    let hz = dz_bay * 0.5;

    out.reserve(mesh.tris.len() * 3 * nx_u * nx_v * nz);
    for iz in 0..nz {
        let cz = z0 + (iz as f32 + 0.5) * dz_bay;
        for iv in 0..nx_v {
            let cv = v0 + (iv as f32 + 0.5) * dv_bay;
            for iu in 0..nx_u {
                let cu = u0 + (iu as f32 + 0.5) * du_bay;
                let center = ex * cu + ey * cv + ez * cz;
                let mat = Mat4::from_cols(
                    (ex * hu).extend(0.0),
                    (ey * hv).extend(0.0),
                    (ez * hz).extend(0.0),
                    center.extend(1.0),
                );
                let nmat = Mat3::from_mat4(mat).inverse().transpose();
                for &tri in &mesh.tris {
                    for &(vi, ti, ni) in &tri {
                        let wp = mat.transform_point3(mesh.positions[vi]);
                        let wn = (nmat * mesh.normals[ni]).normalize_or(Vec3::Z);
                        let uv = mesh.uvs[ti];
                        out.push(Vertex {
                            position: wp.into(),
                            color,
                            uv0: uv,
                            uv1: uv,
                            weights: [1.0; 2],
                            wind: [0.0; 4],
                            normal: wn.into(),
                        });
                    }
                }
            }
        }
    }
    true
}

// =============================================================================
// Material & Texture Registration
// =============================================================================

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_atlas_material(
    scene: &mut LevelSceneData,
    kind: AtlasKind,
    sector_fog: SectorFogOverride,
) -> usize {
    let (alb_path, pbr_path) = kind.paths();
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

    let atlas = baked_atlases().get(kind);
    let tex0 = get_or_register_tex_slot(scene, alb_path, &atlas.albedo);
    let tex1 = get_or_register_tex_slot(scene, pbr_path, &atlas.pbr);
    let (emissive_boost, normal_strength, repeat_u) = kind.look();
    let wrap = Wrap { repeat_u, repeat_v: false, mirror_u: false, mirror_v: false };

    let mat_slot = scene.materials.len();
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
            emissive_boost,
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

// =============================================================================
// Per-Family Dispatchers & Main Scene Upgrade Entry Point
// =============================================================================

/// Summary statistics for Wave 5 Track W5-A Hoodlum HQ prop & armory upgrades.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FactoryW5Stats {
    pub draws_upgraded: usize,
    pub hybrid_draws: usize,
    pub lanterns: usize,
    pub armory_shields: usize,
    pub armory_gun_clusters: usize,
    pub armory_rifles_placed: usize,
    pub armory_paddles: usize,
    pub truck_carts: usize,
    pub truck_yokes: usize,
    pub braseros: usize,
    pub targets: usize,
    pub boxguns_hex: usize,
    pub boxguns_obb: usize,
    pub steemwalls: usize,
    pub dipstick_heads: usize,
    pub dipstick_stems: usize,
    pub controlboards: usize,
    pub unmatched_ccs_preserved: usize,
}

fn match_dipstick_cc(
    cc_buf: &[Vertex],
    out: &mut Vec<Vertex>,
    color: [f32; 4],
    stats: &mut FactoryW5Stats,
) -> bool {
    let meshes = parsed_meshes();
    let n_tris = cc_buf.len() / 3;

    #[derive(Clone, Copy)]
    enum DipRole {
        Head { yaw_deg: f32, scale: f32 },
        Stem { scale: [f32; 3] },
        Combined70R1,
    }

    let candidates: &[(&[[f32; 3]], &[[u8; 3]], DipRole)] = match n_tris {
        34 => &[(
            TMPL_DIPSTICK_34T_R0_VERTS,
            TMPL_DIPSTICK_34T_R0_TRIS,
            DipRole::Stem { scale: [0.595, 0.595, 0.744] },
        )],
        35 => &[(
            TMPL_DIPSTICK_35T_R0_VERTS,
            TMPL_DIPSTICK_35T_R0_TRIS,
            DipRole::Head { yaw_deg: 0.0, scale: 0.56 },
        )],
        49 => &[(
            TMPL_DIPSTICK_49T_R0_VERTS,
            TMPL_DIPSTICK_49T_R0_TRIS,
            DipRole::Head { yaw_deg: 0.0, scale: 1.69 },
        )],
        54 => &[
            (
                TMPL_DIPSTICK_54T_R0_VERTS,
                TMPL_DIPSTICK_54T_R0_TRIS,
                DipRole::Stem { scale: [0.595, 0.595, 0.648] },
            ),
            (
                TMPL_DIPSTICK_54T_R1_VERTS,
                TMPL_DIPSTICK_54T_R1_TRIS,
                DipRole::Head { yaw_deg: 0.0, scale: 1.0 },
            ),
            (
                TMPL_DIPSTICK_54T_R2_VERTS,
                TMPL_DIPSTICK_54T_R2_TRIS,
                DipRole::Head { yaw_deg: 159.2, scale: 1.0 },
            ),
            (
                TMPL_DIPSTICK_54T_R3_VERTS,
                TMPL_DIPSTICK_54T_R3_TRIS,
                DipRole::Stem { scale: [0.595, 0.595, 0.648] },
            ),
        ],
        62 => &[(
            TMPL_DIPSTICK_62T_R0_VERTS,
            TMPL_DIPSTICK_62T_R0_TRIS,
            DipRole::Stem { scale: [0.952, 0.952, 0.873] },
        )],
        70 => &[
            (
                TMPL_DIPSTICK_70T_R0_VERTS,
                TMPL_DIPSTICK_70T_R0_TRIS,
                DipRole::Stem { scale: [1.0, 1.0, 1.0] },
            ),
            (
                TMPL_DIPSTICK_70T_R1_VERTS,
                TMPL_DIPSTICK_70T_R1_TRIS,
                DipRole::Combined70R1,
            ),
        ],
        _ => return false,
    };

    let mut best: Option<(AffineFit, DipRole)> = None;
    for &(tv, tt, role) in candidates {
        if let Some(fit) = fit_best_order(tv, tt, cc_buf) {
            if best.is_none_or(|(b, _)| fit.norm_rms < b.norm_rms) {
                best = Some((fit, role));
            }
        }
    }
    let Some((fit, role)) = best else { return false };

    match role {
        DipRole::Head { yaw_deg, scale } => {
            let loc = local_yaw_scale_offset(yaw_deg, Vec3::splat(scale), Vec3::ZERO);
            if let Some(cf) = fit.compose_local(&loc) {
                append_baked_obj(out, &meshes.dipstick_head, &cf, color, None);
                stats.dipstick_heads += 1;
                return true;
            }
        }
        DipRole::Stem { scale } => {
            let loc = local_yaw_scale_offset(0.0, Vec3::from(scale), Vec3::ZERO);
            if let Some(cf) = fit.compose_local(&loc) {
                append_baked_obj(out, &meshes.dipstick_stem, &cf, color, None);
                stats.dipstick_stems += 1;
                return true;
            }
        }
        DipRole::Combined70R1 => {
            let loc_stem = local_yaw_scale_offset(0.0, Vec3::new(0.59, 0.59, 0.77), Vec3::new(0.0, 0.0, -0.28));
            let loc_head = local_yaw_scale_offset(105.8, Vec3::splat(0.57), Vec3::new(0.03, 0.03, 1.65));
            if let (Some(cf_s), Some(cf_h)) = (fit.compose_local(&loc_stem), fit.compose_local(&loc_head)) {
                append_baked_obj(out, &meshes.dipstick_stem, &cf_s, color, None);
                append_baked_obj(out, &meshes.dipstick_head, &cf_h, color, None);
                stats.dipstick_stems += 1;
                stats.dipstick_heads += 1;
                return true;
            }
        }
    }
    false
}

fn match_armory_gun_cc(
    cc_buf: &[Vertex],
    out: &mut Vec<Vertex>,
    color: [f32; 4],
    stats: &mut FactoryW5Stats,
) -> bool {
    let n_tris = cc_buf.len() / 3;
    let candidates: &[(&[[f32; 3]], &[[u8; 3]], &[[[f32; 4]; 3]])] = match n_tris {
        60 => &[(TMPL_STATIC_GUN_60T_VERTS, TMPL_STATIC_GUN_60T_TRIS, RIFLE_POSES_STATIC_GUN_60T)],
        62 => &[(TMPL_STATIC_GUN_62T_VERTS, TMPL_STATIC_GUN_62T_TRIS, RIFLE_POSES_STATIC_GUN_62T)],
        74 => &[(TMPL_STATIC_GUN_74T_VERTS, TMPL_STATIC_GUN_74T_TRIS, RIFLE_POSES_STATIC_GUN_74T)],
        124 => &[
            (TMPL_STATIC_GUN_124TA_VERTS, TMPL_STATIC_GUN_124TA_TRIS, RIFLE_POSES_STATIC_GUN_124TA),
            (TMPL_STATIC_GUN_124TB_VERTS, TMPL_STATIC_GUN_124TB_TRIS, RIFLE_POSES_STATIC_GUN_124TB),
        ],
        216 => &[(TMPL_STATIC_GUN_216T_VERTS, TMPL_STATIC_GUN_216T_TRIS, RIFLE_POSES_STATIC_GUN_216T)],
        408 => &[(TMPL_STATIC_GUN_408T_VERTS, TMPL_STATIC_GUN_408T_TRIS, RIFLE_POSES_STATIC_GUN_408T)],
        _ => return false,
    };

    let mut best: Option<(AffineFit, &[[[f32; 4]; 3]])> = None;
    for &(tv, tt, poses) in candidates {
        if let Some(fit) = fit_best_order(tv, tt, cc_buf) {
            if best.is_none_or(|(b, _)| fit.norm_rms < b.norm_rms) {
                best = Some((fit, poses));
            }
        }
    }
    let Some((fit, poses)) = best else { return false };

    let gun_mesh = &parsed_meshes().hoodlum_blunderbuss;
    let mut placed = 0usize;
    for pose in poses {
        if let Some(cf) = fit.compose_local(pose) {
            append_precomputed_mesh(out, gun_mesh, &cf, color);
            placed += 1;
        }
    }
    if placed > 0 {
        stats.armory_gun_clusters += 1;
        stats.armory_rifles_placed += placed;
        true
    } else {
        false
    }
}

/// Upgrades all Wave 5 Track W5-A Hoodlum HQ armory & industrial props inside `scene`
/// with Cycles-baked 3D PBR assets and zero-sculpt reused armory weapons.
pub(crate) fn upgrade_factory_props_wave5(scene: &mut LevelSceneData) {
    let _ = upgrade_factory_props_wave5_with_stats(scene);
}

pub(crate) fn upgrade_factory_props_wave5_with_stats(scene: &mut LevelSceneData) -> FactoryW5Stats {
    let mut stats = FactoryW5Stats::default();
    let orig_draw_count = scene.draws.len();

    // Whole-scene idempotency guard: if this pass already emitted any W5-A PBR draw
    // (in-place or hybrid companion), calling it again is a clean 0-op.
    let already_applied = scene.draws.iter().any(|d| {
        [Some(d.material), d.modern_material].into_iter().flatten().any(|mi| {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| ALL_W5A_ALBEDO_PATHS.contains(&t.path.as_str()))
            })
        })
    });
    if already_applied {
        return stats;
    }

    let mut targets: Vec<(usize, PropFamily)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        // Note: `static_geo::refine_static_geometry` runs beforehand and may set
        // `d.modern_vertices` (with `modern_material: None`), so never gate on `modern_vertices`!
        if d.is_flame
            || d.is_cauldron_legacy
            || d.modern_only
            || d.reflection_only
            || d.modern_material.is_some()
            || d.vertices.len() < 3
        {
            continue;
        }
        let Some(mat) = scene.materials.get(d.material) else { continue };
        let family = mat
            .layers
            .first()
            .and_then(|l| scene.textures.get(l.texture))
            .and_then(|t| PropFamily::from_tex_path(&t.path));
        if let Some(fam) = family {
            targets.push((di, fam));
        }
    }

    if targets.is_empty() {
        return stats;
    }

    let meshes = parsed_meshes();
    let mut new_draws: Vec<DrawData> = Vec::new();
    let mut added_modern_tris = 0usize;

    for (di, family) in targets {
        let orig_range = scene.draws[di].vertices.clone();
        let start = orig_range.start as usize;
        let end = orig_range.end as usize;
        if end < start + 3 || end > scene.vertices.len() || (end - start) % 3 != 0 {
            continue;
        }

        let orig_mat_idx = scene.draws[di].material;
        let owner_node = scene.draws[di].node;
        let owner_sector = scene.draws[di].sector;
        let initially_hidden = scene.draws[di].initially_hidden;
        let no_reflection = scene.draws[di].no_reflection;
        let sector_fog = scene.materials[orig_mat_idx].sector_fog;

        let draw_slice = &scene.vertices[start..end];
        let n_tris = draw_slice.len() / 3;

        let mut matched_verts: Vec<Vertex> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();
        let mut matched_any = false;

        match family {
            PropFamily::Lantern => {
                // CRITICAL SAFETY GUARD: strictly require exact multiple of 169t AND exact
                // 10-CC lantern signature `[7, 8, 16, 16, 16, 16, 16, 18, 22, 34]` on each
                // slice so `Fact_40 nodes 290/291` red wall/floor glow strips stay untouched!
                if n_tris >= 169 && n_tris % 169 == 0 {
                    let count = n_tris / 169;
                    let mut all_valid = true;
                    let mut fits: Vec<(AffineFit, [f32; 4])> = Vec::with_capacity(count);
                    for s in 0..count {
                        let sl = &draw_slice[s * 169 * 3..(s + 1) * 169 * 3];
                        let ccs = split_connected_components(sl);
                        if ccs.len() != LANTERN_CC_SIG.len() {
                            all_valid = false;
                            break;
                        }
                        let mut sizes: [usize; 10] = [0; 10];
                        for (i, cc) in ccs.iter().enumerate() {
                            sizes[i] = cc.len();
                        }
                        sizes.sort_unstable();
                        if sizes != LANTERN_CC_SIG {
                            all_valid = false;
                            break;
                        }
                        let Some(fit) = fit_best_order(TMPL_LANTERN_VERTS, TMPL_LANTERN_TRIS, sl) else {
                            all_valid = false;
                            break;
                        };
                        fits.push((fit, component_vertex_color(sl)));
                    }
                    if all_valid && !fits.is_empty() {
                        for (fit, color) in fits {
                            append_baked_obj(&mut matched_verts, &meshes.lantern, &fit, color, None);
                            stats.lanterns += 1;
                        }
                        matched_any = true;
                    }
                }
            }
            PropFamily::Brasero => {
                if n_tris == TMPL_BRASERO_FULL_TRIS.len() {
                    if let Some(fit) =
                        fit_best_order(TMPL_BRASERO_FULL_VERTS, TMPL_BRASERO_FULL_TRIS, draw_slice)
                    {
                        let color = component_vertex_color(draw_slice);
                        append_baked_obj(&mut matched_verts, &meshes.brasero, &fit, color, None);
                        stats.braseros += 1;
                        matched_any = true;
                    }
                }
            }
            PropFamily::Target => {
                if n_tris == TMPL_TARGET_TRIS.len() {
                    if let Some(fit) = fit_best_order(TMPL_TARGET_VERTS, TMPL_TARGET_TRIS, draw_slice) {
                        let color = component_vertex_color(draw_slice);
                        let q_shift = detect_target_quadrant_shift(draw_slice);
                        append_baked_obj(
                            &mut matched_verts,
                            &meshes.target,
                            &fit,
                            color,
                            Some(q_shift),
                        );
                        stats.targets += 1;
                        matched_any = true;
                    }
                }
            }
            PropFamily::Controlboard => {
                if n_tris == TMPL_CONTROLBOARD_TRIS.len() {
                    if let Some(fit) =
                        fit_best_order(TMPL_CONTROLBOARD_VERTS, TMPL_CONTROLBOARD_TRIS, draw_slice)
                    {
                        let color = component_vertex_color(draw_slice);
                        append_baked_obj(&mut matched_verts, &meshes.controlboard, &fit, color, None);
                        stats.controlboards += 1;
                        matched_any = true;
                    }
                }
            }
            PropFamily::ArmoryPaddle => {
                // `Fact_50 n206p0` splits each slap-paddle into consecutive `(36t handle, 72t head)`.
                let comps = split_connected_components(draw_slice);
                let mut ci = 0usize;
                let mut cc_buf: Vec<Vertex> = Vec::with_capacity(108 * 3);
                while ci < comps.len() {
                    if ci + 1 < comps.len() && comps[ci].len() == 36 && comps[ci + 1].len() == 72 {
                        cc_buf.clear();
                        for &ti in comps[ci].iter().chain(comps[ci + 1].iter()) {
                            cc_buf.push(draw_slice[ti * 3]);
                            cc_buf.push(draw_slice[ti * 3 + 1]);
                            cc_buf.push(draw_slice[ti * 3 + 2]);
                        }
                        if let Some(fit) =
                            fit_best_order(TMPL_CHAR_PADDLE_VERTS, TMPL_CHAR_PADDLE_TRIS, &cc_buf)
                        {
                            let color = component_vertex_color(&cc_buf);
                            append_baked_obj(
                                &mut matched_verts,
                                &meshes.slapdash_paddle,
                                &fit,
                                color,
                                None,
                            );
                            stats.armory_paddles += 1;
                            matched_any = true;
                            ci += 2;
                            continue;
                        }
                    }
                    // Fallback: single 108t CC or preserve unmatched CC cleanly
                    cc_buf.clear();
                    for &ti in &comps[ci] {
                        cc_buf.push(draw_slice[ti * 3]);
                        cc_buf.push(draw_slice[ti * 3 + 1]);
                        cc_buf.push(draw_slice[ti * 3 + 2]);
                    }
                    if comps[ci].len() == 108 {
                        if let Some(fit) =
                            fit_best_order(TMPL_CHAR_PADDLE_VERTS, TMPL_CHAR_PADDLE_TRIS, &cc_buf)
                        {
                            let color = component_vertex_color(&cc_buf);
                            append_baked_obj(
                                &mut matched_verts,
                                &meshes.slapdash_paddle,
                                &fit,
                                color,
                                None,
                            );
                            stats.armory_paddles += 1;
                            matched_any = true;
                            ci += 1;
                            continue;
                        }
                    }
                    unmatched_verts.extend_from_slice(&cc_buf);
                    stats.unmatched_ccs_preserved += 1;
                    ci += 1;
                }
            }
            PropFamily::ArmoryShield
            | PropFamily::ArmoryGun
            | PropFamily::Truck
            | PropFamily::BoxGunsHex
            | PropFamily::BoxGunsObb
            | PropFamily::Steemwall
            | PropFamily::Dipstick => {
                let comps = split_connected_components(draw_slice);
                let mut cc_buf: Vec<Vertex> = Vec::new();
                for tri_indices in comps {
                    cc_buf.clear();
                    cc_buf.reserve(tri_indices.len() * 3);
                    for &ti in &tri_indices {
                        cc_buf.push(draw_slice[ti * 3]);
                        cc_buf.push(draw_slice[ti * 3 + 1]);
                        cc_buf.push(draw_slice[ti * 3 + 2]);
                    }
                    let color = component_vertex_color(&cc_buf);
                    let cc_matched = match family {
                        PropFamily::ArmoryShield => {
                            if tri_indices.len() == TMPL_BOUCLIUS_SHIELD_TRIS.len() {
                                if let Some(fit) = fit_best_order(
                                    TMPL_BOUCLIUS_SHIELD_VERTS,
                                    TMPL_BOUCLIUS_SHIELD_TRIS,
                                    &cc_buf,
                                ) {
                                    append_precomputed_mesh(
                                        &mut matched_verts,
                                        &meshes.bouclius_shield,
                                        &fit,
                                        color,
                                    );
                                    stats.armory_shields += 1;
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        PropFamily::ArmoryGun => {
                            match_armory_gun_cc(&cc_buf, &mut matched_verts, color, &mut stats)
                        }
                        PropFamily::Truck => match tri_indices.len() {
                            64 => {
                                if let Some(fit) = fit_best_order(
                                    TMPL_TRUCK_PART_64T_VERTS,
                                    TMPL_TRUCK_PART_64T_TRIS,
                                    &cc_buf,
                                ) {
                                    append_baked_obj(
                                        &mut matched_verts,
                                        &meshes.truck_cart,
                                        &fit,
                                        color,
                                        None,
                                    );
                                    stats.truck_carts += 1;
                                    true
                                } else {
                                    false
                                }
                            }
                            41 => {
                                if let Some(fit) = fit_best_order(
                                    TMPL_TRUCK_YOKE41_VERTS,
                                    TMPL_TRUCK_YOKE41_TRIS,
                                    &cc_buf,
                                ) {
                                    append_baked_obj(
                                        &mut matched_verts,
                                        &meshes.truck_yoke,
                                        &fit,
                                        color,
                                        None,
                                    );
                                    stats.truck_yokes += 1;
                                    true
                                } else {
                                    false
                                }
                            }
                            39 => {
                                if let Some(fit) = fit_best_order(
                                    TMPL_TRUCK_YOKE39_VERTS,
                                    TMPL_TRUCK_YOKE39_TRIS,
                                    &cc_buf,
                                ) {
                                    append_baked_obj(
                                        &mut matched_verts,
                                        &meshes.truck_yoke,
                                        &fit,
                                        color,
                                        None,
                                    );
                                    stats.truck_yokes += 1;
                                    true
                                } else {
                                    false
                                }
                            }
                            _ => false,
                        },
                        PropFamily::BoxGunsHex => {
                            if let Some((hex, nx)) = fit_tapered_hex8(&cc_buf) {
                                append_trilinear_hex_crate(
                                    &mut matched_verts,
                                    &meshes.boxguns_crate,
                                    &hex,
                                    nx,
                                    color,
                                );
                                stats.boxguns_hex += 1;
                                true
                            } else {
                                false
                            }
                        }
                        PropFamily::BoxGunsObb => {
                            if append_obb_boxguns_crate(
                                &mut matched_verts,
                                &meshes.boxguns_crate,
                                &cc_buf,
                                color,
                            ) {
                                stats.boxguns_obb += 1;
                                true
                            } else {
                                false
                            }
                        }
                        PropFamily::Steemwall => {
                            if tri_indices.len() == TMPL_STEEMWALL_TRIS.len() {
                                let fa = fit_best_order(
                                    TMPL_STEEMWALL_VERTS,
                                    TMPL_STEEMWALL_TRIS,
                                    &cc_buf,
                                );
                                let fb = fit_best_order(
                                    TMPL_STEEMWALL_B_VERTS,
                                    TMPL_STEEMWALL_B_TRIS,
                                    &cc_buf,
                                );
                                let best = match (fa, fb) {
                                    (Some(a), Some(b)) => Some(if a.norm_rms <= b.norm_rms { a } else { b }),
                                    (Some(a), None) => Some(a),
                                    (None, Some(b)) => Some(b),
                                    (None, None) => None,
                                };
                                if let Some(fit) = best {
                                    append_baked_obj(
                                        &mut matched_verts,
                                        &meshes.steemwall,
                                        &fit,
                                        color,
                                        None,
                                    );
                                    stats.steemwalls += 1;
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        PropFamily::Dipstick => {
                            match_dipstick_cc(&cc_buf, &mut matched_verts, color, &mut stats)
                        }
                        _ => false,
                    };
                    if cc_matched {
                        matched_any = true;
                    } else {
                        unmatched_verts.extend_from_slice(&cc_buf);
                        stats.unmatched_ccs_preserved += 1;
                    }
                }
            }
        }

        if !matched_any || matched_verts.is_empty() {
            continue;
        }

        let kit_mat = get_or_register_atlas_material(scene, family.atlas(), sector_fog);
        stats.draws_upgraded += 1;

        if unmatched_verts.is_empty() {
            let mod_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let mod_end = scene.vertices.len() as u32;
            let draw = &mut scene.draws[di];
            draw.modern_vertices = Some(mod_start..mod_end);
            draw.modern_material = Some(kit_mat);
        } else {
            // Hybrid draw: unmatched CCs remain on original draw with authentic Ubisoft material;
            // matched CCs emit on a companion `vertices: 0..0` draw with our Cycles PBR atlas!
            stats.hybrid_draws += 1;
            let unm_start = scene.vertices.len() as u32;
            scene.vertices.extend_from_slice(&unmatched_verts);
            let unm_end = scene.vertices.len() as u32;
            {
                let draw = &mut scene.draws[di];
                draw.modern_vertices = Some(unm_start..unm_end);
                draw.modern_material = None;
            }

            let mut lo = Vec3::MAX;
            let mut hi = Vec3::MIN;
            let mut sum = Vec3::ZERO;
            for v in &matched_verts {
                let p = Vec3::from(v.position);
                lo = lo.min(p);
                hi = hi.max(p);
                sum += p;
            }
            let center = sum / matched_verts.len() as f32;
            let m_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let m_end = scene.vertices.len() as u32;

            new_draws.push(DrawData {
                vertices: 0..0,
                modern_vertices: Some(m_start..m_end),
                modern_material: Some(kit_mat),
                node: owner_node,
                sector: owner_sector,
                material: kit_mat,
                center: center.into(),
                lo: lo.into(),
                hi: hi.into(),
                plane: None,
                initially_hidden,
                double_sided: false,
                is_flame: false,
                is_cauldron_legacy: false,
                modern_only: false,
                reflection_only: false,
                no_reflection,
                diamond_material: None,
            });
        }
    }

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Blender-Verified Per-Rifle Local Placement Matrices (Fact_50 Armory Racks)
// =============================================================================
// Auto-computed by fit_armory_rifles.py — row-major 3x4 transforms mapping
// assets/hoodlum_blunderbuss.obj into each static armory rifle template space.
const RIFLE_POSES_STATIC_GUN_60T: &[[[f32; 4]; 3]] = &[
    [[-0.642284, -0.323400, 0.110564, -0.147062], [0.421530, -0.495164, 0.159068, -0.164964], [0.005915, 0.170984, 0.669778, -0.556211]],
];
const RIFLE_POSES_STATIC_GUN_62T: &[[[f32; 4]; 3]] = &[
    [[-0.135042, -0.557604, -0.294021, 0.273096], [-0.067700, -0.258596, 0.632289, -0.511654], [-0.808849, 0.114740, -0.003834, 0.021068]],
];
const RIFLE_POSES_STATIC_GUN_74T: &[[[f32; 4]; 3]] = &[
    [[-0.154505, 0.087186, 0.820441, -0.669832], [0.735992, 0.491321, 0.032505, -0.082914], [-0.639657, 0.544257, -0.160772, 0.178607]],
];
const RIFLE_POSES_STATIC_GUN_124TA: &[[[f32; 4]; 3]] = &[
    [[-0.071384, -0.587818, 0.192514, -0.243869], [0.819661, -0.051407, 0.015921, 0.216194], [0.001034, 0.170130, 0.669965, -0.556834]],
    [[-0.113068, -0.589745, 0.192366, -0.199824], [0.814875, -0.084162, 0.017586, -0.326176], [0.011075, 0.171544, 0.669959, -0.555849]],
];
const RIFLE_POSES_STATIC_GUN_124TB: &[[[f32; 4]; 3]] = &[
    [[-0.121711, -0.589660, 0.192343, -0.200194], [0.813604, -0.091005, 0.017868, -0.332721], [0.013243, 0.171716, 0.669964, -0.555610]],
    [[-0.064094, -0.589357, 0.192540, -0.245003], [0.820270, -0.045900, 0.015639, 0.222389], [-0.000728, 0.170444, 0.669970, -0.556691]],
];
const RIFLE_POSES_STATIC_GUN_216T: &[[[f32; 4]; 3]] = &[
    [[-0.689614, 0.037644, -0.000697, 0.260656], [-0.048029, -0.501476, 0.162120, -0.191818], [0.012975, 0.144434, 0.563063, -0.466852]],
    [[-0.690371, 0.028508, -0.000641, 0.733784], [-0.036497, -0.500828, 0.162120, -0.190884], [0.009723, 0.144234, 0.563060, -0.467114]],
    [[-0.691377, 0.004706, 0.000680, -0.250472], [-0.005815, -0.497653, 0.162119, -0.188261], [0.002510, 0.143280, 0.563063, -0.467862]],
    [[-0.691380, -0.005339, 0.001141, -0.735442], [0.007221, -0.497695, 0.162123, -0.188470], [-0.000678, 0.143311, 0.563072, -0.467847]],
];
const RIFLE_POSES_STATIC_GUN_408T: &[[[f32; 4]; 3]] = &[
    [[-0.615006, -0.280091, 0.190975, 0.199309], [0.361642, -0.530438, 0.103107, 0.378081], [0.120425, 0.162518, 0.665666, 0.976557]],
    [[-0.610507, -0.323854, 0.111288, 0.800996], [0.403476, -0.492403, 0.159092, -0.046129], [0.005604, 0.170811, 0.669620, 0.967652]],
    [[-0.573233, -0.300819, 0.084100, -0.152283], [0.387907, -0.436153, 0.157574, 0.619023], [-0.021138, 0.153893, 0.610980, 0.913113]],
    [[-0.636976, -0.347498, 0.005398, -0.216694], [0.409399, -0.481023, 0.234646, -0.700874], [-0.140394, 0.173921, 0.659759, -2.066169]],
    [[-0.588701, -0.284963, 0.134885, 0.183895], [0.384594, -0.457144, 0.123650, -0.986931], [0.051986, 0.154989, 0.612705, -2.168362]],
    [[-0.449873, -0.497251, 0.035256, -0.692188], [0.603143, -0.341528, 0.188984, -0.370842], [-0.145508, 0.121709, 0.674349, -2.063720]],
    [[-0.635290, -0.361915, 0.076909, -1.141093], [0.480278, -0.457683, 0.185081, -0.052296], [-0.059955, 0.168558, 0.667678, -2.073054]],
];

// =============================================================================
// Canonical 2003 Vertex & Triangle Templates
// =============================================================================
const TMPL_LANTERN_VERTS: &[[f32; 3]] = &[
    [0.232442, 1.895477, 1.928730], [-0.099683, 1.916721, 1.927729], [-0.206228, -2.425266, 0.270400], 
    [-0.085745, -2.342810, 0.022192], [0.240687, 2.037748, 1.535066], [-0.317666, -2.328035, 0.021654], 
    [-0.093271, 2.059050, 1.534214], [0.071336, 2.037357, 1.145550], [0.084158, 2.205948, 1.814402], 
    [0.394921, 1.961386, 1.298919], [0.051337, 1.648872, 2.220047], [-0.270462, 1.724791, 2.066528], 
    [0.378805, 1.683258, 2.068488], [0.515936, 1.814077, 1.684060], [-0.393269, 1.872150, 1.681539], 
    [-0.257934, 2.003029, 1.297253], [1.120907, 1.608994, -2.124964], [1.124342, 0.458126, -2.152933], 
    [-1.228851, 1.883530, -2.121722], [-1.162154, 0.369102, -2.163514], [0.226360, -0.087126, -2.220047], 
    [0.078527, 2.283070, -2.125269], [-1.194893, 1.865099, -1.750580], [-1.156865, 0.283854, -1.802343], 
    [-0.031247, 1.075768, -1.351027], [0.197697, -0.171452, -1.860820], [1.228851, 0.477814, -1.707111], 
    [1.134725, 1.623299, -1.664369], [0.130991, 2.425266, -1.668621], [-0.864206, 0.291985, 0.258400], 
    [-0.816447, 1.406860, 0.472020], [-0.040250, 0.949800, 0.260303], [-0.047302, -0.061703, 0.204395], 
    [0.745040, 0.476393, 0.370618], [0.789626, 1.499758, 0.473791], [0.071401, 1.943676, 0.489062], 
    [-0.769307, 0.312923, 0.522028], [-0.719106, 1.315950, 0.709541], [-0.059852, 0.001286, 0.475613], 
    [0.636004, 0.491825, 0.619138], [0.682465, 1.411329, 0.715753], [0.059610, 1.804111, 0.732015], 
    [-0.393594, 0.620697, 0.764521], [-0.096091, 0.447161, 0.739871], [0.304299, 1.125605, 0.849918], 
    [-0.014574, 1.304638, 0.863649], [-0.192758, 0.623619, 1.138638], [0.003799, 0.993917, 1.196500], 
    [-0.375075, 1.345053, -0.969922], [-0.362355, 0.816208, -0.987234], [0.014106, 1.081062, -1.217155], 
    [0.090675, 0.663933, -1.006791], [0.435545, 0.881077, -0.955383], [0.404061, 1.264183, -0.941090], 
    [0.068365, 1.532400, -0.942511], [-0.386431, 1.351217, -1.474913], [-0.364124, 0.844719, -1.488889], 
    [0.100263, 0.692135, -1.507796], [0.400590, 0.874493, -1.485350], [0.399443, 1.259398, -1.475996], 
    [0.050818, 1.484842, -1.476098], [-0.186247, 1.993479, -1.682995], [-0.421327, 2.048477, -1.163207], 
    [-0.284923, 1.842394, -1.163207], [-0.416976, 2.139906, -1.682995], [-0.627410, 1.912073, -1.163207], 
    [-0.563401, 1.909176, -1.682995], [-0.491008, 1.705990, -1.163207], [-0.332672, 1.762749, -1.682995], 
    [-0.328296, 1.643274, 0.543506], [-0.150238, 1.577408, 0.543506], [-0.394161, 1.465216, 0.543506], 
    [-0.216103, 1.399349, 0.543506], [0.606434, 1.753229, -1.682995], [0.465206, 1.687073, -0.521495], 
    [0.445667, 1.590168, -0.521495], [0.594586, 2.014055, -1.682995], [0.368302, 1.706612, -0.521495], 
    [0.333758, 2.002213, -1.682995], [0.348762, 1.609709, -0.521495], [0.345605, 1.741385, -1.682995], 
    [0.488474, 1.623791, 0.543506], [0.406558, 1.367117, 0.543506], [0.231801, 1.705706, 0.543506], 
    [0.149886, 1.449032, 0.543506], [0.923227, 0.811920, -1.682995], [1.100350, 1.020084, -1.163207], 
    [0.789308, 0.939642, -1.163207], [1.170628, 1.009417, -1.682995], [1.019909, 1.331129, -1.163207], 
    [0.973131, 1.256817, -1.682995], [0.708865, 1.250689, -1.163207], [0.725731, 1.059319, -1.682995], 
    [0.686529, 1.095139, 0.543506], [0.525987, 0.898991, 0.543506], [0.490383, 1.255680, 0.543506], 
    [0.329840, 1.059534, 0.543506], [-0.022510, 0.197042, -1.860383], [0.030848, 0.072847, -0.690331], 
    [-0.048585, 0.252068, -0.682073], [0.149181, -0.023298, -1.869933], [0.210817, 0.151833, -0.686051], 
    [0.370402, 0.147516, -1.861514], [0.131382, 0.331051, -0.677791], [0.198708, 0.367857, -1.851964], 
    [-0.145240, 0.115360, 0.383643], [-0.216406, 0.339901, 0.393625], [0.080252, 0.186089, 0.387494], 
    [0.009083, 0.410629, 0.397476], [-0.881294, 1.229696, -1.682995], [-1.062731, 1.023005, -1.163207], 
    [-0.828447, 1.023819, -1.163207], [-1.177208, 1.096088, -1.682995], [-1.061912, 0.788717, -1.163207], 
    [-1.043598, 0.800175, -1.682995], [-0.827628, 0.789536, -1.163207], [-0.747687, 0.933784, -1.682995], 
    [-0.715188, 0.890099, 0.543506], [-0.521203, 1.033117, 0.543506], [-0.572170, 0.696114, 0.543506], 
    [-0.378185, 0.839132, 0.543506], 
];

const TMPL_LANTERN_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 4], [4, 0, 2], [3, 5, 6], [6, 4, 3], [5, 2, 1], [1, 6, 5], [7, 8, 9], 
    [10, 8, 11], [8, 12, 13], [14, 11, 8], [8, 15, 14], [8, 7, 15], [8, 10, 12], [13, 9, 8], [16, 17, 18], 
    [18, 17, 19], [19, 17, 20], [16, 18, 21], [22, 23, 24], [23, 25, 24], [25, 26, 24], [26, 27, 24], [27, 28, 24], 
    [28, 22, 24], [23, 22, 18], [18, 19, 23], [25, 23, 19], [19, 20, 25], [26, 25, 20], [20, 17, 26], [27, 26, 17], 
    [17, 16, 27], [28, 27, 16], [16, 21, 28], [22, 28, 21], [21, 18, 22], [29, 30, 31], [32, 29, 31], [33, 32, 31], 
    [34, 33, 31], [35, 34, 31], [30, 35, 31], [36, 37, 30], [30, 29, 36], [38, 36, 29], [29, 32, 38], [39, 38, 32], 
    [32, 33, 39], [40, 39, 33], [33, 34, 40], [41, 40, 34], [34, 35, 41], [37, 41, 35], [35, 30, 37], [37, 36, 42], 
    [43, 42, 36], [36, 38, 43], [39, 43, 38], [43, 39, 44], [39, 40, 44], [45, 44, 40], [40, 41, 45], [37, 45, 41], 
    [45, 37, 42], [42, 43, 46], [47, 46, 43], [43, 44, 47], [44, 45, 47], [46, 47, 45], [45, 42, 46], [48, 49, 50], 
    [49, 51, 50], [51, 52, 50], [52, 53, 50], [53, 54, 50], [54, 48, 50], [49, 48, 55], [55, 56, 49], [51, 49, 56], 
    [56, 57, 51], [52, 51, 57], [57, 58, 52], [53, 52, 58], [58, 59, 53], [54, 53, 59], [59, 60, 54], [48, 54, 60], 
    [60, 55, 48], [61, 62, 63], [61, 64, 62], [64, 65, 62], [64, 66, 65], [66, 67, 65], [66, 68, 67], [68, 63, 67], 
    [68, 61, 63], [63, 69, 70], [63, 62, 69], [62, 71, 69], [62, 65, 71], [65, 72, 71], [65, 67, 72], [67, 70, 72], 
    [67, 63, 70], [73, 74, 75], [73, 76, 74], [76, 77, 74], [76, 78, 77], [78, 79, 77], [78, 80, 79], [80, 75, 79], 
    [80, 73, 75], [75, 81, 82], [75, 74, 81], [74, 83, 81], [74, 77, 83], [77, 84, 83], [77, 79, 84], [79, 82, 84], 
    [79, 75, 82], [85, 86, 87], [85, 88, 86], [88, 89, 86], [88, 90, 89], [90, 91, 89], [90, 92, 91], [92, 87, 91], 
    [92, 85, 87], [87, 93, 94], [87, 86, 93], [86, 95, 93], [86, 89, 95], [89, 96, 95], [89, 91, 96], [91, 94, 96], 
    [91, 87, 94], [97, 98, 99], [97, 100, 98], [100, 101, 98], [100, 102, 101], [102, 103, 101], [102, 104, 103], [104, 99, 103], 
    [104, 97, 99], [99, 105, 106], [99, 98, 105], [98, 107, 105], [98, 101, 107], [101, 108, 107], [101, 103, 108], [103, 106, 108], 
    [103, 99, 106], [109, 110, 111], [109, 112, 110], [112, 113, 110], [112, 114, 113], [114, 115, 113], [114, 116, 115], [116, 111, 115], 
    [116, 109, 111], [111, 117, 118], [111, 110, 117], [110, 119, 117], [110, 113, 119], [113, 120, 119], [113, 115, 120], [115, 118, 120], 
    [115, 111, 118], 
];

const TMPL_BOUCLIUS_SHIELD_VERTS: &[[f32; 3]] = &[
    [-1.553480, 0.025286, 0.466142], [-1.709500, -0.001233, -0.157026], [-1.431226, -0.027279, -0.955338], 
    [-1.703150, 0.215294, -0.162577], [-1.425909, 0.187171, -0.934563], [-1.555162, 0.246165, 0.483517], 
    [-0.581796, -0.056533, 0.732731], [-1.044436, -0.000889, 1.172477], [-1.014426, -0.060294, -1.191248], 
    [-1.561497, 0.261748, 0.636652], [-1.569971, 0.044143, 0.623914], [-1.022498, 0.160767, -1.194420], 
    [-1.043016, 0.218357, 1.189689], [-1.018488, -0.033565, -1.338719], [-0.520021, -0.031548, -1.453349], 
    [-1.014263, 0.180627, -1.315406], [-1.042870, 0.240380, 1.441697], [-1.044928, 0.021087, 1.422666], 
    [-0.747925, 0.010395, 1.331031], [-0.515468, 0.184041, -1.441958], [-0.758129, 0.230039, 1.351463], 
    [-0.424599, 0.202943, -1.668127], [0.399524, 0.192726, -1.551267], [0.403332, 0.040870, -1.564096], 
    [0.452351, 0.066659, 1.605129], [0.424438, 0.255943, 1.572672], [-0.542556, 0.259214, 1.655212], 
    [-0.433762, 0.061370, -1.680256], [-0.529698, 0.074562, 1.695309], [0.959485, 0.212680, -1.269324], 
    [1.373232, 0.255877, -1.094205], [1.464187, 0.073751, -1.020810], [1.556492, 0.127347, 0.658081], 
    [1.533735, 0.338862, 0.629906], [0.915244, 0.297126, 1.404094], [0.943349, 0.086895, 1.436093], 
    [1.055753, 0.042418, -1.257741], [1.553727, 0.107265, 0.434054], [0.496289, 0.299524, -1.632361], 
    [0.959491, 0.230589, -1.370912], [1.013509, 0.055208, -1.373278], [0.588794, 0.297320, 1.345577], 
    [0.504126, 0.085118, -1.648778], [0.614675, 0.085791, 1.381626], [0.460527, 0.001544, 0.573490], 
    [1.686520, 0.227301, -0.162577], [1.727659, 0.084263, -0.168129], [1.520052, 0.283101, 0.403019], 
    [0.445241, 0.216835, 0.569820], [-0.586146, 0.160113, 0.724830], [0.471262, -0.062931, -0.089696], 
    [0.461459, 0.152822, -0.083795], 
];

const TMPL_BOUCLIUS_SHIELD_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 1, 3], [3, 1, 0], [2, 3, 4], [5, 3, 0], [6, 7, 8], [0, 2, 7], [8, 2, 4], 
    [9, 10, 7], [8, 4, 11], [12, 9, 7], [8, 7, 2], [8, 13, 14], [14, 13, 15], [16, 17, 18], [14, 15, 19], 
    [20, 16, 18], [21, 22, 23], [24, 25, 26], [14, 27, 23], [21, 23, 27], [28, 24, 26], [6, 24, 28], [29, 30, 31], 
    [32, 33, 34], [35, 36, 31], [29, 31, 36], [35, 32, 34], [37, 32, 35], [38, 39, 40], [35, 34, 41], [36, 42, 40], 
    [38, 40, 42], [43, 35, 41], [44, 35, 43], [30, 45, 46], [46, 45, 47], [37, 31, 46], [30, 46, 31], [37, 46, 47], 
    [37, 47, 33], [37, 33, 32], [31, 37, 35], [40, 39, 29], [40, 29, 36], [44, 36, 35], [25, 24, 44], [44, 48, 25], 
    [48, 44, 43], [7, 18, 17], [24, 6, 44], [49, 20, 18], [18, 6, 49], [26, 49, 6], [6, 28, 26], [6, 14, 23], 
    [19, 21, 27], [14, 19, 27], [6, 8, 14], [15, 13, 8], [15, 8, 11], [6, 18, 7], [17, 16, 12], [12, 7, 17], 
    [10, 0, 7], [10, 9, 5], [5, 0, 10], [50, 6, 23], [50, 36, 44], [43, 41, 48], [50, 23, 22], [51, 38, 42], 
    [51, 50, 22], [44, 6, 50], [50, 51, 42], [42, 36, 50], [3, 5, 4], [12, 49, 11], [4, 5, 12], [12, 11, 4], 
    [15, 11, 19], [21, 19, 22], [25, 49, 26], [29, 34, 30], [33, 47, 34], [38, 29, 39], [34, 48, 41], [30, 47, 45], 
    [47, 30, 34], [29, 48, 34], [20, 12, 16], [49, 25, 48], [19, 49, 22], [11, 49, 19], [20, 49, 12], [5, 9, 12], 
    [49, 51, 22], [29, 51, 48], [49, 48, 51], [29, 38, 51], 
];

const TMPL_CHAR_PADDLE_VERTS: &[[f32; 3]] = &[
    [-0.010629, 0.047930, 1.833005], [0.057333, -0.039683, 0.058606], [0.049340, 0.054336, 0.065425], 
    [-0.002116, -0.071805, 1.832389], [-0.026376, -0.041801, -0.025412], [-0.091267, -0.071805, 1.832389], 
    [0.184834, 0.146257, 2.080506], [0.054882, -0.253381, 2.100441], [-0.295280, -0.215649, 2.113388], 
    [-0.052244, 0.027835, 0.066850], [-0.118818, 0.019665, 1.832860], [0.056621, -0.146781, -1.329868], 
    [0.042019, 0.061702, -1.331134], [-0.096300, -0.147399, -1.354370], [-0.143555, 0.011723, -1.361121], 
    [0.033107, -0.126732, 1.678481], [0.017866, 0.087607, 1.679585], [-0.126487, -0.126732, 1.678481], 
    [-0.175805, 0.037008, 1.679325], [-0.231275, 0.111852, 2.098672], [-0.634476, -0.216621, 2.614496], 
    [-0.618049, 0.043656, 2.789763], [-0.314192, -0.007667, 2.086372], [-0.490881, -0.217384, 2.870213], 
    [-0.602355, 0.059647, 3.044569], [-0.084011, 0.329253, 3.013320], [0.004960, 0.222907, 2.155508], 
    [0.206136, 0.108756, 2.136304], [0.447113, 0.169190, 3.051306], [0.555956, 0.025788, 2.846773], 
    [0.416329, -0.042454, 2.378966], [0.211480, -0.093222, 2.086338], [-0.489372, -0.406399, 2.948338], 
    [-0.585426, -0.431359, 3.244544], [-0.594506, -0.152903, 3.193313], [-0.490642, -0.854668, 2.929084], 
    [-0.452218, -0.719249, 2.794910], [-0.044730, -0.877353, 2.757926], [-0.041480, -0.987744, 2.947345], 
    [0.403125, -0.708889, 2.744111], [-0.083275, -0.447768, 3.356521], [-0.064557, -0.809395, 3.203363], 
    [0.431694, -0.453073, 3.234452], [0.442997, -0.401467, 2.882097], [-0.083274, 0.022695, 3.350097], 
    [0.445781, -0.187776, 2.826468], [0.546123, -0.183178, 3.048951], [-0.600483, -0.691538, 2.959610], 
    [-0.717395, -0.860813, 2.925907], [-0.571940, -0.882437, 2.839119], [-0.845751, -0.717865, 2.925843], 
    [-0.836502, -0.899424, 2.778659], [-0.388322, -0.413284, 2.647727], [-0.471077, -0.741124, 2.538802], 
    [-0.741442, -0.625968, 2.398450], [-0.187381, -0.462195, 2.327845], [0.536561, -0.500058, 3.098137], 
    [0.446926, -0.808665, 2.880461], 
];

const TMPL_CHAR_PADDLE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [3, 0, 6], [6, 7, 3], [5, 3, 7], [7, 8, 5], 
    [5, 9, 4], [5, 10, 9], [10, 2, 9], [10, 0, 2], [2, 11, 12], [2, 1, 11], [1, 13, 11], [1, 4, 13], 
    [4, 14, 13], [4, 9, 14], [9, 12, 14], [9, 2, 12], [12, 11, 13], [12, 13, 14], [15, 16, 0], [0, 3, 15], 
    [17, 15, 3], [3, 5, 17], [18, 17, 5], [5, 10, 18], [16, 18, 10], [10, 0, 16], [10, 5, 8], [8, 19, 10], 
    [0, 10, 19], [19, 6, 0], [8, 7, 19], [19, 7, 6], [20, 21, 22], [21, 20, 23], [24, 25, 26], [27, 28, 29], 
    [27, 29, 30], [22, 26, 31], [32, 33, 34], [32, 24, 23], [35, 36, 37], [38, 37, 39], [40, 41, 42], [35, 38, 41], 
    [43, 37, 32], [39, 37, 43], [28, 44, 42], [33, 40, 44], [45, 46, 43], [28, 46, 29], [45, 32, 23], [43, 32, 45], 
    [47, 48, 49], [50, 51, 48], [20, 47, 52], [50, 47, 20], [52, 49, 53], [47, 49, 52], [53, 51, 54], [49, 51, 53], 
    [54, 50, 20], [51, 50, 54], [52, 53, 55], [55, 54, 22], [53, 54, 55], [52, 23, 20], [45, 52, 55], [55, 22, 31], 
    [23, 52, 45], [54, 20, 22], [45, 55, 31], [22, 21, 26], [36, 35, 33], [36, 33, 32], [56, 57, 39], [37, 36, 32], 
    [35, 37, 38], [41, 57, 56], [30, 45, 31], [42, 46, 28], [41, 56, 42], [29, 46, 45], [38, 39, 57], [56, 39, 43], 
    [48, 51, 49], [50, 48, 47], [27, 30, 31], [29, 45, 30], [25, 28, 26], [33, 44, 34], [33, 35, 41], [25, 44, 28], 
    [44, 40, 42], [24, 44, 25], [41, 38, 57], [33, 41, 40], [26, 27, 31], [26, 28, 27], [34, 44, 24], [32, 34, 24], 
    [24, 21, 23], [21, 24, 26], [42, 56, 46], [46, 56, 43], 
];

const TMPL_STATIC_GUN_60T_VERTS: &[[f32; 3]] = &[
    [-0.219074, -0.273300, -1.599121], [-0.422894, -0.446503, -1.570675], [-0.340366, -0.253311, -1.579588], 
    [-0.310802, -0.525681, -1.570675], [-0.159000, -0.381439, -1.579588], [-0.201977, -0.248596, -0.908979], 
    [-0.278446, -0.357819, -0.924648], [-0.374866, -0.384842, -0.786320], [-0.271404, -0.465912, -0.783976], 
    [-0.170452, -0.202301, -0.699532], [-0.204746, -0.425140, -0.527676], [-0.053272, -0.227585, -0.184662], 
    [-0.234013, -0.099899, -0.184662], [-0.065083, -0.050583, 0.035229], [-0.366360, -0.310959, -0.527676], 
    [-0.252171, -0.220917, -0.188160], [-0.160496, -0.287415, -0.191442], [-0.134487, -0.179413, 0.057789], 
    [0.030964, 0.087585, 0.562229], [-0.013302, 0.023849, 0.697329], [0.043331, 0.105392, 0.662794], 
    [-0.072803, -0.087387, 0.348455], [0.039341, 0.511276, 1.478346], [0.335209, 0.525681, 1.431252], 
    [-0.044781, 0.320724, 1.569847], [0.072132, 0.139679, 1.599121], [0.274097, 0.095459, 1.569847], 
    [0.422894, 0.240311, 1.478346], [0.073193, 0.148376, 1.007298], [-0.081264, 0.022934, 0.605446], 
    [-0.010403, 0.028030, 0.300549], [0.009098, -0.041122, 0.605663], 
];

const TMPL_STATIC_GUN_60T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 6, 5], [2, 1, 6], [1, 3, 6], [6, 4, 5], 
    [6, 3, 4], [4, 0, 5], [5, 6, 7], [6, 8, 7], [9, 10, 5], [11, 10, 9], [9, 12, 13], [12, 14, 15], 
    [14, 16, 15], [14, 10, 16], [10, 11, 16], [10, 8, 5], [9, 13, 11], [13, 12, 17], [17, 11, 13], [18, 19, 20], 
    [13, 17, 21], [19, 18, 20], [21, 17, 13], [20, 22, 23], [22, 19, 24], [22, 20, 19], [25, 19, 26], [19, 27, 26], 
    [19, 20, 27], [20, 23, 27], [28, 23, 22], [28, 22, 24], [28, 25, 26], [28, 26, 27], [28, 27, 23], [9, 5, 7], 
    [14, 12, 9], [18, 29, 19], [30, 21, 13], [31, 21, 30], [13, 21, 30], [18, 31, 30], [29, 31, 19], [30, 21, 29], 
    [19, 31, 18], [30, 29, 18], [5, 8, 6], [7, 8, 10], [7, 10, 14], [9, 7, 14], [16, 11, 17], [12, 15, 17], 
    [28, 24, 25], [24, 19, 25], [15, 16, 17], [29, 21, 31], 
];

const TMPL_STATIC_GUN_62T_VERTS: &[[f32; 3]] = &[
    [0.853500, -1.387772, 0.004348], [0.631821, -1.539383, -0.031926], [0.785324, -1.415634, -0.106149], 
    [0.650772, -1.529755, 0.114724], [0.815979, -1.400055, 0.131137], [0.465515, -0.787170, -0.004544], 
    [0.365021, -0.917862, 0.073947], [0.191086, -0.887497, 0.130040], [0.179382, -0.894257, -0.011174], 
    [0.331207, -0.650513, 0.022801], [0.081970, -0.644531, 0.162545], [0.045898, -0.222244, 0.152268], 
    [0.015350, -0.237778, -0.084205], [-0.009766, 0.026062, 0.022420], [0.054657, -0.658417, -0.048905], 
    [-0.056610, -0.307663, -0.011266], [-0.039902, -0.303131, 0.109811], [-0.130798, -0.050110, 0.061036], 
    [-0.227570, 0.534576, 0.017243], [-0.380157, 0.583176, -0.017453], [-0.276932, 0.624832, 0.017703], 
    [-0.237762, 0.241898, 0.053683], [-0.367188, 0.589767, 0.082885], [-0.595001, 1.440002, -0.250913], 
    [-0.395477, 1.539383, -0.027030], [-0.801804, 1.379410, -0.177024], [-0.853500, 1.363327, 0.048150], 
    [-0.747925, 1.406815, 0.240184], [-0.530182, 1.472946, 0.250913], [-0.462433, 0.919785, 0.022300], 
    [-0.351273, 0.487030, -0.023986], [-0.111176, 0.289246, 0.018317], [-0.336258, 0.494843, 0.094403], 
];

const TMPL_STATIC_GUN_62T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 1, 5], [1, 6, 5], [1, 3, 6], [6, 4, 5], 
    [6, 3, 4], [4, 0, 5], [5, 7, 8], [5, 6, 7], [9, 10, 5], [11, 10, 9], [9, 12, 13], [12, 14, 15], 
    [14, 16, 15], [14, 10, 16], [10, 11, 16], [10, 7, 5], [9, 13, 11], [13, 12, 17], [17, 11, 13], [18, 19, 20], 
    [13, 17, 21], [22, 18, 20], [21, 17, 13], [20, 23, 24], [23, 19, 25], [23, 20, 19], [26, 22, 27], [26, 19, 22], 
    [22, 28, 27], [22, 20, 28], [20, 24, 28], [29, 24, 23], [29, 23, 25], [29, 26, 27], [29, 27, 28], [29, 28, 24], 
    [9, 5, 8], [14, 12, 9], [30, 22, 19], [18, 30, 19], [31, 21, 13], [32, 21, 31], [13, 21, 31], [18, 32, 31], 
    [30, 32, 22], [31, 21, 30], [22, 32, 18], [31, 30, 18], [5, 7, 6], [8, 7, 10], [8, 10, 14], [9, 8, 14], 
    [16, 11, 17], [12, 15, 17], [29, 25, 26], [25, 19, 26], [15, 16, 17], [30, 21, 32], 
];

const TMPL_STATIC_GUN_74T_VERTS: &[[f32; 3]] = &[
    [-1.913441, -0.266556, 0.279030], [-1.944241, 0.005272, 0.454865], [-1.923733, -0.114326, 0.233070], 
    [-1.916088, -0.125488, 0.572029], [-1.878185, -0.325905, 0.422653], [-1.128185, -0.087303, 0.289345], 
    [-1.154163, 0.037941, 0.347328], [-1.135799, -0.047371, 0.423771], [-1.011333, 0.153023, 0.404057], 
    [-0.982937, 0.033623, 0.522022], [-0.845272, -0.089211, 0.219254], [-0.663006, 0.017731, 0.489368], 
    [-0.211597, -0.091705, 0.281841], [-0.256992, 0.119148, 0.092911], [0.034023, -0.058334, 0.042465], 
    [-0.703587, 0.206276, 0.320423], [-0.271069, 0.150513, 0.237724], [-0.251957, 0.042824, 0.335602], 
    [0.064663, -0.006859, 0.092552], [0.034306, 0.132874, 0.143814], [0.057667, 0.024353, 0.241051], 
    [0.697918, -0.019516, -0.073555], [0.831264, 0.121223, -0.040829], [0.819668, -0.009003, -0.091061], 
    [0.394802, 0.119713, 0.047970], [0.054646, 0.095428, 0.226784], [0.417896, 0.105453, 0.140667], 
    [0.417400, 0.016365, 0.140804], [0.850521, 0.031754, 0.039341], [1.788448, 0.182281, -0.572029], 
    [1.816761, -0.194168, -0.537231], [1.864155, 0.325905, -0.352077], [1.923748, 0.205612, -0.108742], 
    [1.944241, -0.046104, -0.018742], [1.884769, -0.265167, -0.171085], [1.232517, 0.043823, -0.131271], 
    [0.714420, 0.135040, -0.013763], [0.378002, -0.034515, -0.013435], [0.737354, 0.029709, 0.080963], 
];

const TMPL_STATIC_GUN_74T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 6, 5], [2, 1, 6], [1, 7, 6], [1, 3, 7], 
    [7, 4, 5], [7, 3, 4], [4, 0, 5], [5, 6, 8], [6, 9, 8], [6, 7, 9], [10, 11, 5], [12, 11, 10], 
    [10, 13, 14], [13, 15, 16], [15, 17, 16], [15, 11, 17], [11, 12, 17], [11, 9, 5], [10, 14, 12], [14, 13, 18], 
    [18, 13, 19], [20, 12, 18], [12, 14, 18], [21, 22, 23], [18, 19, 24], [19, 25, 26], [26, 25, 27], [28, 21, 23], 
    [27, 20, 18], [23, 29, 30], [29, 22, 31], [29, 23, 22], [32, 28, 33], [32, 22, 28], [28, 34, 33], [28, 23, 34], 
    [23, 30, 34], [35, 30, 29], [35, 29, 31], [35, 32, 33], [35, 33, 34], [35, 34, 30], [10, 5, 8], [15, 13, 10], 
    [36, 28, 22], [21, 36, 22], [37, 27, 18], [26, 27, 38], [38, 27, 37], [18, 24, 37], [21, 38, 37], [36, 38, 28], 
    [37, 24, 36], [24, 26, 36], [28, 38, 21], [37, 36, 21], [5, 9, 7], [8, 9, 11], [8, 11, 15], [10, 8, 15], 
    [17, 12, 20], [25, 17, 20], [16, 25, 19], [13, 16, 19], [35, 31, 32], [31, 22, 32], [16, 17, 25], [25, 20, 27], 
    [36, 26, 38], [19, 26, 24], 
];

const TMPL_STATIC_GUN_124TA_VERTS: &[[f32; 3]] = &[
    [-0.376701, 0.211319, -1.599119], [-0.641289, 0.262558, -1.570673], [-0.440613, 0.326080, -1.579588], 
    [-0.628372, 0.114929, -1.570673], [-0.419716, 0.087219, -1.579588], [-0.346764, 0.213989, -0.908976], 
    [-0.479668, 0.202911, -0.924646], [-0.563095, 0.264755, -0.786318], [-0.557236, 0.123032, -0.783974], 
    [-0.291016, 0.219421, -0.699530], [-0.482773, 0.095413, -0.527676], [-0.233803, 0.104477, -0.184660], 
    [-0.254631, 0.342514, -0.184660], [-0.106956, 0.235519, 0.035231], [-0.501389, 0.308258, -0.527676], 
    [-0.358467, 0.274765, -0.188158], [-0.349213, 0.152847, -0.191441], [-0.250160, 0.205124, 0.057789], 
    [0.060715, 0.250107, 0.562229], [-0.021027, 0.293839, 0.697330], [0.082314, 0.251999, 0.662796], 
    [-0.139969, 0.216751, 0.348455], [-0.012192, 0.192841, 0.697330], [0.388237, 0.533249, 1.478348], 
    [0.592163, 0.296600, 1.431252], [0.188530, 0.472870, 1.569849], [0.127167, 0.251480, 1.599123], 
    [0.225273, 0.052902, 1.569849], [0.434898, 0.000000, 1.478346], [0.134468, 0.256546, 1.007299], 
    [-0.061638, 0.299347, 0.605448], [-0.011543, 0.243790, 0.300549], [-0.051392, 0.180191, 0.605665], 
    [-0.327576, -0.350052, -1.599123], [-0.592163, -0.298828, -1.570673], [-0.391487, -0.235306, -1.579588], 
    [-0.579247, -0.446442, -1.570673], [-0.370590, -0.474152, -1.579588], [-0.297638, -0.347382, -0.908978], 
    [-0.430542, -0.358459, -0.924648], [-0.513977, -0.296616, -0.786320], [-0.508118, -0.438339, -0.783976], 
    [-0.241890, -0.341949, -0.699532], [-0.433647, -0.465973, -0.527676], [-0.184677, -0.456894, -0.184662], 
    [-0.205505, -0.218857, -0.184662], [-0.057831, -0.325851, 0.035229], [-0.452263, -0.253113, -0.527676], 
    [-0.309341, -0.286606, -0.188160], [-0.300087, -0.408524, -0.191442], [-0.201035, -0.356247, 0.057789], 
    [0.109840, -0.311264, 0.562229], [0.028099, -0.267532, 0.697329], [0.131439, -0.309372, 0.662794], 
    [-0.090843, -0.344620, 0.348455], [0.036934, -0.368530, 0.697329], [0.641289, -0.264786, 1.431250], 
    [0.237656, -0.088501, 1.569847], [0.176292, -0.309891, 1.599121], [0.274399, -0.508469, 1.569847], 
    [0.481552, -0.533249, 1.478346], [0.183594, -0.304825, 1.007299], [-0.012512, -0.262024, 0.605446], 
    [0.037582, -0.317581, 0.300547], [-0.002266, -0.381180, 0.605665], 
];

const TMPL_STATIC_GUN_124TA_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 6, 5], [2, 1, 6], [1, 3, 6], [6, 4, 5], 
    [6, 3, 4], [4, 0, 5], [5, 6, 7], [6, 8, 7], [9, 10, 5], [11, 10, 9], [9, 12, 13], [12, 14, 15], 
    [14, 16, 15], [14, 10, 16], [10, 11, 16], [10, 8, 5], [9, 13, 11], [13, 12, 17], [17, 11, 13], [18, 19, 20], 
    [13, 17, 21], [22, 18, 20], [21, 17, 13], [20, 23, 24], [23, 19, 25], [23, 20, 19], [26, 22, 27], [26, 19, 22], 
    [22, 28, 27], [22, 20, 28], [20, 24, 28], [29, 24, 23], [29, 23, 25], [29, 26, 27], [29, 27, 28], [29, 28, 24], 
    [9, 5, 7], [14, 12, 9], [30, 22, 19], [18, 30, 19], [31, 21, 13], [32, 21, 31], [13, 21, 31], [18, 32, 31], 
    [30, 32, 22], [31, 21, 30], [22, 32, 18], [31, 30, 18], [5, 8, 6], [7, 8, 10], [7, 10, 14], [9, 7, 14], 
    [16, 11, 17], [12, 15, 17], [29, 25, 26], [25, 19, 26], [15, 16, 17], [30, 21, 32], [33, 34, 35], [33, 36, 34], 
    [33, 37, 36], [38, 33, 35], [35, 39, 38], [35, 34, 39], [34, 36, 39], [39, 37, 38], [39, 36, 37], [37, 33, 38], 
    [38, 39, 40], [39, 41, 40], [42, 43, 38], [44, 43, 42], [42, 45, 46], [45, 47, 48], [47, 49, 48], [47, 43, 49], 
    [43, 44, 49], [43, 41, 38], [42, 46, 44], [46, 45, 50], [50, 44, 46], [51, 52, 53], [46, 50, 54], [55, 51, 53], 
    [54, 50, 46], [53, 28, 56], [28, 52, 57], [28, 53, 52], [58, 55, 59], [58, 52, 55], [55, 60, 59], [55, 53, 60], 
    [53, 56, 60], [61, 56, 28], [61, 28, 57], [61, 58, 59], [61, 59, 60], [61, 60, 56], [42, 38, 40], [47, 45, 42], 
    [62, 55, 52], [51, 62, 52], [63, 54, 46], [64, 54, 63], [46, 54, 63], [51, 64, 63], [62, 64, 55], [63, 54, 62], 
    [55, 64, 51], [63, 62, 51], [38, 41, 39], [40, 41, 43], [40, 43, 47], [42, 40, 47], [49, 44, 50], [45, 48, 50], 
    [61, 57, 58], [57, 52, 58], [48, 49, 50], [62, 54, 64], 
];

const TMPL_STATIC_GUN_124TB_VERTS: &[[f32; 3]] = &[
    [-0.326748, -0.359573, -1.599122], [-0.591335, -0.308350, -1.570672], [-0.390659, -0.244827, -1.579587], 
    [-0.578419, -0.455963, -1.570672], [-0.369762, -0.483673, -1.579587], [-0.296810, -0.356903, -0.908977], 
    [-0.429714, -0.367981, -0.924647], [-0.513149, -0.306152, -0.786319], [-0.507290, -0.447861, -0.783975], 
    [-0.241062, -0.351471, -0.699531], [-0.432819, -0.475494, -0.527675], [-0.183849, -0.466415, -0.184661], 
    [-0.204678, -0.228378, -0.184661], [-0.057003, -0.335373, 0.035230], [-0.451435, -0.262650, -0.527675], 
    [-0.308514, -0.296127, -0.188159], [-0.299267, -0.418045, -0.191442], [-0.200207, -0.365768, 0.057790], 
    [0.110668, -0.320786, 0.562230], [0.028927, -0.277054, 0.697330], [0.132267, -0.318909, 0.662795], 
    [-0.090015, -0.354141, 0.348456], [0.037762, -0.378052, 0.697330], [0.434895, 0.000000, 1.478347], 
    [0.642117, -0.274307, 1.431251], [0.238483, -0.098022, 1.569848], [0.177120, -0.319412, 1.599122], 
    [0.275227, -0.517990, 1.569848], [0.482380, -0.542770, 1.478347], [0.184422, -0.314346, 1.007300], 
    [-0.011684, -0.271561, 0.605447], [0.038410, -0.327103, 0.300548], [-0.001438, -0.390701, 0.605666], 
    [-0.377522, 0.220840, -1.599122], [-0.642117, 0.272064, -1.570672], [-0.441441, 0.335587, -1.579587], 
    [-0.629200, 0.124451, -1.570672], [-0.420544, 0.096741, -1.579587], [-0.347591, 0.223511, -0.908977], 
    [-0.480495, 0.212433, -0.924647], [-0.563923, 0.274261, -0.786319], [-0.558064, 0.132538, -0.783975], 
    [-0.291843, 0.228928, -0.699531], [-0.483593, 0.104919, -0.527675], [-0.234631, 0.113998, -0.184661], 
    [-0.255451, 0.352020, -0.184661], [-0.107784, 0.245041, 0.035230], [-0.502216, 0.317764, -0.527675], 
    [-0.359295, 0.284271, -0.188159], [-0.350040, 0.162369, -0.191442], [-0.250988, 0.214645, 0.057790], 
    [0.059887, 0.259628, 0.562230], [-0.021854, 0.303345, 0.697330], [0.081486, 0.261505, 0.662795], 
    [-0.140789, 0.226273, 0.348456], [-0.013020, 0.202347, 0.697330], [0.387409, 0.542770, 1.478347], 
    [0.591335, 0.306107, 1.431251], [0.187710, 0.482376, 1.569848], [0.126339, 0.261002, 1.599122], 
    [0.224445, 0.062424, 1.569848], [0.133640, 0.266068, 1.007300], [-0.062466, 0.308853, 0.605447], 
    [-0.012371, 0.253311, 0.300548], [-0.052219, 0.189697, 0.605666], 
];

const TMPL_STATIC_GUN_124TB_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 6, 5], [2, 1, 6], [1, 3, 6], [6, 4, 5], 
    [6, 3, 4], [4, 0, 5], [5, 6, 7], [6, 8, 7], [9, 10, 5], [11, 10, 9], [9, 12, 13], [12, 14, 15], 
    [14, 16, 15], [14, 10, 16], [10, 11, 16], [10, 8, 5], [9, 13, 11], [13, 12, 17], [17, 11, 13], [18, 19, 20], 
    [13, 17, 21], [22, 18, 20], [21, 17, 13], [20, 23, 24], [23, 19, 25], [23, 20, 19], [26, 22, 27], [26, 19, 22], 
    [22, 28, 27], [22, 20, 28], [20, 24, 28], [29, 24, 23], [29, 23, 25], [29, 26, 27], [29, 27, 28], [29, 28, 24], 
    [9, 5, 7], [14, 12, 9], [30, 22, 19], [18, 30, 19], [31, 21, 13], [32, 21, 31], [13, 21, 31], [18, 32, 31], 
    [30, 32, 22], [31, 21, 30], [22, 32, 18], [31, 30, 18], [5, 8, 6], [7, 8, 10], [7, 10, 14], [9, 7, 14], 
    [16, 11, 17], [12, 15, 17], [29, 25, 26], [25, 19, 26], [15, 16, 17], [30, 21, 32], [33, 34, 35], [33, 36, 34], 
    [33, 37, 36], [38, 33, 35], [35, 39, 38], [35, 34, 39], [34, 36, 39], [39, 37, 38], [39, 36, 37], [37, 33, 38], 
    [38, 39, 40], [39, 41, 40], [42, 43, 38], [44, 43, 42], [42, 45, 46], [45, 47, 48], [47, 49, 48], [47, 43, 49], 
    [43, 44, 49], [43, 41, 38], [42, 46, 44], [46, 45, 50], [50, 44, 46], [51, 52, 53], [46, 50, 54], [55, 51, 53], 
    [54, 50, 46], [53, 56, 57], [56, 52, 58], [56, 53, 52], [59, 55, 60], [59, 52, 55], [55, 23, 60], [55, 53, 23], 
    [53, 57, 23], [61, 57, 56], [61, 56, 58], [61, 59, 60], [61, 60, 23], [61, 23, 57], [42, 38, 40], [47, 45, 42], 
    [62, 55, 52], [51, 62, 52], [63, 54, 46], [64, 54, 63], [46, 54, 63], [51, 64, 63], [62, 64, 55], [63, 54, 62], 
    [55, 64, 51], [63, 62, 51], [38, 41, 39], [40, 41, 43], [40, 43, 47], [42, 40, 47], [49, 44, 50], [45, 48, 50], 
    [61, 58, 59], [58, 52, 59], [48, 49, 50], [62, 54, 64], 
];

const TMPL_STATIC_GUN_216T_VERTS: &[[f32; 3]] = &[
    [0.270683, -0.299797, -1.343799], [0.208412, -0.517540, -1.319894], [0.169930, -0.344887, -1.327384], 
    [0.332939, -0.517540, -1.319894], [0.371407, -0.344887, -1.327384], [0.270638, -0.274529, -0.763846], 
    [0.270180, -0.386604, -0.777015], [0.212303, -0.451912, -0.660771], [0.331367, -0.457390, -0.658801], 
    [0.270180, -0.227470, -0.587840], [0.359947, -0.397072, -0.443425], [0.370583, -0.187996, -0.155177], 
    [0.169792, -0.187996, -0.155177], [0.270180, -0.072212, 0.029605], [0.180397, -0.397072, -0.443425], 
    [0.218895, -0.279884, -0.158116], [0.321632, -0.281059, -0.160874], [0.285133, -0.194313, 0.048564], 
    [0.283470, -0.101219, 0.292821], [0.270241, 0.041161, 0.550355], [0.008018, 0.364143, 1.242309], 
    [0.270256, 0.517525, 1.202731], [0.093132, 0.192543, 1.319200], [0.273964, 0.124962, 1.343801], 
    [0.447380, 0.192543, 1.319200], [0.507027, 0.364143, 1.242309], [0.270256, 0.131447, 0.846469], 
    [0.270241, 0.008278, 0.252561], [0.320564, -0.029732, 0.508962], [0.220070, -0.029594, 0.508779], 
    [0.744225, -0.299782, -1.343801], [0.681953, -0.517525, -1.319894], [0.643486, -0.344887, -1.327386], 
    [0.806480, -0.517525, -1.319894], [0.844963, -0.344887, -1.327386], [0.744179, -0.274529, -0.763848], 
    [0.743721, -0.386589, -0.777017], [0.685844, -0.451912, -0.660773], [0.804909, -0.457390, -0.658803], 
    [0.743721, -0.227455, -0.587842], [0.833488, -0.397072, -0.443425], [0.844124, -0.187981, -0.155179], 
    [0.643333, -0.187981, -0.155179], [0.743721, -0.072197, 0.029603], [0.653938, -0.397072, -0.443425], 
    [0.692451, -0.279869, -0.158118], [0.795189, -0.281059, -0.160876], [0.758675, -0.194298, 0.048560], 
    [0.757011, -0.101204, 0.292819], [0.743797, 0.041176, 0.550353], [0.743797, 0.517540, 1.202731], 
    [0.566673, 0.192558, 1.319200], [0.747505, 0.124962, 1.343799], [0.920921, 0.192558, 1.319200], 
    [0.956856, 0.364159, 1.242307], [0.743797, 0.131447, 0.846469], [0.743782, 0.008278, 0.252561], 
    [0.794106, -0.029732, 0.508962], [0.693611, -0.029579, 0.508777], [-0.253777, -0.299782, -1.343801], 
    [-0.316048, -0.517525, -1.319894], [-0.354515, -0.344872, -1.327386], [-0.191521, -0.517525, -1.319894], 
    [-0.153038, -0.344872, -1.327386], [-0.253822, -0.274513, -0.763848], [-0.254280, -0.386604, -0.777017], 
    [-0.312157, -0.451912, -0.660773], [-0.193092, -0.457390, -0.658803], [-0.254280, -0.227455, -0.587842], 
    [-0.164513, -0.397072, -0.443425], [-0.153877, -0.187981, -0.155179], [-0.354668, -0.187981, -0.155179], 
    [-0.254295, -0.072197, 0.029603], [-0.344063, -0.397057, -0.443425], [-0.305550, -0.279869, -0.158118], 
    [-0.202812, -0.281059, -0.160876], [-0.239326, -0.194298, 0.048560], [-0.240990, -0.101204, 0.292819], 
    [-0.254204, 0.041176, 0.550353], [-0.499001, 0.364159, 1.242307], [-0.254204, 0.517540, 1.202731], 
    [-0.431328, 0.192558, 1.319200], [-0.250496, 0.124962, 1.343799], [-0.077080, 0.192558, 1.319200], 
    [-0.254204, 0.131447, 0.846469], [-0.254219, 0.008278, 0.252561], [-0.203896, -0.029732, 0.508962], 
    [-0.304390, -0.029579, 0.508777], [-0.743385, -0.299782, -1.343801], [-0.805656, -0.517525, -1.319894], 
    [-0.844124, -0.344887, -1.327386], [-0.681114, -0.517525, -1.319894], [-0.642647, -0.344887, -1.327386], 
    [-0.743431, -0.274529, -0.763848], [-0.743889, -0.386589, -0.777017], [-0.801765, -0.451912, -0.660773], 
    [-0.682701, -0.457390, -0.658803], [-0.743889, -0.227455, -0.587842], [-0.654121, -0.397057, -0.443425], 
    [-0.643471, -0.187981, -0.155179], [-0.844261, -0.187981, -0.155179], [-0.743889, -0.072197, 0.029603], 
    [-0.833656, -0.397072, -0.443425], [-0.795158, -0.279869, -0.158118], [-0.692421, -0.281059, -0.160876], 
    [-0.728935, -0.194298, 0.048560], [-0.730598, -0.101204, 0.292819], [-0.743813, 0.041176, 0.550353], 
    [-0.956856, 0.364159, 1.242307], [-0.743813, 0.517540, 1.202731], [-0.920937, 0.192558, 1.319200], 
    [-0.740089, 0.124962, 1.343799], [-0.566673, 0.192558, 1.319200], [-0.743813, 0.131447, 0.846469], 
    [-0.743813, 0.008278, 0.252561], [-0.693489, -0.029732, 0.508962], [-0.793983, -0.029579, 0.508777], 
];

const TMPL_STATIC_GUN_216T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 6, 5], [2, 1, 6], [1, 3, 6], [6, 4, 5], 
    [6, 3, 4], [4, 0, 5], [5, 6, 7], [6, 8, 7], [9, 10, 5], [11, 10, 9], [9, 12, 13], [12, 14, 15], 
    [14, 16, 15], [14, 10, 16], [10, 11, 16], [10, 8, 5], [9, 13, 11], [13, 12, 17], [17, 11, 13], [13, 17, 18], 
    [18, 17, 13], [19, 20, 21], [20, 19, 22], [23, 19, 24], [19, 25, 24], [19, 21, 25], [26, 21, 20], [26, 20, 22], 
    [26, 23, 24], [26, 24, 25], [26, 25, 21], [9, 5, 7], [14, 12, 9], [27, 18, 13], [28, 18, 27], [13, 18, 27], 
    [19, 28, 27], [29, 28, 19], [27, 18, 29], [27, 29, 19], [5, 8, 6], [7, 8, 10], [7, 10, 14], [9, 7, 14], 
    [16, 11, 17], [12, 15, 17], [26, 22, 23], [22, 19, 23], [15, 16, 17], [29, 18, 28], [30, 31, 32], [30, 33, 31], 
    [30, 34, 33], [35, 30, 32], [32, 36, 35], [32, 31, 36], [31, 33, 36], [36, 34, 35], [36, 33, 34], [34, 30, 35], 
    [35, 36, 37], [36, 38, 37], [39, 40, 35], [41, 40, 39], [39, 42, 43], [42, 44, 45], [44, 46, 45], [44, 40, 46], 
    [40, 41, 46], [40, 38, 35], [39, 43, 41], [43, 42, 47], [47, 41, 43], [43, 47, 48], [48, 47, 43], [49, 25, 50], 
    [25, 49, 51], [52, 49, 53], [49, 54, 53], [49, 50, 54], [55, 50, 25], [55, 25, 51], [55, 52, 53], [55, 53, 54], 
    [55, 54, 50], [39, 35, 37], [44, 42, 39], [56, 48, 43], [57, 48, 56], [43, 48, 56], [49, 57, 56], [58, 57, 49], 
    [56, 48, 58], [56, 58, 49], [35, 38, 36], [37, 38, 40], [37, 40, 44], [39, 37, 44], [46, 41, 47], [42, 45, 47], 
    [55, 51, 52], [51, 49, 52], [45, 46, 47], [58, 48, 57], [59, 60, 61], [59, 62, 60], [59, 63, 62], [64, 59, 61], 
    [61, 65, 64], [61, 60, 65], [60, 62, 65], [65, 63, 64], [65, 62, 63], [63, 59, 64], [64, 65, 66], [65, 67, 66], 
    [68, 69, 64], [70, 69, 68], [68, 71, 72], [71, 73, 74], [73, 75, 74], [73, 69, 75], [69, 70, 75], [69, 67, 64], 
    [68, 72, 70], [72, 71, 76], [76, 70, 72], [72, 76, 77], [77, 76, 72], [78, 79, 80], [79, 78, 81], [82, 78, 83], 
    [78, 20, 83], [78, 80, 20], [84, 80, 79], [84, 79, 81], [84, 82, 83], [84, 83, 20], [84, 20, 80], [68, 64, 66], 
    [73, 71, 68], [85, 77, 72], [86, 77, 85], [72, 77, 85], [78, 86, 85], [87, 86, 78], [85, 77, 87], [85, 87, 78], 
    [64, 67, 65], [66, 67, 69], [66, 69, 73], [68, 66, 73], [75, 70, 76], [71, 74, 76], [84, 81, 82], [81, 78, 82], 
    [74, 75, 76], [87, 77, 86], [88, 89, 90], [88, 91, 89], [88, 92, 91], [93, 88, 90], [90, 94, 93], [90, 89, 94], 
    [89, 91, 94], [94, 92, 93], [94, 91, 92], [92, 88, 93], [93, 94, 95], [94, 96, 95], [97, 98, 93], [99, 98, 97], 
    [97, 100, 101], [100, 102, 103], [102, 104, 103], [102, 98, 104], [98, 99, 104], [98, 96, 93], [97, 101, 99], [101, 100, 105], 
    [105, 99, 101], [101, 105, 106], [106, 105, 101], [107, 108, 109], [108, 107, 110], [111, 107, 112], [107, 79, 112], [107, 109, 79], 
    [113, 109, 108], [113, 108, 110], [113, 111, 112], [113, 112, 79], [113, 79, 109], [97, 93, 95], [102, 100, 97], [114, 106, 101], 
    [115, 106, 114], [101, 106, 114], [107, 115, 114], [116, 115, 107], [114, 106, 116], [114, 116, 107], [93, 96, 94], [95, 96, 98], 
    [95, 98, 102], [97, 95, 102], [104, 99, 105], [100, 103, 105], [113, 110, 111], [110, 107, 111], [103, 104, 105], [116, 106, 115], 
];

const TMPL_STATIC_GUN_408T_VERTS: &[[f32; 3]] = &[
    [0.012215, 0.352135, -0.060974], [-0.187546, 0.176079, -0.021286], [-0.121475, 0.392204, -0.001013], 
    [-0.076836, 0.097862, -0.044466], [0.073486, 0.243156, -0.060434], [0.110985, 0.319145, 0.620680], 
    [0.032661, 0.211235, 0.605288], [-0.046745, 0.172188, 0.752687], [0.055672, 0.091850, 0.732840], 
    [0.167297, 0.347923, 0.827635], [0.152344, 0.111427, 0.980661], [0.344284, 0.280403, 1.317474], 
    [0.165771, 0.406502, 1.354853], [0.359612, 0.438225, 1.553350], [-0.007286, 0.224190, 1.014086], 
    [0.146660, 0.286156, 1.342255], [0.236801, 0.220741, 1.319887], [0.292709, 0.307625, 1.572845], 
    [0.518013, 0.532341, 2.073847], [0.489738, 0.457298, 2.207285], [0.542282, 0.541740, 2.173174], 
    [0.388809, 0.375343, 1.860243], [0.637154, 0.877769, 3.018345], [0.925087, 0.897789, 2.932169], 
    [0.563461, 0.679863, 3.102032], [0.681831, 0.497795, 3.097282], [0.887100, 0.451241, 3.064888], 
    [0.997940, 0.622902, 2.970606], [0.612907, 0.555931, 2.513435], [0.411453, 0.463676, 2.125874], 
    [0.445679, 0.494652, 1.815388], [0.500732, 0.400398, 2.107380], [0.721481, -0.148918, -0.075277], 
    [0.517662, -0.322121, -0.046831], [0.600189, -0.128929, -0.055744], [0.629753, -0.401299, -0.046831], 
    [0.781555, -0.257057, -0.055744], [0.738579, -0.124199, 0.614864], [0.662109, -0.233437, 0.599195], 
    [0.565689, -0.260460, 0.737524], [0.669151, -0.341530, 0.739868], [0.770103, -0.077919, 0.824312], 
    [0.735809, -0.300758, 0.996168], [0.887283, -0.103188, 1.339182], [0.706543, 0.024498, 1.339182], 
    [0.875473, 0.073814, 1.559072], [0.574196, -0.186577, 0.996168], [0.688385, -0.096535, 1.335684], 
    [0.780060, -0.163017, 1.332401], [0.806068, -0.055031, 1.581633], [0.971519, 0.211983, 2.086073], 
    [0.927254, 0.148232, 2.221172], [0.983887, 0.229774, 2.186638], [0.867752, 0.037010, 1.872299], 
    [1.275764, 0.650063, 2.955095], [1.012688, 0.264076, 3.122965], [1.214653, 0.219841, 3.093691], 
    [1.363449, 0.364693, 3.002190], [1.013748, 0.272774, 2.531141], [0.859291, 0.147316, 2.129290], 
    [0.930153, 0.152412, 1.824392], [0.949654, 0.083260, 2.129507], [-0.190903, 0.511757, -0.000456], 
    [-0.362984, 0.342079, -0.016386], [-0.300591, 0.530067, 0.013361], [-0.274254, 0.284889, 0.027485], 
    [-0.191910, 0.545616, 0.620913], [-0.260429, 0.446953, 0.606787], [-0.350555, 0.424904, 0.729166], 
    [-0.257462, 0.351952, 0.735733], [-0.168488, 0.590843, 0.809473], [-0.203514, 0.392998, 0.967562], 
    [-0.075226, 0.576759, 1.276793], [-0.237953, 0.691719, 1.269281], [-0.091042, 0.739876, 1.471014], 
    [-0.349030, 0.495796, 0.960844], [-0.254250, 0.582634, 1.267969], [-0.171631, 0.522728, 1.268858], 
    [-0.154114, 0.624184, 1.491886], [-0.117264, 0.715996, 1.754337], [-0.012672, 0.882072, 1.990776], 
    [-0.031181, 1.270210, 2.762362], [0.236382, 1.282478, 2.727930], [-0.058807, 0.787621, 2.012716], 
    [-0.109161, 1.100105, 2.846088], [-0.004623, 0.937553, 2.879211], [0.177948, 0.897285, 2.859343], 
    [0.314148, 1.026253, 2.778303], [0.010414, 0.935448, 2.346224], [-0.048088, 0.815147, 1.709898], 
    [-0.124115, -0.926689, -3.090818], [-0.331177, -1.097588, -3.078398], [-0.246490, -0.905937, -3.096636], 
    [-0.221542, -1.175041, -3.047586], [-0.054840, -1.031883, -3.072100], [-0.215546, -0.825310, -2.415768], 
    [-0.289543, -0.936272, -2.431208], [-0.406578, -0.948738, -2.310221], [-0.305832, -1.027885, -2.278467], 
    [-0.216949, -0.755760, -2.211008], [-0.280037, -0.958244, -2.020699], [-0.182724, -0.722420, -1.682547], 
    [-0.359512, -0.597527, -1.732225], [-0.227135, -0.522392, -1.492304], [-0.438126, -0.846565, -2.065121], 
    [-0.378082, -0.718269, -1.723497], [-0.287918, -0.783684, -1.701290], [-0.300385, -0.648521, -1.466539], 
    [-0.213982, -0.325676, -0.976805], [-0.279488, -0.374413, -0.844656], [-0.217422, -0.296700, -0.878435], 
    [-0.284378, -0.524208, -1.182634], [-0.345482, 0.196831, -0.133417], [-0.046402, 0.208977, -0.126770], 
    [-0.423767, 0.024025, -0.004000], [-0.335953, -0.158318, 0.038349], [-0.132790, -0.203392, 0.052622], 
    [0.029686, -0.068214, -0.027992], [-0.241737, -0.215431, -0.541458], [-0.332008, -0.386223, -0.946947], 
    [-0.214188, -0.414314, -1.232767], [-0.243660, -0.448860, -0.921867], [0.069534, -1.050056, -3.122965], 
    [-0.115952, -1.210014, -3.092192], [-0.013367, -1.282478, -3.101675], [0.125397, -1.149788, -3.112764], 
    [0.118637, -1.050987, -2.491348], [0.047722, -1.150658, -2.505655], [-0.033928, -1.180260, -2.374649], 
    [0.060867, -1.254555, -2.381571], [0.157700, -1.015678, -2.299627], [0.134377, -1.225868, -2.149183], 
    [0.289917, -1.056328, -1.836067], [0.124504, -0.939476, -1.820776], [0.289932, -0.901604, -1.627178], 
    [-0.013535, -1.121376, -2.135509], [0.107582, -1.050316, -1.827719], [0.191322, -1.111061, -1.838545], 
    [0.227318, -1.020561, -1.607672], [0.286079, -0.942070, -1.339327], [0.411667, -0.786430, -1.098856], 
    [0.456017, -0.435799, -0.290224], [0.724754, -0.420677, -0.349550], [0.366379, -0.883797, -1.078472], 
    [0.383202, -0.613686, -0.209217], [0.491516, -0.780525, -0.196198], [0.675041, -0.819862, -0.236197], 
    [0.807045, -0.683800, -0.322674], [0.463844, -0.752312, -0.737549], [0.352943, -0.838570, -1.384363], 
    [-0.600426, -0.574944, -3.095285], [-0.851357, -0.646812, -3.110418], [-0.699234, -0.502663, -3.108103], 
    [-0.788506, -0.767860, -3.077929], [-0.597534, -0.698540, -3.055532], [-0.701881, -0.469902, -2.422579], 
    [-0.809540, -0.541512, -2.451540], [-0.928352, -0.508171, -2.340366], [-0.874069, -0.627052, -2.307692], 
    [-0.694122, -0.412956, -2.213747], [-0.847176, -0.584007, -2.044210], [-0.698807, -0.419350, -1.683170], 
    [-0.800156, -0.224144, -1.735559], [-0.675774, -0.220955, -1.481924], [-0.937805, -0.409462, -2.091057], 
    [-0.865158, -0.329765, -1.737320], [-0.813866, -0.430809, -1.713844], [-0.792526, -0.308876, -1.470987], 
    [-0.632980, -0.064507, -0.953352], [-0.721893, -0.087807, -0.830198], [-0.633453, -0.040123, -0.853556], 
    [-0.754929, -0.211510, -1.178062], [-0.648529, 0.438957, -0.054949], [-0.809052, 0.303047, 0.027840], 
    [-0.766006, 0.100761, 0.060492], [-0.606590, -0.029396, 0.085558], [-0.653191, 0.031898, -0.513931], 
    [-0.763474, -0.071892, -0.936533], [-0.645088, -0.136421, -1.214678], [-0.712929, -0.169655, -0.910118], 
    [-1.158272, -0.196083, -3.113367], [-1.363449, -0.368324, -3.090158], [-1.280365, -0.175529, -3.102243], 
    [-1.251633, -0.447319, -3.079821], [-1.099449, -0.303337, -3.085520], [-1.177582, -0.145653, -2.424910], 
    [-1.253227, -0.255470, -2.440578], [-1.356819, -0.277428, -2.307390], [-1.253738, -0.358223, -2.295168], 
    [-1.157104, -0.091560, -2.216009], [-1.200668, -0.307854, -2.037121], [-1.067322, -0.097481, -1.694059], 
    [-1.247620, 0.029884, -1.710726], [-1.090508, 0.087563, -1.483038], [-1.361893, -0.193947, -2.052027], 
    [-1.265694, -0.091194, -1.710140], [-1.174072, -0.157646, -1.704885], [-1.161140, -0.040413, -1.459295], 
    [-1.022270, 0.245369, -0.957317], [-1.073662, 0.186653, -0.822546], [-1.015213, 0.266914, -0.856997], 
    [-1.114784, 0.062447, -1.169474], [-1.061768, 0.702873, -0.061117], [-0.763878, 0.715843, -0.090412], 
    [-1.150795, 0.515800, 0.033144], [-1.035828, 0.336128, 0.077358], [-1.003525, 0.322746, -0.513332], 
    [-1.136665, 0.182243, -0.918371], [-1.049835, 0.176048, -1.218361], [-1.046539, 0.118355, -0.909811], 
];

const TMPL_STATIC_GUN_408T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [5, 0, 2], [2, 6, 5], [2, 1, 6], [1, 3, 6], [6, 4, 5], 
    [6, 3, 4], [4, 0, 5], [5, 6, 7], [6, 8, 7], [9, 10, 5], [11, 10, 9], [9, 12, 13], [12, 14, 15], 
    [14, 16, 15], [14, 10, 16], [10, 11, 16], [10, 8, 5], [9, 13, 11], [13, 12, 17], [17, 11, 13], [18, 19, 20], 
    [13, 17, 21], [19, 18, 20], [21, 17, 13], [20, 22, 23], [22, 19, 24], [22, 20, 19], [25, 19, 26], [19, 27, 26], 
    [19, 20, 27], [20, 23, 27], [28, 23, 22], [28, 22, 24], [28, 25, 26], [28, 26, 27], [28, 27, 23], [9, 5, 7], 
    [14, 12, 9], [18, 29, 19], [30, 21, 13], [31, 21, 30], [13, 21, 30], [18, 31, 30], [29, 31, 19], [30, 21, 29], 
    [19, 31, 18], [30, 29, 18], [5, 8, 6], [7, 8, 10], [7, 10, 14], [9, 7, 14], [16, 11, 17], [12, 15, 17], 
    [28, 24, 25], [24, 19, 25], [15, 16, 17], [29, 21, 31], [32, 33, 34], [32, 35, 33], [32, 36, 35], [37, 32, 34], 
    [34, 38, 37], [34, 33, 38], [33, 35, 38], [38, 36, 37], [38, 35, 36], [36, 32, 37], [37, 38, 39], [38, 40, 39], 
    [41, 42, 37], [43, 42, 41], [41, 44, 45], [44, 46, 47], [46, 48, 47], [46, 42, 48], [42, 43, 48], [42, 40, 37], 
    [41, 45, 43], [45, 44, 49], [49, 43, 45], [50, 51, 52], [45, 49, 53], [51, 50, 52], [53, 49, 45], [52, 27, 54], 
    [27, 51, 26], [27, 52, 51], [55, 51, 56], [51, 57, 56], [51, 52, 57], [52, 54, 57], [58, 54, 27], [58, 27, 26], 
    [58, 55, 56], [58, 56, 57], [58, 57, 54], [41, 37, 39], [46, 44, 41], [50, 59, 51], [60, 53, 45], [61, 53, 60], 
    [45, 53, 60], [50, 61, 60], [59, 61, 51], [60, 53, 59], [51, 61, 50], [60, 59, 50], [37, 40, 38], [39, 40, 42], 
    [39, 42, 46], [41, 39, 46], [48, 43, 49], [44, 47, 49], [58, 26, 55], [26, 51, 55], [47, 48, 49], [59, 53, 61], 
    [62, 63, 64], [62, 65, 63], [62, 2, 65], [66, 62, 64], [64, 67, 66], [64, 63, 67], [63, 65, 67], [67, 2, 66], 
    [67, 65, 2], [2, 62, 66], [66, 67, 68], [67, 69, 68], [70, 71, 66], [72, 71, 70], [70, 73, 74], [73, 75, 76], 
    [75, 77, 76], [75, 71, 77], [71, 72, 77], [71, 69, 66], [70, 74, 72], [74, 73, 78], [78, 72, 74], [74, 78, 79], 
    [79, 78, 74], [80, 81, 82], [81, 83, 84], [81, 80, 83], [85, 83, 86], [83, 87, 86], [83, 80, 87], [80, 82, 87], 
    [88, 82, 81], [88, 81, 84], [88, 85, 86], [88, 86, 87], [88, 87, 82], [70, 66, 68], [75, 73, 70], [89, 79, 74], 
    [83, 79, 89], [74, 79, 89], [80, 83, 89], [89, 79, 83], [89, 83, 80], [66, 69, 67], [68, 69, 71], [68, 71, 75], 
    [70, 68, 75], [77, 72, 78], [73, 76, 78], [88, 84, 85], [84, 83, 85], [76, 77, 78], [90, 91, 92], [90, 93, 91], 
    [90, 94, 93], [95, 90, 92], [92, 96, 95], [92, 91, 96], [91, 93, 96], [96, 94, 95], [96, 93, 94], [94, 90, 95], 
    [95, 96, 97], [96, 98, 97], [99, 100, 95], [101, 100, 99], [99, 102, 103], [102, 104, 105], [104, 106, 105], [104, 100, 106], 
    [100, 101, 106], [100, 98, 95], [99, 103, 101], [103, 102, 107], [107, 101, 103], [108, 109, 110], [103, 107, 111], [109, 108, 110], 
    [111, 107, 103], [110, 112, 113], [112, 109, 114], [112, 110, 109], [115, 109, 116], [109, 117, 116], [109, 110, 117], [110, 113, 117], 
    [118, 113, 112], [118, 112, 114], [118, 115, 116], [118, 116, 117], [118, 117, 113], [99, 95, 97], [104, 102, 99], [108, 119, 109], 
    [120, 111, 103], [121, 111, 120], [103, 111, 120], [108, 121, 120], [119, 121, 109], [120, 111, 119], [109, 121, 108], [120, 119, 108], 
    [95, 98, 96], [97, 98, 100], [97, 100, 104], [99, 97, 104], [106, 101, 107], [102, 105, 107], [118, 114, 115], [114, 109, 115], 
    [105, 106, 107], [119, 111, 121], [122, 123, 94], [122, 124, 123], [122, 125, 124], [126, 122, 94], [94, 127, 126], [94, 123, 127], 
    [123, 124, 127], [127, 125, 126], [127, 124, 125], [125, 122, 126], [126, 127, 128], [127, 129, 128], [130, 131, 126], [132, 131, 130], 
    [130, 133, 134], [133, 135, 136], [135, 137, 136], [135, 131, 137], [131, 132, 137], [131, 129, 126], [130, 134, 132], [134, 133, 138], 
    [138, 132, 134], [134, 138, 139], [139, 138, 134], [140, 141, 142], [141, 143, 144], [141, 140, 143], [145, 143, 146], [143, 147, 146], 
    [143, 140, 147], [140, 142, 147], [148, 142, 141], [148, 141, 144], [148, 145, 146], [148, 146, 147], [148, 147, 142], [130, 126, 128], 
    [135, 133, 130], [149, 139, 134], [143, 139, 149], [134, 139, 149], [140, 143, 149], [149, 139, 143], [149, 143, 140], [126, 129, 127], 
    [128, 129, 131], [128, 131, 135], [130, 128, 135], [137, 132, 138], [133, 136, 138], [148, 144, 145], [144, 143, 145], [136, 137, 138], 
    [150, 151, 152], [150, 153, 151], [150, 154, 153], [155, 150, 152], [152, 156, 155], [152, 151, 156], [151, 153, 156], [156, 154, 155], 
    [156, 153, 154], [154, 150, 155], [155, 156, 157], [156, 158, 157], [159, 160, 155], [161, 160, 159], [159, 162, 163], [162, 164, 165], 
    [164, 166, 165], [164, 160, 166], [160, 161, 166], [160, 158, 155], [159, 163, 161], [163, 162, 167], [167, 161, 163], [168, 169, 170], 
    [163, 167, 171], [169, 168, 170], [171, 167, 163], [170, 172, 63], [172, 169, 173], [172, 170, 169], [174, 169, 175], [169, 114, 175], 
    [169, 170, 114], [170, 63, 114], [176, 63, 172], [176, 172, 173], [176, 174, 175], [176, 175, 114], [176, 114, 63], [159, 155, 157], 
    [164, 162, 159], [168, 177, 169], [178, 171, 163], [179, 171, 178], [163, 171, 178], [168, 179, 178], [177, 179, 169], [178, 171, 177], 
    [169, 179, 168], [178, 177, 168], [155, 158, 156], [157, 158, 160], [157, 160, 164], [159, 157, 164], [166, 161, 167], [162, 165, 167], 
    [176, 173, 174], [173, 169, 174], [165, 166, 167], [177, 171, 179], [180, 181, 182], [180, 183, 181], [180, 184, 183], [185, 180, 182], 
    [182, 186, 185], [182, 181, 186], [181, 183, 186], [186, 184, 185], [186, 183, 184], [184, 180, 185], [185, 186, 187], [186, 188, 187], 
    [189, 190, 185], [191, 190, 189], [189, 192, 193], [192, 194, 195], [194, 196, 195], [194, 190, 196], [190, 191, 196], [190, 188, 185], 
    [189, 193, 191], [193, 192, 197], [197, 191, 193], [198, 199, 200], [193, 197, 201], [199, 198, 200], [201, 197, 193], [200, 202, 203], 
    [202, 199, 204], [202, 200, 199], [205, 199, 173], [199, 172, 173], [199, 200, 172], [200, 203, 172], [206, 203, 202], [206, 202, 204], 
    [206, 205, 173], [206, 173, 172], [206, 172, 203], [189, 185, 187], [194, 192, 189], [198, 207, 199], [208, 201, 193], [209, 201, 208], 
    [193, 201, 208], [198, 209, 208], [207, 209, 199], [208, 201, 207], [199, 209, 198], [208, 207, 198], [185, 188, 186], [187, 188, 190], 
    [187, 190, 194], [189, 187, 194], [196, 191, 197], [192, 195, 197], [206, 204, 205], [204, 199, 205], [195, 196, 197], [207, 201, 209], 
];

const TMPL_TRUCK_PART_64T_VERTS: &[[f32; 3]] = &[
    [-1.332176, -0.214500, -1.280737], [1.733513, 0.539150, -1.203070], [-0.464222, 2.832394, -1.435837], 
    [-2.562939, 3.705509, -1.444677], [-3.565887, 0.186985, -1.257767], [-1.018265, -2.432785, -1.003214], 
    [2.532368, -1.534035, -0.935955], [3.535305, 1.984478, -1.123045], [0.987431, 4.603527, -1.377220], 
    [-2.696438, 3.851368, -1.795088], [-3.758270, 0.127705, -1.592636], [-1.061878, -2.644863, -1.325680], 
    [2.696392, -1.693825, -1.261660], [3.758270, 2.029808, -1.464693], [1.061840, 4.802425, -1.731174], 
    [-3.652203, 0.123688, -1.893272], [-1.031086, -2.570282, -1.554956], [2.625057, -1.644226, -1.471001], 
    [3.657299, 1.980083, -1.652599], [1.033363, 4.678272, -1.917742], [-2.622746, 3.752216, -2.001785], 
    [-1.545223, 2.684856, -2.431133], [-2.164207, 0.508465, -2.332935], [-0.589436, -1.111454, -2.163782], 
    [1.604359, -0.555012, -2.093187], [2.223377, 1.621372, -2.191748], [0.648571, 3.241310, -2.360542], 
    [0.000561, 1.044121, -2.589521], [-1.878990, -4.126022, 2.589522], [-1.338207, -2.065006, -1.034554], 
    [-2.277302, -4.701378, 2.043183], [-0.882389, -1.969482, -0.988459], [-1.400814, -2.293839, -1.281908], 
    [-1.504597, -4.802425, 2.188867], [-0.595665, -2.523560, -1.235596], [-0.546467, -2.331272, -1.022387], 
    [-1.935493, -4.657288, 2.518801], 
];

const TMPL_TRUCK_PART_64T_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 4], [2, 4, 0], [0, 4, 5], [0, 5, 6], [0, 6, 1], [1, 6, 7], [1, 7, 8], 
    [1, 8, 2], [2, 8, 3], [3, 9, 10], [3, 10, 4], [4, 10, 11], [4, 11, 5], [5, 11, 12], [5, 12, 6], 
    [6, 12, 13], [6, 13, 7], [7, 13, 14], [7, 14, 8], [8, 14, 9], [8, 9, 3], [10, 15, 16], [10, 16, 11], 
    [11, 16, 17], [11, 17, 12], [12, 17, 18], [12, 18, 13], [13, 18, 19], [13, 19, 14], [14, 19, 20], [14, 20, 9], 
    [20, 21, 22], [20, 22, 15], [15, 22, 23], [15, 23, 16], [16, 23, 24], [16, 24, 17], [18, 24, 25], [17, 24, 18], 
    [18, 25, 26], [18, 26, 19], [19, 26, 21], [19, 21, 20], [26, 27, 21], [25, 24, 27], [27, 24, 23], [25, 27, 26], 
    [28, 29, 30], [31, 29, 28], [29, 32, 30], [32, 11, 30], [11, 33, 30], [11, 34, 33], [34, 35, 33], [33, 35, 28], 
    [35, 31, 28], [27, 23, 22], [27, 22, 21], [28, 30, 36], [30, 33, 36], [33, 28, 36], [9, 15, 10], [15, 9, 20], 
];

const TMPL_TRUCK_YOKE41_VERTS: &[[f32; 3]] = &[
    [-0.736887, -2.677624, 0.139531], [-0.175440, 1.493023, 3.614329], [-0.000193, 1.350277, 3.530722], 
    [-0.199564, 1.444050, 3.813371], [-0.850325, -2.811337, 0.316058], [0.196657, 1.332218, 3.833844], 
    [-0.656603, -2.836788, 0.293880], [0.220736, 1.381184, 3.634777], [0.418173, 2.820026, 3.791707], 
    [0.435686, 3.711784, 4.274581], [0.624563, 3.608986, 4.192840], [-0.011698, 2.424278, 3.635035], 
    [0.581339, 2.286465, 3.677254], [0.302603, 2.397964, 3.571158], [-0.611559, -3.430641, -4.473054], 
    [-0.833586, -3.773987, -4.459413], [-0.469835, -3.805012, -4.445056], [0.850325, 3.692593, 4.473054], 
    [0.454126, 3.805012, 4.455537], [0.831869, 3.599377, 4.292075], [0.680983, 2.753632, 3.977368], 
    [0.559530, 2.581299, 4.295220], [0.144629, 2.916306, 3.948647], [0.120924, 2.751671, 4.278744], 
    [0.476892, 2.101109, 4.198688], [-0.078653, 2.192196, 4.173346], 
];

const TMPL_TRUCK_YOKE41_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [4, 5, 3], [4, 6, 5], [6, 7, 5], [6, 0, 7], [0, 2, 7], 
    [8, 9, 10], [2, 1, 11], [1, 3, 11], [5, 7, 12], [7, 13, 12], [14, 4, 0], [14, 15, 4], [15, 6, 4], 
    [15, 16, 6], [16, 0, 6], [16, 14, 0], [10, 9, 17], [9, 18, 17], [19, 10, 17], [7, 2, 13], [2, 11, 13], 
    [20, 10, 19], [17, 21, 19], [22, 23, 9], [8, 10, 20], [22, 9, 8], [8, 20, 12], [12, 13, 8], [21, 24, 20], 
    [22, 8, 13], [13, 11, 22], [11, 3, 25], [23, 22, 25], [5, 12, 24], [20, 24, 12], [19, 21, 20], [18, 9, 23], 
    [22, 11, 25], 
];

const TMPL_TRUCK_YOKE39_VERTS: &[[f32; 3]] = &[
    [-0.436227, -2.634034, 0.069072], [-0.491879, 1.279548, 3.682245], [-0.322751, 1.154326, 3.564801], 
    [-0.482528, 1.218345, 3.879137], [-0.513127, -2.784770, 0.251482], [-0.081594, 1.134015, 3.833843], 
    [-0.323781, -2.795167, 0.199435], [-0.090985, 1.195209, 3.636936], [0.038024, 2.633899, 3.854563], 
    [0.072871, 3.497388, 4.385502], [0.253243, 3.412812, 4.270446], [-0.385129, 2.217631, 3.737989], 
    [0.214869, 2.120221, 3.683522], [-0.083091, 2.217177, 3.626967], [-0.186517, -3.217502, -4.550210], 
    [-0.382133, -3.575992, -4.525960], [-0.019176, -3.581824, -4.567346], [0.513127, 3.497052, 4.519105], 
    [0.112628, 3.581824, 4.567346], [0.473355, 3.412627, 4.337241], [0.329515, 2.576451, 3.994872], 
    [0.268483, 2.379094, 4.315496], [-0.214080, 2.701930, 4.055902], [-0.177312, 2.518516, 4.374710], 
    [0.202241, 1.900125, 4.201742], [-0.355330, 1.952750, 4.264371], 
];

const TMPL_TRUCK_YOKE39_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [0, 4, 3], [4, 5, 3], [4, 6, 5], [6, 7, 5], [6, 0, 7], [0, 2, 7], 
    [8, 9, 10], [2, 1, 11], [1, 3, 11], [5, 7, 12], [7, 13, 12], [14, 4, 0], [14, 15, 4], [15, 6, 4], 
    [15, 16, 6], [16, 0, 6], [16, 14, 0], [10, 9, 17], [9, 18, 17], [19, 10, 17], [7, 2, 13], [2, 11, 13], 
    [20, 10, 19], [17, 21, 19], [22, 23, 9], [8, 10, 20], [22, 9, 8], [21, 24, 20], [22, 8, 13], [13, 11, 22], 
    [11, 3, 25], [23, 22, 25], [5, 12, 24], [20, 24, 12], [19, 21, 20], [18, 9, 23], [22, 11, 25], 
];

const TMPL_BRASERO_FULL_VERTS: &[[f32; 3]] = &[
    [-0.020491, 0.338711, -0.824844], [-0.436590, 0.414879, -0.862411], [0.098894, 0.767582, -0.597733], 
    [-0.628782, -0.182312, -0.922165], [-0.964945, -0.164310, -0.770554], [-0.475912, -0.858803, -0.695877], 
    [-0.222967, -0.496662, -0.920120], [0.466421, -0.815414, -0.683578], [0.175283, -0.503918, -0.914139], 
    [0.848280, -0.045757, -0.697495], [0.462328, -0.028046, -0.820023], [-0.679342, 0.650436, -0.369003], 
    [0.041513, 0.903912, -0.339798], [-1.156408, -0.149342, -0.476730], [-0.509512, -0.839996, -0.444962], 
    [0.381945, -0.972652, -0.248642], [0.925470, 0.003777, -0.294388], [-0.571760, 0.411118, 0.099869], 
    [0.150007, 0.591778, 0.280624], [-0.998423, -0.165722, -0.083176], [0.194185, -0.810127, 0.081284], 
    [0.579355, 0.028202, 0.242844], [-0.392168, 0.470020, 0.908768], [0.161337, 0.500923, 0.931503], 
    [-0.677900, 0.154610, 0.975266], [-0.606733, -0.399178, 0.970383], [-0.432951, -0.622349, 0.438644], 
    [-0.351328, -0.706814, 0.992355], [0.046625, -0.678646, 1.026871], [0.326078, -0.501049, 1.047836], 
    [0.547571, 0.137753, 0.953476], [-0.508440, 0.681053, 1.328293], [0.091684, 0.658127, 1.383255], 
    [-0.924929, 0.294304, 1.268600], [-0.913809, -0.275566, 1.239120], [-0.506762, -0.785549, 1.239029], 
    [0.154455, -0.774929, 1.310745], [0.535021, -0.330906, 1.371811], [0.523901, 0.238964, 1.401291], 
    [0.907557, -0.488094, -1.364304], [1.156408, -0.402493, -1.358139], [0.762304, -0.418556, -1.023178], 
    [1.009577, -0.336685, -0.900803], [0.370600, -0.472271, -0.662064], [0.705961, -0.376442, -0.654404], 
    [0.930758, -0.076328, -1.017746], [1.058969, -0.119778, -1.350388], [0.553995, -0.083614, -0.647079], 
    [-0.882441, 0.533676, -1.355881], [-1.126463, 0.435169, -1.362381], [-0.806086, 0.481564, -1.032364], 
    [-0.967649, 0.376366, -0.921585], [-0.442194, 0.389999, -0.737228], [-0.731741, 0.271809, -0.745132], 
    [-0.858915, 0.112156, -0.999802], [-1.014357, 0.157936, -1.369766], [-0.515978, 0.058754, -0.748856], 
    [0.563669, 0.802082, -1.327499], [0.480097, 1.051601, -1.320633], [0.461214, 0.609306, -0.994247], 
    [0.376055, 0.855099, -0.871140], [0.270090, 0.217052, -0.641281], [0.177008, 0.553139, -0.631760], 
    [0.120611, 0.780960, -1.001236], [0.196466, 0.956799, -1.327560], [-0.122854, 0.409859, -0.539474], 
    [-0.564135, -0.741184, -1.392502], [-0.476618, -1.051601, -1.401291], [-0.492285, -0.691433, -1.065811], 
    [-0.397734, -0.917702, -0.955429], [-0.330767, -0.410439, -0.761429], [-0.354021, -0.722237, -0.771927], 
    [-0.186739, -0.903915, -1.023300], [-0.225306, -1.008492, -1.396469], [-0.067087, -0.624374, -0.764694], 
];

const TMPL_BRASERO_FULL_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [1, 3, 4], [3, 5, 4], [3, 6, 5], [6, 7, 5], [6, 8, 7], [8, 9, 7], [8, 10, 9], 
    [10, 2, 9], [10, 0, 2], [2, 11, 12], [2, 1, 11], [1, 13, 11], [1, 4, 13], [4, 14, 13], [4, 5, 14], 
    [5, 15, 14], [5, 7, 15], [7, 16, 15], [7, 9, 16], [9, 12, 16], [9, 2, 12], [12, 17, 18], [12, 11, 17], 
    [11, 19, 17], [11, 13, 19], [13, 14, 19], [14, 15, 20], [15, 21, 20], [15, 16, 21], [16, 18, 21], [16, 12, 18], 
    [18, 22, 23], [18, 17, 22], [17, 19, 22], [22, 19, 24], [24, 19, 25], [19, 26, 25], [19, 14, 26], [14, 20, 26], 
    [27, 26, 28], [20, 29, 28], [20, 21, 29], [21, 30, 29], [21, 23, 30], [21, 18, 23], [23, 31, 32], [23, 22, 31], 
    [22, 33, 31], [22, 24, 33], [24, 34, 33], [24, 25, 34], [25, 35, 34], [25, 27, 35], [27, 36, 35], [27, 28, 36], 
    [28, 37, 36], [28, 29, 37], [29, 38, 37], [29, 30, 38], [30, 32, 38], [30, 23, 32], [26, 20, 28], [25, 26, 27], 
    [39, 40, 41], [42, 41, 40], [41, 42, 43], [44, 43, 42], [45, 46, 41], [39, 41, 46], [47, 45, 43], [41, 43, 45], 
    [45, 47, 42], [44, 42, 47], [46, 45, 40], [42, 40, 45], [48, 49, 50], [51, 50, 49], [50, 51, 52], [53, 52, 51], 
    [54, 55, 50], [48, 50, 55], [56, 54, 52], [50, 52, 54], [54, 56, 51], [53, 51, 56], [55, 54, 49], [51, 49, 54], 
    [57, 58, 59], [60, 59, 58], [59, 60, 61], [62, 61, 60], [63, 64, 59], [57, 59, 64], [65, 63, 61], [59, 61, 63], 
    [63, 65, 60], [62, 60, 65], [64, 63, 58], [60, 58, 63], [66, 67, 68], [69, 68, 67], [68, 69, 70], [71, 70, 69], 
    [72, 73, 68], [66, 68, 73], [74, 72, 70], [68, 70, 72], [72, 74, 69], [71, 69, 74], [73, 72, 67], [69, 67, 72], 
];

const TMPL_TARGET_VERTS: &[[f32; 3]] = &[
    [-1.730930, -0.240051, -1.464785], [-2.522968, 0.803772, -2.472151], [-2.202457, 0.133881, -2.631556], 
    [-2.086117, -0.952667, 0.459669], [1.987431, 0.090240, -0.061045], [1.953381, -0.965195, 1.580225], 
    [2.472256, 0.796875, -2.552446], [-1.946651, -1.056274, 1.955919], [-1.669415, -1.511429, 1.383913], 
    [2.522968, 1.511429, -2.309336], [-1.999111, 0.430084, -1.271673], [1.977818, 0.794571, 0.179224], 
    [-2.378605, -0.351593, 0.819197], [1.992733, -0.369400, 2.049673], [0.713314, -1.460999, 2.047556], 
    [0.710575, -0.954758, 2.631556], 
];

const TMPL_TARGET_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [2, 6, 0], [7, 3, 8], [9, 4, 6], [0, 6, 4], [3, 10, 0], [0, 10, 1], 
    [0, 4, 3], [8, 3, 5], [9, 11, 4], [3, 12, 10], [3, 7, 12], [11, 13, 5], [4, 11, 5], [7, 14, 15], 
    [14, 8, 5], [7, 8, 14], [15, 5, 13], [15, 14, 5], 
];

const TMPL_STEEMWALL_VERTS: &[[f32; 3]] = &[
    [-0.415592, -0.606843, -0.489425], [-0.456516, -0.508160, 0.724604], [-0.265919, 0.596452, -0.506979], 
    [0.456516, -0.936648, 1.128962], [0.099918, 0.645190, 0.784720], [-0.042385, -0.680272, 0.779002], 
    [-0.362751, 0.502796, 0.698870], [0.456509, 1.037770, -1.128962], [0.456509, -1.037770, -1.055350], 
    [-0.108509, -0.753711, -0.580546], [0.096928, 0.646436, -0.601695], [0.456509, 0.944024, 1.100750], 
];

const TMPL_STEEMWALL_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [1, 6, 2], [0, 5, 1], [1, 5, 6], [7, 8, 9], [9, 5, 0], [4, 2, 6], 
    [4, 10, 2], [2, 10, 0], [10, 9, 0], [5, 4, 6], [8, 3, 5], [10, 7, 9], [3, 11, 4], [11, 7, 4], 
    [8, 5, 9], [7, 10, 4], 
];

const TMPL_STEEMWALL_B_VERTS: &[[f32; 3]] = &[
    [-0.456512, -0.508160, 0.724606], [-0.415588, -0.606842, -0.489426], [-0.265923, 0.596455, -0.506981], 
    [0.099922, 0.645191, 0.784721], [0.456512, -0.936646, 1.128963], [-0.042381, -0.680271, 0.779003], 
    [-0.362747, 0.502796, 0.698872], [0.456512, -1.037769, -1.055351], [0.456512, 1.037769, -1.128963], 
    [-0.108505, -0.753712, -0.580547], [0.096924, 0.646439, -0.601692], [0.456512, 0.944027, 1.100750], 
];

const TMPL_STEEMWALL_B_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 0, 2], [5, 1, 0], [5, 0, 6], [7, 8, 9], [5, 9, 1], [2, 3, 6], 
    [10, 3, 2], [10, 2, 1], [9, 10, 1], [3, 5, 6], [4, 7, 5], [8, 10, 9], [11, 4, 3], [8, 11, 3], 
    [5, 7, 9], [10, 8, 3], 
];

const TMPL_DIPSTICK_34T_R0_VERTS: &[[f32; 3]] = &[
    [0.038452, 0.033909, -1.531244], [-0.090408, 0.006893, -1.531244], [0.023163, -0.014835, 1.410212], 
    [0.006958, -0.093929, -1.531244], [0.023712, -0.106976, 1.441751], [-0.068893, -0.011066, 1.441751], 
    [-0.057037, -0.014820, 1.672190], [0.047989, 0.009136, 1.653177], [0.020386, -0.094982, 1.634165], 
    [0.153030, 0.144558, -1.578722], [-0.049057, 0.232960, -1.578722], [-0.219742, 0.138157, -1.578722], 
    [-0.230515, -0.068470, -1.578722], [-0.073257, -0.231312, -1.578722], [0.133621, -0.227764, -1.578722], 
    [0.234329, -0.060482, -1.578722], [0.271423, 0.258884, -1.672190], [-0.040497, 0.371822, -1.672190], 
    [-0.327469, 0.196987, -1.672190], [-0.373398, -0.133968, -1.672190], [-0.143707, -0.371822, -1.672190], 
    [0.188660, -0.337475, -1.672190], [0.373398, -0.056782, -1.672190], 
];

const TMPL_DIPSTICK_34T_R0_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [1, 3, 2], [3, 0, 2], [2, 4, 5], [2, 6, 7], [2, 5, 6], [5, 8, 6], [5, 4, 8], 
    [4, 7, 8], [4, 2, 7], [9, 10, 0], [1, 0, 10], [10, 11, 1], [11, 12, 1], [3, 1, 12], [12, 13, 3], 
    [13, 14, 3], [0, 3, 14], [14, 15, 0], [15, 9, 0], [16, 17, 10], [10, 9, 16], [17, 18, 11], [11, 10, 17], 
    [18, 19, 12], [12, 11, 18], [19, 20, 13], [13, 12, 19], [20, 21, 14], [14, 13, 20], [21, 22, 15], [15, 14, 21], 
    [22, 16, 9], [9, 15, 22], 
];

const TMPL_DIPSTICK_35T_R0_VERTS: &[[f32; 3]] = &[
    [0.312828, 0.068493, -0.087612], [0.158531, 0.068432, -0.361122], [0.319038, 0.188282, -0.104015], 
    [0.196999, -0.019032, -0.265625], [-0.069954, -0.152325, -0.360302], [0.029335, -0.181805, -0.259186], 
    [-0.196754, -0.321575, -0.106838], [-0.066978, -0.298641, -0.084934], [-0.121025, -0.280811, 0.218895], 
    [-0.010048, -0.274204, 0.138447], [0.094841, -0.091793, 0.361122], [0.142784, -0.140163, 0.237595], 
    [0.290688, 0.116978, 0.217415], [0.294060, 0.020031, 0.134438], [-0.013908, 0.190548, -0.303371], 
    [0.067268, 0.321575, -0.112267], [-0.185814, 0.024700, -0.302761], [-0.319038, -0.051090, -0.110893], 
    [-0.313225, 0.020260, 0.127750], [-0.172783, 0.185009, 0.233467], [-0.003441, 0.319111, 0.126648], 
    [-0.185204, 0.176624, -0.055828], 
];

const TMPL_DIPSTICK_35T_R0_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8], 
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 2, 12], [13, 0, 2], [2, 14, 15], [2, 1, 14], 
    [1, 16, 14], [1, 4, 16], [4, 17, 16], [4, 6, 17], [6, 18, 17], [6, 8, 18], [8, 19, 18], [8, 10, 19], 
    [10, 20, 19], [10, 12, 20], [12, 15, 20], [12, 2, 15], [21, 20, 15], [19, 20, 21], [18, 21, 17], [19, 21, 18], 
    [14, 21, 15], [21, 14, 16], [17, 21, 16], 
];

const TMPL_DIPSTICK_49T_R0_VERTS: &[[f32; 3]] = &[
    [0.920326, 0.038498, 0.434818], [0.307381, -0.314217, 0.636578], [0.718849, 0.121758, 0.353912], 
    [0.444237, -0.465324, 0.757359], [-0.113152, -0.683701, 0.368580], [-0.031883, -0.882233, 0.443661], 
    [0.978889, 0.191498, -0.270695], [0.422035, 0.222122, -1.059330], [0.892845, 0.573692, -0.305119], 
    [0.607796, -0.087212, -0.853542], [-0.248207, -0.425453, -1.056919], [0.080772, -0.598831, -0.833809], 
    [-0.620186, -0.921936, -0.313404], [-0.217506, -0.964706, -0.264473], [-0.398048, -0.802376, 0.642117], 
    [0.235191, -0.247894, 1.059330], [0.809685, 0.364517, 0.637772], [-0.083809, 0.580345, -0.889912], 
    [0.154289, 0.964706, -0.329319], [-0.588127, 0.093834, -0.888123], [-0.978889, -0.128487, -0.325294], 
    [-0.961861, 0.080795, 0.374744], [-0.549858, 0.564095, 0.684856], [-0.053123, 0.957466, 0.371517], 
    [-0.586296, 0.539497, -0.163761], [-0.261497, -0.744621, -0.233818], [0.005287, -0.425056, -0.686802], 
    [0.770348, 0.253120, -0.243305], [0.461876, 0.018311, -0.704838], 
];

const TMPL_DIPSTICK_49T_R0_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 1], [3, 5, 4], [3, 1, 0], [6, 7, 8], [6, 9, 7], [9, 10, 7], [9, 11, 10], 
    [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 5, 14], [5, 15, 14], [5, 3, 15], [3, 16, 15], [3, 0, 16], 
    [0, 8, 16], [0, 6, 8], [8, 17, 18], [8, 7, 17], [7, 19, 17], [7, 10, 19], [10, 20, 19], [10, 12, 20], 
    [12, 21, 20], [12, 14, 21], [14, 22, 21], [14, 15, 22], [15, 23, 22], [15, 16, 23], [16, 18, 23], [16, 8, 18], 
    [24, 23, 18], [22, 23, 24], [21, 24, 20], [22, 24, 21], [17, 24, 18], [4, 5, 13], [25, 4, 13], [25, 13, 11], 
    [26, 25, 11], [27, 9, 6], [0, 27, 6], [26, 11, 9], [28, 26, 9], [27, 28, 9], [0, 2, 27], [24, 17, 19], 
    [20, 24, 19], 
];

const TMPL_DIPSTICK_54T_R0_VERTS: &[[f32; 3]] = &[
    [0.038437, 0.033909, -1.311625], [-0.215958, -0.148815, 0.961241], [-0.106186, -0.125805, 0.961241], 
    [-0.090424, 0.006893, -1.311628], [-0.133026, -0.234699, 0.961241], [0.006943, -0.093929, -1.311625], 
    [-0.171494, -0.010159, 1.039522], [-0.044128, -0.065868, 1.039522], [-0.279068, -0.069912, 1.039522], 
    [-0.285858, -0.200123, 1.039522], [-0.186737, -0.302761, 1.039522], [-0.056366, -0.300518, 1.039522], 
    [0.007111, -0.195095, 1.039522], [-0.165054, -0.033276, 1.443518], [-0.057327, -0.078602, 1.406855], 
    [-0.257858, -0.085995, 1.452574], [-0.265839, -0.197079, 1.427202], [-0.182999, -0.282864, 1.386507], 
    [-0.071701, -0.278759, 1.361132], [-0.015778, -0.187855, 1.370188], [0.153015, 0.144558, -1.359102], 
    [-0.049057, 0.232960, -1.359102], [-0.219757, 0.138157, -1.359102], [-0.230530, -0.068470, -1.359102], 
    [-0.073257, -0.231319, -1.359102], [0.133606, -0.227764, -1.359102], [0.234314, -0.060482, -1.359106], 
    [0.271408, 0.258884, -1.452570], [-0.040512, 0.371822, -1.452570], [-0.327469, 0.196987, -1.452574], 
    [-0.373398, -0.133968, -1.452570], [-0.143707, -0.371822, -1.452570], [0.188644, -0.337475, -1.452570], 
    [0.373398, -0.056782, -1.452570], 
];

const TMPL_DIPSTICK_54T_R0_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 2, 4], [5, 0, 2], [2, 6, 7], [2, 8, 6], 
    [2, 1, 8], [1, 9, 8], [1, 10, 9], [1, 4, 10], [4, 11, 10], [4, 12, 11], [4, 2, 12], [2, 7, 12], 
    [7, 13, 14], [7, 6, 13], [6, 15, 13], [6, 8, 15], [8, 16, 15], [8, 9, 16], [9, 17, 16], [9, 10, 17], 
    [10, 18, 17], [10, 11, 18], [11, 19, 18], [11, 12, 19], [12, 14, 19], [12, 7, 14], [20, 21, 0], [3, 0, 21], 
    [21, 22, 3], [22, 23, 3], [5, 3, 23], [23, 24, 5], [24, 25, 5], [0, 5, 25], [25, 26, 0], [26, 20, 0], 
    [27, 28, 21], [21, 20, 27], [28, 29, 22], [22, 21, 28], [29, 30, 23], [23, 22, 29], [30, 31, 24], [24, 23, 30], 
    [31, 32, 25], [25, 24, 31], [32, 33, 26], [26, 25, 32], [33, 27, 20], [20, 26, 33], 
];

const TMPL_DIPSTICK_54T_R1_VERTS: &[[f32; 3]] = &[
    [0.545090, 0.022804, 0.257532], [0.182068, -0.186104, 0.377028], [0.425766, 0.072121, 0.209612], 
    [0.263123, -0.275597, 0.448565], [-0.067017, -0.404938, 0.218302], [-0.018875, -0.522522, 0.262770], 
    [0.579773, 0.113419, -0.160326], [0.249969, 0.131554, -0.627417], [0.528809, 0.339790, -0.180716], 
    [0.359985, -0.051651, -0.505533], [-0.147003, -0.251984, -0.625990], [0.047852, -0.354675, -0.493845], 
    [-0.367310, -0.546043, -0.185621], [-0.128815, -0.571373, -0.156641], [-0.235748, -0.475227, 0.380308], 
    [0.139297, -0.146820, 0.627417], [0.479568, 0.215897, 0.377737], [-0.049637, 0.343727, -0.527075], 
    [0.091385, 0.571373, -0.195051], [-0.348328, 0.055580, -0.526014], [-0.579773, -0.076096, -0.192667], 
    [-0.569687, 0.047859, 0.221952], [-0.325668, 0.334106, 0.405622], [-0.031464, 0.567093, 0.220041], 
    [-0.347244, 0.319534, -0.096994], [-0.154877, -0.441025, -0.138487], [0.003143, -0.251747, -0.406778], 
    [0.456253, 0.149918, -0.144106], [0.273560, 0.010849, -0.417459], 
];

const TMPL_DIPSTICK_54T_R1_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 1], [3, 5, 4], [3, 1, 0], [6, 7, 8], [6, 9, 7], [9, 10, 7], [9, 11, 10], 
    [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 5, 14], [5, 15, 14], [5, 3, 15], [3, 16, 15], [3, 0, 16], 
    [0, 8, 16], [0, 6, 8], [8, 17, 18], [8, 7, 17], [7, 19, 17], [7, 10, 19], [10, 20, 19], [10, 12, 20], 
    [12, 21, 20], [12, 14, 21], [14, 22, 21], [14, 15, 22], [15, 23, 22], [15, 16, 23], [16, 18, 23], [16, 8, 18], 
    [24, 23, 18], [22, 23, 24], [21, 24, 20], [22, 24, 21], [17, 24, 18], [4, 5, 13], [25, 4, 13], [25, 13, 11], 
    [26, 25, 11], [27, 9, 6], [0, 27, 6], [26, 11, 9], [28, 26, 9], [27, 28, 9], [0, 2, 27], [24, 17, 19], 
    [20, 24, 19], [1, 4, 25], [1, 25, 26], [27, 1, 28], [1, 26, 28], [2, 1, 27], 
];

const TMPL_DIPSTICK_54T_R2_VERTS: &[[f32; 3]] = &[
    [-0.493591, 0.200760, 0.257532], [-0.079803, 0.265701, 0.377031], [-0.399857, 0.111969, 0.209612], 
    [-0.123413, 0.378296, 0.448565], [0.231140, 0.380737, 0.218302], [0.326111, 0.382935, -0.138487], 
    [0.228348, 0.507767, 0.262770], [-0.558441, 0.128601, -0.160326], [-0.257034, -0.006531, -0.627417], 
    [-0.591995, -0.100998, -0.180716], [-0.294098, 0.203934, -0.505533], [0.251007, 0.209274, -0.625990], 
    [0.105896, 0.374969, -0.493845], [0.562073, 0.404846, -0.185621], [0.348495, 0.513977, -0.156641], 
    [0.413864, 0.385895, 0.380312], [-0.053970, 0.213699, 0.627417], [-0.501617, -0.002975, 0.377737], 
    [-0.053375, -0.311966, -0.527075], [-0.266602, -0.473953, -0.195051], [0.328735, -0.149994, -0.526014], 
    [0.591995, -0.110016, -0.192663], [0.538162, -0.222122, 0.221952], [0.207764, -0.401901, 0.405626], 
    [-0.150391, -0.513977, 0.220041], [0.233139, -0.396042, -0.096991], [0.110748, 0.262863, -0.406778], 
    [-0.456207, 0.050262, -0.144102], [-0.235809, 0.114624, -0.417459], 
];

const TMPL_DIPSTICK_54T_R2_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 1], [1, 4, 5], [3, 6, 4], [3, 1, 0], [7, 8, 9], [7, 10, 8], [10, 11, 8], 
    [10, 12, 11], [12, 13, 11], [12, 14, 13], [14, 15, 13], [14, 6, 15], [6, 16, 15], [6, 3, 16], [3, 17, 16], 
    [3, 0, 17], [0, 9, 17], [0, 7, 9], [9, 18, 19], [9, 8, 18], [8, 20, 18], [8, 11, 20], [11, 21, 20], 
    [11, 13, 21], [13, 22, 21], [13, 15, 22], [15, 23, 22], [15, 16, 23], [16, 24, 23], [16, 17, 24], [17, 19, 24], 
    [17, 9, 19], [25, 24, 19], [23, 24, 25], [22, 25, 21], [23, 25, 22], [18, 25, 19], [4, 6, 14], [5, 4, 14], 
    [5, 14, 12], [26, 5, 12], [27, 10, 7], [0, 27, 7], [1, 5, 26], [27, 1, 28], [26, 12, 10], [1, 26, 28], 
    [28, 26, 10], [27, 28, 10], [2, 1, 27], [0, 2, 27], [25, 18, 20], [21, 25, 20], 
];

const TMPL_DIPSTICK_54T_R3_VERTS: &[[f32; 3]] = &[
    [-0.022102, -0.058189, -1.311626], [0.099236, -0.007088, -1.311626], [0.141762, 0.114449, 0.961243], 
    [0.157951, 0.224083, 0.961243], [-0.015572, 0.073311, -1.311626], [0.051201, 0.201424, 0.961243], 
    [0.175560, 0.025124, 1.039520], [0.039909, 0.055519, 1.039520], [0.269753, 0.104301, 1.039520], 
    [0.251579, 0.233421, 1.039520], [0.134697, 0.315254, 1.039520], [0.007149, 0.288185, 1.039520], 
    [-0.035042, 0.172585, 1.039520], [0.164833, 0.046593, 1.443520], [0.050423, 0.070518, 1.406853], 
    [0.245872, 0.116051, 1.452572], [0.232521, 0.226616, 1.427200], [0.134819, 0.295006, 1.386505], 
    [0.026360, 0.269753, 1.361134], [-0.011208, 0.169853, 1.370186], [-0.113457, -0.188667, -1.359104], 
    [0.101768, -0.236885, -1.359104], [0.251244, -0.111259, -1.359104], [0.222389, 0.093620, -1.359104], 
    [0.036934, 0.223473, -1.359104], [-0.165459, 0.180519, -1.359104], [-0.232399, -0.002907, -1.359104], 
    [-0.207863, -0.323494, -1.452572], [0.119865, -0.374840, -1.452572], [0.368202, -0.148445, -1.452572], 
    [0.350136, 0.185188, -1.452572], [0.079277, 0.374840, -1.452572], [-0.240410, 0.277702, -1.452572], 
    [-0.368202, -0.033073, -1.452572], 
];

const TMPL_DIPSTICK_54T_R3_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [1, 3, 2], [1, 4, 3], [4, 5, 3], [4, 0, 5], [0, 2, 5], [2, 6, 7], [2, 8, 6], 
    [2, 9, 8], [2, 3, 9], [3, 10, 9], [3, 11, 10], [3, 5, 11], [5, 12, 11], [5, 7, 12], [5, 2, 7], 
    [7, 13, 14], [7, 6, 13], [6, 15, 13], [6, 8, 15], [8, 16, 15], [8, 9, 16], [9, 17, 16], [9, 10, 17], 
    [10, 18, 17], [10, 11, 18], [11, 19, 18], [11, 12, 19], [12, 14, 19], [12, 7, 14], [20, 21, 0], [1, 0, 21], 
    [21, 22, 1], [22, 23, 1], [4, 1, 23], [23, 24, 4], [24, 25, 4], [0, 4, 25], [25, 26, 0], [26, 20, 0], 
    [27, 28, 21], [21, 20, 27], [28, 29, 22], [22, 21, 28], [29, 30, 23], [23, 22, 29], [30, 31, 24], [24, 23, 30], 
    [31, 32, 25], [25, 24, 31], [32, 33, 26], [26, 25, 32], [33, 27, 20], [20, 26, 33], 
];

const TMPL_DIPSTICK_62T_R0_VERTS: &[[f32; 3]] = &[
    [0.086510, 0.078369, -1.769550], [-0.037407, 0.132576, -1.769550], [0.034401, 0.224533, 1.277905], 
    [-0.117638, 0.192657, 1.277905], [-0.142082, 0.074440, -1.769550], [-0.148689, -0.052269, -1.769554], 
    [-0.002754, 0.073700, 1.277905], [-0.052254, -0.152130, -1.769554], [0.074608, -0.149948, -1.769550], 
    [0.136360, -0.047371, -1.769550], [-0.056038, 0.384705, 1.386326], [0.120354, 0.307541, 1.386326], 
    [-0.205025, 0.301949, 1.386326], [-0.214439, 0.121590, 1.386326], [-0.077156, -0.020561, 1.386326], 
    [0.103416, -0.017456, 1.386326], [0.191322, 0.128563, 1.386326], [-0.047127, 0.352692, 1.945877], 
    [0.102089, 0.289902, 1.895096], [-0.175652, 0.279663, 1.958420], [-0.186714, 0.125816, 1.923275], 
    [-0.071968, 0.006996, 1.866913], [0.082161, 0.012680, 1.831768], [0.159645, 0.138580, 1.844311], 
    [0.246071, 0.232452, -1.833168], [-0.078880, 0.374603, -1.833168], [-0.353355, 0.222153, -1.833172], 
    [-0.370674, -0.110092, -1.833168], [-0.117790, -0.371956, -1.833168], [0.214867, -0.366249, -1.833168], 
    [0.376793, -0.097260, -1.833168], [0.436440, 0.416290, -1.958416], [-0.065117, 0.597893, -1.958416], 
    [-0.526573, 0.316757, -1.958416], [-0.600426, -0.215424, -1.958416], [-0.231071, -0.597893, -1.958416], 
    [0.303352, -0.542656, -1.958416], [0.600426, -0.091301, -1.958420], 
];

const TMPL_DIPSTICK_62T_R0_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [1, 3, 2], [1, 4, 3], [4, 5, 3], [5, 6, 3], [5, 7, 6], [7, 8, 6], [8, 2, 6], 
    [8, 9, 2], [9, 0, 2], [2, 10, 11], [2, 12, 10], [2, 3, 12], [3, 13, 12], [3, 14, 13], [3, 6, 14], 
    [6, 15, 14], [6, 16, 15], [6, 2, 16], [2, 11, 16], [11, 17, 18], [11, 10, 17], [10, 19, 17], [10, 12, 19], 
    [12, 20, 19], [12, 13, 20], [13, 21, 20], [13, 14, 21], [14, 22, 21], [14, 15, 22], [15, 23, 22], [15, 16, 23], 
    [16, 18, 23], [16, 11, 18], [1, 0, 24], [24, 25, 1], [4, 1, 25], [25, 26, 4], [5, 4, 26], [26, 27, 5], 
    [7, 5, 27], [27, 28, 7], [8, 7, 28], [28, 29, 8], [9, 8, 29], [29, 30, 9], [0, 9, 30], [30, 24, 0], 
    [31, 32, 25], [25, 24, 31], [32, 33, 26], [26, 25, 32], [33, 34, 27], [27, 26, 33], [34, 35, 28], [28, 27, 34], 
    [35, 36, 29], [29, 28, 35], [36, 37, 30], [30, 29, 36], [37, 31, 24], [24, 30, 37], 
];

const TMPL_DIPSTICK_70T_R0_VERTS: &[[f32; 3]] = &[
    [0.090820, 0.082283, -2.005022], [-0.053101, 0.133430, 1.413431], [0.057739, 0.084938, 1.413427], 
    [-0.039291, 0.139206, -2.005026], [-0.146713, 0.081429, 1.413427], [-0.149200, 0.078163, -2.005022], 
    [-0.152618, -0.031898, 1.413427], [-0.156128, -0.054878, -2.005022], [-0.066360, -0.121223, 1.413431], 
    [-0.054871, -0.159737, -2.005022], [0.047104, -0.119278, 1.413427], [0.078323, -0.157448, -2.005022], 
    [0.102341, -0.027527, 1.413427], [0.143173, -0.049744, -2.005022], [-0.074585, 0.258865, 1.545599], 
    [0.140442, 0.164803, 1.545599], [-0.256210, 0.157990, 1.545599], [-0.267670, -0.061874, 1.545599], 
    [-0.100327, -0.235161, 1.545599], [0.119797, -0.231377, 1.545599], [0.226944, -0.053383, 1.545599], 
    [-0.063721, 0.219841, 2.227705], [0.118179, 0.143303, 2.165800], [-0.220398, 0.130821, 2.242994], 
    [-0.233887, -0.056725, 2.200155], [-0.094009, -0.201569, 2.131445], [0.093887, -0.194641, 2.088606], 
    [0.188324, -0.041161, 2.103895], [0.258362, 0.244072, -2.085184], [-0.082825, 0.393333, -2.085184], 
    [-0.371033, 0.233269, -2.085184], [-0.389206, -0.115593, -2.085188], [-0.123688, -0.390549, -2.085184], 
    [0.225601, -0.384552, -2.085184], [0.395630, -0.102119, -2.085184], [0.458252, 0.437103, -2.242994], 
    [-0.068390, 0.627785, -2.242994], [-0.552902, 0.332596, -2.242994], [-0.630447, -0.226189, -2.242994], 
    [-0.242630, -0.627785, -2.242994], [0.318512, -0.569786, -2.242994], [0.630447, -0.095871, -2.242994], 
];

const TMPL_DIPSTICK_70T_R0_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8], 
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 2, 12], [13, 0, 2], [2, 14, 15], [2, 1, 14], 
    [1, 16, 14], [1, 4, 16], [4, 17, 16], [4, 6, 17], [6, 18, 17], [6, 8, 18], [8, 19, 18], [8, 10, 19], 
    [10, 20, 19], [10, 12, 20], [12, 15, 20], [12, 2, 15], [15, 21, 22], [15, 14, 21], [14, 23, 21], [14, 16, 23], 
    [16, 24, 23], [16, 17, 24], [17, 25, 24], [17, 18, 25], [18, 26, 25], [18, 19, 26], [19, 27, 26], [19, 20, 27], 
    [20, 22, 27], [20, 15, 22], [3, 0, 28], [28, 29, 3], [5, 3, 29], [29, 30, 5], [7, 5, 30], [30, 31, 7], 
    [9, 7, 31], [31, 32, 9], [11, 9, 32], [32, 33, 11], [13, 11, 33], [33, 34, 13], [0, 13, 34], [34, 28, 0], 
    [35, 36, 29], [29, 28, 35], [36, 37, 30], [30, 29, 36], [37, 38, 31], [31, 30, 37], [38, 39, 32], [32, 31, 38], 
    [39, 40, 33], [33, 32, 39], [40, 41, 34], [34, 33, 40], [41, 35, 28], [28, 34, 41], 
];

const TMPL_DIPSTICK_70T_R1_VERTS: &[[f32; 3]] = &[
    [-0.073128, 0.024315, -1.868616], [-0.013695, -0.093163, -1.868616], [0.014244, 0.000328, 1.093866], 
    [0.058495, 0.026985, -1.868616], [0.020226, -0.097557, 1.340250], [-0.051674, 0.039955, 1.315805], 
    [0.056038, 0.040230, 1.296793], [-0.209679, 0.106361, -1.916094], [-0.242760, -0.111717, -1.916094], 
    [-0.107002, -0.252052, -1.916094], [0.095360, -0.208977, -1.916094], [0.211967, -0.014931, -1.916094], 
    [0.154991, 0.183983, -1.916094], [-0.032661, 0.237953, -1.916094], [-0.350746, 0.191124, -2.009562], 
    [-0.379097, -0.139397, -2.009562], [-0.135948, -0.371330, -2.009562], [0.195610, -0.330040, -2.009562], 
    [0.365913, -0.046608, -2.009562], [0.246712, 0.265526, -2.009562], [-0.072227, 0.371330, -2.009562], 
    [0.115990, 0.220268, 1.886030], [0.285011, 0.107338, 1.786882], [0.323357, 0.058678, 1.563501], 
    [-0.129570, 0.330513, 1.560823], [-0.089577, 0.181496, 1.287313], [-0.246880, 0.305504, 1.544420], 
    [-0.015038, 0.241280, 1.382811], [0.182793, 0.017937, 1.288134], [0.185585, 0.121468, 1.389250], 
    [0.379097, -0.060738, 1.541597], [0.320137, 0.001854, 1.867331], [0.081673, 0.161446, 2.009562], 
    [-0.170662, 0.296593, 1.865850], [-0.077904, 0.324928, 1.782873], [-0.162895, -0.016670, 1.345064], 
    [-0.310478, 0.027809, 1.536173], [0.149483, -0.248863, 1.537542], [0.079063, -0.261726, 1.776186], 
    [-0.116432, -0.168694, 1.881903], [-0.289787, -0.039848, 1.775087], [-0.105110, -0.178535, 1.592607], 
];

const TMPL_DIPSTICK_70T_R1_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [1, 3, 2], [3, 0, 2], [2, 4, 5], [2, 6, 4], [2, 5, 6], [7, 8, 0], [1, 0, 8], 
    [8, 9, 1], [9, 10, 1], [3, 1, 10], [10, 11, 3], [11, 12, 3], [0, 3, 12], [12, 13, 0], [13, 7, 0], 
    [14, 15, 8], [8, 7, 14], [15, 16, 9], [9, 8, 15], [16, 17, 10], [10, 9, 16], [17, 18, 11], [11, 10, 17], 
    [18, 19, 12], [12, 11, 18], [19, 20, 13], [13, 12, 19], [20, 14, 7], [7, 13, 20], [21, 22, 23], [24, 25, 26], 
    [24, 27, 25], [27, 28, 25], [27, 29, 28], [29, 30, 28], [29, 23, 30], [23, 31, 30], [23, 22, 31], [22, 32, 31], 
    [22, 21, 32], [21, 33, 32], [21, 34, 33], [34, 26, 33], [34, 24, 26], [26, 35, 36], [26, 25, 35], [25, 4, 35], 
    [25, 28, 4], [28, 37, 4], [28, 30, 37], [30, 38, 37], [30, 31, 38], [31, 39, 38], [31, 32, 39], [32, 40, 39], 
    [32, 33, 40], [33, 36, 40], [33, 26, 36], [41, 40, 36], [39, 40, 41], [38, 41, 37], [39, 41, 38], [35, 41, 36], 
    [21, 23, 29], [24, 21, 27], [21, 29, 27], [34, 21, 24], [41, 35, 4], [37, 41, 4], 
];

const TMPL_CONTROLBOARD_VERTS: &[[f32; 3]] = &[
    [-2.981146, 2.039722, 1.219864], [-2.952963, -0.465961, 0.210873], [-2.835318, 2.288227, 0.757881], 
    [-2.841398, -0.411411, -0.209366], [-5.140562, 2.132175, 1.284756], [-5.241613, 2.381649, 0.825161], 
    [-5.112368, -0.373486, 0.275776], [-5.247698, -0.317959, -0.142078], [-3.243219, 1.576443, 0.518436], 
    [-3.243219, 0.010029, -0.007744], [-3.243219, 1.529934, -0.906590], [-3.243219, 0.065708, -0.906590], 
    [-4.828032, 1.724155, 0.558018], [-4.828032, 1.680775, -0.906590], [-4.828032, 0.157780, 0.031845], 
    [-4.828032, 0.216579, -0.906590], [-2.943544, 2.078152, -0.899284], [-2.919619, -0.414005, -0.899284], 
    [-2.802759, 2.050289, -1.284752], [-2.813505, -0.488895, -1.284756], [-5.102705, 2.177387, -0.899284], 
    [-5.208818, 2.150723, -1.284752], [-5.078779, -0.314732, -0.899284], [-5.219557, -0.388432, -1.284756], 
    [1.609148, 1.516117, 0.984951], [1.637335, -0.465969, 0.210876], [1.754976, 1.764622, 0.522968], 
    [1.748899, -0.411419, -0.209366], [-2.444040, 1.608562, 1.049843], [-0.487989, 1.563953, 1.018528], 
    [-2.545088, 1.858044, 0.590248], [-2.415846, -0.373486, 0.275776], [-2.551172, -0.317959, -0.142075], 
    [-0.300867, -0.421741, 0.241909], [1.347078, 1.052830, 0.283527], [1.347078, 0.010029, -0.007744], 
    [1.347078, 1.529934, -0.906590], [1.347078, 0.065708, -0.906590], [-2.131506, 1.200550, 0.323105], 
    [-2.131506, 1.680775, -0.906590], [-2.131506, 0.157780, 0.031845], [-2.131506, 0.216572, -0.906590], 
    [1.646753, 2.078152, -0.899281], [1.670679, -0.414013, -0.899281], [1.787535, 2.050289, -1.284752], 
    [1.776789, -0.488903, -1.284752], [-2.406179, 2.177387, -0.899281], [-2.512293, 2.150723, -1.284752], 
    [-2.382257, -0.314732, -0.899284], [-2.523031, -0.388432, -1.284752], [4.767687, -0.533443, 0.984951], 
    [3.515215, -2.069927, 0.210876], [5.039133, -0.436817, 0.522968], [3.635744, -2.099850, -0.209366], 
    [3.172903, 0.925419, 1.049843], [3.255854, 1.181484, 0.590248], [1.920462, -0.611042, 0.275776], 
    [1.852484, -0.481525, -0.142075], [4.269133, -0.719883, 0.283527], [3.598833, -1.518719, -0.007744], 
    [4.575808, -0.354404, -0.906590], [3.634623, -1.476070, -0.906590], [3.150045, 0.411968, 0.323105], 
    [3.458731, 0.779842, -0.906590], [2.479769, -0.386837, 0.031845], [2.517561, -0.341801, -0.906590], 
    [5.157763, -0.127079, -0.899281], [3.574160, -2.051556, -0.899281], [5.247698, -0.238911, -1.284752], 
    [3.607306, -2.177135, -1.284752], [3.567533, 1.336826, -0.899281], [3.469103, 1.384609, -1.284752], 
    [1.983957, -0.587627, -0.899284], [1.828745, -0.553593, -1.284752], [-0.130552, -0.613735, -1.227123], 
    [-0.113214, -2.306759, -1.227123], [-0.028536, -0.641598, -1.284752], [-0.036322, -2.381649, -1.284752], 
    [-3.067461, -0.514492, -1.227123], [-3.144354, -0.541157, -1.284752], [-3.050123, -2.207485, -1.227123], 
    [-3.152136, -2.281178, -1.284752], 
];

const TMPL_CONTROLBOARD_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 2, 1], [4, 0, 5], [2, 5, 0], [6, 4, 7], [5, 7, 4], [7, 3, 1], [4, 6, 0], 
    [8, 9, 10], [11, 10, 9], [12, 8, 13], [10, 13, 8], [14, 12, 15], [13, 15, 12], [9, 14, 11], [15, 11, 14], 
    [16, 17, 18], [19, 18, 17], [20, 16, 21], [18, 21, 16], [22, 20, 23], [21, 23, 20], [17, 22, 19], [23, 19, 22], 
    [20, 22, 16], [17, 16, 22], [0, 6, 1], [1, 6, 7], [7, 5, 3], [2, 3, 5], [24, 25, 26], [27, 26, 25], 
    [28, 29, 30], [26, 30, 29], [31, 28, 32], [30, 32, 28], [33, 27, 25], [28, 31, 29], [34, 35, 36], [37, 36, 35], 
    [38, 34, 39], [36, 39, 34], [40, 38, 41], [39, 41, 38], [35, 40, 37], [41, 37, 40], [42, 43, 44], [45, 44, 43], 
    [46, 42, 47], [44, 47, 42], [48, 46, 49], [47, 49, 46], [43, 48, 45], [49, 45, 48], [46, 48, 42], [43, 42, 48], 
    [24, 29, 33], [33, 31, 32], [32, 30, 27], [26, 27, 30], [50, 51, 52], [53, 52, 51], [54, 50, 55], [52, 55, 50], 
    [56, 54, 57], [55, 57, 54], [57, 53, 51], [54, 56, 50], [58, 59, 60], [61, 60, 59], [62, 58, 63], [60, 63, 58], 
    [64, 62, 65], [63, 65, 62], [59, 64, 61], [65, 61, 64], [66, 67, 68], [69, 68, 67], [70, 66, 71], [68, 71, 66], 
    [72, 70, 73], [71, 73, 70], [67, 72, 69], [73, 69, 72], [70, 72, 66], [67, 66, 72], [50, 56, 51], [51, 56, 57], 
    [57, 55, 53], [52, 53, 55], [27, 33, 32], [24, 33, 25], [29, 31, 33], [29, 24, 26], [74, 75, 76], [77, 76, 75], 
    [78, 74, 79], [76, 79, 74], [80, 78, 81], [79, 81, 78], [75, 80, 77], [81, 77, 80], [78, 80, 74], [75, 74, 80], 
];

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_vert(pos: Vec3, uv: [f32; 2]) -> Vertex {
        Vertex {
            position: pos.into(),
            color: [1.0; 4],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }
    }

    fn audit_baked_obj(name: &str, m: &ParsedBakedObj, tri_lo: usize, tri_hi: usize) {
        let nt = m.tris.len();
        assert!(
            (tri_lo..=tri_hi).contains(&nt),
            "{name}: tri count {nt} outside [{tri_lo}..={tri_hi}]"
        );
        for &p in &m.positions {
            assert!(p.is_finite(), "{name}: non-finite position");
        }
        for &n in &m.normals {
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{name}: non-unit normal");
        }
        for &uv in &m.uvs {
            assert!(
                uv[0].is_finite()
                    && uv[1].is_finite()
                    && uv[0] >= -1e-3
                    && uv[0] <= 1.001
                    && uv[1] >= -1e-3
                    && uv[1] <= 1.001,
                "{name}: UV {uv:?} out of [0,1]"
            );
        }
        let mut pmap: HashMap<[i64; 3], usize> = HashMap::new();
        let mut canon: Vec<usize> = Vec::with_capacity(m.positions.len());
        let mut sum = Vec3::ZERO;
        for &p in &m.positions {
            sum += p;
            let k = [
                (p.x * 10000.0).round() as i64,
                (p.y * 10000.0).round() as i64,
                (p.z * 10000.0).round() as i64,
            ];
            let next_id = pmap.len();
            let id = *pmap.entry(k).or_insert(next_id);
            canon.push(id);
        }
        let ctr = sum / m.positions.len().max(1) as f32;
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        let mut vol6 = 0.0f64;
        let mut flipped = 0usize;
        for &tri in &m.tris {
            let p0 = m.positions[tri[0].0] - ctr;
            let p1 = m.positions[tri[1].0] - ctr;
            let p2 = m.positions[tri[2].0] - ctr;
            vol6 += (p0.x as f64) * ((p1.y as f64) * (p2.z as f64) - (p1.z as f64) * (p2.y as f64))
                + (p0.y as f64) * ((p1.z as f64) * (p2.x as f64) - (p1.x as f64) * (p2.z as f64))
                + (p0.z as f64) * ((p1.x as f64) * (p2.y as f64) - (p1.y as f64) * (p2.x as f64));
            let gn = (p1 - p0).cross(p2 - p0);
            let an = m.normals[tri[0].2] + m.normals[tri[1].2] + m.normals[tri[2].2];
            if gn.dot(an) <= 0.0 {
                flipped += 1;
            }
            let q = [canon[tri[0].0], canon[tri[1].0], canon[tri[2].0]];
            for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
                let ek = if a < b { (a, b) } else { (b, a) };
                *edges.entry(ek).or_insert(0) += 1;
            }
        }
        let open_e = edges.values().filter(|&&c| c == 1).count();
        let nm_e = edges.values().filter(|&&c| c > 2).count();
        assert!(vol6 > 0.0, "{name}: vol6={vol6} <= 0");
        assert_eq!(flipped, 0, "{name}: flipped={flipped}");
        assert_eq!(open_e, 0, "{name}: open_edges={open_e}");
        assert_eq!(nm_e, 0, "{name}: non_manifold_edges={nm_e}");
    }

    #[test]
    fn all_w5a_meshes_are_watertight_manifold_and_within_budget() {
        prewarm();
        let m = parsed_meshes();
        audit_baked_obj("w5a_fac_lantern1", &m.lantern, 400, 1800);
        audit_baked_obj("w5a_fac_truck_cart", &m.truck_cart, 800, 2600);
        audit_baked_obj("w5a_fac_truck_yoke", &m.truck_yoke, 160, 900);
        audit_baked_obj("w5a_fac_brasero", &m.brasero, 400, 1800);
        audit_baked_obj("w5a_fac_steemwall", &m.steemwall, 100, 900);
        audit_baked_obj("w5a_fac_dipstick_head", &m.dipstick_head, 120, 750);
        audit_baked_obj("w5a_fac_dipstick_stem", &m.dipstick_stem, 120, 650);
        audit_baked_obj("w5a_fac_controlboard", &m.controlboard, 600, 2400);
        audit_baked_obj("w5a_fac_target", &m.target, 150, 900);
        audit_baked_obj("w5a_boxguns_crate", &m.boxguns_crate, 700, 2400);
        assert!(m.bouclius_shield.tris.len() >= 1000);
        assert!(m.hoodlum_blunderbuss.tris.len() >= 1800);
        assert!(m.slapdash_paddle.tris.len() >= 1100);
    }

    #[test]
    fn all_w5a_pbr_atlases_have_valid_channels_and_exact_emissive_masks() {
        prewarm();
        let atlases = baked_atlases();
        let specs = [
            ("w5a_lantern_truck", &atlases.lantern_truck, true),
            ("w5a_hardware_kit", &atlases.hardware_kit, true),
            ("w5a_target", &atlases.target, false),
            ("w5a_boxguns", &atlases.boxguns, false),
        ];
        for (label, atlas, expects_emissive) in specs {
            let alb = &atlas.albedo[0];
            let pbr = &atlas.pbr[0];
            assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            let nz_emissive = alb.chunks_exact(4).filter(|px| px[3] > 0).count();
            if expects_emissive {
                assert!(
                    nz_emissive > 500 && nz_emissive < (ATLAS_SIZE * ATLAS_SIZE / 4) as usize,
                    "{label}: unexpected emissive pixel count {nz_emissive}"
                );
            } else {
                assert_eq!(nz_emissive, 0, "{label}: non-emissive atlas must have albedo.a == 0");
            }
            let (mut nx_lo, mut nx_hi) = (255u8, 0u8);
            let (mut ny_lo, mut ny_hi) = (255u8, 0u8);
            let (mut m_lo, mut m_hi) = (255u8, 0u8);
            let (mut r_lo, mut r_hi) = (255u8, 0u8);
            for px in pbr.chunks_exact(4) {
                nx_lo = nx_lo.min(px[0]);
                nx_hi = nx_hi.max(px[0]);
                ny_lo = ny_lo.min(px[1]);
                ny_hi = ny_hi.max(px[1]);
                m_lo = m_lo.min(px[2]);
                m_hi = m_hi.max(px[2]);
                r_lo = r_lo.min(px[3]);
                r_hi = r_hi.max(px[3]);
            }
            assert!(nx_hi - nx_lo >= 70, "{label}: flat normal X {nx_lo}..{nx_hi}");
            assert!(ny_hi - ny_lo >= 70, "{label}: flat normal Y {ny_lo}..{ny_hi}");
            assert!(m_lo <= 20 && m_hi >= 200, "{label}: flat metallic {m_lo}..{m_hi}");
            assert!(r_lo <= 95 && r_hi >= 165, "{label}: flat roughness {r_lo}..{r_hi}");
        }
    }

    #[test]
    fn target_quadrant_detector_maps_all_4_authentic_hoodlum_targets() {
        let q0 = [mk_vert(Vec3::ZERO, [0.02, 0.02]), mk_vert(Vec3::X, [0.48, 0.48])];
        let q1 = [mk_vert(Vec3::ZERO, [0.52, 0.02]), mk_vert(Vec3::X, [0.98, 0.48])];
        let q2 = [mk_vert(Vec3::ZERO, [0.02, 0.52]), mk_vert(Vec3::X, [0.48, 0.98])];
        let q3 = [mk_vert(Vec3::ZERO, [0.52, 0.52]), mk_vert(Vec3::X, [0.98, 0.98])];
        assert_eq!(detect_target_quadrant_shift(&q0), [0.0, 0.0]);
        assert_eq!(detect_target_quadrant_shift(&q1), [0.38, 0.0]);
        assert_eq!(detect_target_quadrant_shift(&q2), [0.0, 0.38]);
        assert_eq!(detect_target_quadrant_shift(&q3), [0.38, 0.38]);
    }

    #[test]
    fn live_campaign_levels_fact22_fact40_fact50_and_fact55_upgrade_cleanly() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };

        let is_w5a_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| ALL_W5A_ALBEDO_PATHS.contains(&t.path.as_str()))
            })
        };
        let reset_w5a = |scene: &mut LevelSceneData| {
            let mut keep = Vec::with_capacity(scene.draws.len());
            for mut d in std::mem::take(&mut scene.draws) {
                if (d.vertices.is_empty() || d.modern_only) && is_w5a_mat(scene, d.material) {
                    continue;
                }
                if d.modern_material.is_some_and(|mi| is_w5a_mat(scene, mi)) {
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
                let orig_is_w5a = scene.materials.get(d.material).is_some_and(|m| {
                    m.layers
                        .first()
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| PropFamily::from_tex_path(&t.path).is_some())
                });
                if orig_is_w5a && d.modern_vertices.is_some() {
                    d.modern_vertices = None;
                }
                keep.push(d);
            }
            scene.draws = keep;
        };

        // 1. Fact_22: 4 pierced cast-iron fire braziers
        {
            let lvl = r3_data::level::Level::load(&dir, "Fact_22").expect("Fact_22");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            reset_w5a(&mut scene);
            let st = upgrade_factory_props_wave5_with_stats(&mut scene);
            assert_eq!(st.braseros, 4, "Fact_22 must upgrade all 4 braziers");
            assert_eq!(upgrade_factory_props_wave5_with_stats(&mut scene).draws_upgraded, 0, "Fact_22 idempotency");
        }

        // 2. Fact_40: 6 lanterns upgraded, while flat glow strips (nodes 290 & 291) remain 100% untouched!
        {
            let lvl = r3_data::level::Level::load(&dir, "Fact_40").expect("Fact_40");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            reset_w5a(&mut scene);
            let st = upgrade_factory_props_wave5_with_stats(&mut scene);
            assert_eq!(st.lanterns, 6, "Fact_40 must upgrade all 6 lanterns");
            // Verify nodes 290 & 291 flat red warning strips were NOT replaced by W5-A lantern material!
            for d in &scene.draws {
                if d.node == 290 || d.node == 291 {
                    assert!(
                        !d.modern_material.is_some_and(|mi| is_w5a_mat(&scene, mi)),
                        "Fact_40 flat red glow strip node={} must remain untouched!",
                        d.node
                    );
                }
            }
            assert_eq!(upgrade_factory_props_wave5_with_stats(&mut scene).draws_upgraded, 0, "Fact_40 idempotency");
        }

        // 3. Fact_50: 3 lanterns, 14 shields, 29 gun clusters, 12 paddles, 7 targets, 49 slatted crates, 9 gauges!
        {
            let lvl = r3_data::level::Level::load(&dir, "Fact_50").expect("Fact_50");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            reset_w5a(&mut scene);
            let st = upgrade_factory_props_wave5_with_stats(&mut scene);
            assert_eq!(st.lanterns, 3, "Fact_50 lanterns");
            assert_eq!(st.armory_shields, 14, "Fact_50 armory shields");
            assert_eq!(st.armory_gun_clusters, 29, "Fact_50 armory gun clusters");
            assert!(st.armory_rifles_placed >= 55, "Fact_50 individual rifles placed={}", st.armory_rifles_placed);
            assert_eq!(st.armory_paddles, 12, "Fact_50 armory paddles");
            assert_eq!(st.targets, 7, "Fact_50 shooting-range targets");
            assert_eq!(st.boxguns_obb, 49, "Fact_50 slatted rifle crates");
            assert_eq!(st.dipstick_heads, 9, "Fact_50 dipstick gauge heads");
            assert_eq!(st.dipstick_stems, 9, "Fact_50 dipstick standpipe stems");
            let draws_before = scene.draws.len();
            assert_eq!(upgrade_factory_props_wave5_with_stats(&mut scene).draws_upgraded, 0, "Fact_50 idempotency");
            assert_eq!(scene.draws.len(), draws_before);
        }

        // 4. Fact_55: 16 hanging bomb-bottle carts + 16 yokes, 20 tapered rifle crates, 12 copper vents, 1 control console!
        {
            let lvl = r3_data::level::Level::load(&dir, "Fact_55").expect("Fact_55");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            reset_w5a(&mut scene);
            let st = upgrade_factory_props_wave5_with_stats(&mut scene);
            assert_eq!(st.truck_carts, 16, "Fact_55 bomb-bottle carts");
            assert_eq!(st.truck_yokes, 16, "Fact_55 crane hanger yokes");
            assert_eq!(st.boxguns_hex, 20, "Fact_55 tapered rifle crates");
            assert_eq!(st.steemwalls, 12, "Fact_55 copper louvered vents");
            assert_eq!(st.controlboards, 1, "Fact_55 hero control console");
            assert_eq!(upgrade_factory_props_wave5_with_stats(&mut scene).draws_upgraded, 0, "Fact_55 idempotency");
        }
    }
}
