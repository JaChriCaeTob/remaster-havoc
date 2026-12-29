//! High-fidelity Hoodlum Weapons Pack — TWO iconic rigid (`0`-bone) recurring weapons
//! carried by 170+ Hoodlums across 25+ Rayman 3 levels, sharing ONE 1024×1024
//! MaterialCraft-authored PBR + OpenGL tangent-space normal atlas
//! (`assets/hoodlum_weapons_{albedo,pbr}.png`) for **1 single opaque draw call per weapon**:
//!
//! 1. **Hoodmonger Blunderbuss** (`charact/cagsniper_gun.gf`, `68` verts / `122` tris ->
//!    `assets/hoodlum_blunderbuss.sculta` / `hoodlum_blunderbuss.obj`, `2,022` tris,
//!    10 watertight parts, 1 draw call):
//!    - Exact 1:1 bounds (`[-0.310, -0.417, -1.553]..[+0.301, +0.402, +3.119]`) and grip/muzzle
//!      axes matching `orig_obj22.obj` so Hoodmongers hold it cleanly in-hand.
//!    - Wonky hand-cobbled Hoodlum patchwork rifle: flared dented bronze-iron blunderbuss
//!      funnel bell with deep hollow bore & crooked riveted copper muzzle collar, rough split
//!      walnut-oak stock wrapped in stitched olive/khaki burlap patches (including the ochre
//!      Hoodlum swirl & chunky whip-stitches), coiled steel recoil spring + 3 aged bone-ivory
//!      spacer collars, outboard `-X` tarnished brass pressure cylinder + crooked cocking lever,
//!      vintage red/amber/green/ivory **pressure-dial gauge**, forged-iron trigger guard & curved
//!      trigger, and `+X` riveted bronze-iron inspection plate.
//!
//! 2. **Plum-Juice Grenade Flask** (`charact/cagbomb_bottle.gf`, `23` verts / `42` tris ->
//!    `assets/hoodlum_bomb_flask.sculta` / `hoodlum_bomb_flask.obj`, `1,080` tris,
//!    4 watertight parts, 1 draw call):
//!    - Exact 1:1 bounds (`[-0.308, -0.271, -0.416]..[+0.308, +0.282, +0.730]`) matching
//!      `orig_obj12.obj` (guarded on `vertices.len() >= 18` so 9-vert/7-vert shatter shards
//!      remain shards!).
//!    - Plump hand-blown moody dark-plum glass round flask with glossy specular ripples,
//!      shimmering violet liquid meniscus & subtle internal plum-juice glow, rolled flared
//!      bottle mouth lip, crooked rough porous natural cork stopper (`crate_cork`) with
//!      plum-juice wine stain, braided 2-turn twisted hemp neck cord + side knot & tail,
//!      and crossed golden-tan saddle-leather X-harness straps with inset linen saddle-stitching.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const BLUNDERBUSS_OBJ: &str = include_str!("../../assets/hoodlum_blunderbuss.obj");
const BOMB_FLASK_OBJ: &str = include_str!("../../assets/hoodlum_bomb_flask.obj");
const WEAPONS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodlum_weapons_albedo.png");
const WEAPONS_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodlum_weapons_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const WEAPONS_ALBEDO_TEX_PATH: &str = "procedural/hoodlum_weapons_albedo.gf";
const WEAPONS_PBR_TEX_PATH: &str = "procedural/hoodlum_weapons_pbr.gf";

// =============================================================================
// Generic Lean OBJ Parser with Crease-Aware Smooth Normals
// =============================================================================

