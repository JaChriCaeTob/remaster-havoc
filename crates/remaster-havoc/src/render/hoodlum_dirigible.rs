//! High-fidelity Hoodlum Dirigible (`YAM_mDirigible2` obj[0], `charact/dirigible.gf`,
//! `wood_11` / `wood_10` / `moor_30` / `knaar_10` / `knaar_70`, Dev Playground Bay #34)
//! authored with Sculta (`assets/hoodlum_dirigible.sculta` -> `assets/hoodlum_dirigible.obj`)
//! and paired with ONE shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space
//! normal atlas (`assets/hoodlum_dirigible_{albedo,pbr}.png`).
//!
//! - **Performance-Baked Lean 10-Bone Silhouette (4,042 tris, 25 watertight parts, 1 single opaque draw call):**
//!   exact original `orig_obj0.obj` rest-space bounds
//!   (`X[-8.31..+8.29]`, `Y[-13.99..+14.38]`, `Z[-16.37..+8.25]`):
//!   - **Gasbag (`bones 4 -> 3 -> 0 -> 1 -> 2` along Y):** plump 8-gore quilted slightly
//!     lopsided blimp envelope with gentle dorsal lift, gathered ruffled terracotta belly
//!     valve skirt cinched by braided hemp (`bone[0]`), riveted galvanized steel nose &
//!     tail hub caps (`bone[4]`, `bone[2]`), and 4 flush curved flank anchor grommets
//!     (`bone[3]` fore, `bone[1]` aft).
//!   - **Slung Wooden Airship Gondola (`bone[9]`):** hollow hand-built planked oak rowboat
//!     hull with sharp upturned bow prow & riveted steel armor shoe, interior floorboards &
//!     2 planked cross-thwart benches, curved riveted steel flank rub-rails & raised midship
//!     portholes, curved keel timber, and iconic twin upturned wooden stern posts.
//!   - **Suspension Rigging (`bones 3/1 -> 9` smooth blend):** 4 taut continuous braided
//!     hemp cables with chunky flared upper anchor collars & hanging lower knots linking the
//!     gasbag belly cleanly to the swaying gondola gunwales.
//!   - **Swinging Bow Lantern (`bone[8]`):** iconic octagonal pagoda-hooded forged-iron
//!     Hoodlum lantern hanging on a long suspension rod from the front belly with warm
//!     candlelit glowing amber glass panes & pointed finial.
//!   - **Tail Boom Frame & Articulated Rudder Sail (`bones 7 -> 5 -> 6`):** 4 crossed
//!     hand-hewn tapered timber rigging spars bound by 3 chunky hemp lashing knots (`bone[7]`),
//!     supporting a gently billowing stitched-canvas rudder sail flexing smoothly from
//!     leading edge (`bone[7]`) through mid panel (`bone[5]`) to trailing tip (`bone[6]`).
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   stitched dusty rose-parchment upper canopy & scalloped burnt-terracotta lower skirt
//!   joined by chunky yellow-ochre twine whip-stitches, hand-sewn scrap repair patches &
//!   vertical mends, iconic hand-painted charcoal-indigo spiky Hoodlum face & twin jagged
//!   bat-wing emblems on both flanks, weathered oak gondola planks & axe-split tail spars
//!   (`crate_wood`), hammered galvanized weathered steel with rusty dome rivets
//!   (`metal_weathered`), periodic 3-ply braided hemp rope, and glowing amber lantern glass.
//! - **100% Optional & Skeleton-Exact:**
//!   replaces `YAM_mDirigible2` across campaign levels + Dev Playground Bay #34 when
//!   **Updated Models (`M`)** is active, toggling cleanly back to the original 948-tri
//!   2003 airship when disabled or in Classic (`F1`).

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

const DIRIGIBLE_OBJ: &str = include_str!("../../assets/hoodlum_dirigible.obj");
const DIRIGIBLE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodlum_dirigible_albedo.png");
const DIRIGIBLE_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodlum_dirigible_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const DIRIGIBLE_ALBEDO_TEX_PATH: &str = "procedural/hoodlum_dirigible_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirigiblePartKind {
    Gasbag,
    Gondola,
    Rudder,
    BowRig,
    TailSparMast,
    TailSparBrace,
    TailSparLower,
    TailSparUpper,
    RopeFr,
    RopeFl,
    RopeRr,
    RopeRl,
    RopeBellyCinch,
    LashHub,
    LashUpperFore,
    LashUpperAft,
    IronNoseCap,
    IronTailCap,
    IronAnchorFr,
    IronAnchorFl,
    IronAnchorRr,
    IronAnchorRl,
    IronProwShoe,
    IronGondolaR,
    IronGondolaL,
}

