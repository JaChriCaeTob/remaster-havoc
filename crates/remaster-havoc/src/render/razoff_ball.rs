//! High-fidelity Count Razoff's Dungeon Giant Iron Wrecking Ball & 23m Forged Chain
//! (`Swamp_51` — replaces BOTH static `SPO[6]` `node=41` AND 2-bone skinned
//! `NIN_m_RazoffFinal obj[1]`, `charact/raz_ball.gf` + `maraisbego/mar_chaine1.gf`).
//!
//! - **Lean Watertight Sculta Wrecking Sphere (`assets/razoff_ball.sculta` -> `assets/razoff_ball.obj`):**
//!   massive hammered cast-iron sphere (`r ≈ 2.40 m`) wrapped in chamfered riveted
//!   equatorial & crossed meridian forged-iron strapping bands, 13 chunky domed cast-iron
//!   bumper bosses, a stepped octagonal crown collar, and a bolted forged clevis shackle
//!   with hex cross-pin & heavy shackle bow.
//! - **Procedural Interlocking 3D Dungeon Anchor Chain (`z = 2.65..25.29 m`):**
//!   replaces the flat 4-triangle crossed 2D `mar_chaine1.gf` card with 20 alternating
//!   0°/90° heavy forged-iron interlocking links (5-sided smooth cross-section × 8 path
//!   segments = lean 1,600 tris), smoothly skinned across `bone[0]` (ball) and `bone[1]`
//!   (dungeon ceiling pivot) on `NIN_m_RazoffFinal` and rigid on static `SPO[6]`.
//! - **Shared 1024×1024 MaterialCraft PBR + OpenGL Normal Atlas (`assets/razoff_ball_{albedo,pbr}.png`):**
//!   weathered hammered pewter & dark gunmetal diagonal armor plates with 256+ baked dome
//!   rivets, hammer-peen Voronoi dimples, battle-scarred silver scrape scratches, burnt-orange
//!   iron-oxide rust streaks, and damp swamp-green verdigris patina faithfully matching
//!   `charact/raz_ball.gf` & `maraisbego/mar_chaine1.gf` — 1 single opaque draw call!
//! - **100% Optional:** toggles cleanly back to Ubisoft's original 2003 wrecking ball and
//!   crossed 2D chain card whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const RAZOFF_BALL_OBJ: &str = include_str!("../../assets/razoff_ball.obj");
const RAZOFF_BALL_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/razoff_ball_albedo.png");
const RAZOFF_BALL_PBR_PNG: &[u8] = include_bytes!("../../assets/razoff_ball_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const ALBEDO_TEX_PATH: &str = "procedural/razoff_ball_albedo.gf";
const PBR_TEX_PATH: &str = "procedural/razoff_ball_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BallPartKind {
    Core,
    Bands,
    Studs,
    Collar,
    Shackle,
}

impl BallPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "ball_core" => Some(Self::Core),
            "ball_bands" => Some(Self::Bands),
            "ball_studs" => Some(Self::Studs),
            "ball_collar" => Some(Self::Collar),
            "ball_shackle" => Some(Self::Shackle),
            _ => None,
        }
    }
}

struct ParsedBallPart {
    kind: BallPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedBallObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedBallPart>,
}

fn parsed_razoff_ball_obj() -> &'static ParsedBallObj {
    static CACHE: OnceLock<ParsedBallObj> = OnceLock::new();
    CACHE.get_or_init(parse_razoff_ball_obj)
}

