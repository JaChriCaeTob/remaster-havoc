//! High-fidelity Wooden Stake / Plum-Post (`charact/pieu2.gf`, `Wood_10`, `Moor_00`,
//! `moor_60` + Dev Playground Bay #24) authored with Sculta (`assets/wooden_stake.sculta` ->
//! `assets/wooden_stake.obj`) and paired with ONE shared 1024×1024 MaterialCraft-authored
//! PBR + OpenGL tangent-space normal atlas (`assets/wooden_stake_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean 3D Silhouette (1,866 tris, 6 watertight parts, 1 draw call):**
//!   faithful to Rayman 3's iconic 2003 Plum-Impaler Stake (`~1.70 × 1.73 × 4.55 m`):
//!   hand-hewn chamfered square timber pedestal base with front-right chipped notch,
//!   domed hammered brushed-steel circular base socket collar, leaning crooked gnarled
//!   bark shaft widening to a peeled-bark shoulder gripped by a thin crooked forged-iron
//!   reinforcing collar band, axe-whittled sharpened pale-wood spike tip, proud gently
//!   draped/curled tattered parchment Plum-on-Stake tutorial poster with ragged edge
//!   notches, and a chunky hammered antique bronze-iron tack-pin boss.
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   organic multi-scale dark forest bark fissures, knots & lower moss, jagged peeled-bark
//!   rim into hand-shaved golden heartwood with subtle dried plum-juice tip stain, 4 crisp
//!   normal-mapped angled slotted steel corner screws on the square oak base, brushed steel
//!   collar hammer dings, forged iron neck-band rivets, and a squiggly, crude, slightly
//!   off-register hand-painted Rayman 3 Plum-with-gloves-and-shoes poster illustration.
//! - **100% Orientation-Exact & Optional:**
//!   automatically detects every static instance's exact world yaw (from its poster front
//!   direction snapped to the square timber base corners) and unrotated footprint so
//!   toggling **Updated Models (`M`)** or **Classic 2003 (`F1`)** swaps cleanly in-place
//!   with zero spin, shift, or scale pop.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const STAKE_OBJ: &str = include_str!("../../assets/wooden_stake.obj");
const STAKE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/wooden_stake_albedo.png");
const STAKE_PBR_PNG: &[u8] = include_bytes!("../../assets/wooden_stake_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const WOODEN_STAKE_ALBEDO_TEX_PATH: &str = "procedural/wooden_stake_albedo.gf";
const MODEL_BASE_SPAN: f32 = 0.610;
const MODEL_HEIGHT: f32 = 2.000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StakePartKind {
    Base,
    Collar,
    Band,
    Post,
    Poster,
    Pin,
}

impl StakePartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "stake_base" => Some(Self::Base),
            "stake_collar" => Some(Self::Collar),
            "stake_band" => Some(Self::Band),
            "stake_post" => Some(Self::Post),
            "stake_poster" => Some(Self::Poster),
            "stake_pin" => Some(Self::Pin),
            _ => None,
        }
    }
}

struct ParsedStakePart {
    kind: StakePartKind,
    /// Per-triangle vertex indices + crease-aware local normals (`[(vi, n_local); 3]`).
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedStakeObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedStakePart>,
}

fn parsed_stake_obj() -> &'static ParsedStakeObj {
    static CACHE: OnceLock<ParsedStakeObj> = OnceLock::new();
    CACHE.get_or_init(parse_stake_obj)
}

