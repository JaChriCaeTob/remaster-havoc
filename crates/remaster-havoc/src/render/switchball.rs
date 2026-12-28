//! High-fidelity Mechanical Puzzle Switchball (`objets/switchball.gf`) authored with
//! Sculta (`assets/switchball.sculta` -> `assets/switchball.obj`) and paired with ONE
//! shared 1024×1024 baked PBR + OpenGL tangent-space normal atlas
//! (`assets/switchball_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean 3D Silhouette (~1,576 tris, 7 watertight parts, 1 single opaque draw call):**
//!   two slightly imperfect hand-hammered enamel/glass orb hemispheres (`orb_left` on `-X`,
//!   `orb_right` on `+X`, `r ≈ 0.942`) tucked cleanly beneath a crooked hand-forged
//!   wrought-iron equatorial clamping belt (`iron_belt`, `r ≈ 0.994`), two beveled forged
//!   overlap clasp brackets (`iron_clasp_top`, `iron_clasp_bot`), and two stepped hammered-iron
//!   polar axle socket bosses (`iron_pole_left`, `iron_pole_right`) at `x = ±1.00` with dark
//!   recessed pivot bores matching the original mesh's X-axis polar elongation
//!   (`0.54 × 0.51 × 0.51 m`).
//! - **Baked 1024×1024 PBR + OpenGL Tangent-Space Normal Atlas:**
//!   * Top-left (`u 0.00..0.50, v 0.00..0.68`): hammered burnt Amber-Red dimpled enamel/copper
//!     orb hemisphere with organic concave crater normals, weathered patina, combat fist scuffs,
//!     and subtle muted storybook inner glow (`tex0.a`).
//!   * Top-right (`u 0.50..1.00, v 0.00..0.68`): hammered oxidized Emerald-Teal / jade dimpled
//!     orb hemisphere with independent crater distribution & subtle storybook inner glow.
//!   * Bottom (`v 0.70..1.00`): hand-beaten dark forged iron equatorial belt (8 baked rivets via
//!     4-fold seamless quadrant mapping), riveted overlap clasp plates (4 forged carriage bolts +
//!     lap seam), clean iron side trim, and radial polar axle socket cap (6 baked flange rivets +
//!     oiled pivot bore).
//! - **100% Color-State & Collision Exact:**
//!   inspects `orig_mesh.parts[0].uvs` to preserve dual-sided Yin/Yang Amber+Emerald flip orbs
//!   (matching the exact hemisphere orientation in `orig_mesh`) as well as single-colored
//!   Amber-Red or Emerald-Teal switchballs, toggling cleanly back to the original 48-triangle
//!   2003 sphere when **Updated Models (`M`)** or **Classic 2003 (`F1`)** is disabled.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const SWITCHBALL_OBJ: &str = include_str!("../../assets/switchball.obj");
const SWITCHBALL_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/switchball_albedo.png");
const SWITCHBALL_PBR_PNG: &[u8] = include_bytes!("../../assets/switchball_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const SWITCHBALL_ALBEDO_TEX_PATH: &str = "procedural/switchball_albedo.gf";
const SWITCHBALL_PBR_TEX_PATH: &str = "procedural/switchball_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwitchballPartKind {
    OrbLeft,
    OrbRight,
    IronBelt,
    IronClaspTop,
    IronClaspBot,
    IronPoleLeft,
    IronPoleRight,
}

impl SwitchballPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "orb_left" => Some(Self::OrbLeft),
            "orb_right" => Some(Self::OrbRight),
            "iron_belt" => Some(Self::IronBelt),
            "iron_clasp_top" => Some(Self::IronClaspTop),
            "iron_clasp_bot" => Some(Self::IronClaspBot),
            "iron_pole_left" => Some(Self::IronPoleLeft),
            "iron_pole_right" => Some(Self::IronPoleRight),
            _ => None,
        }
    }
}

struct ParsedSwitchballPart {
    kind: SwitchballPartKind,
    /// Per-triangle vertex indices + smooth/creased local normals (`[(vi, n_local); 3]`).
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedSwitchballObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedSwitchballPart>,
}

fn parsed_switchball_obj() -> &'static ParsedSwitchballObj {
    static CACHE: OnceLock<ParsedSwitchballObj> = OnceLock::new();
    CACHE.get_or_init(parse_switchball_obj)
}

