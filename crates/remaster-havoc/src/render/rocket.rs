//! High-fidelity Shock Rocket model (`ALW_Poing` `obj[4]`, `charact/ray_snipe_missile.gf`)
//! authored with Sculta (`assets/shock_rocket.sculta` -> `assets/shock_rocket.obj`)
//! and paired with a single-pass baked 1024×1024 PBR texture + tangent-space normal
//! atlas for maximum GPU & CPU performance.
//!
//! - **Geometry (~1,778 triangles, 8 watertight parts, 1 single opaque draw call):**
//!   keeps the smooth aero-turned fuselage, concave recessed main exhaust bell,
//!   central afterburner plug + 6 stator struts, 3 swept airfoil pylons, and 3
//!   streamlined booster pods with recessed micro-nozzles.
//! - **Baked 1024×1024 PBR Material (`tex0` Albedo+Emissive, `tex1` NormalXY+Metallic+Roughness):**
//!   bakes all mechanical micro-detail — 12 domed collar rivets, 18 pod micro-rivets,
//!   machined panel seams, brushed gunmetal grain, 3 recessed glowing cyan-beveled
//!   armored viewport vents with 6 angled louver slats, 6 alternating cobalt/steel tail
//!   collar segments, 12 overlapping jet-engine turkey-feather nozzle petals, polished
//!   chrome exhaust lips, glowing cyan nose seeker lens, pylon leading-edge spars,
//!   3-spoke micro-flameholders, and blazing concentric HDR afterburner cores.
//! - **Exact 4-Bone CPA Skeletal Rigging:**
//!   the Sculta rocket is authored in its assembled flight pose (`Anim 180` / `Poing.state2`
//!   frame 0) and inverse-transformed per bone `0..=3` against the level's exact
//!   `Anim 180` frame-0 skin matrices, giving rigid zero-bleed 4-bone flight animation
//!   in Modern mode while preserving the authentic 2003 mesh in Classic (`F1`) mode.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::character::Characters;
use r3_data::level::geometry::Wrap;
use r3_data::level::memory::Ptr;

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ROCKET_OBJ: &str = include_str!("../../assets/shock_rocket.obj");
const CUTSCENE_ROCKET_OBJ: &str = include_str!("../../assets/cutscene_rocket.obj");
const ROCKET_ALBEDO_TEX_PATH: &str = "procedural/shock_rocket_albedo.gf";

/// Centerline Z offset of the Shock Rocket in assembled `Anim 180` flight space.
const HULL_CZ: f32 = 0.027;
/// Radial offset of each booster pod centerline from the fuselage centerline.
const POD_RADIUS: f32 = 0.496;
/// Booster pod nose-up tilt in canonical top-pod space (matches `shock_rocket.sculta`).
const POD_TILT_DEG: f32 = 3.5;

/// Baked PBR atlas resolution (1024×1024 = crisp rivets/vents/petals with full mip chain).
const ATLAS_SIZE: u32 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartKind {
    Hull,
    Plug,
    Pod(u8),
    Pylon(u8),
}

impl PartKind {
    fn from_obj_name(name: &str) -> Option<(u8, Self)> {
        match name {
            "b0_hull" => Some((0, Self::Hull)),
            "b0_plug" => Some((0, Self::Plug)),
            "b1_pod" => Some((1, Self::Pod(1))),
            "b1_pylon" => Some((1, Self::Pylon(1))),
            "b2_pod" => Some((2, Self::Pod(2))),
            "b2_pylon" => Some((2, Self::Pylon(2))),
            "b3_pod" => Some((3, Self::Pod(3))),
            "b3_pylon" => Some((3, Self::Pylon(3))),
            _ => None,
        }
    }

    /// Azimuth angle around fuselage +Y matching `shock_rocket.sculta` (`rot(0, deg, 0)`).
    fn pod_angle_deg(bone: u8) -> f32 {
        match bone {
            1 => 122.0,
            2 => -122.0,
            _ => 0.0,
        }
    }
}

struct ParsedPart {
    bone: u8,
    kind: PartKind,
    /// Per-triangle corners: `(v_idx, vn_idx)` into global OBJ vertex/normal arrays.
    tris: Vec<[(usize, usize); 3]>,
}

struct ParsedRocketObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    parts: Vec<ParsedPart>,
}

fn parse_rocket_obj() -> ParsedRocketObj {
    let mut positions = Vec::with_capacity(2048);
    let mut normals = Vec::with_capacity(2048);
    let mut parts: Vec<ParsedPart> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in ROCKET_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            let name = rest.trim();
            if let Some((bone, kind)) = PartKind::from_obj_name(name) {
                parts.push(ParsedPart { bone, kind, tris: Vec::new() });
                current = Some(parts.len() - 1);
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
                parts[pi].tris.push([face_verts[0], face_verts[k], face_verts[k + 1]]);
            }
        }
    }

    ParsedRocketObj { positions, normals, parts }
}

// =============================================================================
// Analytical UV Mapping (exact match with the 1024×1024 baked PBR atlas)
// =============================================================================

#[inline]
fn hull_y_to_v(y: f32) -> f32 {
    let s = ((y + 0.574) / (0.394 + 0.574)).clamp(0.0, 1.0);
    let f = 0.35 * s.sqrt() + 0.65 * s;
    0.008 + 0.484 * f
}

#[inline]
fn hull_v_to_y(v: f32) -> f32 {
    let f = ((v - 0.008) / 0.484).clamp(0.0, 1.0);
    let q = (-0.35 + (0.35 * 0.35 + 4.0 * 0.65 * f).sqrt()) / (2.0 * 0.65);
    -0.574 + q * q * (0.394 + 0.574)
}

#[inline]
fn pod_y_to_v(y: f32) -> f32 {
    let s = ((y + 0.165) / (0.316 + 0.165)).clamp(0.0, 1.0);
    let f = 0.25 * s.sqrt() + 0.75 * s;
    0.508 + 0.234 * f
}

#[inline]
fn pod_v_to_y(v: f32) -> f32 {
    let f = ((v - 0.508) / 0.234).clamp(0.0, 1.0);
    let q = (-0.25 + (0.25 * 0.25 + 4.0 * 0.75 * f).sqrt()) / (2.0 * 0.75);
    -0.165 + q * q * (0.316 + 0.165)
}

/// Transforms an assembled world-space booster pod vertex back into canonical
/// top-pod local coordinates (centerline along Y, nose at `-0.164`, nozzle at `+0.315`).
#[inline]
fn to_canonical_pod(p: Vec3, bone: u8) -> Vec3 {
    let rel = p - Vec3::new(0.0, 0.0, HULL_CZ);
    let ang = -PartKind::pod_angle_deg(bone).to_radians();
    let (sa, ca) = ang.sin_cos();
    // Inverse of Sculta `rot(0, +deg, 0)` (right-handed rotation about +Y):
    let unrot = Vec3::new(rel.x * ca + rel.z * sa, rel.y, -rel.x * sa + rel.z * ca);
    let shifted = unrot - Vec3::new(0.0, 0.0, POD_RADIUS);
    // Inverse of Sculta `rot(+3.5, 0, 0)` (right-handed rotation about +X):
    let tilt = -POD_TILT_DEG.to_radians();
    let (st, ct) = tilt.sin_cos();
    Vec3::new(shifted.x, shifted.y * ct - shifted.z * st, shifted.y * st + shifted.z * ct)
}

/// Transforms an assembled pylon vertex back into canonical top-pylon `(x, y, z)` space.
#[inline]
fn to_canonical_pylon(p: Vec3, bone: u8) -> Vec3 {
    let rel = p - Vec3::new(0.0, 0.0, HULL_CZ);
    let ang = -PartKind::pod_angle_deg(bone).to_radians();
    let (sa, ca) = ang.sin_cos();
    Vec3::new(rel.x * ca + rel.z * sa, rel.y, -rel.x * sa + rel.z * ca)
}

#[inline]
fn azimuth_u(x: f32, z: f32) -> f32 {
    let a = x.atan2(z);
    let u = a / TAU;
    if u < 0.0 { u + 1.0 } else { u }
}

/// Unwraps cylindrical `u` coordinates across the `0.0 <-> 1.0` seam for a single
/// triangle (paired with `Wrap::Repeat` along U so seamless wrapping has zero artifacts).
#[inline]
fn unwrap_tri_u(uvs: &mut [[f32; 2]; 3]) {
    let min_u = uvs[0][0].min(uvs[1][0]).min(uvs[2][0]);
    let max_u = uvs[0][0].max(uvs[1][0]).max(uvs[2][0]);
    if max_u - min_u > 0.5 {
        for uv in uvs.iter_mut() {
            if uv[0] < 0.5 {
                uv[0] += 1.0;
            }
        }
    }
}

/// Computes analytical atlas UVs for one triangle of a Sculta Shock Rocket part.
fn compute_tri_uvs(kind: PartKind, p: [Vec3; 3]) -> [[f32; 2]; 3] {
    let centroid = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    match kind {
        PartKind::Hull => {
            let cz_rel = centroid.z - HULL_CZ;
            let cr = centroid.x.hypot(cz_rel);
            let is_inner_throat = centroid.y > 0.295 && cr < 0.179;
            if is_inner_throat {
                // Region C1: Polar disk centered at (0.125, 0.875), radius 0.112 -> r = 0.182
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let rx = (p[i].x / 0.182).clamp(-1.05, 1.05);
                    let rz = ((p[i].z - HULL_CZ) / 0.182).clamp(-1.05, 1.05);
                    out[i] = [0.125 + rx * 0.112, 0.875 + rz * 0.112];
                }
                out
            } else {
                // Region A: Seamless cylindrical exterior (u in [0..1] Wrap::Repeat, v in [0.008..0.492])
                let mut out = [[0.0; 2]; 3];
                let mut pole_mask = [false; 3];
                let mut ref_u = 0.0f32;
                let mut has_ref = false;
                for i in 0..3 {
                    let dz = p[i].z - HULL_CZ;
                    let r = p[i].x.hypot(dz);
                    if r < 1e-4 {
                        pole_mask[i] = true;
                    } else {
                        let u = azimuth_u(p[i].x, dz);
                        out[i][0] = u;
                        if !has_ref {
                            ref_u = u;
                            has_ref = true;
                        }
                    }
                    out[i][1] = hull_y_to_v(p[i].y);
                }
                for i in 0..3 {
                    if pole_mask[i] {
                        out[i][0] = ref_u;
                    }
                }
                unwrap_tri_u(&mut out);
                out
            }
        }
        PartKind::Plug => {
            // Region D1: Dedicated dark brushed aerospace steel strip (u in [0.51..0.62], v in [0.76..0.99])
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let r = p[i].x.hypot(p[i].z - HULL_CZ);
                let u_t = ((p[i].y - 0.305) / 0.075).clamp(0.0, 1.0);
                let v_t = (r / 0.165).clamp(0.0, 1.0);
                out[i] = [0.515 + u_t * 0.100, 0.770 + v_t * 0.215];
            }
            out
        }
        PartKind::Pod(bone) => {
            let lp = [
                to_canonical_pod(p[0], bone),
                to_canonical_pod(p[1], bone),
                to_canonical_pod(p[2], bone),
            ];
            let lc = (lp[0] + lp[1] + lp[2]) * (1.0 / 3.0);
            let lr = lc.x.hypot(lc.z);
            let is_inner_nozzle = lc.y > 0.265 && lr < 0.058;
            if is_inner_nozzle {
                // Region C2: Polar micro-nozzle disk centered at (0.375, 0.875), radius 0.112 -> r = 0.058
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let rx = (lp[i].x / 0.058).clamp(-1.05, 1.05);
                    let rz = (lp[i].z / 0.058).clamp(-1.05, 1.05);
                    out[i] = [0.375 + rx * 0.112, 0.875 + rz * 0.112];
                }
                out
            } else {
                // Region B: Seamless cylindrical booster pod exterior (u in [0..1], v in [0.508..0.742])
                let mut out = [[0.0; 2]; 3];
                let mut pole_mask = [false; 3];
                let mut ref_u = 0.0f32;
                let mut has_ref = false;
                for i in 0..3 {
                    let r = lp[i].x.hypot(lp[i].z);
                    if r < 1e-4 {
                        pole_mask[i] = true;
                    } else {
                        let u = azimuth_u(lp[i].x, lp[i].z);
                        out[i][0] = u;
                        if !has_ref {
                            ref_u = u;
                            has_ref = true;
                        }
                    }
                    out[i][1] = pod_y_to_v(lp[i].y);
                }
                for i in 0..3 {
                    if pole_mask[i] {
                        out[i][0] = ref_u;
                    }
                }
                unwrap_tri_u(&mut out);
                out
            }
        }
        PartKind::Pylon(bone) => {
            // Region D2: Swept airfoil side projection (u in [0.65..0.98], v in [0.77..0.98])
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let q = to_canonical_pylon(p[i], bone);
                let tu = ((q.y + 0.115) / 0.280).clamp(0.0, 1.0);
                let tv = ((q.z - 0.250) / 0.205).clamp(0.0, 1.0);
                out[i] = [0.650 + tu * 0.330, 0.770 + tv * 0.210];
            }
            out
        }
    }
}

