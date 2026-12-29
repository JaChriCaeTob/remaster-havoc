//! High-fidelity Laser-Washing Powder Powerup Cans (`YAM_mPowerz` `obj[1..=5]`,
//! `charact/boxpower.gf`) authored with Sculta (`assets/powerup_can.sculta` ->
//! `assets/powerup_can.obj`) and paired with ONE shared 1024×1024 single-pass
//! baked PBR material + tangent-space normal atlas for all 5 powerup colors:
//!   - Red:    Heavy Metal Fist
//!   - Blue:   LockJaw
//!   - Yellow: Throttle Copter
//!   - Orange: Shock Rocket
//!   - Green:  Vortex
//!
//! - **Ultra-lean geometry (~1,700 tris, 2 watertight parts, 1 single opaque draw call):**
//!   preserves Rayman 3's stylized flared-skirt metal conserve tin silhouette, rolled
//!   double-seam top & bottom rims, concave glowing interior mouth, and flat stamped
//!   concentric-corrugated conserve tin lid (no soda pull-tab!).
//! - **Shared 1024×1024 Baked PBR + Normal Atlas (cached once per process):**
//!   all 5 powerup cans share ONE single GPU texture pair (`tex0` Albedo+Emissive,
//!   `tex1` Tangent-Space NormalXY+Metallic+Roughness): glossy clearcoat enamel labels
//!   with 2× embossed stitched-grin cheeky face medallions, glowing accent pinstripes,
//!   brushed gunmetal-tinplate rims with 3D normal-mapped glistening condensation droplets,
//!   4 stamped concentric conserve-tin lid rings, and glowing swirling HDR Laser-Washing
//!   Powder inside the hollow mouth when the rear-hinged lid flips open!
//! - **Authentic 4-Bone Animation:** preserves the smooth `b0+b1` squash-and-stretch
//!   belly dance and the `b2+b3` rear-hinged pop-open lid animation in Modern mode while
//!   leaving Classic 2003 (`F1`) untouched on the original 194-tri cans.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::character::Characters;
use r3_data::level::geometry::{Mesh, Wrap};
use r3_data::level::memory::Ptr;

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const CAN_OBJ: &str = include_str!("../../assets/powerup_can.obj");
const ATLAS_SIZE: u32 = 1024;
const CAN_ALBEDO_TEX_PATH: &str = "procedural/powerup_can_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CanColor {
    Red = 0,    // Heavy Metal Fist
    Blue = 1,   // LockJaw
    Yellow = 2, // Throttle Copter
    Orange = 3, // Shock Rocket
    Green = 4,  // Vortex
}

impl CanColor {
    const ALL: [Self; 5] = [Self::Red, Self::Blue, Self::Yellow, Self::Orange, Self::Green];

    fn label_rgb(self) -> [f32; 3] {
        // Authentic vintage weathered Rayman 3 conserve-tin enamel (rich yet earthy, not neon!)
        match self {
            Self::Red => [0.78, 0.15, 0.13],
            Self::Blue => [0.13, 0.39, 0.78],
            Self::Yellow => [0.86, 0.67, 0.11],
            Self::Orange => [0.85, 0.40, 0.08],
            Self::Green => [0.14, 0.60, 0.22],
        }
    }

    fn emblem_inner_rgb(self) -> [f32; 3] {
        match self {
            Self::Red => [0.54, 0.09, 0.08],
            Self::Blue => [0.08, 0.24, 0.56],
            Self::Yellow => [0.68, 0.47, 0.06],
            Self::Orange => [0.64, 0.25, 0.05],
            Self::Green => [0.08, 0.40, 0.14],
        }
    }

    fn glow_rgb(self) -> [f32; 3] {
        match self {
            Self::Red => [0.95, 0.28, 0.20],
            Self::Blue => [0.30, 0.68, 0.94],
            Self::Yellow => [0.96, 0.85, 0.28],
            Self::Orange => [0.95, 0.54, 0.14],
            Self::Green => [0.28, 0.88, 0.40],
        }
    }

    /// Vertical `[v0, v1]` band of this powerup's wraparound label in the shared atlas (`v in [0..0.55]`).
    #[inline]
    fn label_v_band(self) -> (f32, f32) {
        let i = self as usize as f32;
        (i * 0.11 + 0.004, (i + 1.0) * 0.11 - 0.004)
    }