fn parse_switchball_obj() -> ParsedSwitchballObj {
    let mut positions = Vec::with_capacity(900);
    let mut normals = Vec::with_capacity(1400);
    let mut raw_parts: Vec<(SwitchballPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in SWITCHBALL_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = SwitchballPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware area-weighted smooth normals on the dimpled orb domes so specular
        // highlights & tangent-space dimple relief flow silkily without facet seams.
        let tris = if matches!(kind, SwitchballPartKind::OrbLeft | SwitchballPartKind::OrbRight) {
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
            raw_tris
                .into_iter()
                .map(|tri| {
                    let mut out_tri = [(0usize, Vec3::Z); 3];
                    for k in 0..3 {
                        let (vi, ni) = tri[k];
                        let raw_n = normals[ni];
                        let sm_n = smooth_acc
                            .get(&pos_key(positions[vi]))
                            .copied()
                            .unwrap_or(raw_n)
                            .normalize_or(raw_n);
                        let n_eff = if raw_n.dot(sm_n) > 0.45 { sm_n } else { raw_n };
                        out_tri[k] = (vi, n_eff);
                    }
                    out_tri
                })
                .collect()
        } else {
            raw_tris
                .into_iter()
                .map(|tri| {
                    [
                        (tri[0].0, normals[tri[0].1]),
                        (tri[1].0, normals[tri[1].1]),
                        (tri[2].0, normals[tri[2].1]),
                    ]
                })
                .collect()
        };
        parts.push(ParsedSwitchballPart { kind, tris });
    }

    ParsedSwitchballObj { positions, parts }
}

// =============================================================================
// Original Mesh Color-State & Hemisphere Orientation Preservation
//   Inspects `orig_mesh.parts[0].uvs` + `uv_maps[0]`:
//   - Dual-sided (`u_min < 0.35 && u_max > 0.65`): preserves exact Amber-Red vs
//     Emerald-Teal hemisphere split & aligns the iron clamping belt to the seam!
//   - Single-sided (`mean_u < 0.5` -> Amber-Red, `mean_u >= 0.5` -> Emerald-Teal):
//     maps both hemispheres cleanly to that side's color while keeping unique
//     per-hemisphere hammered dimple layouts.
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct SwitchballLayout {
    left_is_emerald: bool,
    right_is_emerald: bool,
    axis_rot: Mat3,
}

#[inline]
fn normalize_u(u: f32) -> f32 {
    if (-0.01..=1.01).contains(&u) {
        u.clamp(0.0, 1.0)
    } else {
        u.rem_euclid(1.0)
    }
}