struct ParsedPart<K> {
    kind: K,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedObj<K> {
    positions: Vec<Vec3>,
    parts: Vec<ParsedPart<K>>,
}

fn parse_sculta_obj<K: Copy>(
    obj_src: &str,
    from_name: fn(&str) -> Option<K>,
    crease_cos_for: fn(K) -> f32,
) -> ParsedObj<K> {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(K, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in obj_src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = from_name(rest.trim()) {
                raw_parts.push((kind, Vec::new()));
                current = Some(raw_parts.len() - 1);
            } else {
                current = None;
            }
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
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = current else { continue };
            let mut face_verts = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    face_verts.push((vi - 1, ni - 1));
                }
            }
            for k in 1..face_verts.len().saturating_sub(1) {
                raw_parts[pi].1.push([face_verts[0], face_verts[k], face_verts[k + 1]]);
            }
        }
    }

    let pos_key = |p: Vec3| -> (i32, i32, i32) {
        (
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        )
    };

    let mut parts = Vec::with_capacity(raw_parts.len());
    for (kind, raw_tris) in raw_parts {
        let mut smooth_acc: HashMap<(i32, i32, i32), Vec3> = HashMap::new();
        for tri in &raw_tris {
            let p0 = positions[tri[0].0];
            let p1 = positions[tri[1].0];
            let p2 = positions[tri[2].0];
            let area_n = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *smooth_acc.entry(pos_key(positions[vi])).or_insert(Vec3::ZERO) += area_n;
            }
        }
        let crease_cos = crease_cos_for(kind);
        let tris = raw_tris
            .into_iter()
            .map(|tri| {
                let mut out = [(0usize, Vec3::Z); 3];
                for k in 0..3 {
                    let (vi, ni) = tri[k];
                    let raw_n = normals[ni];
                    let sm_n = smooth_acc
                        .get(&pos_key(positions[vi]))
                        .copied()
                        .unwrap_or(raw_n)
                        .normalize_or(raw_n);
                    out[k] = (vi, if raw_n.dot(sm_n) > crease_cos { sm_n } else { raw_n });
                }
                out
            })
            .collect();
        parts.push(ParsedPart { kind, tris });
    }

    ParsedObj { positions, parts }
}

// =============================================================================
// Part Definitions & Cached Parsed Meshes
// =============================================================================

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
    fn from_obj_name(name: &str) -> Option<Self> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlaskPartKind {
    Glass,
    Cork,
    Cord,
    Straps,
}

impl FlaskPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "flask_glass" => Some(Self::Glass),
            "flask_cork" => Some(Self::Cork),
            "flask_cord" => Some(Self::Cord),
            "flask_straps" => Some(Self::Straps),
            _ => None,
        }
    }

    fn crease_cos(self) -> f32 {
        match self {
            Self::Glass => 0.42,
            Self::Straps => 0.65,
            _ => 0.52,
        }
    }
}

fn parsed_blunderbuss_obj() -> &'static ParsedObj<GunPartKind> {
    static CACHE: OnceLock<ParsedObj<GunPartKind>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_sculta_obj(BLUNDERBUSS_OBJ, GunPartKind::from_obj_name, GunPartKind::crease_cos)
    })
}