// =============================================================================
// 1024×1024 Baked PBR Texture & Tangent-Space Normal Baker (cached OnceLock)
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn hash2f(x: i32, y: i32) -> f32 {
    let mut n = (x.wrapping_mul(374_761_393)).wrapping_add(y.wrapping_mul(668_265_263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    (n ^ (n >> 16)) as f32 * (1.0 / 4_294_967_295.0)
}

#[inline]
fn value_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2f(ix, iy);
    let b = hash2f(ix + 1, iy);
    let c = hash2f(ix, iy + 1);
    let d = hash2f(ix + 1, iy + 1);
    lerp(lerp(a, b, ux), lerp(c, d, ux), uy)
}

/// Shortest signed angular difference `(a - b)` wrapped to `[-PI, +PI]`.
#[inline]
fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % TAU;
    if d > PI {
        d -= TAU;
    } else if d < -PI {
        d += TAU;
    }
    d
}

/// Signed distance to a 2D rounded rectangle centered at origin with half-extents `(hx, hy)` and corner radius `r`.
#[inline]
fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    let out_d = qx.max(0.0).hypot(qy.max(0.0));
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - r
}

#[derive(Clone, Copy)]
struct BakedSample {
    albedo: [f32; 3],
    emissive: f32,
    metallic: f32,
    roughness: f32,
    height: f32,
    /// Optional analytical tangent-space normal XY override (for true spherical rivet
    /// domes, 50°-angled intake louver blades, and crisp chamfered vent bezels).
    normal_xy: Option<[f32; 2]>,
}

impl BakedSample {
    #[inline]
    fn from_height(albedo: [f32; 3], emissive: f32, metallic: f32, roughness: f32, height: f32) -> Self {
        Self { albedo, emissive, metallic, roughness, height, normal_xy: None }
    }
}