impl DirigiblePartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "dirigible_gasbag" => Some(Self::Gasbag),
            "dirigible_gondola" => Some(Self::Gondola),
            "dirigible_rudder" => Some(Self::Rudder),
            "dirigible_bow_rig" => Some(Self::BowRig),
            "tail_spar_mast" => Some(Self::TailSparMast),
            "tail_spar_brace" => Some(Self::TailSparBrace),
            "tail_spar_lower" => Some(Self::TailSparLower),
            "tail_spar_upper" => Some(Self::TailSparUpper),
            "rope_fr" => Some(Self::RopeFr),
            "rope_fl" => Some(Self::RopeFl),
            "rope_rr" => Some(Self::RopeRr),
            "rope_rl" => Some(Self::RopeRl),
            "rope_belly_cinch" => Some(Self::RopeBellyCinch),
            "lash_hub" => Some(Self::LashHub),
            "lash_upper_fore" => Some(Self::LashUpperFore),
            "lash_upper_aft" => Some(Self::LashUpperAft),
            "iron_nose_cap" => Some(Self::IronNoseCap),
            "iron_tail_cap" => Some(Self::IronTailCap),
            "iron_anchor_fr" => Some(Self::IronAnchorFr),
            "iron_anchor_fl" => Some(Self::IronAnchorFl),
            "iron_anchor_rr" => Some(Self::IronAnchorRr),
            "iron_anchor_rl" => Some(Self::IronAnchorRl),
            "iron_prow_shoe" => Some(Self::IronProwShoe),
            "iron_gondola_r" => Some(Self::IronGondolaR),
            "iron_gondola_l" => Some(Self::IronGondolaL),
            _ => None,
        }
    }

    fn spar_axis(self) -> Option<(Vec3, Vec3)> {
        match self {
            Self::TailSparMast => Some((
                Vec3::new(-0.025, 5.76, -16.35),
                Vec3::new(-0.025, 10.31, -6.56),
            )),
            Self::TailSparBrace => Some((
                Vec3::new(-0.025, 7.18, -13.36),
                Vec3::new(-0.025, 11.02, -9.78),
            )),
            Self::TailSparLower => Some((
                Vec3::new(-0.025, 4.75, -12.24),
                Vec3::new(-0.025, 12.61, -15.65),
            )),
            Self::TailSparUpper => Some((
                Vec3::new(-0.025, 7.78, -10.58),
                Vec3::new(-0.025, 13.01, -11.04),
            )),
            _ => None,
        }
    }

    fn rope_ends(self) -> Option<((f32, f32), (f32, f32))> {
        match self {
            Self::RopeFr => Some(((5.30, -4.66), (2.47, -2.78))),
            Self::RopeFl => Some(((-5.28, -4.66), (-2.47, -2.78))),
            Self::RopeRr => Some(((5.30, 4.54), (3.12, 1.94))),
            Self::RopeRl => Some(((-5.28, 4.54), (-3.12, 1.94))),
            _ => None,
        }
    }

    fn lash_center(self) -> Option<Vec3> {
        match self {
            Self::LashHub => Some(Vec3::new(-0.025, 7.18, -13.36)),
            Self::LashUpperFore => Some(Vec3::new(-0.025, 8.42, -10.64)),
            Self::LashUpperAft => Some(Vec3::new(-0.025, 9.98, -10.77)),
            _ => None,
        }
    }

    fn anchor_center(self) -> Option<Vec3> {
        match self {
            Self::IronAnchorFr => Some(Vec3::new(5.19, -4.66, -4.60)),
            Self::IronAnchorFl => Some(Vec3::new(-5.21, -4.66, -4.60)),
            Self::IronAnchorRr => Some(Vec3::new(5.19, 4.54, -4.60)),
            Self::IronAnchorRl => Some(Vec3::new(-5.21, 4.54, -4.60)),
            _ => None,
        }
    }
}

struct ParsedDirigiblePart {
    kind: DirigiblePartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedDirigibleObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedDirigiblePart>,
}

fn parsed_dirigible_obj() -> &'static ParsedDirigibleObj {
    static CACHE: OnceLock<ParsedDirigibleObj> = OnceLock::new();
    CACHE.get_or_init(parse_dirigible_obj)
}