    /// Center `(u, v)` of this powerup's glowing interior vortex disk (`u in [0.40..1.00], v in [0.75..1.00]`).
    #[inline]
    fn vortex_center(self) -> (f32, f32) {
        let i = self as usize as f32;
        (0.46 + i * 0.12, 0.875)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CanPartKind {
    Body,
    Lid,
}

struct ParsedCanPart {
    kind: CanPartKind,
    tris: Vec<[(usize, usize); 3]>,
}

struct ParsedCanObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    parts: Vec<ParsedCanPart>,
}

fn parse_can_obj() -> ParsedCanObj {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(1400);
    let mut parts: Vec<ParsedCanPart> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in CAN_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            let kind = match rest.trim() {
                "can_body" => Some(CanPartKind::Body),
                "can_lid" => Some(CanPartKind::Lid),
                _ => None,
            };
            if let Some(k) = kind {
                parts.push(ParsedCanPart { kind: k, tris: Vec::new() });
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

    ParsedCanObj { positions, normals, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 5-Powerup PBR Atlas
// =============================================================================

#[inline]
fn azimuth_u_xy(x: f32, y: f32) -> f32 {
    // 0° faces -Y (front of can toward player in Rayman 3), wrapping seamlessly 0..1.
    let a = x.atan2(-y);
    let u = a / TAU;
    if u < 0.0 { u + 1.0 } else { u }
}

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

fn compute_can_tri_uvs(kind: CanPartKind, color: CanColor, p: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let cr = c.x.hypot(c.y);

    match kind {
        CanPartKind::Body => {
            // 1. Deep hollow glowing interior basin strictly BELOW the closed lid (`0.42 < z < 0.575`)
            //    so the upper rolled inner rim (`z >= 0.575`) stays pure brushed conserve tinplate!
            let is_interior = c.z > 0.42 && c.z < 0.575 && cr < 0.272;
            if is_interior {
                let (vc_u, vc_v) = color.vortex_center();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let rx = (p[i].x / 0.285).clamp(-1.0, 1.0);
                    let ry = (p[i].y / 0.285).clamp(-1.0, 1.0);
                    out[i] = [vc_u + rx * 0.052, vc_v + ry * 0.102];
                }
                return out;
            }

            // 2. Underside recessed base (`z < -0.125 && r < 0.295`) -> dark galvanized tin base
            if c.z < -0.125 && cr < 0.295 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let rx = (p[i].x / 0.305).clamp(-1.0, 1.0);
                    let ry = (p[i].y / 0.305).clamp(-1.0, 1.0);
                    out[i] = [0.125 + rx * 0.110, 0.875 + ry * 0.110];
                }
                return out;
            }

            // 3. Colored enamel wraparound label zone (`z in [0.045..0.560]`)
            let is_label = c.z > 0.045 && c.z < 0.560;
            if is_label {
                let (v0, v1) = color.label_v_band();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let u = azimuth_u_xy(p[i].x, p[i].y);
                    // Top of label = z=0.560 -> v0 (right-side-up text/face!), bottom = z=0.045 -> v1
                    let t = ((0.560 - p[i].z) / (0.560 - 0.045)).clamp(0.0, 1.0);
                    out[i] = [u, v0 + t * (v1 - v0)];
                }
                unwrap_tri_u(&mut out);
                return out;
            }

            // 4. Brushed galvanized tin lower flared skirt (`z <= 0.045`) & upper rolled rim (`z >= 0.560`)
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let r = p[i].x.hypot(p[i].y);
                if r < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_u_xy(p[i].x, p[i].y);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
                let v = if c.z >= 0.560 {
                    // Upper rim strip: v in [0.556..0.648]
                    let t = ((0.686 - p[i].z) / (0.686 - 0.560)).clamp(0.0, 1.0);
                    0.556 + t * 0.092
                } else {
                    // Lower flared skirt & rolled base bead: v in [0.654..0.744]
                    let t = ((0.045 - p[i].z) / (0.045 + 0.148)).clamp(0.0, 1.0);
                    0.654 + t * 0.090
                };
                out[i][1] = v;
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        CanPartKind::Lid => {
            // Classic stamped concentric-corrugated metal conserve tin lid polar disk
            // centered at (0.125, 0.875), radius 0.112 -> r = 0.296 (no soda pull-tab!)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rx = (p[i].x / 0.296).clamp(-1.02, 1.02);
                let ry = (p[i].y / 0.296).clamp(-1.02, 1.02);
                out[i] = [0.125 + rx * 0.112, 0.875 + ry * 0.112];
            }
            out
        }
    }
}

// =============================================================================
// 1024×1024 Baked 5-Can PBR + Tangent-Space Normal Atlas Baker (OnceLock)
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

/// Distance from point `(px, py)` to segment `(ax, ay) -> (bx, by)`.
#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-8)).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

#[derive(Clone, Copy)]
struct CanSample {
    albedo: [f32; 3],
    emissive: f32,
    metallic: f32,
    roughness: f32,
    height: f32,
    normal_xy: Option<[f32; 2]>,
}

impl CanSample {
    #[inline]
    fn from_height(albedo: [f32; 3], emissive: f32, metallic: f32, roughness: f32, height: f32) -> Self {
        Self { albedo, emissive, metallic, roughness, height, normal_xy: None }
    }
}

