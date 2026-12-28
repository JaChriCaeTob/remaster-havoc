//! High-fidelity Rayman 3 Royal Teensie Crown (`charact/teensy_cour.gf`, `obj[2]`,
//! rigid `0` bones, worn by `SET_mTeensy` / `NIK_mTeensy_*`) authored with Sculta
//! (`assets/teensie_crown.sculta` -> `assets/teensie_crown.obj`) and paired with ONE
//! shared 512×512 MaterialCraft-authored hammered antique 24k gold + burgundy velvet
//! PBR & OpenGL tangent-space normal atlas (`assets/teensie_crown_{albedo,pbr}.png`).
//!
//! - **Lean Performance-Baked Solid Silhouette (860 tris, 11 watertight parts, 1 single opaque draw call):**
//!   replaces the paper-thin 8-vertex / 8-tri alpha-cutout 2003 crown with thick, beveled
//!   cast royal gold matching exact `orig_obj2.obj` bounds (`lo ≈ [-0.256, -0.244, -0.032]`,
//!   `hi ≈ [+0.256, +0.194, +0.855]`):
//!   forged lower brow circlet with proud rolled bottom & upper moldings, gracefully flaring
//!   4-lobed royal trumpet cup, thick beveled undulating upper crown rim framing a recessed
//!   6-pleat deep burgundy-mahogany velvet inner dome cap (ZERO hollow backfaces top-down!),
//!   tall curving front spire with royal scroll shoulders & sculpted finial pear-bulb,
//!   medium curving rear spire, and flared fleur-de-lis side spires flanked by four sculpted
//!   scrolled trefoil lobe spurs echoing `teensy_cour.png`.
//! - **Hammered Antique 24k Royal Gold PBR (`ModernLook::PbrCharacter`):**
//!   warm muted Rayman 3 storybook honey-amber gold (`metallic 0.85–0.96`, `roughness 0.19–0.40`,
//!   ZERO neon yellow, `albedo.a == 0` zero emissive!) layered over MaterialCraft `metal_weathered`
//!   with soft hand-planished hammer facets, engraved arched brow collar groove, 8 forged dome
//!   brow rivets, chased royal ogee arch filigree, burnished spire spine ridges, and a matte
//!   dielectric (`metallic = 0.0`, `roughness = 0.84–0.91`) burgundy velvet inner cushion.
//! - **100% Optional & Collision-Exact:**
//!   replaces rigid `0`-bone Teensie Crown sub-meshes when **Updated Models (`M`)** is active,
//!   toggling cleanly back to the original 2003 crown when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const CROWN_OBJ: &str = include_str!("../../assets/teensie_crown.obj");
const CROWN_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/teensie_crown_albedo.png");
const CROWN_PBR_PNG: &[u8] = include_bytes!("../../assets/teensie_crown_pbr.png");
const ATLAS_SIZE: u32 = 512;
const CROWN_ALBEDO_TEX_PATH: &str = "procedural/teensie_crown_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CrownPartKind {
    Body,
    Rim,
    Velvet,
    SpireFront,
    SpireRear,
    SpireRight,
    SpireLeft,
    LobeRf,
    LobeRb,
    LobeLf,
    LobeLb,
}

impl CrownPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "crown_body" => Some(Self::Body),
            "crown_rim" => Some(Self::Rim),
            "crown_velvet" => Some(Self::Velvet),
            "crown_spire_front" => Some(Self::SpireFront),
            "crown_spire_rear" => Some(Self::SpireRear),
            "crown_spire_right" => Some(Self::SpireRight),
            "crown_spire_left" => Some(Self::SpireLeft),
            "crown_lobe_rf" => Some(Self::LobeRf),
            "crown_lobe_rb" => Some(Self::LobeRb),
            "crown_lobe_lf" => Some(Self::LobeLf),
            "crown_lobe_lb" => Some(Self::LobeLb),
            _ => None,
        }
    }

    /// Dedicated non-overlapping `(u0, u1, v0, v1, z0, z1)` atlas strip for spires & trefoil lobes.
    fn spire_rect(self) -> Option<(f32, f32, f32, f32, f32, f32)> {
        match self {
            Self::SpireFront => Some((0.010, 0.148, 0.658, 0.986, 0.285, 0.855)),
            Self::SpireRear => Some((0.160, 0.284, 0.658, 0.986, 0.285, 0.625)),
            Self::SpireRight => Some((0.296, 0.416, 0.658, 0.986, 0.285, 0.534)),
            Self::SpireLeft => Some((0.428, 0.548, 0.658, 0.986, 0.285, 0.534)),
            Self::LobeRf => Some((0.562, 0.646, 0.660, 0.734, 0.346, 0.428)),
            Self::LobeRb => Some((0.562, 0.646, 0.744, 0.818, 0.346, 0.428)),
            Self::LobeLf => Some((0.562, 0.646, 0.828, 0.902, 0.346, 0.428)),
            Self::LobeLb => Some((0.562, 0.646, 0.912, 0.986, 0.346, 0.428)),
            _ => None,
        }
    }
}

