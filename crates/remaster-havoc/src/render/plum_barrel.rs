//! High-fidelity Hoodlum Plum Juice Barrel (`Mic_mBarrel`, `Mic_GlobBarrelIntro`,
//! `objets/plumbarrel.gf`) authored with Sculta (`assets/plum_barrel.sculta` ->
//! `assets/plum_barrel.obj`) and paired with ONE shared 1024×1024 MaterialCraft-authored
//! PBR + OpenGL tangent-space normal atlas (`assets/plum_barrel_{albedo,pbr}.png`).
//!
//! - **Ultra-Lean Performance-Baked 3D Silhouette (~2,610 tris, 21 watertight parts, 1 draw call):**
//!   faithful Rayman 3 pear-bellied coopered oak vat (`r <= 1.325`, `z = -1.553..+1.553`)
//!   built from **14 real continuous full-length coopered wooden staves** (`barrel_stave_00..13`,
//!   aligned 1:1 with Region A's 14 stave grooves), each running uninterrupted from its own
//!   individual bottom foot height (`-1.553..-1.380`, naturally forming the iconic short/broken
//!   front-bottom stave notch on stave 13) all the way up to its own hand-chopped top height
//!   (`+1.355` front-left dip .. `+1.553` rear-left crest) — ZERO tacked-on rim chunks!
//!   Completed with a recessed oak core/heads, two centered 24-segment crooked forged-iron
//!   cooperage bands (exact multiple of 12 half-periods -> zero U fold-stretching, with radial
//!   rim mapping -> zero horizontal rim smearing), two proud warped parchment Plum Sign plaques
//!   (front `-Y` and back `+Y`), an antique brass plum-juice tap spigot, and a natural cork bung.
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   14 unevenly toned rough oak staves with oblique spliced butt-joints, scattered oversized
//!   & small rusty iron dome nails, baked band rivets (12 even half-periods, seam-free), dark
//!   dried plum-juice drips, a glossy spilled plum-juice puddle inside the recessed mouth, and
//!   crisp hand-painted purple-plum & green-leaf parchment signage.
//! - **100% Optional & Collision-Exact:**
//!   replaces all `Mic_mBarrel` dispensers across 9 levels + `Mic_GlobBarrelIntro` in
//!   `intro_15` + Dev Playground Bay #15 when **Updated Models (`M`)** is active, toggling
//!   instantly back to the original 158-triangle 2003 barrel when disabled or in Classic (`F1`).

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

const BARREL_OBJ: &str = include_str!("../../assets/plum_barrel.obj");
const BARREL_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/plum_barrel_albedo.png");
const BARREL_PBR_PNG: &[u8] = include_bytes!("../../assets/plum_barrel_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const BARREL_ALBEDO_TEX_PATH: &str = "procedural/plum_barrel_albedo.gf";
const STAVE_COUNT: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarrelPartKind {
    Stave(u8),
    Core,
    BandTop,
    BandBot,
    LabelFront,
    LabelBack,
    Spigot,
    Bung,
}

impl BarrelPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        if let Some(rest) = name.strip_prefix("barrel_stave_") {
            let idx = rest.parse::<u8>().ok()?;
            if (idx as usize) < STAVE_COUNT {
                return Some(Self::Stave(idx));
            }
        }
        match name {
            "barrel_core" => Some(Self::Core),
            "barrel_band_top" => Some(Self::BandTop),
            "barrel_band_bot" => Some(Self::BandBot),
            "barrel_label_front" => Some(Self::LabelFront),
            "barrel_label_back" => Some(Self::LabelBack),
            "barrel_spigot" => Some(Self::Spigot),
            "barrel_bung" => Some(Self::Bung),
            _ => None,
        }
    }

    fn tag(self) -> u8 {
        match self {
            Self::Stave(k) => k,
            Self::Core => 20,
            Self::BandTop => 21,
            Self::BandBot => 22,
            Self::LabelFront => 23,
            Self::LabelBack => 24,
            Self::Spigot => 25,
            Self::Bung => 26,
        }
    }
}

struct ParsedBarrelPart {
    kind: BarrelPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedBarrelObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedBarrelPart>,
}

fn parsed_barrel_obj() -> &'static ParsedBarrelObj {
    static CACHE: OnceLock<ParsedBarrelObj> = OnceLock::new();
    CACHE.get_or_init(parse_barrel_obj)
}