fn detect_switchball_layout(orig_mesh: &Mesh, center: Vec3) -> SwitchballLayout {
    let Some(part) = orig_mesh.parts.first() else {
        return SwitchballLayout {
            left_is_emerald: false,
            right_is_emerald: true,
            axis_rot: Mat3::IDENTITY,
        };
    };

    let mut u_min = f32::INFINITY;
    let mut u_max = f32::NEG_INFINITY;
    let mut u_sum = 0.0f32;
    let mut u_cnt = 0usize;
    let mut sum_amber = Vec3::ZERO;
    let mut w_amber = 0.0f32;
    let mut sum_emerald = Vec3::ZERO;
    let mut w_emerald = 0.0f32;

    if let Some(uv_map) = part.uv_maps.first() {
        for (tri, uv_tri) in part.triangles.iter().zip(uv_map.iter()) {
            for k in 0..3 {
                let Some(&uv) = part.uvs.get(uv_tri[k] as usize) else { continue };
                let u = normalize_u(uv[0]);
                u_min = u_min.min(u);
                u_max = u_max.max(u);
                u_sum += u;
                u_cnt += 1;
                if let Some(&v) = orig_mesh.vertices.get(tri[k] as usize) {
                    let rel = Vec3::from(v) - center;
                    // Weight by distance from the u=0.5 seam so pole vertices dominate over equator seam verts.
                    let w = (0.5 - u).abs();
                    if u < 0.5 {
                        sum_amber += rel * w;
                        w_amber += w;
                    } else {
                        sum_emerald += rel * w;
                        w_emerald += w;
                    }
                }
            }
        }
    }

    // Fallback when uv_maps is empty: inspect raw `part.uvs` directly.
    if u_cnt == 0 {
        for &uv in &part.uvs {
            let u = normalize_u(uv[0]);
            u_min = u_min.min(u);
            u_max = u_max.max(u);
            u_sum += u;
            u_cnt += 1;
        }
    }

    if u_cnt == 0 {
        return SwitchballLayout {
            left_is_emerald: false,
            right_is_emerald: true,
            axis_rot: Mat3::IDENTITY,
        };
    }

    if u_min < 0.35 && u_max > 0.65 {
        let split = if w_amber > 1e-4 && w_emerald > 1e-4 {
            (sum_emerald / w_emerald) - (sum_amber / w_amber)
        } else {
            Vec3::X
        };
        if split.length_squared() < 1e-6 {
            return SwitchballLayout {
                left_is_emerald: false,
                right_is_emerald: true,
                axis_rot: Mat3::IDENTITY,
            };
        }
        let ax = split.x.abs();
        let ay = split.y.abs();
        let az = split.z.abs();
        if ax >= ay && ax >= az {
            let amber_left = split.x >= 0.0;
            SwitchballLayout {
                left_is_emerald: !amber_left,
                right_is_emerald: amber_left,
                axis_rot: Mat3::IDENTITY,
            }
        } else if ay >= az {
            let amber_neg_y = split.y >= 0.0;
            SwitchballLayout {
                left_is_emerald: !amber_neg_y,
                right_is_emerald: amber_neg_y,
                // Maps local +X -> +Y while keeping +Z top clasp upright.
                axis_rot: Mat3::from_rotation_z(FRAC_PI_2),
            }
        } else {
            let amber_neg_z = split.z >= 0.0;
            SwitchballLayout {
                left_is_emerald: !amber_neg_z,
                right_is_emerald: amber_neg_z,
                // Maps local +X -> +Z cleanly.
                axis_rot: Mat3::from_rotation_y(-FRAC_PI_2),
            }
        }
    } else {
        let mean_u = u_sum / u_cnt as f32;
        let is_emerald = mean_u >= 0.5;
        SwitchballLayout {
            left_is_emerald: is_emerald,
            right_is_emerald: is_emerald,
            axis_rot: Mat3::IDENTITY,
        }
    }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 Switchball PBR Atlas
//   Region A:   u [0.00..0.50], v [0.00..0.68] — Amber-Red Dimpled Orb (Lambert Disk)
//   Region B:   u [0.50..1.00], v [0.00..0.68] — Emerald-Teal Dimpled Orb (Lambert Disk)
//   Region I1:  u [0.00..0.68], v [0.70..0.83] — Forged Iron Belt (4-fold Quadrant Ping-Pong)
//   Region I2A: u [0.00..0.36], v [0.85..1.00] — Forged Iron Overlap Clasp Face (4 Bolts)
//   Region I2B: u [0.38..0.68], v [0.85..1.00] — Clean Forged Iron Side/End Trim
//   Region I3:  u [0.70..1.00], v [0.70..1.00] — Forged Iron Polar Axle Socket Cap (6 Rivets)
// =============================================================================

#[inline]
fn wrap_angle_delta(mut da: f32) -> f32 {
    if da > PI {
        da -= TAU;
    } else if da < -PI {
        da += TAU;
    }
    da
}

fn compute_switchball_tri_uvs(
    kind: SwitchballPartKind,
    p: [Vec3; 3],
    n: [Vec3; 3],
    layout: SwitchballLayout,
) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let mut out = [[0.0f32; 2]; 3];

    match kind {
        SwitchballPartKind::OrbLeft | SwitchballPartKind::OrbRight => {
            let is_right = kind == SwitchballPartKind::OrbRight;
            let use_emerald = if is_right { layout.right_is_emerald } else { layout.left_is_emerald };
            let single_color = layout.left_is_emerald == layout.right_is_emerald;
            let u_center = if use_emerald { 0.750f32 } else { 0.250f32 };
            const V_CENTER: f32 = 0.340;
            const R_DISK: f32 = 0.236;
            // Rotate right hemisphere dimple pattern in single-color mode so both halves look hand-beaten & unique.
            let (s_rot, c_rot) = if single_color && is_right {
                (112.0f32.to_radians()).sin_cos()
            } else {
                (0.0, 1.0)
            };

            for i in 0..3 {
                let dir = p[i].normalize_or(if is_right { Vec3::X } else { -Vec3::X });
                let denom = (1.0 + dir.x.abs()).sqrt();
                let rx = (if is_right { dir.y } else { -dir.y }) / denom;
                let ry = -dir.z / denom;
                let mut lx = rx * c_rot - ry * s_rot;
                let mut ly = rx * s_rot + ry * c_rot;
                let r = lx.hypot(ly);
                if r > 1.0 {
                    lx /= r;
                    ly /= r;
                }
                out[i] = [u_center + lx * R_DISK, V_CENTER + ly * R_DISK];
            }
        }
        SwitchballPartKind::IronBelt => {
            // Seam-free 4-fold quadrant ping-pong around the YZ equator:
            // su = 0 at horizontal front/back (±Y), su = 1 under top/bottom clasps (±Z).
            let c_ang = c.z.atan2(c.y);
            let q_base = (c_ang / FRAC_PI_2).floor();
            let even = (q_base as i32).rem_euclid(2) == 0;
            for i in 0..3 {
                let da = wrap_angle_delta(p[i].z.atan2(p[i].y) - c_ang);
                let frac = ((c_ang + da) / FRAC_PI_2 - q_base).clamp(0.0, 1.0);
                let su = if even { frac } else { 1.0 - frac };
                let sv = ((p[i].x + 0.118) / 0.236).clamp(0.0, 1.0);
                out[i] = [0.008 + su * 0.664, 0.706 + sv * 0.118];
            }
        }
        SwitchballPartKind::IronClaspTop | SwitchballPartKind::IronClaspBot => {
            let ang_rad = if kind == SwitchballPartKind::IronClaspTop {
                106.0f32.to_radians()
            } else {
                (-78.0f32).to_radians()
            };
            let rad_dir = Vec3::new(0.0, ang_rad.cos(), ang_rad.sin());
            let tan_dir = Vec3::new(0.0, -rad_dir.z, rad_dir.y);
            let is_side_wall = navg.x.abs() > 0.62;
            for i in 0..3 {
                let cu = ((p[i].dot(tan_dir) + 0.228) / 0.456).clamp(0.0, 1.0);
                if is_side_wall {
                    let cr = ((p[i].dot(rad_dir) - 0.890) / 0.118).clamp(0.0, 1.0);
                    out[i] = [0.388 + cu * 0.284, 0.858 + cr * 0.134];
                } else {
                    let cv = ((p[i].x + 0.148) / 0.296).clamp(0.0, 1.0);
                    out[i] = [0.008 + cu * 0.344, 0.858 + cv * 0.134];
                }
            }
        }
        SwitchballPartKind::IronPoleLeft | SwitchballPartKind::IronPoleRight => {
            let is_right = kind == SwitchballPartKind::IronPoleRight;
            const U_C: f32 = 0.850;
            const V_C: f32 = 0.850;
            const R_CAP: f32 = 0.140;
            const FLANGE_R: f32 = 0.395;
            for i in 0..3 {
                let mut ly = (if is_right { p[i].y } else { -p[i].y }) / FLANGE_R;
                let mut lz = -p[i].z / FLANGE_R;
                let r = ly.hypot(lz);
                if r > 1.0 {
                    ly /= r;
                    lz /= r;
                }
                out[i] = [U_C + ly * R_CAP, V_C + lz * R_CAP];
            }
        }
    }

    out
}