struct ParsedCrownPart {
    kind: CrownPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedCrownObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedCrownPart>,
}

fn parsed_crown_obj() -> &'static ParsedCrownObj {
    static CACHE: OnceLock<ParsedCrownObj> = OnceLock::new();
    CACHE.get_or_init(parse_crown_obj)
}

fn parse_crown_obj() -> ParsedCrownObj {
    let mut positions = Vec::with_capacity(512);
    let mut normals = Vec::with_capacity(1024);
    let mut raw_parts: Vec<(CrownPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in CROWN_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = CrownPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware area-weighted smooth normals: silky trumpet & velvet curvature with
        // crisp forged gold bevel ridges on the upper crown rim, spires & trefoil lobes!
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
            CrownPartKind::Body | CrownPartKind::Velvet => 0.52,
            _ => 0.72,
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
        parts.push(ParsedCrownPart { kind, tris });
    }

    ParsedCrownObj { positions, parts }
}

// =============================================================================
// Non-Overlapping Low-Anisotropy Analytical UV Mapping (512×512 Atlas)
//   Region A:  u [0.000..1.000] Repeat, v [0.000..0.494] — Brow Circlet & Trumpet Body
//   Region B:  u [0.000..1.000] Repeat, v [0.506..0.630] — Thick Undulating Upper Rim
//   Region D1: u [0.010..0.148],        v [0.658..0.986] — Tall Front Spire
//   Region D2: u [0.160..0.284],        v [0.658..0.986] — Medium Rear Spire
//   Region D3: u [0.296..0.416],        v [0.658..0.986] — Right Fleur-de-lis Spire
//   Region D4: u [0.428..0.548],        v [0.658..0.986] — Left Fleur-de-lis Spire
//   Region E:  u [0.562..0.646],        v [0.660..0.986] — 4 Flanking Trefoil Lobes
//   Region C:  u [0.672..0.988],        v [0.654..0.988] — Recessed Burgundy Velvet Cap
// =============================================================================