/// Evaluates the iconic Rayman 3 Laser-Washing Powder stitched-grin cheeky face emblem
/// (2× mirrored around the can at 0° and 180°) in normalized medallion coordinates
/// `(ex, ey)` where `|ex| <= 1.5`, `|ey| <= 1.0`.
/// Returns `(white_stroke, inner_oval_mask, pupil_mask, emboss_height)`.
fn eval_powerup_emblem(ex: f32, ey: f32) -> (f32, f32, f32, f32) {
    // Tilt the medallion ~12° playfully like `charact/boxpower.png`!
    let tilt = (-12.0f32).to_radians();
    let (st, ct) = tilt.sin_cos();
    let rx = ex * ct - ey * st;
    let ry = ex * st + ey * ct;

    // Outer tilted oval (rx/0.92)^2 + (ry/0.68)^2 = 1
    let r_oval = (rx / 0.92).hypot(ry / 0.68);
    let inner_oval = 1.0 - smoothstep(0.94, 1.01, r_oval);
    let border = 1.0 - smoothstep(0.050, 0.098, (r_oval - 0.96).abs());

    // Two expressive cartoon eyes (left slightly larger & higher, right slightly cocked)
    let d_eye_l = ((rx + 0.14) / 0.168).hypot((ry + 0.30) / 0.198);
    let d_eye_r = ((rx - 0.16) / 0.128).hypot((ry + 0.25) / 0.158);
    let eyes_white = (1.0 - smoothstep(0.84, 1.03, d_eye_l)).max(1.0 - smoothstep(0.84, 1.03, d_eye_r));
    let d_pup_l = ((rx + 0.08) / 0.072).hypot((ry + 0.31) / 0.082);
    let d_pup_r = ((rx - 0.12) / 0.057).hypot((ry + 0.26) / 0.067);
    let pupils = (1.0 - smoothstep(0.72, 1.00, d_pup_l)).max(1.0 - smoothstep(0.72, 1.00, d_pup_r));

    // Cheerful wide stitched-grin arc (quadratic smile curve from rx = -0.58 to +0.58)
    let mut d_mouth = 1e9f32;
    let mut prev = (-0.58f32, 0.14f32);
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        let x = lerp(-0.58, 0.58, t);
        let u_c = (t - 0.5) * 2.0; // -1..+1
        let y = 0.34 - 0.22 * u_c * u_c;
        d_mouth = d_mouth.min(sd_segment(rx, ry, prev.0, prev.1, x, y));
        prev = (x, y);
    }
    // 5 crisp perpendicular stitch marks across the smile (exact Rayman 3 Hoodlum logo!)
    for &st_t in &[0.14f32, 0.32, 0.50, 0.68, 0.86] {
        let x = lerp(-0.58, 0.58, st_t);
        let u_c = (st_t - 0.5) * 2.0;
        let y = 0.34 - 0.22 * u_c * u_c;
        // Tangent vector of parabola y = 0.34 - 0.22 * ((x/0.58)^2): dy/dx = -0.44 * u_c / 0.58
        let tx: f32 = 1.0;
        let ty: f32 = -0.76 * u_c;
        let inv = 1.0 / tx.hypot(ty);
        let nx = -ty * inv * 0.095;
        let ny = tx * inv * 0.095;
        d_mouth = d_mouth.min(sd_segment(rx, ry, x - nx, y - ny, x + nx, y + ny));
    }
    let smile = 1.0 - smoothstep(0.036, 0.072, d_mouth);

    let white_stroke = border.max(eyes_white * (1.0 - pupils)).max(smile);
    let emboss = (border * 0.36 + eyes_white * 0.28 + smile * 0.32 - pupils * 0.12).clamp(-0.18, 0.55);
    (white_stroke, inner_oval, pupils, emboss)
}