/// Evaluates our procedural Shock Rocket PBR surface & micro-heightfield at atlas UV `(u, v)`.
fn sample_rocket_atlas(u: f32, v: f32) -> BakedSample {
    // Palette anchored faithfully to Rayman 3's weathered industrial Shock Rocket (`charact/ray_snipe_missile.gf`)
    const ORANGE: [f32; 3] = [0.85, 0.38, 0.07];
    const ORANGE_DARK: [f32; 3] = [0.56, 0.20, 0.03];
    const COBALT: [f32; 3] = [0.16, 0.36, 0.80];
    const STEEL: [f32; 3] = [0.54, 0.58, 0.65];
    const CHROME: [f32; 3] = [0.78, 0.82, 0.88];
    const DARK: [f32; 3] = [0.10, 0.12, 0.16];
    const CYAN: [f32; 3] = [0.56, 0.88, 0.96];

    let theta = u * TAU;
    let brush_u = (value_noise(u * 64.0, v * 480.0) - 0.5) * 0.075
        + (value_noise(u * 180.0, v * 160.0) - 0.5) * 0.035;

    // -------------------------------------------------------------------------
    // REGION A: Main Fuselage Exterior (v in [0.00..0.50])
    // -------------------------------------------------------------------------
    if v < 0.50 {
        let y = hull_v_to_y(v);

        // Base material zones along axial Y
        let mut s = if y < -0.5535 {
            // Nose target-seeker cyan optical lens + chrome impact ring + dark sensor bezel
            if y < -0.5670 {
                let ring = smoothstep(0.0005, 0.0014, (y + 0.5698).abs());
                let lens_col = lerp3([0.28, 0.66, 0.82], CYAN, ring);
                BakedSample::from_height(
                    lens_col,
                    0.48 + 0.16 * ring,
                    0.25,
                    0.12,
                    0.35 + 0.10 * (1.0 - ((y + 0.572) / 0.006).clamp(0.0, 1.0)),
                )
            } else if y < -0.5592 {
                let bevel = smoothstep(-0.5670, -0.5655, y) * (1.0 - smoothstep(-0.5608, -0.5592, y));
                BakedSample::from_height(CHROME, 0.0, 0.96, 0.13, 0.22 + 0.30 * bevel)
            } else {
                BakedSample::from_height(DARK, 0.0, 0.80, 0.34, -0.35)
            }
        } else if y < -0.398 {
            // Anodized metallic Cobalt Blue warhead dome with 3 crisp hairline seam lines
            let mut h = brush_u * 0.22;
            let mut col = [
                (COBALT[0] + brush_u * 0.12).clamp(0.0, 1.0),
                (COBALT[1] + brush_u * 0.16).clamp(0.0, 1.0),
                (COBALT[2] + brush_u * 0.08).clamp(0.0, 1.0),
            ];
            for &ang_deg in &[0.0f32, 122.0, -122.0] {
                let da = angle_diff(theta, ang_deg.to_radians()).abs() * 0.24;
                if da < 0.0045 {
                    let g = 1.0 - smoothstep(0.0012, 0.0045, da);
                    h -= 0.22 * g;
                    col = lerp3(col, DARK, 0.55 * g);
                }
            }
            BakedSample::from_height(col, 0.0, 0.78, 0.21, h)
        } else if y < -0.228 {
            // Brushed aerospace Gunmetal Silver-Steel armor collar + 12 true 3D-normal-mapped domed chrome rivets
            let edge_wear = (1.0 - smoothstep(-0.396, -0.382, y)) + smoothstep(-0.242, -0.230, y);
            let mut col = lerp3(STEEL, CHROME, (edge_wear * 0.22).clamp(0.0, 0.3));
            for c in &mut col {
                *c = (*c + brush_u * 0.65).clamp(0.0, 1.0);
            }
            let mut metallic = 0.88;
            let mut roughness = (0.25 - brush_u * 0.35).clamp(0.16, 0.34);
            let mut height = 0.10 + brush_u * 0.35;
            let mut normal_xy = None;

            // 12 radial domed chrome rivets at y = -0.312, angles 15°, 45°, ..., 345°
            let dy = y + 0.312;
            if dy.abs() < 0.032 {
                let step = TAU / 12.0;
                let nearest = ((theta - step * 0.5) / step).round() * step + step * 0.5;
                let dx = angle_diff(theta, nearest) * 0.326;
                let dr = dx.hypot(dy);
                const RIVET_R: f32 = 0.0175;
                if dr < RIVET_R {
                    let rn = dr / RIVET_R;
                    let dome = (1.0 - rn * rn).max(0.0).sqrt();
                    col = lerp3(STEEL, CHROME, 0.52 + 0.48 * dome);
                    metallic = 0.97;
                    roughness = 0.12;
                    height = 0.16 + 0.95 * dome;
                    // True hemispherical 3D dome normal (up to ~65° tilt at the rivet rim!)
                    normal_xy = Some([(dx / RIVET_R) * 0.88, (dy / RIVET_R) * 0.88]);
                } else if dr < RIVET_R + 0.0085 {
                    let moat = 1.0 - smoothstep(RIVET_R, RIVET_R + 0.0085, dr);
                    col = lerp3(col, DARK, 0.68 * moat);
                    height -= 0.35 * moat;
                    let inv_dr = 1.0 / dr.max(1e-5);
                    normal_xy = Some([-(dx * inv_dr) * 0.55 * moat, -(dy * inv_dr) * 0.55 * moat]);
                }
            }
            BakedSample { albedo: col, emissive: 0.0, metallic, roughness, height, normal_xy }
        } else if y < 0.284 {
            // Glossy automotive clearcoat Shock-Rocket Orange fuselage hull
            let mut col = ORANGE;
            let mut emissive = 0.0;
            let mut metallic = 0.08;
            let mut roughness = 0.16;
            let mut height = 0.05;
            let mut normal_xy = None;

            // Mid-rear machined panel groove seam at y = +0.165
            let seam_d = (y - 0.165).abs();
            if seam_d < 0.0075 {
                let g = 1.0 - smoothstep(0.0022, 0.0075, seam_d);
                col = lerp3(col, DARK, 0.85 * g);
                metallic = lerp(metallic, 0.72, g);
                roughness = lerp(roughness, 0.38, g);
                height -= 0.58 * g;
            }

            // 3 Recessed Glowing Cyan-Beveled Armored Viewport Intake Vents (60°, 180°, 300°)
            let vy = y + 0.015;
            if vy.abs() < 0.145 {
                for &ang_deg in &[60.0f32, 180.0, 300.0] {
                    let vx = angle_diff(theta, ang_deg.to_radians()) * 0.312;
                    if vx.abs() < 0.068 {
                        let d_outer = sd_rounded_box(vx, vy, 0.045, 0.116, 0.013);
                        let d_inner = sd_rounded_box(vx, vy, 0.029, 0.098, 0.008);
                        if d_outer < 0.013 {
                            // Analytic outward unit gradient of the rounded-box SDF for crisp 3D bevel walls!
                            let eps = 0.0008;
                            let gx = sd_rounded_box(vx + eps, vy, 0.037, 0.107, 0.010)
                                - sd_rounded_box(vx - eps, vy, 0.037, 0.107, 0.010);
                            let gy = sd_rounded_box(vx, vy + eps, 0.037, 0.107, 0.010)
                                - sd_rounded_box(vx, vy - eps, 0.037, 0.107, 0.010);
                            let glen = gx.hypot(gy).max(1e-6);
                            let (nx_box, ny_box) = (gx / glen, gy / glen);

                            if d_inner < 0.0 {
                                // Deep recessed armored intake cavity + 6 strongly angled 3D metallic louver blades
                                let wall_bevel = smoothstep(-0.009, 0.0, d_inner);
                                col = lerp3([0.03, 0.04, 0.07], [0.16, 0.24, 0.32], wall_bevel * 0.65);
                                metallic = 0.72;
                                roughness = 0.40;
                                height = -0.82 + 0.18 * wall_bevel;
                                // Recessed side walls of the intake housing tilt sharply inward!
                                normal_xy = Some([-nx_box * 0.72 * wall_bevel, -ny_box * 0.72 * wall_bevel]);

                                // 6 sculpted ~52°-angled metallic intake louver blades + deep cast shadows underneath
                                for k in 0..6 {
                                    let sy_c = -0.075 + k as f32 * 0.030;
                                    let dy_s = vy - sy_c;
                                    if dy_s.abs() < 0.0125 && vx.abs() < 0.027 {
                                        let t_slat = (dy_s + 0.0125) / 0.025; // 0 = front lip (-Y), 1 = recessed shadow trough (+Y)
                                        let side_fade = 1.0 - smoothstep(0.0225, 0.027, vx.abs());
                                        if t_slat < 0.72 {
                                            // Tilted metallic louver blade catching bright top/front specular light
                                            let blade_t = t_slat / 0.72;
                                            let lip_glint = 1.0 - smoothstep(0.0, 0.26, blade_t);
                                            let slat_col = lerp3([0.52, 0.60, 0.72], [0.16, 0.20, 0.28], blade_t);
                                            col = lerp3(col, lerp3(slat_col, CHROME, 0.35 * lip_glint), side_fade);
                                            metallic = lerp(metallic, 0.90, side_fade);
                                            roughness = lerp(roughness, 0.20, side_fade);
                                            height = lerp(height, -0.52 + 0.58 * (1.0 - blade_t), side_fade);
                                            // Strong 52° forward-facing blade normal (-Y) + rounded front lip bevel!
                                            let tilt_y = lerp(-0.84, -0.56, blade_t);
                                            let side_x = if vx.abs() > 0.021 { vx.signum() * 0.48 } else { 0.0 };
                                            normal_xy = Some([side_x * side_fade, tilt_y * side_fade]);
                                        } else {
                                            // Deep undercut shadow crevice directly beneath each overhanging louver blade
                                            let under_t = (t_slat - 0.72) / 0.28;
                                            col = lerp3(col, [0.02, 0.03, 0.05], side_fade * 0.92);
                                            metallic = lerp(metallic, 0.55, side_fade);
                                            roughness = lerp(roughness, 0.55, side_fade);
                                            height = lerp(height, -0.88, side_fade);
                                            normal_xy = Some([0.0, lerp(0.75, 0.15, under_t) * side_fade]);
                                        }
                                    }
                                }
                            } else if d_outer < 0.0 {
                                // Raised 3D-chamfered glowing cyan-silver viewport bezel (outer +55° slope, inner -60° drop!)
                                let w_frame = 0.016;
                                let u_f = (-d_outer / w_frame).clamp(0.0, 1.0); // 0 = outer edge, 1 = inner lip
                                let ridge = smoothstep(0.0, 0.32, u_f) * (1.0 - smoothstep(0.68, 1.0, u_f));
                                col = lerp3([0.36, 0.72, 0.88], CYAN, 0.45 + 0.55 * ridge);
                                // Keep bezel emissive crisp but modest so 3D chamfer lighting & specular read clearly!
                                emissive = 0.22 + 0.16 * ridge;
                                metallic = 0.55;
                                roughness = 0.15;
                                height = 0.16 + 0.48 * ridge;
                                let slope = if u_f < 0.34 {
                                    (1.0 - u_f / 0.34) * 0.78
                                } else if u_f > 0.66 {
                                    -((u_f - 0.66) / 0.34) * 0.80
                                } else {
                                    0.0
                                };
                                normal_xy = Some([nx_box * slope, ny_box * slope]);
                            } else {
                                // Recessed orange hull pocket bevel lip sloping inward toward the bezel
                                let halo = 1.0 - smoothstep(0.0, 0.012, d_outer);
                                col = lerp3(col, ORANGE_DARK, 0.62 * halo);
                                height -= 0.24 * halo;
                                normal_xy = Some([-nx_box * 0.62 * halo, -ny_box * 0.62 * halo]);
                            }
                        }
                    }
                }
            }

            // 3 Bolted Gunmetal Pylon Mounting Boss Plates (0°, +122°, -122°)
            let my = y - 0.045;
            if my.abs() < 0.165 {
                for &ang_deg in &[0.0f32, 122.0, -122.0] {
                    let mx = angle_diff(theta, ang_deg.to_radians()) * 0.302;
                    if mx.abs() < 0.062 {
                        let d_boss = sd_rounded_box(mx, my, 0.042, 0.145, 0.018);
                        if d_boss < 0.008 {
                            if d_boss < 0.0 {
                                let bevel = smoothstep(-0.008, 0.0, d_boss);
                                col = lerp3(
                                    [
                                        (STEEL[0] - 0.06 + brush_u * 0.4).clamp(0.0, 1.0),
                                        (STEEL[1] - 0.06 + brush_u * 0.4).clamp(0.0, 1.0),
                                        (STEEL[2] - 0.05 + brush_u * 0.4).clamp(0.0, 1.0),
                                    ],
                                    DARK,
                                    bevel * 0.45,
                                );
                                metallic = 0.86;
                                roughness = 0.27;
                                height = 0.42 * (1.0 - bevel * 0.65);

                                // 4 tiny corner fastener rivets on each pylon mount plate (true spherical dome normals)
                                for &(rx, ry) in &[(-0.027, -0.120), (0.027, -0.120), (-0.027, 0.120), (0.027, 0.120)] {
                                    let rdx = mx - rx;
                                    let rdy = my - ry;
                                    let rr = rdx.hypot(rdy);
                                    if rr < 0.0075 {
                                        let dome = (1.0 - (rr / 0.0075).powi(2)).max(0.0).sqrt();
                                        col = CHROME;
                                        metallic = 0.96;
                                        roughness = 0.13;
                                        height = 0.44 + 0.35 * dome;
                                        normal_xy = Some([(rdx / 0.0075) * 0.85, (rdy / 0.0075) * 0.85]);
                                    }
                                }
                            } else {
                                let ao = 1.0 - smoothstep(0.0, 0.008, d_boss);
                                col = lerp3(col, DARK, 0.55 * ao);
                                height -= 0.18 * ao;
                            }
                        }
                    }
                }
            }

            BakedSample { albedo: col, emissive, metallic, roughness, height, normal_xy }
        } else if y < 0.340 {
            // Alternating Cobalt Blue & Brushed Gunmetal Striped Tail Collar (6 + 6 segments)
            let seg_angle = TAU / 12.0; // 30° per stripe
            let idx = ((theta + seg_angle * 0.5) / seg_angle).floor() as i32;
            let frac = ((theta + seg_angle * 0.5) / seg_angle).fract();
            let edge_d = frac.min(1.0 - frac);
            let is_steel = idx.rem_euclid(2) == 1;
            let seam = 1.0 - smoothstep(0.02, 0.08, edge_d);
            let mut col = if is_steel {
                [
                    (STEEL[0] + brush_u * 0.5).clamp(0.0, 1.0),
                    (STEEL[1] + brush_u * 0.5).clamp(0.0, 1.0),
                    (STEEL[2] + brush_u * 0.5).clamp(0.0, 1.0),
                ]
            } else {
                COBALT
            };
            col = lerp3(col, DARK, 0.72 * seam);
            let metallic = if is_steel { 0.88 } else { 0.78 };
            let roughness = if is_steel { 0.24 } else { 0.22 };
            let height = (if is_steel { 0.26 } else { 0.08 }) - 0.36 * seam;
            BakedSample::from_height(col, 0.0, metallic, roughness, height)
        } else if y < 0.3845 {
            // 12 Overlapping Jet-Engine Turkey-Feather Exhaust Nozzle Petals
            let petal_step = TAU / 12.0;
            let frac = (theta / petal_step).fract();
            let seam = 1.0 - smoothstep(0.03, 0.11, frac.min(1.0 - frac));
            let heat = smoothstep(0.342, 0.384, y);
            let base = lerp3([0.46, 0.51, 0.60], [0.16, 0.19, 0.25], heat);
            let col = lerp3(
                [
                    (base[0] + brush_u * 0.45).clamp(0.0, 1.0),
                    (base[1] + brush_u * 0.45).clamp(0.0, 1.0),
                    (base[2] + brush_u * 0.45).clamp(0.0, 1.0),
                ],
                [0.06, 0.07, 0.10],
                0.78 * seam,
            );
            let petal_step_h = 0.28 * (1.0 - frac) - 0.48 * seam;
            BakedSample::from_height(col, 0.0, 0.86, 0.26 + 0.08 * heat, petal_step_h)
        } else {
            // Mirror-polished chrome exhaust rim lip (y = 0.3845 .. 0.394)
            let lip_edge = smoothstep(0.3845, 0.387, y);
            BakedSample::from_height(lerp3(STEEL, CHROME, lip_edge), 0.0, 0.96, 0.13, 0.34 * lip_edge)
        };

        // Crisp dark mechanical seam grooves separating major fuselage sections
        for &seam_y in &[-0.398f32, -0.228, 0.284, 0.340] {
            let d = (y - seam_y).abs();
            if d < 0.007 {
                let g = 1.0 - smoothstep(0.0020, 0.007, d);
                s.albedo = lerp3(s.albedo, DARK, 0.86 * g);
                s.emissive *= 1.0 - g;
                s.metallic = lerp(s.metallic, 0.72, g);
                s.roughness = lerp(s.roughness, 0.40, g);
                s.height -= 0.62 * g;
                s.normal_xy = None;
            }
        }
        return s;
    }

    // -------------------------------------------------------------------------
    // REGION B: Booster Pod Exterior (v in [0.50..0.75])
    // -------------------------------------------------------------------------
    if v < 0.75 {
        let y = pod_v_to_y(v);
        let mut s = if y < -0.153 {
            // Polished chrome booster nose tip
            BakedSample::from_height(CHROME, 0.0, 0.96, 0.13, 0.35)
        } else if y < 0.022 {
            // Glossy clearcoat Shock-Rocket Orange booster pod nose dome
            BakedSample::from_height(ORANGE, 0.0, 0.08, 0.16, 0.05)
        } else if y < 0.258 {
            // Brushed gunmetal steel booster housing + 6 domed chrome micro-rivets + cooling ribs
            let mut col = [
                (STEEL[0] + brush_u * 0.55).clamp(0.0, 1.0),
                (STEEL[1] + brush_u * 0.55).clamp(0.0, 1.0),
                (STEEL[2] + brush_u * 0.55).clamp(0.0, 1.0),
            ];
            let mut metallic = 0.88;
            let mut roughness = 0.25;
            let mut height = 0.08 + brush_u * 0.3;
            let mut normal_xy = None;

            // Cooling ridge highlight & recessed grooves around y = 0.122..0.150
            if (y - 0.136).abs() < 0.020 {
                let ridge = 1.0 - smoothstep(0.009, 0.014, (y - 0.136).abs());
                let groove = 1.0 - smoothstep(0.0018, 0.0045, ((y - 0.136).abs() - 0.015).abs());
                col = lerp3(col, CHROME, 0.22 * ridge);
                col = lerp3(col, DARK, 0.70 * groove);
                height += 0.28 * ridge - 0.45 * groove;
            }

            // 6 domed chrome micro-rivets at y = +0.048, angles 30°, 90°, ..., 330° (true spherical normals!)
            let dy = y - 0.048;
            if dy.abs() < 0.018 {
                let step = TAU / 6.0;
                let nearest = ((theta - step * 0.5) / step).round() * step + step * 0.5;
                let dx = angle_diff(theta, nearest) * 0.102;
                let dr = dx.hypot(dy);
                const PR_R: f32 = 0.0095;
                if dr < PR_R {
                    let dome = (1.0 - (dr / PR_R).powi(2)).max(0.0).sqrt();
                    col = lerp3(STEEL, CHROME, 0.52 + 0.48 * dome);
                    metallic = 0.97;
                    roughness = 0.12;
                    height = 0.14 + 0.85 * dome;
                    normal_xy = Some([(dx / PR_R) * 0.86, (dy / PR_R) * 0.86]);
                } else if dr < PR_R + 0.005 {
                    let moat = 1.0 - smoothstep(PR_R, PR_R + 0.005, dr);
                    col = lerp3(col, DARK, 0.64 * moat);
                    height -= 0.28 * moat;
                    let inv_dr = 1.0 / dr.max(1e-5);
                    normal_xy = Some([-(dx * inv_dr) * 0.52 * moat, -(dy * inv_dr) * 0.52 * moat]);
                }
            }

            // Dark anodized pylon mounting saddle footprint on pod underside (angle = 180°)
            let sad_x = angle_diff(theta, PI) * 0.100;
            let sad_y = y - 0.068;
            let d_sad = sd_rounded_box(sad_x, sad_y, 0.036, 0.098, 0.012);
            if d_sad < 0.005 {
                let mask = 1.0 - smoothstep(-0.004, 0.005, d_sad);
                col = lerp3(col, [0.22, 0.26, 0.34], 0.72 * mask);
                height += 0.20 * mask;
            }

            BakedSample { albedo: col, emissive: 0.0, metallic, roughness, height, normal_xy }
        } else if y < 0.308 {
            // Heat-blued dark gunmetal booster micro-nozzle bell with 8 subtle petals
            let p_step = TAU / 8.0;
            let frac = (theta / p_step).fract();
            let seam = 1.0 - smoothstep(0.04, 0.12, frac.min(1.0 - frac));
            let col = lerp3([0.20, 0.23, 0.30], [0.06, 0.07, 0.10], 0.72 * seam);
            BakedSample::from_height(col, 0.0, 0.84, 0.30, 0.18 * (1.0 - frac) - 0.36 * seam)
        } else {
            // Gleaming chrome micro-nozzle rim lip
            BakedSample::from_height(CHROME, 0.0, 0.96, 0.14, 0.30)
        };

        for &seam_y in &[-0.153f32, 0.022, 0.258] {
            let d = (y - seam_y).abs();
            if d < 0.0055 {
                let g = 1.0 - smoothstep(0.0015, 0.0055, d);
                s.albedo = lerp3(s.albedo, DARK, 0.85 * g);
                s.height -= 0.55 * g;
                s.normal_xy = None;
            }
        }
        return s;
    }

    // -------------------------------------------------------------------------
    // REGION C1: Main Rear Exhaust Interior & Concentric HDR Afterburner Core
    // (u in [0.00..0.25], v in [0.75..1.00])
    // -------------------------------------------------------------------------
    if u < 0.25 {
        let du = u - 0.125;
        let dv = v - 0.875;
        let r = du.hypot(dv) / 0.112;
        let ang = du.atan2(dv);
        let plasma_var = 0.92 + 0.08 * (ang * 6.0).sin() * (r * 18.0).cos();
        if r < 0.32 {
            // Recessed hot orange glow directly behind central steel exhaust plug
            return BakedSample::from_height([1.00, 0.58, 0.08], 0.78, 0.0, 0.18, 0.0);
        } else if r < 0.58 {
            // Incandescent white-hot inner plasma igniter ring
            let ring_core = smoothstep(0.32, 0.40, r) * (1.0 - smoothstep(0.50, 0.58, r));
            let col = lerp3([1.00, 0.78, 0.22], [1.00, 0.97, 0.74], ring_core);
            return BakedSample::from_height(col, (0.88 + 0.12 * ring_core) * plasma_var, 0.0, 0.10, 0.10 * ring_core);
        } else if r < 0.79 {
            // Blazing golden-orange outer combustion bed
            let edge_fall = 1.0 - smoothstep(0.68, 0.79, r);
            let col = lerp3([0.85, 0.28, 0.02], [1.00, 0.62, 0.09], edge_fall);
            return BakedSample::from_height(col, (0.45 + 0.42 * edge_fall) * plasma_var, 0.0, 0.15, -0.05);
        } else {
            // Heat-blued dark gunmetal concave inner nozzle bell wall + concentric machined rings
            let ember = (1.0 - smoothstep(0.79, 0.92, r)) * 0.45;
            let rib = ((r * 36.0).sin() * 0.5 + 0.5) * 0.18;
            let col = lerp3([0.13, 0.15, 0.21], [0.42, 0.18, 0.05], ember);
            return BakedSample::from_height(col, ember * 0.22, 0.86, 0.28, rib);
        }
    }

    // -------------------------------------------------------------------------
    // REGION C2: Booster Pod Micro-Nozzle Interior + Baked 3-Spoke Flameholder
    // (u in [0.25..0.50], v in [0.75..1.00])
    // -------------------------------------------------------------------------
    if u < 0.50 {
        let du = u - 0.375;
        let dv = v - 0.875;
        let r = du.hypot(dv) / 0.112;
        let ang = du.atan2(dv);

        // Baked 3-spoke dark titanium micro-flameholder struts (0°, 120°, 240°) — zero extra polys!
        let mut on_strut = false;
        let mut strut_bevel = 0.0f32;
        if r > 0.16 && r < 0.95 {
            for &s_deg in &[0.0f32, 120.0, -120.0] {
                let d_perp = angle_diff(ang, s_deg.to_radians()).abs() * r;
                if d_perp < 0.078 {
                    on_strut = true;
                    strut_bevel = 1.0 - smoothstep(0.035, 0.078, d_perp);
                    break;
                }
            }
        }
        if on_strut {
            return BakedSample::from_height(
                lerp3(DARK, [0.34, 0.38, 0.46], 0.45 * strut_bevel),
                0.0,
                0.86,
                0.28,
                0.20 + 0.45 * strut_bevel,
            );
        }
        if r < 0.72 {
            let core_t = 1.0 - smoothstep(0.18, 0.72, r);
            let col = lerp3([1.00, 0.58, 0.08], [1.00, 0.95, 0.64], core_t);
            return BakedSample::from_height(col, 0.76 + 0.22 * core_t, 0.0, 0.12, 0.05 * core_t);
        }
        let ember = (1.0 - smoothstep(0.72, 0.88, r)) * 0.38;
        return BakedSample::from_height(lerp3([0.13, 0.15, 0.21], [0.40, 0.18, 0.05], ember), ember * 0.20, 0.86, 0.28, 0.10);
    }

    // -------------------------------------------------------------------------
    // REGION D1: Central Afterburner Plug Cone & 6 Stator Struts
    // (u in [0.50..0.63], v in [0.75..1.00])
    // -------------------------------------------------------------------------
    if u < 0.63 {
        let tip = smoothstep(0.57, 0.615, u) * (1.0 - smoothstep(0.77, 0.85, v));
        let lathe = ((u * 260.0).sin() * 0.5 + 0.5) * 0.14;
        let col = lerp3([0.22, 0.26, 0.34], [0.64, 0.70, 0.80], tip);
        return BakedSample::from_height(col, 0.0, 0.90, 0.24 - 0.06 * tip, lathe);
    }

    // -------------------------------------------------------------------------
    // REGION D2: Swept Airfoil Pylons (u in [0.63..1.00], v in [0.75..1.00])
    // -------------------------------------------------------------------------
    let py = -0.115 + ((u - 0.650) / 0.330).clamp(0.0, 1.0) * 0.280;
    let pz = 0.250 + ((v - 0.770) / 0.210).clamp(0.0, 1.0) * 0.205;

    // Leading-edge swept steel stiffener spar + root & pod-saddle reinforcement cuffs
    let lead_line = -0.052 + (pz - 0.250) * 0.34;
    let is_lead_spar = py < lead_line;
    let is_cuff = pz < 0.286 || pz > 0.418;
    let spar_seam = 1.0 - smoothstep(0.002, 0.007, (py - lead_line).abs());
    let cuff_seam = (1.0 - smoothstep(0.002, 0.006, (pz - 0.286).abs()))
        .max(1.0 - smoothstep(0.002, 0.006, (pz - 0.418).abs()));

    let mut col = if is_lead_spar || is_cuff {
        [
            (STEEL[0] + brush_u * 0.55).clamp(0.0, 1.0),
            (STEEL[1] + brush_u * 0.55).clamp(0.0, 1.0),
            (STEEL[2] + brush_u * 0.55).clamp(0.0, 1.0),
        ]
    } else {
        [
            (COBALT[0] + brush_u * 0.15).clamp(0.0, 1.0),
            (COBALT[1] + brush_u * 0.18).clamp(0.0, 1.0),
            (COBALT[2] + brush_u * 0.08).clamp(0.0, 1.0),
        ]
    };
    let mut metallic = if is_lead_spar || is_cuff { 0.88 } else { 0.78 };
    let mut roughness = if is_lead_spar || is_cuff { 0.24 } else { 0.22 };
    let mut height = if is_lead_spar || is_cuff { 0.34 } else { 0.08 };
    let mut normal_xy = None;

    // Recessed panel seam along leading-edge spar & mounting cuffs
    let seam = spar_seam.max(cuff_seam);
    if seam > 0.01 {
        col = lerp3(col, DARK, 0.75 * seam);
        height -= 0.45 * seam;
    }

    // 3 tiny chrome rivets running up the brushed-steel leading-edge spar (true spherical dome normals)
    for k in 0..3 {
        let rz = 0.305 + k as f32 * 0.048;
        let ry = -0.075 + (rz - 0.250) * 0.34;
        let rdx = py - ry;
        let rdy = pz - rz;
        let dr = rdx.hypot(rdy);
        if dr < 0.008 {
            let dome = (1.0 - (dr / 0.008).powi(2)).max(0.0).sqrt();
            col = CHROME;
            metallic = 0.96;
            roughness = 0.13;
            height = 0.36 + 0.45 * dome;
            normal_xy = Some([(rdx / 0.008) * 0.84, (rdy / 0.008) * 0.84]);
        }
    }

    BakedSample { albedo: col, emissive: 0.0, metallic, roughness, height, normal_xy }
}