// =============================================================================
// Baked 1024×1024 Switchball PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedSwitchballTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("switchball png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("switchball png buf size")];
    let info = reader.next_frame(&mut buf).expect("switchball png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected Switchball PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_switchball_textures() -> &'static BakedSwitchballTextures {
    static CACHE: OnceLock<BakedSwitchballTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(SWITCHBALL_ALBEDO_PNG)])
            .expect("switchball albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(SWITCHBALL_PBR_PNG)])
            .expect("switchball pbr atlas");
        BakedSwitchballTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 PBR material slot
/// for all standalone mechanical Switchballs in a scene.
pub(super) fn get_or_register_switchball_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == SWITCHBALL_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_switchball_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: SWITCHBALL_ALBEDO_TEX_PATH.into(),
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
        path: SWITCHBALL_PBR_TEX_PATH.into(),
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
            emissive_boost: 1.65,
            normal_strength: 1.25,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Returns `true` when `mesh` is a standalone `objets/switchball` mechanical puzzle orb
/// (`1` part, `<= 96` triangles, compact spherical bounds `0.2..2.5 m`).
pub(super) fn is_standalone_switchball(mesh: &Mesh, layer0_path: &str) -> bool {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let is_ball_tex = norm == "objets/switchball.gf"
        || norm == "objets/switchball.tga"
        || norm.ends_with("/objets/switchball.gf")
        || norm.ends_with("/objets/switchball.tga");
    if !is_ball_tex || mesh.parts.len() != 1 {
        return false;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.is_empty() || tris.len() > 96 {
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
    let min_dim = sz.min_element();
    let max_dim = sz.max_element();
    min_dim > 0.2 && max_dim < 2.5 && (max_dim / min_dim) < 1.8
}

/// Appends the upgraded 3D Sculta Switchball vertices fitted cleanly to the original
/// orb's local `(lo, hi)` bounding box transformed by `inst_mat`, preserving single- or
/// dual-color state from `orig_mesh.parts[0].uvs`, and returns
/// `(modern_vertex_range, modern_material_slot)`.
pub(super) fn append_switchball_modern_geometry(
    scene: &mut LevelSceneData,
    orig_mesh: &Mesh,
    inst_mat: Mat4,
    lit_color: [f32; 4],
) -> (std::ops::Range<u32>, usize) {
    let mat_slot = get_or_register_switchball_material(scene);
    let parsed = parsed_switchball_obj();

    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &orig_mesh.parts {
        for tri in &p.triangles {
            for &vi in tri {
                if let Some(&v) = orig_mesh.vertices.get(vi as usize) {
                    let pt = Vec3::from(v);
                    lo = lo.min(pt);
                    hi = hi.max(pt);
                }
            }
        }
    }
    if !lo.is_finite() {
        for &v in &orig_mesh.vertices {
            let p = Vec3::from(v);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    let center = (lo + hi) * 0.5;
    let half = ((hi - lo) * 0.5).max(Vec3::splat(0.05));
    let layout = detect_switchball_layout(orig_mesh, center);
    let fit = inst_mat
        * Mat4::from_translation(center)
        * Mat4::from_scale(half)
        * Mat4::from_mat3(layout.axis_rot);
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
            let uvs = compute_switchball_tri_uvs(part.kind, p_local, n_local, layout);

            for k in order {
                let lp = p_local[k];
                let wp = fit.transform_point3(lp);
                let wn = (nmat * n_local[k]).normalize_or(Vec3::Z);

                // Subtle physical crevice AO grounding the forged iron belt, clasps, and polar
                // axle socket bores into the hammered orb.
                let ao = match part.kind {
                    SwitchballPartKind::OrbLeft | SwitchballPartKind::OrbRight => {
                        let belt_t = ((lp.x.abs() - 0.10) / 0.09).clamp(0.0, 1.0);
                        let pole_r = lp.y.hypot(lp.z);
                        let pole_t = if lp.x.abs() > 0.78 {
                            ((pole_r - 0.34) / 0.12).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        0.76 + 0.24 * belt_t.min(pole_t)
                    }
                    SwitchballPartKind::IronPoleLeft | SwitchballPartKind::IronPoleRight => {
                        let r_yz = lp.y.hypot(lp.z);
                        if r_yz < 0.102 && lp.x.abs() < 0.992 {
                            0.42
                        } else if (0.205..0.245).contains(&r_yz) && lp.x.abs() < 0.945 {
                            0.84
                        } else {
                            1.0
                        }
                    }
                    _ => {
                        let outward = lp.normalize_or_zero().dot(n_local[k]);
                        if outward < -0.35 { 0.72 } else { 1.0 }
                    }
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

    fn mock_switchball_mesh(uvs_per_vert: &[[f32; 2]]) -> Mesh {
        // Minimal 6-vertex octahedron matching orig_mesh_1.obj bounds (0.54 x 0.51 x 0.51 m).
        let vertices = vec![
            [-0.270, 0.0, 0.0],
            [0.270, 0.0, 0.0],
            [0.0, -0.254, 0.0],
            [0.0, 0.254, 0.0],
            [0.0, 0.0, -0.254],
            [0.0, 0.0, 0.254],
        ];
        let triangles = vec![
            [0, 2, 5],
            [0, 5, 3],
            [0, 3, 4],
            [0, 4, 2],
            [1, 5, 2],
            [1, 3, 5],
            [1, 4, 3],
            [1, 2, 4],
        ];
        Mesh {
            at: Ptr::new(FileId::Lvl, 0),
            name: "mock_switchball".into(),
            look_at: 0,
            vertices,
            normals: Vec::new(),
            blend_weights: [None, None, None, None],
            parts: vec![Part {
                material: None,
                triangles: triangles.clone(),
                uv_maps: vec![triangles],
                uvs: uvs_per_vert.to_vec(),
                lightmap: -1,
            }],
            deform: None,
            other_elements: Vec::new(),
        }
    }

    #[test]
    fn sculta_switchball_parses_lean_orb_belt_clasps_and_polar_bosses() {
        let parsed = parsed_switchball_obj();
        assert_eq!(parsed.parts.len(), 7, "expected 7 watertight switchball parts");
        let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
        assert!(
            (1_200..=1_800).contains(&total_tris),
            "expected lean ~1,200–1,800-tri switchball, got {total_tris}"
        );

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &p in &parsed.positions {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        assert!(
            lo.x < -0.95 && hi.x > 0.95 && lo.y < -0.95 && hi.y > 0.95 && lo.z < -0.95 && hi.z > 0.95,
            "expected full normalized [-1..+1]^3 span, got {lo:?}..{hi:?}"
        );
        assert!(
            lo.min_element() > -1.06 && hi.max_element() < 1.06,
            "normalized bounds drifted outside [-1..+1]^3: {lo:?}..{hi:?}"
        );
    }

    #[test]
    fn switchball_atlas_has_amber_emerald_emissive_dimples_and_metallic_iron() {
        let baked = baked_switchball_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let n = ATLAS_SIZE as usize;
        let orb_rows = (n * 68) / 100;
        let iron_start = (n * 70) / 100;

        let mut amber_px = 0usize;
        let mut emerald_px = 0usize;
        let mut orb_emissive_px = 0usize;
        let mut orb_tilted_normals = 0usize;
        for y in 0..orb_rows {
            for x in 0..n {
                let idx = (y * n + x) * 4;
                let (r, g, b, em) = (a[idx], a[idx + 1], a[idx + 2], a[idx + 3]);
                let (nx, ny) = (p[idx] as i32 - 128, p[idx + 1] as i32 - 128);
                if x < n / 2 && r > 120 && r > b + 70 {
                    amber_px += 1;
                }
                if x >= n / 2 && g > 90 && g > r + 40 {
                    emerald_px += 1;
                }
                if em > 35 && em < 150 {
                    orb_emissive_px += 1;
                }
                if nx.abs() > 16 || ny.abs() > 16 {
                    orb_tilted_normals += 1;
                }
            }
        }

        let mut iron_metallic_px = 0usize;
        let mut iron_emissive_px = 0usize;
        let mut iron_rivet_normals = 0usize;
        for y in iron_start..n {
            for x in 0..n {
                let idx = (y * n + x) * 4;
                if a[idx + 3] > 2 {
                    iron_emissive_px += 1;
                }
                if p[idx + 2] > 140 {
                    iron_metallic_px += 1;
                }
                let (nx, ny) = (p[idx] as i32 - 128, p[idx + 1] as i32 - 128);
                if nx.abs() > 28 || ny.abs() > 28 {
                    iron_rivet_normals += 1;
                }
            }
        }

        assert!(amber_px > 90_000, "expected rich Amber-Red orb half, got {amber_px}");
        assert!(emerald_px > 90_000, "expected rich Emerald-Teal orb half, got {emerald_px}");
        assert!(orb_emissive_px > 120_000, "expected muted inner glow across orb halves, got {orb_emissive_px}");
        assert!(orb_tilted_normals > 90_000, "expected deep hammered dimple normals, got {orb_tilted_normals}");
        assert!(iron_metallic_px > 140_000, "expected forged metallic iron band & caps, got {iron_metallic_px}");
        assert_eq!(iron_emissive_px, 0, "forged iron hardware must stay non-emissive");
        assert!(iron_rivet_normals > 8_000, "expected crisp baked rivet & bolt normal domes, got {iron_rivet_normals}");
    }

    #[test]
    fn switchball_guard_and_color_state_detection_preserve_dual_and_single_modes() {
        let dual_x = mock_switchball_mesh(&[
            [0.18, 0.5], // -X amber
            [0.82, 0.5], // +X emerald
            [0.48, 0.5],
            [0.52, 0.5],
            [0.48, 0.2],
            [0.52, 0.8],
        ]);
        assert!(is_standalone_switchball(&dual_x, "objets/switchball.gf"));
        assert!(is_standalone_switchball(&dual_x, "World\\Objets\\Switchball.TGA"));
        assert!(!is_standalone_switchball(&dual_x, "factory/box.gf"));

        let l_dual_x = detect_switchball_layout(&dual_x, Vec3::ZERO);
        assert!(!l_dual_x.left_is_emerald && l_dual_x.right_is_emerald);
        assert!((l_dual_x.axis_rot * Vec3::X - Vec3::X).length() < 1e-4);

        let dual_y = mock_switchball_mesh(&[
            [0.48, 0.5],
            [0.52, 0.5],
            [0.15, 0.5], // -Y amber
            [0.85, 0.5], // +Y emerald
            [0.48, 0.2],
            [0.52, 0.8],
        ]);
        let l_dual_y = detect_switchball_layout(&dual_y, Vec3::ZERO);
        assert!(!l_dual_y.left_is_emerald && l_dual_y.right_is_emerald);
        assert!((l_dual_y.axis_rot * Vec3::X - Vec3::Y).length() < 1e-4);

        let all_amber = mock_switchball_mesh(&[[0.22, 0.4]; 6]);
        let l_amber = detect_switchball_layout(&all_amber, Vec3::ZERO);
        assert!(!l_amber.left_is_emerald && !l_amber.right_is_emerald);

        let all_emerald = mock_switchball_mesh(&[[0.78, 0.4]; 6]);
        let l_emerald = detect_switchball_layout(&all_emerald, Vec3::ZERO);
        assert!(l_emerald.left_is_emerald && l_emerald.right_is_emerald);
    }

    #[test]
    fn gpu_render_switchball_closeup() {
        use egui_wgpu::wgpu;

        let Some(preview_dir) = std::env::var_os("SWITCHBALL_PREVIEW_DIR").map(std::path::PathBuf::from) else {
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
            label: Some("switchball_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let size = (1024u32, 768u32);
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("switchball_target"),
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
        let ball_bay = data
            .dev_showcase
            .iter()
            .find(|i| i.title == "Switchball")
            .expect("Switchball Dev Playground bay")
            .clone();
        assert_eq!(ball_bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_200..=1_800).contains(&ball_bay.modern_tris) && ball_bay.orig_tris <= 96,
            "unexpected Switchball bay tris: orig={} modern={}",
            ball_bay.orig_tris,
            ball_bay.modern_tris
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | tex={} | orig={} tris -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            ball_bay.bay,
            ball_bay.title,
            ball_bay.internal_name,
            ball_bay.orig_tris,
            ball_bay.modern_tris,
            ball_bay.size.x,
            ball_bay.size.y,
            ball_bay.size.z,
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
            crate::capture::save_png(&device, &queue, &tex, out_file).expect("save switchball preview");
        };

        let c = ball_bay.focus;
        let cam_hero = look_at(c + Vec3::new(-0.36, -0.92, 0.22), c);
        let cam_back = look_at(c + Vec3::new(0.46, 0.84, -0.16), c);

        render_shot(&mut renderer, &mut scene, &cam_hero, true, &preview_dir.join("ingame_switchball_hero.png"));
        render_shot(&mut renderer, &mut scene, &cam_back, true, &preview_dir.join("ingame_switchball_back.png"));
        render_shot(&mut renderer, &mut scene, &cam_hero, false, &preview_dir.join("ingame_switchball_classic.png"));

        for lvl_name in ["menu_20", "Fact_40"] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            assert!(
                lvl_data.textures.iter().any(|t| t.path == SWITCHBALL_ALBEDO_TEX_PATH),
                "{lvl_name} must register the upgraded Switchball PBR texture!"
            );
        }
    }
}
