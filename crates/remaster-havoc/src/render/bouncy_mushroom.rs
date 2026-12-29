//! High-fidelity Grumpy Spiky Bouncy Mushroom / Podocrock (`Mic_mMushtrap` obj[0],
//! `charact/champi.gf`, 4 levels · 7 instances, Dev Playground Bay #21) authored with
//! Sculta (`assets/bouncy_mushroom.sculta` -> `assets/bouncy_mushroom.obj`) and paired
//! with ONE shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space normal
//! atlas (`assets/bouncy_mushroom_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean Organic Silhouette (~2,140 tris, 11 watertight parts, 1 single opaque draw call):**
//!   faithful Rayman 3 grumpy Podocrock silhouette in exact 5-bone rest space
//!   (`X[-0.376..+0.377]`, `Y[-0.263..+0.439]`, `Z[-0.363..+0.364]`):
//!   plump hunched fungal body with sculpted overhanging angry V-brow shelf, recessed
//!   glaring eye pockets, pouting lower chin/jowls, tucked radial-gill underside,
//!   6 curved fibrous woody-mushroom spikes (crown, upper-rear horns, wide cheek wings,
//!   and upturned rear tail-thorn), plus 2 Rayman-style floating splayed chunky feet
//!   articulated across rear heels (`bone[1]`, `bone[2]`) and 3-lobed clawed forefeet
//!   (`bone[3]`, `bone[4]`).
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   velvety spongy fungal pores (`crate_cork`), non-repeating warm dusty golden-ochre
//!   & burnt-sienna mottled cap canopy with cream-ochre fungal dapples, fiercely expressive
//!   hand-painted half-hooded glaring eyes (glossy convex sclera + cool slate-blue brow
//!   shadow + double catchlights), curved tapered brow furrows & cheek scowl creases,
//!   sulky downturned frown mouth, 34 organically pleated radial underside gills,
//!   fluted woody-bark spikes (`crate_wood`), and 3 blunt ivory-olive spade claws with
//!   arched knuckle wrinkles & calloused forest-dirt soles.
//! - **100% Optional & Skeleton-Exact:**
//!   replaces `Mic_mMushtrap` when **Updated Models (`M`)** is active, toggling cleanly
//!   back to the original 180-triangle 2003 mesh when disabled or in Classic (`F1`).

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

const MUSHROOM_OBJ: &str = include_str!("../../assets/bouncy_mushroom.obj");
const MUSHROOM_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/bouncy_mushroom_albedo.png");
const MUSHROOM_PBR_PNG: &[u8] = include_bytes!("../../assets/bouncy_mushroom_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const MUSHROOM_ALBEDO_TEX_PATH: &str = "procedural/bouncy_mushroom_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MushroomPartKind {
    Body,
    SpikeTop,
    SpikeBackR,
    SpikeBackL,
    SpikeSideR,
    SpikeSideL,
    SpikeTail,
    FootBr,
    FootBl,
    FootFr,
    FootFl,
}

impl MushroomPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "mushroom_body" => Some(Self::Body),
            "spike_top" => Some(Self::SpikeTop),
            "spike_back_r" => Some(Self::SpikeBackR),
            "spike_back_l" => Some(Self::SpikeBackL),
            "spike_side_r" => Some(Self::SpikeSideR),
            "spike_side_l" => Some(Self::SpikeSideL),
            "spike_tail" => Some(Self::SpikeTail),
            "foot_br" => Some(Self::FootBr),
            "foot_bl" => Some(Self::FootBl),
            "foot_fr" => Some(Self::FootFr),
            "foot_fl" => Some(Self::FootFl),
            _ => None,
        }
    }

    /// Root point, tip point, and orthogonal reference up-vector for conical spike UV unwrapping.
    fn spike_axis(self) -> Option<(Vec3, Vec3, Vec3)> {
        match self {
            Self::SpikeTop => Some((
                Vec3::new(0.000, 0.015, 0.095),
                Vec3::new(0.000, -0.055, 0.364),
                Vec3::X,
            )),
            Self::SpikeBackR => Some((
                Vec3::new(0.112, 0.102, 0.004),
                Vec3::new(0.345, 0.171, 0.214),
                Vec3::Z,
            )),
            Self::SpikeBackL => Some((
                Vec3::new(-0.112, 0.102, 0.004),
                Vec3::new(-0.345, 0.171, 0.214),
                Vec3::Z,
            )),
            Self::SpikeSideR => Some((
                Vec3::new(0.130, -0.058, -0.048),
                Vec3::new(0.377, -0.184, -0.117),
                Vec3::Z,
            )),
            Self::SpikeSideL => Some((
                Vec3::new(-0.130, -0.058, -0.048),
                Vec3::new(-0.376, -0.184, -0.117),
                Vec3::Z,
            )),
            Self::SpikeTail => Some((
                Vec3::new(-0.004, 0.252, -0.062),
                Vec3::new(-0.002, 0.439, 0.006),
                Vec3::X,
            )),
            _ => None,
        }
    }
}