struct BakedRocketTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

/// Bakes our 1024×1024 Shock Rocket Albedo+Emissive & Tangent-Space Normal+Metallic+Roughness
/// texture atlas ONCE per process (subsequent level loads clone the cached mip chain in <1ms).
pub(crate) fn prewarm() {
    let _ = baked_rocket_textures();
    let _ = parsed_cutscene_rocket_obj();
}

fn baked_rocket_textures() -> &'static BakedRocketTextures {
    static CACHE: OnceLock<BakedRocketTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let w = ATLAS_SIZE as usize;
        let h = ATLAS_SIZE as usize;
        let mut albedo_rgba = vec![0u8; w * h * 4];
        let mut pbr_rgba = vec![0u8; w * h * 4];
        let mut heights = vec![0.0f32; w * h];
        let mut analytic_normals: Vec<Option<[f32; 2]>> = vec![None; w * h];

        for py in 0..h {
            let v = (py as f32 + 0.5) / h as f32;
            let row = py * w;
            for px in 0..w {
                let u = (px as f32 + 0.5) / w as f32;
                let mut s = sample_rocket_atlas(u, v);

                // Apply MaterialCraft (`metal_weathered.sbs`) battle scratches, oxidation rust,
                // and subtle forged patina to metallic armor, pods, pylons, nozzles & scuffed paint!
                if s.emissive < 0.16 {
                    let (wu, wv) = if v < 0.50 {
                        (u * 2.0, v * 2.0)
                    } else if v < 0.75 {
                        (u * 1.0, (v - 0.50) * 3.0)
                    } else {
                        (u * 3.0, (v - 0.75) * 4.0)
                    };
                    let [mc_scratch, mc_rust, mc_grime, mc_height] =
                        super::factory_crate::sample_metal_weathering(wu, wv);

                    if s.metallic > 0.55 {
                        // Stronger oxidation near seams, rivet moats, heat-stressed exhaust petals & collars
                        let recess_bias = 0.50 + 0.50 * smoothstep(0.18, -0.25, s.height);
                        let is_cobalt = s.albedo[2] > s.albedo[0] + 0.22;
                        let rust_strength = if is_cobalt { 0.42 } else { 0.72 } * recess_bias;
                        let rust = (smoothstep(0.16, 0.86, mc_rust) * rust_strength).clamp(0.0, 0.78);
                        // Keep scratches crisp & metallic without over-carving dotted normal trenches
                        let scratch_scale = if is_cobalt { 0.62 } else { 1.05 };
                        let scratch = (smoothstep(0.10, 0.85, mc_scratch) * scratch_scale).clamp(0.0, 1.0);

                        // Subtle oily gunmetal soot patina & hammered surface variation
                        let patina_dark = 1.0 - 0.14 * mc_grime;
                        s.albedo = [
                            s.albedo[0] * patina_dark,
                            s.albedo[1] * patina_dark,
                            s.albedo[2] * patina_dark,
                        ];
                        s.roughness = (s.roughness + 0.08 * mc_grime).clamp(0.12, 0.94);
                        s.height += (mc_height - 0.56) * 0.11;

                        // Warm crusty iron-oxide rust patches (matte dielectric oxide!)
                        if rust > 0.01 {
                            let rust_col = lerp3(
                                [0.30, 0.11, 0.04],
                                [0.58, 0.24, 0.08],
                                ((mc_height - 0.45) * 2.5).clamp(0.0, 1.0),
                            );
                            s.albedo = lerp3(s.albedo, rust_col, rust);
                            s.metallic = lerp(s.metallic, 0.16, rust * 0.90);
                            s.roughness = lerp(s.roughness, 0.86, rust * 0.88);
                            s.height += rust * (0.06 + 0.12 * (mc_height - 0.45));
                        }

                        // Crisp gleaming raw-steel battle scratches slashing through patina & rust!
                        if scratch > 0.02 {
                            s.albedo = lerp3(s.albedo, [0.85, 0.89, 0.95], scratch * 0.78);
                            s.metallic = lerp(s.metallic, 0.97, scratch);
                            s.roughness = lerp(s.roughness, 0.12, scratch);
                            s.height -= 0.11 * scratch;
                        }
                    } else if s.metallic < 0.20 {
                        // Battle-worn Shock Rocket orange industrial enamel: subtle paint chips along seams,
                        // soot streaking near the rear exhaust bell & hand-worn roughness variation!
                        let rear_soot = if v < 0.50 {
                            smoothstep(0.36, 0.46, v) * (0.45 + 0.55 * mc_grime)
                        } else if v < 0.75 {
                            smoothstep(0.58, 0.68, v) * (0.35 + 0.65 * mc_grime)
                        } else {
                            0.0
                        };
                        let paint_chip = smoothstep(0.42, 0.88, mc_scratch);
                        if paint_chip > 0.01 {
                            s.albedo = lerp3(s.albedo, [0.56, 0.59, 0.64], paint_chip * 0.58);
                            s.metallic = lerp(s.metallic, 0.82, paint_chip * 0.85);
                            s.roughness = lerp(s.roughness, 0.28, paint_chip);
                            s.height -= 0.10 * paint_chip;
                        }
                        let soot_mix = (rear_soot * 0.48 + mc_grime * 0.14).clamp(0.0, 0.62);
                        s.albedo = lerp3(s.albedo, [0.11, 0.09, 0.08], soot_mix);
                        s.roughness = (s.roughness + 0.12 * mc_grime + 0.24 * rear_soot + 0.05).clamp(0.18, 0.68);
                    }
                }

                let idx = (row + px) * 4;
                albedo_rgba[idx] = (s.albedo[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                albedo_rgba[idx + 1] = (s.albedo[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                albedo_rgba[idx + 2] = (s.albedo[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                albedo_rgba[idx + 3] = (s.emissive.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                pbr_rgba[idx + 2] = (s.metallic.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                pbr_rgba[idx + 3] = (s.roughness.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                heights[row + px] = s.height;
                analytic_normals[row + px] = s.normal_xy;
            }
        }

        // Convert baked micro-heightfield + analytical 3D dome/louver/bevel normals into
        // crisp tangent-space normal map (RG channels of tex1).
        let v_strip_end = (h * 3) / 4;
        const BUMP_STRENGTH: f32 = 7.5;
        for py in 0..h {
            let wrap_x = py < v_strip_end;
            let y_prev = if py == 0 || py == h / 2 || py == v_strip_end { py } else { py - 1 };
            let y_next = if py + 1 == h / 2 || py + 1 == v_strip_end || py + 1 == h { py } else { py + 1 };
            for px in 0..w {
                let n = if let Some([nx, ny]) = analytic_normals[py * w + px] {
                    let len = nx.hypot(ny);
                    let (cx, cy) = if len > 0.90 { (nx * (0.90 / len), ny * (0.90 / len)) } else { (nx, ny) };
                    Vec3::new(cx, cy, (1.0 - cx * cx - cy * cy).max(0.04).sqrt())
                } else {
                    let x_prev = if wrap_x {
                        (px + w - 1) % w
                    } else if px == 0 || px == w / 4 || px == w / 2 || px == (w * 63) / 100 {
                        px
                    } else {
                        px - 1
                    };
                    let x_next = if wrap_x {
                        (px + 1) % w
                    } else if px + 1 == w / 4 || px + 1 == w / 2 || px + 1 == (w * 63) / 100 || px + 1 == w {
                        px
                    } else {
                        px + 1
                    };
                    let dh_du = (heights[py * w + x_next] - heights[py * w + x_prev]) * 0.5 * BUMP_STRENGTH;
                    let dh_dv = (heights[y_next * w + px] - heights[y_prev * w + px]) * 0.5 * BUMP_STRENGTH;
                    Vec3::new(-dh_du, -dh_dv, 1.0).normalize()
                };
                let idx = (py * w + px) * 4;
                pbr_rgba[idx] = ((n.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                pbr_rgba[idx + 1] = ((n.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }

        let td0 = TextureData::from_images(vec![Image { width: ATLAS_SIZE, height: ATLAS_SIZE, rgba: albedo_rgba }])
            .expect("shock rocket albedo atlas");
        let td1 = TextureData::from_images(vec![Image { width: ATLAS_SIZE, height: ATLAS_SIZE, rgba: pbr_rgba }])
            .expect("shock rocket pbr atlas");
        BakedRocketTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the baked 1024×1024 PBR texture pair and single opaque
/// `ModernLook::PbrCharacter` material into `scene`, returning the material slot index.
fn register_rocket_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == ROCKET_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_rocket_textures();

    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: ROCKET_ALBEDO_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: baked.albedo_emissive_mips.clone(),
            // Alpha carries HDR emissive mask, NOT transparency -> force Opaque Early-Z.
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });

    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: "procedural/shock_rocket_pbr.gf".into(),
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
            emissive_boost: 4.5,
            normal_strength: 1.15,
        })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Finds the exact frame-0 flight skin matrices `[skin[0..4]]` for the 4-bone Shock Rocket
/// (`ALW_Poing` `obj[4]`, `Anim 180` / `Poing.state2`) directly from the level's loaded
/// character animations so every part maps bit-for-bit onto the CPA skeleton.
fn find_rocket_flight_skin_f0(mesh_ptr: Ptr, bones: &[Mat4], characters: &Characters) -> Option<[Mat4; 4]> {
    if bones.len() != 4 {
        return None;
    }
    for ch in &characters.characters {
        let Some((obj_slot, entry)) = ch
            .objects
            .iter()
            .enumerate()
            .find_map(|(i, o)| o.filter(|e| e.mesh == mesh_ptr).map(|e| (i as u16, e)))
        else {
            continue;
        };
        let Some(bank) = characters.banks.get(ch.bank) else { continue };
        let mut states: Vec<_> = ch.states.values().collect();
        states.sort_by_key(|s| s.index);
        for st in states {
            let Some(anim) = st.animation else { continue };
            let Ok(pose) = bank.pose(anim as usize, 0.0) else { continue };
            let Some((ci, _)) = pose.channels.iter().enumerate().find(|(_, c)| c.object == Some(obj_slot)) else {
                continue;
            };
            let channel_worlds: Vec<Mat4> = pose.channels.iter().map(|c| Mat4::from_cols_array_2d(&c.world)).collect();
            let object = channel_worlds[ci] * Mat4::from_scale(Vec3::from(entry.scale));
            let mut skin = [object; 4];
            let mut linked = 0usize;
            for &(mesh_channel, bone, link) in &pose.bone_links {
                if mesh_channel == ci && bone < 4 {
                    if let Some(&cw) = channel_worlds.get(link) {
                        skin[bone] = cw * bones[bone];
                        linked += 1;
                    }
                }
            }
            if linked >= 3 {
                return Some(skin);
            }
        }
    }
    None
}

/// Builds the single-draw-call Sculta + baked-PBR `ReworkedCharacterMesh` when `mesh_ptr`
/// is the 4-bone flying Shock Rocket (`charact/ray_snipe_missile.gf`).
///
/// Returns `None` for all other meshes.
pub(super) fn try_build_shock_rocket_rework(
    mesh_ptr: Ptr,
    bones: &[Mat4],
    characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 4 {
        return None;
    }
    let skin_f0 = find_rocket_flight_skin_f0(mesh_ptr, bones, characters)?;
    let material = register_rocket_material(scene);
    let haze_material = super::heat_haze::register_heat_haze_material(
        scene,
        super::heat_haze::ROCKET_IDLE_HEAT_HAZE_LOOK,
        true,
    );
    Some(build_shock_rocket_geometry(material, Some(haze_material), &skin_f0))
}

// =============================================================================
// First-Pickup Cutscene & Gauntlet Shock Rocket (`Rayman` / `Ray_Cine` slots 133..=138)
// Reuses the EXACT same cached 1024×1024 Shock Rocket PBR atlas (zero extra VRAM!).
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CutscenePartKind {
    Lower = 133,
    Upper = 134,
    Core = 135,
    NoseR = 136,
    NoseL = 137,
    Pod = 138,
}

impl CutscenePartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "s133_lower" => Some(Self::Lower),
            "s134_upper" => Some(Self::Upper),
            "s135_core" => Some(Self::Core),
            "s136_nose_r" => Some(Self::NoseR),
            "s137_nose_l" => Some(Self::NoseL),
            "s138_pod" => Some(Self::Pod),
            _ => None,
        }
    }

    fn from_slot(slot: u16) -> Option<Self> {
        match slot {
            133 => Some(Self::Lower),
            134 => Some(Self::Upper),
            135 => Some(Self::Core),
            136 => Some(Self::NoseR),
            137 => Some(Self::NoseL),
            138 => Some(Self::Pod),
            _ => None,
        }
    }
}

struct ParsedCutscenePart {
    kind: CutscenePartKind,
    tris: Vec<[(usize, usize); 3]>,
}

struct ParsedCutsceneObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    parts: Vec<ParsedCutscenePart>,
}

fn parsed_cutscene_rocket_obj() -> &'static ParsedCutsceneObj {
    static CACHE: OnceLock<ParsedCutsceneObj> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut positions = Vec::with_capacity(2200);
        let mut normals = Vec::with_capacity(2200);
        let mut parts: Vec<ParsedCutscenePart> = Vec::new();
        let mut current: Option<usize> = None;

        for raw_line in CUTSCENE_ROCKET_OBJ.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("o ") {
                if let Some(kind) = CutscenePartKind::from_obj_name(rest.trim()) {
                    parts.push(ParsedCutscenePart { kind, tris: Vec::new() });
                    current = Some(parts.len() - 1);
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
                let mut fv = Vec::with_capacity(4);
                for tok in rest.split_whitespace() {
                    let mut segs = tok.split('/');
                    let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    let _vt = segs.next();
                    let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                        fv.push((vi - 1, ni - 1));
                    }
                }
                for k in 1..fv.len().saturating_sub(1) {
                    parts[pi].tris.push([fv[0], fv[k], fv[k + 1]]);
                }
            }
        }
        ParsedCutsceneObj { positions, normals, parts }
    })
}

/// Computes analytical UVs for a triangle of one of the 6 articulated cutscene Shock Rocket
/// pieces, reusing the exact same 1024×1024 Shock Rocket PBR atlas (Regions A/B/C1/C2/D1/D2).
fn compute_cutscene_tri_uvs(kind: CutscenePartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        CutscenePartKind::Lower | CutscenePartKind::Upper | CutscenePartKind::NoseR | CutscenePartKind::NoseL => {
            let cr = c.x.hypot(c.z);
            let radial = Vec3::new(c.x, 0.0, c.z).normalize_or(Vec3::Z);
            // 1. Central rear exhaust plug & 6 stator struts on `s134_upper` -> Region D1 steel
            if kind == CutscenePartKind::Upper && c.y > 0.305 && cr < 0.145 && navg.y > -0.85 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let r = p[i].x.hypot(p[i].z);
                    let u_t = ((p[i].y - 0.305) / 0.075).clamp(0.0, 1.0);
                    let v_t = (r / 0.165).clamp(0.0, 1.0);
                    out[i] = [0.515 + u_t * 0.100, 0.770 + v_t * 0.215];
                }
                return out;
            }
            // 2. Concave rear glowing afterburner chamber (`y > 0.295 && r < 0.179`) -> Region C1
            if matches!(kind, CutscenePartKind::Lower | CutscenePartKind::Upper) && c.y > 0.295 && cr < 0.179 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let rx = (p[i].x / 0.182).clamp(-1.05, 1.05);
                    let rz = (p[i].z / 0.182).clamp(-1.05, 1.05);
                    out[i] = [0.125 + rx * 0.112, 0.875 + rz * 0.112];
                }
                return out;
            }
            // 3. Hollow machined interior cavity walls & flat clamshell split faces -> Region D1 dark aerospace steel
            let is_cut_wall = match kind {
                CutscenePartKind::Lower | CutscenePartKind::Upper => {
                    c.z.abs() < 0.008 && navg.z.abs() > 0.85
                }
                CutscenePartKind::NoseR | CutscenePartKind::NoseL => {
                    c.x.abs() < 0.008 && navg.x.abs() > 0.85
                }
                _ => false,
            };
            let is_front_split_rim = (c.y + 0.228).abs() < 0.008 && navg.y.abs() > 0.85;
            let is_inner_cavity = navg.dot(radial) < -0.25 && c.y < 0.295;
            if is_cut_wall || is_front_split_rim || is_inner_cavity {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let u_t = ((p[i].y + 0.57) / 0.96).clamp(0.0, 1.0);
                    let v_t = ((p[i].z + 0.34) / 0.68).clamp(0.0, 1.0);
                    out[i] = [0.515 + u_t * 0.090, 0.770 + v_t * 0.210];
                }
                return out;
            }
            // 4. Exterior aero-hull surface -> Region A (exact match with flying Shock Rocket!)
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let r = p[i].x.hypot(p[i].z);
                if r < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_u(p[i].x, p[i].z);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
                out[i][1] = hull_y_to_v(p[i].y);
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        CutscenePartKind::Core => {
            // Hydraulic telescopic piston: glowing cyan energy band in center (`|z| < 0.036`),
            // brushed dark aerospace titanium steel shaft & collar rings elsewhere.
            if c.z.abs() < 0.036 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let u = azimuth_u(p[i].x, p[i].y);
                    // Sample the glowing cyan nose-seeker optical lens band (`v ≈ 0.014`)
                    out[i] = [u, 0.013 + ((p[i].z + 0.036) / 0.072).clamp(0.0, 1.0) * 0.008];
                }
                unwrap_tri_u(&mut out);
                out
            } else {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let u_t = ((p[i].z + 0.165) / 0.395).clamp(0.0, 1.0);
                    let v_t = (p[i].x.hypot(p[i].y) / 0.105).clamp(0.0, 1.0);
                    out[i] = [0.515 + u_t * 0.095, 0.770 + v_t * 0.210];
                }
                out
            }
        }
        CutscenePartKind::Pod => {
            // Slot 138 booster pod (centered at z = 0.204, y in [-0.236..+0.233]) + swept pylon below
            let rel = [
                p[0] - Vec3::new(0.0, 0.0, 0.204),
                p[1] - Vec3::new(0.0, 0.0, 0.204),
                p[2] - Vec3::new(0.0, 0.0, 0.204),
            ];
            let rc = (rel[0] + rel[1] + rel[2]) * (1.0 / 3.0);
            let rr = rc.x.hypot(rc.z);
            // Pylon blade sits below pod body (`c.z < 0.115 && |c.x| < 0.032`)
            if c.z < 0.118 && c.x.abs() < 0.035 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let tu = ((p[i].y + 0.155) / 0.275).clamp(0.0, 1.0);
                    let tv = ((p[i].z + 0.020) / 0.195).clamp(0.0, 1.0);
                    out[i] = [0.650 + tu * 0.330, 0.770 + tv * 0.210];
                }
                return out;
            }
            // Concave micro-nozzle interior (`y > 0.185 && r < 0.058`) -> Region C2 (3-spoke flameholder + glowing core!)
            if rc.y > 0.185 && rr < 0.058 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let rx = (rel[i].x / 0.058).clamp(-1.05, 1.05);
                    let rz = (rel[i].z / 0.058).clamp(-1.05, 1.05);
                    out[i] = [0.375 + rx * 0.112, 0.875 + rz * 0.112];
                }
                return out;
            }
            // Exterior booster pod -> Region B (orange nose, chrome tip, 6 micro-rivets, brushed steel, dark nozzle)
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let r = rel[i].x.hypot(rel[i].z);
                if r < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_u(rel[i].x, rel[i].z);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
                // Map slot 138's y in [-0.236..+0.233] onto Region B's canonical [-0.165..+0.316]
                let y_canon = -0.165 + ((rel[i].y + 0.236) / (0.233 + 0.236)).clamp(0.0, 1.0) * (0.316 + 0.165);
                out[i][1] = pod_y_to_v(y_canon);
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
    }
}