fn parse_dirigible_obj() -> ParsedDirigibleObj {
    let mut positions = Vec::with_capacity(2400);
    let mut normals = Vec::with_capacity(4800);
    let mut raw_parts: Vec<(DirigiblePartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in DIRIGIBLE_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = DirigiblePartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware area-weighted smooth normals: silky curvature across the quilted
        // gasbag, billowing rudder sail & braided hemp ropes while preserving crisp iron
        // rims, bow lantern facets, and hand-hewn wooden gunwale edges.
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
            DirigiblePartKind::Gasbag
            | DirigiblePartKind::Rudder
            | DirigiblePartKind::RopeFr
            | DirigiblePartKind::RopeFl
            | DirigiblePartKind::RopeRr
            | DirigiblePartKind::RopeRl
            | DirigiblePartKind::RopeBellyCinch
            | DirigiblePartKind::LashHub
            | DirigiblePartKind::LashUpperFore
            | DirigiblePartKind::LashUpperAft => 0.35,
            DirigiblePartKind::TailSparMast
            | DirigiblePartKind::TailSparBrace
            | DirigiblePartKind::TailSparLower
            | DirigiblePartKind::TailSparUpper => 0.48,
            DirigiblePartKind::Gondola | DirigiblePartKind::BowRig => 0.58,
            _ => 0.68,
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
        parts.push(ParsedDirigiblePart { kind, tris });
    }

    ParsedDirigibleObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Dirigible Atlas
//   Region A : u [0.008..0.992], v [0.006..0.540] — Stitched Cream/Terracotta Canvas + Hoodlum Emblem
//   Region B1: u [0.008..0.516], v [0.568..0.786] — Weathered Oak Gondola Boat Planks + Baked Nails
//   Region B2: u [0.008..0.516], v [0.816..0.992] — Hand-Hewn Tail Spars, Keel & Stern Posts
//   Region C : u [0.546..0.992], v [0.568..0.736] — Riveted Galvanized Weathered Steel Plates (direct linear UVs!)
//   Region D : u [0.546..0.755], v [0.764..0.992] — Periodic 3-Ply Braided Hemp Rigging Rope & Lashings
//   Region E : u [0.784..0.992], v [0.764..0.992] — Glowing Amber Bow Lantern Glass + Forged Iron Mullions
// =============================================================================

#[inline]
fn azimuth_u(dx: f32, dy: f32) -> f32 {
    (dx.atan2(-dy) / TAU).rem_euclid(1.0)
}

#[inline]
fn unwrap_tri_ang(angs: &mut [f32; 3]) {
    let lo = angs[0].min(angs[1]).min(angs[2]);
    let hi = angs[0].max(angs[1]).max(angs[2]);
    if hi - lo > 0.5 {
        for a in angs.iter_mut() {
            if *a < 0.5 {
                *a += 1.0;
            }
        }
    }
}

#[inline]
fn ping_pong_u(u_ang: f32, half_periods: f32) -> f32 {
    1.0 - ((u_ang * half_periods).rem_euclid(2.0) - 1.0).abs()
}

/// Maps periodic 3-ply twisted hemp rope (Region D) with exact half-period shift so every
/// triangle preserves continuous helical strand slope with ZERO seam jump or chevron flip.
fn map_periodic_rope_d(mut u_ang: [f32; 3], v_raw: [f32; 3]) -> [[f32; 2]; 3] {
    unwrap_tri_ang(&mut u_ang);
    let u_min = u_ang[0].min(u_ang[1]).min(u_ang[2]);
    let u_shift = (u_min * 2.0).floor() * 0.5;
    let v_min = v_raw[0].min(v_raw[1]).min(v_raw[2]);
    let v_shift = (v_min * 2.0).floor() * 0.5;
    let mut out = [[0.0; 2]; 3];
    for i in 0..3 {
        let du = (u_ang[i] - u_shift).clamp(0.0, 1.0);
        let dv = (v_raw[i] - v_shift).clamp(0.0, 1.0);
        out[i] = [0.546 + du * 0.209, 0.764 + dv * 0.228];
    }
    out
}

fn compute_dirigible_tri_uvs(
    kind: DirigiblePartKind,
    p: [Vec3; 3],
    n: [Vec3; 3],
) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        DirigiblePartKind::Gasbag => {
            if c.z < -7.20 && (c.x + 0.01).hypot(c.y - 0.07) < 2.60 {
                // Gathered ruffled terracotta belly valve skirt -> lower terracotta skirt zone of Region A
                let mut angs = [0.0f32; 3];
                let mut pole = [false; 3];
                let mut ref_a = 0.0f32;
                let mut has_ref = false;
                for i in 0..3 {
                    let dx = p[i].x + 0.01;
                    let dy = p[i].y - 0.07;
                    if dx.hypot(dy) < 1e-4 {
                        pole[i] = true;
                    } else {
                        let a = azimuth_u(dx, dy);
                        angs[i] = a;
                        if !has_ref {
                            ref_a = a;
                            has_ref = true;
                        }
                    }
                }
                for i in 0..3 {
                    if pole[i] {
                        angs[i] = ref_a;
                    }
                }
                unwrap_tri_ang(&mut angs);
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let lu = ping_pong_u(angs[i], 2.0);
                    let tv = 0.76 + ((-7.05 - p[i].z) / 1.24).clamp(0.0, 1.0) * 0.21;
                    out[i] = [0.06 + lu * 0.88, 0.006 + tv * 0.534];
                }
                return out;
            }

            // Main stitched blimp envelope: u runs nose (-Y) -> tail (+Y),
            // v runs top dorsal spine (0) -> broad flanks (0.5) -> bottom belly (1.0) symmetrically
            // on BOTH +X and -X flanks with ZERO seam discontinuity anywhere!
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let lu = ((p[i].y + 13.86) / 27.86).clamp(0.0, 1.0);
                let lv = ((p[i].x + 0.010).abs().atan2(p[i].z - 0.234) / PI).clamp(0.0, 1.0);
                out[i] = [0.008 + lu * 0.984, 0.006 + lv * 0.534];
            }
            out
        }
        DirigiblePartKind::Rudder => {
            // Billowing stitched-canvas rudder sail -> clean cream-to-terracotta scalloped seam zone
            // of Region A (fore flank band, avoiding the central emblem & repair patch!)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let lu = ((p[i].y - 9.30) / 5.10).clamp(0.0, 1.0);
                let lv = ((-10.90 - p[i].z) / 3.95).clamp(0.0, 1.0);
                let tv = 0.44 + lv * 0.44;
                out[i] = [0.045 + lu * 0.295, 0.006 + tv * 0.534];
            }
            out
        }
        DirigiblePartKind::Gondola => {
            // Twin upturned wooden stern posts -> Region B2 (vertical rough-hewn timber grain)
            if c.y > 3.35 && c.z > -13.65 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let lu = ((p[i].z + 14.30) / 1.90).clamp(0.01, 0.99);
                    let lv = ((p[i].y - 3.35) / 1.15).clamp(0.01, 0.99);
                    out[i] = [0.008 + lu * 0.508, 0.816 + lv * 0.176];
                }
                return out;
            }
            // Curved wooden keel timber -> Region B2 (longitudinal grain)
            if c.z < -15.82 && (c.x + 0.018).abs() < 0.26 {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let lu = ((p[i].y + 5.50) / 10.0).clamp(0.01, 0.99);
                    let lv = ((p[i].x + 0.26) / 0.52).clamp(0.01, 0.99);
                    out[i] = [0.008 + lu * 0.508, 0.816 + lv * 0.176];
                }
                return out;
            }
            // Interior wooden cross-thwart seat benches -> Region B1 (grain running across X!)
            let is_bench = ((c.y + 2.15).abs() < 0.44 || (c.y - 1.25).abs() < 0.44)
                && c.z > -14.74
                && c.z < -14.38
                && (c.x + 0.018).abs() < 2.68;
            if is_bench {
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let lu = ((p[i].x + 2.80) / 5.60).clamp(0.01, 0.99);
                    let lv = if navg.z.abs() > 0.50 {
                        (p[i].y + 2.60).rem_euclid(1.0).clamp(0.01, 0.99)
                    } else {
                        ((p[i].z + 14.74) / 0.36).clamp(0.01, 0.99)
                    };
                    out[i] = [0.008 + lu * 0.508, 0.568 + lv * 0.218];
                }
                return out;
            }
            // Interior floorboards & gunwale top vs curved horizontal oak hull strakes -> Region B1
            let mut out = [[0.0; 2]; 3];
            if navg.z.abs() > 0.68 {
                for i in 0..3 {
                    let lu = ((p[i].y + 6.32) / 11.20).clamp(0.01, 0.99);
                    let lv = ((p[i].x + 3.22) / 6.44).clamp(0.01, 0.99);
                    out[i] = [0.008 + lu * 0.508, 0.568 + lv * 0.218];
                }
            } else {
                for i in 0..3 {
                    let lu = ((p[i].y + 6.32) / 11.20).clamp(0.01, 0.99);
                    let lv = ((-12.60 - p[i].z) / 3.45).clamp(0.01, 0.99);
                    out[i] = [0.008 + lu * 0.508, 0.568 + lv * 0.218];
                }
            }
            out
        }
        DirigiblePartKind::TailSparMast
        | DirigiblePartKind::TailSparBrace
        | DirigiblePartKind::TailSparLower
        | DirigiblePartKind::TailSparUpper => {
            let (p0, p1) = kind.spar_axis().expect("tail spar axis");
            let axis = p1 - p0;
            let alen = axis.length().max(1e-4);
            let d = axis / alen;
            let bx = Vec3::X.cross(d).normalize_or(Vec3::Y);
            let by = d.cross(bx);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let rel = p[i] - p0;
                let along = (rel.dot(d) / alen).clamp(0.01, 0.99);
                let ang = (rel.dot(by).atan2(rel.dot(bx)) / TAU).rem_euclid(1.0);
                let across = ping_pong_u(ang, 2.0);
                out[i] = [0.008 + along * 0.508, 0.816 + across * 0.176];
            }
            out
        }
        DirigiblePartKind::RopeFr
        | DirigiblePartKind::RopeFl
        | DirigiblePartKind::RopeRr
        | DirigiblePartKind::RopeRl => {
            let ((x0, y0), (x1, y1)) = kind.rope_ends().expect("rope endpoints");
            let mut u_ang = [0.0f32; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let t = ((-4.90 - p[i].z) / (-4.90 - (-14.50))).clamp(0.0, 1.0);
                let cx = x0 * (1.0 - t) + x1 * t;
                let cy = y0 * (1.0 - t) + y1 * t;
                let dx = p[i].x - cx;
                let dy = p[i].y - cy;
                if dx.hypot(dy) < 1e-4 {
                    pole[i] = true;
                } else {
                    let a = azimuth_u(dx, dy);
                    u_ang[i] = a;
                    if !has_ref {
                        ref_u = a;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    u_ang[i] = ref_u;
                }
            }
            let v_raw = [
                (-4.50 - p[0].z) * 0.36,
                (-4.50 - p[1].z) * 0.36,
                (-4.50 - p[2].z) * 0.36,
            ];
            map_periodic_rope_d(u_ang, v_raw)
        }
        DirigiblePartKind::RopeBellyCinch => {
            let mut u_ang = [0.0f32; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let dx = p[i].x + 0.01;
                let dy = p[i].y - 0.07;
                if dx.hypot(dy) < 1e-4 {
                    pole[i] = true;
                } else {
                    let a = azimuth_u(dx, dy);
                    u_ang[i] = a;
                    if !has_ref {
                        ref_u = a;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    u_ang[i] = ref_u;
                }
            }
            let v_raw = [
                (-7.38 - p[0].z) * 1.40,
                (-7.38 - p[1].z) * 1.40,
                (-7.38 - p[2].z) * 1.40,
            ];
            map_periodic_rope_d(u_ang, v_raw)
        }
        DirigiblePartKind::LashHub
        | DirigiblePartKind::LashUpperFore
        | DirigiblePartKind::LashUpperAft => {
            let ctr = kind.lash_center().expect("lash center");
            let mut u_ang = [0.0f32; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let dx = p[i].x - ctr.x;
                let dy = p[i].y - ctr.y;
                if dx.hypot(dy) < 1e-4 {
                    pole[i] = true;
                } else {
                    let a = azimuth_u(dx, dy);
                    u_ang[i] = a;
                    if !has_ref {
                        ref_u = a;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    u_ang[i] = ref_u;
                }
            }
            let v_raw = [
                (ctr.z + 0.36 - p[0].z) * 1.15,
                (ctr.z + 0.36 - p[1].z) * 1.15,
                (ctr.z + 0.36 - p[2].z) * 1.15,
            ];
            map_periodic_rope_d(u_ang, v_raw)
        }
        DirigiblePartKind::BowRig => {
            let lx_c = -0.047f32;
            let ly_c = -7.153f32;
            if c.z <= -9.20 && c.z >= -10.39 {
                // Tapered octagonal glowing amber lantern glass + iron mullion cage -> Region E
                let mut u_ang = [0.0f32; 3];
                let mut pole = [false; 3];
                let mut ref_u = 0.0f32;
                let mut has_ref = false;
                for i in 0..3 {
                    let dx = p[i].x - lx_c;
                    let dy = p[i].y - ly_c;
                    if dx.hypot(dy) < 1e-4 {
                        pole[i] = true;
                    } else {
                        let a = azimuth_u(dx, dy);
                        u_ang[i] = a;
                        if !has_ref {
                            ref_u = a;
                            has_ref = true;
                        }
                    }
                }
                for i in 0..3 {
                    if pole[i] {
                        u_ang[i] = ref_u;
                    }
                }
                unwrap_tri_ang(&mut u_ang);
                let u_scaled = [u_ang[0] * 4.0, u_ang[1] * 4.0, u_ang[2] * 4.0];
                let u_shift = u_scaled[0].min(u_scaled[1]).min(u_scaled[2]).floor();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let du = (u_scaled[i] - u_shift).clamp(0.0, 1.0);
                    let dv = ((-9.20 - p[i].z) / 1.20).clamp(0.01, 0.99);
                    out[i] = [0.784 + du * 0.208, 0.764 + dv * 0.228];
                }
                out
            } else {
                // Pagoda hood cap, vertical suspension rod & pointed bottom finial -> Region C (direct linear UVs!)
                let an = navg.abs();
                let mut out = [[0.0; 2]; 3];
                for i in 0..3 {
                    let dx = p[i].x - lx_c;
                    let dy = p[i].y - ly_c;
                    let (lu, lv) = if an.z > 0.65 {
                        (
                            ((dx + 0.72) / 1.44).clamp(0.02, 0.98),
                            ((dy + 0.72) / 1.44).clamp(0.02, 0.98),
                        )
                    } else {
                        let s = if an.y >= an.x { dx } else { dy };
                        (
                            ((s + 0.72) / 1.44).clamp(0.02, 0.98),
                            ((-5.00 - p[i].z) / 6.00).clamp(0.02, 0.98),
                        )
                    };
                    out[i] = [0.546 + lu * 0.446, 0.568 + lv * 0.168];
                }
                out
            }
        }
        // Riveted Galvanized Weathered Steel Hardware -> Region C with dominant-axis DIRECT LINEAR UVs!
        DirigiblePartKind::IronNoseCap | DirigiblePartKind::IronTailCap => {
            let an = navg.abs();
            let y_ref = if kind == DirigiblePartKind::IronNoseCap { -13.99 } else { 13.40 };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (lu, lv) = if an.y >= 0.45 {
                    (
                        ((p[i].x + 1.28) / 2.56).clamp(0.02, 0.98),
                        ((1.51 - p[i].z) / 2.56).clamp(0.02, 0.98),
                    )
                } else if an.z >= an.x {
                    (
                        ((p[i].x + 1.28) / 2.56).clamp(0.02, 0.98),
                        ((p[i].y - y_ref) / 0.76).clamp(0.02, 0.98),
                    )
                } else {
                    (
                        ((1.51 - p[i].z) / 2.56).clamp(0.02, 0.98),
                        ((p[i].y - y_ref) / 0.76).clamp(0.02, 0.98),
                    )
                };
                out[i] = [0.546 + lu * 0.446, 0.568 + lv * 0.168];
            }
            out
        }
        DirigiblePartKind::IronAnchorFr
        | DirigiblePartKind::IronAnchorFl
        | DirigiblePartKind::IronAnchorRr
        | DirigiblePartKind::IronAnchorRl => {
            let ctr = kind.anchor_center().expect("anchor center");
            let an = navg.abs();
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (lu, lv) = if an.z >= an.x && an.z >= an.y {
                    (
                        ((p[i].x - ctr.x + 0.80) / 1.60).clamp(0.02, 0.98),
                        ((p[i].y - ctr.y + 0.80) / 1.60).clamp(0.02, 0.98),
                    )
                } else if an.y >= an.x {
                    (
                        ((p[i].x - ctr.x + 0.80) / 1.60).clamp(0.02, 0.98),
                        ((ctr.z + 0.80 - p[i].z) / 1.60).clamp(0.02, 0.98),
                    )
                } else {
                    (
                        ((p[i].y - ctr.y + 0.80) / 1.60).clamp(0.02, 0.98),
                        ((ctr.z + 0.80 - p[i].z) / 1.60).clamp(0.02, 0.98),
                    )
                };
                out[i] = [0.546 + lu * 0.446, 0.568 + lv * 0.168];
            }
            out
        }
        DirigiblePartKind::IronProwShoe => {
            let an = navg.abs();
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (lu, lv) = if an.y >= an.x && an.y >= an.z {
                    (
                        ((p[i].x + 1.05) / 2.10).clamp(0.02, 0.98),
                        ((-12.64 - p[i].z) / 1.50).clamp(0.02, 0.98),
                    )
                } else if an.z >= an.x {
                    (
                        ((p[i].y + 6.36) / 0.95).clamp(0.02, 0.98),
                        ((p[i].x + 1.05) / 2.10).clamp(0.02, 0.98),
                    )
                } else {
                    (
                        ((p[i].y + 6.36) / 0.95).clamp(0.02, 0.98),
                        ((-12.64 - p[i].z) / 1.50).clamp(0.02, 0.98),
                    )
                };
                out[i] = [0.546 + lu * 0.446, 0.568 + lv * 0.168];
            }
            out
        }
        DirigiblePartKind::IronGondolaR | DirigiblePartKind::IronGondolaL => {
            let an = navg.abs();
            let x_lo = if kind == DirigiblePartKind::IronGondolaR { 2.08 } else { -3.38 };
            let (y0, yspan) = if c.y < -1.55 {
                (-3.52, 2.00)
            } else if c.y > 0.70 {
                (0.65, 2.06)
            } else {
                (-1.60, 2.35)
            };
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (lu, lv) = if an.z >= an.x && an.z >= an.y {
                    (
                        ((p[i].y - y0) / yspan).clamp(0.02, 0.98),
                        ((p[i].x - x_lo) / 1.30).clamp(0.02, 0.98),
                    )
                } else if an.y >= an.x {
                    (
                        ((p[i].x - x_lo) / 1.30).clamp(0.02, 0.98),
                        ((-14.14 - p[i].z) / 1.14).clamp(0.02, 0.98),
                    )
                } else {
                    (
                        ((p[i].y - y0) / yspan).clamp(0.02, 0.98),
                        ((-14.14 - p[i].z) / 1.14).clamp(0.02, 0.98),
                    )
                };
                out[i] = [0.546 + lu * 0.446, 0.568 + lv * 0.168];
            }
            out
        }
    }
}