struct ParsedMushroomPart {
    kind: MushroomPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedMushroomObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedMushroomPart>,
}

fn parsed_mushroom_obj() -> &'static ParsedMushroomObj {
    static CACHE: OnceLock<ParsedMushroomObj> = OnceLock::new();
    CACHE.get_or_init(parse_mushroom_obj)
}

fn parse_mushroom_obj() -> ParsedMushroomObj {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(MushroomPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in MUSHROOM_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = MushroomPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware organic smooth normals across curved mushroom cap, flared horns & plump toes
        // while keeping the flat ground foot soles crisp.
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
            MushroomPartKind::FootBr
            | MushroomPartKind::FootBl
            | MushroomPartKind::FootFr
            | MushroomPartKind::FootFl => 0.48,
            _ => 0.38,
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
        parts.push(ParsedMushroomPart { kind, tris });
    }

    ParsedMushroomObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Bouncy Mushroom Atlas
//   Region A: u [0.00..1.00] (Repeat), v [0.000..0.580] — Mottled Cap + Grumpy Face (u=0.50 = -Y Front!)
//   Region B: u [0.00..0.46],          v [0.590..1.000] — 34 Pleated Radial Underside Gills + Belly Core
//   Region C: u [0.47..0.75],          v [0.590..1.000] — Fibrous Woody-Mushroom Spikes (4x ping-pong wrap)
//   Region D: u [0.76..1.00],          v [0.590..1.000] — 3-Clawed Wrinkled Toes + Striated Instep + Sole
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn azimuth_front_center_u(x: f32, y: f32) -> f32 {
    // 0.50 faces -Y (front grumpy face toward player / Bay #21), 0.0/1.0 wraps seamlessly at +Y back!
    (0.5 + x.atan2(-y) / TAU).rem_euclid(1.0)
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

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with `half_periods` (even integer!)
/// around `[0..1]`, giving 100% seam-free periodic wrapping inside Region C spikes!
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

fn compute_mushroom_tri_uvs(kind: MushroomPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    if kind == MushroomPartKind::Body {
        // 1. Tucked mushroom underside dome (`z < -0.195 && navg.z < -0.42`) -> Region B radial gills
        if c.z < -0.195 && navg.z < -0.42 {
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let sx = (p[i].x / 0.23).clamp(-1.0, 1.0);
                let sy = ((p[i].y - 0.01) / 0.26).clamp(-1.0, 1.0);
                out[i] = [0.230 + sx * 0.215, 0.795 + sy * 0.192];
            }
            return out;
        }

        // 2. Main mottled fungal cap & grumpy front face -> Region A (Wrap::Repeat on U)
        let mut out = [[0.0; 2]; 3];
        let mut pole = [false; 3];
        let mut ref_u = 0.5f32;
        let mut has_ref = false;
        for i in 0..3 {
            let rad = p[i].x.hypot(p[i].y);
            let tv = ((0.152 - p[i].z) / 0.384).clamp(0.0, 1.0);
            out[i][1] = 0.006 + tv * 0.568;
            if rad < 1e-4 {
                pole[i] = true;
            } else {
                let u = azimuth_front_center_u(p[i].x, p[i].y);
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
        return out;
    }

    if let Some((root, tip, up_ref)) = kind.spike_axis() {
        // Conical axis UV projection onto Region C (4-half-period ping-pong wrap -> ZERO seam!)
        let axis = tip - root;
        let alen = axis.length().max(1e-4);
        let d = axis / alen;
        let bx = up_ref.cross(d).normalize_or(Vec3::X);
        let by = d.cross(bx);
        let mut out = [[0.0; 2]; 3];
        for i in 0..3 {
            let rel = p[i] - root;
            let t = (rel.dot(d) / alen).clamp(0.0, 1.0);
            let ang = (rel.dot(by).atan2(rel.dot(bx)) / TAU).rem_euclid(1.0);
            let u_tile = ping_pong_u(ang, 4.0);
            out[i] = [0.476 + u_tile * 0.268, 0.992 - t * 0.394];
        }
        return out;
    }

    // 4 Articulated Root-Foot Parts (`foot_fr`, `foot_fl`, `foot_br`, `foot_bl`) -> Region D
    // Un-rotate by -23° into foot-local space (mirroring `-X` for left foot so all 3 claws align 1:1!)
    let is_left = matches!(kind, MushroomPartKind::FootFl | MushroomPartKind::FootBl);
    let (sa, ca) = (-23.0f32).to_radians().sin_cos();
    let is_sole = navg.z < -0.50;
    let pivot_x = if is_left { 0.174 } else { 0.172 };
    let mut out = [[0.0; 2]; 3];
    for i in 0..3 {
        let px = if is_left { -p[i].x } else { p[i].x };
        let dx = px - pivot_x;
        let dy = p[i].y - (-0.038);
        let lx = dx * ca - dy * sa;
        let ly = dx * sa + dy * ca;
        let lu = ((lx + 0.068) / 0.136).clamp(0.02, 0.98);
        let lv = if is_sole {
            0.91 + ((ly + 0.200) / 0.432).clamp(0.0, 1.0) * 0.08
        } else {
            ((ly + 0.200) / 0.432).clamp(0.01, 0.85)
        };
        out[i] = [0.766 + lu * 0.228, 0.598 + lv * 0.394];
    }
    out
}

/// Computes normalized 5-bone CPA skinning weights matching `Mic_mMushtrap` obj[0]:
/// - `bone[0]`: Main grumpy mushroom body & all 6 spikes (rigid 1.0)
/// - `bone[1]` (`foot_br`, `+X` rear heel) & `bone[3]` (`foot_fr`, `+X` front 3-toed paw):
///   dominant rigid bone with smooth organic toe-roll flex blend across the mid-foot
///   hinge (`y in [-0.055..-0.010]`) plus subtle ankle socket blend if `z > -0.250`.
/// - `bone[2]` (`foot_bl`, `-X` rear heel) & `bone[4]` (`foot_fl`, `-X` front 3-toed paw):
///   mirrored articulation across the left foot hinge.
fn compute_mushroom_weights(kind: MushroomPartKind, p: Vec3) -> Vec<(u8, f32)> {
    let (primary, partner, w_partner) = match kind {
        MushroomPartKind::Body
        | MushroomPartKind::SpikeTop
        | MushroomPartKind::SpikeBackR
        | MushroomPartKind::SpikeBackL
        | MushroomPartKind::SpikeSideR
        | MushroomPartKind::SpikeSideL
        | MushroomPartKind::SpikeTail => return vec![(0, 1.0)],
        MushroomPartKind::FootBr => (1u8, 3u8, 0.35 * smoothstep(-0.008, -0.052, p.y)),
        MushroomPartKind::FootBl => (2u8, 4u8, 0.35 * smoothstep(-0.008, -0.052, p.y)),
        MushroomPartKind::FootFr => (3u8, 1u8, 0.35 * smoothstep(-0.055, -0.010, p.y)),
        MushroomPartKind::FootFl => (4u8, 2u8, 0.35 * smoothstep(-0.055, -0.010, p.y)),
    };

    let w_ankle = 0.25 * smoothstep(-0.250, -0.220, p.z);
    let w_main = (1.0 - w_partner - w_ankle).max(0.50);
    let mut ws = Vec::with_capacity(3);
    ws.push((primary, w_main));
    if w_partner > 0.01 {
        ws.push((partner, w_partner));
    }
    if w_ankle > 0.01 {
        ws.push((0u8, w_ankle));
    }
    let inv_sum = 1.0 / ws.iter().map(|&(_, w)| w).sum::<f32>();
    for (_, w) in &mut ws {
        *w *= inv_sum;
    }
    ws
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedMushroomTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("bouncy mushroom PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("bouncy mushroom png buf size")];
    let info = reader.next_frame(&mut buf).expect("bouncy mushroom png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected bouncy mushroom PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_mushroom_obj();
    let _ = baked_mushroom_textures();
}

fn baked_mushroom_textures() -> &'static BakedMushroomTextures {
    static CACHE: OnceLock<BakedMushroomTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(MUSHROOM_ALBEDO_PNG)])
            .expect("bouncy mushroom MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(MUSHROOM_PBR_PNG)])
            .expect("bouncy mushroom MaterialCraft pbr atlas");
        BakedMushroomTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Bouncy Mushrooms / Podocrocks (`Mic_mMushtrap`, `charact/champi.gf`) in a scene.
fn get_or_register_mushroom_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == MUSHROOM_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_mushroom_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: MUSHROOM_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/bouncy_mushroom_pbr.gf".into(),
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
            emissive_boost: 1.0,
            normal_strength: 1.18,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the 5-bone Bouncy Mushroom / Podocrock (`Mic_mMushtrap` obj[0],
/// `charact/champi.gf`, `97` verts / `180` tris, `5` bones). Skips stub meshes.
pub(super) fn try_build_bouncy_mushroom_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 5 || orig_mesh.vertices.len() < 70 {
        return None;
    }
    let material = get_or_register_mushroom_material(scene);
    Some(build_bouncy_mushroom_geometry(material))
}

fn build_bouncy_mushroom_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_mushroom_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
    let mut weights = Vec::with_capacity(total_tris);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris);

    for part in &parsed.parts {
        let part_tag = part.kind as u8;
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_mushroom_tri_uvs(part.kind, p_local, n_local);
            for k in 0..3 {
                let (vi, n_vec) = tri[k];
                let key = (
                    part_tag,
                    vi,
                    (n_vec.x * 1000.0).round() as i32,
                    (n_vec.y * 1000.0).round() as i32,
                    (n_vec.z * 1000.0).round() as i32,
                );
                let out_idx = *vert_map.entry(key).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    let pos = parsed.positions[vi];
                    vertices.push(pos);
                    normals.push(n_vec);
                    weights.push(compute_mushroom_weights(part.kind, pos));
                    idx
                });
                corners.push((out_idx, uvs[k]));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_bouncy_mushroom_parses_lean_and_weights_all_five_bones() {
        let parsed = parsed_mushroom_obj();
        assert_eq!(parsed.parts.len(), 11, "expected body + 6 spikes + 4 articulated foot parts");
        let rw = build_bouncy_mushroom_geometry(0);
        assert_eq!(rw.parts.len(), 1, "Bouncy Mushroom must render in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            (1_800..=2_400).contains(&tris),
            "expected lean ~2,140-tri Bouncy Mushroom, got {tris}"
        );
        assert_eq!(rw.vertices.len(), rw.normals.len());
        assert_eq!(rw.vertices.len(), rw.weights.len());

        let mut bone_hits = [0usize; 5];
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in rw.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 5, "invalid bone index {b}");
                if w > 0.50 {
                    bone_hits[b as usize] += 1;
                }
            }
            assert!((rw.normals[i].length() - 1.0).abs() < 1e-3);
            lo = lo.min(rw.vertices[i]);
            hi = hi.max(rw.vertices[i]);
        }
        for (b, &cnt) in bone_hits.iter().enumerate() {
            assert!(cnt > 50, "mushroom bone {b} must own >50 verts, got {cnt}");
        }

        // Exact original `Mic_mMushtrap` obj[0] rest bounds:
        // X[-0.380..+0.378], Y[-0.266..+0.441], Z[-0.364..+0.364]
        assert!((lo.x - (-0.380)).abs() < 0.03, "min X out of range: {}", lo.x);
        assert!((hi.x - 0.378).abs() < 0.03, "max X out of range: {}", hi.x);
        assert!((lo.y - (-0.266)).abs() < 0.03, "min Y out of range: {}", lo.y);
        assert!((hi.y - 0.441).abs() < 0.03, "max Y out of range: {}", hi.y);
        assert!((lo.z - (-0.364)).abs() < 0.02, "feet bottom Z must rest near -0.364, got {}", lo.z);
        assert!((hi.z - 0.364).abs() < 0.02, "crown spike top Z must reach near +0.364, got {}", hi.z);
    }

    #[test]
    fn materialcraft_mushroom_atlas_has_spots_gills_eyes_and_normals() {
        let baked = baked_mushroom_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let ochre_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 155 && px[1] > 95 && px[2] < 90)
            .count();
        let sienna_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 100 && px[0] < 175 && px[1] > 35 && px[1] < 95 && px[2] < 50)
            .count();
        let eye_white_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 180 && px[1] > 185 && px[2] > 185)
            .count();
        let gloss_eye_px = p.chunks_exact(4).filter(|px| px[3] < 60).count();
        let matte_skin_px = p.chunks_exact(4).filter(|px| px[3] > 165).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 12 || (px[1] as i32 - 128).abs() > 12)
            .count();

        let w = ATLAS_SIZE as usize;
        let mut gill_normals = 0usize;
        for py in 604..w {
            for px in 0..471 {
                let idx = (py * w + px) * 4;
                if (p[idx] as i32 - 128).abs() > 16 || (p[idx + 1] as i32 - 128).abs() > 16 {
                    gill_normals += 1;
                }
            }
        }

        assert!(ochre_px > 200_000, "expected warm golden-ochre fungal flesh & cap spots, got {ochre_px}");
        assert!(sienna_px > 200_000, "expected burnt-sienna mottled cap canopy, got {sienna_px}");
        assert!(eye_white_px > 3_000, "expected hand-painted glaring white eyes, got {eye_white_px}");
        assert!(gloss_eye_px > 4_000, "expected glossy low-roughness eyeballs, got {gloss_eye_px}");
        assert!(matte_skin_px > 800_000, "expected matte spongy fungal skin & gills, got {matte_skin_px}");
        assert!(tilted_normals > 250_000, "expected rich spongy pores, brow creases & spike flutes, got {tilted_normals}");
        assert!(gill_normals > 60_000, "expected crisp pleated radial underside gills, got {gill_normals}");
    }

    #[test]
    fn gpu_render_bouncy_mushroom_closeup() {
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
            label: Some("bouncy_mushroom_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("MUSHROOM_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bouncy_mushroom_target"),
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
        let bay = data
            .dev_showcase
            .iter()
            .find(|i| i.internal_name == "Mic_mMushtrap")
            .expect("Bouncy Mushroom bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_800..=2_400).contains(&bay.modern_tris) && bay.orig_tris >= 150 && bay.orig_tris <= 240,
            "unexpected Bouncy Mushroom bay tris: orig={} modern={}",
            bay.orig_tris,
            bay.modern_tris
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | orig={} tris -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            bay.bay, bay.title, bay.orig_tris, bay.modern_tris, bay.size.x, bay.size.y, bay.size.z,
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save mushroom preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(0.45, -1.25, 0.25), c);
        let cam_back = look_at(c + Vec3::new(-0.95, 1.05, 0.35), c);
        let cam_top = look_at(c + Vec3::new(0.18, -0.85, 1.25), c + Vec3::new(0.0, 0.05, 0.05));

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_mushroom_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_back,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_mushroom_back.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_top,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_mushroom_top.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_mushroom_classic.png")).as_deref(),
        );

        // Confirm real campaign `intro_15` (`Mic_mMushtrap`) hooks cleanly!
        let lvl = r3_data::level::Level::load(&dir, "intro_15").expect("intro_15");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == MUSHROOM_ALBEDO_TEX_PATH),
            "intro_15 must register the upgraded Bouncy Mushroom MaterialCraft PBR texture!"
        );
    }
}