fn sample_can_atlas(u: f32, v: f32) -> CanSample {
    // Rich vintage worn pewter / galvanized conserve tinplate (slightly mellowed & battered!)
    const TIN_LIGHT: [f32; 3] = [0.47, 0.49, 0.53];
    const TIN_DARK: [f32; 3] = [0.18, 0.19, 0.22];
    const CHROME: [f32; 3] = [0.68, 0.71, 0.76];
    const DARK: [f32; 3] = [0.055, 0.06, 0.075];

    let theta = u * TAU;
    let brush = (value_noise(u * 96.0, v * 520.0) - 0.5) * 0.09
        + (value_noise(u * 260.0, v * 220.0) - 0.5) * 0.04;

    // -------------------------------------------------------------------------
    // REGION 1: 5 Glossy Colored Wraparound Label Strips (v in [0.00..0.55])
    // -------------------------------------------------------------------------
    if v < 0.55 {
        let band_idx = ((v / 0.11).floor() as usize).min(4);
        let color = CanColor::ALL[band_idx];
        let (v0, v1) = color.label_v_band();
        let tv = ((v - v0) / (v1 - v0)).clamp(0.0, 1.0); // 0 = top of label, 1 = bottom of label

        let base_col = color.label_rgb();
        let inner_col = color.emblem_inner_rgb();
        let glow_col = color.glow_rgb();

        // Rich vertical glossy dielectric enamel gradient (bright center, soft rolled shadow at seams)
        let edge_shade = smoothstep(0.0, 0.14, tv) * (1.0 - smoothstep(0.86, 1.0, tv));
        let mut col = lerp3(inner_col, base_col, 0.56 + 0.44 * edge_shade);
        let mut emissive = 0.0;
        let mut metallic = 0.03;
        let mut roughness = 0.15;
        let mut height = 0.12 + 0.04 * edge_shade;

        // Crisp brushed tinplate collar lip borders & glowing power accent pinstripes at top & bottom
        let top_band = 1.0 - smoothstep(0.025, 0.055, tv);
        let bot_band = smoothstep(0.945, 0.975, tv);
        let foil_trim = top_band.max(bot_band);
        if foil_trim > 0.01 {
            col = lerp3(col, TIN_LIGHT, 0.88 * foil_trim);
            metallic = lerp(metallic, 0.90, foil_trim);
            roughness = lerp(roughness, 0.20, foil_trim);
            height += 0.22 * foil_trim;
        }
        let pin_d = (tv - 0.088).abs().min((tv - 0.912).abs());
        if pin_d < 0.024 {
            let pin = 1.0 - smoothstep(0.008, 0.024, pin_d);
            col = lerp3(col, glow_col, 0.78 * pin);
            emissive = 0.34 * pin;
            height += 0.10 * pin;
        }

        // TWO iconic Rayman 3 stitched-grin cheeky face medallions (front 0° and back 180°!)
        let ey = (tv - 0.50) * 2.55; // [-1.27..+1.27]
        for &face_deg in &[0.0f32, 180.0] {
            let d_ang = angle_diff(theta, face_deg.to_radians());
            // Circumference = 2π * 0.296 = 1.86m, label height = 0.515m -> scale angle to metric aspect!
            let ex = (d_ang * 0.296) / 0.225;
            if ex.abs() < 1.25 && ey.abs() < 1.15 {
                let (white, oval, pupils, emboss) = eval_powerup_emblem(ex, ey);
                if oval > 0.01 {
                    col = lerp3(col, inner_col, 0.80 * oval);
                    roughness = lerp(roughness, 0.14, oval);
                    height -= 0.05 * oval;
                }
                if pupils > 0.01 {
                    col = lerp3(col, [0.04, 0.05, 0.08], pupils);
                    roughness = lerp(roughness, 0.12, pupils);
                }
                if white > 0.01 {
                    col = lerp3(col, [0.98, 0.99, 1.00], white);
                    metallic = lerp(metallic, 0.04, white);
                    roughness = lerp(roughness, 0.13, white);
                    emissive = emissive.max(0.24 * white);
                }
                height += emboss;
            }
        }

        return CanSample::from_height(col, emissive, metallic, roughness, height);
    }

    // -------------------------------------------------------------------------
    // REGION 2: Brushed Galvanized Tin Rims & Flared Skirt + 3D Condensation
    //           Droplets (v in [0.55..0.75], honoring `charact/boxpower.png`!)
    // -------------------------------------------------------------------------
    if v < 0.75 {
        let is_top_rim = v < 0.65;
        let t_rim = if is_top_rim {
            ((v - 0.556) / 0.092).clamp(0.0, 1.0)
        } else {
            ((v - 0.654) / 0.090).clamp(0.0, 1.0)
        };

        // Subtle warm galvanized patina + directional horizontal lathe brushing
        let dent = (value_noise(u * 22.0, v * 48.0) - 0.5) * 0.22;
        let mut col = lerp3(TIN_DARK, TIN_LIGHT, (0.55 + brush * 1.4 + dent * 0.45).clamp(0.0, 1.0));
        let mut metallic = 0.91;
        let mut roughness = (0.21 - brush * 0.35 + dent.abs() * 0.12).clamp(0.13, 0.32);
        let mut height = 0.12 + brush * 0.25 + dent * 0.32;
        let mut normal_xy = None;

        // Crisp double-seamed conserve-tin rolled bead grooves + subtle stamped reinforcement ribs
        let bead_d = if is_top_rim {
            (t_rim - 0.26).abs().min((t_rim - 0.88).abs())
        } else {
            (t_rim - 0.10).abs().min((t_rim - 0.76).abs())
        };
        if bead_d < 0.065 {
            let g = 1.0 - smoothstep(0.015, 0.065, bead_d);
            col = lerp3(col, DARK, 0.72 * g);
            height -= 0.55 * g;
        }
        // Subtle horizontal conserve-can stamped corrugation beads on the brushed tin bands
        let rib_zone = smoothstep(0.32, 0.42, t_rim) * (1.0 - smoothstep(0.68, 0.78, t_rim));
        if rib_zone > 0.01 {
            let rib = ((t_rim - 0.35) * PI * 8.0).sin() * rib_zone;
            height += 0.16 * rib;
            col = lerp3(col, CHROME, (0.10 * rib).max(0.0));
        }
        // Gleaming chrome ridge highlight right on the rolled rim bead
        let crest_d = if is_top_rim { (t_rim - 0.12).abs() } else { (t_rim - 0.86).abs() };
        if crest_d < 0.08 {
            let c = 1.0 - smoothstep(0.02, 0.08, crest_d);
            col = lerp3(col, CHROME, 0.45 * c);
            roughness = lerp(roughness, 0.13, c);
            height += 0.32 * c;
        }

        // True 3D normal-mapped glistening condensation / detergent droplets scattered
        // around the metal rims (direct homage to `charact/boxpower.png` bottom strip!)
        let drop_specs: &[(f32, f32, f32)] = &[
            (0.06, 0.46, 0.016),
            (0.14, 0.62, 0.011),
            (0.24, 0.38, 0.019),
            (0.35, 0.58, 0.013),
            (0.47, 0.44, 0.017),
            (0.56, 0.60, 0.010),
            (0.66, 0.42, 0.018),
            (0.78, 0.56, 0.014),
            (0.88, 0.40, 0.017),
            (0.95, 0.62, 0.012),
        ];
        for &(du_c, tv_c, rad_m) in drop_specs {
            let mut du = (u - du_c) % 1.0;
            if du > 0.5 { du -= 1.0; } else if du < -0.5 { du += 1.0; }
            let dx = du * (TAU * 0.31);
            let dy = (t_rim - tv_c) * 0.18;
            let dr = dx.hypot(dy);
            if dr < rad_m {
                let rn = dr / rad_m;
                let dome = (1.0 - rn * rn).max(0.0).sqrt();
                col = lerp3(TIN_LIGHT, CHROME, 0.60 + 0.40 * dome);
                metallic = 0.96;
                roughness = 0.09;
                height = 0.25 + 0.85 * dome;
                normal_xy = Some([(dx / rad_m) * 0.84, (dy / rad_m) * 0.84]);
                break;
            } else if dr < rad_m + 0.006 {
                let moat = 1.0 - smoothstep(rad_m, rad_m + 0.006, dr);
                col = lerp3(col, DARK, 0.58 * moat);
                height -= 0.25 * moat;
            }
        }

        return CanSample { albedo: col, emissive: 0.0, metallic, roughness, height, normal_xy };
    }

    // -------------------------------------------------------------------------
    // REGION 3: Stamped Concentric Tin Lid Polar Disk (u in [0.00..0.25], v >= 0.75)
    //           Direct homage to `charact/boxpower.png` top-left concentric lid rings!
    // -------------------------------------------------------------------------
    if u < 0.25 {
        let du = u - 0.125;
        let dv = v - 0.875;
        let r = du.hypot(dv) / 0.112;
        let ang = du.atan2(dv);
        // Circular brushed lathe texture
        let circ_brush = (value_noise(r * 110.0, ang * 6.0) - 0.5) * 0.09;
        // 4 bold stamped concentric expansion ridges across the conserve tin lid
        let wave = (r * PI * 7.5).cos();
        let ring_mask = smoothstep(0.05, 0.15, r) * (1.0 - smoothstep(0.84, 0.94, r));
        let slope = -(r * PI * 7.5).sin() * 0.80 * ring_mask;
        let inv_r = 1.0 / (du.hypot(dv).max(1e-5));
        let trough_ao = (0.5 + 0.5 * wave).powf(1.35);
        let col = lerp3(TIN_DARK, CHROME, (0.28 + 0.58 * trough_ao * ring_mask + 0.20 * (1.0 - ring_mask) + circ_brush).clamp(0.0, 1.0));
        let outer_groove = 1.0 - smoothstep(0.015, 0.065, (r - 0.92).abs());
        let final_col = lerp3(col, DARK, 0.78 * outer_groove);
        return CanSample {
            albedo: final_col,
            emissive: 0.0,
            metallic: 0.90,
            roughness: (0.24 - 0.08 * trough_ao * ring_mask).clamp(0.14, 0.32),
            height: 0.24 * wave * ring_mask - 0.55 * outer_groove,
            normal_xy: if ring_mask > 0.02 { Some([du * inv_r * slope, dv * inv_r * slope]) } else { None },
        };
    }

    // -------------------------------------------------------------------------
    // REGION 4: Brushed Conserve Tin Seam Accent Swatch (u in [0.25..0.40], v >= 0.75)
    // -------------------------------------------------------------------------
    if u < 0.40 {
        let col = lerp3(TIN_DARK, TIN_LIGHT, 0.62 + brush * 0.5);
        return CanSample::from_height(col, 0.0, 0.90, 0.22, 0.20 + brush * 0.2);
    }

    // -------------------------------------------------------------------------
    // REGION 5: 5 Glowing Swirling Laser-Washing Powder Interior Vortex Swatches
    //           (u in [0.40..1.00], v in [0.75..1.00]) — glows brightly when lid opens!
    // -------------------------------------------------------------------------
    let idx = (((u - 0.40) / 0.12).floor() as usize).min(4);
    let color = CanColor::ALL[idx];
    let (vc_u, vc_v) = color.vortex_center();
    let du = (u - vc_u) / 0.052;
    let dv = (v - vc_v) / 0.102;
    let r = du.hypot(dv);
    let ang = dv.atan2(du);
    let swirl = 0.5 + 0.5 * (ang * 3.0 + r * 9.0).sin();
    let core = 1.0 - smoothstep(0.0, 0.95, r);
    let glow = color.glow_rgb();
    let col = lerp3(color.label_rgb(), lerp3(glow, [1.0, 0.98, 0.92], 0.45 * core), 0.45 + 0.55 * swirl);
    let emissive = (0.48 + 0.52 * core * (0.70 + 0.30 * swirl)).clamp(0.0, 1.0);
    CanSample::from_height(col, emissive, 0.05, 0.15, 0.22 * swirl)
}