/// Longitudinal 5-bone linear blend across the gasbag spine matching `YAM_mDirigible2` Y spans:
/// `bone[4]` (nose `-13.99..-11.55`) -> `bone[3]` (`-8.74..-3.70`) -> `bone[0]` (`-1.82..+1.96`)
/// -> `bone[1]` (`+3.84..+8.88`) -> `bone[2]` (aft cone `+11.69..+14.13`).
#[inline]
fn gasbag_y_weights(y: f32) -> Vec<(u8, f32)> {
    if y <= -11.55 {
        vec![(4, 1.0)]
    } else if y < -8.74 {
        let t = ((y - (-11.55)) / (-8.74 - (-11.55))).clamp(0.0, 1.0);
        vec![(4, 1.0 - t), (3, t)]
    } else if y <= -3.70 {
        vec![(3, 1.0)]
    } else if y < -1.82 {
        let t = ((y - (-3.70)) / (-1.82 - (-3.70))).clamp(0.0, 1.0);
        vec![(3, 1.0 - t), (0, t)]
    } else if y <= 1.96 {
        vec![(0, 1.0)]
    } else if y < 3.84 {
        let t = ((y - 1.96) / (3.84 - 1.96)).clamp(0.0, 1.0);
        vec![(0, 1.0 - t), (1, t)]
    } else if y <= 8.88 {
        vec![(1, 1.0)]
    } else if y < 11.69 {
        let t = ((y - 8.88) / (11.69 - 8.88)).clamp(0.0, 1.0);
        vec![(1, 1.0 - t), (2, t)]
    } else {
        vec![(2, 1.0)]
    }
}