/// Identifies a rigid cutscene/gauntlet Shock Rocket piece (`Rayman` / `Ray_Cine` slots 133..=138)
/// and computes its exact assembled-to-local transform from `anim=128 frame=60` so all 4 clamshell
/// halves snap together flush around Rayman's fist with zero seam gap!
fn find_cutscene_rocket_part_and_xform(mesh_ptr: Ptr, characters: &Characters) -> Option<(CutscenePartKind, Mat4)> {
    let mut matched_kind: Option<CutscenePartKind> = None;
    for ch in &characters.characters {
        for (i, entry) in ch.objects.iter().enumerate() {
            if entry.is_some_and(|e| e.mesh == mesh_ptr) {
                if let Some(k) = CutscenePartKind::from_slot(i as u16) {
                    matched_kind = Some(k);
                    break;
                }
            }
        }
        if matched_kind.is_some() {
            break;
        }
    }
    let kind = matched_kind?;
    // `Core` (135) and `Pod` (138) are authored directly in their own exact local coordinates.
    if matches!(kind, CutscenePartKind::Core | CutscenePartKind::Pod) {
        return Some((kind, Mat4::IDENTITY));
    }

    // Derive the exact assembled-to-local transform from Rayman's `anim=128 frame=60` closed pose!
    let slot_u16 = kind as u16;
    for ch in &characters.characters {
        if ch.objects.get(slot_u16 as usize).and_then(|o| *o).is_none_or(|e| e.mesh != mesh_ptr) {
            continue;
        }
        let Some(bank) = characters.banks.get(ch.bank) else { continue };
        let Ok(pose) = bank.pose(128, 60.0) else { continue };
        let ch133 = pose.channels.iter().find(|c| c.object == Some(133)).map(|c| Mat4::from_cols_array_2d(&c.world));
        let ch134 = pose.channels.iter().find(|c| c.object == Some(134)).map(|c| Mat4::from_cols_array_2d(&c.world));
        let ch_me = pose.channels.iter().find(|c| c.object == Some(slot_u16)).map(|c| Mat4::from_cols_array_2d(&c.world));
        if let (Some(m133), Some(m134), Some(m_me)) = (ch133, ch134, ch_me) {
            // Exact midpoint of closed upper & lower clamshell halves defines the assembled centerline!
            let asm_center = (m133.w_axis.truncate() + m134.w_axis.truncate()) * 0.5;
            let m_asm = Mat4::from_translation(asm_center);
            return Some((kind, m_me.inverse() * m_asm));
        }
    }

    // Fallback exact transforms from `fix` `anim=128 frame=60` (e.g. if a cutscene-only bank lacks anim 128)
    let fallback = match kind {
        CutscenePartKind::Lower => Mat4::from_translation(Vec3::new(0.0, 0.0, 0.077)),
        CutscenePartKind::Upper => Mat4::from_translation(Vec3::new(0.0, 0.0, -0.077)),
        CutscenePartKind::NoseR => Mat4::from_rotation_z(PI) * Mat4::from_translation(Vec3::new(-0.328, 0.223, 0.0)),
        CutscenePartKind::NoseL => Mat4::from_rotation_z(PI) * Mat4::from_translation(Vec3::new(0.334, 0.220, 0.0)),
        CutscenePartKind::Core | CutscenePartKind::Pod => Mat4::IDENTITY,
    };
    Some((kind, fallback))
}