fn parsed_bomb_flask_obj() -> &'static ParsedObj<FlaskPartKind> {
    static CACHE: OnceLock<ParsedObj<FlaskPartKind>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_sculta_obj(BOMB_FLASK_OBJ, FlaskPartKind::from_obj_name, FlaskPartKind::crease_cos)
    })
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Hoodlum Weapons Atlas
//   Strip A  (y=  0.. 256, periodic X): Bore (0.004..0.060), Copper Collar (0.068..0.141),
//                                       Bronze-Iron Funnel & Barrel (0.148..0.247)
//   Strip B1 (y=268.. 388, periodic X): Split Walnut-Oak Rifle Stock (v=0.265..0.376)
//   Strip B2 (y=400.. 520, periodic X): Stitched Olive/Khaki Burlap Patches (v=0.394..0.505)
//   Tile  C1 (y=532.. 776, x=  0..244): Vintage Brass Pressure-Dial Gauge Face
//   Tile  C2 (y=532.. 776, x=256..512): Tarnished Brass Pressure Cylinder + Iron Bands
//   Tile  C3 (y=532.. 776, x=524..768): Top = Coiled Steel Spring | Bot = Aged Ivory Collars
//   Tile  C4 (y=532.. 776, x=780..1024): Dark Forged Wrought Iron Guard, Side Plate & Buttplate
//   Tile  D1 (y=788..1024, x=  0..384): Hand-Blown Moody Dark-Plum Glass (`crate_glass`)
//   Tile  D2 (y=788..1024, x=396..600): Rough Porous Natural Cork (`crate_cork`) + Plum Stain
//   Tile  D3 (y=788..1024, x=612..816): Worn Golden-Tan Saddle Leather X-Straps + Stitches
//   Tile  D4 (y=788..1024, x=828..1024): Twisted 3-Ply Braided Hemp Neck Cord
// =============================================================================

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

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with an even number of `half_periods`
/// around `[0..1]`, giving 100% seam-free periodic wrapping inside sub-atlas tiles!
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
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
                    // Focus full bronze-iron plate band across exposed funnel bell (`z=1.80..3.11`)
                    // while hidden shaft under spring/receiver clamps cleanly onto dark gunmetal!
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
            // Forged-iron buttplate heel at rear tip (`z < -1.495` or rear end cap) -> Tile C4
            if c.z < -1.495 || (c.z < -1.44 && navg.z < -0.70) {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let tu = ((p[i].x + 0.17) / 0.34).clamp(0.05, 0.95);
                    let tv = ((p[i].y + 0.43) / 0.40).clamp(0.05, 0.95);
                    out[i] = [0.766 + tu * 0.230, 0.523 + tv * 0.231];
                }
                return out;
            }
            // Rough split walnut-oak timber along length (`Strip B1`, periodic X!)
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
            // Centered at `(-0.180, 0.105, -0.175)` facing `-X`:
            // looking at `-X`, muzzle `+Z` is RIGHT (`+u`), up `+Y` is UP (`-v`).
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
            // 3 chunky ivory spacer rings (`C3-bot`) framing 2 coiled steel spring bays (`C3-top`)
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