fn parse_razoff_ball_obj() -> ParsedBallObj {
    let mut positions = Vec::with_capacity(1600);
    let mut normals = Vec::with_capacity(3200);
    let mut raw_parts: Vec<(BallPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in RAZOFF_BALL_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = BallPartKind::from_obj_name(rest.trim()) {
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
        let crease_cos = match kind {
            BallPartKind::Core => 0.15,
            BallPartKind::Studs => 0.42,
            BallPartKind::Bands | BallPartKind::Collar | BallPartKind::Shackle => 0.55,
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
        parts.push(ParsedBallPart { kind, tris });
    }

    ParsedBallObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Razoff Ball Atlas
//   Band A: u [0.000..1.000], v [0.004..0.562] — Hammered Cast-Iron Sphere
//   Band B: u [0.000..1.000], v [0.576..0.772] — Riveted Straps, Collar & Shackle
//   Band C: u [0.008..0.515], v [0.788..0.992] — Burnished Cast-Iron Bumper Studs
//   Band D: u [0.532..0.992], v [0.788..0.992] — Rusted Swamp Dungeon Chain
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

#[inline]
fn ping_pong(u: f32, half_periods: f32) -> f32 {
    1.0 - ((u * half_periods).rem_euclid(2.0) - 1.0).abs()
}

/// Closest stud direction among the 13 forged bumper bosses in `razoff_ball.sculta`
/// so each stud gets its own centered radial UV disc in Band C.
fn nearest_stud_axis(c: Vec3) -> Vec3 {
    const D45: f32 = 0.70710677;
    const CE: f32 = 0.809017; // cos(36°)
    const SE: f32 = 0.587785; // sin(36°)
    const AXES: [Vec3; 13] = [
        Vec3::new(D45 * CE, D45 * CE, SE),
        Vec3::new(-D45 * CE, D45 * CE, SE),
        Vec3::new(-D45 * CE, -D45 * CE, SE),
        Vec3::new(D45 * CE, -D45 * CE, SE),
        Vec3::new(D45 * CE, D45 * CE, -SE),
        Vec3::new(-D45 * CE, D45 * CE, -SE),
        Vec3::new(-D45 * CE, -D45 * CE, -SE),
        Vec3::new(D45 * CE, -D45 * CE, -SE),
        Vec3::X,
        Vec3::Y,
        Vec3::NEG_X,
        Vec3::NEG_Y,
        Vec3::NEG_Z,
    ];
    let dir = c.normalize_or(Vec3::Z);
    let mut best = AXES[0];
    let mut best_d = -2.0f32;
    for a in AXES {
        let d = dir.dot(a);
        if d > best_d {
            best_d = d;
            best = a;
        }
    }
    best
}

fn compute_ball_tri_uvs(kind: BallPartKind, p: [Vec3; 3]) -> [[f32; 2]; 3] {
    let center = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    match kind {
        BallPartKind::Core => {
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let d = p[i].normalize_or(Vec3::Z);
                let lat = (0.5 - d.z.clamp(-1.0, 1.0).asin() / PI).clamp(0.0, 1.0);
                out[i][1] = 0.005 + lat * 0.556;
                let rxy = d.x.hypot(d.y);
                if rxy < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = (d.y.atan2(d.x) / TAU).rem_euclid(1.0);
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
            unwrap_tri_u(&mut out);
            out
        }
        BallPartKind::Bands => {
            // Determine whether triangle belongs to equatorial band (|z| <= 0.115),
            // meridian A (|y| <= 0.092), or meridian B (|x| <= 0.092).
            let mut out = [[0.0; 2]; 3];
            let use_eq = center.z.abs() <= center.x.abs().min(center.y.abs()) + 0.04 && center.z.abs() < 0.13;
            let use_ma = !use_eq && center.y.abs() <= center.x.abs();
            for i in 0..3 {
                let (ang, cross) = if use_eq {
                    ((p[i].y.atan2(p[i].x) / TAU).rem_euclid(1.0), (p[i].z / 0.105 + 1.0) * 0.5)
                } else if use_ma {
                    ((p[i].z.atan2(p[i].x) / TAU).rem_euclid(1.0), (p[i].y / 0.085 + 1.0) * 0.5)
                } else {
                    ((p[i].z.atan2(p[i].y) / TAU).rem_euclid(1.0), (p[i].x / 0.085 + 1.0) * 0.5)
                };
                out[i] = [ang, 0.576 + cross.clamp(0.02, 0.98) * 0.194];
            }
            unwrap_tri_u(&mut out);
            out
        }
        BallPartKind::Collar => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = (p[i].y.atan2(p[i].x) / TAU).rem_euclid(1.0);
                let v = ((1.068 - p[i].z) / 0.22).clamp(0.04, 0.96);
                out[i] = [ang, 0.576 + v * 0.194];
            }
            unwrap_tri_u(&mut out);
            out
        }
        BallPartKind::Shackle => {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let ang = ((p[i].z - 1.18).atan2(p[i].y) / TAU).rem_euclid(1.0);
                let u = ping_pong(ang, 2.0);
                let v = ((p[i].x + 0.16) / 0.32).clamp(0.04, 0.96);
                out[i] = [u, 0.578 + v * 0.190];
            }
            out
        }
        BallPartKind::Studs => {
            let axis = nearest_stud_axis(center);
            let ref_up = if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            let t_u = ref_up.cross(axis).normalize_or(Vec3::X);
            let t_v = axis.cross(t_u).normalize_or(Vec3::Y);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rel = p[i] - axis * 0.992;
                let su = (rel.dot(t_u) / 0.185).clamp(-1.0, 1.0);
                let sv = (rel.dot(t_v) / 0.185).clamp(-1.0, 1.0);
                out[i] = [0.261 + su * 0.248, 0.890 + sv * 0.098];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedRazoffBallTextures {
    albedo_mips: Vec<Vec<u8>>,
    pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("razoff_ball PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("razoff_ball PNG buf size")];
    let info = reader.next_frame(&mut buf).expect("razoff_ball PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected razoff_ball PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_razoff_ball_obj();
    let _ = baked_razoff_ball_textures();
}

fn baked_razoff_ball_textures() -> &'static BakedRazoffBallTextures {
    static CACHE: OnceLock<BakedRazoffBallTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(RAZOFF_BALL_ALBEDO_PNG)])
            .expect("razoff_ball albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(RAZOFF_BALL_PBR_PNG)])
            .expect("razoff_ball pbr atlas");
        BakedRazoffBallTextures { albedo_mips: td0.mips, pbr_mips: td1.mips }
    })
}

/// Registers (or reuses) the single shared 1024×1024 PBR + OpenGL normal material
/// for Count Razoff's Dungeon Wrecking Ball & 3D Forged Chain (shared between
/// static `Swamp_51 SPO[6]` and skinned `NIN_m_RazoffFinal obj[1]`!).
pub(super) fn get_or_register_razoff_ball_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_razoff_ball_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: ALBEDO_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.albedo_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: PBR_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.pbr_mips.clone(),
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
            emissive_boost: 0.0,
            normal_strength: 1.35,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Emits lean interlocking 3D heavy dungeon anchor-chain links from `z_start` up to `z_end`
/// centered at `(cx, cy)`, mapped onto Band D (Rusted & Verdigris Dungeon Chain).
/// Callback `emit(p0, n0, uv0, p1, n1, uv1, p2, n2, uv2, link_t)` handles static or skinned targets!
fn emit_dungeon_chain_3d<F>(
    cx: f32,
    cy: f32,
    z_start: f32,
    z_end: f32,
    mut emit: F,
) where
    F: FnMut([Vec3; 3], [Vec3; 3], [[f32; 2]; 3], f32),
{
    let span = (z_end - z_start).max(1.0);
    // 20 heavy dungeon anchor links (~1.12m pitch, 0.25m width, 0.105m forged rod radius)
    // -> 5-sided smooth tube × 8 path segs = 80 tris/link => ~1,600 tris total for 23m!
    let n_links = ((span / 1.12).round() as usize).clamp(8, 22);
    let pitch = span / (n_links as f32);
    let bend_r = (pitch * 0.25).clamp(0.22, 0.30);
    let straight_half = (pitch * 0.36).clamp(0.30, 0.44);
    let wire_r = (pitch * 0.095).clamp(0.095, 0.120);
    let path_segs = 8usize;
    let tube_sides = 5usize;

    for i in 0..n_links {
        let frac = (i as f32 + 0.5) / (n_links as f32);
        let zc = z_start + (i as f32 + 0.5) * pitch;
        let base_yaw = if i % 2 == 0 { 0.0f32 } else { std::f32::consts::FRAC_PI_2 };
        let yaw = base_yaw + ((i as f32 * 1.93).sin()) * 0.06;
        let (sy, cy_a) = yaw.sin_cos();
        let plane_u = Vec3::new(cy_a, sy, 0.0);
        let plane_v = Vec3::Z;
        let plane_n = plane_u.cross(plane_v).normalize_or(Vec3::Y);
        let center = Vec3::new(cx, cy, zc);

        let mut pts = [(Vec3::ZERO, Vec3::X); 8];
        for k in 0..path_segs {
            let ang = (k as f32 / path_segs as f32) * TAU;
            let (sa, ca) = ang.sin_cos();
            let sign_v = if sa >= 0.0 { 1.0 } else { -1.0 };
            let lu = ca * bend_r;
            let lv = sa * (bend_r + straight_half) - sign_v * straight_half * (1.0 - sa.abs()).powf(1.8) * 0.35;
            let du = -sa * bend_r;
            let dv = ca * (bend_r + straight_half * 0.85);
            let tang = (plane_u * du + plane_v * dv).normalize_or(plane_v);
            let out = tang.cross(plane_n).normalize_or(plane_u);
            pts[k] = (center + plane_u * lu + plane_v * lv, out);
        }

        let u_shift = (i as f32 * 0.37).fract();
        for k in 0..path_segs {
            let k1 = (k + 1) % path_segs;
            let (c0, out0) = pts[k];
            let (c1, out1) = pts[k1];
            let u0 = 0.538 + ping_pong(k as f32 / path_segs as f32 + u_shift, 2.0) * 0.452;
            let u1 = 0.538 + ping_pong((k + 1) as f32 / path_segs as f32 + u_shift, 2.0) * 0.452;
            for s in 0..tube_sides {
                let s1 = (s + 1) % tube_sides;
                let a0 = (s as f32 / tube_sides as f32) * TAU;
                let a1 = (s1 as f32 / tube_sides as f32) * TAU;
                let n00 = (out0 * a0.cos() + plane_n * a0.sin()).normalize_or(out0);
                let n01 = (out0 * a1.cos() + plane_n * a1.sin()).normalize_or(out0);
                let n10 = (out1 * a0.cos() + plane_n * a0.sin()).normalize_or(out1);
                let n11 = (out1 * a1.cos() + plane_n * a1.sin()).normalize_or(out1);
                let p00 = c0 + n00 * wire_r;
                let p01 = c0 + n01 * wire_r;
                let p10 = c1 + n10 * wire_r;
                let p11 = c1 + n11 * wire_r;
                let v0 = 0.790 + ping_pong(s as f32 / tube_sides as f32, 2.0) * 0.200;
                let v1 = 0.790 + ping_pong((s + 1) as f32 / tube_sides as f32, 2.0) * 0.200;
                emit([p00, p10, p11], [n00, n10, n11], [[u0, v0], [u1, v0], [u1, v1]], frac);
                emit([p00, p11, p01], [n00, n11, n01], [[u0, v0], [u1, v1], [u0, v1]], frac);
            }
        }
    }
}

/// Computes the wrecking sphere bounds (ignoring the tall 23m chain vertices above `z = 2.6`)
/// and overall top Z height of the chain.
fn wrecking_ball_and_chain_bounds(orig_mesh: &Mesh) -> (Vec3, f32, f32) {
    let mut b_lo = Vec3::splat(f32::INFINITY);
    let mut b_hi = Vec3::splat(f32::NEG_INFINITY);
    let mut chain_top = 25.29f32;
    for &v in &orig_mesh.vertices {
        let p = Vec3::from(v);
        chain_top = chain_top.max(p.z);
        if p.z <= 2.75 {
            b_lo = b_lo.min(p);
            b_hi = b_hi.max(p);
        }
    }
    if !b_lo.is_finite() {
        return (Vec3::new(0.0, 0.0, 0.08), 2.40, chain_top);
    }
    let center = (b_lo + b_hi) * 0.5;
    let ext = (b_hi - b_lo) * 0.5;
    let radius = ((ext.x + ext.y + ext.z) / 3.0).clamp(1.8, 3.0);
    (center, radius, chain_top)
}

/// Returns `true` when `mesh` is `Swamp_51`'s static Razoff Dungeon Wrecking Ball + Chain
/// (`node=41`, `SPO[6]`, 2 parts: `mar_chaine1` + `raz_ball`).
pub(super) fn is_static_razoff_wrecking_ball_part(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_ball = norm == "charact/raz_ball.gf" || norm.ends_with("/charact/raz_ball.gf");
    is_ball && mesh.parts.len() == 2 && mesh.vertices.len() <= 400
}

/// Returns `true` when `mesh` is the companion 4-tri flat 2D `mar_chaine1` part on
/// `Swamp_51`'s static Razoff Wrecking Ball `SPO[6]` (hidden in Modern + Updated Models
/// mode because the 3D interlocking chain is merged into the wrecking ball's draw call).
pub(super) fn is_static_razoff_ball_chain_card(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_chain = norm == "maraisbego/mar_chaine1.gf" || norm.ends_with("/maraisbego/mar_chaine1.gf");
    if !is_chain || mesh.parts.len() != 2 || mesh.vertices.len() > 400 {
        return false;
    }
    // Confirm the mesh spans the giant 4.8m ball + 23m chain silhouette.
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &v in &mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let sz = hi - lo;
    sz.x > 3.5 && sz.y > 3.5 && sz.z > 20.0
}

/// Appends the upgraded 3D Sculta Razoff Wrecking Ball + 23m interlocking 3D forged chain
/// for static `Swamp_51 SPO[6]`, returning `(vertex_range, material_slot)`.
pub(super) fn append_static_razoff_ball_modern_geometry(
    scene: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    lit_color: [f32; 4],
) -> (std::ops::Range<u32>, usize) {
    let mat_slot = get_or_register_razoff_ball_material(scene);
    let parsed = parsed_razoff_ball_obj();
    let (center, radius, chain_top) = wrecking_ball_and_chain_bounds(orig_mesh);
    let ball_fit = inst_mat * Mat4::from_translation(center) * Mat4::from_scale(Vec3::splat(radius));
    let nmat_ball = Mat3::from_mat4(ball_fit).inverse().transpose();
    let nmat_inst = Mat3::from_mat4(inst_mat).inverse().transpose();
    let order = if inst_mat.determinant() < 0.0 { [0usize, 2, 1] } else { [0, 1, 2] };

    let start = scene.vertices.len() as u32;
    for part in &parsed.parts {
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_ball_tri_uvs(part.kind, p_local);
            for k in order {
                let wp = ball_fit.transform_point3(p_local[k]);
                let wn = (nmat_ball * n_local[k]).normalize_or(Vec3::Z);
                scene.vertices.push(Vertex {
                    position: wp.into(),
                    color: lit_color,
                    uv0: uvs[k],
                    uv1: uvs[k],
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: wn.into(),
                });
            }
        }
    }

    // Interlocking 23m forged dungeon chain rising straight from the shackle bow (`z = center.z + radius * 1.28`)
    let z_chain_start = center.z + radius * 1.24;
    emit_dungeon_chain_3d(center.x, center.y, z_chain_start, chain_top, |p, n, uv, _t| {
        for k in order {
            let wp = inst_mat.transform_point3(p[k]);
            let wn = (nmat_inst * n[k]).normalize_or(Vec3::Z);
            scene.vertices.push(Vertex {
                position: wp.into(),
                color: lit_color,
                uv0: uv[k],
                uv1: uv[k],
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    });

    let end = scene.vertices.len() as u32;
    (start..end, mat_slot)
}

/// Builds the 2-bone skinned 3D Sculta Wrecking Ball & 23m Interlocking Forged Chain
/// for `NIN_m_RazoffFinal obj[1]` (`charact/raz_ball.gf` + `maraisbego/mar_chaine1.gf`,
/// `bones = 2`: `bone[0]` = ball center, `bone[1]` = dungeon ceiling pivot).
pub(super) fn try_build_razoff_ball_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 2 || orig_mesh.vertices.len() < 100 {
        return None;
    }
    let material = get_or_register_razoff_ball_material(scene);
    let parsed = parsed_razoff_ball_obj();
    let (center, radius, chain_top) = wrecking_ball_and_chain_bounds(orig_mesh);

    let mut vertices: Vec<Vec3> = Vec::with_capacity(4200);
    let mut normals: Vec<Vec3> = Vec::with_capacity(4200);
    let mut weights: Vec<Vec<(u8, f32)>> = Vec::with_capacity(4200);
    let mut corners: Vec<(u32, [f32; 2])> = Vec::with_capacity(13500);

    // 1. Wrecking sphere + forged straps + 13 bumper studs + collar + shackle (`bone[0] = 1.0`).
    let mut vert_map: HashMap<(usize, usize, i32, i32, i32), u32> = HashMap::with_capacity(1800);
    for (pi, part) in parsed.parts.iter().enumerate() {
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let uvs = compute_ball_tri_uvs(part.kind, p_local);
            for k in 0..3 {
                let (vi, n) = tri[k];
                let p = center + parsed.positions[vi] * radius;
                let nk = ((n.x * 1000.0).round() as i32, (n.y * 1000.0).round() as i32, (n.z * 1000.0).round() as i32);
                let out_idx = *vert_map.entry((pi, vi, nk.0, nk.1, nk.2)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(p);
                    normals.push(n);
                    weights.push(vec![(0u8, 1.0f32)]);
                    idx
                });
                corners.push((out_idx, uvs[k]));
            }
        }
    }

    // 2. Interlocking 3D heavy forged dungeon chain (`z = center.z + radius*1.24 .. chain_top`),
    //    smoothly blended link-by-link between `bone[0]` (ball shackle) and `bone[1]` (ceiling pivot).
    //    Share vertices within each 5×8 link (40 unique verts/link instead of 240 -> 6× fewer
    //    vertices for GPU `skin.wgsl` compute skinning!).
    let z_chain_start = center.z + radius * 1.24;
    let mut chain_vmap: HashMap<(i32, i32, i32, i32, i32, i32), u32> = HashMap::with_capacity(960);
    emit_dungeon_chain_3d(center.x, center.y, z_chain_start, chain_top, |p, n, uv, link_t| {
        let w1 = link_t.clamp(0.0, 1.0);
        let w0 = 1.0 - w1;
        for k in 0..3 {
            let pk = (
                (p[k].x * 2000.0).round() as i32,
                (p[k].y * 2000.0).round() as i32,
                (p[k].z * 2000.0).round() as i32,
                (n[k].x * 500.0).round() as i32,
                (n[k].y * 500.0).round() as i32,
                (n[k].z * 500.0).round() as i32,
            );
            let idx = *chain_vmap.entry(pk).or_insert_with(|| {
                let id = vertices.len() as u32;
                vertices.push(p[k]);
                normals.push(n[k]);
                if w1 <= 0.001 {
                    weights.push(vec![(0u8, 1.0f32)]);
                } else if w0 <= 0.001 {
                    weights.push(vec![(1u8, 1.0f32)]);
                } else {
                    weights.push(vec![(0u8, w0), (1u8, w1)]);
                }
                id
            });
            corners.push((idx, uv[k]));
        }
    });

    Some(ReworkedCharacterMesh {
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_razoff_ball_parses_lean_and_atlas_has_iron_rust_verdigris() {
        let parsed = parsed_razoff_ball_obj();
        assert_eq!(parsed.parts.len(), 5, "expected all 5 Razoff ball Sculta parts");
        let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (2_000..=3_600).contains(&total_tris),
            "expected lean performance-baked 2,000..3,600-tri Razoff wrecking ball, got {total_tris}"
        );

        let baked = baked_razoff_ball_textures();
        let a = &baked.albedo_mips[0];
        let p = &baked.pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let metallic_px = p.chunks_exact(4).filter(|px| px[2] > 180).count();
        let rust_px = a.chunks_exact(4).filter(|al| al[0] > al[2].saturating_add(45) && al[0] > 90).count();
        let tilted_n = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();
        assert!(metallic_px > 400_000, "expected strong metallic cast iron coverage, got {metallic_px}");
        assert!(rust_px > 40_000, "expected burnt-orange iron rust detail, got {rust_px}");
        assert!(tilted_n > 120_000, "expected rich rivets, seams & hammer-peen normal relief, got {tilted_n}");
    }

    #[test]
    #[ignore]
    fn swamp51_razoff_ball_shadow_diag() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let level = r3_data::level::Level::load(&dir, "Swamp_51").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("assets/materials.toml"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> crate::render::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return crate::render::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            crate::render::level::TextureLookup { source: None, images: None }
        };
        let mut data = crate::render::level::LevelSceneData::build(&level, &geo, &modern, &mut lookup);
        let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
        let chars = r3_data::level::character::Characters::read(&level).unwrap();
        let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).unwrap());
        let world = r3_sim::World::new(&level, ai, &chars);
        data.environment = crate::render::environment::Environment::new(&sectors);
        data.lights = crate::render::lights::LevelLights::new_with_flames_and_lamps(&sectors, &data.flames, &data.hanging_lamps);
        data.characters = crate::render::characters::CharacterSceneData::build(&level, chars, &mut data, &modern, &mut lookup);
        data.world = Some(world);

        let instance = egui_wgpu::wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&egui_wgpu::wgpu::RequestAdapterOptions::default())).expect("adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&egui_wgpu::wgpu::DeviceDescriptor {
            required_limits: egui_wgpu::wgpu::Limits::default().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .expect("device");
        let fmt = egui_wgpu::wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = crate::render::Renderer::new(&device, fmt);
        let mat_names: Vec<String> = data
            .materials
            .iter()
            .map(|m| {
                m.layers
                    .first()
                    .and_then(|l| data.textures.get(l.texture))
                    .map(|t| t.path.clone())
                    .unwrap_or_else(|| "?".into())
            })
            .collect();
        let mut scene = crate::render::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_modern(&device, &queue, &mut renderer, true);
        scene.set_lights(&queue, true, crate::render::lights::MAX_SLOTS);
        scene.set_character_ai(true);

        // Render live Vulkan shots at BOTH mid-arena (`f=305`, matching user's screenshot!) and
        // near-archway (`f=380`, exact apples-to-apples comparison with before-fix capture).
        let save_dir = std::env::var_os("RH_VERIFY_RAZOFF_DIR").map(std::path::PathBuf::from);
        if let Some(ref d) = save_dir {
            let _ = std::fs::create_dir_all(d);
        }
        let (w, h) = (1280u32, 720u32);
        let color_tex = device.create_texture(&egui_wgpu::wgpu::TextureDescriptor {
            label: Some("razoff shadow diag"),
            size: egui_wgpu::wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: egui_wgpu::wgpu::TextureDimension::D2,
            format: fmt,
            usage: egui_wgpu::wgpu::TextureUsages::RENDER_ATTACHMENT | egui_wgpu::wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());
        renderer.cancel_era_transition();
        let empty_wi = crate::render::water::WaterInput::default();
        let cam_user_angle = crate::render::FlyCamera::looking_at(Vec3::new(-9.5, -14.5, 4.2), Vec3::new(3.5, 8.0, 3.2));
        let render_one = |renderer: &mut crate::render::Renderer, scene: &crate::render::LevelScene, cam_c: &crate::render::FlyCamera, t: f32, fname: Option<&str>| {
            let mut u = crate::render::CameraUniform {
                view_proj: cam_c.view_proj(w as f32 / h as f32).to_cols_array_2d(),
                eye: [cam_c.position.x, cam_c.position.y, cam_c.position.z, 1.0],
                time: [t, 0.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.0, 0.0, 0.0, 1.0],
                clip: [0.0, 0.0, 0.0, -1.0],
                wind: crate::render::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam_c.position));
            let mut enc = device.create_command_encoder(&egui_wgpu::wgpu::CommandEncoderDescriptor { label: Some("diag") });
            let pre = renderer.draw(&device, &queue, &mut enc, &color_view, (w, h), scene, &u, &empty_wi, crate::render::post::PostOverrides::default());
            queue.submit(pre.into_iter().chain(std::iter::once(enc.finish())));
            let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
            if let (Some(ref d), Some(name)) = (&save_dir, fname) {
                let _ = crate::capture::save_png(&device, &queue, &color_tex, &d.join(name));
            }
        };

        // Walk Rayman through the stone entrance archway (`y ≈ 36 -> 16 -> 0`) so Swamp_51's
        // boss arena trigger fires cleanly and Razoff lands on the ball & swings around the arena!
        for f in 0..388 {
            if f == 2 {
                if let Some(w) = scene.world_mut() {
                    if let Some(mi) = w.main_actor {
                        w.actors[mi].set_position(Vec3::new(0.0, 26.0, 1.0));
                    }
                }
            } else if f == 30 {
                if let Some(w) = scene.world_mut() {
                    if let Some(mi) = w.main_actor {
                        w.actors[mi].set_position(Vec3::new(0.0, 8.0, 1.0));
                    }
                }
            } else if f == 60 {
                if let Some(w) = scene.world_mut() {
                    if let Some(mi) = w.main_actor {
                        w.actors[mi].set_position(Vec3::new(-1.0, -6.0, 0.5));
                    }
                }
            }
            scene.update_characters(&device, &queue, 1.0 / 60.0, &cam_user_angle, false);
            // Warm up point-light shadow cubemaps at frame 20 (while spo[6] is HIDDEN!) just like live gameplay!
            if matches!(f, 20 | 21 | 22 | 305 | 306 | 307 | 308) {
                let cam_side = crate::render::FlyCamera::looking_at(Vec3::new(-11.0, -10.0, 2.2), Vec3::new(6.0, 5.5, 2.8));
                render_one(&mut renderer, &scene, &cam_side, f as f32 / 60.0, (f == 308).then_some("swamp51_boss_mid_after.png"));
            }
            if matches!(f, 381..=387) {
                render_one(&mut renderer, &scene, &cam_user_angle, f as f32 / 60.0, (f == 387).then_some("swamp51_boss_ground_after.png"));
            }
        }
        let sd = scene.static_draw_count();
        let (ball_idx, ball_draw) = scene.draws[..sd]
            .iter()
            .enumerate()
            .find(|(_, d)| mat_names.get(d.material).is_some_and(|t| t.contains("razoff_ball")))
            .expect("static Razoff ball draw must exist");
        eprintln!(
            "verified static_draw[{ball_idx}] is_mover_shadow_draw={} verts={} lo=({:.2},{:.2},{:.2}) hi=({:.2},{:.2},{:.2})",
            scene.is_mover_shadow_draw(ball_idx),
            ball_draw.vertices.len(),
            ball_draw.lo.x, ball_draw.lo.y, ball_draw.lo.z,
            ball_draw.hi.x, ball_draw.hi.y, ball_draw.hi.z
        );
        assert!(scene.is_mover_shadow_draw(ball_idx), "Swamp_51 SPO[6] wrecking ball must be a live mover shadow caster!");
        assert!(ball_draw.hi.z - ball_draw.lo.z > 24.0, "Swamp_51 SPO[6] AABB must cover both ball and 23m chain!");
    }
}