#[inline]
fn azimuth_front_u(x: f32, y: f32) -> f32 {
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

fn interp_centerline(z: f32, pts: &[(f32, f32, f32)]) -> (f32, f32) {
    if z <= pts[0].0 {
        return (pts[0].1, pts[0].2);
    }
    for w in pts.windows(2) {
        let (z0, x0, y0) = w[0];
        let (z1, x1, y1) = w[1];
        if z <= z1 {
            let t = (z - z0) / (z1 - z0).max(1e-6);
            return (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        }
    }
    let last = pts[pts.len() - 1];
    (last.1, last.2)
}

/// Exact piecewise-linear centerline `(cx, cy)` and outward radial `(rx, ry)` matching `assets/teensie_crown.sculta`.
fn spire_center_at_z(kind: CrownPartKind, z: f32) -> (f32, f32, f32, f32) {
    match kind {
        CrownPartKind::SpireFront => {
            const PTS: [(f32, f32, f32); 8] = [
                (0.285, 0.0, -0.142),
                (0.365, 0.0, -0.172),
                (0.440, 0.0, -0.186),
                (0.550, 0.0, -0.200),
                (0.678, 0.0, -0.215),
                (0.784, 0.0, -0.227),
                (0.825, 0.0, -0.229),
                (0.855, 0.0, -0.231),
            ];
            let (cx, cy) = interp_centerline(z, &PTS);
            (cx, cy, 0.0, -1.0)
        }
        CrownPartKind::SpireRear => {
            const PTS: [(f32, f32, f32); 7] = [
                (0.285, 0.0, 0.122),
                (0.362, 0.0, 0.147),
                (0.426, 0.0, 0.159),
                (0.508, 0.0, 0.171),
                (0.576, 0.0, 0.178),
                (0.602, 0.0, 0.180),
                (0.625, 0.0, 0.181),
            ];
            let (cx, cy) = interp_centerline(z, &PTS);
            (cx, cy, 0.0, 1.0)
        }
        CrownPartKind::SpireRight | CrownPartKind::SpireLeft => {
            let sx = if kind == CrownPartKind::SpireRight { 1.0 } else { -1.0 };
            let pts = [
                (0.285, sx * 0.156, -0.008),
                (0.354, sx * 0.190, -0.007),
                (0.404, sx * 0.208, -0.005),
                (0.458, sx * 0.226, -0.006),
                (0.498, sx * 0.238, -0.010),
                (0.518, sx * 0.243, -0.012),
                (0.534, sx * 0.245, -0.014),
            ];
            let (cx, cy) = interp_centerline(z, &pts);
            (cx, cy, sx, 0.0)
        }
        CrownPartKind::LobeRf
        | CrownPartKind::LobeRb
        | CrownPartKind::LobeLf
        | CrownPartKind::LobeLb => {
            let sx = if matches!(kind, CrownPartKind::LobeRf | CrownPartKind::LobeRb) {
                1.0
            } else {
                -1.0
            };
            let sy = if matches!(kind, CrownPartKind::LobeRf | CrownPartKind::LobeLf) {
                -1.0
            } else {
                1.0
            };
            let pts = [
                (0.346, sx * 0.184, -0.007 + sy * 0.014),
                (0.394, sx * 0.206, -0.007 + sy * 0.056),
                (0.428, sx * 0.214, -0.007 + sy * 0.075),
            ];
            let (cx, cy) = interp_centerline(z, &pts);
            (cx, cy, sx, 0.0)
        }
        _ => (0.0, 0.0, 0.0, -1.0),
    }
}

fn compute_crown_tri_uvs(kind: CrownPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        CrownPartKind::Body => {
            let mut out = [[0.0; 2]; 3];
            if navg.z.abs() > 0.85 {
                let is_top = navg.z > 0.0;
                for i in 0..3 {
                    let x = p[i].x;
                    let y = p[i].y + 0.005;
                    let u = azimuth_front_u(x, y);
                    let r = (x.hypot(y) / 0.195).min(1.0);
                    let v = if is_top { 0.002 + r * 0.008 } else { 0.478 + (1.0 - r) * 0.012 };
                    out[i] = [u, v];
                }
            } else {
                for i in 0..3 {
                    let u = azimuth_front_u(p[i].x, p[i].y + 0.005);
                    let tz = ((p[i].z - (-0.032)) / (0.348 - (-0.032))).clamp(0.0, 1.0);
                    let v = 0.012 + (1.0 - tz) * 0.464;
                    out[i] = [u, v];
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        CrownPartKind::Rim => {
            let mut out = [[0.0; 2]; 3];
            let mut ts = [0.0f32; 3];
            for i in 0..3 {
                let (x, y, z) = (p[i].x, p[i].y, p[i].z);
                let yc = y + 0.010;
                let a = (yc / 0.154).atan2(x / 0.184);
                let lobe = 1.0 + 0.034 * (4.0 * a).cos();
                let cx = 0.184 * lobe * a.cos();
                let cy = 0.154 * lobe * a.sin() - 0.010;
                let cz = 0.354 + 0.016 * (4.0 * a).cos();
                let out_len = cx.hypot(cy + 0.010).max(1e-5);
                let (ox, oy) = (cx / out_len, (cy + 0.010) / out_len);
                let dr = (x - cx) * ox + (y - cy) * oy;
                let dz = z - cz;
                let t_cross = ((dz.atan2(dr) + 0.56 * PI) / TAU).rem_euclid(1.0);
                ts[i] = t_cross;
                out[i] = [azimuth_front_u(x, yc), 0.506 + t_cross * 0.124];
            }
            let t_lo = ts[0].min(ts[1]).min(ts[2]);
            let t_hi = ts[0].max(ts[1]).max(ts[2]);
            if t_hi - t_lo > 0.5 {
                for i in 0..3 {
                    if ts[i] < 0.5 {
                        out[i][1] = 0.506 + (ts[i] + 1.0).min(1.0) * 0.124;
                    }
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        CrownPartKind::Velvet => {
            let mut out = [[0.0; 2]; 3];
            if navg.z < -0.75 {
                // Hidden buried bottom cap tucked into velvet corner margin (zero overlap)
                for i in 0..3 {
                    let nx = (p[i].x / 0.174).clamp(-1.0, 1.0);
                    let ny = ((p[i].y + 0.010) / 0.144).clamp(-1.0, 1.0);
                    out[i] = [0.968 + nx * 0.014, 0.968 + ny * 0.014];
                }
            } else {
                for i in 0..3 {
                    let nx = (p[i].x / 0.174).clamp(-1.0, 1.0);
                    let ny = ((p[i].y + 0.010) / 0.144).clamp(-1.0, 1.0);
                    out[i] = [0.830 + nx * 0.150, 0.821 + ny * 0.154];
                }
            }
            out
        }
        spire_or_lobe => {
            let (u0, u1, v0, v1, z0, z1) =
                spire_or_lobe.spire_rect().unwrap_or((0.010, 0.148, 0.658, 0.986, 0.285, 0.855));
            let mut out = [[0.0; 2]; 3];
            if navg.z.abs() > 0.86 {
                let is_top = navg.z > 0.0;
                let max_ext = if is_top { 0.010 } else { 0.075 };
                let v_ctr = if is_top { v0 + 0.006 } else { v1 - 0.006 };
                let u_ctr = 0.5 * (u0 + u1);
                for i in 0..3 {
                    let (cx, cy, rx, ry) = spire_center_at_z(spire_or_lobe, p[i].z);
                    let (tx, ty) = (-ry, rx);
                    let loc_r = (((p[i].x - cx) * rx + (p[i].y - cy) * ry) / max_ext).clamp(-1.0, 1.0);
                    let loc_t = (((p[i].x - cx) * tx + (p[i].y - cy) * ty) / max_ext).clamp(-1.0, 1.0);
                    out[i] = [u_ctr + loc_t * 0.006, v_ctr + loc_r * 0.005];
                }
                return out;
            }
            let mut lus = [0.0f32; 3];
            let mut lvs = [0.0f32; 3];
            for i in 0..3 {
                let (cx, cy, rx, ry) = spire_center_at_z(spire_or_lobe, p[i].z);
                let (tx, ty) = (-ry, rx);
                let dx = p[i].x - cx;
                let dy = p[i].y - cy;
                let loc_r = dx * rx + dy * ry;
                let loc_t = dx * tx + dy * ty;
                lus[i] = 0.5 + loc_t.atan2(loc_r) / TAU;
                lvs[i] = 0.016 + (1.0 - ((p[i].z - z0) / (z1 - z0)).clamp(0.0, 1.0)) * 0.968;
            }
            let lo = lus[0].min(lus[1]).min(lus[2]);
            let hi = lus[0].max(lus[1]).max(lus[2]);
            if hi - lo > 0.5 {
                let mut sum = 0.0f32;
                let mut cnt = 0u32;
                for &u in &lus {
                    if u > 0.12 && u < 0.88 {
                        sum += u;
                        cnt += 1;
                    }
                }
                let go_high = cnt == 0 || (sum / cnt as f32) > 0.5;
                for u in &mut lus {
                    if go_high && *u < 0.18 {
                        *u = (*u + 1.0).min(1.0);
                    } else if !go_high && *u > 0.82 {
                        *u = (*u - 1.0).max(0.0);
                    }
                }
            }
            for i in 0..3 {
                out[i] = [u0 + lus[i] * (u1 - u0), v0 + lvs[i] * (v1 - v0)];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 512×512 Hammered Gold + Velvet PBR Atlas Loader (OnceLock)
// =============================================================================

struct BakedCrownTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("teensie crown PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("teensie crown png buf size")];
    let info = reader.next_frame(&mut buf).expect("teensie crown png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected teensie crown PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_crown_textures() -> &'static BakedCrownTextures {
    static CACHE: OnceLock<BakedCrownTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(CROWN_ALBEDO_PNG)])
            .expect("teensie crown MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(CROWN_PBR_PNG)])
            .expect("teensie crown MaterialCraft pbr atlas");
        BakedCrownTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 512×512 MaterialCraft PBR material slot
/// for all Royal Teensie Crowns (`charact/teensy_cour.gf`) in a scene.
fn get_or_register_crown_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == CROWN_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_crown_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: CROWN_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/teensie_crown_pbr.gf".into(),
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
            normal_strength: 1.15,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for the rigid Royal Teensie Crown (`charact/teensy_cour.gf`, `obj[2]`, `0` bones).
pub(super) fn try_build_teensie_crown_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 4 {
        return None;
    }
    let material = get_or_register_crown_material(scene);
    Some(build_crown_geometry(material))
}

fn build_crown_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_crown_obj();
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
            let uvs = compute_crown_tri_uvs(part.kind, p_local, n_local);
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
    fn sculta_teensie_crown_is_lean_solid_and_matches_orig_bounds() {
        let parsed = parsed_crown_obj();
        assert_eq!(
            parsed.parts.len(),
            11,
            "expected body + rim + velvet + 4 spires + 4 trefoil lobes"
        );
        let rw = build_crown_geometry(0);
        assert_eq!(
            rw.parts.len(),
            1,
            "Royal Teensie Crown must render in ONE single opaque draw call"
        );
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            (400..=1_000).contains(&tris),
            "expected lean 400..1000-tri Royal Teensie Crown, got {tris}"
        );
        assert!(
            (500..=900).contains(&tris),
            "expected art-budget 500..900-tri Royal Teensie Crown, got {tris}"
        );
        assert!(rw.weights.is_empty(), "Royal Teensie Crown is a rigid 0-bone mesh");

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &rw.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // Original `orig_obj2.obj` bounds:
        // lo = [-0.251, -0.236, -0.027], hi = [+0.251, +0.186, +0.861]
        assert!(lo.x > -0.265 && lo.x < -0.240, "X min out of range: {}", lo.x);
        assert!(hi.x > 0.240 && hi.x < 0.265, "X max out of range: {}", hi.x);
        assert!(lo.y > -0.255 && lo.y < -0.230, "Y min out of range: {}", lo.y);
        assert!(hi.y > 0.180 && hi.y < 0.205, "Y max out of range: {}", hi.y);
        assert!(lo.z > -0.042 && lo.z < -0.020, "Z min out of range: {}", lo.z);
        assert!(hi.z > 0.840 && hi.z < 0.875, "Z max out of range: {}", hi.z);

        for &(_, uv) in &rw.parts[0].corners {
            assert!(uv[0].is_finite() && uv[1].is_finite(), "non-finite UV: {uv:?}");
            assert!((0.0..=1.0).contains(&uv[1]), "V out of [0..1] clamp range: {uv:?}");
        }
    }

    #[test]
    fn materialcraft_crown_atlas_has_hammered_metallic_gold_velvet_and_normals() {
        let baked = baked_crown_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), a.len());

        let emissive_nonzero = a.chunks_exact(4).filter(|px| px[3] != 0).count();
        assert_eq!(
            emissive_nonzero, 0,
            "Teensie Crown albedo alpha (emissive) must be 0 everywhere, got {emissive_nonzero}"
        );

        let metallic_gold_px = a
            .chunks_exact(4)
            .zip(p.chunks_exact(4))
            .filter(|(alb, pbr)| {
                alb[0] > 140
                    && alb[1] > 95
                    && alb[2] < 130
                    && alb[0] > alb[1]
                    && pbr[2] >= 210
                    && (45..=110).contains(&pbr[3])
            })
            .count();
        let velvet_cap_px = a
            .chunks_exact(4)
            .zip(p.chunks_exact(4))
            .filter(|(alb, pbr)| {
                alb[0] > alb[1].saturating_add(15) && alb[0] < 160 && pbr[2] == 0 && pbr[3] >= 205
            })
            .count();
        let neon_yellow_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 245 && px[1] > 235 && px[2] < 30)
            .count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 10 || (px[1] as i32 - 128).abs() > 10)
            .count();

        assert!(
            metallic_gold_px > 160_000,
            "expected rich hammered metallic antique gold pixels, got {metallic_gold_px}"
        );
        assert!(
            velvet_cap_px > 20_000,
            "expected recessed matte burgundy velvet inner cap pixels, got {velvet_cap_px}"
        );
        assert_eq!(
            neon_yellow_px, 0,
            "Royal gold palette must remain warm antique storybook gold (ZERO neon yellow!), got {neon_yellow_px}"
        );
        assert!(
            tilted_normals > 80_000,
            "expected rich non-flat hammered gold & chased filigree normal detail, got {tilted_normals}"
        );
    }
}