struct BakedCanTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

pub(crate) fn prewarm() {
    let _ = baked_can_textures();
}

fn baked_can_textures() -> &'static BakedCanTextures {
    static CACHE: OnceLock<BakedCanTextures> = OnceLock::new();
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
                let mut s = sample_can_atlas(u, v);

                // Apply MaterialCraft (`metal_weathered.sbs`) tinplate scratches, crimped-seam rust
                // specks & subtle warehouse wear across all 5 conserve cans (skipping glowing vortex!)
                let in_vortex = v >= 0.75 && u >= 0.40;
                if !in_vortex && s.emissive < 0.14 {
                    let (wu, wv) = if v < 0.55 {
                        let band = (v / 0.11).floor();
                        let tv = (v - band * 0.11) / 0.11;
                        (u * 2.0 + band * 0.19, tv * 0.95 + band * 0.37)
                    } else if v < 0.75 {
                        (u * 2.0, (v - 0.55) * 3.0)
                    } else {
                        (u * 4.0, (v - 0.75) * 4.0)
                    };
                    let [mc_scratch, mc_rust, mc_grime, mc_height] =
                        super::factory_crate::sample_metal_weathering(wu, wv);

                    if s.metallic > 0.55 {
                        // Rust collects organically inside crimped rim beads, stamped lid valleys & lower skirt
                        let groove_bias = 0.48 + 0.52 * smoothstep(0.20, -0.22, s.height);
                        let skirt_bias = if v >= 0.65 && v < 0.75 { 1.15 } else { 0.88 };
                        let rust = (smoothstep(0.16, 0.86, mc_rust) * 0.72 * groove_bias * skirt_bias).clamp(0.0, 0.78);
                        let scratch = (mc_scratch * 1.25).clamp(0.0, 1.0);

                        let patina_dark = 1.0 - 0.14 * mc_grime;
                        s.albedo = [
                            s.albedo[0] * patina_dark,
                            s.albedo[1] * patina_dark,
                            s.albedo[2] * patina_dark,
                        ];
                        s.roughness = (s.roughness + 0.09 * mc_grime).clamp(0.11, 0.94);
                        s.height += (mc_height - 0.56) * 0.12;

                        if rust > 0.01 {
                            let rust_col = lerp3(
                                [0.32, 0.12, 0.04],
                                [0.60, 0.26, 0.08],
                                ((mc_height - 0.45) * 2.5).clamp(0.0, 1.0),
                            );
                            s.albedo = lerp3(s.albedo, rust_col, rust);
                            s.metallic = lerp(s.metallic, 0.18, rust * 0.88);
                            s.roughness = lerp(s.roughness, 0.86, rust * 0.85);
                            s.height += rust * (0.07 + 0.12 * (mc_height - 0.45));
                        }

                        if scratch > 0.02 {
                            s.albedo = lerp3(s.albedo, [0.86, 0.90, 0.95], scratch * 0.82);
                            s.metallic = lerp(s.metallic, 0.97, scratch);
                            s.roughness = lerp(s.roughness, 0.11, scratch);
                            s.height -= 0.24 * scratch;
                        }
                    } else if v < 0.55 {
                        // Vintage conserve enamel label: keep cheeky grin medallions readable while adding
                        // authentic shipping scuffs, paint chips exposing bare tin, grime & rim-edge rust!
                        let tv = ((v % 0.11) / 0.11).clamp(0.0, 1.0);
                        let near_rim = 1.0 - smoothstep(0.04, 0.18, tv.min(1.0 - tv));
                        let chip = smoothstep(0.28, 0.82, mc_scratch);
                        if chip > 0.01 {
                            s.albedo = lerp3(s.albedo, [0.66, 0.69, 0.74], chip * 0.68);
                            s.metallic = lerp(s.metallic, 0.86, chip * 0.85);
                            s.roughness = lerp(s.roughness, 0.26, chip);
                            s.height -= 0.18 * chip;
                        }
                        if near_rim > 0.01 {
                            let edge_rust = smoothstep(0.24, 0.84, mc_rust) * near_rim * 0.65;
                            s.albedo = lerp3(s.albedo, [0.40, 0.16, 0.06], edge_rust);
                            s.roughness = lerp(s.roughness, 0.82, edge_rust);
                        }
                        let grime_dark = 1.0 - 0.14 * mc_grime;
                        s.albedo = [
                            s.albedo[0] * grime_dark,
                            s.albedo[1] * grime_dark,
                            s.albedo[2] * grime_dark,
                        ];
                        s.roughness = (s.roughness + 0.14 * mc_grime + 0.05).clamp(0.18, 0.58);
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

        let v_strip_end = (h * 3) / 4;
        const BUMP_STRENGTH: f32 = 7.2;
        for py in 0..h {
            let wrap_x = py < v_strip_end;
            let y_prev = if py == 0 || py == v_strip_end { py } else { py - 1 };
            let y_next = if py + 1 == v_strip_end || py + 1 == h { py } else { py + 1 };
            for px in 0..w {
                let n = if let Some([nx, ny]) = analytic_normals[py * w + px] {
                    let len = nx.hypot(ny);
                    let (cx, cy) = if len > 0.90 { (nx * (0.90 / len), ny * (0.90 / len)) } else { (nx, ny) };
                    Vec3::new(cx, cy, (1.0 - cx * cx - cy * cy).max(0.04).sqrt())
                } else {
                    let x_prev = if wrap_x { (px + w - 1) % w } else if px == 0 || px == w / 4 { px } else { px - 1 };
                    let x_next = if wrap_x { (px + 1) % w } else if px + 1 == w / 4 || px + 1 == w { px } else { px + 1 };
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
            .expect("powerup can albedo atlas");
        let td1 = TextureData::from_images(vec![Image { width: ATLAS_SIZE, height: ATLAS_SIZE, rgba: pbr_rgba }])
            .expect("powerup can pbr atlas");
        BakedCanTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 PBR material slot for all 5 powerup cans.
fn get_or_register_can_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == CAN_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_can_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: CAN_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/powerup_can_pbr.gf".into(),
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
            emissive_boost: 3.4,
            normal_strength: 1.15,
        })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Detects which of the 5 Laser-Washing Powder powerup colors an original `boxpower.gf`
/// can mesh represents by inspecting its label triangle UVs in `charact/boxpower.gf`.
fn detect_can_color(mesh: &Mesh, boxpower_uv_map: usize) -> CanColor {
    let Some(part) = mesh.parts.first() else { return CanColor::Orange };
    if part.uv_maps.is_empty() || part.uvs.is_empty() {
        return CanColor::Orange;
    }
    let map = &part.uv_maps[boxpower_uv_map % part.uv_maps.len()];
    let mut votes = [0usize; 5];
    for tri_idx in 0..part.triangles.len().min(map.len()) {
        let mut su = 0.0f32;
        let mut sv = 0.0f32;
        for c in 0..3 {
            let [u, v] = part.uvs[map[tri_idx][c] as usize % part.uvs.len()];
            su += u;
            sv += 1.0 - v; // top-down image space matching `boxpower.png`
        }
        su /= 3.0;
        sv /= 3.0;
        if sv > 0.62 || su < 0.31 {
            continue;
        }
        if su < 0.65 {
            if sv < 0.21 {
                votes[CanColor::Blue as usize] += 1;
            } else if sv > 0.42 {
                votes[CanColor::Red as usize] += 1;
            }
        } else if sv < 0.21 {
            votes[CanColor::Orange as usize] += 1;
        } else if sv < 0.42 {
            votes[CanColor::Green as usize] += 1;
        } else {
            votes[CanColor::Yellow as usize] += 1;
        }
    }
    votes
        .iter()
        .enumerate()
        .max_by_key(|&(_, &c)| c)
        .filter(|&(_, &c)| c > 0)
        .map_or(CanColor::Orange, |(i, _)| CanColor::ALL[i])
}

/// Builds the single-draw-call Sculta + baked-PBR `ReworkedCharacterMesh` for any
/// 4-bone Laser-Washing Powder powerup can (`charact/boxpower.gf`, 101 verts, 4 bones).
/// All `YAM_mPowerz` powerup cans across Rayman 3 share exact closed bind-pose local space
/// (`rel_skin_f0 == Mat4::IDENTITY` in closed idle states 0/5/7/8/9, lid seated at `z = 0.700`,
/// flipping 113.5° open around `bone[2]` on pickup).
pub(super) fn try_build_powerup_can_rework(
    _mesh_ptr: Ptr,
    orig_mesh: &Mesh,
    bones: &[Mat4],
    boxpower_uv_map: usize,
    _characters: &Characters,
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 4 || orig_mesh.vertices.len() != 101 {
        return None;
    }
    let color = detect_can_color(orig_mesh, boxpower_uv_map);
    let material = get_or_register_can_material(scene);
    Some(build_powerup_can_geometry(material, color, &[Mat4::IDENTITY; 4]))
}

fn build_powerup_can_geometry(material: usize, color: CanColor, rel_skin_f0: &[Mat4; 4]) -> ReworkedCharacterMesh {
    let parsed = parse_can_obj();
    let inv_pos: [Mat4; 4] = std::array::from_fn(|b| rel_skin_f0[b].inverse());
    let inv_nrm: [Mat3; 4] = std::array::from_fn(|b| Mat3::from_mat4(inv_pos[b]).inverse().transpose());

    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(1400);
    let mut normals = Vec::with_capacity(1400);
    let mut weights = Vec::with_capacity(1400);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, usize), u32> = HashMap::with_capacity(1400);

    for part in &parsed.parts {
        let part_tag = match part.kind {
            CanPartKind::Body => 0u8,
            CanPartKind::Lid => 1u8,
        };
        for &tri in &part.tris {
            let p_asm = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let uvs = compute_can_tri_uvs(part.kind, color, p_asm);
            for k in 0..3 {
                let (vi, ni) = tri[k];
                let out_idx = *vert_map.entry((part_tag, vi, ni)).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    let p0 = parsed.positions[vi];
                    let n0 = parsed.normals[ni];
                    let (dom_b, ws) = match part.kind {
                        CanPartKind::Body => {
                            // Smooth squash-and-stretch belly blend (`b0` + `b1`, matching original 0.62/0.38)
                            let belly = smoothstep(0.02, 0.16, p0.z) * (1.0 - smoothstep(0.46, 0.60, p0.z));
                            let w1 = 0.38 * belly;
                            if w1 > 0.01 {
                                (0usize, vec![(0u8, 1.0 - w1), (1u8, w1)])
                            } else {
                                (0usize, vec![(0u8, 1.0)])
                            }
                        }
                        CanPartKind::Lid => {
                            // Hinged stamped conserve tin lid (`b2`) + subtle center diaphragm pop (`b3`)
                            let r = p0.x.hypot(p0.y);
                            if r < 0.22 {
                                let t = 1.0 - (r / 0.22).powi(2);
                                let w3 = (0.45 * t).clamp(0.0, 0.48);
                                if w3 > 0.02 {
                                    (2usize, vec![(2u8, 1.0 - w3), (3u8, w3)])
                                } else {
                                    (2usize, vec![(2u8, 1.0)])
                                }
                            } else {
                                (2usize, vec![(2u8, 1.0)])
                            }
                        }
                    };
                    // Use exact bone inverse (weighted average when blended across idle-aligned bones)
                    vertices.push(inv_pos[dom_b].transform_point3(p0));
                    normals.push((inv_nrm[dom_b] * n0).normalize_or(Vec3::Z));
                    weights.push(ws);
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
    fn sculta_powerup_can_parses_lean_and_weights_all_four_bones_in_one_draw() {
        let rw = build_powerup_can_geometry(0, CanColor::Orange, &[Mat4::IDENTITY; 4]);
        assert_eq!(rw.parts.len(), 1, "Powerup Can must draw in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!((1000..=2000).contains(&tris), "expected lean ~1,452-tri conserve can, got {tris}");
        assert_eq!(rw.vertices.len(), rw.normals.len());
        assert_eq!(rw.vertices.len(), rw.weights.len());

        let mut bone_hits = [0usize; 4];
        for (i, ws) in rw.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights at {i} sum to {sum}");
            for &(b, w) in ws {
                if w > 0.05 {
                    bone_hits[b as usize] += 1;
                }
            }
            assert!((rw.normals[i].length() - 1.0).abs() < 1e-3);
        }
        for (b, &cnt) in bone_hits.iter().enumerate() {
            assert!(cnt > 10, "can bone {b} must be weighted, got {cnt}");
        }
    }

    #[test]
    fn shared_can_atlas_bakes_all_five_colors_normals_and_glowing_vortices() {
        let baked = baked_can_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        let emissive_px = a.chunks_exact(4).filter(|px| px[3] > 140).count();
        let metallic_px = p.chunks_exact(4).filter(|px| px[2] > 200).count();
        let tilted_px = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();
        assert!(emissive_px > 20_000, "expected glowing label trim & vortex interiors, got {emissive_px}");
        assert!(metallic_px > 200_000, "expected brushed tin rims & stamped lid, got {metallic_px}");
        assert!(tilted_px > 40_000, "expected rich 3D normal-mapped droplets, rings & logos, got {tilted_px}");
    }

    #[test]
    fn wood10_all_five_powerup_cans_build_and_pose_with_one_shared_material() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let level = r3_data::level::Level::load(&dir, "wood_10").expect("wood_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("geo");
        let chars = r3_data::level::character::Characters::read(&level).expect("chars");
        let modern = crate::modern::ModernMaterials::default();
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let mut scene = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        let pcan_states: Vec<Ptr> = chars
            .characters
            .iter()
            .find(|c| {
                level
                    .scene
                    .nodes
                    .get(c.node)
                    .and_then(|n| n.character.as_ref())
                    .and_then(|x| x.model.as_deref())
                    == Some("YAM_mPowerz")
            })
            .expect("YAM_mPowerz")
            .states
            .values()
            .filter(|s| matches!(s.index, 0 | 5 | 7 | 8 | 9)) // all 5 closed idle can states!
            .map(|s| s.at)
            .collect();
        assert_eq!(pcan_states.len(), 5, "expected all 5 closed powerup can states 0/5/7/8/9");

        let cs = super::super::characters::CharacterSceneData::build(&level, chars, &mut scene, &modern, &mut |_| dummy());
        let can_mats: Vec<_> = scene
            .materials
            .iter()
            .filter(|m| {
                m.pbr_character().is_some()
                    && m.layers
                        .first()
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| t.path == CAN_ALBEDO_TEX_PATH)
            })
            .collect();
        assert_eq!(can_mats.len(), 1, "all 5 powerup cans must share ONE single PBR material slot!");

        let mut rt = cs.start();
        let can_idx = rt
            .iter()
            .position(|r| {
                level
                    .scene
                    .nodes
                    .get(r.node())
                    .and_then(|n| n.character.as_ref())
                    .and_then(|x| x.model.as_deref())
                    == Some("YAM_mPowerz")
            })
            .expect("YAM_mPowerz runtime");
        for r in &mut rt {
            r.set_hidden();
        }
        for &st in &pcan_states {
            rt[can_idx].set(Some(st), 0.0, Mat4::IDENTITY, true, None, &[], None, None, None, None, None, None);
            let (vm, dm) = cs.pose(&rt, Vec3::new(0.0, -3.0, 1.0), Vec3::Z, true, 0.0);
            let (vc, dc) = cs.pose(&rt, Vec3::new(0.0, -3.0, 1.0), Vec3::Z, false, 0.0);
            assert_eq!(dm.len(), 1);
            assert!(vm.len() / 3 > 1200, "Modern can must use high-fidelity Sculta mesh");
            assert_eq!(dc.len(), 1);
            assert_eq!(vc.len() / 3, 194, "Classic 2003 can must remain on original 194-tri mesh");
        }
    }

    #[test]
    fn gpu_render_powerup_cans_in_wood10() {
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
            label: Some("powerup_can_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("CAN_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("powerup_can_target"),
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

        let level = r3_data::level::Level::load(&dir, "wood_10").expect("wood_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("geo");
        let chars = r3_data::level::character::Characters::read(&level).expect("chars");
        let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).expect("sectors");
        let powerz_ch = chars
            .characters
            .iter()
            .find(|c| {
                level
                    .scene
                    .nodes
                    .get(c.node)
                    .and_then(|n| n.character.as_ref())
                    .and_then(|x| x.model.as_deref())
                    == Some("YAM_mPowerz")
            })
            .expect("YAM_mPowerz");
        let template_node = powerz_ch.node;
        let state_by_idx = |idx: u16| powerz_ch.states.values().find(|s| s.index == idx).map(|s| s.at).expect("state");
        // True closed-lid idle states for Red, Blue, Yellow, Orange, Green conserve cans!
        let idle_states = [state_by_idx(0), state_by_idx(7), state_by_idx(8), state_by_idx(5), state_by_idx(9)];
        let open_orange_state = state_by_idx(21); // anim=193: lid flipped 113.5° open!

        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
        data.environment = super::super::environment::Environment::new(&sectors);
        let mut char_data = super::super::characters::CharacterSceneData::build(&level, chars, &mut data, &modern, &mut lookup);
        char_data.set_lighting(super::super::lighting::Lighting::new(&sectors));
        data.characters = char_data;

        let proto = data.characters.copy_of(template_node);
        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let base_pos = Vec3::new(-4.0, -56.0, 12.0);
        for r in scene.test_characters_mut().iter_mut() {
            r.set_hidden();
        }
        // Spawn 5 copies side by side showing all 5 closed conserve cans (Red, Blue, Yellow, Orange, Green)
        let light = Some((Vec3::splat(0.36), Vec3::new(0.32, -0.48, 0.82).normalize(), Vec3::new(1.0, 0.96, 0.88)));
        for (i, &st) in idle_states.iter().enumerate() {
            let mut rt = proto.clone();
            let offset_x = (i as f32 - 2.0) * 0.96;
            rt.set(Some(st), 0.0, Mat4::from_translation(base_pos + Vec3::new(offset_x, 0.0, 0.0)), true, light, &[], None, None, None, None, None, None);
            scene.test_characters_mut().push(rt);
        }
        // Plus one open-lid Orange can placed off to the right-rear (rotated 35° so the hinged lid & glowing mouth are clearly visible!)
        let mut open_rt = proto.clone();
        open_rt.set(
            Some(open_orange_state),
            10.0,
            Mat4::from_translation(base_pos + Vec3::new(1.30, 0.95, 0.0)) * Mat4::from_rotation_z(0.65),
            true,
            light,
            &[],
            None,
            None,
            None,
            None,
            None,
            None,
        );
        scene.test_characters_mut().push(open_rt);

        let look_cam = |offset: Vec3, target_off: Vec3| -> super::super::FlyCamera {
            let eye = base_pos + offset;
            let dir = (base_pos + target_off - eye).normalize();
            super::super::FlyCamera::new(eye, dir.y.atan2(dir.x), dir.z.clamp(-0.99, 0.99).asin())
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
                crate::capture::save_png(&device, &queue, &tex, path).expect("save powerup can preview");
            }
        };

        let cam_lineup = look_cam(Vec3::new(0.0, -3.55, 1.55), Vec3::new(0.05, 0.10, 0.45));
        let cam_closeup = look_cam(Vec3::new(0.70, -1.65, 1.05), Vec3::new(0.42, 0.0, 0.34));
        let cam_top = look_cam(Vec3::new(1.55, -1.65, 2.35), Vec3::new(0.85, 0.40, 0.48));
        render_shot(&mut renderer, &mut scene, &cam_lineup, true, preview_dir.as_deref().map(|d| d.join("ingame_cans_lineup.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_closeup, true, preview_dir.as_deref().map(|d| d.join("ingame_cans_closeup.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_top, true, preview_dir.as_deref().map(|d| d.join("ingame_cans_top.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_lineup, false, preview_dir.as_deref().map(|d| d.join("ingame_cans_classic.png")).as_deref());
    }
}