fn parse_stake_obj() -> ParsedStakeObj {
    let mut positions = Vec::with_capacity(1024);
    let mut normals = Vec::with_capacity(1600);
    let mut raw_parts: Vec<(StakePartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in STAKE_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = StakePartKind::from_obj_name(rest.trim()) {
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
        // Keep square base bevels crisp while smoothing curved bark, steel collar, band, pin & poster drape!
        let crease_cos = match kind {
            StakePartKind::Base => 0.78,
            StakePartKind::Collar | StakePartKind::Band => 0.64,
            _ => 0.52,
        };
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
        parts.push(ParsedStakePart { kind, tris });
    }

    ParsedStakeObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Wooden Stake Atlas
//   Region A  : u [0.004..0.476], v [0.004..0.988] — Tattered Parchment Plum-on-Stake Poster Front
//   Region B  : u [0.498..0.996], v [0.004..0.516] — Whittled Golden Tip + Peel + Gnarled Bark
//   Region C  : u [0.498..0.816], v [0.537..0.855] — Square Timber Base + 4 Slotted Corner Screws
//   Region D1 : u [0.838..0.996], v [0.537..0.715] — Brushed & Hammered Steel Base Socket Collar
//   Region D2 : u [0.838..0.996], v [0.736..0.855] — Dark Forged Iron Upper Neck Band + Rivets
//   Region D3 : u [0.838..0.996], v [0.877..0.996] — Hammered Antique Bronze-Iron Tack-Pin Knob
//   Region E  : u [0.498..0.816], v [0.877..0.996] — Aged Crinkled Parchment Back Face & Edges
// =============================================================================

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with an even number of
/// half-periods around `[0..1]`, giving 100% seam-free wrapping inside sub-atlas strips.
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

fn compute_stake_tri_uvs(kind: StakePartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let mut out = [[0.0f32; 2]; 3];

    match kind {
        StakePartKind::Poster => {
            if navg.y < -0.55 {
                // Front (-Y) hero face -> Region A (Plum-on-Stake tutorial illustration!)
                for i in 0..3 {
                    let lu = ((p[i].x + 0.342) / 0.562).clamp(0.0, 1.0);
                    let lv = ((0.276 - p[i].z) / 0.996).clamp(0.0, 1.0);
                    out[i] = [0.004 + lu * 0.472, 0.004 + lv * 0.984];
                }
            } else {
                // Back face & thin tattered edges -> Region E (plain crinkled aged parchment!)
                for i in 0..3 {
                    let lu = ((p[i].x + 0.342) / 0.562).clamp(0.02, 0.98);
                    let lv = ((0.276 - p[i].z) / 0.996).clamp(0.02, 0.98);
                    out[i] = [0.498 + lu * 0.318, 0.877 + lv * 0.119];
                }
            }
        }
        StakePartKind::Post => {
            // Region B: seamless 2-half-period ping-pong wrap around the leaning stake spine!
            let mut pole = [false; 3];
            let mut ref_u = 0.747f32;
            let mut has_ref = false;
            for i in 0..3 {
                let t = ((p[i].z + 0.90) / 1.90).clamp(0.0, 1.0);
                let cx = -0.015 - 0.159 * t;
                let cy = 0.025 + 0.045 * (t * (1.0 - t) * 4.0) - 0.046 * t;
                let dx = p[i].x - cx;
                let dy = p[i].y - cy;
                let tv = ((1.000 - p[i].z) / 1.900).clamp(0.0, 1.0);
                out[i][1] = 0.004 + tv * 0.512;
                if dx.hypot(dy) < 0.004 {
                    pole[i] = true;
                } else {
                    let u_ang = (dx.atan2(-dy) / TAU).rem_euclid(1.0);
                    let u = 0.498 + ping_pong_u(u_ang, 2.0) * 0.498;
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
        }
        StakePartKind::Base => {
            if navg.z >= 0.45 {
                // Top deck & upper bevel -> Region C (4 planks + 4 slotted steel corner screws!)
                for i in 0..3 {
                    let cu = ((p[i].x + 0.305) / 0.610).clamp(0.01, 0.99);
                    let cv = ((p[i].y + 0.305) / 0.610).clamp(0.01, 0.99);
                    out[i] = [0.498 + cu * 0.318, 0.537 + cv * 0.318];
                }
            } else {
                // Side walls, chipped notch & underside -> clean oak plank band inside Region C
                let use_x = navg.y.abs() >= navg.x.abs();
                for i in 0..3 {
                    let coord = if use_x { p[i].x } else { p[i].y };
                    let along = ((coord + 0.305) / 0.610).clamp(0.0, 1.0);
                    let ht = ((-0.882 - p[i].z) / 0.118).clamp(0.0, 1.0);
                    let cu = 0.30 + along * 0.40;
                    let cv = 0.02 + ht * 0.20;
                    out[i] = [0.498 + cu * 0.318, 0.537 + cv * 0.318];
                }
            }
        }
        StakePartKind::Collar => {
            // Region D1: brushed & hammered domed steel base socket collar (4× ping-pong!)
            for i in 0..3 {
                let dx = p[i].x + 0.015;
                let dy = p[i].y - 0.025;
                let u_ang = (dx.atan2(-dy) / TAU).rem_euclid(1.0);
                let u_tile = ping_pong_u(u_ang, 4.0);
                let r = dx.hypot(dy);
                let vt = ((r - 0.045) / 0.135).clamp(0.02, 0.98);
                out[i] = [0.838 + u_tile * 0.158, 0.537 + vt * 0.178];
            }
        }
        StakePartKind::Band => {
            // Region D2: crooked dark forged-iron upper neck band (6× ping-pong -> 6 baked rivets!)
            for i in 0..3 {
                let dx = p[i].x + 0.118;
                let dy = p[i].y - 0.044;
                let u_ang = (dx.atan2(-dy) / TAU).rem_euclid(1.0);
                let u_tile = ping_pong_u(u_ang, 6.0);
                let vt = ((0.552 - p[i].z) / 0.108).clamp(0.02, 0.98);
                out[i] = [0.838 + u_tile * 0.158, 0.736 + vt * 0.119];
            }
        }
        StakePartKind::Pin => {
            // Region D3: hammered antique bronze-iron tack-pin boss
            for i in 0..3 {
                let dx = p[i].x + 0.082;
                let dz = p[i].z - 0.205;
                let u_ang = (dx.atan2(dz) / TAU).rem_euclid(1.0);
                let u_tile = ping_pong_u(u_ang, 2.0);
                let vt = ((p[i].y + 0.102) / 0.110).clamp(0.02, 0.98);
                out[i] = [0.838 + u_tile * 0.158, 0.877 + vt * 0.119];
            }
        }
    }

    out
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedStakeTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("wooden stake PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("wooden stake png buf size")];
    let info = reader.next_frame(&mut buf).expect("wooden stake png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected wooden stake PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_stake_obj();
    let _ = baked_stake_textures();
}

fn baked_stake_textures() -> &'static BakedStakeTextures {
    static CACHE: OnceLock<BakedStakeTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(STAKE_ALBEDO_PNG)])
            .expect("wooden stake MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(STAKE_PBR_PNG)])
            .expect("wooden stake MaterialCraft pbr atlas");
        BakedStakeTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all standalone Wooden Stake / Plum-Post props in a scene.
fn get_or_register_stake_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == WOODEN_STAKE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_stake_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: WOODEN_STAKE_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/wooden_stake_pbr.gf".into(),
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
            emissive_boost: 2.0,
            normal_strength: 1.22,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Returns `true` when `mesh` is a standalone Wooden Stake / Plum-Post (`charact/pieu2.gf`
/// or `.tga`, `1` part, `<= 200` triangles, tall vertical post proportions `sz.z > sz.x * 1.4`
/// and `1.5 < sz.z < 9.0`).
pub(super) fn is_standalone_wooden_stake(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_stake_tex = norm == "charact/pieu2.gf"
        || norm == "charact/pieu2.tga"
        || norm.ends_with("/charact/pieu2.gf")
        || norm.ends_with("/charact/pieu2.tga");
    if !is_stake_tex || mesh.parts.len() != 1 {
        return false;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.len() < 12 || tris.len() > 200 {
        return false;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut ref_count = 0usize;
    for tri in tris {
        for &vi in tri {
            if let Some(&v) = mesh.vertices.get(vi as usize) {
                let p = Vec3::from(v);
                lo = lo.min(p);
                hi = hi.max(p);
                ref_count += 1;
            }
        }
    }
    if ref_count == 0 {
        return false;
    }
    let sz = hi - lo;
    sz.z > sz.x * 1.4 && sz.z > sz.y * 1.4 && sz.z > 1.5 && sz.z < 9.0
}

#[inline]
fn wrap_angle_pi(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Automatically detects the original 2003 stake's exact yaw orientation, base center,
/// unrotated square footprint, and height so our remastered stake replaces every
/// `charact/pieu2` instance cleanly in-place with zero rotation or scale mismatch.
fn fit_wooden_stake_transform(orig_mesh: &Mesh, inst_mat: Mat4) -> Mat4 {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for part in &orig_mesh.parts {
        for tri in &part.triangles {
            for &vi in tri {
                if let Some(&raw) = orig_mesh.vertices.get(vi as usize) {
                    let pt = Vec3::from(raw);
                    lo = lo.min(pt);
                    hi = hi.max(pt);
                }
            }
        }
    }
    if !lo.is_finite() {
        for &raw in &orig_mesh.vertices {
            let pt = Vec3::from(raw);
            lo = lo.min(pt);
            hi = hi.max(pt);
        }
    }
    if !lo.is_finite() {
        return inst_mat;
    }

    let sz = (hi - lo).max(Vec3::splat(0.1));
    let bbox_ctr = (lo + hi) * 0.5;

    // 1. Detect the 4 bottom square base corners (`z <= lo.z + 0.06 * sz.z`) -> exact yaw mod 90°!
    let mut base_pts: Vec<Vec2> = orig_mesh
        .vertices
        .iter()
        .filter_map(|&raw| {
            let p = Vec3::from(raw);
            (p.z <= lo.z + sz.z * 0.06).then_some(Vec2::new(p.x - bbox_ctr.x, p.y - bbox_ctr.y))
        })
        .collect();
    base_pts.sort_by(|a, b| b.length_squared().total_cmp(&a.length_squared()));
    let mut corners: Vec<Vec2> = Vec::with_capacity(4);
    for pt in &base_pts {
        if pt.length_squared() < 1e-4 {
            continue;
        }
        let ang = pt.y.atan2(pt.x);
        if corners.iter().all(|c| wrap_angle_pi(ang - c.y.atan2(c.x)).abs() > 0.80) {
            corners.push(*pt);
            if corners.len() == 4 {
                break;
            }
        }
    }
    let base_yaw_mod90 = if corners.len() == 4 {
        corners.sort_by(|a, b| a.y.atan2(a.x).total_cmp(&b.y.atan2(b.x)));
        let (mut sin4, mut cos4) = (0.0f32, 0.0f32);
        for i in 0..4 {
            let edge = corners[(i + 1) % 4] - corners[i];
            let ang = edge.y.atan2(edge.x);
            sin4 += (4.0 * ang).sin();
            cos4 += (4.0 * ang).cos();
        }
        Some(0.25 * sin4.atan2(cos4))
    } else {
        None
    };

    // 2. Detect the exact front (-Y) poster direction:
    //    - Primary (UV-aware): poster triangles live in the left half of `pieu2.gf` (`u < 0.48`),
    //      hanging cleanly in front of the stake shaft (`u >= 0.48`, `z > lo.z + 0.16 * sz.z`).
    //    - Fallback (geometry-only): area-weighted horizontal normal of large vertical mid-Z faces.
    let mut front_dir = Vec2::ZERO;
    if let Some(part) = orig_mesh.parts.first() {
        let mut poster_pos_acc = Vec2::ZERO;
        let mut poster_area_acc = 0.0f32;
        let mut stake_pos_acc = Vec2::ZERO;
        let mut stake_area_acc = 0.0f32;
        let mut poster_n_acc = Vec2::ZERO;
        let mut geom_n_acc = Vec2::ZERO;
        let uv_map = part.uv_maps.first();

        for (ti, tri) in part.triangles.iter().enumerate() {
            let (Some(&a), Some(&b), Some(&c)) = (
                orig_mesh.vertices.get(tri[0] as usize),
                orig_mesh.vertices.get(tri[1] as usize),
                orig_mesh.vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            let (p0, p1, p2) = (Vec3::from(a), Vec3::from(b), Vec3::from(c));
            let n = (p1 - p0).cross(p2 - p0);
            let area = n.length();
            if area < 1e-5 {
                continue;
            }
            let fc = (p0 + p1 + p2) * (1.0 / 3.0);
            let fc_xy = Vec2::new(fc.x, fc.y);

            if let Some(map) = uv_map.filter(|m| ti < m.len() && !part.uvs.is_empty()) {
                let mut u_sum = 0.0f32;
                let mut u_cnt = 0usize;
                for &ui in &map[ti] {
                    if let Some(&uv) = part.uvs.get(ui as usize) {
                        u_sum += uv[0];
                        u_cnt += 1;
                    }
                }
                if u_cnt > 0 {
                    let avg_u = u_sum / u_cnt as f32;
                    if avg_u < 0.48 {
                        poster_pos_acc += fc_xy * area;
                        poster_area_acc += area;
                        if n.z.abs() < 0.65 * area {
                            poster_n_acc += Vec2::new(n.x, n.y);
                        }
                    } else if fc.z > lo.z + sz.z * 0.16 {
                        stake_pos_acc += fc_xy * area;
                        stake_area_acc += area;
                    }
                }
            }

            if fc.z > lo.z + sz.z * 0.12 && fc.z < lo.z + sz.z * 0.68 && area > 0.05 && n.z.abs() < 0.55 * area {
                geom_n_acc += Vec2::new(n.x, n.y);
            }
        }

        if poster_area_acc > 1e-3 && stake_area_acc > 1e-3 {
            let delta = (poster_pos_acc / poster_area_acc) - (stake_pos_acc / stake_area_acc);
            if delta.length_squared() > 1e-3 {
                front_dir = delta;
            }
        }
        if front_dir.length_squared() < 1e-4 && poster_n_acc.length_squared() > 1e-4 {
            front_dir = poster_n_acc;
        }
        if front_dir.length_squared() < 1e-4 && geom_n_acc.length_squared() > 1e-4 {
            front_dir = geom_n_acc;
        }
    }

    // Local poster front is `-Y` (azimuth `-FRAC_PI_2`), so `yaw = front_ang + FRAC_PI_2`.
    let raw_yaw = if front_dir.length_squared() > 1e-4 {
        front_dir.y.atan2(front_dir.x) + FRAC_PI_2
    } else {
        0.0
    };
    let yaw = if let Some(b_mod90) = base_yaw_mod90 {
        (-2..=2)
            .map(|k| b_mod90 + (k as f32) * FRAC_PI_2)
            .min_by(|&a, &b| wrap_angle_pi(a - raw_yaw).abs().total_cmp(&wrap_angle_pi(b - raw_yaw).abs()))
            .unwrap_or(raw_yaw)
    } else {
        raw_yaw
    };

    // 3. Measure exact unrotated square base span & base center in canonical XY!
    let scale_z = sz.z / MODEL_HEIGHT;
    let (mut anchor_xy, mut scale_xy) = (Vec2::new(bbox_ctr.x, bbox_ctr.y), scale_z);
    if !base_pts.is_empty() {
        let (sy, cy) = (-yaw).sin_cos();
        let (mut bx0, mut bx1) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut by0, mut by1) = (f32::INFINITY, f32::NEG_INFINITY);
        for &pt in &base_pts {
            let rx = pt.x * cy - pt.y * sy;
            let ry = pt.x * sy + pt.y * cy;
            bx0 = bx0.min(rx);
            bx1 = bx1.max(rx);
            by0 = by0.min(ry);
            by1 = by1.max(ry);
        }
        let span = ((bx1 - bx0) + (by1 - by0)) * 0.5;
        if span.is_finite() && span > 0.25 {
            scale_xy = (span / MODEL_BASE_SPAN).clamp(scale_z * 0.78, scale_z * 1.25);
            let local_ctr = Vec2::new((bx0 + bx1) * 0.5, (by0 + by1) * 0.5);
            let (s_fwd, c_fwd) = yaw.sin_cos();
            let world_off = Vec2::new(
                local_ctr.x * c_fwd - local_ctr.y * s_fwd,
                local_ctr.x * s_fwd + local_ctr.y * c_fwd,
            );
            anchor_xy = Vec2::new(bbox_ctr.x + world_off.x, bbox_ctr.y + world_off.y);
        }
    }

    let anchor = Vec3::new(anchor_xy.x, anchor_xy.y, bbox_ctr.z);
    inst_mat
        * Mat4::from_translation(anchor)
        * Mat4::from_rotation_z(yaw)
        * Mat4::from_scale(Vec3::new(scale_xy, scale_xy, scale_z))
}

/// Appends the upgraded 3D Sculta Wooden Stake / Plum-Post vertices fitted cleanly to the
/// original stake's exact position, yaw orientation, footprint & height transformed by
/// `inst_mat`, returning `(modern_vertex_range, modern_material_slot)`.
pub(super) fn append_wooden_stake_modern_geometry(
    scene: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    lit_color: [f32; 4],
) -> (std::ops::Range<u32>, usize) {
    let mat_slot = get_or_register_stake_material(scene);
    let parsed = parsed_stake_obj();

    let fit = fit_wooden_stake_transform(orig_mesh, inst_mat);
    let nmat = Mat3::from_mat4(fit).inverse().transpose();
    let mirror = fit.determinant() < 0.0;
    let order = if mirror { [0usize, 2, 1] } else { [0, 1, 2] };

    let start = scene.vertices.len() as u32;
    for part in &parsed.parts {
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_stake_tri_uvs(part.kind, p_local, n_local);
            for k in order {
                let lp = p_local[k];
                let ln = n_local[k];
                let wp = fit.transform_point3(lp);
                let wn = (nmat * ln).normalize_or(Vec3::Z);
                let ao = match part.kind {
                    StakePartKind::Base if ln.z < -0.5 => 0.55,
                    StakePartKind::Poster if ln.y > 0.3 => 0.86,
                    StakePartKind::Post if lp.y < 0.03 && lp.z > -0.72 && lp.z < 0.28 => 0.84,
                    _ => 1.0,
                };
                let color = [
                    lit_color[0] * ao,
                    lit_color[1] * ao,
                    lit_color[2] * ao,
                    lit_color[3],
                ];
                scene.vertices.push(Vertex {
                    position: wp.into(),
                    color,
                    uv0: uvs[k],
                    uv1: uvs[k],
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: wn.into(),
                });
            }
        }
    }
    let end = scene.vertices.len() as u32;
    (start..end, mat_slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3_data::level::geometry::Part;
    use r3_data::level::memory::{FileId, Ptr};

    #[test]
    fn sculta_wooden_stake_parses_all_6_lean_parts_in_bounds() {
        let parsed = parsed_stake_obj();
        assert_eq!(parsed.parts.len(), 6, "expected all 6 Wooden Stake parts");
        for kind in [
            StakePartKind::Base,
            StakePartKind::Collar,
            StakePartKind::Band,
            StakePartKind::Post,
            StakePartKind::Poster,
            StakePartKind::Pin,
        ] {
            assert!(
                parsed.parts.iter().any(|p| p.kind == kind),
                "missing expected stake part {kind:?}"
            );
        }

        let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (1_600..=2_300).contains(&total_tris),
            "expected lean ~1,866-tri Wooden Stake, got {total_tris}"
        );

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &parsed.positions {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!((lo.z - (-1.0)).abs() < 0.02, "base bottom must rest at z=-1.0, got {}", lo.z);
        assert!((hi.z - 1.0).abs() < 0.02, "whittled tip must peak at z=+1.0, got {}", hi.z);
        assert!(lo.x > -0.45 && hi.x < 0.45, "X bounds out of range: {}..{}", lo.x, hi.x);
        assert!(lo.y > -0.45 && hi.y < 0.45, "Y bounds out of range: {}..{}", lo.y, hi.y);
    }

    #[test]
    fn standalone_wooden_stake_guard_accepts_tall_pieu2_and_rejects_others() {
        let make_box = |sx: f32, sy: f32, sz: f32| -> Mesh {
            let (hx, hy, hz) = (sx * 0.5, sy * 0.5, sz * 0.5);
            let vertices = vec![
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [hx, hy, -hz],
                [-hx, hy, -hz],
                [-hx, -hy, hz],
                [hx, -hy, hz],
                [hx, hy, hz],
                [-hx, hy, hz],
            ];
            let triangles = vec![
                [0, 1, 2], [0, 2, 3],
                [4, 6, 5], [4, 7, 6],
                [0, 5, 1], [0, 4, 5],
                [2, 7, 3], [2, 6, 7],
                [1, 6, 2], [1, 5, 6],
                [3, 4, 0], [3, 7, 4],
            ];
            Mesh {
                at: Ptr::new(FileId::Lvl, 0),
                name: String::new(),
                look_at: 0,
                vertices,
                normals: Vec::new(),
                blend_weights: [None, None, None, None],
                parts: vec![Part {
                    material: None,
                    triangles,
                    uv_maps: Vec::new(),
                    uvs: Vec::new(),
                    lightmap: -1,
                }],
                deform: None,
                other_elements: Vec::new(),
            }
        };

        let tall_stake = make_box(1.70, 1.73, 4.55);
        assert!(is_standalone_wooden_stake(&tall_stake, "charact/pieu2.gf"));
        assert!(is_standalone_wooden_stake(&tall_stake, "CHARACT\\PIEU2.TGA"));
        assert!(is_standalone_wooden_stake(&tall_stake, "textures/charact/pieu2.gf"));
        assert!(!is_standalone_wooden_stake(&tall_stake, "factory/box.gf"));

        let stubby = make_box(2.0, 2.0, 2.0);
        assert!(!is_standalone_wooden_stake(&stubby, "charact/pieu2.gf"));
        let tiny = make_box(0.3, 0.3, 1.0);
        assert!(!is_standalone_wooden_stake(&tiny, "charact/pieu2.gf"));
    }

    #[test]
    fn materialcraft_wooden_stake_atlas_has_bark_steel_screws_and_plum_poster() {
        let baked = baked_stake_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let metallic_steel = p.chunks_exact(4).filter(|px| px[2] > 140).count();
        let matte_wood_parch = p.chunks_exact(4).filter(|px| px[3] > 165).count();
        let purple_plum_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 75 && px[2] > 55 && px[0] > px[1] + 35)
            .count();
        let leaf_green_px = a
            .chunks_exact(4)
            .filter(|px| px[1] > 105 && px[1] > px[2] + 45)
            .count();
        let orange_shoe_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 150 && px[1] > 55 && px[1] < 135 && px[2] < 55)
            .count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        assert!(metallic_steel > 50_000, "expected steel collar, band, pin & 4 slotted screws, got {metallic_steel}");
        assert!(matte_wood_parch > 650_000, "expected matte bark, oak planks & parchment, got {matte_wood_parch}");
        assert!(purple_plum_px > 20_000, "expected grumpy purple Plum on poster, got {purple_plum_px}");
        assert!(leaf_green_px > 20_000, "expected serrated green Plum leaves, got {leaf_green_px}");
        assert!(orange_shoe_px > 8_000, "expected Rayman orange sneakers on poster, got {orange_shoe_px}");
        assert!(tilted_normals > 55_000, "expected bark ridges, slotted screws & parchment relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_wooden_stake_closeup() {
        use egui_wgpu::wgpu;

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
            label: Some("wooden_stake_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("STAKE_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wooden_stake_target"),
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
        let stake_bay = data
            .dev_showcase
            .iter()
            .find(|i| i.title.contains("Wooden Stake"))
            .expect("Wooden Stake bay")
            .clone();
        assert_eq!(stake_bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_600..=2_300).contains(&stake_bay.modern_tris) && stake_bay.orig_tris <= 200,
            "unexpected Wooden Stake bay tris: orig={} modern={}",
            stake_bay.orig_tris,
            stake_bay.modern_tris
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | tex={} | orig={} tris -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            stake_bay.bay,
            stake_bay.title,
            stake_bay.internal_name,
            stake_bay.orig_tris,
            stake_bay.modern_tris,
            stake_bay.size.x,
            stake_bay.size.y,
            stake_bay.size.z,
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
                           out_file: Option<&std::path::Path>| {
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
            if let Some(p) = out_file {
                crate::capture::save_png(&device, &queue, &tex, p).expect("save wooden stake preview");
            }
        };

        let c = stake_bay.focus;
        let cam_hero = look_at(c + Vec3::new(-2.10, -4.65, 0.75), c + Vec3::new(0.0, 0.0, 0.05));
        let cam_macro = look_at(c + Vec3::new(-1.15, -2.35, 0.10), c + Vec3::new(-0.15, -0.10, -0.30));
        let cam_top = look_at(c + Vec3::new(-1.55, -2.85, 3.15), c + Vec3::new(0.0, 0.0, -1.10));

        render_shot(&mut renderer, &mut scene, &cam_hero, true, preview_dir.as_deref().map(|d| d.join("ingame_stake_hero.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_macro, true, preview_dir.as_deref().map(|d| d.join("ingame_stake_macro.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_top, true, preview_dir.as_deref().map(|d| d.join("ingame_stake_top.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_hero, false, preview_dir.as_deref().map(|d| d.join("ingame_stake_classic.png")).as_deref());

        let w10 = r3_data::level::Level::load(&dir, "wood_10").expect("wood_10");
        let w10_geo = r3_data::level::geometry::StaticGeometry::read(&w10).expect("wood_10 geo");
        let w10_data = LevelSceneData::build(&w10, &w10_geo, &modern, &mut lookup);
        assert!(
            w10_data.textures.iter().any(|t| t.path == WOODEN_STAKE_ALBEDO_TEX_PATH),
            "wood_10 must register the upgraded Wooden Stake MaterialCraft PBR texture!"
        );
    }
}