/// Builds the single-draw-call Sculta + shared-PBR `ReworkedCharacterMesh` for any of the 6
/// articulated Shock Rocket first-pickup cutscene / gauntlet pieces (`slots 133..=138`).
pub(super) fn try_build_cutscene_rocket_rework(
    mesh_ptr: Ptr,
    bones: &[Mat4],
    characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() {
        return None;
    }
    let (kind, to_local) = find_cutscene_rocket_part_and_xform(mesh_ptr, characters)?;
    let parsed = parsed_cutscene_rocket_obj();
    let part = parsed.parts.iter().find(|p| p.kind == kind)?;
    let material = register_rocket_material(scene);

    let nrm_mat = Mat3::from_mat4(to_local).inverse().transpose();
    let mut vertices = Vec::with_capacity(part.tris.len() * 2);
    let mut normals = Vec::with_capacity(part.tris.len() * 2);
    let mut corners = Vec::with_capacity(part.tris.len() * 3);
    let mut vert_map: std::collections::HashMap<(usize, usize), u32> = std::collections::HashMap::with_capacity(512);

    for &tri in &part.tris {
        let p_asm = [
            parsed.positions[tri[0].0],
            parsed.positions[tri[1].0],
            parsed.positions[tri[2].0],
        ];
        let n_asm = [
            parsed.normals[tri[0].1],
            parsed.normals[tri[1].1],
            parsed.normals[tri[2].1],
        ];
        let uvs = compute_cutscene_tri_uvs(kind, p_asm, n_asm);
        for k in 0..3 {
            let (vi, ni) = tri[k];
            let out_idx = *vert_map.entry((vi, ni)).or_insert_with(|| {
                let idx = vertices.len() as u32;
                vertices.push(to_local.transform_point3(parsed.positions[vi]));
                normals.push((nrm_mat * parsed.normals[ni]).normalize_or(Vec3::Z));
                idx
            });
            corners.push((out_idx, uvs[k]));
        }
    }

    let mut parts = vec![ReworkedCharPart {
        material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners,
        is_liquid_glass: false,
    }];

    // Attach a compact 3D optical heat-haze exhaust shimmer directly behind the rear
    // exhaust bell & plug cone (`s134_upper`, slot 134) so both the first-pickup
    // transformation cutscene and Dev Playground showcase shimmer behind the hot bell.
    if kind == CutscenePartKind::Upper {
        let haze_mat = super::heat_haze::register_heat_haze_material(
            scene,
            super::heat_haze::ROCKET_IDLE_HEAT_HAZE_LOOK,
            true,
        );
        let mut haze_corners = Vec::with_capacity(420);
        super::heat_haze::append_rocket_exhaust_plume(
            &mut vertices,
            &mut normals,
            None,
            &mut haze_corners,
            0,
            [0.0, 0.0],
            0.370,
            1.24,
            0.26,
            14,
            8,
            to_local,
            nrm_mat,
        );
        parts.push(ReworkedCharPart {
            material: haze_mat,
            diffuse: [1.0, 1.0, 1.0, 0.90],
            ambient: [0.0; 4],
            unlit_additive: true,
            corners: haze_corners,
            is_liquid_glass: false,
        });
    }

    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts,
    })
}

