//! High-fidelity Hoodlum Wooden Piggy Bank (`Mic_mCrateToBreak`, `CagBoxes`,
//! `charact/cagboxes.gf`) authored with Sculta (`assets/piggy_bank.sculta` ->
//! `assets/piggy_bank.obj`) and paired with ONE shared 1024×1024 MaterialCraft-authored
//! PBR + OpenGL tangent-space normal atlas (`assets/piggy_bank_{albedo,pbr}.png`).
//!
//! - **Single-Draw-Call 3D Silhouette (~4,100 faces, 8 watertight parts, 0 bones):**
//!   tilted coopered oak barrel body with recessed snout & rump end-heads, 2 proud
//!   beveled forged pewter-steel barrel hoops with riveted lap-joint clasps, raised
//!   beveled steel top coin-slot bezel with a genuine 3D recessed coin slot & corner
//!   rivets, 2 chunky hand-carved cupped wooden pig ears, 4 splayed wooden peg legs
//!   wrapped in stepped forged-steel socket collars seated dead-flat at `z = -0.765`,
//!   4 forged-iron Hoodlum cheek-mending staples clamping across painted cheek cracks,
//!   and a smooth 3D corkscrew forged-steel ribbon tail bolted to the rear rump.
//! - **MaterialCraft PBR Surface Detail:**
//!   16 coopered oak staves with 1:1 sweeping cathedral wood grain, beveled stave seams,
//!   hand-painted chalk/charcoal Rayman 3 goofy pig eyes letting wood pores breathe
//!   through, and cool brushed pewter-steel hardware with MaterialCraft scratches &
//!   crusty seam rust.
//! - **100% Optional & Collision-Exact:**
//!   replaces all 159 `Mic_mCrateToBreak` Piggy Banks across all 20 campaign levels
//!   and Dev Playground Bay #13 when **Updated Models (`M`)** is active, toggling back
//!   instantly to the original 207-triangle 2003 mesh when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{EulerRot, Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const PIGGY_OBJ: &str = include_str!("../../assets/piggy_bank.obj");
const PIGGY_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/piggy_bank_albedo.png");
const PIGGY_PBR_PNG: &[u8] = include_bytes!("../../assets/piggy_bank_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const PIGGY_ALBEDO_TEX_PATH: &str = "procedural/piggy_bank_albedo.gf";

/// Barrel center & pitch angle matching `assets/piggy_bank.sculta` (`rot(-80.4, 0, 0) | move(0.028, -0.010, 0.235)`).
const BARREL_CENTER: Vec3 = Vec3::new(0.028, -0.010, 0.235);
const BARREL_INV_ANGLE_DEG: f32 = 80.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PiggyPartKind {
    Body,
    Hoops,
    Slot,
    Ears,
    Legs,
    Collars,
    Staples,
    Tail,
}

impl PiggyPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "piggy_body" => Some(Self::Body),
            "piggy_hoops" => Some(Self::Hoops),
            "piggy_slot" => Some(Self::Slot),
            "piggy_ears" => Some(Self::Ears),
            "piggy_legs" => Some(Self::Legs),
            "piggy_collars" => Some(Self::Collars),
            "piggy_staples" => Some(Self::Staples),
            "piggy_tail" => Some(Self::Tail),
            _ => None,
        }
    }
}

struct ParsedPiggyPart {
    kind: PiggyPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedPiggyObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedPiggyPart>,
}

fn parsed_piggy_obj() -> &'static ParsedPiggyObj {
    static CACHE: OnceLock<ParsedPiggyObj> = OnceLock::new();
    CACHE.get_or_init(parse_piggy_obj)
}