/// Exact 10-bone anatomical skinning weights for `YAM_mDirigible2` obj[0].
fn compute_dirigible_weights(kind: DirigiblePartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        DirigiblePartKind::Gasbag => {
            // Keep gathered belly valve skirt rigidly aligned with `rope_belly_cinch` on bone[0]
            if p.z < -7.20 && (p.x + 0.01).hypot(p.y - 0.07) < 2.65 {
                vec![(0, 1.0)]
            } else {
                gasbag_y_weights(p.y)
            }
        }
        DirigiblePartKind::RopeBellyCinch => vec![(0, 1.0)],
        DirigiblePartKind::IronNoseCap => vec![(4, 1.0)],
        DirigiblePartKind::IronTailCap => vec![(2, 1.0)],
        DirigiblePartKind::IronAnchorFr | DirigiblePartKind::IronAnchorFl => vec![(3, 1.0)],
        DirigiblePartKind::IronAnchorRr | DirigiblePartKind::IronAnchorRl => vec![(1, 1.0)],
        DirigiblePartKind::RopeFr | DirigiblePartKind::RopeFl => {
            if p.z >= -5.45 {
                vec![(3, 1.0)]
            } else if p.z <= -14.12 {
                vec![(9, 1.0)]
            } else {
                let t = ((-5.45 - p.z) / (-5.45 - (-14.12))).clamp(0.0, 1.0);
                vec![(3, 1.0 - t), (9, t)]
            }
        }
        DirigiblePartKind::RopeRr | DirigiblePartKind::RopeRl => {
            if p.z >= -5.45 {
                vec![(1, 1.0)]
            } else if p.z <= -14.12 {
                vec![(9, 1.0)]
            } else {
                let t = ((-5.45 - p.z) / (-5.45 - (-14.12))).clamp(0.0, 1.0);
                vec![(1, 1.0 - t), (9, t)]
            }
        }
        DirigiblePartKind::Gondola
        | DirigiblePartKind::IronProwShoe
        | DirigiblePartKind::IronGondolaR
        | DirigiblePartKind::IronGondolaL => vec![(9, 1.0)],
        DirigiblePartKind::BowRig => vec![(8, 1.0)],
        DirigiblePartKind::TailSparMast
        | DirigiblePartKind::TailSparBrace
        | DirigiblePartKind::TailSparLower
        | DirigiblePartKind::TailSparUpper
        | DirigiblePartKind::LashHub
        | DirigiblePartKind::LashUpperFore
        | DirigiblePartKind::LashUpperAft => vec![(7, 1.0)],
        DirigiblePartKind::Rudder => {
            if p.y <= 9.65 {
                vec![(7, 1.0)]
            } else if p.y < 10.65 {
                let t = ((p.y - 9.65) / 1.00).clamp(0.0, 1.0);
                vec![(7, 1.0 - t), (5, t)]
            } else if p.y <= 12.05 {
                vec![(5, 1.0)]
            } else if p.y < 13.00 {
                let t = ((p.y - 12.05) / 0.95).clamp(0.0, 1.0);
                vec![(5, 1.0 - t), (6, t)]
            } else {
                vec![(6, 1.0)]
            }
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedDirigibleTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodlum dirigible PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodlum dirigible png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodlum dirigible png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodlum dirigible PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_dirigible_textures() -> &'static BakedDirigibleTextures {
    static CACHE: OnceLock<BakedDirigibleTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(DIRIGIBLE_ALBEDO_PNG)])
            .expect("hoodlum dirigible MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(DIRIGIBLE_PBR_PNG)])
            .expect("hoodlum dirigible MaterialCraft pbr atlas");
        BakedDirigibleTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Hoodlum Dirigibles (`YAM_mDirigible2`, `charact/dirigible.gf`) in a scene.
fn get_or_register_dirigible_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == DIRIGIBLE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_dirigible_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: DIRIGIBLE_ALBEDO_TEX_PATH.into(),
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
        path: "procedural/hoodlum_dirigible_pbr.gf".into(),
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
            emissive_boost: 2.2,
            normal_strength: 1.20,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call 10-bone skinned Sculta + MaterialCraft PBR
/// `ReworkedCharacterMesh` for the Hoodlum Dirigible (`YAM_mDirigible2` obj[0],
/// `charact/dirigible.gf`, `510` verts / `948` tris, `10` bones).
pub(super) fn try_build_hoodlum_dirigible_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 10 || orig_mesh.vertices.len() < 400 {
        return None;
    }
    let material = get_or_register_dirigible_material(scene);
    Some(build_hoodlum_dirigible_geometry(material))
}

