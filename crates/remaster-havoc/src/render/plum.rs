//! High-fidelity Rayman 3 Forest Plum (`NIK_mPlum` `obj[0]`, `charact/plum_01.gf`,
//! `wood_10` / `moor_00` / `moor_60`) authored with Sculta (`assets/plum.sculta` ->
//! `assets/plum.obj`) and paired with ONE shared 1024×1024 MaterialCraft-authored
//! PBR + OpenGL tangent-space normal atlas (`assets/plum_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean Organic Silhouette (1,704 tris, 8 watertight parts, 1 single opaque draw call):**
//!   faithful plump, slightly lopsided Rayman 3 Forest Plum matching exact `NIK_mPlum` `obj[0]`
//!   rest bounds (`lo = [-0.716, -0.720, -0.676]`, `hi = [+0.721, +0.784, +0.625]` plus stubby
//!   woody stem knuckle peaking at `z = +0.744`):
//!   rounded aubergine fruit body with natural organic dimpling, vertical botanical plum suture
//!   crease & plump flanking cheeks, smooth domed upper crown, crooked gnarled fibrous woody stem
//!   with swollen calyx receptacle collar plugged solidly into the crown, and 6 lush, thick,
//!   watertight 3D calyx leaves draped flush over the curved plum shoulders matching all 6 iconic
//!   2003 star-leaf angles with organically curled pointed tips.
//! - **Organic PBR + Beer-Lambert Subsurface Scattering (`ModernLook::PbrCharacterOrganic`):**
//!   deep velvety damson-aubergine skin (muted earthy Clearleaf Forest palette — zero neon
//!   purple!) with physical per-texel Beer-Lambert SSS (`sss = 0.92`, auto albedo transmission:
//!   juicy ruby-magenta glow across the fruit rim/terminator and luminous translucent chartreuse-
//!   emerald sunlight through the veined calyx leaves), domain-warped misty dusty-lavender
//!   fruit-bloom veils contrasting matte powdery bloom (`roughness ~0.68–0.76`) against finger-
//!   rubbed waxy clear skin (`roughness ~0.26–0.38`), subtle lenticel micro-pores (`crate_cork`
//!   + `crate_glass`) & organic forest scuffs, rich serrated olive-lime calyx leaves with raised
//!   pale cream-chartreuse central midribs, 5 curved branching lateral vein pairs & puffed leaf
//!   cushions, plus twisted fibrous olive-ochre twig bark (`crate_wood`) with splintered
//!   concentric sapwood end-grain at the snapped stem tip.
//! - **100% Optional & Collision-Exact:**
//!   replaces rigid 117-vert / 204-tri `NIK_mPlum` `obj[0]` meshes (safely skipping the 3-vert
//!   `obj[1]` stub) when **Updated Models (`M`)** is active, toggling instantly back to the
//!   original 2003 plum when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

const PLUM_OBJ: &str = include_str!("../../assets/plum.obj");
const PLUM_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/plum_albedo.png");
const PLUM_PBR_PNG: &[u8] = include_bytes!("../../assets/plum_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const PLUM_ALBEDO_TEX_PATH: &str = "procedural/plum_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlumPartKind {
    Body,
    Stem,
    Leaf0,
    Leaf1,
    Leaf2,
    Leaf3,
    Leaf4,
    Leaf5,
}

impl PlumPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "plum_body" => Some(Self::Body),
            "plum_stem" => Some(Self::Stem),
            "plum_leaf_0" => Some(Self::Leaf0),
            "plum_leaf_1" => Some(Self::Leaf1),
            "plum_leaf_2" => Some(Self::Leaf2),
            "plum_leaf_3" => Some(Self::Leaf3),
            "plum_leaf_4" => Some(Self::Leaf4),
            "plum_leaf_5" => Some(Self::Leaf5),
            _ => None,
        }
    }

    /// Exact `(yaw_deg, length, w_sc, sway)` matching `assets/plum.sculta` for crisp
    /// midrib-centered per-leaf botanical UV projection onto Region B.
    fn leaf_spec(self) -> Option<(f32, f32, f32, f32)> {
        match self {
            Self::Leaf0 => Some((245.6, 0.71, 0.96, 0.040)),
            Self::Leaf1 => Some((179.8, 0.76, 1.04, -0.036)),
            Self::Leaf2 => Some((124.0, 0.68, 0.94, 0.032)),
            Self::Leaf3 => Some((65.4, 0.75, 1.02, -0.042)),
            Self::Leaf4 => Some((5.8, 0.70, 0.98, 0.028)),
            Self::Leaf5 => Some((-55.2, 0.73, 1.00, -0.038)),
            _ => None,
        }
    }
}