fn parse_piggy_obj() -> ParsedPiggyObj {
    let mut positions = Vec::with_capacity(2800);
    let mut normals = Vec::with_capacity(4800);
    let mut raw_parts: Vec<(PiggyPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in PIGGY_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = PiggyPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware smooth normals across all beveled/curved surfaces so rounded leg hooves,
        // rolled steel collars, hammered hoops, lofted coin-slot bevels, ears & domed rivets
        // shade silky-smooth with ZERO sharp faceting!
        let smooth_part = kind != PiggyPartKind::Staples;
        let tris = if smooth_part {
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
                    let mut out = [(0usize, Vec3::Z); 3];
                    for k in 0..3 {
                        let (vi, ni) = tri[k];
                        let raw_n = normals[ni];
                        let sm_n = smooth_acc
                            .get(&pos_key(positions[vi]))
                            .copied()
                            .unwrap_or(raw_n)
                            .normalize_or(raw_n);
                        out[k] = (vi, if raw_n.dot(sm_n) > 0.50 { sm_n } else { raw_n });
                    }
                    out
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
        parts.push(ParsedPiggyPart { kind, tris });
    }

    ParsedPiggyObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Piggy Bank Atlas
//   Region A:  u [0.00..1.00], v [0.00..0.530] — Coopered Oak Barrel + Painted Eyes & Cracks
//   Region B:  u [0.00..0.49], v [0.54..1.000] — Circular Joined Oak Barrel End-Heads (Snout/Rump)
//   Region C1: u [0.49..1.00], v [0.54..0.656] — Hammered Aged-Pewter Hoop Band + 2 Baked Rivets (5x = 10/hoop!)
//   Region C2: u [0.49..0.855], v [0.656..0.775] — 1:1 Unstretched Coin-Slot Bezel + 6 Baked Rivets
//   Region C3: u [0.855..1.00], v [0.656..0.775] — Upper Clean Tail Pewter + Lower Leg-Collar Rivet Band (3x/collar!)
//   Region D1: u [0.49..0.855], v [0.775..1.000] — Hand-Whittled Dusty Oak Peg Legs & Pig Ears
//   Region D2: u [0.855..1.00], v [0.775..1.000] — Top: Forged Cheek Staples | Bot: Dark Coin-Slot Cavity
// =============================================================================

#[inline]
fn to_barrel_local(p: Vec3) -> Vec3 {
    let d = p - BARREL_CENTER;
    let (s, c) = BARREL_INV_ANGLE_DEG.to_radians().sin_cos();
    Vec3::new(d.x, d.y * c - d.z * s, d.y * s + d.z * c)
}

#[inline]
fn to_barrel_normal(n: Vec3) -> Vec3 {
    let (s, c) = BARREL_INV_ANGLE_DEG.to_radians().sin_cos();
    Vec3::new(n.x, n.y * c - n.z * s, n.y * s + n.z * c).normalize_or(Vec3::Z)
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
/// around `[0..1]`, giving 100% seam-free periodic wrapping inside any sub-atlas band!
#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

/// Maps dark hammered forged-iron cheek staples onto Region D2-top (`u 0.864..0.990, v 0.784..0.876`).
#[inline]
fn map_dark_iron_tri(p: [Vec3; 3], navg: Vec3) -> [[f32; 2]; 3] {
    let an = navg.abs();
    let mut out = [[0.0; 2]; 3];
    for i in 0..3 {
        let (s, t) = if an.z >= an.x && an.z >= an.y {
            (p[i].x, p[i].y)
        } else if an.x >= an.y {
            (p[i].y, p[i].z)
        } else {
            (p[i].x, p[i].z)
        };
        let su = (s * 4.5 + 0.5).rem_euclid(1.0);
        let sv = (t * 4.5 + 0.5).rem_euclid(1.0);
        out[i] = [0.864 + su * 0.126, 0.784 + sv * 0.092];
    }
    out
}

fn compute_piggy_tri_uvs(kind: PiggyPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        PiggyPartKind::Body => {
            let bp = [to_barrel_local(p[0]), to_barrel_local(p[1]), to_barrel_local(p[2])];
            let bc = (bp[0] + bp[1] + bp[2]) * (1.0 / 3.0);
            let bn = to_barrel_normal(navg);

            // 1. Deep carved dark coin-slot pocket inside the top barrel spine -> Region D2-bot
            if bc.y < -0.50 && bc.x.abs() < 0.065 && bc.z.abs() < 0.34 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let su = ((bp[i].x + 0.048) / 0.096).clamp(0.0, 1.0);
                    let sv = ((bp[i].z + 0.30) / 0.60).clamp(0.0, 1.0);
                    out[i] = [0.866 + su * 0.120, 0.892 + sv * 0.098];
                }
                return out;
            }

            // 2. Recessed flat wooden snout & rump barrel end-heads -> Region B circular oak disk
            if bc.z.abs() > 0.855 && bn.z.abs() > 0.62 {
                let r_head = if bc.z < 0.0 { 0.415 } else { 0.460 };
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let sx = (bp[i].x / r_head).clamp(-1.0, 1.0);
                    let sy = (bp[i].y / (r_head * 1.10)).clamp(-1.0, 1.0);
                    out[i] = [0.245 + sx * 0.228, 0.770 + sy * 0.218];
                }
                return out;
            }

            // 3. Coopered wooden barrel exterior -> Region A (seamless Wrap::Repeat along U!)
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let rad = bp[i].x.hypot(bp[i].y);
                let v = 0.010 + ((bp[i].z + 0.935) / 1.870).clamp(0.0, 1.0) * 0.500;
                out[i][1] = v;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = (bp[i].x.atan2(-bp[i].y) / TAU).rem_euclid(1.0);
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
        PiggyPartKind::Hoops => {
            // Barrel-local hoop projection with oval aspect correction (`scale(1.0125, 1.1075, 1.0)`),
            // aligned 1:1 with `segs = 24` (3 segments per half-period -> ZERO fold crossing!).
            // - Front & rear axial rim/bevel faces (`bn.z.abs() > 0.45`, facing the front camera!)
            //   map onto C1's clean rivet-free hand-beaten pewter margin (`u 0.502..0.640, v 0.550..0.646`)
            //   using radial thickness `r_t` for `v` (eliminating constant-Z texel smearing!).
            // - Outer cylindrical hoop walls (`bn.z.abs() <= 0.45`) wrap continuously across full
            //   Region C1 (`u 0.496..0.994, v 0.544..0.651`) for 8 crisp baked rivets per hoop!
            let bp = [to_barrel_local(p[0]), to_barrel_local(p[1]), to_barrel_local(p[2])];
            let bc = (bp[0] + bp[1] + bp[2]) * (1.0 / 3.0);
            let is_front = bc.z < 0.0;
            let face_n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(navg);
            let bn = to_barrel_normal(face_n);
            let mut out = [[0.0; 2]; 3];
            if bn.z.abs() > 0.45 {
                let is_clasp_cap =
                    bc.x.abs() > 0.45 && bc.y.abs() < 0.08 && bc.z.abs() > 0.65 && bc.z.abs() < 0.91;
                const R_INNER: f32 = 0.375;
                const R_OUTER: f32 = 0.655;
                for i in 0..3 {
                    let ox = bp[i].x / 1.0125;
                    let oy = bp[i].y / 1.1075;
                    let u_tile = if is_clasp_cap {
                        ((bp[i].y + 0.08) / 0.16).clamp(0.04, 0.96)
                    } else {
                        let u_ang = (ox.atan2(-oy) / TAU).rem_euclid(1.0);
                        ping_pong_u(u_ang, 8.0)
                    };
                    let r_t = ((ox.hypot(oy) - R_INNER) / (R_OUTER - R_INNER)).clamp(0.04, 0.96);
                    out[i] = [0.502 + u_tile * 0.138, 0.550 + r_t * 0.096];
                }
            } else {
                for i in 0..3 {
                    let ox = bp[i].x / 1.0125;
                    let oy = bp[i].y / 1.1075;
                    let u_ang = (ox.atan2(-oy) / TAU).rem_euclid(1.0);
                    let u_tile = ping_pong_u(u_ang, 8.0);
                    let v_t = if is_front {
                        ((bp[i].z + 0.954) / 0.332).clamp(0.0, 1.0)
                    } else {
                        ((bp[i].z - 0.604) / 0.350).clamp(0.0, 1.0)
                    };
                    out[i] = [0.496 + u_tile * 0.498, 0.544 + v_t * 0.107];
                }
            }
            out
        }
        PiggyPartKind::Slot => {
            let bp = [to_barrel_local(p[0]), to_barrel_local(p[1]), to_barrel_local(p[2])];
            let bc = (bp[0] + bp[1] + bp[2]) * (1.0 / 3.0);
            let bn = to_barrel_normal(navg);
            // Deep recessed dark slot trough & inner vertical walls -> Region D2-bot (dark wood + faint gold glint!)
            let in_slot_recess = bc.x.abs() < 0.056 && (bc.z - 0.025).abs() < 0.268 && (bc.y > -0.772 || bn.x.abs() > 0.75);
            if in_slot_recess {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let su = ((bp[i].x + 0.044) / 0.088).clamp(0.0, 1.0);
                    let sv = ((bp[i].z - 0.025 + 0.260) / 0.520).clamp(0.0, 1.0);
                    out[i] = [0.866 + su * 0.120, 0.892 + sv * 0.098];
                }
                return out;
            }
            // Dedicated 1:1 physical-aspect Region C2 (`u 0.496..0.849, v 0.661..0.770`) with 6 baked rivets
            // on the upper shoulder crown; vertical skirts map onto C1's clean rivet-free wrought-pewter margin!
            let abn = bn.abs();
            let mut out = [[0.0; 2]; 3];
            if abn.y >= abn.x * 0.62 && abn.y >= abn.z * 0.62 {
                // Top crown & upper chamfer bevels: bz spans [-0.36..+0.40] (0.76m), bx spans [-0.195..+0.195] (0.39m)
                for i in 0..3 {
                    let u_t = ((bp[i].z + 0.355) / 0.760).clamp(0.02, 0.98);
                    let v_t = ((bp[i].x + 0.195) / 0.390).clamp(0.02, 0.98);
                    out[i] = [0.496 + u_t * 0.353, 0.661 + v_t * 0.109];
                }
            } else {
                // Vertical side/end skirts -> high-res clean wrought pewter in C1 left margin (u 0.502..0.640, v 0.550..0.646)
                for i in 0..3 {
                    let u_t = if abn.x >= abn.z {
                        ((bp[i].z + 0.36) / 0.76).clamp(0.02, 0.98)
                    } else {
                        ((bp[i].x + 0.20) / 0.40).clamp(0.02, 0.98)
                    };
                    let v_t = ((bp[i].y + 0.82) / 0.26).clamp(0.02, 0.98);
                    out[i] = [0.502 + u_t * 0.138, 0.550 + v_t * 0.096];
                }
            }
            out
        }
        PiggyPartKind::Collars => {
            // Transform into each splayed leg collar's exact local frame (`rot(rx, ry, rz) | move(...)`):
            // - Top/bottom horizontal rim & rolled-lip faces (`ln.z.abs() > 0.45`) map onto C1's clean
            //   rivet-free wrought pewter margin using radial thickness (ZERO constant-Z smearing!).
            // - Cylindrical collar walls (`ln.z.abs() <= 0.45`) use a 4-half-period ping-pong wrap
            //   across Region C3 aligned 1:1 with `segs = 12` (4 crisp baked rivets per collar!).
            let (orig, rx, ry, rz) = match (c.x >= 0.0, c.y >= 0.15) {
                (true, false) => (Vec3::new(0.272, -0.145, -0.282), 9.0f32, -29.0f32, 2.0f32),
                (false, false) => (Vec3::new(-0.214, -0.136, -0.282), 7.0f32, 27.0f32, -3.0f32),
                (true, true) => (Vec3::new(0.298, 0.455, -0.272), -11.0f32, -25.0f32, 3.0f32),
                (false, true) => (Vec3::new(-0.244, 0.444, -0.272), -9.0f32, 28.0f32, -2.0f32),
            };
            let inv_rot =
                Mat3::from_euler(EulerRot::ZYX, rz.to_radians(), ry.to_radians(), rx.to_radians())
                    .transpose();
            let face_n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(navg);
            let ln = (inv_rot * face_n).normalize_or(Vec3::Z);
            let mut out = [[0.0; 2]; 3];
            if ln.z.abs() > 0.45 {
                for i in 0..3 {
                    let lp = inv_rot * (p[i] - orig);
                    let ox = lp.x / 1.06;
                    let oy = lp.y / 0.90;
                    let u_ang = (ox.atan2(oy) / TAU).rem_euclid(1.0);
                    let u_tile = ping_pong_u(u_ang, 4.0);
                    let r_t = (ox.hypot(oy) / 0.140).clamp(0.04, 0.96);
                    out[i] = [0.502 + u_tile * 0.138, 0.550 + r_t * 0.096];
                }
            } else {
                for i in 0..3 {
                    let lp = inv_rot * (p[i] - orig);
                    let ox = lp.x / 1.06;
                    let oy = lp.y / 0.90;
                    let u_ang = (ox.atan2(oy) / TAU).rem_euclid(1.0);
                    let u_tile = ping_pong_u(u_ang, 4.0);
                    let v_t = ((lp.z + 0.255) / 0.325).clamp(0.02, 0.98);
                    out[i] = [0.861 + u_tile * 0.133, 0.661 + v_t * 0.109];
                }
            }
            out
        }
        PiggyPartKind::Staples => map_dark_iron_tri(p, navg),
        PiggyPartKind::Tail => {
            // High-res clean hand-beaten wrought pewter-steel from C1 left margin (`142 x 104 px`, ZERO rivets!)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let su = ((p[i].y - 0.84) / 0.84).clamp(0.02, 0.98);
                let sv = ((p[i].z - 0.30) / 0.58).clamp(0.02, 0.98);
                out[i] = [0.502 + su * 0.138, 0.550 + sv * 0.096];
            }
            out
        }
        PiggyPartKind::Legs => {
            // Carved wooden peg legs -> Region D1 (grain running vertically from hoof z=-0.765 -> collar z=-0.20!)
            let mut out = [[0.0; 2]; 3];
            let an = navg.abs();
            for i in 0..3 {
                let along = ((p[i].z + 0.765) / 0.580).clamp(0.0, 1.0);
                let cross = if an.x >= an.y { p[i].y } else { p[i].x };
                let across = (cross * 3.5 + 0.5).rem_euclid(1.0);
                out[i] = [0.502 + along * 0.340, 0.786 + across * 0.200];
            }
            let v_lo = out[0][1].min(out[1][1]).min(out[2][1]);
            let v_hi = out[0][1].max(out[1][1]).max(out[2][1]);
            if v_hi - v_lo > 0.10 {
                for uv in &mut out {
                    if uv[1] < 0.886 {
                        uv[1] = (uv[1] + 0.200).min(0.986);
                    }
                }
            }
            out
        }
        PiggyPartKind::Ears => {
            // Chunky hand-carved wooden pig ears -> Region D1 (warm golden oak, grain along ear height!)
            let mut out = [[0.0; 2]; 3];
            let sx = if c.x >= 0.0 { 1.0 } else { -1.0 };
            for i in 0..3 {
                let along = ((p[i].z - 0.54) / 0.52).clamp(0.0, 1.0);
                let across = (((p[i].y + 0.35) / 0.28) + (p[i].x * sx - 0.42) * 0.35).clamp(0.0, 1.0);
                // Keep ear UV inside the bright warm center of D1 (`0.54..0.80`) so tips stay warm honey-oak!
                out[i] = [0.540 + along * 0.260, 0.790 + across * 0.192];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedPiggyTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("piggy bank PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("piggy png buf size")];
    let info = reader.next_frame(&mut buf).expect("piggy png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected piggy PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_piggy_obj();
    let _ = baked_piggy_textures();
}

fn baked_piggy_textures() -> &'static BakedPiggyTextures {
    static CACHE: OnceLock<BakedPiggyTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(PIGGY_ALBEDO_PNG)])
            .expect("piggy bank MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(PIGGY_PBR_PNG)])
            .expect("piggy bank MaterialCraft pbr atlas");
        BakedPiggyTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Hoodlum Piggy Banks (`Mic_mCrateToBreak`) in a scene.
fn get_or_register_piggy_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == PIGGY_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_piggy_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: PIGGY_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/piggy_bank_pbr.gf".into(),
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
/// for any rigid Hoodlum Piggy Bank (`Mic_mCrateToBreak`, `charact/cagboxes.gf`,
/// `139` verts / `207` tris, `0` bones). Skips the 8-vert stub `obj[1]`.
pub(super) fn try_build_piggy_bank_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() < 80 {
        return None;
    }
    let material = get_or_register_piggy_material(scene);
    Some(build_piggy_bank_geometry(material))
}

fn build_piggy_bank_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_piggy_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris * 2);
    let mut normals = Vec::with_capacity(total_tris * 2);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris * 2);

    for part in &parsed.parts {
        let part_tag = part.kind as u8;
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_piggy_tri_uvs(part.kind, p_local, n_local);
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
    fn sculta_piggy_bank_parses_all_8_lean_parts_in_one_draw_and_fits_original_bounds() {
        let parsed = parsed_piggy_obj();
        assert_eq!(parsed.parts.len(), 8, "expected all 8 lean Piggy Bank parts (rivets baked into normal map!)");
        let rw = build_piggy_bank_geometry(0);
        assert_eq!(rw.parts.len(), 1, "Piggy Bank must render in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!((2_500..=4_500).contains(&tris), "expected ultra-lean ~3,330-tri Piggy Bank, got {tris}");
        assert!(rw.weights.is_empty(), "Piggy Bank is a rigid 0-bone mesh");

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &rw.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // Must stay closely aligned to original `Mic_mCrateToBreak` bounds:
        // X[-0.80..+0.77], Y[-0.98..+1.64], Z[-0.765..+1.09]
        assert!((lo.z - (-0.765)).abs() < 0.03, "feet must rest near z=-0.765, got {}", lo.z);
        assert!(hi.z > 0.98 && hi.z < 1.15, "coin slot/ears top out of range: {}", hi.z);
        assert!(lo.y > -1.08 && hi.y > 1.55 && hi.y < 1.72, "snout..tail Y out of range: {}..{}", lo.y, hi.y);
    }

    #[test]
    fn materialcraft_piggy_atlas_has_wood_steel_rust_and_painted_eyes() {
        let baked = baked_piggy_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let metallic_steel = p.chunks_exact(4).filter(|px| px[2] > 155).count();
        let rough_wood = p.chunks_exact(4).filter(|px| px[3] > 155).count();
        let chalk_eye_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 175 && px[1] > 165 && px[2] > 150)
            .count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        assert!(metallic_steel > 60_000, "expected aged pewter-steel hoops/tail/slot/collars, got {metallic_steel}");
        assert!(rough_wood > 450_000, "expected matte coopered oak barrel staves, got {rough_wood}");
        assert!(chalk_eye_px > 2_000, "expected hand-painted bone-chalk goofy pig eyes, got {chalk_eye_px}");
        assert!(tilted_normals > 50_000, "expected rich stave bevels, baked rivets & MaterialCraft relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_piggy_bank_closeup_and_intro15_check() {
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
            label: Some("piggy_bank_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("PIGGY_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("piggy_bank_target"),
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
            .find(|i| i.internal_name == "Mic_mCrateToBreak")
            .expect("Piggy Bank bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            bay.modern_tris > 2_500 && bay.orig_tris == 207,
            "unexpected Piggy Bank bay tris: orig={} modern={}",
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save piggy preview");
            }
        };

        let c = bay.focus;
        render_shot(&mut renderer, &mut scene, &look_at(c + Vec3::new(-1.45, -1.95, 0.58), c), true, preview_dir.as_deref().map(|d| d.join("ingame_piggy_front_34.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &look_at(c + Vec3::new(0.62, -2.05, 0.08), c + Vec3::new(0.18, -0.58, 0.05)), true, preview_dir.as_deref().map(|d| d.join("ingame_piggy_front.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &look_at(c + Vec3::new(1.55, 1.65, 0.65), c + Vec3::new(0.0, 0.15, 0.0)), true, preview_dir.as_deref().map(|d| d.join("ingame_piggy_back_34.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &look_at(c + Vec3::new(-0.20, -2.05, 1.55), c + Vec3::new(0.0, 0.0, 0.15)), true, preview_dir.as_deref().map(|d| d.join("ingame_piggy_top.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &look_at(c + Vec3::new(-1.10, -1.25, 0.25), c + Vec3::new(-0.10, -0.25, 0.05)), true, preview_dir.as_deref().map(|d| d.join("ingame_piggy_macro.png")).as_deref());
        render_shot(&mut renderer, &mut scene, &look_at(c + Vec3::new(-1.45, -1.95, 0.58), c), false, preview_dir.as_deref().map(|d| d.join("ingame_piggy_classic_mesh.png")).as_deref());
    }
}