fn build_hoodlum_dirigible_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_dirigible_obj();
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
            let uvs = compute_dirigible_tri_uvs(part.kind, p_local, n_local);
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
                    weights.push(compute_dirigible_weights(part.kind, pos));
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
    fn sculta_hoodlum_dirigible_parses_lean_and_weights_all_10_bones() {
        let parsed = parsed_dirigible_obj();
        assert_eq!(parsed.parts.len(), 25, "expected all 25 watertight Hoodlum Dirigible parts");
        let rw = build_hoodlum_dirigible_geometry(0);
        assert_eq!(
            rw.parts.len(),
            1,
            "Hoodlum Dirigible must render in ONE single opaque draw call"
        );
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            (3_200..=4_200).contains(&tris),
            "expected lean performance-baked 3,200..4,200-tri Hoodlum Dirigible, got {tris}"
        );
        assert_eq!(rw.vertices.len(), rw.normals.len());
        assert_eq!(rw.vertices.len(), rw.weights.len());

        let mut bone_hits = [0usize; 10];
        let mut blended_verts = 0usize;
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in rw.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights at vert {i} sum to {sum}");
            if ws.len() > 1 {
                blended_verts += 1;
            }
            for &(b, w) in ws {
                assert!((b as usize) < 10, "invalid bone index {b}");
                if w >= 0.50 {
                    bone_hits[b as usize] += 1;
                }
            }
            assert!((rw.normals[i].length() - 1.0).abs() < 1e-3);
            lo = lo.min(rw.vertices[i]);
            hi = hi.max(rw.vertices[i]);
        }
        for (b, &cnt) in bone_hits.iter().enumerate() {
            assert!(cnt >= 15, "dirigible bone {b} must own >=15 verts, got {cnt}");
        }
        assert!(
            blended_verts >= 60,
            "expected smooth longitudinal & rope blend vertices, got {blended_verts}"
        );

        // Original `YAM_mDirigible2` obj[0] rest bounds:
        // lo = [-8.306, -13.989, -16.373], hi = [+8.285, +14.382, +8.249]
        assert!((lo.x - (-8.306)).abs() < 0.20, "min X out of range: {}", lo.x);
        assert!((hi.x - 8.285).abs() < 0.20, "max X out of range: {}", hi.x);
        assert!((lo.y - (-13.989)).abs() < 0.15, "nose min Y out of range: {}", lo.y);
        assert!((hi.y - 14.382).abs() < 0.15, "rudder max Y out of range: {}", hi.y);
        assert!((lo.z - (-16.373)).abs() < 0.15, "tail mast min Z out of range: {}", lo.z);
        assert!((hi.z - 8.249).abs() < 0.15, "gasbag crown max Z out of range: {}", hi.z);

        for &(_, uv) in &rw.parts[0].corners {
            assert!(uv[0].is_finite() && uv[1].is_finite(), "non-finite UV {uv:?}");
            assert!(
                (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
                "UV out of atlas bounds: {uv:?}"
            );
        }
    }

    #[test]
    fn materialcraft_dirigible_atlas_has_canvas_wood_iron_rope_and_emblem() {
        let baked = baked_dirigible_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let cream_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 145 && px[1] > 120 && px[2] > 115 && px[0] < 235)
            .count();
        let terra_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 130 && px[1] < 105 && px[2] < 55 && px[0] > px[2].saturating_add(85))
            .count();
        let stitch_yel_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 175 && px[1] > 135 && px[2] < 95 && px[0] > px[2].saturating_add(95))
            .count();
        let emblem_dark_px = a
            .chunks_exact(4)
            .filter(|px| px[0] < 42 && px[1] < 46 && px[2] < 70 && px[2] >= px[0])
            .count();
        let iron_metal_px = p.chunks_exact(4).filter(|px| px[2] > 145).count();
        let lantern_emissive_px = a.chunks_exact(4).filter(|px| px[3] > 80).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        let w = ATLAS_SIZE as usize;
        let mut wood_px = 0usize;
        for py in 576..w {
            for px in 0..536 {
                let idx = (py * w + px) * 4;
                if a[idx] > 65 && a[idx] > a[idx + 2].saturating_add(35) {
                    wood_px += 1;
                }
            }
        }
        let mut rope_rough_px = 0usize;
        for py in 776..w {
            for px in 552..780 {
                let idx = (py * w + px) * 4;
                if p[idx + 3] > 185 {
                    rope_rough_px += 1;
                }
            }
        }

        assert!(cream_px > 60_000, "expected dusty-cream upper canopy canvas, got {cream_px}");
        assert!(terra_px > 200_000, "expected burnt-terracotta lower skirt canvas, got {terra_px}");
        assert!(stitch_yel_px > 12_000, "expected chunky yellow twine whip-stitches, got {stitch_yel_px}");
        assert!(emblem_dark_px > 12_000, "expected hand-painted dark Hoodlum face & wing emblem, got {emblem_dark_px}");
        assert!(wood_px > 150_000, "expected weathered oak boat planks & spars, got {wood_px}");
        assert!(iron_metal_px > 75_000, "expected riveted galvanized steel plates & mullions, got {iron_metal_px}");
        assert!(rope_rough_px > 45_000, "expected matte 3-ply braided hemp rigging rope, got {rope_rough_px}");
        assert!(lantern_emissive_px > 18_000, "expected warm glowing amber bow lantern glass, got {lantern_emissive_px}");
        assert!(tilted_normals > 300_000, "expected rich canvas, wood, rivet & rope normal relief, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_hoodlum_dirigible_closeup() {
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
            label: Some("hoodlum_dirigible_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("DIRIGIBLE_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hoodlum_dirigible_target"),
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
            .find(|i| i.title == "Hoodlum Dirigible" || i.internal_name == "YAM_mDirigible2")
            .expect("Hoodlum Dirigible bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (3_200..=4_200).contains(&bay.modern_tris) && (800..=1_100).contains(&bay.orig_tris),
            "unexpected Hoodlum Dirigible bay tris: orig={} modern={}",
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
            let wi = super::super::water::WaterInput {
                focus: cam.position.truncate(),
                dt: 1.0 / 60.0,
                drops: Vec::new(),
            };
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
                crate::capture::save_png(&device, &queue, &tex, p)
                    .expect("save dirigible preview");
            }
        };

        let c = bay.focus;
        let cam_hero = look_at(c + Vec3::new(26.0, -28.0, 2.5), c);
        let cam_gondola = look_at(
            c + Vec3::new(11.5, -13.5, -6.5),
            c + Vec3::new(0.0, 0.0, -9.8),
        );

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_hero,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_dirigible_hero.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_gondola,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_dirigible_gondola.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_hero,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_dirigible_classic.png")).as_deref(),
        );

        // Confirm real campaign `wood_11` (`YAM_mDirigible2`) hooks the reworked Hoodlum Dirigible cleanly!
        let lvl = r3_data::level::Level::load(&dir, "wood_11").expect("wood_11");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(
            &lvl,
            chars,
            &mut lvl_data,
            &modern,
            &mut lookup,
        );
        assert!(
            lvl_data.textures.iter().any(|t| t.path == DIRIGIBLE_ALBEDO_TEX_PATH),
            "wood_11 must register the upgraded Hoodlum Dirigible MaterialCraft PBR texture!"
        );
    }
}