fn compute_bomb_flask_tri_uvs(kind: FlaskPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        FlaskPartKind::Glass => {
            // Tile D1 (`u 0.005..0.370, v 0.773..0.996`): seam-free 2-period ping-pong wrap!
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let vt = ((0.610 - p[i].z) / 1.026).clamp(0.01, 0.99);
                out[i][1] = 0.773 + vt * 0.223;
                if p[i].x.hypot(p[i].y) < 1e-4 {
                    pole[i] = true;
                } else {
                    let u_ang = (p[i].x.atan2(-p[i].y) / TAU).rem_euclid(1.0);
                    let ut = ping_pong_u(u_ang, 2.0);
                    out[i][0] = 0.005 + ut * 0.365;
                    if !has_ref {
                        ref_u = out[i][0];
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            out
        }
        FlaskPartKind::Cork => {
            // Tile D2 (`u 0.391..0.582, v 0.773..0.996`): dry cork crown + plum-stained bottom rim
            let on_top = navg.z > 0.72 && c.z > 0.66;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                if on_top {
                    let tu = ((p[i].x - 0.014) / 0.20 + 0.5).clamp(0.08, 0.92);
                    let tv = ((p[i].y - 0.034) / 0.20 + 0.32).clamp(0.06, 0.56);
                    out[i] = [0.391 + tu * 0.191, 0.773 + tv * 0.223];
                } else {
                    let u_ang = ((p[i].x - 0.014).atan2(-(p[i].y - 0.034)) / TAU).rem_euclid(1.0);
                    let ut = ping_pong_u(u_ang, 2.0);
                    let vt = ((0.730 - p[i].z) / 0.215).clamp(0.02, 0.98);
                    out[i] = [0.391 + ut * 0.191, 0.773 + vt * 0.223];
                }
            }
            out
        }
        FlaskPartKind::Cord => {
            // Tile D4 (`u 0.813..0.996, v 0.773..0.996`): 3-ply twisted braided hemp neck cord
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (ut, vt) = if c.z < 0.448 {
                    (
                        ((p[i].x - 0.08) / 0.11).clamp(0.05, 0.95),
                        ((0.495 - p[i].z) / 0.130).clamp(0.04, 0.96),
                    )
                } else {
                    let u_ang = (p[i].x.atan2(-p[i].y) / TAU).rem_euclid(1.0);
                    (
                        ping_pong_u(u_ang, 4.0),
                        ((0.550 - p[i].z) / 0.102).clamp(0.02, 0.98),
                    )
                };
                out[i] = [0.813 + ut * 0.183, 0.773 + vt * 0.223];
            }
            out
        }
        FlaskPartKind::Straps => {
            // Tile D3 (`u 0.602..0.793, v 0.773..0.996`): crossed ±36° saddle-stitched leather belts!
            let ang = 36.0_f32.to_radians();
            let (sa, ca) = ang.sin_cos();
            let ax_a = Vec3::new(sa, 0.0, ca);
            let ax_b = Vec3::new(-sa, 0.0, ca);
            let tx_a = Vec3::new(ca, 0.0, -sa);
            let tx_b = Vec3::new(ca, 0.0, sa);
            let center = Vec3::new(0.0, 0.005, 0.006);

            let c_rel = c - center;
            let da = c_rel.dot(ax_a).abs();
            let db = c_rel.dot(ax_b).abs();
            // Right at front/back X-crossing (`|da - db| < 0.016`), Strap B passes proudly over A!
            let use_b = (da - db).abs() < 0.016 || db < da;
            let (axis, tx) = if use_b { (ax_b, tx_b) } else { (ax_a, tx_a) };

            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let pr = p[i] - center;
                let vt = ((pr.dot(axis) / 0.039) * 0.5 + 0.5).clamp(0.02, 0.98);
                let theta = (pr.dot(tx).atan2(-pr.y) / TAU).rem_euclid(1.0);
                let ut = ping_pong_u(theta, 6.0);
                out[i] = [0.602 + ut * 0.191, 0.773 + vt * 0.223];
            }
            out
        }
    }
}

// =============================================================================
// Shared MaterialCraft 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedWeaponsTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodlum weapons PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodlum weapons png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodlum weapons png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodlum weapons PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_blunderbuss_obj();
    let _ = parsed_bomb_flask_obj();
    let _ = baked_weapons_textures();
}

fn baked_weapons_textures() -> &'static BakedWeaponsTextures {
    static CACHE: OnceLock<BakedWeaponsTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(WEAPONS_ALBEDO_PNG)])
            .expect("hoodlum weapons MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(WEAPONS_PBR_PNG)])
            .expect("hoodlum weapons MaterialCraft pbr atlas");
        BakedWeaponsTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the ONE shared 1024×1024 MaterialCraft PBR material slot
/// used by BOTH the Hoodmonger Blunderbuss and the Plum-Juice Grenade Flask in a scene.
fn get_or_register_weapons_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == WEAPONS_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_weapons_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: WEAPONS_ALBEDO_TEX_PATH.into(),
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
        path: WEAPONS_PBR_TEX_PATH.into(),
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

    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };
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
            emissive_boost: 1.6,
            normal_strength: 1.15,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn build_single_draw_geometry<K: Copy>(
    parsed: &ParsedObj<K>,
    material: usize,
    part_tag: fn(K) -> u8,
    uv_fn: fn(K, [Vec3; 3], [Vec3; 3]) -> [[f32; 2]; 3],
) -> ReworkedCharacterMesh {
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris * 2);
    let mut normals = Vec::with_capacity(total_tris * 2);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris * 2);

    for part in &parsed.parts {
        let tag = part_tag(part.kind);
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = uv_fn(part.kind, p_local, n_local);
            for k in 0..3 {
                let (vi, n_vec) = tri[k];
                let key = (
                    tag,
                    vi,
                    (n_vec.x * 1000.0).round() as i32,
                    (n_vec.y * 1000.0).round() as i32,
                    (n_vec.z * 1000.0).round() as i32,
                );
                let out_idx = *vert_map.entry(key).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(n_vec);
                    idx
                });
                corners.push((out_idx, uvs[k]));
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