fn parse_barrel_obj() -> ParsedBarrelObj {
    let mut positions = Vec::with_capacity(1400);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(BarrelPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in BARREL_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = BarrelPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware smooth normals across curved staves, cooperage bands, curved parchment
        // labels & turned wooden spigot (keeps sharp stave rim ends & flat barrel heads crisp!).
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
            BarrelPartKind::Stave(_) => 0.68,
            BarrelPartKind::BandTop | BarrelPartKind::BandBot => 0.72,
            _ => 0.50,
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
        parts.push(ParsedBarrelPart { kind, tris });
    }

    ParsedBarrelObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Plum Barrel Atlas
//   Region A:  u [0.00..1.00], v [0.000..0.580] — 14 Rough Oak Staves + Baked Nails + Drips
//   Region B:  u [0.00..0.48], v [0.590..1.000] — Torn Aged Parchment Plum Sign Label
//   Region C:  u [0.49..0.82], v [0.590..1.000] — Circular Oak Barrel Top Head + Plum Puddle
//   Region D1: u [0.83..1.00], v [0.590..0.800] — Forged Iron Cooperage Bands + Baked Rivets
//   Region D2: u [0.83..1.00], v [0.800..1.000] — Top: Porous Cork Bung | Bot: Tarnished Brass Tap
// =============================================================================

#[inline]
fn azimuth_front_u(x: f32, y: f32) -> f32 {
    // 0.0 faces -Y (front toward player / Bay #15), 0.25 = +X, 0.50 = +Y back, 0.75 = -X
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

/// Continuous ping-pong triangle wave (`0 -> 1 -> 0`) with `half_periods` (even integer!)
/// around `[0..1]`, giving seam-free periodic wrapping inside sub-atlas regions.
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

/// Analytic outer radius profile matching `r_barrel(z)` in `assets/plum_barrel.sculta`.
#[inline]
fn r_barrel_outer(z: f32) -> f32 {
    1.304 - 0.113 * z - 0.212 * z * z + 0.026 * z * z * z + 0.014 * z * z * z * z
}

/// Signed azimuth offset `du` from stave `k`'s center `u_mid = (k + 0.5) / 14`,
/// wrapped cleanly into `[-0.5, +0.5]` so staves straddling `u = 0/1` never seam-jump.
#[inline]
fn stave_du(x: f32, y: f32, u_mid: f32) -> f32 {
    let mut du = azimuth_front_u(x, y) - u_mid;
    if du > 0.5 {
        du -= 1.0;
    } else if du < -0.5 {
        du += 1.0;
    }
    du
}

fn compute_band_uvs(is_top: bool, p: [Vec3; 3], face_n: Vec3) -> [[f32; 2]; 3] {
    // 24-segment bands = exact multiple of 12 half-periods: each triangle spans at most
    // half a period (0.5) strictly inside one monotonic ramp, with ZERO fold crossing!
    let mut u_a = [
        azimuth_front_u(p[0].x, p[0].y),
        azimuth_front_u(p[1].x, p[1].y),
        azimuth_front_u(p[2].x, p[2].y),
    ];
    let lo = u_a[0].min(u_a[1]).min(u_a[2]);
    let hi = u_a[0].max(u_a[1]).max(u_a[2]);
    if hi - lo > 0.5 {
        for u in &mut u_a {
            if *u < 0.5 {
                *u += 1.0;
            }
        }
    }
    let u_mid = (u_a[0] + u_a[1] + u_a[2]) * (1.0 / 3.0);
    let hp = (u_mid * 12.0).floor();
    let even = (hp as i32).rem_euclid(2) == 0;

    let mut out = [[0.0; 2]; 3];
    for i in 0..3 {
        let t_hp = (u_a[i] * 12.0 - hp).clamp(0.0, 1.0);
        let u_tile = if even { t_hp } else { 1.0 - t_hp };
        let u = 0.836 + u_tile * 0.158;

        let v = if face_n.z.abs() > 0.70 {
            // Horizontal top & bottom annular rim faces: map radial thickness across the rim
            // onto the clean rivet-free upper/lower dark forged-iron strip of Region D1 so
            // horizontal band edges have crisp, unstretched forged-iron grain from every angle.
            let (r_in, r_out) = match (is_top, face_n.z > 0.0) {
                (true, true) => (0.892, 0.975),
                (true, false) => (0.955, 1.038),
                (false, true) => (1.095, 1.210),
                (false, false) => (1.015, 1.132),
            };
            let r_t = ((p[i].x.hypot(p[i].y) - r_in) / (r_out - r_in)).clamp(0.04, 0.96);
            if face_n.z > 0.0 {
                0.598 + r_t * 0.032
            } else {
                0.762 + r_t * 0.032
            }
        } else {
            // Outer, inner & chamfered faces: un-tilt each ring's crooked plane back to local Z
            // so all 12 baked rivets stay centered vertically all the way around 360 degrees.
            let v_t = if is_top {
                let z_local = p[i].z - (p[i].x * 0.02094 + p[i].y * 0.02618);
                ((1.238 - z_local) / 0.194).clamp(0.02, 0.98)
            } else {
                let z_local = p[i].z + (p[i].x * 0.02618 + p[i].y * 0.02443);
                ((-1.090 - z_local) / 0.230).clamp(0.02, 0.98)
            };
            0.596 + v_t * 0.198
        };
        out[i] = [u, v];
    }
    out
}

fn compute_barrel_tri_uvs(kind: BarrelPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);
    let face_n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(navg);

    match kind {
        BarrelPartKind::Stave(idx) => {
            let k = idx as f32;
            let u_mid = (k + 0.5) / STAVE_COUNT as f32;
            let half_w = 0.5 / STAVE_COUNT as f32;
            let rad_dir = Vec3::new(c.x, c.y, 0.0).normalize_or(Vec3::NEG_Y);
            let radial_dot = face_n.dot(rad_dir).abs();
            let mut out = [[0.0; 2]; 3];

            if face_n.z.abs() > 0.65 {
                // Cut top & bottom end-grain caps of this continuous stave plank:
                // preserve exact stave k's lumber tone & width, map radial thickness into V
                // so flat saw-cut ends have crisp unstretched wood grain!
                let is_top_end = face_n.z > 0.0;
                for i in 0..3 {
                    let du = stave_du(p[i].x, p[i].y, u_mid).clamp(-half_w * 0.88, half_w * 0.88);
                    let r_t = ((r_barrel_outer(p[i].z) - p[i].x.hypot(p[i].y)) / 0.105).clamp(0.0, 1.0);
                    let v = if is_top_end {
                        0.008 + r_t * 0.028
                    } else {
                        0.570 - r_t * 0.028
                    };
                    out[i] = [u_mid + du, v];
                }
            } else if radial_dot < 0.45 {
                // Exposed radial side-thickness walls where taller staves step above neighbors
                // or flank the broken bottom-front notch: map radial depth cleanly across stave k's
                // wood interior so vertical grain continues with 1:1 texel density and zero seam smear.
                let is_left_side = stave_du(c.x, c.y, u_mid) < 0.0;
                for i in 0..3 {
                    let r_t = ((r_barrel_outer(p[i].z) - p[i].x.hypot(p[i].y)) / 0.105).clamp(0.0, 1.0);
                    let u_local = if is_left_side {
                        (k + 0.14 + r_t * 0.24) / STAVE_COUNT as f32
                    } else {
                        (k + 0.86 - r_t * 0.24) / STAVE_COUNT as f32
                    };
                    let tv = ((1.56 - p[i].z) / 3.12).clamp(0.0, 1.0);
                    out[i] = [u_local, 0.006 + tv * 0.568];
                }
            } else {
                // Continuous curved outer belly & inner mouth wall of stave k -> Region A:
                // aligns 1:1 with stave k's grooves and flows uninterrupted from bottom foot to top edge!
                for i in 0..3 {
                    let du = stave_du(p[i].x, p[i].y, u_mid).clamp(-half_w, half_w);
                    let tv = ((1.56 - p[i].z) / 3.12).clamp(0.0, 1.0);
                    out[i] = [u_mid + du, 0.006 + tv * 0.568];
                }
            }
            out
        }
        BarrelPartKind::Core => {
            // Recessed circular oak top cavity head (`z ≈ +1.235`) & underside head (`z ≈ -1.345`) -> Region C
            if face_n.z.abs() > 0.65 {
                let r_head = if face_n.z > 0.0 { 0.83 } else { 0.95 };
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let sx = (p[i].x / r_head).clamp(-1.0, 1.0);
                    let sy = (p[i].y / r_head).clamp(-1.0, 1.0);
                    out[i] = [0.655 + sx * 0.155, 0.795 + sy * 0.195];
                }
                out
            } else {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let tv = ((1.56 - p[i].z) / 3.12).clamp(0.0, 1.0);
                    out[i] = [azimuth_front_u(p[i].x, p[i].y), 0.006 + tv * 0.568];
                }
                unwrap_tri_u(&mut out);
                out
            }
        }
        BarrelPartKind::BandTop => compute_band_uvs(true, p, face_n),
        BarrelPartKind::BandBot => compute_band_uvs(false, p, face_n),
        BarrelPartKind::LabelFront | BarrelPartKind::LabelBack => {
            // Front (-Y) and Back (+Y) proud curved parchment plaques -> Region B
            // (`u 0.006..0.474, v 0.596..0.994`), right-side-up facing outward on BOTH sides!
            let is_front = matches!(kind, BarrelPartKind::LabelFront);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                // On front (-Y) viewer looks toward +Y so +X is to the right -> lu increases with +X.
                // On back (+Y) viewer looks toward -Y so -X is to the right -> lu increases with -X.
                let x_view = if is_front { p[i].x } else { -p[i].x };
                let lu = ((x_view + 0.58) / 1.16).clamp(0.01, 0.99);
                let lv = ((0.56 - p[i].z) / 1.13).clamp(0.01, 0.99);
                out[i] = [0.006 + lu * 0.468, 0.596 + lv * 0.398];
            }
            out
        }
        BarrelPartKind::Bung => {
            // Top cork bung -> Region D2-top (`v 0.806..0.896`, natural cork + wine-stained lower rim)
            let mut out = [[0.0; 2]; 3];
            if face_n.z.abs() > 0.65 {
                for i in 0..3 {
                    let sx = ((p[i].x - 0.28) / 0.22 + 0.5).clamp(0.04, 0.96);
                    let sy = ((p[i].y + 0.22) / 0.22 + 0.5).clamp(0.04, 0.96);
                    out[i] = [0.836 + sx * 0.158, 0.806 + sy * 0.062];
                }
            } else {
                for i in 0..3 {
                    let u_ang = ((p[i].x - 0.28).atan2(p[i].y + 0.22) / TAU).rem_euclid(1.0);
                    let u_tile = ping_pong_u(u_ang, 2.0);
                    let v_t = ((1.36 - p[i].z) / 0.18).clamp(0.02, 0.98);
                    out[i] = [0.836 + u_tile * 0.158, 0.806 + v_t * 0.090];
                }
            }
            out
        }
        BarrelPartKind::Spigot => {
            // Lower tarnished antique brass tap spigot -> Region D2-bot (`v 0.904..0.994`, stained tip!)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let u_t = ((p[i].x - 0.62) / 0.36).clamp(0.02, 0.98);
                // Lower z = spout tip -> higher v_t (dark plum-juice stain at the bottom of D2-bot!)
                let v_t = ((-0.62 - p[i].z) / 0.39).clamp(0.02, 0.98);
                out[i] = [0.836 + u_t * 0.158, 0.904 + v_t * 0.090];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedBarrelTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("plum barrel PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("plum barrel png buf size")];
    let info = reader.next_frame(&mut buf).expect("plum barrel png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected plum barrel PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_barrel_obj();
    let _ = baked_barrel_textures();
}

fn baked_barrel_textures() -> &'static BakedBarrelTextures {
    static CACHE: OnceLock<BakedBarrelTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(BARREL_ALBEDO_PNG)])
            .expect("plum barrel MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(BARREL_PBR_PNG)])
            .expect("plum barrel MaterialCraft pbr atlas");
        BakedBarrelTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Hoodlum Plum Juice Barrels (`Mic_mBarrel`, `Mic_GlobBarrelIntro`) in a scene.
fn get_or_register_barrel_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == BARREL_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_barrel_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: BARREL_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/plum_barrel_pbr.gf".into(),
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
            emissive_boost: 2.0,
            normal_strength: 1.20,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for any rigid Hoodlum Plum Juice Barrel (`Mic_mBarrel`, `Mic_GlobBarrelIntro`,
/// `objets/plumbarrel.gf`, `81` verts / `158` tris, `0` bones). Skips stub meshes.
pub(super) fn try_build_plum_barrel_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 50 {
        return None;
    }
    let material = get_or_register_barrel_material(scene);
    Some(build_plum_barrel_geometry(material))
}

fn build_plum_barrel_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_barrel_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris * 2);
    let mut normals = Vec::with_capacity(total_tris * 2);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris * 2);

    for part in &parsed.parts {
        let part_tag = part.kind.tag();
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_barrel_tri_uvs(part.kind, p_local, n_local);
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
    fn sculta_plum_barrel_parses_all_21_lean_parts_in_one_draw_and_fits_original_bounds() {
        let parsed = parsed_barrel_obj();
        // 14 continuous wooden staves + core + 2 iron bands + 2 labels + spigot + bung = 21 parts
        assert_eq!(parsed.parts.len(), 21, "expected all 21 Plum Barrel parts (14 continuous staves + 7 hardware parts)");
        let stave_count = parsed.parts.iter().filter(|p| matches!(p.kind, BarrelPartKind::Stave(_))).count();
        assert_eq!(stave_count, STAVE_COUNT, "expected 14 real individual continuous staves");

        let rw = build_plum_barrel_geometry(0);
        assert_eq!(rw.parts.len(), 1, "Plum Barrel must render in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!((1_500..=3_200).contains(&tris), "expected lean ~2,610-tri Plum Barrel, got {tris}");
        assert!(rw.weights.is_empty(), "Plum Barrel is a rigid 0-bone mesh");

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &rw.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // Original `Mic_mBarrel` bounds: X/Y [-1.321..+1.321], Z [-1.553..+1.553]
        assert!((lo.z - (-1.553)).abs() < 0.04, "foot must rest near z=-1.553, got {}", lo.z);
        assert!(hi.z > 1.48 && hi.z < 1.65, "uneven top stave peak out of range: {}", hi.z);
        assert!(lo.x > -1.42 && hi.x < 1.42, "X bounds out of range: {}..{}", lo.x, hi.x);
        assert!(lo.y > -1.42 && hi.y < 1.42, "Y bounds out of range: {}..{}", lo.y, hi.y);
    }

    #[test]
    fn continuous_staves_and_metal_bands_have_no_stretching_or_tacked_rim_chunks() {
        let parsed = parsed_barrel_obj();

        // 1. Verify all 14 staves are genuine continuous bottom-to-top planks with organic top/bottom variation
        let mut min_top = f32::INFINITY;
        let mut max_top = f32::NEG_INFINITY;
        let mut short_bot_staves = 0usize;
        for part in &parsed.parts {
            if let BarrelPartKind::Stave(_) = part.kind {
                let mut z_lo = f32::INFINITY;
                let mut z_hi = f32::NEG_INFINITY;
                for tri in &part.tris {
                    for &(vi, _) in tri {
                        let z = parsed.positions[vi].z;
                        z_lo = z_lo.min(z);
                        z_hi = z_hi.max(z);
                    }
                }
                assert!(
                    z_hi - z_lo > 2.65,
                    "every stave must run continuously from bottom foot to top rim (got {z_lo:.3}..{z_hi:.3})"
                );
                min_top = min_top.min(z_hi);
                max_top = max_top.max(z_hi);
                if z_lo > -1.42 {
                    short_bot_staves += 1;
                }
            }
        }
        assert!(max_top - min_top > 0.16, "expected real uneven stave top heights, got {min_top:.3}..{max_top:.3}");
        assert!(short_bot_staves >= 1, "expected iconic short/broken front-bottom stave notch");

        // 2. Verify every triangle of both 24-segment iron bands has unstretched U & non-degenerate rim V
        for part in &parsed.parts {
            if matches!(part.kind, BarrelPartKind::BandTop | BarrelPartKind::BandBot) {
                for &tri in &part.tris {
                    let p = [parsed.positions[tri[0].0], parsed.positions[tri[1].0], parsed.positions[tri[2].0]];
                    let n = [tri[0].1, tri[1].1, tri[2].1];
                    let uvs = compute_barrel_tri_uvs(part.kind, p, n);
                    let mut ua = [
                        azimuth_front_u(p[0].x, p[0].y),
                        azimuth_front_u(p[1].x, p[1].y),
                        azimuth_front_u(p[2].x, p[2].y),
                    ];
                    let alo = ua[0].min(ua[1]).min(ua[2]);
                    let ahi = ua[0].max(ua[1]).max(ua[2]);
                    if ahi - alo > 0.5 {
                        for u in &mut ua {
                            if *u < 0.5 {
                                *u += 1.0;
                            }
                        }
                    }
                    let dang = ua[0].max(ua[1]).max(ua[2]) - ua[0].min(ua[1]).min(ua[2]);
                    if dang > 1e-4 {
                        let du_tile = (uvs[0][0].max(uvs[1][0]).max(uvs[2][0])
                            - uvs[0][0].min(uvs[1][0]).min(uvs[2][0]))
                            / 0.158;
                        let ratio = du_tile / (dang * 12.0);
                        assert!(
                            ratio > 0.90,
                            "metal band segment stretched on {:?}: U ratio={ratio:.3}",
                            part.kind
                        );
                    }
                    let face_n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
                    if face_n.z.abs() > 0.70 {
                        let dv = uvs[0][1].max(uvs[1][1]).max(uvs[2][1])
                            - uvs[0][1].min(uvs[1][1]).min(uvs[2][1]);
                        assert!(
                            dv > 0.015,
                            "horizontal metal band rim face has collapsed V (dv={dv:.4}) on {:?}",
                            part.kind
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn materialcraft_plum_barrel_atlas_has_wood_iron_parchment_and_plum_sign() {
        let baked = baked_barrel_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let metallic_iron = p.chunks_exact(4).filter(|px| px[2] > 140).count();
        let rough_wood_parch = p.chunks_exact(4).filter(|px| px[3] > 155).count();
        let purple_plum_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 55 && px[2] > 70 && px[2] > px[1] + 25)
            .count();
        let leaf_green_px = a
            .chunks_exact(4)
            .filter(|px| px[1] > 105 && px[1] > px[0] + 25 && px[1] > px[2] + 35)
            .count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        assert!(metallic_iron > 18_000, "expected forged iron bands & baked rusty nails, got {metallic_iron}");
        assert!(rough_wood_parch > 600_000, "expected matte oak staves & parchment, got {rough_wood_parch}");
        assert!(purple_plum_px > 20_000, "expected hand-painted purple plum & juice stains, got {purple_plum_px}");
        assert!(leaf_green_px > 8_000, "expected hand-painted green plum leaves, got {leaf_green_px}");
        assert!(tilted_normals > 45_000, "expected stave seams, baked nails & MaterialCraft relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_plum_barrel_closeup_and_wood11_check() {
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
            label: Some("plum_barrel_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("BARREL_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("plum_barrel_target"),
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
            .find(|i| i.internal_name == "Mic_mBarrel")
            .expect("Plum Barrel bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            bay.modern_tris > 1_500 && bay.orig_tris == 158,
            "unexpected Plum Barrel bay tris: orig={} modern={}",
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save barrel preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(-0.95, -3.55, 0.15), c + Vec3::new(0.0, 0.0, -0.05));
        let cam_front_34 = look_at(c + Vec3::new(2.05, -3.55, 0.65), c + Vec3::new(0.0, 0.0, -0.05));
        let cam_side_back = look_at(c + Vec3::new(-2.85, 2.75, 0.75), c);
        let cam_top = look_at(c + Vec3::new(0.45, -2.55, 3.05), c + Vec3::new(0.0, 0.0, 0.85));
        let cam_macro = look_at(c + Vec3::new(0.45, -2.55, -0.25), c + Vec3::new(0.25, -0.80, -0.28));

        render_shot(&mut renderer, &mut scene, &cam_front, true, preview_dir.as_deref().map(|d| d.join("ingame_barrel_front.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_front_34, true, preview_dir.as_deref().map(|d| d.join("ingame_barrel_front_34.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_side_back, true, preview_dir.as_deref().map(|d| d.join("ingame_barrel_back_34.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_top, true, preview_dir.as_deref().map(|d| d.join("ingame_barrel_top.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_macro, true, preview_dir.as_deref().map(|d| d.join("ingame_barrel_macro.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &cam_front_34, false, preview_dir.as_deref().map(|d| d.join("ingame_barrel_classic.png")).as_deref());

        // Also confirm real campaign `wood_11` (`Mic_mBarrel`) and `intro_15` (`Mic_GlobBarrelIntro`) both hook cleanly!
        for lvl_name in ["wood_11", "intro_15"] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
            let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
            assert!(
                lvl_data.textures.iter().any(|t| t.path == BARREL_ALBEDO_TEX_PATH),
                "{lvl_name} must register the upgraded Plum Barrel MaterialCraft PBR texture!"
            );
        }
    }
}