/// Core Shock Rocket geometry & exact rigid 4-bone skinning builder, with an optional
/// second refractive Stage-2 `HeatHaze` part rigged behind the main rear exhaust bell
/// (`bone 0`) and all 3 booster pod micro-nozzles (`bones 1..=3`) so optical heat shimmer
/// stays locked to the exhaust in EVERY state (docked on Rayman's hand, aiming, flying,
/// and Dev Playground).
fn build_shock_rocket_geometry(
    material: usize,
    haze_material: Option<usize>,
    skin_f0: &[Mat4; 4],
) -> ReworkedCharacterMesh {
    let parsed = parse_rocket_obj();

    let inv_pos: [Mat4; 4] = std::array::from_fn(|b| skin_f0[b].inverse());
    let inv_nrm: [Mat3; 4] = std::array::from_fn(|b| Mat3::from_mat4(inv_pos[b]).inverse().transpose());

    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris * 3);
    let mut normals = Vec::with_capacity(total_tris * 3);
    let mut weights = Vec::with_capacity(total_tris * 3);
    let mut corners = Vec::with_capacity(total_tris * 3);

    // Deduplicate `(bone, v_idx, vn_idx)` vertices while keeping per-corner analytical UVs
    // exact across azimuth seam unwraps (eliminates duplicate CPU skinning work!).
    let mut vert_map: std::collections::HashMap<(u8, usize, usize), u32> = std::collections::HashMap::with_capacity(2048);

    for part in &parsed.parts {
        let b = part.bone as usize;
        let ip = inv_pos[b];
        let inr = inv_nrm[b];
        for &tri in &part.tris {
            let p_asm = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let uvs = compute_tri_uvs(part.kind, p_asm);
            for k in 0..3 {
                let (vi, ni) = tri[k];
                let out_idx = *vert_map.entry((part.bone, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(ip.transform_point3(parsed.positions[vi]));
                    normals.push((inr * parsed.normals[ni]).normalize_or(Vec3::Z));
                    weights.push(vec![(part.bone, 1.0)]);
                    idx
                });
                corners.push((out_idx, uvs[k]));
            }
        }
    }

    let mut parts = vec![ReworkedCharPart {
        material,
        diffuse: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.0; 4],
        unlit_additive: false,
        corners,
        is_liquid_glass: false,
    }];

    if let Some(haze_mat) = haze_material {
        let mut haze_corners = Vec::with_capacity(1800);
        // 1. Primary rear exhaust bell optical heat-haze plume (rigidly rigged to `bone 0`,
        //    starting snugly inside the concave nozzle lip at `y = +0.375` -> `+1.44`).
        super::heat_haze::append_rocket_exhaust_plume(
            &mut vertices,
            &mut normals,
            Some(&mut weights),
            &mut haze_corners,
            0,
            [0.0, HULL_CZ],
            0.375,
            1.44,
            0.31,
            16,
            10,
            inv_pos[0],
            inv_nrm[0],
        );
        // 2. Three subtle booster-pod micro-nozzle exhaust plumes (rigidly rigged to `bones 1, 2, 3`).
        for bone in 1u8..=3 {
            let pod_to_asm = Mat4::from_translation(Vec3::new(0.0, 0.0, HULL_CZ))
                * Mat4::from_rotation_y(PartKind::pod_angle_deg(bone).to_radians())
                * Mat4::from_translation(Vec3::new(0.0, 0.0, POD_RADIUS))
                * Mat4::from_rotation_x(POD_TILT_DEG.to_radians());
            let pod_xf = inv_pos[bone as usize] * pod_to_asm;
            let pod_nrm = Mat3::from_mat4(pod_xf).inverse().transpose();
            super::heat_haze::append_rocket_exhaust_plume(
                &mut vertices,
                &mut normals,
                Some(&mut weights),
                &mut haze_corners,
                bone,
                [0.0, 0.0],
                0.305,
                0.80,
                0.105,
                10,
                6,
                pod_xf,
                pod_nrm,
            );
        }
        parts.push(ReworkedCharPart {
            material: haze_mat,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: true,
            corners: haze_corners,
            is_liquid_glass: false,
        });
    }

    ReworkedCharacterMesh {
        vertices,
        normals,
        weights,
        parts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_rocket_parses_lean_and_maps_all_four_bones_in_one_draw() {
        let rw = build_shock_rocket_geometry(0, Some(1), &[Mat4::IDENTITY; 4]);

        assert_eq!(rw.parts.len(), 2, "Shock Rocket must batch into 1 opaque PBR body draw + 1 optical heat-haze exhaust draw");
        let tri_count = rw.parts[0].corners.len() / 3;
        assert!((2000..=3000).contains(&tri_count), "expected lean ~2,500-tri rocket, got {tri_count}");
        let haze_tris = rw.parts[1].corners.len() / 3;
        assert!((300..=800).contains(&haze_tris), "expected lean optical heat-haze exhaust plumes, got {haze_tris}");
        assert_eq!(rw.vertices.len(), rw.normals.len());
        assert_eq!(rw.vertices.len(), rw.weights.len());

        // Every bone 0..=3 must have rigid 1.0 weights and unit normals.
        let mut bone_counts = [0usize; 4];
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for i in 0..rw.vertices.len() {
            let ws = &rw.weights[i];
            assert_eq!(ws.len(), 1);
            assert!((ws[0].1 - 1.0).abs() < 1e-6);
            bone_counts[ws[0].0 as usize] += 1;
            assert!((rw.normals[i].length() - 1.0).abs() < 1e-3);
            lo = lo.min(rw.vertices[i]);
            hi = hi.max(rw.vertices[i]);
        }
        for (b, &cnt) in bone_counts.iter().enumerate() {
            assert!(cnt > 100, "bone {b} must be populated, got {cnt} verts");
        }
        // Bounding box matches assembled Rayman 3 Shock Rocket flight proportions + rear exhaust haze plume.
        assert!(lo.x < -0.45 && hi.x > 0.45, "x bounds: {}..{}", lo.x, hi.x);
        assert!(lo.y < -0.54 && hi.y > 1.35, "y bounds: {}..{}", lo.y, hi.y);
        assert!(lo.z < -0.30 && hi.z > 0.58, "z bounds: {}..{}", lo.z, hi.z);
    }

    #[test]
    fn baked_atlas_contains_emissive_cores_metallic_collar_and_varied_normals() {
        let baked = baked_rocket_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let emissive_px = a.chunks_exact(4).filter(|px| px[3] > 180).count();
        let metallic_px = p.chunks_exact(4).filter(|px| px[2] > 180).count();
        let dielectric_px = p.chunks_exact(4).filter(|px| px[2] < 40).count();
        let tilted_normal_px = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 12 || (px[1] as i32 - 128).abs() > 12)
            .count();

        assert!(emissive_px > 4_000, "expected glowing thruster cores & cyan bezels, got {emissive_px}");
        assert!(metallic_px > 100_000, "expected brushed steel & cobalt metallic zones, got {metallic_px}");
        assert!(dielectric_px > 100_000, "expected glossy clearcoat orange hull, got {dielectric_px}");
        assert!(tilted_normal_px > 20_000, "expected rich baked tangent-space normal detail, got {tilted_normal_px}");
    }

    #[test]
    fn hull_and_pod_v_curves_invert_accurately() {
        for i in 0..=40 {
            let y = -0.574 + (i as f32 / 40.0) * (0.394 + 0.574);
            let y2 = hull_v_to_y(hull_y_to_v(y));
            assert!((y - y2).abs() < 1e-4, "hull y={y} -> {y2}");
        }
        for i in 0..=40 {
            let y = -0.165 + (i as f32 / 40.0) * (0.316 + 0.165);
            let y2 = pod_v_to_y(pod_y_to_v(y));
            assert!((y - y2).abs() < 1e-4, "pod y={y} -> {y2}");
        }
    }

    #[test]
    fn wood10_shock_rocket_rigs_cleanly_across_all_anim180_frames() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let level = r3_data::level::Level::load(&dir, "wood_10").expect("load wood_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("static geo");
        let chars = r3_data::level::character::Characters::read(&level).expect("characters");
        let modern = crate::modern::ModernMaterials::default();
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let mut scene = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        let poing_state2 = chars
            .characters
            .iter()
            .find(|c| {
                level
                    .scene
                    .nodes
                    .get(c.node)
                    .and_then(|n| n.character.as_ref())
                    .and_then(|ch| ch.family.as_deref())
                    .is_some_and(|f| f.eq_ignore_ascii_case("poing"))
            })
            .and_then(|c| c.states.values().find(|s| s.index == 2).map(|s| s.at))
            .expect("Poing.state2");
        let cs = super::super::characters::CharacterSceneData::build(&level, chars, &mut scene, &modern, &mut |_| dummy());

        let mut rt = cs.start();
        let poing_idx = rt
            .iter()
            .position(|r| {
                level
                    .scene
                    .nodes
                    .get(r.node())
                    .and_then(|n| n.character.as_ref())
                    .and_then(|c| c.family.as_deref())
                    .is_some_and(|f| f.eq_ignore_ascii_case("poing"))
            })
            .expect("ALW_Poing in wood_10");

        for r in &mut rt {
            r.set_hidden();
        }
        rt[poing_idx].set(
            Some(poing_state2),
            0.0,
            Mat4::IDENTITY,
            true,
            None,
            &[],
            None,
            None,
            None,
            None,
            None,
            None,
        );

        let (v_modern, d_modern) = cs.pose(&rt, Vec3::new(0.0, 3.0, 0.5), Vec3::Z, true, 0.0);
        let (v_classic, d_classic) = cs.pose(&rt, Vec3::new(0.0, 3.0, 0.5), Vec3::Z, false, 0.0);

        assert_eq!(d_modern.len(), 2, "Modern Shock Rocket must draw in 1 opaque PBR body draw + 1 optical heat-haze exhaust draw");
        assert_eq!(d_modern[0].vertices.len() / 3, 2500, "Modern Shock Rocket body must emit all 2,500 triangulated Sculta faces");
        let mat = &scene.materials[d_modern[0].material];
        assert_eq!(mat.layers.len(), 2);
        assert!(mat.pbr_character().is_some());
        assert_eq!(scene.textures[mat.layers[0].texture].data.alpha, AlphaUse::None);
        assert_eq!(super::super::level::blend_of(mat, &scene.textures, true), super::super::Blend::Opaque);
        let haze_mat = &scene.materials[d_modern[1].material];
        assert!(
            matches!(haze_mat.modern, Some(ModernLook::HeatHaze(h)) if h.mode == 1),
            "Shock Rocket exhaust shimmer draw must use HeatHaze mode 1"
        );
        assert_eq!(v_classic.len() / 3, 360, "Classic 2003 Shock Rocket must stay on original 360-tri mesh");
        assert_eq!(d_classic.len(), 1);

        // Verify all 11 animation frames pose with tight flight bounding box (zero flying pods!)
        for f in 0..11 {
            rt[poing_idx].set(
                Some(poing_state2),
                f as f32,
                Mat4::IDENTITY,
                true,
                None,
                &[],
                None,
                None,
                None,
                None,
                None,
                None,
            );
            let (vf, df) = cs.pose(&rt, Vec3::new(0.0, 3.0, 0.5), Vec3::Z, true, 0.0);
            assert_eq!(df.len(), 2);
            assert_eq!(vf.len(), v_modern.len());
            let mut body_lo = Vec3::splat(f32::INFINITY);
            let mut body_hi = Vec3::splat(f32::NEG_INFINITY);
            for v in &vf[df[0].vertices.start as usize..df[0].vertices.end as usize] {
                let p = Vec3::from(v.position);
                body_lo = body_lo.min(p);
                body_hi = body_hi.max(p);
            }
            assert!(body_lo.x > -0.75 && body_hi.x < 0.75, "frame {f} detached X: {}..{}", body_lo.x, body_hi.x);
            assert!(body_lo.y > -0.75 && body_hi.y < 0.65, "frame {f} detached Y: {}..{}", body_lo.y, body_hi.y);
            assert!(body_lo.z > -0.55 && body_hi.z < 0.85, "frame {f} detached Z: {}..{}", body_lo.z, body_hi.z);
            let mut haze_hi_y = f32::NEG_INFINITY;
            for v in &vf[df[1].vertices.start as usize..df[1].vertices.end as usize] {
                haze_hi_y = haze_hi_y.max(v.position[1]);
            }
            assert!(haze_hi_y > 1.10 && haze_hi_y < 1.85, "frame {f} exhaust heat-haze must trail aft behind nozzle (hi_y={haze_hi_y})");
        }
    }

    #[test]
    fn gpu_render_shock_rocket_in_wood10() {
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
            label: Some("shock_rocket_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("ROCKET_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shock_rocket_target"),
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
                images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let level = r3_data::level::Level::load(&dir, "wood_10").expect("load wood_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("static geo");
        let chars = r3_data::level::character::Characters::read(&level).expect("characters");
        let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).expect("sectors");
        let poing_state2 = chars
            .characters
            .iter()
            .find(|c| {
                level
                    .scene
                    .nodes
                    .get(c.node)
                    .and_then(|n| n.character.as_ref())
                    .and_then(|ch| ch.family.as_deref())
                    .is_some_and(|f| f.eq_ignore_ascii_case("poing"))
            })
            .and_then(|c| c.states.values().find(|s| s.index == 2).map(|s| s.at))
            .expect("Poing.state2");

        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
        data.environment = super::super::environment::Environment::new(&sectors);
        let mut char_data = super::super::characters::CharacterSceneData::build(&level, chars, &mut data, &modern, &mut lookup);
        char_data.set_lighting(super::super::lighting::Lighting::new(&sectors));
        data.characters = char_data;

        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        // Place ALW_Poing hovering in bright Clearleaf Forest daylight near Rayman's spawn.
        let rocket_pos = Vec3::new(-4.0, -56.0, 12.0);
        let poing_idx = scene
            .test_characters_mut()
            .iter()
            .position(|r| {
                level
                    .scene
                    .nodes
                    .get(r.node())
                    .and_then(|n| n.character.as_ref())
                    .and_then(|c| c.family.as_deref())
                    .is_some_and(|f| f.eq_ignore_ascii_case("poing"))
            })
            .expect("ALW_Poing runtime");
        for r in scene.test_characters_mut().iter_mut() {
            r.set_hidden();
        }
        scene.test_characters_mut()[poing_idx].set(
            Some(poing_state2),
            0.0,
            Mat4::from_translation(rocket_pos),
            true,
            Some((Vec3::splat(0.32), Vec3::new(0.35, -0.45, 0.82).normalize(), Vec3::new(1.0, 0.96, 0.88))),
            &[],
            None,
            None,
            None,
            None,
            None,
            None,
        );

        let look_cam = |offset: Vec3| -> super::super::FlyCamera {
            let eye = rocket_pos + offset;
            let dir = (rocket_pos + Vec3::new(0.0, -0.05, 0.08) - eye).normalize();
            let yaw = dir.y.atan2(dir.x);
            let pitch = dir.z.clamp(-0.99, 0.99).asin();
            super::super::FlyCamera::new(eye, yaw, pitch)
        };

        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           cam: &super::super::FlyCamera,
                           is_modern: bool,
                           out_file: Option<&std::path::Path>| {
            scene.set_modern(&device, &queue, renderer, is_modern);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [1.5, if is_modern { 1.0 } else { 0.0 }, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.18, 0.34, 0.56, 1.0],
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
            if let Some(path) = out_file {
                crate::capture::save_png(&device, &queue, &tex, path).expect("save rocket preview png");
            }
        };

        // Rear 3/4 chase camera (player's primary flight view!)
        let cam_rear = look_cam(Vec3::new(0.75, 1.45, 0.42));
        // Front 3/4 hero camera
        let cam_front = look_cam(Vec3::new(1.15, -1.25, 0.48));
        // Pure side profile camera
        let cam_side = look_cam(Vec3::new(1.65, -0.05, 0.14));

        // Macro close-up right over the collar rivets & recessed cyan intake vent (matches close inspection!)
        let cam_macro = look_cam(Vec3::new(0.88, -0.32, 0.34));

        render_shot(&mut renderer, &mut scene, &cam_rear, true, preview_dir.as_deref().map(|d| d.join("ingame_rocket_rear.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_front, true, preview_dir.as_deref().map(|d| d.join("ingame_rocket_front.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_side, true, preview_dir.as_deref().map(|d| d.join("ingame_rocket_side.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_macro, true, preview_dir.as_deref().map(|d| d.join("ingame_rocket_macro.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_rear, false, preview_dir.as_deref().map(|d| d.join("ingame_rocket_classic.png")).as_deref());

        // Exact `YAM_Poing.rule[6]` Aiming-mode chase view (`local (0, +2.0, +0.5)` looking straight
        // down the rocket's rear exhaust bell) with live `menu_20` aiming heat-haze puffs!
        if let Some(dir_out) = preview_dir.as_deref() {
            let m20 = r3_data::level::Level::load(&dir, "menu_20").expect("load menu_20");
            let m20_geo = r3_data::level::geometry::StaticGeometry::read(&m20).expect("m20 geo");
            let m20_chars = r3_data::level::character::Characters::read(&m20).expect("m20 chars");
            let m20_ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&m20).expect("m20 ai"));
            let mut m20_data = super::super::level::LevelSceneData::build(&m20, &m20_geo, &modern, &mut lookup);
            m20_data.characters = super::super::characters::CharacterSceneData::build(&m20, m20_chars.clone(), &mut m20_data, &modern, &mut lookup);
            let w = r3_sim::World::new(&m20, m20_ai, &m20_chars);
            m20_data.world = Some(w);
            let mut m20_scene = super::super::level::LevelScene::upload(&device, &queue, &mut renderer, m20_data);
            m20_scene.set_modern(&device, &queue, &mut renderer, true);
            {
                let w = m20_scene.world_mut().unwrap();
                for t in 0..300 {
                    w.step(1.0 / 60.0);
                    if t > 30 && !w.cinemascope && w.cine.active_names().is_empty() {
                        break;
                    }
                }
                w.end_cine("");
                w.cinemascope = false;
                let ray = w.main_actor.expect("Rayman");
                w.actors[ray].set_position(Vec3::new(151.5, -284.7, -112.0));
                w.actors[ray].prev_transform = w.actors[ray].transform;
                w.actors[ray].speed = Vec3::ZERO;
                for _ in 0..160 {
                    w.step(1.0 / 60.0);
                    if w.describe(ray).contains("rule[2]") && w.actors[ray].motion.report.ground.is_some() {
                        break;
                    }
                }
                w.equip_suit(Some(3));
                for _ in 0..10 {
                    w.step(1.0 / 60.0);
                }
                let shoot_key = w.controls.key_for("Key_Tirer").expect("Key_Tirer");
                for t in 0..30 {
                    if t < 6 {
                        w.input.keys.insert(shoot_key);
                        w.input.mouse_buttons.insert(0);
                        w.input.pad_buttons.insert(15);
                    } else {
                        w.input.keys.remove(&shoot_key);
                        w.input.mouse_buttons.remove(&0);
                        w.input.pad_buttons.remove(&15);
                    }
                    w.step(1.0 / 60.0);
                    if w.shock_rocket_state() == Some(r3_sim::ShockRocketState::Aiming) {
                        w.input.keys.remove(&shoot_key);
                        w.input.mouse_buttons.remove(&0);
                        w.input.pad_buttons.remove(&15);
                        break;
                    }
                }
                assert_eq!(w.shock_rocket_state(), Some(r3_sim::ShockRocketState::Aiming));
                for _ in 0..12 {
                    w.step(1.0 / 60.0);
                }
            }
            let rid = m20_scene.world().unwrap().shock_rocket_actor().unwrap();
            let rtf = m20_scene.world().unwrap().actors[rid].transform;
            let aim_eye = rtf.transform_point3(Vec3::new(0.0, 2.0, 0.5));
            let aim_tgt = rtf.transform_point3(Vec3::new(0.0, 0.0, 0.05));
            let aim_d = (aim_tgt - aim_eye).normalize();
            let aim_cam = super::super::FlyCamera::new(
                aim_eye,
                aim_d.y.atan2(aim_d.x),
                aim_d.z.clamp(-0.99, 0.99).asin(),
            );
            render_shot(&mut renderer, &mut m20_scene, &aim_cam, true, Some(&dir_out.join("ingame_rocket_aiming.png")));
        }

        // Also render Rayman's first-pickup Shock Rocket transformation cutscene (`anim=128`)
        // both mid-assembly (frame 12: clamshells flying open!) and snapped shut (frame 60)!
        if let Some(ray_idx) = scene.test_characters_mut().iter().position(|r| {
            level
                .scene
                .nodes
                .get(r.node())
                .and_then(|n| n.character.as_ref())
                .and_then(|c| c.family.as_deref())
                == Some("rayman")
        }) {
            let ray_state152 = r3_data::level::character::Characters::read(&level)
                .unwrap()
                .characters
                .iter()
                .find(|c| {
                    level
                        .scene
                        .nodes
                        .get(c.node)
                        .and_then(|n| n.character.as_ref())
                        .and_then(|ch| ch.family.as_deref())
                        == Some("rayman")
                })
                .and_then(|c| c.states.values().find(|s| s.index == 152).map(|s| s.at))
                .expect("rayman state 152 (Shock Rocket pickup cutscene)");
            for r in scene.test_characters_mut().iter_mut() {
                r.set_hidden();
            }
            let cut_light = Some((Vec3::splat(0.34), Vec3::new(0.35, -0.45, 0.82).normalize(), Vec3::new(1.0, 0.96, 0.88)));
            // Frame 60: fully assembled on Rayman's fist (at approx rocket_pos + (-0.24, -0.92, 0.88))
            scene.test_characters_mut()[ray_idx].set(
                Some(ray_state152),
                60.0,
                Mat4::from_translation(rocket_pos),
                true,
                cut_light,
                &[],
                None,
                None,
                None,
                None,
                None,
                None,
            );
            let look_at_pt = |eye_off: Vec3, tgt_off: Vec3| -> super::super::FlyCamera {
                let eye = rocket_pos + eye_off;
                let dir = (rocket_pos + tgt_off - eye).normalize();
                super::super::FlyCamera::new(eye, dir.y.atan2(dir.x), dir.z.clamp(-0.99, 0.99).asin())
            };
            let cam_cut_closed = look_at_pt(Vec3::new(0.90, -2.15, 1.38), Vec3::new(-0.24, -0.92, 0.88));
            render_shot(&mut renderer, &mut scene, &cam_cut_closed, true, preview_dir.as_deref().map(|d| d.join("ingame_cutscene_rocket_closed.png")).as_deref());

            // Frame 10: clamshells & nose shells dramatically mid-assembly around the glowing hydraulic core!
            scene.test_characters_mut()[ray_idx].set(
                Some(ray_state152),
                10.0,
                Mat4::from_translation(rocket_pos),
                true,
                cut_light,
                &[],
                None,
                None,
                None,
                None,
                None,
                None,
            );
            let cam_cut_open = look_at_pt(Vec3::new(1.30, -6.10, 2.72), Vec3::new(0.75, -5.25, 2.40));
            render_shot(&mut renderer, &mut scene, &cam_cut_open, true, preview_dir.as_deref().map(|d| d.join("ingame_cutscene_rocket_open.png")).as_deref());
        }

        if let Some(dir_out) = preview_dir {
            let baked = baked_rocket_textures();
            let write_rgba_png = |rgba: &[u8], path: std::path::PathBuf| {
                let mut f = std::fs::File::create(path).expect("create atlas png");
                let mut enc = png::Encoder::new(&mut f, ATLAS_SIZE, ATLAS_SIZE);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                let mut w = enc.write_header().expect("png header");
                w.write_image_data(rgba).expect("png data");
            };
            // Save RGB albedo (with full alpha=255 for clean viewing) + emissive/normal preview
            let mut albedo_vis = baked.albedo_emissive_mips[0].clone();
            for px in albedo_vis.chunks_exact_mut(4) {
                px[3] = 255;
            }
            write_rgba_png(&albedo_vis, dir_out.join("rocket_atlas_albedo.png"));
            let mut nrm_vis = baked.normal_pbr_mips[0].clone();
            for px in nrm_vis.chunks_exact_mut(4) {
                let nx = px[0] as f32 / 255.0 * 2.0 - 1.0;
                let ny = px[1] as f32 / 255.0 * 2.0 - 1.0;
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                px[2] = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                px[3] = 255;
            }
            write_rgba_png(&nrm_vis, dir_out.join("rocket_atlas_normal.png"));
        }
    }
}