struct ParsedPlumPart {
    kind: PlumPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedPlumObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedPlumPart>,
}

fn parsed_plum_obj() -> &'static ParsedPlumObj {
    static CACHE: OnceLock<ParsedPlumObj> = OnceLock::new();
    CACHE.get_or_init(parse_plum_obj)
}

fn parse_plum_obj() -> ParsedPlumObj {
    let mut positions = Vec::with_capacity(960);
    let mut normals = Vec::with_capacity(1800);
    let mut raw_parts: Vec<(PlumPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in PLUM_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = PlumPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware area-weighted smooth normals: silky continuous fruit curvature on
        // `plum_body`, crisp beveled botanical leaf margins & snapped stem tip edges!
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
            PlumPartKind::Body => 0.35,
            PlumPartKind::Stem => 0.58,
            _ => 0.55,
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
        parts.push(ParsedPlumPart { kind, tris });
    }

    ParsedPlumObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Forest Plum Atlas
//   Region A:  u [0.000..1.000] Repeat, v [0.000..0.580] — Velvety Waxy Aubergine Skin + Bloom + Suture
//   Region B:  u [0.000..0.568],        v [0.590..1.000] — Serrated Olive-Lime Botanical Leaf + Midrib + Veins
//   Region C1: u [0.582..1.000],        v [0.590..0.876] — Twisted Fibrous Olive-Brown Woody Bark (Ping-Pong)
//   Region C2: u [0.582..1.000],        v [0.884..1.000] — Snapped Woody Twig End-Grain Cap
// =============================================================================

#[inline]
fn azimuth_front_u(x: f32, y: f32) -> f32 {
    // 0.0 faces -Y (front), 0.25 = +X, 0.50 = +Y back, 0.75 = -X.
    // The 3D sculpted plum suture at azimuth -58° aligns 1:1 with u = 0.0889!
    (x.atan2(-y) / TAU).rem_euclid(1.0)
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

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with even `half_periods` around `[0..1]`,
/// giving 100% seam-free periodic wrapping inside sub-atlas Region C1 bark!
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

fn compute_plum_tri_uvs(kind: PlumPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        PlumPartKind::Body => {
            // Region A (`u Wrap::Repeat`, `v [0.004..0.576]`):
            // Spherical polar latitude around fruit center `(0.004, 0.002, -0.060)` keeps
            // texel density uniform across the rounded shoulders, juicy belly & bottom dimple.
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let dx = p[i].x - 0.004;
                let dy = p[i].y - 0.002;
                let rad = dx.hypot(dy);
                let dz = p[i].z - (-0.060);
                let tv = (rad.atan2(dz) / PI).clamp(0.0, 1.0);
                out[i][1] = 0.004 + tv * 0.572;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(dx, dy);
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
        PlumPartKind::Stem => {
            // Top snapped twig end-grain (`z > 0.730` and upward normal) -> Region C2
            if c.z > 0.730 && navg.z > 0.45 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let sx = ((p[i].x - 0.120) / 0.068).clamp(-1.0, 1.0);
                    let sy = ((p[i].y - 0.035) / 0.068).clamp(-1.0, 1.0);
                    out[i] = [
                        0.592 + (0.50 + 0.46 * sx) * 0.400,
                        0.888 + (0.50 + 0.46 * sy) * 0.106,
                    ];
                }
                return out;
            }
            // Crooked bark shaft & swollen calyx collar -> Region C1 (ping-pong seamless!)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let t_z = ((p[i].z - 0.512) / 0.230).clamp(0.0, 1.0);
                let cx = 0.004 + 0.118 * t_z.powf(1.7);
                let cy = 0.005 + 0.031 * t_z.powf(1.6);
                let u_ang = azimuth_front_u(p[i].x - cx, p[i].y - cy);
                let u_tile = ping_pong_u(u_ang, 2.0);
                let vt = 1.0 - t_z;
                out[i] = [0.592 + u_tile * 0.400, 0.598 + vt * 0.272];
            }
            out
        }
        leaf_kind => {
            // Per-leaf local midrib projection onto Region B (`u [0.004..0.564]`, `v [0.594..0.996]`):
            // Central pale midrib runs dead-center along each leaf's curved spine from petiole to tip!
            let (yaw_deg, length, w_sc, sway) = leaf_kind.leaf_spec().unwrap_or((0.0, 0.72, 1.0, 0.0));
            let yr = yaw_deg.to_radians();
            let (dir_x, dir_y) = (yr.sin(), -yr.cos());
            let (rgt_x, rgt_y) = (yr.cos(), yr.sin());
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let dx = p[i].x - 0.004;
                let dy = p[i].y - 0.005;
                let along = dx * dir_x + dy * dir_y;
                let s = (along / length).clamp(0.0, 1.0);
                let cross = (dx * rgt_x + dy * rgt_y) - sway * s.powf(1.1);
                let u_norm = (cross / (0.232 * w_sc)).clamp(-1.0, 1.0);
                let lu = 0.50 + u_norm * 0.46;
                let lv = 0.02 + s * 0.96;
                out[i] = [0.004 + lu * 0.560, 0.594 + lv * 0.402];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedPlumTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("forest plum PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("forest plum png buf size")];
    let info = reader.next_frame(&mut buf).expect("forest plum png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected forest plum PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_plum_obj();
    let _ = baked_plum_textures();
}

fn baked_plum_textures() -> &'static BakedPlumTextures {
    static CACHE: OnceLock<BakedPlumTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(PLUM_ALBEDO_PNG)])
            .expect("forest plum MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(PLUM_PBR_PNG)])
            .expect("forest plum MaterialCraft pbr atlas");
        BakedPlumTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Forest Plums (`NIK_mPlum`, `charact/plum_01.gf`) in a scene.
fn get_or_register_plum_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == PLUM_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_plum_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: PLUM_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/plum_pbr.gf".into(),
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
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 1.0,
            normal_strength: 1.18,
            sss: 0.92,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the rigid Forest Plum (`NIK_mPlum` `obj[0]`, `charact/plum_01.gf`, `117` verts /
/// `204` tris, `0` bones). Safely skips the 3-vert `obj[1]` stub mesh.
pub(super) fn try_build_plum_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 80 {
        return None;
    }
    let material = get_or_register_plum_material(scene);
    Some(build_plum_geometry(material))
}

fn build_plum_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_plum_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris);
    let mut normals = Vec::with_capacity(total_tris);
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
            let uvs = compute_plum_tri_uvs(part.kind, p_local, n_local);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_plum_parses_lean_in_one_draw_and_fits_bounds() {
        let parsed = parsed_plum_obj();
        assert_eq!(parsed.parts.len(), 8, "expected plum_body + plum_stem + 6 calyx leaves");
        let rw = build_plum_geometry(0);
        assert_eq!(rw.parts.len(), 1, "Forest Plum must render in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            (1_200..=1_800).contains(&tris),
            "expected lean performance-baked 1,200..1,800-tri Forest Plum, got {tris}"
        );
        assert!(rw.weights.is_empty(), "Forest Plum is a rigid 0-bone mesh");

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &rw.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // Original `NIK_mPlum` `obj[0]` bounds:
        // lo = [-0.716, -0.720, -0.676], hi = [+0.721, +0.784, +0.625] (+ stubby stem tip ~0.74)
        assert!((lo.z - (-0.676)).abs() < 0.03, "plum base must rest near z=-0.676, got {}", lo.z);
        assert!(hi.z > 0.64 && hi.z < 0.80, "crooked stem peak out of range: {}", hi.z);
        assert!(lo.x > -0.76 && lo.x < -0.66, "X min out of range: {}", lo.x);
        assert!(hi.x > 0.68 && hi.x < 0.78, "X max out of range: {}", hi.x);
        assert!(lo.y > -0.76 && lo.y < -0.68, "Y min out of range: {}", lo.y);
        assert!(hi.y > 0.74 && hi.y < 0.82, "Y max out of range: {}", hi.y);
    }

    #[test]
    fn materialcraft_plum_atlas_has_skin_leaves_stem_and_normals() {
        let baked = baked_plum_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), a.len());

        let plum_skin_px = a
            .chunks_exact(4)
            .filter(|px| px[2] > px[1].saturating_add(22) && px[2] > px[0].saturating_add(10) && px[0] < 145)
            .count();
        let leaf_green_px = a
            .chunks_exact(4)
            .filter(|px| px[1] > px[0].saturating_add(14) && px[1] > px[2].saturating_add(28))
            .count();
        let stem_olive_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 65 && px[1] > 60 && px[2] < 75 && (px[0] as i32 - px[1] as i32).abs() < 28)
            .count();
        let neon_purple_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 190 && px[2] > 205 && px[1] < 85)
            .count();
        let emissive_nonzero = a.chunks_exact(4).filter(|px| px[3] != 0).count();
        let waxy_low_rough_px = p.chunks_exact(4).filter(|px| px[3] < 115).count();
        let matte_bloom_bark_px = p.chunks_exact(4).filter(|px| px[3] > 170).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 12 || (px[1] as i32 - 128).abs() > 12)
            .count();

        assert!(plum_skin_px > 400_000, "expected velvety aubergine plum skin & bloom, got {plum_skin_px}");
        assert!(leaf_green_px > 140_000, "expected serrated olive-lime botanical calyx leaves, got {leaf_green_px}");
        assert!(stem_olive_px > 120_000, "expected fibrous olive-brown woody stem bark, got {stem_olive_px}");
        assert_eq!(neon_purple_px, 0, "Forest Plum palette must stay muted earthy aubergine (ZERO neon purple!), got {neon_purple_px}");
        assert_eq!(emissive_nonzero, 0, "Forest Plum albedo alpha (emissive) must be 0, got {emissive_nonzero}");
        assert!(waxy_low_rough_px > 120_000, "expected rubbed satin-waxy plum clear sheen zones, got {waxy_low_rough_px}");
        assert!(matte_bloom_bark_px > 200_000, "expected matte powdery fruit bloom & rough woody bark, got {matte_bloom_bark_px}");
        assert!(tilted_normals > 120_000, "expected rich MaterialCraft skin pores, leaf veins & bark relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_plum_closeup() {
        use egui_wgpu::wgpu;

        let preview_dir = std::env::var_os("PLUM_PREVIEW_DIR").map(std::path::PathBuf::from);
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
            label: Some("plum_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        if let Some(ref d) = preview_dir {
            let _ = std::fs::create_dir_all(d);
        }
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("plum_target"),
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
            .find(|i| i.title == "Forest Plum" || i.internal_name == "NIK_mPlum")
            .expect("Forest Plum bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_200..=1_800).contains(&bay.modern_tris) && (180..=240).contains(&bay.orig_tris),
            "unexpected Forest Plum bay tris: orig={} modern={}",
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save plum preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(1.15, -2.05, 0.55), c + Vec3::new(0.0, 0.0, 0.04));
        let cam_top = look_at(c + Vec3::new(0.25, -1.30, 2.15), c + Vec3::new(0.0, 0.02, 0.14));
        let cam_side = look_at(c + Vec3::new(-1.52, -0.58, 0.42), c + Vec3::new(0.0, 0.0, 0.28));

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_plum_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_top,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_plum_top.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_plum_side.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_plum_classic.png")).as_deref(),
        );

        // Confirm real campaign `wood_10` (`NIK_mPlum`) hooks cleanly with upgraded PBR texture!
        let lvl = r3_data::level::Level::load(&dir, "wood_10").expect("wood_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == PLUM_ALBEDO_TEX_PATH),
            "wood_10 must register the upgraded Forest Plum MaterialCraft PBR texture!"
        );
    }
}