fn build_blunderbuss_geometry(material: usize) -> ReworkedCharacterMesh {
    build_single_draw_geometry(
        parsed_blunderbuss_obj(),
        material,
        |k| k as u8,
        compute_blunderbuss_tri_uvs,
    )
}

fn build_bomb_flask_geometry(material: usize) -> ReworkedCharacterMesh {
    build_single_draw_geometry(
        parsed_bomb_flask_obj(),
        material,
        |k| k as u8,
        compute_bomb_flask_tri_uvs,
    )
}

// =============================================================================
// Public Character Pipeline Entry Points
// =============================================================================

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the rigid Hoodmonger Blunderbuss (`charact/cagsniper_gun.gf`, `68` verts / `122` tris,
/// `0` bones). Skips rigged meshes or tiny stub meshes (`vertices.len() < 40`).
pub(super) fn try_build_hoodlum_blunderbuss_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 40 {
        return None;
    }
    let material = get_or_register_weapons_material(scene);
    Some(build_blunderbuss_geometry(material))
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the rigid Plum-Juice Grenade Flask (`charact/cagbomb_bottle.gf`, `23` verts / `42` tris,
/// `0` bones). Guarded on `vertices.len() >= 18` so flying glass shatter shards (`9` & `7` verts)
/// remain intact shards and ONLY the whole grenade flask is upgraded!
pub(super) fn try_build_hoodlum_bomb_flask_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 18 {
        return None;
    }
    let material = get_or_register_weapons_material(scene);
    Some(build_bomb_flask_geometry(material))
}

// =============================================================================
// Unit & GPU Visual Verification Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_hoodlum_weapons_parse_lean_and_fit_original_bounds() {
        // 1. Hoodmonger Blunderbuss (`orig_obj22`: [-0.308,-0.424,-1.555]..[+0.307,+0.397,+3.114])
        let gun_parsed = parsed_blunderbuss_obj();
        assert_eq!(gun_parsed.parts.len(), 10, "expected all 10 Blunderbuss parts");
        let gun = build_blunderbuss_geometry(0);
        assert_eq!(gun.parts.len(), 1, "Blunderbuss must render in ONE single opaque draw call");
        let gun_tris = gun.parts[0].corners.len() / 3;
        assert!(
            (1_500..=2_100).contains(&gun_tris),
            "expected lean 1,500..2,100-tri Blunderbuss, got {gun_tris}"
        );
        assert!(gun.weights.is_empty(), "Blunderbuss is a rigid 0-bone mesh");

        let (mut glo, mut ghi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &gun.vertices {
            glo = glo.min(v);
            ghi = ghi.max(v);
        }
        assert!(glo.x > -0.34 && ghi.x < 0.34, "Blunderbuss X out of bounds: {}..{}", glo.x, ghi.x);
        assert!(glo.y > -0.45 && ghi.y < 0.43, "Blunderbuss Y out of bounds: {}..{}", glo.y, ghi.y);
        assert!(
            (glo.z - (-1.555)).abs() < 0.03 && (ghi.z - 3.114).abs() < 0.03,
            "Blunderbuss Z must match stock..muzzle [-1.555..+3.114], got {}..{}",
            glo.z,
            ghi.z
        );

        // 2. Plum-Juice Grenade Flask (`orig_obj12`: [-0.294,-0.264,-0.412]..[+0.286,+0.253,+0.726])
        let flask_parsed = parsed_bomb_flask_obj();
        assert_eq!(flask_parsed.parts.len(), 4, "expected all 4 Bomb Flask parts");
        let flask = build_bomb_flask_geometry(0);
        assert_eq!(flask.parts.len(), 1, "Bomb Flask must render in ONE single opaque draw call");
        let flask_tris = flask.parts[0].corners.len() / 3;
        assert!(
            (750..=1_150).contains(&flask_tris),
            "expected lean 750..1,150-tri Bomb Flask, got {flask_tris}"
        );
        assert!(flask.weights.is_empty(), "Bomb Flask is a rigid 0-bone mesh");

        let (mut flo, mut fhi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &flask.vertices {
            flo = flo.min(v);
            fhi = fhi.max(v);
        }
        assert!(flo.x > -0.33 && fhi.x < 0.33, "Bomb Flask X out of bounds: {}..{}", flo.x, fhi.x);
        assert!(flo.y > -0.30 && fhi.y < 0.30, "Bomb Flask Y out of bounds: {}..{}", flo.y, fhi.y);
        assert!(
            (flo.z - (-0.412)).abs() < 0.03 && (fhi.z - 0.726).abs() < 0.03,
            "Bomb Flask Z must match base..cork [-0.412..+0.726], got {}..{}",
            flo.z,
            fhi.z
        );
    }

    #[test]
    fn materialcraft_hoodlum_weapons_atlas_has_iron_brass_gauge_burlap_and_plum_glass() {
        let baked = baked_weapons_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        let s = ATLAS_SIZE as usize;
        assert_eq!(a.len(), s * s * 4);
        assert_eq!(p.len(), s * s * 4);

        let mut iron_px = 0usize;
        let mut brass_px = 0usize;
        let mut gauge_ivory = 0usize;
        let mut gauge_red = 0usize;
        let mut gauge_green = 0usize;
        let mut burlap_px = 0usize;
        let mut plum_glass_px = 0usize;
        let mut plum_glow_px = 0usize;
        let mut tilted_normals = 0usize;

        for y in 0..s {
            for x in 0..s {
                let i = (y * s + x) * 4;
                let (r, g, b, em) = (a[i], a[i + 1], a[i + 2], a[i + 3]);
                let (nx, ny, met, rgh) = (p[i], p[i + 1], p[i + 2], p[i + 3]);

                if met > 140 && r < 115 {
                    iron_px += 1;
                }
                if met > 140 && (r as i32) > (b as i32) + 30 {
                    brass_px += 1;
                }
                if (532..776).contains(&y) && x < 244 {
                    if r > 165 && g > 150 && b > 110 {
                        gauge_ivory += 1;
                    }
                    if (r as i32) > (g as i32) + 45 {
                        gauge_red += 1;
                    }
                    if (g as i32) > (r as i32) + 25 {
                        gauge_green += 1;
                    }
                }
                if (400..520).contains(&y) && rgh > 185 && met < 20 {
                    burlap_px += 1;
                }
                if (788..1024).contains(&y) && x < 384 {
                    if rgh < 65 && (b as i32) > (g as i32) + 25 {
                        plum_glass_px += 1;
                    }
                    if em > 30 {
                        plum_glow_px += 1;
                    }
                }
                if (nx as i32 - 128).abs() > 14 || (ny as i32 - 128).abs() > 14 {
                    tilted_normals += 1;
                }
            }
        }

        assert!(iron_px > 80_000, "expected forged iron hardware & barrel steel, got {iron_px}");
        assert!(brass_px > 80_000, "expected tarnished brass tank, bezel & copper plates, got {brass_px}");
        assert!(gauge_ivory > 5_000, "expected vintage ivory pressure-gauge dial face, got {gauge_ivory}");
        assert!(gauge_red > 1_200, "expected red overpressure zone arc on gauge, got {gauge_red}");
        assert!(gauge_green > 1_000, "expected green safe-pressure arc on gauge, got {gauge_green}");
        assert!(burlap_px > 80_000, "expected matte stitched olive/khaki burlap patches, got {burlap_px}");
        assert!(plum_glass_px > 45_000, "expected glossy dark-plum grenade glass, got {plum_glass_px}");
        assert!(plum_glow_px > 20_000, "expected subtle internal plum-juice violet glow, got {plum_glow_px}");
        assert!(tilted_normals > 200_000, "expected rivets, whip-stitches, coils, leather & cork relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_hoodlum_weapons_closeup() {
        use egui_wgpu::wgpu;

        let Some(preview_dir) = std::env::var_os("WEAPONS_PREVIEW_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let _ = std::fs::create_dir_all(&preview_dir);

        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("hoodlum_weapons_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let size = (1024, 768);
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hoodlum_weapons_target"),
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

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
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
        .expect("dev playground");

        assert!(
            data.textures.iter().any(|t| t.path == WEAPONS_ALBEDO_TEX_PATH),
            "Dev Playground must register the shared Hoodlum Weapons MaterialCraft PBR texture!"
        );

        let bay_gun = data
            .dev_showcase
            .iter()
            .find(|i| i.title.contains("Hoodmonger") || i.internal_name == "YAM_M_CagouSnipeBase")
            .expect("Hoodmonger bay")
            .clone();
        let bay_flask = data
            .dev_showcase
            .iter()
            .find(|i| i.title.contains("Hoodboom") || i.internal_name == "LAU_mCagArtilleur")
            .expect("Hoodboom bay")
            .clone();

        eprintln!(
            "Dev Playground Bay #{}: {} | orig={} -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            bay_gun.bay, bay_gun.title, bay_gun.orig_tris, bay_gun.modern_tris,
            bay_gun.size.x, bay_gun.size.y, bay_gun.size.z,
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | orig={} -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            bay_flask.bay, bay_flask.title, bay_flask.orig_tris, bay_flask.modern_tris,
            bay_flask.size.x, bay_flask.size.y, bay_flask.size.z,
        );

        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let look_at = |eye: Vec3, tgt: Vec3| -> super::super::FlyCamera {
            let d = (tgt - eye).normalize();
            super::super::FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };
        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           cam: &super::super::FlyCamera,
                           updated_models: bool,
                           out_file: &std::path::Path| {
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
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
            crate::capture::save_png(&device, &queue, &tex, out_file).expect("save weapons preview");
        };

        // Hoodmonger Blunderbuss close-up framing (3/4 front-right showing rifle profile, gauge & funnel!)
        let cg = bay_gun.focus;
        let dg = bay_gun.size.length().max(2.4);
        let cam_gun = look_at(cg + Vec3::new(dg * 0.42, -dg * 0.78, dg * 0.12), cg);
        render_shot(&mut renderer, &mut scene, &cam_gun, true, &preview_dir.join("ingame_hoodmonger_gun_modern.png"));
        render_shot(&mut renderer, &mut scene, &cam_gun, false, &preview_dir.join("ingame_hoodmonger_gun_classic.png"));

        // Hoodboom Plum-Juice Grenade Flask close-up framing
        let cf = bay_flask.focus;
        let df = bay_flask.size.length().max(2.4);
        let cam_flask = look_at(cf + Vec3::new(df * 0.36, -df * 0.78, df * 0.14), cf);
        render_shot(&mut renderer, &mut scene, &cam_flask, true, &preview_dir.join("ingame_hoodboom_flask_modern.png"));
        render_shot(&mut renderer, &mut scene, &cam_flask, false, &preview_dir.join("ingame_hoodboom_flask_classic.png"));

        // Confirm real campaign levels (`wood_11` Hoodmongers + `wood_19` Hoodbooms) register the shared atlas!
        for lvl_name in ["wood_11", "wood_19"] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
            assert!(
                lvl_data.textures.iter().any(|t| t.path == WEAPONS_ALBEDO_TEX_PATH),
                "{lvl_name} must register the upgraded Hoodlum Weapons MaterialCraft PBR texture!"
            );
        }
    }
}
