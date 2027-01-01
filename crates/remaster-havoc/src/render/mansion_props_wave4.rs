//! High-fidelity Cycles-baked **Count Razoff's Mansion Furniture, Clockwork & Cellar Props Kit**
//! (`mansion_props_wave4`): upgrades standardized static & animated SPO architectural props across
//! `swamp_50`, `raz_map`, `commando`, `swamp_60`, and `swamp_82` referencing:
//! - `maraisbego/raz_chair.gf`  (28 draws across 3 levels -> per-CC exact `3×4` affine fit:
//!   26× intact towering Gothic armchairs, 3× blasted broken chair bases including `initially_hidden`
//!   destructible SPOs, 13× long bench seats, 10× bench bolster backrests!)
//! - `maraisbego/raz_clock2.gf` (12 draws across `swamp_50` & `raz_map` -> 100% 4-piece kit match:
//!   2× giant 13.7m Gothic wall clock faces, 2× large 14-tooth drive gears + sweeping hands,
//!   6× twin-cog dumbbell axles, 2× single 8-tooth cogs — preserving live SPO rotation pivots!)
//! - `maraisbego/mar_baril.gf`  (17 draws across 4 levels -> per-CC decomposition of multi-barrel
//!   piles into coopered oak bog casks [25× 120t + 6× 128t + 3× 126t + 2× 125t] + 5× octagonal
//!   forged-iron cellar floor grates!)
//!
//! ### Hybrid Connected-Component `3×4` Affine Emitter
//! - Multi-prop static chunks (e.g. 4-chair rows or 8-barrel piles) are split into position-welded
//!   connected components preserving original triangle order, then matched via exact centered `f64`
//!   least-squares `3×4` affine fitting (`dst ≈ A * src + t`, testing both `[0, 1, 2]` and mirrored
//!   `[0, 2, 1]` corner orders and flipping output triangle winding whenever `det(A) < 0`).
//! - When 100% of CCs in a draw match, `d.modern_vertices` & `d.modern_material` are updated in place.
//! - When a draw mixes matched CCs and unmatched CCs (e.g. `swamp_60` barrel piles containing an
//!   irregular half-embedded prop), unmatched CCs stay on the original draw with their authentic
//!   Ubisoft material while matched CCs emit on a single companion `vertices: 0..0` draw so zero
//!   geometry ever disappears and Classic 2003 (`F1`) / Original Models (`M`) toggle atomically!
//!
//! ### Two Dedicated 1024×1024 Cycles OptiX PBR Atlases (Strictly `albedo.a == 0`)
//! - `razoff_mansion_{albedo,pbr}.png`: carved dark Gothic walnut, tufted crimson velvet with brass
//!   studs & stitched seams, coopered aged swamp oak, and hammered rusted forged iron.
//! - `razoff_clockwork_{albedo,pbr}.png`: carved heavy timber bezel, weathered parchment Roman-numeral
//!   dial, hammered oxidized antique brass, beveled cast iron & forged steel.

use std::collections::HashMap;
use std::sync::OnceLock;

use glam::Vec3;
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{
    DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

// --- Mansion Furniture, Barrels & Cellar Grate OBJs + Shared 1024×1024 Atlas ---
const CHAIR_INTACT_OBJ: &str = include_str!("../../assets/razoff_chair_intact.obj");
const CHAIR_BROKEN_OBJ: &str = include_str!("../../assets/razoff_chair_broken.obj");
const BENCH_LONG_OBJ: &str = include_str!("../../assets/razoff_bench_long.obj");
const BENCH_SHORT_OBJ: &str = include_str!("../../assets/razoff_bench_short.obj");
const BARREL_OBJ: &str = include_str!("../../assets/mansion_barrel.obj");
const CELLAR_GRATE_OBJ: &str = include_str!("../../assets/mansion_cellar_grate.obj");

const MANSION_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/razoff_mansion_albedo.png");
const MANSION_PBR_PNG: &[u8] = include_bytes!("../../assets/razoff_mansion_pbr.png");

// --- Giant Gothic Clockwork OBJs + Dedicated 1024×1024 Atlas ---
const CLOCK_FACE_OBJ: &str = include_str!("../../assets/razoff_clock_face.obj");
const CLOCK_GEAR14_OBJ: &str = include_str!("../../assets/razoff_clock_gear14.obj");
const CLOCK_AXLE_OBJ: &str = include_str!("../../assets/razoff_clock_axle.obj");
const CLOCK_COG8_OBJ: &str = include_str!("../../assets/razoff_clock_cog8.obj");

const CLOCK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/razoff_clockwork_albedo.png");
const CLOCK_PBR_PNG: &[u8] = include_bytes!("../../assets/razoff_clockwork_pbr.png");

const ATLAS_SIZE: u32 = 1024;

const MANSION_ALBEDO_TEX_PATH: &str = "procedural/razoff_mansion_albedo.gf";
const MANSION_PBR_TEX_PATH: &str = "procedural/razoff_mansion_pbr.gf";
const CLOCK_ALBEDO_TEX_PATH: &str = "procedural/razoff_clockwork_albedo.gf";
const CLOCK_PBR_TEX_PATH: &str = "procedural/razoff_clockwork_pbr.gf";

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
const MAX_NORMALIZED_RMS: f64 = 0.08;
/// Minimum absolute affine linear determinant (`|det(A)|`) rejecting collapsed/degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;
/// Position-welding quantization scale (`5mm` = `200.0` ticks/unit) for CC decomposition.
const CC_WELD_SCALE: f32 = 200.0;

#[inline]
fn matches_tail(path: &str, tail: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    norm == tail || norm.ends_with(&format!("/{tail}"))
}

/// Identifies `maraisbego/raz_chair.gf` / `.tga`.
pub(crate) fn is_raz_chair_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/raz_chair.gf") || matches_tail(path, "maraisbego/raz_chair.tga")
}

/// Identifies `maraisbego/raz_clock2.gf` / `.tga`.
pub(crate) fn is_raz_clock_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/raz_clock2.gf") || matches_tail(path, "maraisbego/raz_clock2.tga")
}

/// Identifies `maraisbego/mar_baril.gf` / `.tga`.
pub(crate) fn is_mar_baril_texture(path: &str) -> bool {
    matches_tail(path, "maraisbego/mar_baril.gf") || matches_tail(path, "maraisbego/mar_baril.tga")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PropFamily {
    Chair,
    Clockwork,
    BarrelGrate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitMesh {
    ChairIntact,
    ChairBroken,
    BenchLong,
    BenchShort,
    Barrel,
    CellarGrate,
    ClockFace,
    ClockGear14,
    ClockAxle,
    ClockCog8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitTemplate {
    ChairIntact,
    ChairBroken,
    BenchLong,
    BenchShort,
    Barrel120,
    Barrel128,
    Barrel126,
    Barrel125,
    CellarGrate,
    ClockFace,
    ClockGear14,
    ClockAxle,
    ClockCog8,
}

impl KitTemplate {
    #[cfg(test)]
    const ALL: [KitTemplate; 13] = [
        Self::ChairIntact,
        Self::ChairBroken,
        Self::BenchLong,
        Self::BenchShort,
        Self::Barrel120,
        Self::Barrel128,
        Self::Barrel126,
        Self::Barrel125,
        Self::CellarGrate,
        Self::ClockFace,
        Self::ClockGear14,
        Self::ClockAxle,
        Self::ClockCog8,
    ];

    fn mesh(self) -> KitMesh {
        match self {
            Self::ChairIntact => KitMesh::ChairIntact,
            Self::ChairBroken => KitMesh::ChairBroken,
            Self::BenchLong => KitMesh::BenchLong,
            Self::BenchShort => KitMesh::BenchShort,
            Self::Barrel120 | Self::Barrel128 | Self::Barrel126 | Self::Barrel125 => KitMesh::Barrel,
            Self::CellarGrate => KitMesh::CellarGrate,
            Self::ClockFace => KitMesh::ClockFace,
            Self::ClockGear14 => KitMesh::ClockGear14,
            Self::ClockAxle => KitMesh::ClockAxle,
            Self::ClockCog8 => KitMesh::ClockCog8,
        }
    }

    fn data(self) -> (&'static [[f32; 3]], &'static [[u8; 3]]) {
        match self {
            Self::ChairIntact => (TMPL_CHAIR_INTACT_VERTS, TMPL_CHAIR_INTACT_TRIS),
            Self::ChairBroken => (TMPL_CHAIR_BROKEN_VERTS, TMPL_CHAIR_BROKEN_TRIS),
            Self::BenchLong => (TMPL_BENCH_LONG_VERTS, TMPL_BENCH_LONG_TRIS),
            Self::BenchShort => (TMPL_BENCH_SHORT_VERTS, TMPL_BENCH_SHORT_TRIS),
            Self::Barrel120 => (TMPL_BARREL_120_VERTS, TMPL_BARREL_120_TRIS),
            Self::Barrel128 => (TMPL_BARREL_128_VERTS, TMPL_BARREL_128_TRIS),
            Self::Barrel126 => (TMPL_BARREL_126_VERTS, TMPL_BARREL_126_TRIS),
            Self::Barrel125 => (TMPL_BARREL_125_VERTS, TMPL_BARREL_125_TRIS),
            Self::CellarGrate => (TMPL_CELLAR_GRATE_VERTS, TMPL_CELLAR_GRATE_TRIS),
            Self::ClockFace => (TMPL_CLOCK_FACE_VERTS, TMPL_CLOCK_FACE_TRIS),
            Self::ClockGear14 => (TMPL_CLOCK_GEAR14_VERTS, TMPL_CLOCK_GEAR14_TRIS),
            Self::ClockAxle => (TMPL_CLOCK_AXLE_VERTS, TMPL_CLOCK_AXLE_TRIS),
            Self::ClockCog8 => (TMPL_CLOCK_COG8_VERTS, TMPL_CLOCK_COG8_TRIS),
        }
    }

    fn from_family_and_tris(family: PropFamily, n_tris: usize) -> Option<Self> {
        match (family, n_tris) {
            (PropFamily::Chair, 362) => Some(Self::ChairIntact),
            (PropFamily::Chair, 278) => Some(Self::ChairBroken),
            (PropFamily::Chair, 104) => Some(Self::BenchLong),
            (PropFamily::Chair, 40) => Some(Self::BenchShort),
            (PropFamily::BarrelGrate, 120) => Some(Self::Barrel120),
            (PropFamily::BarrelGrate, 128) => Some(Self::Barrel128),
            (PropFamily::BarrelGrate, 126) => Some(Self::Barrel126),
            (PropFamily::BarrelGrate, 125) => Some(Self::Barrel125),
            (PropFamily::BarrelGrate, 62) => Some(Self::CellarGrate),
            (PropFamily::Clockwork, 164) => Some(Self::ClockFace),
            (PropFamily::Clockwork, 256) => Some(Self::ClockGear14),
            (PropFamily::Clockwork, 223) => Some(Self::ClockAxle),
            (PropFamily::Clockwork, 108) => Some(Self::ClockCog8),
            _ => None,
        }
    }
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
}

fn parse_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(512);
    let mut normals = Vec::with_capacity(1536);
    let mut uvs = Vec::with_capacity(2048);
    let mut tris = Vec::with_capacity(1024);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, 1.0 - v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let mut fv = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0
                    && vi <= positions.len()
                    && ti > 0
                    && ti <= uvs.len()
                    && ni > 0
                    && ni <= normals.len()
                {
                    fv.push((vi - 1, ti - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }

    ParsedBakedObj { positions, normals, uvs, tris }
}

struct ParsedMansionMeshes {
    chair_intact: ParsedBakedObj,
    chair_broken: ParsedBakedObj,
    bench_long: ParsedBakedObj,
    bench_short: ParsedBakedObj,
    barrel: ParsedBakedObj,
    cellar_grate: ParsedBakedObj,
    clock_face: ParsedBakedObj,
    clock_gear14: ParsedBakedObj,
    clock_axle: ParsedBakedObj,
    clock_cog8: ParsedBakedObj,
}

impl ParsedMansionMeshes {
    fn get(&self, mesh: KitMesh) -> &ParsedBakedObj {
        match mesh {
            KitMesh::ChairIntact => &self.chair_intact,
            KitMesh::ChairBroken => &self.chair_broken,
            KitMesh::BenchLong => &self.bench_long,
            KitMesh::BenchShort => &self.bench_short,
            KitMesh::Barrel => &self.barrel,
            KitMesh::CellarGrate => &self.cellar_grate,
            KitMesh::ClockFace => &self.clock_face,
            KitMesh::ClockGear14 => &self.clock_gear14,
            KitMesh::ClockAxle => &self.clock_axle,
            KitMesh::ClockCog8 => &self.clock_cog8,
        }
    }
}

fn parsed_meshes() -> &'static ParsedMansionMeshes {
    static CACHE: OnceLock<ParsedMansionMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedMansionMeshes {
        chair_intact: parse_obj(CHAIR_INTACT_OBJ),
        chair_broken: parse_obj(CHAIR_BROKEN_OBJ),
        bench_long: parse_obj(BENCH_LONG_OBJ),
        bench_short: parse_obj(BENCH_SHORT_OBJ),
        barrel: parse_obj(BARREL_OBJ),
        cellar_grate: parse_obj(CELLAR_GRATE_OBJ),
        clock_face: parse_obj(CLOCK_FACE_OBJ),
        clock_gear14: parse_obj(CLOCK_GEAR14_OBJ),
        clock_axle: parse_obj(CLOCK_AXLE_OBJ),
        clock_cog8: parse_obj(CLOCK_COG8_OBJ),
    })
}

struct BakedAtlases {
    mansion_albedo_mips: Vec<Vec<u8>>,
    mansion_pbr_mips: Vec<Vec<u8>>,
    clock_albedo_mips: Vec<Vec<u8>>,
    clock_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE, "{label} width");
    assert_eq!(info.height, ATLAS_SIZE, "{label} height");
    Image { width: info.width, height: info.height, rgba }
}

fn baked_atlases() -> &'static BakedAtlases {
    static CACHE: OnceLock<BakedAtlases> = OnceLock::new();
    CACHE.get_or_init(|| {
        let ma = TextureData::from_images(vec![decode_rgba_png(MANSION_ALBEDO_PNG, "razoff_mansion_albedo")])
            .expect("razoff_mansion albedo mips");
        let mp = TextureData::from_images(vec![decode_rgba_png(MANSION_PBR_PNG, "razoff_mansion_pbr")])
            .expect("razoff_mansion pbr mips");
        let ca = TextureData::from_images(vec![decode_rgba_png(CLOCK_ALBEDO_PNG, "razoff_clockwork_albedo")])
            .expect("razoff_clockwork albedo mips");
        let cp = TextureData::from_images(vec![decode_rgba_png(CLOCK_PBR_PNG, "razoff_clockwork_pbr")])
            .expect("razoff_clockwork pbr mips");
        BakedAtlases {
            mansion_albedo_mips: ma.mips,
            mansion_pbr_mips: mp.mips,
            clock_albedo_mips: ca.mips,
            clock_pbr_mips: cp.mips,
        }
    })
}

/// Pre-parses all 10 Razoff Mansion Furniture / Barrel / Clockwork OBJs and decodes both
/// 1024×1024 Cycles-baked PBR atlases off the render thread for hitch-free level loads.
pub(crate) fn prewarm() {
    let _ = parsed_meshes();
    let _ = baked_atlases();
}

// =============================================================================
// Exact Centered f64 3×4 Least-Squares Affine Fit
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct AffineFit {
    a: [[f64; 3]; 3],
    t: [f64; 3],
    normal_mat: [[f64; 3]; 3],
    det: f64,
    norm_rms: f64,
}

impl AffineFit {
    #[inline]
    fn transform_point(&self, p: Vec3) -> Vec3 {
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        Vec3::new(
            (self.a[0][0] * x + self.a[0][1] * y + self.a[0][2] * z + self.t[0]) as f32,
            (self.a[1][0] * x + self.a[1][1] * y + self.a[1][2] * z + self.t[1]) as f32,
            (self.a[2][0] * x + self.a[2][1] * y + self.a[2][2] * z + self.t[2]) as f32,
        )
    }

    #[inline]
    fn transform_normal(&self, n: Vec3) -> Vec3 {
        let (x, y, z) = (n.x as f64, n.y as f64, n.z as f64);
        let nx = self.normal_mat[0][0] * x + self.normal_mat[0][1] * y + self.normal_mat[0][2] * z;
        let ny = self.normal_mat[1][0] * x + self.normal_mat[1][1] * y + self.normal_mat[1][2] * z;
        let nz = self.normal_mat[2][0] * x + self.normal_mat[2][1] * y + self.normal_mat[2][2] * z;
        Vec3::new(nx as f32, ny as f32, nz as f32).normalize_or(Vec3::Z)
    }
}

fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn inv_transpose3(m: &[[f64; 3]; 3]) -> Option<([[f64; 3]; 3], f64)> {
    let d = det3(m);
    if !d.is_finite() || d.abs() < MIN_ABS_DET {
        return None;
    }
    let inv_d = 1.0 / d;
    let c00 = (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv_d;
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]) * inv_d;
    let c02 = (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv_d;
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv_d;
    let c11 = (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_d;
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv_d;
    let c20 = (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_d;
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv_d;
    let c22 = (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_d;
    let nt = [[c00, c01, c02], [c10, c11, c12], [c20, c21, c22]];
    if nt.iter().flatten().all(|v| v.is_finite()) {
        Some((nt, d))
    } else {
        None
    }
}

fn solve_3x3_multi(mut lhs: [[f64; 3]; 3], mut rhs: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    for col in 0..3 {
        let mut piv = col;
        let mut best = lhs[col][col].abs();
        for r in (col + 1)..3 {
            let v = lhs[r][col].abs();
            if v > best {
                best = v;
                piv = r;
            }
        }
        if !best.is_finite() || best < 1e-12 {
            return None;
        }
        if piv != col {
            lhs.swap(col, piv);
            rhs.swap(col, piv);
        }
        let diag = lhs[col][col];
        for j in col..3 {
            lhs[col][j] /= diag;
        }
        for j in 0..3 {
            rhs[col][j] /= diag;
        }
        for r in 0..3 {
            if r == col {
                continue;
            }
            let f = lhs[r][col];
            for j in col..3 {
                lhs[r][j] -= f * lhs[col][j];
            }
            for j in 0..3 {
                rhs[r][j] -= f * rhs[col][j];
            }
        }
    }
    if rhs.iter().flatten().all(|v| v.is_finite()) {
        Some(rhs)
    } else {
        None
    }
}

fn fit_affine_with_order(
    tmpl_verts: &[[f32; 3]],
    tmpl_tris: &[[u8; 3]],
    dst_verts: &[Vertex],
    swap_12: bool,
) -> Option<AffineFit> {
    let n = dst_verts.len();
    if n != tmpl_tris.len() * 3 || n < 12 {
        return None;
    }
    let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };

    let mut s_mean = [0.0f64; 3];
    let mut d_mean = [0.0f64; 3];
    let mut d_lo = [f64::INFINITY; 3];
    let mut d_hi = [f64::NEG_INFINITY; 3];

    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            for axis in 0..3 {
                let sv = sp[axis] as f64;
                let dv = dp[axis] as f64;
                if !dv.is_finite() {
                    return None;
                }
                s_mean[axis] += sv;
                d_mean[axis] += dv;
                if dv < d_lo[axis] {
                    d_lo[axis] = dv;
                }
                if dv > d_hi[axis] {
                    d_hi[axis] = dv;
                }
            }
        }
    }
    let inv_n = 1.0 / (n as f64);
    for axis in 0..3 {
        s_mean[axis] *= inv_n;
        d_mean[axis] *= inv_n;
    }
    let dst_diag = ((d_hi[0] - d_lo[0]).powi(2)
        + (d_hi[1] - d_lo[1]).powi(2)
        + (d_hi[2] - d_lo[2]).powi(2))
    .sqrt();
    if !dst_diag.is_finite() || dst_diag < 1e-3 {
        return None;
    }

    let mut sts = [[0.0f64; 3]; 3];
    let mut std = [[0.0f64; 3]; 3];
    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            let sc = [
                sp[0] as f64 - s_mean[0],
                sp[1] as f64 - s_mean[1],
                sp[2] as f64 - s_mean[2],
            ];
            let dc = [
                dp[0] as f64 - d_mean[0],
                dp[1] as f64 - d_mean[1],
                dp[2] as f64 - d_mean[2],
            ];
            for r in 0..3 {
                for c_idx in 0..3 {
                    sts[r][c_idx] += sc[r] * sc[c_idx];
                    std[r][c_idx] += sc[r] * dc[c_idx];
                }
            }
        }
    }

    let x = solve_3x3_multi(sts, std)?;
    let a = [
        [x[0][0], x[1][0], x[2][0]],
        [x[0][1], x[1][1], x[2][1]],
        [x[0][2], x[1][2], x[2][2]],
    ];
    let (normal_mat, det) = inv_transpose3(&a)?;

    for col in 0..3 {
        let col_len = (a[0][col].powi(2) + a[1][col].powi(2) + a[2][col].powi(2)).sqrt();
        if !col_len.is_finite() || !(1e-3..=250.0).contains(&col_len) {
            return None;
        }
    }

    let t = [
        d_mean[0] - (a[0][0] * s_mean[0] + a[0][1] * s_mean[1] + a[0][2] * s_mean[2]),
        d_mean[1] - (a[1][0] * s_mean[0] + a[1][1] * s_mean[1] + a[1][2] * s_mean[2]),
        d_mean[2] - (a[2][0] * s_mean[0] + a[2][1] * s_mean[1] + a[2][2] * s_mean[2]),
    ];

    let mut err_sq_sum = 0.0f64;
    for (ti, tri) in tmpl_tris.iter().enumerate() {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tri[c] as usize];
            let dp = dst_verts[ti * 3 + k].position;
            let (sx, sy, sz) = (sp[0] as f64, sp[1] as f64, sp[2] as f64);
            let px = a[0][0] * sx + a[0][1] * sy + a[0][2] * sz + t[0];
            let py = a[1][0] * sx + a[1][1] * sy + a[1][2] * sz + t[1];
            let pz = a[2][0] * sx + a[2][1] * sy + a[2][2] * sz + t[2];
            let ex = px - dp[0] as f64;
            let ey = py - dp[1] as f64;
            let ez = pz - dp[2] as f64;
            err_sq_sum += ex * ex + ey * ey + ez * ez;
        }
    }
    let norm_rms = (err_sq_sum * inv_n).sqrt() / dst_diag;
    if !norm_rms.is_finite() || norm_rms >= MAX_NORMALIZED_RMS {
        return None;
    }

    Some(AffineFit { a, t, normal_mat, det, norm_rms })
}

fn match_template(family: PropFamily, dst_verts: &[Vertex]) -> Option<(KitTemplate, AffineFit)> {
    if dst_verts.len() % 3 != 0 {
        return None;
    }
    let tmpl = KitTemplate::from_family_and_tris(family, dst_verts.len() / 3)?;
    let (tv, tt) = tmpl.data();
    let direct = fit_affine_with_order(tv, tt, dst_verts, false);
    if let Some(fit) = direct {
        if fit.norm_rms < 0.01 {
            return Some((tmpl, fit));
        }
    }
    let swapped = fit_affine_with_order(tv, tt, dst_verts, true);
    let best = match (direct, swapped) {
        (Some(a), Some(b)) => if a.norm_rms <= b.norm_rms { a } else { b },
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some((tmpl, best))
}

/// Splits an unindexed triangle soup `verts` into position-welded connected components
/// (preserving ascending original triangle order inside each component!).
fn split_connected_components(verts: &[Vertex]) -> Vec<Vec<usize>> {
    let n_tris = verts.len() / 3;
    if n_tris == 0 {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..n_tris).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut first_tri_by_vkey: HashMap<[i64; 3], usize> = HashMap::with_capacity(n_tris * 2);
    for ti in 0..n_tris {
        for k in 0..3 {
            let p = verts[ti * 3 + k].position;
            let key = [
                (p[0] * CC_WELD_SCALE).round() as i64,
                (p[1] * CC_WELD_SCALE).round() as i64,
                (p[2] * CC_WELD_SCALE).round() as i64,
            ];
            if let Some(&prev_ti) = first_tri_by_vkey.get(&key) {
                let ra = find(&mut parent, ti);
                let rb = find(&mut parent, prev_ti);
                if ra != rb {
                    parent[ra] = rb;
                }
            } else {
                first_tri_by_vkey.insert(key, ti);
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    for ti in 0..n_tris {
        let r = find(&mut parent, ti);
        let entry = by_root.entry(r).or_insert_with(|| {
            order.push(r);
            Vec::new()
        });
        entry.push(ti);
    }
    order.into_iter().filter_map(|r| by_root.remove(&r)).collect()
}

fn component_vertex_color(verts: &[Vertex]) -> [f32; 4] {
    if verts.is_empty() {
        return [1.0; 4];
    }
    let mut sum = [0.0f64; 3];
    for v in verts {
        sum[0] += v.color[0] as f64;
        sum[1] += v.color[1] as f64;
        sum[2] += v.color[2] as f64;
    }
    let inv = 1.0 / (verts.len() as f64);
    [
        ((sum[0] * inv) as f32).clamp(0.74, 1.24),
        ((sum[1] * inv) as f32).clamp(0.74, 1.24),
        ((sum[2] * inv) as f32).clamp(0.74, 1.24),
        1.0,
    ]
}

fn append_transformed_mesh(out: &mut Vec<Vertex>, mesh_kind: KitMesh, fit: &AffineFit, color: [f32; 4]) {
    let mesh = parsed_meshes().get(mesh_kind);
    out.reserve(mesh.tris.len() * 3);
    let order = if fit.det < 0.0 { [0usize, 2, 1] } else { [0, 1, 2] };
    for &tri in &mesh.tris {
        for &k in &order {
            let (vi, ti, ni) = tri[k];
            let wp = fit.transform_point(mesh.positions[vi]);
            let wn = fit.transform_normal(mesh.normals[ni]);
            let uv = mesh.uvs[ti];
            out.push(Vertex {
                position: wp.into(),
                color,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
}

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_kit_material(
    scene: &mut LevelSceneData,
    is_clockwork: bool,
    sector_fog: SectorFogOverride,
) -> usize {
    let (alb_path, pbr_path, normal_strength) = if is_clockwork {
        (CLOCK_ALBEDO_TEX_PATH, CLOCK_PBR_TEX_PATH, 1.28)
    } else {
        (MANSION_ALBEDO_TEX_PATH, MANSION_PBR_TEX_PATH, 1.25)
    };
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let atlases = baked_atlases();
    let (alb_mips, pbr_mips) = if is_clockwork {
        (&atlases.clock_albedo_mips, &atlases.clock_pbr_mips)
    } else {
        (&atlases.mansion_albedo_mips, &atlases.mansion_pbr_mips)
    };
    let tex0 = get_or_register_tex_slot(scene, alb_path, alb_mips);
    let tex1 = get_or_register_tex_slot(scene, pbr_path, pbr_mips);

    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` shading while `albedo.a == 0`
        // keeps every pixel strictly non-emissive.
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.65,
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Summary statistics for Wave 4 Razoff Mansion prop upgrades (used in verification tests).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MansionUpgradeStats {
    pub draws_upgraded: usize,
    pub hybrid_draws: usize,
    pub chairs_intact: usize,
    pub chairs_broken: usize,
    pub benches_long: usize,
    pub benches_short: usize,
    pub barrels: usize,
    pub cellar_grates: usize,
    pub clock_faces: usize,
    pub clock_gear14s: usize,
    pub clock_axles: usize,
    pub clock_cog8s: usize,
    pub unmatched_ccs_preserved: usize,
}

fn record_match(stats: &mut MansionUpgradeStats, tmpl: KitTemplate) {
    match tmpl {
        KitTemplate::ChairIntact => stats.chairs_intact += 1,
        KitTemplate::ChairBroken => stats.chairs_broken += 1,
        KitTemplate::BenchLong => stats.benches_long += 1,
        KitTemplate::BenchShort => stats.benches_short += 1,
        KitTemplate::Barrel120 | KitTemplate::Barrel128 | KitTemplate::Barrel126 | KitTemplate::Barrel125 => {
            stats.barrels += 1;
        }
        KitTemplate::CellarGrate => stats.cellar_grates += 1,
        KitTemplate::ClockFace => stats.clock_faces += 1,
        KitTemplate::ClockGear14 => stats.clock_gear14s += 1,
        KitTemplate::ClockAxle => stats.clock_axles += 1,
        KitTemplate::ClockCog8 => stats.clock_cog8s += 1,
    }
}

/// Upgrades all static & SPO Count Razoff Mansion Furniture (`raz_chair.gf`), Giant Gothic
/// Clockwork (`raz_clock2.gf`), and Coopered Barrels / Cellar Floor Grates (`mar_baril.gf`)
/// inside `scene` with Cycles-baked 3D PBR assets, including `initially_hidden` destructible SPOs!
pub(crate) fn upgrade_mansion_props_wave4(scene: &mut LevelSceneData) {
    let _ = upgrade_mansion_props_wave4_with_stats(scene);
}

pub(crate) fn upgrade_mansion_props_wave4_with_stats(scene: &mut LevelSceneData) -> MansionUpgradeStats {
    let mut stats = MansionUpgradeStats::default();
    let orig_draw_count = scene.draws.len();

    // Whole-scene idempotency guard: if this pass already emitted any Wave 4 mansion/clockwork
    // PBR draw (in-place or hybrid companion), calling it a second time is a clean 0-op.
    let already_applied = scene.draws.iter().any(|d| {
        [Some(d.material), d.modern_material].into_iter().flatten().any(|mi| {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers.first().and_then(|l| scene.textures.get(l.texture)).is_some_and(|t| {
                    t.path == MANSION_ALBEDO_TEX_PATH || t.path == CLOCK_ALBEDO_TEX_PATH
                })
            })
        })
    });
    if already_applied {
        return stats;
    }

    let mut targets: Vec<(usize, PropFamily)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        // Deliberately DO NOT skip `d.initially_hidden` so destructible broken chair bases
        // (`swamp_50` nodes 164/165/290) and hidden SPOs are upgraded cleanly!
        // Note: `static_geo::refine_static_geometry` runs before us and may populate
        // `d.modern_vertices` (with `modern_material: None`), so we intentionally override it.
        if d.is_flame
            || d.is_cauldron_legacy
            || d.modern_only
            || d.reflection_only
            || d.modern_material.is_some()
            || d.vertices.len() < 3
        {
            continue;
        }
        let Some(mat) = scene.materials.get(d.material) else { continue };
        let family = mat.layers.first().and_then(|l| scene.textures.get(l.texture)).and_then(|t| {
            if is_raz_chair_texture(&t.path) {
                Some(PropFamily::Chair)
            } else if is_raz_clock_texture(&t.path) {
                Some(PropFamily::Clockwork)
            } else if is_mar_baril_texture(&t.path) {
                Some(PropFamily::BarrelGrate)
            } else {
                None
            }
        });
        if let Some(fam) = family {
            targets.push((di, fam));
        }
    }

    if targets.is_empty() {
        return stats;
    }

    let mut new_draws: Vec<DrawData> = Vec::new();
    let mut added_modern_tris = 0usize;

    for (di, family) in targets {
        let orig_range = scene.draws[di].vertices.clone();
        let start = orig_range.start as usize;
        let end = orig_range.end as usize;
        if end < start + 3 || end > scene.vertices.len() {
            continue;
        }
        let orig_mat_idx = scene.draws[di].material;
        let owner_node = scene.draws[di].node;
        let owner_sector = scene.draws[di].sector;
        let initially_hidden = scene.draws[di].initially_hidden;
        let no_reflection = scene.draws[di].no_reflection;
        let sector_fog = scene.materials[orig_mat_idx].sector_fog;
        let is_clockwork = family == PropFamily::Clockwork;

        let mut matched_verts: Vec<Vertex> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();
        let mut matched_any = false;

        // 1. Whole-draw fast path (handles multi-CC single props: clock face 164t, gear14 256t,
        //    axle 223t, cog8 108t, cellar grate 62t, single intact/broken chairs & single barrels!)
        if let Some((tmpl, fit)) = match_template(family, &scene.vertices[start..end]) {
            let color = component_vertex_color(&scene.vertices[start..end]);
            append_transformed_mesh(&mut matched_verts, tmpl.mesh(), &fit, color);
            record_match(&mut stats, tmpl);
            matched_any = true;
        } else if family != PropFamily::Clockwork {
            // 2. Per-connected-component decomposition (handles multi-chair rows, bench pairs,
            //    and multi-barrel stacks while preserving any unmatched CCs untouched!)
            let draw_slice = &scene.vertices[start..end];
            let comps = split_connected_components(draw_slice);
            let mut cc_buf: Vec<Vertex> = Vec::new();
            for tri_indices in comps {
                cc_buf.clear();
                cc_buf.reserve(tri_indices.len() * 3);
                for &ti in &tri_indices {
                    cc_buf.push(draw_slice[ti * 3]);
                    cc_buf.push(draw_slice[ti * 3 + 1]);
                    cc_buf.push(draw_slice[ti * 3 + 2]);
                }
                if let Some((tmpl, fit)) = match_template(family, &cc_buf) {
                    let color = component_vertex_color(&cc_buf);
                    append_transformed_mesh(&mut matched_verts, tmpl.mesh(), &fit, color);
                    record_match(&mut stats, tmpl);
                    matched_any = true;
                } else {
                    unmatched_verts.extend_from_slice(&cc_buf);
                    stats.unmatched_ccs_preserved += 1;
                }
            }
        }

        if !matched_any || matched_verts.is_empty() {
            continue;
        }

        let kit_mat = get_or_register_kit_material(scene, is_clockwork, sector_fog);
        stats.draws_upgraded += 1;

        if unmatched_verts.is_empty() {
            // Clean 100% in-place upgrade (zero extra draw calls!)
            let mod_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let mod_end = scene.vertices.len() as u32;
            let draw = &mut scene.draws[di];
            draw.modern_vertices = Some(mod_start..mod_end);
            draw.modern_material = Some(kit_mat);
        } else {
            // Hybrid draw: keep unmatched CCs on original draw (original Ubisoft texture),
            // emit matched CCs on companion `vertices: 0..0` draw with new PBR atlas!
            stats.hybrid_draws += 1;
            let unm_start = scene.vertices.len() as u32;
            scene.vertices.extend_from_slice(&unmatched_verts);
            let unm_end = scene.vertices.len() as u32;
            {
                let draw = &mut scene.draws[di];
                draw.modern_vertices = Some(unm_start..unm_end);
                draw.modern_material = None;
            }

            let mut lo = Vec3::MAX;
            let mut hi = Vec3::MIN;
            let mut sum = Vec3::ZERO;
            for v in &matched_verts {
                let p = Vec3::from(v.position);
                lo = lo.min(p);
                hi = hi.max(p);
                sum += p;
            }
            let center = sum / matched_verts.len() as f32;
            let m_start = scene.vertices.len() as u32;
            added_modern_tris += matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let m_end = scene.vertices.len() as u32;

            new_draws.push(DrawData {
                vertices: 0..0,
                modern_vertices: Some(m_start..m_end),
                modern_material: Some(kit_mat),
                node: owner_node,
                sector: owner_sector,
                material: kit_mat,
                center: center.into(),
                lo: lo.into(),
                hi: hi.into(),
                plane: None,
                initially_hidden,
                double_sided: false,
                is_flame: false,
                is_cauldron_legacy: false,
                modern_only: false,
                reflection_only: false,
                no_reflection,
                diamond_material: None,
            });
        }
    }

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Canonical 2003 Vertex & Triangle Templates (Appended Below)
// =============================================================================
const TMPL_CHAIR_INTACT_VERTS: &[[f32; 3]] = &[
    [1.159866, -0.636222, -1.721924], [1.005402, -0.858968, -2.002880], [0.901554, -0.586882, -2.304651],
    [1.001507, -0.393423, -2.116798], [0.903858, -0.300949, -2.304651], [1.011848, -0.131715, -2.054781],
    [1.011162, 0.382625, -2.054781], [0.981918, 0.122817, -2.121725], [0.887135, 0.117993, -2.276299],
    [1.002541, 0.638801, -2.116798], [0.910740, 0.552021, -2.304651], [0.915073, 0.801079, -2.304651],
    [1.164040, -0.964097, -1.703350], [-0.517937, 0.140215, -1.844913], [-0.669102, 0.133160, -1.564056],
    [-0.513813, -0.273870, -1.828289], [-0.333408, -0.111830, -2.075287], [-0.334587, 0.146305, -2.122168],
    [1.140430, 0.917708, -1.709818], [1.112591, 0.541998, -1.827763], [1.237743, 0.615871, -1.384480],
    [1.284584, 0.916564, -1.307091], [-0.211571, -1.136599, 1.704249], [-0.084175, -1.139798, 2.362183],
    [-0.061413, -1.249478, 2.185904], [-0.403149, -0.736781, 1.661964], [-0.802269, -0.676633, 1.116988],
    [-0.535297, 0.054897, 1.475039], [-0.628567, 0.851566, 1.661964], [-0.425549, 0.056181, 1.907729],
    [-0.960701, 0.039136, 0.561020], [-0.720318, 0.039484, 1.203691], [-0.554722, 1.253975, 1.704248],
    [-0.491776, 1.273613, 2.362185], [-0.542992, 0.954041, 2.101419], [-0.972431, 0.728694, 1.117023],
    [-1.040993, 0.662413, 0.363220], [-0.890816, 1.062082, 1.168514], [-0.779942, -1.192140, 2.000820],
    [-1.110714, -0.913139, 1.137976], [-0.983772, -1.182637, 1.217417], [-0.536850, 0.569293, -2.199781],
    [-0.836681, 0.144569, -1.924261], [-0.644417, 0.881438, -1.867708], [-1.229446, -0.324407, 0.162725],
    [-0.759937, -0.614054, -1.867708], [-1.232826, 0.981711, 0.205879], [-1.286236, 0.344844, 0.162725],
    [-0.321217, -0.344124, -2.534634], [-0.323135, -0.458855, -2.534634], [-0.407295, -0.340975, -2.534634],
    [-0.409214, -0.455706, -2.534634], [-0.206070, -0.271935, -2.304651], [-0.549141, -0.262462, -2.199781],
    [-0.303196, 0.733625, -2.534634], [-0.304832, 0.635808, -2.534634], [-0.389275, 0.736774, -2.534634],
    [-0.390911, 0.638957, -2.534634], [-0.676521, 0.931705, -1.346598], [-0.197205, 0.827128, -2.304651],
    [-0.544632, 0.830830, -2.199781], [-0.955578, 0.952871, 0.421324], [-1.272320, 1.127289, 1.217417],
    [-0.793728, 1.459181, 2.399880], [-1.125134, 1.399781, 2.086285], [-0.739861, 1.290051, 2.534632],
    [-0.847153, 0.937524, 2.269388], [-0.719322, -0.001516, 2.073189], [-0.537735, -0.934303, 2.269387],
    [-1.042625, -0.034858, 1.725054], [-0.293030, -1.254965, 2.534632], [-0.296112, -1.449227, 2.410187],
    [-0.631298, -0.685689, -1.346598], [-0.550320, -0.548384, -2.199781], [-0.208378, -0.557869, -2.304651],
    [0.009834, -0.564210, -2.329525], [0.022312, 0.821903, -2.329525], [0.549225, -0.291679, -2.304651],
    [0.556107, 0.561292, -2.304651], [-0.148712, -0.849319, -2.094851], [0.558090, 0.807385, -2.304651],
    [0.691299, 1.099460, -2.102533], [0.685867, -0.495764, -2.534634], [0.687786, -0.381033, -2.534634],
    [0.764534, -0.383840, -2.534634], [0.762615, -0.498572, -2.534634], [0.704174, 0.598899, -2.534634],
    [0.705807, 0.696716, -2.534634], [0.782555, 0.693908, -2.534634], [0.780918, 0.596092, -2.534634],
    [-0.453358, -0.842849, -2.060509], [-0.230808, -0.975233, -1.839958], [-0.575413, -0.970144, -1.782845],
    [-0.626011, -0.411633, -1.385012], [-0.243038, -0.672851, -1.244465], [-0.267448, -0.404208, -1.319359],
    [0.066963, -0.403897, -1.444077], [0.462757, -0.658860, -1.265419], [0.449413, -0.392852, -1.348763],
    [0.520985, -0.278495, -1.828449], [1.120708, -0.281159, -1.827839], [1.261875, -0.293570, -1.384480],
    [-0.521919, 0.549309, -1.828262], [-0.332706, 0.663109, -2.136042], [-0.244621, 0.548048, -1.828276],
    [0.040554, 0.683194, -1.443989], [0.512882, 0.544718, -1.828442], [0.419338, 0.686089, -1.348663],
    [0.757065, 0.951017, -1.027952], [1.094379, 0.962270, -0.995197], [1.225227, 1.220687, -1.186153],
    [-0.294083, 0.932228, -1.244465], [-0.654659, 0.669750, -1.384932], [-0.298630, 0.672028, -1.319271],
    [-0.253857, 1.250686, -1.823763], [-0.147038, 1.113559, -2.101572], [-0.453876, 1.116100, -2.067436],
    [0.999249, 1.093415, -2.010015], [0.800915, -0.510145, -2.424511], [0.802628, -0.374067, -2.424511],
    [0.814842, 0.597036, -2.424511], [0.816216, 0.706238, -2.424511], [-0.433170, -0.335040, -2.424511],
    [-0.434883, -0.471118, -2.424511], [-0.419582, 0.745265, -2.424511], [-0.420956, 0.636063, -2.424511],
    [-0.307579, -0.473701, -2.424511], [-0.305874, -0.338190, -2.424511], [-0.199326, 0.564149, -2.304651],
    [-0.293678, 0.631217, -2.424511], [-0.292313, 0.739928, -2.424511], [0.546917, -0.577612, -2.304651],
    [0.668827, -0.368972, -2.424511], [0.667122, -0.504482, -2.424511], [0.682388, 0.709146, -2.424511],
    [0.681023, 0.600436, -2.424511], [-0.602917, 1.246034, -1.767492], [-0.609604, -0.956919, -1.475861],
    [-0.273567, -0.958358, -1.540983], [-0.317837, 1.214743, -1.528795], [-0.657497, 1.203951, -1.464046],
    [-0.259506, -0.830928, 2.101420], [-0.680775, -1.459181, 2.043669], [-0.635899, -1.009592, 1.168515],
    [-0.784229, -0.857532, 0.421324], [-0.927620, -0.564052, 0.363153], [-0.871384, 0.094317, -0.576738],
    [1.327358, -0.591275, -1.350828], [0.690475, -0.863415, -2.095800], [0.770088, 1.245789, -1.809500],
    [1.131054, 1.240935, -1.678831], [0.763226, 1.217972, -1.383442], [0.080051, -0.960287, -1.594713],
    [0.792809, -0.979420, -1.830492], [1.159248, -0.612952, -0.995197], [1.296230, -0.897032, -1.205498],
    [-1.327354, 0.864278, 1.137976], [-1.067974, -0.924387, 0.205879], [-0.889244, -0.895919, 1.915926],
    [-1.272594, -0.016967, 0.936157], [0.513809, -0.950685, -1.530571], [0.082165, -0.674022, -1.368931],
    [1.198402, -0.355652, -1.096975], [0.412888, 0.949159, -1.265419], [-0.236519, -0.275065, -1.828300],
    [-0.333679, 0.369339, -2.075287], [1.158882, 0.702449, -1.096851], [0.804893, -0.368976, -1.124592],
    [-1.136559, 1.109484, 2.000820], [-0.489445, 1.391609, 2.186230], [-1.150379, 0.825758, 1.915925],
    [0.820129, -0.627722, -1.027952], [0.819450, -0.931849, -1.399887], [-0.334492, -0.370152, -2.136042],
    [0.254051, -0.380427, -2.120975], [0.254650, 0.135737, -2.125771], [0.254101, -0.122954, -2.145380],
    [0.255249, 0.652024, -2.120975], [0.766399, 0.691141, -1.124477], [0.039417, 1.222338, -1.581779],
    [0.038197, 0.947183, -1.368931], [0.467815, 1.221285, -1.516008], [0.255173, 0.393922, -2.145382],
];
const TMPL_CHAIR_INTACT_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [1, 0, 12], [3, 2, 4], [13, 14, 15], [13, 16, 17],
    [9, 18, 19], [20, 19, 21], [22, 23, 24], [25, 22, 26], [27, 28, 29], [26, 30, 31], [32, 33, 34], [35, 36, 37],
    [38, 39, 40], [41, 42, 43], [44, 42, 45], [46, 43, 47], [48, 49, 50], [51, 50, 49], [52, 53, 41], [54, 55, 56],
    [57, 56, 55], [58, 59, 60], [61, 62, 37], [46, 61, 58], [63, 64, 65], [66, 34, 65], [29, 67, 68], [69, 67, 66],
    [68, 38, 70], [71, 23, 70], [72, 45, 73], [22, 24, 71], [74, 72, 73], [74, 52, 75], [52, 76, 75], [8, 77, 78],
    [74, 75, 79], [11, 80, 81], [82, 83, 84], [84, 85, 82], [86, 87, 88], [88, 89, 86], [90, 91, 92], [93, 94, 95],
    [96, 97, 98], [99, 100, 3], [100, 99, 101], [102, 103, 104], [105, 106, 107], [108, 109, 110], [111, 112, 113], [114, 115, 116],
    [117, 11, 81], [4, 118, 119], [85, 119, 118], [11, 120, 121], [89, 121, 120], [73, 122, 123], [50, 123, 122], [41, 124, 125],
    [56, 125, 124], [52, 126, 127], [49, 127, 126], [53, 127, 122], [48, 50, 127], [74, 73, 126], [51, 126, 123], [128, 41, 129],
    [57, 129, 125], [59, 129, 130], [55, 130, 129], [60, 130, 124], [54, 56, 130], [131, 132, 133], [83, 133, 132], [78, 134, 135],
    [87, 135, 134], [2, 133, 118], [82, 85, 133], [77, 4, 132], [84, 132, 119], [10, 135, 120], [86, 89, 135], [80, 11, 134],
    [88, 134, 121], [58, 136, 116], [92, 137, 72], [94, 137, 138], [139, 140, 111], [83, 82, 133], [2, 131, 133], [131, 77, 132],
    [84, 83, 132], [87, 86, 135], [10, 78, 135], [78, 80, 134], [88, 87, 134], [55, 54, 130], [60, 59, 130], [57, 55, 129],
    [59, 128, 129], [49, 48, 127], [53, 52, 127], [52, 74, 126], [51, 49, 126], [22, 25, 141], [142, 143, 22], [61, 36, 112],
    [32, 64, 63], [93, 144, 72], [141, 25, 29], [30, 145, 146], [28, 32, 34], [91, 138, 92], [90, 92, 72], [147, 100, 101],
    [2, 148, 131], [115, 76, 59], [59, 58, 116], [11, 18, 9], [114, 136, 139], [81, 114, 149], [136, 58, 140], [11, 117, 18],
    [150, 149, 151], [90, 72, 74], [152, 91, 153], [148, 1, 153], [154, 155, 147], [156, 46, 47], [60, 43, 58], [45, 53, 73],
    [72, 157, 45], [158, 159, 39], [152, 160, 161], [162, 147, 101], [21, 150, 110], [163, 105, 107], [13, 102, 14], [164, 15, 93],
    [0, 2, 3], [103, 102, 165], [166, 20, 21], [93, 14, 146], [147, 0, 100], [162, 101, 167], [109, 166, 21], [112, 104, 113],
    [157, 44, 45], [144, 40, 157], [157, 72, 144], [145, 143, 144], [37, 62, 64], [58, 61, 112], [43, 46, 58], [168, 62, 156],
    [145, 144, 93], [31, 30, 35], [32, 35, 37], [112, 146, 14], [159, 44, 39], [44, 47, 42], [47, 43, 42], [159, 156, 47],
    [63, 33, 169], [169, 32, 63], [142, 70, 38], [142, 22, 71], [68, 69, 158], [141, 70, 23], [66, 168, 170], [66, 29, 34],
    [142, 71, 70], [141, 68, 70], [65, 168, 66], [65, 33, 63], [32, 169, 33], [65, 34, 33], [22, 141, 23], [71, 24, 23],
    [170, 168, 156], [65, 64, 168], [142, 38, 40], [68, 158, 38], [40, 144, 143], [26, 22, 143], [143, 142, 40], [40, 39, 157],
    [38, 158, 39], [39, 44, 157], [69, 170, 159], [44, 159, 47], [170, 156, 159], [156, 62, 46], [61, 46, 62], [168, 64, 62],
    [37, 36, 61], [32, 37, 64], [30, 146, 36], [32, 28, 35], [26, 143, 145], [27, 25, 31], [4, 2, 118], [118, 133, 85],
    [85, 84, 119], [119, 132, 4], [11, 10, 120], [120, 135, 89], [89, 88, 121], [121, 134, 11], [56, 57, 125], [125, 129, 41],
    [50, 51, 123], [123, 126, 73], [73, 53, 122], [122, 127, 50], [41, 60, 124], [124, 130, 56], [154, 167, 171], [95, 164, 93],
    [93, 72, 94], [155, 171, 172], [94, 72, 137], [12, 155, 172], [92, 138, 137], [75, 148, 79], [90, 79, 91], [99, 164, 96],
    [15, 164, 173], [164, 99, 174], [90, 74, 79], [175, 176, 5], [9, 106, 177], [112, 102, 104], [20, 107, 106], [111, 58, 112],
    [58, 111, 140], [178, 109, 108], [179, 139, 111], [139, 136, 140], [136, 114, 116], [115, 59, 116], [149, 117, 81], [128, 59, 76],
    [174, 99, 3], [101, 98, 167], [101, 99, 98], [154, 162, 167], [96, 95, 161], [155, 154, 171], [94, 138, 152], [153, 12, 172],
    [1, 12, 153], [1, 148, 2], [106, 104, 177], [6, 9, 177], [9, 19, 106], [105, 113, 104], [19, 20, 106], [105, 180, 113],
    [20, 166, 178], [163, 108, 181], [178, 166, 109], [151, 149, 181], [110, 151, 108], [150, 151, 110], [149, 150, 117], [109, 21, 110],
    [21, 18, 150], [154, 147, 162], [147, 155, 12], [77, 131, 75], [148, 91, 79], [91, 152, 138], [161, 94, 152], [97, 160, 171],
    [161, 95, 94], [98, 97, 171], [96, 164, 95], [164, 174, 173], [176, 16, 174], [113, 180, 111], [178, 163, 107], [111, 180, 179],
    [181, 179, 180], [179, 114, 139], [149, 114, 179], [81, 80, 76], [100, 0, 3], [147, 12, 0], [117, 150, 18], [21, 19, 18],
    [75, 131, 148], [148, 153, 91], [160, 152, 153], [161, 160, 97], [153, 172, 160], [96, 161, 97], [171, 160, 172], [80, 78, 76],
    [81, 76, 115], [81, 115, 114], [181, 149, 179], [151, 181, 108], [180, 163, 181], [178, 108, 163], [98, 99, 96], [167, 98, 171],
    [17, 175, 165], [163, 180, 105], [178, 107, 20], [105, 104, 106], [104, 103, 177], [5, 176, 174], [5, 8, 7], [3, 5, 174],
    [7, 6, 175], [6, 10, 9], [8, 5, 4], [10, 8, 78], [13, 15, 16], [16, 15, 173], [165, 13, 17], [103, 165, 177],
    [175, 16, 176], [182, 177, 165], [17, 16, 175], [16, 173, 174], [165, 175, 182], [6, 182, 175], [7, 175, 5], [6, 177, 182],
    [77, 8, 4], [128, 52, 41], [8, 10, 6], [52, 128, 76], [78, 75, 76], [75, 78, 77], [102, 13, 165], [170, 69, 66],
    [158, 69, 159], [141, 29, 68], [29, 28, 34], [29, 66, 67], [69, 68, 67], [28, 31, 35], [31, 25, 26], [25, 27, 29],
    [28, 27, 31], [26, 145, 30], [35, 30, 36], [146, 145, 93], [112, 36, 146], [14, 102, 112], [93, 15, 14], [60, 41, 43],
    [45, 42, 53], [41, 53, 42],
];

const TMPL_CHAIR_BROKEN_VERTS: &[[f32; 3]] = &[
    [0.914528, -0.771855, 0.042990], [0.760063, -0.994601, -0.237967], [0.656212, -0.722515, -0.539736],
    [0.756168, -0.529056, -0.351885], [0.658520, -0.436582, -0.539736], [0.766506, -0.267348, -0.289867],
    [0.765823, 0.246992, -0.289867], [0.736580, -0.012816, -0.356810], [0.641796, -0.017640, -0.511383],
    [0.757202, 0.503168, -0.351885], [0.665401, 0.416388, -0.539736], [0.669735, 0.665446, -0.539736],
    [0.918701, -1.099730, 0.061563], [-0.763279, 0.004581, -0.079998], [-0.578751, -0.247463, -0.310373],
    [-0.579926, 0.010672, -0.357252], [0.895092, 0.782075, 0.055096], [0.867249, 0.406365, -0.062847],
    [0.992405, 0.480238, 0.380436], [1.039246, 0.780931, 0.457825], [-0.782188, 0.433660, -0.434866],
    [-1.082020, 0.008936, -0.159346], [-0.889759, 0.745805, -0.102793], [-0.566559, -0.479757, -0.769718],
    [-0.568478, -0.594488, -0.769718], [-0.652637, -0.476608, -0.769718], [-0.654556, -0.591339, -0.769718],
    [-0.451408, -0.407568, -0.539736], [-0.794479, -0.398096, -0.434866], [-0.548534, 0.597992, -0.769718],
    [-0.550171, 0.500175, -0.769718], [-0.634613, 0.601141, -0.769718], [-0.636250, 0.503324, -0.769718],
    [-0.921860, 0.796072, 0.418316], [-0.442543, 0.691495, -0.539736], [-0.789974, 0.695197, -0.434866],
    [-0.876637, -0.821322, 0.418316], [-1.005280, -0.749687, -0.102793], [-0.795658, -0.684017, -0.434866],
    [-0.453716, -0.693502, -0.539736], [-0.235504, -0.699843, -0.564611], [-0.223026, 0.686270, -0.564611],
    [0.303886, -0.427312, -0.539736], [0.310768, 0.425659, -0.539736], [-0.394051, -0.984952, -0.329937],
    [0.312752, 0.671752, -0.539736], [0.445961, 0.963827, -0.337618], [0.440529, -0.631397, -0.769718],
    [0.442448, -0.516666, -0.769718], [0.519196, -0.519473, -0.769718], [0.517277, -0.634205, -0.769718],
    [0.458832, 0.463266, -0.769718], [0.460468, 0.561083, -0.769718], [0.537216, 0.558275, -0.769718],
    [0.535580, 0.460459, -0.769718], [-0.698696, -0.978482, -0.295593], [-0.476147, -1.110866, -0.075045],
    [-0.820755, -1.105777, -0.017931], [-0.871349, -0.547266, 0.379904], [-0.488377, -0.808484, 0.520451],
    [-0.512791, -0.539841, 0.445557], [-0.178379, -0.539530, 0.320837], [0.217419, -0.794493, 0.499495],
    [0.204075, -0.528485, 0.416153], [0.275646, -0.414128, -0.063534], [0.875370, -0.416792, -0.062923],
    [1.016537, -0.429203, 0.380434], [-0.767262, 0.413676, -0.063349], [-0.578045, 0.527476, -0.371128],
    [-0.489964, 0.412415, -0.063362], [-0.204784, 0.547561, 0.320925], [0.267544, 0.409085, -0.063526],
    [0.173996, 0.550456, 0.416252], [0.511723, 0.815384, 0.736963], [0.849041, 0.826637, 0.769718],
    [0.979885, 1.085054, 0.578760], [-0.539421, 0.796595, 0.520451], [-0.899998, 0.534117, 0.379984],
    [-0.543972, 0.536395, 0.445644], [-0.499199, 1.115053, -0.058849], [-0.392376, 0.977926, -0.336658],
    [-0.699215, 0.980467, -0.302521], [0.753910, 0.957782, -0.245102], [0.555576, -0.645778, -0.659595],
    [0.557289, -0.509700, -0.659595], [0.569500, 0.461403, -0.659595], [0.570873, 0.570605, -0.659595],
    [-0.678509, -0.470673, -0.659595], [-0.680222, -0.606751, -0.659595], [-0.664921, 0.609632, -0.659595],
    [-0.666298, 0.500430, -0.659595], [-0.552917, -0.609334, -0.659595], [-0.551212, -0.473823, -0.659595],
    [-0.444664, 0.428516, -0.539736], [-0.539021, 0.495584, -0.659595], [-0.537651, 0.604294, -0.659595],
    [0.301579, -0.713245, -0.539736], [0.423489, -0.504605, -0.659595], [0.421783, -0.640115, -0.659595],
    [0.437050, 0.573513, -0.659595], [0.435680, 0.464803, -0.659595], [-0.854942, -1.092552, 0.289055],
    [-0.518906, -1.093991, 0.223932], [-0.563175, 1.079110, 0.236118], [-0.902836, 1.068318, 0.300867],
    [1.082020, -0.726908, 0.414085], [0.445137, -0.999048, -0.330885], [-0.848255, 1.110401, -0.002577],
    [0.524750, 1.110156, -0.044584], [0.885712, 1.105302, 0.086084], [0.517883, 1.082339, 0.381474],
    [-0.165287, -1.095920, 0.170202], [0.547470, -1.115053, -0.065578], [0.913910, -0.748585, 0.769718],
    [1.050892, -1.032665, 0.559418], [0.268471, -1.086318, 0.234344], [-0.163174, -0.809655, 0.395983],
    [0.953064, -0.491285, 0.667940], [0.167549, 0.813526, 0.499495], [-0.481857, -0.410698, -0.063385],
    [-0.759155, -0.409503, -0.063374], [-0.579018, 0.233706, -0.310373], [0.913544, 0.566816, 0.668064],
    [0.559555, -0.504609, 0.640322], [0.574791, -0.763355, 0.736963], [0.574108, -1.067482, 0.365028],
    [-0.579830, -0.505785, -0.371128], [0.008713, -0.516060, -0.356060], [0.009308, 0.000104, -0.360857],
    [0.008759, -0.258587, -0.380466], [0.009911, 0.516391, -0.356060], [0.521061, 0.555508, 0.640436],
    [-0.205921, 1.086705, 0.183136], [-0.207142, 0.811550, 0.395983], [0.222477, 1.085652, 0.248905],
    [0.009834, 0.258289, -0.380466], [-0.895107, -0.768165, -0.208063], [-0.834404, 0.764798, -0.231993],
    [-0.978558, 0.765943, 0.170736], [-0.927074, -0.813113, 0.163033],
];
const TMPL_CHAIR_BROKEN_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11], [1, 0, 12], [3, 2, 4], [13, 14, 15], [9, 16, 17],
    [18, 17, 19], [20, 21, 22], [23, 24, 25], [26, 25, 24], [27, 28, 20], [29, 30, 31], [32, 31, 30], [33, 34, 35],
    [36, 37, 38], [39, 36, 38], [39, 27, 40], [27, 41, 40], [8, 42, 43], [39, 40, 44], [11, 45, 46], [47, 48, 49],
    [49, 50, 47], [51, 52, 53], [53, 54, 51], [55, 56, 57], [58, 59, 60], [61, 62, 63], [64, 65, 3], [65, 64, 66],
    [67, 68, 69], [70, 71, 72], [73, 74, 75], [76, 77, 78], [79, 80, 81], [82, 11, 46], [4, 83, 84], [50, 84, 83],
    [11, 85, 86], [54, 86, 85], [38, 87, 88], [25, 88, 87], [20, 89, 90], [31, 90, 89], [27, 91, 92], [24, 92, 91],
    [28, 92, 87], [23, 25, 92], [39, 38, 91], [26, 91, 88], [93, 20, 94], [32, 94, 90], [34, 94, 95], [30, 95, 94],
    [35, 95, 89], [29, 31, 95], [96, 97, 98], [48, 98, 97], [43, 99, 100], [52, 100, 99], [2, 98, 83], [47, 50, 98],
    [42, 4, 97], [49, 97, 84], [10, 100, 85], [51, 54, 100], [45, 11, 99], [53, 99, 86], [59, 101, 102], [103, 104, 76],
    [48, 47, 98], [2, 96, 98], [96, 42, 97], [49, 48, 97], [52, 51, 100], [10, 43, 100], [43, 45, 99], [53, 52, 99],
    [30, 29, 95], [35, 34, 95], [32, 30, 94], [34, 93, 94], [24, 23, 92], [28, 27, 92], [27, 39, 91], [26, 24, 91],
    [56, 102, 57], [105, 65, 66], [2, 106, 96], [80, 41, 34], [11, 16, 9], [79, 107, 103], [46, 79, 108], [11, 82, 16],
    [109, 108, 110], [111, 56, 112], [106, 1, 112], [113, 114, 105], [35, 22, 33], [37, 28, 38], [111, 115, 116], [117, 105, 66],
    [19, 109, 75], [118, 70, 72], [119, 120, 58], [0, 2, 3], [68, 67, 121], [122, 18, 19], [105, 0, 65], [117, 66, 123],
    [74, 122, 19], [77, 69, 78], [4, 2, 83], [83, 98, 50], [50, 49, 84], [84, 97, 4], [11, 10, 85], [85, 100, 54],
    [54, 53, 86], [86, 99, 11], [31, 32, 90], [90, 94, 20], [25, 26, 88], [88, 91, 38], [38, 28, 87], [87, 92, 25],
    [20, 35, 89], [89, 95, 31], [113, 123, 124], [60, 119, 58], [58, 36, 59], [114, 124, 125], [59, 36, 101], [12, 114, 125],
    [57, 102, 101], [40, 106, 44], [55, 44, 56], [64, 119, 61], [120, 119, 126], [119, 64, 127], [55, 39, 44], [128, 129, 5],
    [9, 71, 130], [77, 67, 69], [18, 72, 71], [76, 33, 77], [33, 76, 104], [131, 74, 73], [132, 103, 76], [103, 107, 104],
    [107, 79, 81], [80, 34, 81], [108, 82, 46], [93, 34, 41], [127, 64, 3], [66, 63, 123], [66, 64, 63], [113, 117, 123],
    [61, 60, 116], [114, 113, 124], [59, 102, 111], [112, 12, 125], [1, 12, 112], [1, 106, 2], [71, 69, 130], [6, 9, 130],
    [9, 17, 71], [70, 78, 69], [17, 18, 71], [70, 133, 78], [18, 122, 131], [118, 73, 134], [131, 122, 74], [110, 108, 134],
    [75, 110, 73], [109, 110, 75], [108, 109, 82], [74, 19, 75], [19, 16, 109], [113, 105, 117], [105, 114, 12], [42, 96, 40],
    [106, 56, 44], [56, 111, 102], [116, 59, 111], [62, 115, 124], [116, 60, 59], [63, 62, 124], [61, 119, 60], [119, 127, 126],
    [129, 14, 127], [78, 133, 76], [131, 118, 72], [76, 133, 132], [134, 132, 133], [132, 79, 103], [108, 79, 132], [46, 45, 41],
    [65, 0, 3], [105, 12, 0], [82, 109, 16], [19, 17, 16], [40, 96, 106], [106, 112, 56], [115, 111, 112], [116, 115, 62],
    [112, 125, 115], [61, 116, 62], [124, 115, 125], [45, 43, 41], [46, 41, 80], [46, 80, 79], [134, 108, 132], [110, 134, 73],
    [133, 118, 134], [131, 73, 118], [63, 64, 61], [123, 63, 124], [15, 128, 121], [118, 133, 70], [131, 72, 18], [70, 69, 71],
    [69, 68, 130], [5, 129, 127], [5, 8, 7], [3, 5, 127], [7, 6, 128], [6, 10, 9], [8, 5, 4], [10, 8, 43],
    [13, 120, 14], [14, 120, 126], [121, 13, 15], [68, 121, 130], [128, 14, 129], [135, 130, 121], [15, 14, 128], [14, 126, 127],
    [121, 128, 135], [6, 135, 128], [7, 128, 5], [6, 130, 135], [42, 8, 4], [93, 27, 20], [8, 10, 6], [27, 93, 41],
    [43, 40, 41], [40, 43, 42], [67, 13, 121], [35, 20, 22], [37, 21, 28], [20, 28, 21], [136, 126, 39], [126, 136, 120],
    [34, 137, 81], [107, 81, 138], [139, 55, 57], [34, 68, 137], [36, 58, 139], [101, 139, 57], [138, 67, 77], [104, 107, 138],
    [139, 136, 55], [33, 104, 138], [33, 138, 77], [138, 137, 67], [36, 139, 101], [139, 58, 120], [55, 136, 39], [139, 120, 136],
    [68, 67, 137], [138, 81, 137], [13, 21, 37], [13, 37, 120], [22, 21, 13], [22, 13, 67],
];

const TMPL_BENCH_LONG_VERTS: &[[f32; 3]] = &[
    [-3.331448, -1.289204, -1.379253], [-2.975422, -1.816185, -1.509661], [-2.601427, -1.495514, -1.344782],
    [-2.146564, -1.941174, -1.706018], [-1.046577, -1.710587, -1.713011], [-1.046577, -1.854641, -1.840086],
    [0.134747, -1.739429, -1.777651], [0.094494, -1.823582, -1.881472], [1.234730, -1.902714, -1.840485],
    [1.275398, -1.700970, -1.707703], [2.377060, -1.953377, -1.698059], [2.845463, -1.514797, -1.321728],
    [3.082237, -1.816185, -1.533073], [3.518761, -1.289204, -1.378733], [-3.232992, -0.625031, -1.393141],
    [-2.810823, -0.624313, -1.251753], [-1.683727, -0.681999, -1.431004], [0.121571, -0.901932, -1.589214],
    [1.804096, -0.758915, -1.449127], [3.080311, -0.624313, -1.216600], [3.394028, -0.625031, -1.401358],
    [-3.232992, 0.039143, -1.367428], [-2.824381, 0.086994, -1.242001], [-1.643055, 0.106222, -1.420010],
    [0.108051, 0.269039, -1.539026], [1.749870, 0.163910, -1.434834], [3.093868, 0.058151, -1.210707],
    [3.394032, 0.039143, -1.375132], [-3.331448, 0.703318, -1.315134], [-2.574625, 0.786051, -1.314198],
    [-1.060135, 0.952133, -1.587923], [0.066963, 1.019434, -1.643223], [1.261841, 0.971361, -1.585712],
    [2.985420, 0.702158, -1.246965], [3.518761, 0.703318, -1.314699], [-2.985695, 1.342173, -1.398352],
    [-2.189747, 1.442423, -1.558199], [-1.005909, 1.373026, -1.691536], [0.094074, 1.286497, -1.729912],
    [1.248287, 1.411484, -1.687147], [2.377060, 1.442423, -1.557974], [3.285580, 1.238424, -1.370325],
    [-2.281677, -2.039711, -1.982901], [-3.160267, -1.907223, -1.934568], [-1.115692, -1.947990, -2.019619],
    [0.093845, -1.915066, -2.031685], [1.302494, -1.998947, -2.019878], [2.513367, -2.052647, -1.980883],
    [3.260849, -1.907223, -1.940052], [3.723568, -1.348621, -1.893009], [3.591354, -0.644600, -1.865566],
    [3.591354, 0.059423, -1.820478], [3.723568, 0.763447, -1.771605], [3.476395, 1.315063, -1.873289],
    [2.513367, 1.546900, -1.826576], [1.316864, 1.514105, -1.866673], [0.093399, 1.381618, -1.880703],
    [-1.072582, 1.473341, -1.868059], [-2.327450, 1.546900, -1.826576], [-3.171154, 1.440636, -1.779558],
    [-3.537653, 0.763447, -1.771605], [-3.433290, 0.059425, -1.818426], [-3.433290, -0.644600, -1.863523],
    [-3.537653, -1.348621, -1.893009],
];
const TMPL_BENCH_LONG_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 2, 1], [2, 3, 4], [5, 4, 3], [4, 5, 6], [7, 6, 5], [6, 7, 8], [8, 9, 6],
    [9, 8, 10], [10, 11, 9], [11, 10, 12], [12, 13, 11], [14, 0, 15], [2, 15, 0], [15, 2, 16], [4, 16, 2],
    [16, 4, 17], [6, 17, 4], [17, 6, 9], [9, 18, 17], [18, 9, 11], [11, 19, 18], [19, 11, 13], [13, 20, 19],
    [21, 14, 22], [15, 22, 14], [22, 15, 16], [16, 23, 22], [23, 16, 17], [17, 24, 23], [24, 17, 25], [18, 25, 17],
    [25, 18, 26], [19, 26, 18], [26, 19, 27], [20, 27, 19], [28, 21, 22], [22, 29, 28], [29, 22, 23], [23, 30, 29],
    [30, 23, 24], [24, 31, 30], [31, 24, 32], [25, 32, 24], [32, 25, 33], [26, 33, 25], [33, 26, 34], [27, 34, 26],
    [35, 28, 29], [29, 36, 35], [36, 29, 30], [30, 37, 36], [37, 30, 38], [31, 38, 30], [38, 31, 32], [32, 39, 38],
    [39, 32, 33], [33, 40, 39], [40, 33, 41], [34, 41, 33], [3, 1, 42], [43, 42, 1], [5, 3, 44], [42, 44, 3],
    [7, 5, 45], [44, 45, 5], [8, 7, 46], [45, 46, 7], [10, 8, 47], [46, 47, 8], [12, 10, 48], [47, 48, 10],
    [13, 12, 49], [48, 49, 12], [20, 13, 50], [49, 50, 13], [27, 20, 51], [50, 51, 20], [34, 27, 52], [51, 52, 27],
    [41, 34, 53], [52, 53, 34], [40, 41, 54], [53, 54, 41], [39, 40, 55], [54, 55, 40], [38, 39, 56], [55, 56, 39],
    [37, 38, 57], [56, 57, 38], [36, 37, 58], [57, 58, 37], [35, 36, 59], [58, 59, 36], [28, 35, 60], [59, 60, 35],
    [21, 28, 61], [60, 61, 28], [14, 21, 62], [61, 62, 21], [0, 14, 63], [62, 63, 14], [1, 0, 43], [63, 43, 0],
];

const TMPL_BENCH_SHORT_VERTS: &[[f32; 3]] = &[
    [-2.902058, 1.083673, -0.881460], [-1.969288, 1.064066, -1.020248], [-2.586504, 0.637068, -0.426275],
    [-3.371025, 1.234064, -0.095037], [-0.678253, 1.075117, -0.858818], [-0.843227, 0.630341, -0.396217],
    [0.935947, 1.061192, -0.926233], [1.473198, 0.613575, -0.417131], [2.049171, 1.052717, -0.980120],
    [2.990147, 0.614285, -0.347010], [3.132160, 1.071501, -0.728462], [3.569931, 1.227436, 0.168631],
    [-3.186129, 0.910164, 0.669891], [-3.601191, 1.383093, 0.410053], [-1.839348, 0.734077, 0.684326],
    [1.937553, 0.708138, 0.759201], [3.293438, 0.938473, 1.020306], [3.720154, 1.425531, 0.835995],
    [-3.159149, 1.329693, 1.692022], [-3.723572, 1.588383, 0.955893], [-1.228249, 1.381210, 1.872499],
    [1.534142, 1.313992, 1.848186], [3.085369, 1.321842, 1.926441], [3.542309, 1.669443, 1.437899],
    [-3.570854, 1.862200, 1.554760], [-2.862896, 2.013172, 1.867392], [-1.225700, 2.052645, 2.002815],
    [0.896969, 1.973404, 1.944120], [2.249069, 1.991943, 2.031685], [3.142361, 1.935997, 1.964048],
];
const TMPL_BENCH_SHORT_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [1, 4, 5], [5, 2, 1], [4, 6, 7], [7, 5, 4], [6, 8, 9], [9, 7, 6],
    [9, 10, 11], [10, 9, 8], [3, 2, 12], [12, 13, 3], [2, 5, 14], [14, 12, 2], [5, 7, 15], [15, 14, 5],
    [15, 9, 16], [9, 15, 7], [9, 11, 17], [17, 16, 9], [13, 12, 18], [18, 19, 13], [18, 14, 20], [14, 18, 12],
    [14, 15, 21], [21, 20, 14], [15, 16, 22], [22, 21, 15], [16, 17, 23], [23, 22, 16], [24, 18, 25], [18, 24, 19],
    [18, 20, 26], [26, 25, 18], [20, 21, 27], [27, 26, 20], [21, 22, 28], [28, 27, 21], [22, 23, 29], [29, 28, 22],
];

const TMPL_BARREL_120_VERTS: &[[f32; 3]] = &[
    [-0.918293, -0.343338, -1.717182], [-0.443146, -0.972397, -1.229951], [-1.000938, -0.374237, -1.229950],
    [-0.406556, -0.892105, -1.717181], [0.374235, -1.000938, -1.229951], [0.343335, -0.918289, -1.717182],
    [0.972394, -0.443146, -1.229951], [0.892105, -0.406555, -1.717182], [1.000938, 0.374237, -1.229951],
    [0.918291, 0.343338, -1.717182], [0.443146, 0.972397, -1.229951], [0.406555, 0.892105, -1.717182],
    [-0.374236, 1.000938, -1.229951], [-0.343336, 0.918289, -1.717182], [-0.972395, 0.443146, -1.229950],
    [-0.892106, 0.406555, -1.717181], [-0.483802, -1.061607, -0.786206], [-1.092768, -0.408569, -0.786206],
    [0.408569, -1.092766, -0.786206], [1.061605, -0.483803, -0.786207], [1.092768, 0.408569, -0.786206],
    [0.483800, 1.061607, -0.786207], [-0.408569, 1.092766, -0.786206], [-1.061605, 0.483803, -0.786206],
    [-0.483802, -1.061607, 0.158251], [-1.092768, -0.408569, 0.158251], [0.408569, -1.092766, 0.158250],
    [1.061605, -0.483803, 0.158250], [1.092768, 0.408569, 0.158250], [0.483801, 1.061607, 0.158250],
    [-0.408569, 1.092766, 0.158251], [-1.061605, 0.483803, 0.158251], [-0.369596, -0.811005, 1.119548],
    [-0.834810, -0.312126, 1.119548], [0.312123, -0.834808, 1.119548], [0.811006, -0.369598, 1.119548],
    [0.834811, 0.312126, 1.119547], [0.369596, 0.811005, 1.119548], [-0.312122, 0.834808, 1.119547],
    [-0.811005, 0.369598, 1.119548], [-0.369596, -0.811005, 1.717182], [-0.834810, -0.312126, 1.717182],
    [0.312123, -0.834808, 1.717181], [0.811006, -0.369598, 1.717181], [0.834811, 0.312126, 1.717181],
    [0.369596, 0.811005, 1.717181], [-0.312122, 0.834808, 1.717182], [-0.811005, 0.369598, 1.717182],
    [0.000000, 0.000000, 1.490649], [-0.738770, -0.276215, 1.490649], [-0.327076, -0.717705, 1.490649],
    [0.276216, -0.738770, 1.490648], [0.717704, -0.327080, 1.490648], [0.738771, 0.276215, 1.490648],
    [0.327076, 0.717705, 1.490648], [-0.276216, 0.738770, 1.490648], [-0.717703, 0.327080, 1.490649],
    [-0.327076, -0.717705, 1.713875], [-0.738770, -0.276215, 1.713876], [0.276216, -0.738770, 1.713875],
    [0.717704, -0.327080, 1.713875], [0.738771, 0.276215, 1.713874], [0.327076, 0.717705, 1.713875],
    [-0.276215, 0.738770, 1.713875], [-0.717703, 0.327080, 1.713875],
];
const TMPL_BARREL_120_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 15, 14], [15, 2, 14], [15, 0, 2],
    [2, 16, 17], [2, 1, 16], [1, 18, 16], [1, 4, 18], [4, 19, 18], [4, 6, 19], [6, 20, 19], [6, 8, 20],
    [8, 21, 20], [8, 10, 21], [10, 22, 21], [10, 12, 22], [12, 23, 22], [12, 14, 23], [14, 17, 23], [14, 2, 17],
    [17, 24, 25], [17, 16, 24], [16, 26, 24], [16, 18, 26], [18, 27, 26], [18, 19, 27], [19, 28, 27], [19, 20, 28],
    [20, 29, 28], [20, 21, 29], [21, 30, 29], [21, 22, 30], [22, 31, 30], [22, 23, 31], [23, 25, 31], [23, 17, 25],
    [25, 32, 33], [25, 24, 32], [24, 34, 32], [24, 26, 34], [26, 35, 34], [26, 27, 35], [27, 36, 35], [27, 28, 36],
    [28, 37, 36], [28, 29, 37], [29, 38, 37], [29, 30, 38], [30, 39, 38], [30, 31, 39], [31, 33, 39], [31, 25, 33],
    [33, 40, 41], [33, 32, 40], [32, 42, 40], [32, 34, 42], [34, 43, 42], [34, 35, 43], [35, 44, 43], [35, 36, 44],
    [36, 45, 44], [36, 37, 45], [37, 46, 45], [37, 38, 46], [38, 47, 46], [38, 39, 47], [39, 41, 47], [39, 33, 41],
    [48, 49, 50], [48, 50, 51], [48, 51, 52], [48, 52, 53], [48, 53, 54], [48, 54, 55], [48, 55, 56], [48, 56, 49],
    [41, 40, 57], [57, 58, 41], [40, 42, 59], [59, 57, 40], [42, 43, 60], [60, 59, 42], [43, 44, 61], [61, 60, 43],
    [44, 45, 62], [62, 61, 44], [45, 46, 63], [63, 62, 45], [46, 47, 64], [64, 63, 46], [47, 41, 58], [58, 64, 47],
    [58, 57, 50], [50, 49, 58], [57, 59, 51], [51, 50, 57], [59, 60, 52], [52, 51, 59], [60, 61, 53], [53, 52, 60],
    [61, 62, 54], [54, 53, 61], [62, 63, 55], [55, 54, 62], [63, 64, 56], [56, 55, 63], [64, 58, 49], [49, 56, 64],
];

const TMPL_BARREL_128_VERTS: &[[f32; 3]] = &[
    [-0.228242, 0.945520, -1.572940], [-0.910674, 0.551512, -1.111867], [-0.248775, 1.030618, -1.107031],
    [-0.835496, 0.505972, -1.577400], [-1.039127, -0.250664, -1.113852], [-0.953330, -0.229967, -1.579211],
    [-0.558869, -0.906004, -1.111788], [-0.512745, -0.831200, -1.577321], [0.248755, -1.030622, -1.106918],
    [0.228207, -0.945527, -1.572837], [0.910649, -0.551520, -1.102074], [0.835467, -0.505978, -1.568388],
    [1.039099, 0.250657, -1.100084], [0.953308, 0.229965, -1.566570], [0.558853, 0.906001, -1.102148],
    [0.512698, 0.831192, -1.568459], [-0.994235, 0.602108, -0.687996], [-0.271589, 1.125172, -0.682695],
    [-1.134460, -0.273660, -0.690148], [-0.610144, -0.989126, -0.687915], [0.271579, -1.125175, -0.682570],
    [0.994211, -0.602113, -0.677267], [1.134447, 0.273659, -0.675112], [0.610113, 0.989118, -0.677376],
    [-0.994234, 0.602109, 0.215153], [-0.271598, 1.125170, 0.220450], [-1.134454, -0.273659, 0.212991],
    [-0.610137, -0.989123, 0.215243], [0.271582, -1.125174, 0.220578], [0.994214, -0.602111, 0.225880],
    [1.134442, 0.273658, 0.228027], [0.610126, 0.989122, 0.225772], [-0.759528, 0.459977, 1.135659],
    [-0.207483, 0.859566, 1.139702], [-0.866659, -0.209061, 1.134016], [-0.466103, -0.755633, 1.135743],
    [0.207473, -0.859567, 1.139815], [0.759519, -0.459978, 1.143856], [0.866656, 0.209060, 1.145508],
    [0.466108, 0.755633, 1.143789], [-0.759526, 0.459977, 1.707160], [-0.207480, 0.859567, 1.711200],
    [-0.866665, -0.209063, 1.705509], [-0.466112, -0.755636, 1.707222], [0.207484, -0.859565, 1.711301],
    [0.759517, -0.459980, 1.715342], [0.866653, 0.209058, 1.717000], [0.466110, 0.755632, 1.715270],
    [-0.000000, 0.000000, 1.494624], [-0.183619, 0.760676, 1.494583], [-0.672140, 0.407061, 1.491021],
    [-0.766944, -0.185007, 1.489553], [-0.412486, -0.668701, 1.491061], [0.183606, -0.760677, 1.494667],
    [0.672133, -0.407064, 1.498240], [0.766953, 0.185008, 1.499703], [0.412498, 0.668705, 1.498211],
    [-0.672158, 0.407057, 1.704455], [-0.183598, 0.760681, 1.708055], [-0.766950, -0.185008, 1.703007],
    [-0.412488, -0.668702, 1.704529], [0.183615, -0.760675, 1.708137], [0.672142, -0.407061, 1.711710],
    [0.766942, 0.185005, 1.713165], [0.412480, 0.668701, 1.711644], [0.000000, -0.000000, -1.717000],
];
const TMPL_BARREL_128_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 15, 14], [15, 2, 14], [15, 0, 2],
    [2, 16, 17], [2, 1, 16], [1, 18, 16], [1, 4, 18], [4, 19, 18], [4, 6, 19], [6, 20, 19], [6, 8, 20],
    [8, 21, 20], [8, 10, 21], [10, 22, 21], [10, 12, 22], [12, 23, 22], [12, 14, 23], [14, 17, 23], [14, 2, 17],
    [17, 24, 25], [17, 16, 24], [16, 26, 24], [16, 18, 26], [18, 27, 26], [18, 19, 27], [19, 28, 27], [19, 20, 28],
    [20, 29, 28], [20, 21, 29], [21, 30, 29], [21, 22, 30], [22, 31, 30], [22, 23, 31], [23, 25, 31], [23, 17, 25],
    [25, 32, 33], [25, 24, 32], [24, 34, 32], [24, 26, 34], [26, 35, 34], [26, 27, 35], [27, 36, 35], [27, 28, 36],
    [28, 37, 36], [28, 29, 37], [29, 38, 37], [29, 30, 38], [30, 39, 38], [30, 31, 39], [31, 33, 39], [31, 25, 33],
    [33, 40, 41], [33, 32, 40], [32, 42, 40], [32, 34, 42], [34, 43, 42], [34, 35, 43], [35, 44, 43], [35, 36, 44],
    [36, 45, 44], [36, 37, 45], [37, 46, 45], [37, 38, 46], [38, 47, 46], [38, 39, 47], [39, 41, 47], [39, 33, 41],
    [48, 49, 50], [48, 50, 51], [48, 51, 52], [48, 52, 53], [48, 53, 54], [48, 54, 55], [48, 55, 56], [48, 56, 49],
    [41, 40, 57], [57, 58, 41], [40, 42, 59], [59, 57, 40], [42, 43, 60], [60, 59, 42], [43, 44, 61], [61, 60, 43],
    [44, 45, 62], [62, 61, 44], [45, 46, 63], [63, 62, 45], [46, 47, 64], [64, 63, 46], [47, 41, 58], [58, 64, 47],
    [58, 57, 50], [50, 49, 58], [57, 59, 51], [51, 50, 57], [59, 60, 52], [52, 51, 59], [60, 61, 53], [53, 52, 60],
    [61, 62, 54], [54, 53, 61], [62, 63, 55], [55, 54, 62], [63, 64, 56], [56, 55, 63], [64, 58, 49], [49, 56, 64],
    [0, 65, 3], [3, 65, 5], [5, 65, 7], [7, 65, 9], [9, 65, 11], [11, 65, 13], [13, 65, 15], [15, 65, 0],
];

const TMPL_BARREL_126_VERTS: &[[f32; 3]] = &[
    [-0.904654, 0.375384, -1.578714], [-0.986063, -0.409168, -1.113251], [-0.986063, 0.409166, -1.113251],
    [-0.904654, -0.375384, -1.578714], [-0.408448, -0.987820, -1.109536], [-0.374708, -0.906256, -1.575283],
    [0.408442, -0.987820, -1.104248], [0.374722, -0.906256, -1.570438], [0.986079, -0.409168, -1.100506],
    [0.904660, -0.375382, -1.567016], [0.986089, 0.409166, -1.100503], [0.904660, 0.375384, -1.567016],
    [0.408442, 0.987818, -1.104248], [0.374722, 0.906256, -1.570438], [-0.408448, 0.987818, -1.109536],
    [-0.374708, 0.906256, -1.575283], [-1.076536, -0.446707, -0.689448], [-1.076536, 0.446707, -0.689448],
    [-0.445911, -1.078445, -0.685376], [0.445920, -1.078445, -0.679608], [1.076542, -0.446707, -0.675531],
    [1.076542, 0.446707, -0.675531], [0.445920, 1.078445, -0.679608], [-0.445911, 1.078445, -0.685376],
    [-1.076538, -0.446707, 0.213805], [-1.076538, 0.446707, 0.213805], [-0.445916, -1.078445, 0.217882],
    [1.076531, -0.446706, 0.227716], [0.445920, -1.078444, 0.223642], [1.076530, 0.446707, 0.227697],
    [0.445920, 1.078445, 0.223642], [-0.445916, 1.078445, 0.217882], [-0.822418, -0.341258, 1.134793],
    [-0.822418, 0.341257, 1.134793], [-0.340656, -0.823869, 1.137928], [0.340643, -0.823869, 1.142321],
    [0.822410, -0.341258, 1.145428], [0.822410, 0.341257, 1.145428], [0.340643, 0.823868, 1.142321],
    [-0.340656, 0.823868, 1.137928], [-0.822420, -0.341258, 1.706364], [-0.822420, 0.341257, 1.706364],
    [-0.340661, -0.823869, 1.709485], [0.340634, -0.823869, 1.713883], [0.822395, -0.341258, 1.717000],
    [0.822395, 0.341258, 1.717000], [0.340634, 0.823868, 1.713883], [-0.340661, 0.823868, 1.709485],
    [0.000000, 0.000000, 1.495023], [-0.727800, 0.301998, 1.490333], [-0.727800, -0.301998, 1.490333],
    [-0.301464, -0.729087, 1.493088], [0.301472, -0.729087, 1.496984], [0.727795, -0.301998, 1.499740],
    [0.727795, 0.301998, 1.499740], [0.301472, 0.729088, 1.496984], [-0.301464, 0.729088, 1.493088],
    [-0.727794, -0.301998, 1.703824], [-0.727794, 0.301998, 1.703824], [-0.301470, -0.729087, 1.706578],
    [0.301456, -0.729087, 1.710468], [0.727792, -0.301998, 1.713225], [0.727792, 0.301998, 1.713225],
    [0.301456, 0.729088, 1.710468], [-0.301471, 0.729088, 1.706580], [0.000000, 0.000000, -1.717000],
];
const TMPL_BARREL_126_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 15, 14], [15, 2, 14], [15, 0, 2],
    [2, 16, 17], [2, 1, 16], [1, 18, 16], [1, 4, 18], [4, 19, 18], [4, 6, 19], [6, 20, 19], [6, 8, 20],
    [8, 21, 20], [8, 10, 21], [10, 22, 21], [10, 12, 22], [12, 23, 22], [12, 14, 23], [14, 17, 23], [14, 2, 17],
    [17, 24, 25], [17, 16, 24], [16, 26, 24], [16, 18, 26], [19, 27, 28], [19, 20, 27], [20, 29, 27], [20, 21, 29],
    [21, 30, 29], [21, 22, 30], [22, 31, 30], [22, 23, 31], [23, 25, 31], [23, 17, 25], [25, 32, 33], [25, 24, 32],
    [24, 34, 32], [24, 26, 34], [26, 35, 34], [26, 28, 35], [28, 36, 35], [28, 27, 36], [27, 37, 36], [27, 29, 37],
    [29, 38, 37], [29, 30, 38], [30, 39, 38], [30, 31, 39], [31, 33, 39], [31, 25, 33], [33, 40, 41], [33, 32, 40],
    [32, 42, 40], [32, 34, 42], [34, 43, 42], [34, 35, 43], [35, 44, 43], [35, 36, 44], [36, 45, 44], [36, 37, 45],
    [37, 46, 45], [37, 38, 46], [38, 47, 46], [38, 39, 47], [39, 41, 47], [39, 33, 41], [48, 49, 50], [48, 50, 51],
    [48, 51, 52], [48, 52, 53], [48, 53, 54], [48, 54, 55], [48, 55, 56], [48, 56, 49], [41, 40, 57], [57, 58, 41],
    [40, 42, 59], [59, 57, 40], [42, 43, 60], [60, 59, 42], [43, 44, 61], [61, 60, 43], [44, 45, 62], [62, 61, 44],
    [45, 46, 63], [63, 62, 45], [46, 47, 64], [64, 63, 46], [47, 41, 58], [58, 64, 47], [58, 57, 50], [50, 49, 58],
    [57, 59, 51], [51, 50, 57], [59, 60, 52], [52, 51, 59], [60, 61, 53], [53, 52, 60], [61, 62, 54], [54, 53, 61],
    [62, 63, 55], [55, 54, 62], [63, 64, 56], [56, 55, 63], [64, 58, 49], [49, 56, 64], [0, 65, 3], [3, 65, 5],
    [5, 65, 7], [7, 65, 9], [9, 65, 11], [11, 65, 13], [13, 65, 15], [15, 65, 0],
];

const TMPL_BARREL_125_VERTS: &[[f32; 3]] = &[
    [-0.335730, -0.914884, -1.575014], [0.452180, -0.961796, -1.103982], [-0.365942, -0.997224, -1.109246],
    [0.414841, -0.882380, -1.570191], [1.005408, -0.362959, -1.100429], [0.922392, -0.332991, -1.566930],
    [0.969683, 0.448492, -1.100665], [0.889623, 0.411461, -1.567133], [0.365933, 0.997223, -1.104542],
    [0.335727, 0.914883, -1.570698], [-0.452177, 0.961795, -1.109808], [-0.414835, 0.882379, -1.575516],
    [-1.005409, 0.362958, -1.113352], [-0.922411, 0.332989, -1.578795], [-0.969691, -0.448492, -1.113125],
    [-0.889616, -0.411462, -1.578575], [0.493661, -1.050033, -0.679329], [1.097652, -0.396259, -0.675454],
    [1.058651, 0.489638, -0.675707], [0.399515, 1.088710, -0.679936], [-0.493659, 1.050032, -0.685688],
    [-1.097656, 0.396258, -0.689578], [-1.058655, -0.489638, -0.689321], [-0.399520, -1.088711, -0.685091],
    [1.097665, -0.396259, 0.227793], [0.493662, -1.050033, 0.223892], [1.058656, 0.489638, 0.227531],
    [0.399515, 1.088710, 0.223288], [-0.493661, 1.050032, 0.217542], [-1.097651, 0.396258, 0.213664],
    [-1.058647, -0.489638, 0.213908], [-0.399515, -1.088711, 0.218149], [0.377135, -0.802164, 1.142499],
    [-0.305202, -0.831713, 1.138108], [0.838561, -0.302718, 1.145459], [0.808748, 0.374055, 1.145256],
    [0.305204, 0.831712, 1.142020], [-0.377132, 0.802163, 1.137631], [-0.838527, 0.302718, 1.134670],
    [-0.808742, -0.374056, 1.134861], [0.377140, -0.802163, 1.714032], [-0.305189, -0.831713, 1.709651],
    [0.838552, -0.302718, 1.717000], [0.808764, 0.374055, 1.716818], [0.305221, 0.831712, 1.713581],
    [-0.377124, 0.802163, 1.709182], [-0.838527, 0.302718, 1.706219], [-0.808733, -0.374056, 1.706417],
    [-0.000000, 0.000000, 1.494959], [-0.270087, -0.736029, 1.493230], [0.333745, -0.709880, 1.497111],
    [0.742075, -0.267892, 1.499734], [0.715719, 0.331022, 1.499569], [0.270103, 0.736027, 1.496706],
    [-0.333735, 0.709879, 1.492814], [-0.742074, 0.267891, 1.490186], [-0.715693, -0.331023, 1.490366],
    [0.333750, -0.709880, 1.710600], [-0.270081, -0.736029, 1.706721], [0.742073, -0.267892, 1.713215],
    [0.715710, 0.331022, 1.713042], [0.270106, 0.736027, 1.710175], [-0.333730, 0.709880, 1.706304],
    [-0.742060, 0.267891, 1.703684], [-0.715702, -0.331023, 1.703841], [0.000000, 0.000000, -1.717000],
];
const TMPL_BARREL_125_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 3, 1], [3, 4, 1], [3, 5, 4], [5, 6, 4], [5, 7, 6], [7, 8, 6], [7, 9, 8],
    [9, 10, 8], [9, 11, 10], [11, 12, 10], [11, 13, 12], [13, 14, 12], [13, 15, 14], [15, 2, 14], [15, 0, 2],
    [2, 1, 16], [1, 17, 16], [1, 4, 17], [4, 18, 17], [4, 6, 18], [6, 19, 18], [6, 8, 19], [8, 20, 19],
    [8, 10, 20], [10, 21, 20], [10, 12, 21], [12, 22, 21], [12, 14, 22], [14, 23, 22], [14, 2, 23], [16, 24, 25],
    [16, 17, 24], [17, 26, 24], [17, 18, 26], [18, 27, 26], [18, 19, 27], [19, 28, 27], [19, 20, 28], [20, 29, 28],
    [20, 21, 29], [21, 30, 29], [21, 22, 30], [22, 31, 30], [22, 23, 31], [31, 32, 33], [31, 25, 32], [25, 34, 32],
    [25, 24, 34], [24, 35, 34], [24, 26, 35], [26, 36, 35], [26, 27, 36], [27, 37, 36], [27, 28, 37], [28, 38, 37],
    [28, 29, 38], [29, 39, 38], [29, 30, 39], [30, 33, 39], [30, 31, 33], [33, 40, 41], [33, 32, 40], [32, 42, 40],
    [32, 34, 42], [34, 43, 42], [34, 35, 43], [35, 44, 43], [35, 36, 44], [36, 45, 44], [36, 37, 45], [37, 46, 45],
    [37, 38, 46], [38, 47, 46], [38, 39, 47], [39, 41, 47], [39, 33, 41], [48, 49, 50], [48, 50, 51], [48, 51, 52],
    [48, 52, 53], [48, 53, 54], [48, 54, 55], [48, 55, 56], [48, 56, 49], [41, 40, 57], [57, 58, 41], [40, 42, 59],
    [59, 57, 40], [42, 43, 60], [60, 59, 42], [43, 44, 61], [61, 60, 43], [44, 45, 62], [62, 61, 44], [45, 46, 63],
    [63, 62, 45], [46, 47, 64], [64, 63, 46], [47, 41, 58], [58, 64, 47], [58, 57, 50], [50, 49, 58], [57, 59, 51],
    [51, 50, 57], [59, 60, 52], [52, 51, 59], [60, 61, 53], [53, 52, 60], [61, 62, 54], [54, 53, 61], [62, 63, 55],
    [55, 54, 62], [63, 64, 56], [56, 55, 63], [64, 58, 49], [49, 56, 64], [0, 65, 3], [3, 65, 5], [5, 65, 7],
    [7, 65, 9], [9, 65, 11], [11, 65, 13], [13, 65, 15], [15, 65, 0],
];

const TMPL_CELLAR_GRATE_VERTS: &[[f32; 3]] = &[
    [-0.539124, 0.601200, 0.063358], [-0.534920, -0.521641, 0.063358], [-0.312035, -0.424919, 0.063358],
    [-0.333061, 0.390930, 0.063358], [-0.261570, 0.508682, 0.063358], [-0.429783, 0.748390, 0.063358],
    [0.314571, 0.748390, 0.063358], [0.167381, 0.525505, 0.063358], [0.478584, 0.571762, 0.063358],
    [0.297749, 0.411957, 0.063358], [0.537457, -0.559490, 0.063358], [0.360832, -0.471176, 0.063358],
    [-0.366703, -0.748734, 0.063358], [0.402885, -0.748734, 0.063358], [0.322983, -0.538464, 0.063358],
    [-0.240540, -0.521641, 0.063358], [-0.597160, 0.667141, -0.063360], [-0.592495, -0.578499, -0.063360],
    [-0.345234, -0.471199, -0.063360], [-0.368561, 0.433876, -0.063360], [-0.289249, 0.564507, -0.063360],
    [-0.475861, 0.830429, -0.063360], [0.349899, 0.830429, -0.063360], [0.186615, 0.583164, -0.063360],
    [0.531849, 0.634483, -0.063360], [0.331238, 0.457203, -0.063360], [0.597160, -0.620487, -0.063360],
    [0.401218, -0.522514, -0.063360], [-0.405884, -0.830429, -0.063360], [0.447872, -0.830429, -0.063360],
    [0.359230, -0.597160, -0.063360], [-0.265923, -0.578499, -0.063360], [-0.488266, -0.151112, -0.055599],
    [-0.488266, -0.203541, 0.030693], [0.427044, -0.162308, 0.030693], [0.423286, -0.119350, -0.055599],
    [-0.488266, -0.338753, 0.030693], [0.436626, -0.271820, 0.030693], [-0.488266, -0.391792, -0.055599],
    [0.440342, -0.314281, -0.055599], [0.400387, 0.095726, -0.055599], [0.400387, 0.148155, 0.030693],
    [-0.514923, 0.106922, 0.030693], [-0.511166, 0.063969, -0.055599], [0.400387, 0.283367, 0.030693],
    [-0.524506, 0.216434, 0.030693], [0.400387, 0.336407, -0.055599], [-0.528221, 0.258896, -0.055599],
    [-0.380444, 0.590683, -0.047321], [-0.380444, -0.671906, -0.047321], [0.447918, 0.590683, -0.047321],
    [0.447918, -0.671906, -0.047321],
];
const TMPL_CELLAR_GRATE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [5, 0, 4], [6, 5, 4], [6, 4, 7], [8, 6, 7], [8, 7, 9],
    [10, 8, 9], [10, 9, 11], [2, 1, 12], [13, 10, 11], [13, 11, 14], [12, 13, 14], [12, 14, 15], [15, 2, 12],
    [16, 17, 1], [1, 0, 16], [18, 19, 3], [3, 2, 18], [19, 20, 4], [4, 3, 19], [21, 16, 0], [0, 5, 21],
    [22, 21, 5], [5, 6, 22], [20, 23, 7], [7, 4, 20], [24, 22, 6], [6, 8, 24], [23, 25, 9], [9, 7, 23],
    [26, 24, 8], [8, 10, 26], [25, 27, 11], [11, 9, 25], [17, 28, 12], [12, 1, 17], [29, 26, 10], [10, 13, 29],
    [27, 30, 14], [14, 11, 27], [28, 29, 13], [13, 12, 28], [30, 31, 15], [15, 14, 30], [31, 18, 2], [2, 15, 31],
    [32, 33, 34], [34, 35, 32], [33, 36, 37], [37, 34, 33], [36, 38, 39], [39, 37, 36], [40, 41, 42], [42, 43, 40],
    [41, 44, 45], [45, 42, 41], [44, 46, 47], [47, 45, 44], [48, 49, 50], [51, 50, 49],
];

const TMPL_CLOCK_FACE_VERTS: &[[f32; 3]] = &[
    [-0.881874, -6.534195, -6.869426], [-0.881874, 6.534195, -6.869426], [0.396553, 6.534195, -6.869426],
    [0.396553, -6.534195, -6.869426], [-0.881874, -6.534195, 6.869426], [0.396553, -6.534195, 6.869426],
    [0.396553, 6.534195, 6.869426], [-0.881874, 6.534195, 6.869426], [0.648079, 1.621960, 1.674779],
    [0.648079, 1.931476, 1.573910], [0.648079, 1.688730, 1.743246], [0.648079, 1.133524, 2.102710],
    [0.648079, 0.561248, 2.102331], [0.648079, 0.932055, 1.966077], [0.648079, 1.627024, 2.061010],
    [0.648079, 1.819129, 2.582475], [0.648079, 1.256632, 1.914887], [0.648079, 1.432714, 1.842413],
    [0.648079, 1.191432, 1.495273], [0.648079, 0.991339, 1.620526], [0.648079, -0.037090, -0.042809],
    [0.648079, -0.377361, -0.089576], [0.648079, -0.204443, -0.403446], [0.648079, 0.153835, -0.396262],
    [0.648079, 0.119719, -0.172259], [0.648079, 1.235546, 0.934715], [0.648079, 0.400312, 1.446125],
    [0.648079, 1.154654, 0.417144], [0.648079, -0.047699, 1.189153], [0.648079, -0.267918, 0.878497],
    [0.648079, 0.927799, 0.071404], [0.648079, -0.402201, 0.527955], [0.648079, -0.240131, 0.171705],
    [0.648079, 0.613219, -0.213960], [0.405563, 1.621960, 1.674779], [0.405563, 1.931476, 1.573910],
    [0.405563, 1.688730, 1.743246], [0.405563, 1.133524, 2.102710], [0.405563, 0.561248, 2.102331],
    [0.405563, 0.932055, 1.966077], [0.405563, 1.627024, 2.061010], [0.405563, 1.819129, 2.582475],
    [0.405563, 1.256632, 1.914887], [0.405563, 1.432714, 1.842413], [0.405563, 1.191432, 1.495273],
    [0.405563, 0.991339, 1.620526], [0.405563, -0.037091, -0.042809], [0.405563, -0.377361, -0.089576],
    [0.405563, -0.204443, -0.403446], [0.405563, 0.153835, -0.396262], [0.405563, 0.119719, -0.172259],
    [0.405563, 1.235546, 0.934715], [0.405563, 0.400312, 1.446125], [0.405563, 1.154654, 0.417144],
    [0.405563, -0.047699, 1.189153], [0.405563, -0.267918, 0.878497], [0.405563, 0.927799, 0.071404],
    [0.405563, -0.402201, 0.527955], [0.405563, -0.240131, 0.171705], [0.405563, 0.613219, -0.213960],
    [0.881866, 3.595695, -1.719398], [0.881866, 3.578373, -2.044474], [0.881866, 3.679111, -1.766173],
    [0.881866, 3.882629, -1.136848], [0.881866, 3.734148, -0.584170], [0.881866, 3.698508, -0.977608],
    [0.881866, 3.970077, -1.624326], [0.881866, 4.523494, -1.674919], [0.881866, 3.733068, -1.304373],
    [0.881866, 3.708637, -1.493215], [0.881866, 1.874496, -0.965123], [0.881866, 1.943694, -0.739429],
    [0.881866, 0.070858, -0.176546], [0.881866, -0.082943, 0.063297], [0.881866, -0.341363, -0.184965],
    [0.881866, -0.221581, -0.454107], [0.881866, -0.013595, -0.361516], [0.881866, 1.344458, -1.152817],
    [0.881866, 1.622266, -0.213681], [0.881866, 0.823586, -1.208637], [0.881866, 1.258098, 0.152556],
    [0.881866, 0.901030, 0.284867], [0.881866, 0.430911, -1.078997], [0.881866, 0.527678, 0.323848],
    [0.881866, 0.225513, 0.075097], [0.881866, 0.073852, -0.848994], [0.639351, 3.595695, -1.719398],
    [0.639351, 3.578373, -2.044474], [0.639351, 3.679111, -1.766173], [0.639351, 3.882629, -1.136848],
    [0.639351, 3.734148, -0.584170], [0.639351, 3.698508, -0.977608], [0.639351, 3.970077, -1.624326],
    [0.639351, 4.523494, -1.674919], [0.639351, 3.733068, -1.304373], [0.639351, 3.708637, -1.493215],
    [0.639351, 1.874496, -0.965123], [0.639351, 1.943694, -0.739429], [0.639351, 0.070858, -0.176546],
    [0.639351, -0.082943, 0.063297], [0.639351, -0.341363, -0.184965], [0.639351, -0.221581, -0.454107],
    [0.639351, -0.013595, -0.361516], [0.639351, 1.344458, -1.152817], [0.639351, 1.622266, -0.213681],
    [0.639351, 0.823586, -1.208637], [0.639351, 1.258098, 0.152556], [0.639351, 0.901030, 0.284867],
    [0.639351, 0.430911, -1.078997], [0.639351, 0.527678, 0.323848], [0.639351, 0.225513, 0.075097],
    [0.639351, 0.073852, -0.848994],
];
const TMPL_CLOCK_FACE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 5, 6], [6, 7, 4], [0, 3, 5], [5, 4, 0], [3, 2, 6], [6, 5, 3],
    [2, 1, 7], [7, 6, 2], [1, 0, 4], [4, 7, 1], [8, 9, 10], [11, 12, 13], [14, 15, 11], [11, 13, 16],
    [14, 11, 16], [10, 14, 16], [17, 8, 10], [17, 10, 16], [18, 17, 16], [18, 16, 19], [20, 21, 22], [20, 22, 23],
    [20, 23, 24], [25, 18, 19], [25, 19, 26], [27, 25, 26], [27, 26, 28], [27, 28, 29], [30, 27, 29], [30, 29, 31],
    [30, 31, 32], [33, 30, 32], [24, 33, 32], [24, 32, 20], [34, 35, 9], [9, 8, 34], [35, 36, 10], [10, 9, 35],
    [37, 38, 12], [12, 11, 37], [38, 39, 13], [13, 12, 38], [40, 41, 15], [15, 14, 40], [41, 37, 11], [11, 15, 41],
    [39, 42, 16], [16, 13, 39], [36, 40, 14], [14, 10, 36], [43, 34, 8], [8, 17, 43], [44, 43, 17], [17, 18, 44],
    [42, 45, 19], [19, 16, 42], [46, 47, 21], [21, 20, 46], [47, 48, 22], [22, 21, 47], [48, 49, 23], [23, 22, 48],
    [49, 50, 24], [24, 23, 49], [51, 44, 18], [18, 25, 51], [45, 52, 26], [26, 19, 45], [53, 51, 25], [25, 27, 53],
    [52, 54, 28], [28, 26, 52], [54, 55, 29], [29, 28, 54], [56, 53, 27], [27, 30, 56], [55, 57, 31], [31, 29, 55],
    [57, 58, 32], [32, 31, 57], [59, 56, 30], [30, 33, 59], [50, 59, 33], [33, 24, 50], [58, 46, 20], [20, 32, 58],
    [60, 61, 62], [63, 64, 65], [66, 67, 63], [63, 65, 68], [66, 63, 68], [62, 66, 68], [69, 60, 62], [69, 62, 68],
    [70, 69, 68], [70, 68, 71], [72, 73, 74], [72, 74, 75], [72, 75, 76], [77, 70, 71], [77, 71, 78], [79, 77, 78],
    [79, 78, 80], [79, 80, 81], [82, 79, 81], [82, 81, 83], [82, 83, 84], [85, 82, 84], [76, 85, 84], [76, 84, 72],
    [86, 87, 61], [61, 60, 86], [87, 88, 62], [62, 61, 87], [89, 90, 64], [64, 63, 89], [90, 91, 65], [65, 64, 90],
    [92, 93, 67], [67, 66, 92], [93, 89, 63], [63, 67, 93], [91, 94, 68], [68, 65, 91], [88, 92, 66], [66, 62, 88],
    [95, 86, 60], [60, 69, 95], [96, 95, 69], [69, 70, 96], [94, 97, 71], [71, 68, 94], [98, 99, 73], [73, 72, 98],
    [99, 100, 74], [74, 73, 99], [100, 101, 75], [75, 74, 100], [101, 102, 76], [76, 75, 101], [103, 96, 70], [70, 77, 103],
    [97, 104, 78], [78, 71, 97], [105, 103, 77], [77, 79, 105], [104, 106, 80], [80, 78, 104], [106, 107, 81], [81, 80, 106],
    [108, 105, 79], [79, 82, 108], [107, 109, 83], [83, 81, 107], [109, 110, 84], [84, 83, 109], [111, 108, 82], [82, 85, 111],
    [102, 111, 85], [85, 76, 102], [110, 98, 72], [72, 84, 110],
];

const TMPL_CLOCK_GEAR14_VERTS: &[[f32; 3]] = &[
    [1.978828, 0.740872, 2.301404], [1.978828, 1.020700, 2.391643], [1.978828, 0.772451, 2.391675],
    [1.978828, 0.236316, 2.509681], [1.978828, -0.036671, 2.480505], [1.978828, 0.153929, 2.324721],
    [1.978828, 0.572122, 2.699619], [1.978828, 0.558049, 3.171147], [1.978828, 0.383930, 2.324338],
    [1.978828, 0.574145, 2.333070], [1.978828, 0.372572, 0.435093], [1.978828, 0.138291, 0.464047],
    [1.978828, -0.090826, -1.478079], [1.978828, -0.203834, -1.677241], [1.978828, -0.010955, -1.882576],
    [1.978828, 0.233299, -1.717877], [1.978828, 0.105998, -1.529129], [1.978828, 0.394074, -0.817713],
    [1.978828, -0.152745, -0.824302], [1.978828, 0.496277, -1.354318], [1.978828, -0.365502, -1.369472],
    [1.736313, 0.740872, 2.301404], [1.736313, 1.020700, 2.391643], [1.736313, 0.772451, 2.391675],
    [1.736313, 0.236316, 2.509681], [1.736313, -0.036671, 2.480505], [1.736313, 0.153929, 2.324721],
    [1.736313, 0.572122, 2.699619], [1.736313, 0.558049, 3.171147], [1.736313, 0.383930, 2.324338],
    [1.736313, 0.574145, 2.333070], [1.736313, 0.372572, 0.435093], [1.736313, 0.138290, 0.464047],
    [1.736313, -0.090826, -1.478079], [1.736313, -0.203834, -1.677241], [1.736313, -0.010955, -1.882576],
    [1.736313, 0.233299, -1.717877], [1.736313, 0.105998, -1.529129], [1.736313, 0.394074, -0.817713],
    [1.736313, -0.152745, -0.824302], [1.736313, 0.496277, -1.354318], [1.736313, -0.365502, -1.369472],
    [-1.978828, 0.009676, -1.796663], [-1.978828, -0.100716, -1.596783], [-1.978828, 0.122476, -1.596784],
    [1.864700, 0.122476, -1.596784], [1.864700, 0.009677, -1.796664], [1.864700, -0.100715, -1.596784],
    [-0.714943, -0.173120, -3.120785], [-0.714943, 0.204596, -3.171147], [-0.714943, 0.160529, -2.919336],
    [-0.714943, -0.154235, -2.887860], [-0.714943, 0.154234, -0.010922], [-0.714943, -0.242369, 0.001668],
    [-0.714943, -0.173120, -0.250143], [-0.714943, 0.147939, -0.287914], [-0.714943, 1.161476, -1.062232],
    [-0.714943, 1.482535, -0.936327], [-0.714943, 1.274792, -0.640449], [-0.714943, 1.035571, -0.766355],
    [-0.714943, 0.645265, -3.020061], [-0.714943, 0.985209, -2.875269], [-0.714943, 0.853008, -2.680116],
    [-0.714943, 0.481587, -2.780840], [-0.714943, 0.796351, -0.527134], [-0.714943, 0.960029, -0.281619],
    [-0.714943, 0.638969, -0.117942], [-0.714943, 0.500474, -0.350867], [-0.714943, 1.281087, -2.503849],
    [-0.714943, 1.482535, -2.226857], [-0.714943, 1.299973, -2.113542], [-0.714943, 1.073342, -2.365353],
    [-0.714943, -0.808943, -2.623459], [-0.714943, -0.953733, -2.862679], [-0.714943, -0.632674, -3.032651],
    [-0.714943, -0.462703, -2.818612], [-0.714943, 1.589556, -1.761007], [-0.714943, 1.614737, -1.421062],
    [-0.714943, 1.293677, -1.408472], [-0.714943, 1.331449, -1.779893], [-0.714943, -1.268497, -0.671926],
    [-0.714943, -1.444765, -0.974098], [-0.714943, -1.237020, -1.087413], [-0.714943, -1.016685, -0.772650],
    [-0.714943, -0.487884, -0.394934], [-0.714943, -0.638969, -0.168304], [-0.714943, -0.897076, -0.344572],
    [-0.714943, -0.821532, -0.520839], [-0.714943, -1.274792, -1.439948], [-0.714943, -1.614737, -1.465129],
    [-0.714943, -1.608441, -1.742121], [-0.714943, -1.287383, -1.805074], [-0.714943, -1.211840, -2.082066],
    [-0.714943, -1.425879, -2.252038], [-0.714943, -1.262201, -2.529030], [-0.714943, -1.010390, -2.428305],
    [-1.437653, -0.173120, -3.120785], [-1.437653, 0.204596, -3.171147], [-1.437653, 0.160529, -2.919336],
    [-1.437653, -0.154235, -2.887860], [-1.437653, 0.154234, -0.010922], [-1.437653, -0.242369, 0.001668],
    [-1.437653, -0.173120, -0.250143], [-1.437653, 0.147939, -0.287914], [-1.437653, 1.161476, -1.062232],
    [-1.437653, 1.482535, -0.936327], [-1.437653, 1.274792, -0.640449], [-1.437653, 1.035571, -0.766355],
    [-1.437653, 0.645265, -3.020061], [-1.437653, 0.985209, -2.875269], [-1.437653, 0.853008, -2.680116],
    [-1.437653, 0.481587, -2.780840], [-1.437653, 0.796351, -0.527134], [-1.437653, 0.960029, -0.281619],
    [-1.437653, 0.638969, -0.117942], [-1.437653, 0.500474, -0.350867], [-1.437653, 1.281087, -2.503849],
    [-1.437653, 1.482535, -2.226857], [-1.437653, 1.299973, -2.113542], [-1.437653, 1.073342, -2.365353],
    [-1.437653, -0.808943, -2.623459], [-1.437653, -0.953733, -2.862679], [-1.437653, -0.632674, -3.032651],
    [-1.437653, -0.462703, -2.818612], [-1.437653, 1.589556, -1.761007], [-1.437653, 1.614737, -1.421062],
    [-1.437653, 1.293677, -1.408472], [-1.437653, 1.331449, -1.779893], [-1.437653, -1.268497, -0.671926],
    [-1.437653, -1.444765, -0.974098], [-1.437653, -1.237020, -1.087413], [-1.437653, -1.016685, -0.772650],
    [-1.437653, -0.487884, -0.394934], [-1.437653, -0.638969, -0.168304], [-1.437653, -0.897076, -0.344572],
    [-1.437653, -0.821532, -0.520839], [-1.437653, -1.274792, -1.439948], [-1.437653, -1.614737, -1.465129],
    [-1.437653, -1.608441, -1.742121], [-1.437653, -1.287383, -1.805074], [-1.437653, -1.211840, -2.082065],
    [-1.437653, -1.425879, -2.252038], [-1.437653, -1.262201, -2.529029], [-1.437653, -1.010390, -2.428305],
];
const TMPL_CLOCK_GEAR14_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 3], [3, 5, 8], [6, 3, 8], [2, 6, 8], [9, 0, 2], [9, 2, 8],
    [10, 9, 8], [10, 8, 11], [12, 13, 14], [12, 14, 15], [12, 15, 16], [17, 10, 11], [17, 11, 18], [19, 17, 18],
    [19, 18, 20], [16, 19, 20], [16, 20, 12], [21, 22, 1], [1, 0, 21], [22, 23, 2], [2, 1, 22], [24, 25, 4],
    [4, 3, 24], [25, 26, 5], [5, 4, 25], [27, 28, 7], [7, 6, 27], [28, 24, 3], [3, 7, 28], [26, 29, 8],
    [8, 5, 26], [23, 27, 6], [6, 2, 23], [30, 21, 0], [0, 9, 30], [31, 30, 9], [9, 10, 31], [29, 32, 11],
    [11, 8, 29], [33, 34, 13], [13, 12, 33], [34, 35, 14], [14, 13, 34], [35, 36, 15], [15, 14, 35], [36, 37, 16],
    [16, 15, 36], [38, 31, 10], [10, 17, 38], [32, 39, 18], [18, 11, 32], [40, 38, 17], [17, 19, 40], [39, 41, 20],
    [20, 18, 39], [37, 40, 19], [19, 16, 37], [41, 33, 12], [12, 20, 41], [42, 43, 44], [42, 44, 45], [45, 46, 42],
    [44, 43, 47], [47, 45, 44], [43, 42, 46], [46, 47, 43], [48, 49, 50], [51, 48, 50], [52, 53, 54], [55, 52, 54],
    [56, 57, 58], [56, 58, 59], [60, 61, 62], [63, 60, 62], [64, 65, 66], [64, 66, 67], [68, 69, 70], [71, 68, 70],
    [72, 73, 74], [72, 74, 75], [76, 77, 78], [79, 76, 78], [80, 81, 82], [83, 80, 82], [84, 85, 86], [84, 86, 87],
    [88, 89, 90], [88, 90, 91], [92, 93, 94], [92, 94, 95], [63, 62, 71], [71, 70, 79], [56, 87, 83], [56, 54, 84],
    [63, 71, 79], [63, 79, 78], [63, 78, 56], [50, 63, 56], [51, 50, 56], [75, 51, 56], [72, 75, 56], [95, 72, 56],
    [92, 95, 56], [91, 92, 56], [88, 91, 56], [82, 88, 56], [83, 82, 56], [84, 87, 56], [55, 54, 56], [67, 55, 56],
    [64, 67, 56], [59, 64, 56], [96, 97, 49], [49, 48, 96], [97, 98, 50], [50, 49, 97], [99, 96, 48], [48, 51, 99],
    [100, 101, 53], [53, 52, 100], [101, 102, 54], [54, 53, 101], [103, 100, 52], [52, 55, 103], [104, 105, 57], [57, 56, 104],
    [105, 106, 58], [58, 57, 105], [106, 107, 59], [59, 58, 106], [108, 109, 61], [61, 60, 108], [109, 110, 62], [62, 61, 109],
    [111, 108, 60], [60, 63, 111], [112, 113, 65], [65, 64, 112], [113, 114, 66], [66, 65, 113], [114, 115, 67], [67, 66, 114],
    [116, 117, 69], [69, 68, 116], [117, 118, 70], [70, 69, 117], [119, 116, 68], [68, 71, 119], [120, 121, 73], [73, 72, 120],
    [121, 122, 74], [74, 73, 121], [122, 123, 75], [75, 74, 122], [124, 125, 77], [77, 76, 124], [125, 126, 78], [78, 77, 125],
    [127, 124, 76], [76, 79, 127], [128, 129, 81], [81, 80, 128], [129, 130, 82], [82, 81, 129], [131, 128, 80], [80, 83, 131],
    [132, 133, 85], [85, 84, 132], [133, 134, 86], [86, 85, 133], [134, 135, 87], [87, 86, 134], [136, 137, 89], [89, 88, 136],
    [137, 138, 90], [90, 89, 137], [138, 139, 91], [91, 90, 138], [140, 141, 93], [93, 92, 140], [141, 142, 94], [94, 93, 141],
    [142, 143, 95], [95, 94, 142], [110, 119, 71], [71, 62, 110], [118, 127, 79], [79, 70, 118], [135, 131, 83], [83, 87, 135],
    [102, 132, 84], [84, 54, 102], [126, 104, 56], [56, 78, 126], [98, 111, 63], [63, 50, 98], [123, 99, 51], [51, 75, 123],
    [143, 120, 72], [72, 95, 143], [139, 140, 92], [92, 91, 139], [130, 136, 88], [88, 82, 130], [115, 103, 55], [55, 67, 115],
    [107, 112, 64], [64, 59, 107], [97, 96, 98], [96, 99, 98], [101, 100, 102], [100, 103, 102], [105, 104, 106], [106, 104, 107],
    [109, 108, 110], [108, 111, 110], [113, 112, 114], [114, 112, 115], [117, 116, 118], [116, 119, 118], [121, 120, 122], [122, 120, 123],
    [125, 124, 126], [124, 127, 126], [129, 128, 130], [128, 131, 130], [133, 132, 134], [134, 132, 135], [137, 136, 138], [138, 136, 139],
    [141, 140, 142], [142, 140, 143], [110, 111, 119], [118, 119, 127], [135, 104, 131], [102, 104, 132], [119, 111, 127], [127, 111, 126],
    [126, 111, 104], [111, 98, 104], [98, 99, 104], [99, 123, 104], [123, 120, 104], [120, 143, 104], [143, 140, 104], [140, 139, 104],
    [139, 136, 104], [136, 130, 104], [130, 131, 104], [135, 132, 104], [102, 103, 104], [103, 115, 104], [115, 112, 104], [112, 107, 104],
];

const TMPL_CLOCK_AXLE_VERTS: &[[f32; 3]] = &[
    [1.873787, -0.351612, -1.489468], [1.873787, 0.390680, -1.499235], [1.873787, 0.222688, -1.213913],
    [1.873787, -0.300335, -1.237158], [1.873787, 0.976701, -1.235526], [1.873787, 1.445517, -0.659273],
    [1.873787, 1.106016, -0.586285], [1.873787, 0.734089, -0.900099], [1.873787, -0.341845, 1.499235],
    [1.873787, -1.045070, 1.225759], [1.873787, -0.788490, 0.959538], [1.873787, -0.277090, 1.191993],
    [1.873787, -1.377147, 0.649506], [1.873787, -1.552953, -0.014651], [1.873787, -1.265022, 0.018097],
    [1.873787, -1.102304, 0.541120], [1.873787, 0.745711, 0.901424], [1.873787, 1.006001, 1.196458],
    [1.873787, 0.302777, 1.499235], [1.873787, 0.257556, 1.238484], [1.873787, 1.280357, 0.041342],
    [1.873787, 1.552953, 0.014650], [1.873787, 1.406449, 0.649506], [1.873787, 1.117638, 0.483006],
    [1.873787, -1.102304, -0.493303], [1.873787, -1.425982, -0.659273], [1.873787, -0.986467, -1.206225],
    [1.873787, -0.765245, -0.993081], [1.581978, -0.351612, -1.489468], [1.581978, 0.390680, -1.499235],
    [1.581978, 0.222688, -1.213913], [1.581978, -0.300335, -1.237158], [1.581978, 0.976701, -1.235526],
    [1.581978, 1.445517, -0.659273], [1.581978, 1.106016, -0.586285], [1.581978, 0.734089, -0.900099],
    [1.581978, -0.341845, 1.499235], [1.581978, -1.045069, 1.225759], [1.581978, -0.788490, 0.959538],
    [1.581978, -0.277090, 1.191993], [1.581978, -1.377147, 0.649505], [1.581978, -1.552953, -0.014651],
    [1.581978, -1.265022, 0.018097], [1.581978, -1.102304, 0.541120], [1.581978, 0.745711, 0.901424],
    [1.581978, 1.006001, 1.196458], [1.581978, 0.302777, 1.499235], [1.581978, 0.257556, 1.238484],
    [1.581978, 1.280357, 0.041342], [1.581978, 1.552953, 0.014650], [1.581978, 1.406449, 0.649506],
    [1.581978, 1.117638, 0.483006], [1.581978, -1.102304, -0.493303], [1.581978, -1.425982, -0.659273],
    [1.581978, -0.986467, -1.206225], [1.581978, -0.765245, -0.993081], [-1.873787, -0.006168, -0.111365],
    [-1.873787, -0.116558, 0.088515], [-1.873787, 0.106632, 0.088514], [1.782181, 0.106633, 0.088513],
    [1.782181, -0.006167, -0.111366], [1.782181, -0.116558, 0.088514], [-1.505562, -0.231504, -0.974476],
    [-1.505562, 0.253655, -0.980859], [-1.505562, 0.119598, -0.668060], [-1.505562, -0.167667, -0.680827],
    [-1.505562, 0.636675, -0.808500], [-1.505562, 0.943090, -0.431864], [-1.505562, 0.604756, -0.323342],
    [-1.505562, 0.400479, -0.495701], [-1.505562, -0.225120, 0.978925], [-1.505562, -0.684744, 0.800183],
    [-1.505562, -0.435781, 0.525685], [-1.505562, -0.154900, 0.653359], [-1.505562, -0.901789, 0.423547],
    [-1.505562, -1.016694, -0.010542], [-1.505562, -0.697511, 0.008609], [-1.505562, -0.608140, 0.295873],
    [-1.505562, 0.406863, 0.493767], [-1.505562, 0.655825, 0.781032], [-1.505562, 0.196202, 0.978925],
    [-1.505562, 0.138749, 0.678893], [-1.505562, 0.700511, 0.021376], [-1.505562, 1.013311, 0.008609],
    [-1.505562, 0.917556, 0.423547], [-1.505562, 0.611140, 0.263955], [-1.505562, -0.608140, -0.272273],
    [-1.505562, -0.933707, -0.431864], [-1.505562, -0.646442, -0.789349], [-1.505562, -0.423014, -0.546770],
    [-1.797379, -0.231504, -0.974475], [-1.797379, 0.253655, -0.980859], [-1.797379, 0.119598, -0.668060],
    [-1.797379, -0.167667, -0.680827], [-1.797379, 0.636675, -0.808500], [-1.797379, 0.943090, -0.431864],
    [-1.797379, 0.604756, -0.323342], [-1.797379, 0.400479, -0.495701], [-1.797379, -0.225120, 0.978925],
    [-1.797379, -0.684744, 0.800183], [-1.797379, -0.435781, 0.525685], [-1.797379, -0.154900, 0.653359],
    [-1.797379, -0.901789, 0.423547], [-1.797379, -1.016694, -0.010542], [-1.797379, -0.697511, 0.008609],
    [-1.797379, -0.608140, 0.295873], [-1.797379, 0.406863, 0.493767], [-1.797379, 0.655825, 0.781032],
    [-1.797379, 0.196202, 0.978925], [-1.797379, 0.138749, 0.678893], [-1.797379, 0.700511, 0.021376],
    [-1.797379, 1.013309, 0.008609], [-1.797379, 0.917556, 0.423547], [-1.797379, 0.611140, 0.263955],
    [-1.797379, -0.608140, -0.272273], [-1.797379, -0.933707, -0.431864], [-1.797379, -0.646442, -0.789349],
    [-1.797379, -0.423014, -0.546770],
];
const TMPL_CLOCK_AXLE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 2], [4, 5, 6], [7, 4, 6], [8, 9, 10], [11, 8, 10], [12, 13, 14], [15, 12, 14],
    [16, 17, 18], [16, 18, 19], [20, 21, 22], [20, 22, 23], [24, 25, 26], [24, 26, 27], [16, 19, 11], [16, 11, 10],
    [16, 10, 15], [16, 15, 14], [16, 14, 24], [16, 24, 27], [16, 27, 3], [16, 3, 2], [16, 2, 7], [23, 16, 7],
    [23, 7, 6], [23, 6, 20], [28, 29, 1], [1, 0, 28], [29, 30, 2], [2, 1, 29], [31, 28, 0], [0, 3, 31],
    [32, 33, 5], [5, 4, 32], [33, 34, 6], [6, 5, 33], [35, 32, 4], [4, 7, 35], [36, 37, 9], [9, 8, 36],
    [37, 38, 10], [10, 9, 37], [39, 36, 8], [8, 11, 39], [40, 41, 13], [13, 12, 40], [41, 42, 14], [14, 13, 41],
    [43, 40, 12], [12, 15, 43], [44, 45, 17], [17, 16, 44], [45, 46, 18], [18, 17, 45], [46, 47, 19], [19, 18, 46],
    [48, 49, 21], [21, 20, 48], [49, 50, 22], [22, 21, 49], [50, 51, 23], [23, 22, 50], [52, 53, 25], [25, 24, 52],
    [53, 54, 26], [26, 25, 53], [54, 55, 27], [27, 26, 54], [47, 39, 11], [11, 19, 47], [38, 43, 15], [15, 10, 38],
    [42, 52, 24], [24, 14, 42], [55, 31, 3], [3, 27, 55], [30, 35, 7], [7, 2, 30], [51, 44, 16], [16, 23, 51],
    [34, 48, 20], [20, 6, 34], [29, 28, 30], [28, 31, 30], [33, 32, 34], [32, 35, 34], [37, 36, 38], [36, 39, 38],
    [41, 40, 42], [40, 43, 42], [45, 44, 46], [46, 44, 47], [49, 48, 50], [50, 48, 51], [53, 52, 54], [54, 52, 55],
    [47, 44, 39], [39, 44, 38], [38, 44, 43], [43, 44, 42], [42, 44, 52], [52, 44, 55], [55, 44, 31], [31, 44, 30],
    [30, 44, 35], [44, 51, 35], [35, 51, 34], [34, 51, 48], [56, 57, 58], [56, 58, 59], [59, 60, 56], [58, 57, 61],
    [61, 59, 58], [57, 56, 60], [60, 61, 57], [62, 63, 64], [65, 62, 64], [66, 67, 68], [69, 66, 68], [70, 71, 72],
    [73, 70, 72], [74, 75, 76], [77, 74, 76], [78, 79, 80], [78, 80, 81], [82, 83, 84], [82, 84, 85], [86, 87, 88],
    [86, 88, 89], [78, 81, 73], [78, 73, 72], [78, 72, 77], [78, 77, 76], [78, 76, 86], [78, 86, 89], [78, 89, 65],
    [78, 65, 64], [78, 64, 69], [85, 78, 69], [85, 69, 68], [85, 68, 82], [90, 91, 63], [63, 62, 90], [91, 92, 64],
    [64, 63, 91], [93, 90, 62], [62, 65, 93], [94, 95, 67], [67, 66, 94], [95, 96, 68], [68, 67, 95], [97, 94, 66],
    [66, 69, 97], [98, 99, 71], [71, 70, 98], [99, 100, 72], [72, 71, 99], [101, 98, 70], [70, 73, 101], [102, 103, 75],
    [75, 74, 102], [103, 104, 76], [76, 75, 103], [105, 102, 74], [74, 77, 105], [106, 107, 79], [79, 78, 106], [107, 108, 80],
    [80, 79, 107], [108, 109, 81], [81, 80, 108], [110, 111, 83], [83, 82, 110], [111, 112, 84], [84, 83, 111], [112, 113, 85],
    [85, 84, 112], [114, 115, 87], [87, 86, 114], [115, 116, 88], [88, 87, 115], [116, 117, 89], [89, 88, 116], [109, 101, 73],
    [73, 81, 109], [100, 105, 77], [77, 72, 100], [104, 114, 86], [86, 76, 104], [117, 93, 65], [65, 89, 117], [92, 97, 69],
    [69, 64, 92], [113, 106, 78], [78, 85, 113], [96, 110, 82], [82, 68, 96], [91, 90, 92], [90, 93, 92], [95, 94, 96],
    [94, 97, 96], [99, 98, 100], [98, 101, 100], [103, 102, 104], [102, 105, 104], [107, 106, 108], [108, 106, 109], [111, 110, 112],
    [112, 110, 113], [115, 114, 116], [116, 114, 117], [109, 106, 101], [101, 106, 100], [100, 106, 105], [105, 106, 104], [104, 106, 114],
    [114, 106, 117], [117, 106, 93], [93, 106, 92], [92, 106, 97], [106, 113, 97], [97, 113, 96], [96, 113, 110],
];

const TMPL_CLOCK_COG8_VERTS: &[[f32; 3]] = &[
    [0.145905, -0.351613, -1.489468], [0.145905, 0.390680, -1.499235], [0.145905, 0.222687, -1.213913],
    [0.145905, -0.300335, -1.237158], [0.145905, 0.976700, -1.235526], [0.145905, 1.445517, -0.659273],
    [0.145905, 1.106015, -0.586285], [0.145905, 0.734088, -0.900099], [0.145905, -0.341846, 1.499235],
    [0.145905, -1.045070, 1.225759], [0.145905, -0.788490, 0.959538], [0.145905, -0.277090, 1.191993],
    [0.145905, -1.377148, 0.649506], [0.145905, -1.552954, -0.014650], [0.145905, -1.265023, 0.018097],
    [0.145905, -1.102304, 0.541120], [0.145905, 0.745711, 0.901425], [0.145905, 1.006001, 1.196458],
    [0.145905, 0.302777, 1.499235], [0.145905, 0.257556, 1.238484], [0.145905, 1.280357, 0.041342],
    [0.145905, 1.552953, 0.014651], [0.145905, 1.406448, 0.649506], [0.145905, 1.117638, 0.483006],
    [0.145905, -1.102305, -0.493303], [0.145905, -1.425983, -0.659273], [0.145905, -0.986467, -1.206225],
    [0.145905, -0.765245, -0.993081], [-0.145905, -0.351613, -1.489467], [-0.145905, 0.390680, -1.499235],
    [-0.145905, 0.222687, -1.213913], [-0.145905, -0.300335, -1.237158], [-0.145905, 0.976700, -1.235526],
    [-0.145905, 1.445516, -0.659272], [-0.145905, 1.106015, -0.586285], [-0.145905, 0.734088, -0.900099],
    [-0.145905, -0.341846, 1.499235], [-0.145905, -1.045070, 1.225759], [-0.145905, -0.788490, 0.959538],
    [-0.145905, -0.277090, 1.191993], [-0.145905, -1.377148, 0.649506], [-0.145905, -1.552954, -0.014650],
    [-0.145905, -1.265023, 0.018097], [-0.145905, -1.102304, 0.541120], [-0.145905, 0.745711, 0.901425],
    [-0.145905, 1.006001, 1.196458], [-0.145905, 0.302777, 1.499235], [-0.145905, 0.257556, 1.238484],
    [-0.145905, 1.280357, 0.041343], [-0.145905, 1.552953, 0.014651], [-0.145905, 1.406448, 0.649506],
    [-0.145905, 1.117638, 0.483006], [-0.145905, -1.102304, -0.493303], [-0.145905, -1.425983, -0.659272],
    [-0.145905, -0.986467, -1.206225], [-0.145905, -0.765245, -0.993081],
];
const TMPL_CLOCK_COG8_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 2], [4, 5, 6], [7, 4, 6], [8, 9, 10], [11, 8, 10], [12, 13, 14], [15, 12, 14],
    [16, 17, 18], [16, 18, 19], [20, 21, 22], [20, 22, 23], [24, 25, 26], [24, 26, 27], [16, 19, 11], [16, 11, 10],
    [16, 10, 15], [16, 15, 14], [16, 14, 24], [16, 24, 27], [16, 27, 3], [16, 3, 2], [16, 2, 7], [23, 16, 7],
    [23, 7, 6], [23, 6, 20], [28, 29, 1], [1, 0, 28], [29, 30, 2], [2, 1, 29], [31, 28, 0], [0, 3, 31],
    [32, 33, 5], [5, 4, 32], [33, 34, 6], [6, 5, 33], [35, 32, 4], [4, 7, 35], [36, 37, 9], [9, 8, 36],
    [37, 38, 10], [10, 9, 37], [39, 36, 8], [8, 11, 39], [40, 41, 13], [13, 12, 40], [41, 42, 14], [14, 13, 41],
    [43, 40, 12], [12, 15, 43], [44, 45, 17], [17, 16, 44], [45, 46, 18], [18, 17, 45], [46, 47, 19], [19, 18, 46],
    [48, 49, 21], [21, 20, 48], [49, 50, 22], [22, 21, 49], [50, 51, 23], [23, 22, 50], [52, 53, 25], [25, 24, 52],
    [53, 54, 26], [26, 25, 53], [54, 55, 27], [27, 26, 54], [47, 39, 11], [11, 19, 47], [38, 43, 15], [15, 10, 38],
    [42, 52, 24], [24, 14, 42], [55, 31, 3], [3, 27, 55], [30, 35, 7], [7, 2, 30], [51, 44, 16], [16, 23, 51],
    [34, 48, 20], [20, 6, 34], [29, 28, 30], [28, 31, 30], [33, 32, 34], [32, 35, 34], [37, 36, 38], [36, 39, 38],
    [41, 40, 42], [40, 43, 42], [45, 44, 46], [46, 44, 47], [49, 48, 50], [50, 48, 51], [53, 52, 54], [54, 52, 55],
    [47, 44, 39], [39, 44, 38], [38, 44, 43], [43, 44, 42], [42, 44, 52], [52, 44, 55], [55, 44, 31], [31, 44, 30],
    [30, 44, 35], [44, 51, 35], [35, 51, 34], [34, 51, 48],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_vert(p: [f32; 3]) -> Vertex {
        Vertex {
            position: p,
            color: [0.92, 0.88, 0.84, 1.0],
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }
    }

    fn expand_template(
        verts: &[[f32; 3]],
        tris: &[[u8; 3]],
        xform: impl Fn(Vec3) -> Vec3,
        swap_12: bool,
    ) -> Vec<Vertex> {
        let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };
        let mut out = Vec::with_capacity(tris.len() * 3);
        for tri in tris {
            for &c in &order {
                let p = xform(Vec3::from(verts[tri[c] as usize]));
                out.push(mk_vert(p.into()));
            }
        }
        out
    }

    fn audit_verts_mesh(label: &str, verts: &[Vertex]) -> (f64, usize) {
        assert!(!verts.is_empty() && verts.len() % 3 == 0, "{label}: invalid vert count");
        let mut ctr = [0.0f64; 3];
        for v in verts {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "{label}: non-finite pos");
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{label}: bad normal");
            ctr[0] += p.x as f64;
            ctr[1] += p.y as f64;
            ctr[2] += p.z as f64;
        }
        let inv = 1.0 / (verts.len() as f64);
        ctr[0] *= inv;
        ctr[1] *= inv;
        ctr[2] *= inv;

        let mut vol6 = 0.0f64;
        let mut flipped = 0usize;
        for tri in verts.chunks_exact(3) {
            let p0 = [
                tri[0].position[0] as f64 - ctr[0],
                tri[0].position[1] as f64 - ctr[1],
                tri[0].position[2] as f64 - ctr[2],
            ];
            let p1 = [
                tri[1].position[0] as f64 - ctr[0],
                tri[1].position[1] as f64 - ctr[1],
                tri[1].position[2] as f64 - ctr[2],
            ];
            let p2 = [
                tri[2].position[0] as f64 - ctr[0],
                tri[2].position[1] as f64 - ctr[1],
                tri[2].position[2] as f64 - ctr[2],
            ];
            vol6 += p0[0] * (p1[1] * p2[2] - p1[2] * p2[1])
                + p0[1] * (p1[2] * p2[0] - p1[0] * p2[2])
                + p0[2] * (p1[0] * p2[1] - p1[1] * p2[0]);
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "{label}: degenerate tri");
            let avg_n =
                Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal);
            if gn.dot(avg_n) <= 0.0 {
                flipped += 1;
            }
        }
        (vol6, flipped)
    }

    #[test]
    fn texture_matchers_are_exact() {
        assert!(is_raz_chair_texture("maraisbego/raz_chair.gf"));
        assert!(is_raz_chair_texture("MARAISBEGO\\RAZ_CHAIR.TGA"));
        assert!(!is_raz_chair_texture("charact/beg_chair.gf"));
        assert!(is_raz_clock_texture("maraisbego/raz_clock2.gf"));
        assert!(!is_raz_clock_texture("maraisbego/raz_clock.gf"));
        assert!(is_mar_baril_texture("maraisbego/mar_baril.gf"));
        assert!(!is_mar_baril_texture("objets/plum_baril.gf"));
    }

    #[test]
    fn all_ten_mansion_and_clockwork_objs_are_watertight_and_in_budget() {
        let kit = parsed_meshes();
        let specs = [
            (KitMesh::ChairIntact, "razoff_chair_intact", 700usize, 950usize),
            (KitMesh::ChairBroken, "razoff_chair_broken", 480, 680),
            (KitMesh::BenchLong, "razoff_bench_long", 220, 360),
            (KitMesh::BenchShort, "razoff_bench_short", 220, 360),
            (KitMesh::Barrel, "mansion_barrel", 380, 520),
            (KitMesh::CellarGrate, "mansion_cellar_grate", 280, 420),
            (KitMesh::ClockFace, "razoff_clock_face", 750, 1050),
            (KitMesh::ClockGear14, "razoff_clock_gear14", 650, 850),
            (KitMesh::ClockAxle, "razoff_clock_axle", 520, 720),
            (KitMesh::ClockCog8, "razoff_clock_cog8", 320, 460),
        ];

        for (kind, name, lo_t, hi_t) in specs {
            let mesh = kit.get(kind);
            let nt = mesh.tris.len();
            assert!((lo_t..=hi_t).contains(&nt), "{name}: tris {nt} outside [{lo_t}..={hi_t}]");

            for &n in &mesh.normals {
                assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{name}: bad normal");
            }
            for &uv in &mesh.uvs {
                assert!(
                    uv[0].is_finite()
                        && uv[1].is_finite()
                        && (-1e-4..=1.0001).contains(&uv[0])
                        && (-1e-4..=1.0001).contains(&uv[1]),
                    "{name}: UV out of bounds {uv:?}"
                );
            }

            let mut qmap: HashMap<[i64; 3], usize> = HashMap::new();
            let mut v_canon = Vec::with_capacity(mesh.positions.len());
            let mut ctr = [0.0f64; 3];
            for &p in &mesh.positions {
                assert!(p.is_finite(), "{name}: non-finite pos");
                ctr[0] += p.x as f64;
                ctr[1] += p.y as f64;
                ctr[2] += p.z as f64;
                let k = [
                    (p.x as f64 * 1e4).round() as i64,
                    (p.y as f64 * 1e4).round() as i64,
                    (p.z as f64 * 1e4).round() as i64,
                ];
                let nid = qmap.len();
                v_canon.push(*qmap.entry(k).or_insert(nid));
            }
            let inv = 1.0 / (mesh.positions.len() as f64);
            ctr[0] *= inv;
            ctr[1] *= inv;
            ctr[2] *= inv;

            let mut vol6_c = 0.0f64;
            let mut flipped = 0usize;
            let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
            for &tri in &mesh.tris {
                let p = [mesh.positions[tri[0].0], mesh.positions[tri[1].0], mesh.positions[tri[2].0]];
                let c0 = [p[0].x as f64 - ctr[0], p[0].y as f64 - ctr[1], p[0].z as f64 - ctr[2]];
                let c1 = [p[1].x as f64 - ctr[0], p[1].y as f64 - ctr[1], p[1].z as f64 - ctr[2]];
                let c2 = [p[2].x as f64 - ctr[0], p[2].y as f64 - ctr[1], p[2].z as f64 - ctr[2]];
                vol6_c += c0[0] * (c1[1] * c2[2] - c1[2] * c2[1])
                    + c0[1] * (c1[2] * c2[0] - c1[0] * c2[2])
                    + c0[2] * (c1[0] * c2[1] - c1[1] * c2[0]);
                let gn = (p[1] - p[0]).cross(p[2] - p[0]);
                assert!(gn.length_squared() > 1e-12, "{name}: degenerate tri");
                let avg_n = mesh.normals[tri[0].2] + mesh.normals[tri[1].2] + mesh.normals[tri[2].2];
                if gn.dot(avg_n) <= 0.0 {
                    flipped += 1;
                }
                let q = [v_canon[tri[0].0], v_canon[tri[1].0], v_canon[tri[2].0]];
                for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
                    let ek = if a < b { (a, b) } else { (b, a) };
                    *edges.entry(ek).or_insert(0) += 1;
                }
            }
            let open_e = edges.values().filter(|&&c| c == 1).count();
            let nm_e = edges.values().filter(|&&c| c > 2).count();
            assert!(vol6_c > 0.0, "{name}: vol6_c={vol6_c}");
            assert_eq!(flipped, 0, "{name}: flipped={flipped}");
            assert_eq!(open_e, 0, "{name}: open_edges={open_e}");
            assert_eq!(nm_e, 0, "{name}: non_manifold_edges={nm_e}");
        }
    }

    #[test]
    fn both_pbr_atlases_are_valid_and_strictly_non_emissive() {
        prewarm();
        let atlases = baked_atlases();
        for (label, alb, pbr) in [
            ("razoff_mansion", &atlases.mansion_albedo_mips[0], &atlases.mansion_pbr_mips[0]),
            ("razoff_clockwork", &atlases.clock_albedo_mips[0], &atlases.clock_pbr_mips[0]),
        ] {
            assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            let max_a = alb.chunks_exact(4).map(|px| px[3]).max().unwrap_or(255);
            assert_eq!(max_a, 0, "{label}: albedo.a must be 0");
            let (mut nx_lo, mut nx_hi) = (255u8, 0u8);
            let (mut ny_lo, mut ny_hi) = (255u8, 0u8);
            let (mut m_lo, mut m_hi) = (255u8, 0u8);
            let (mut r_lo, mut r_hi) = (255u8, 0u8);
            for px in pbr.chunks_exact(4) {
                nx_lo = nx_lo.min(px[0]);
                nx_hi = nx_hi.max(px[0]);
                ny_lo = ny_lo.min(px[1]);
                ny_hi = ny_hi.max(px[1]);
                m_lo = m_lo.min(px[2]);
                m_hi = m_hi.max(px[2]);
                r_lo = r_lo.min(px[3]);
                r_hi = r_hi.max(px[3]);
            }
            assert!(nx_hi - nx_lo >= 80, "{label}: flat normal X {nx_lo}..{nx_hi}");
            assert!(ny_hi - ny_lo >= 80, "{label}: flat normal Y {ny_lo}..{ny_hi}");
            assert!(m_lo <= 15 && m_hi >= 220, "{label}: flat metallic {m_lo}..{m_hi}");
            assert!(r_lo <= 78 && r_hi >= 175, "{label}: flat roughness {r_lo}..{r_hi}");
        }
    }

    #[test]
    fn affine_fit_round_trip_and_mirror_winding_flip_for_all_templates() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, 0.94, -0.18, 0.11);
        let scale = Vec3::new(1.22, 0.88, 1.14);
        let mirror = Vec3::new(-1.08, 0.95, 1.04);
        let trans = Vec3::new(-31.2, 48.7, 12.4);

        for tmpl in KitTemplate::ALL {
            let fam = match tmpl {
                KitTemplate::ChairIntact
                | KitTemplate::ChairBroken
                | KitTemplate::BenchLong
                | KitTemplate::BenchShort => PropFamily::Chair,
                KitTemplate::Barrel120
                | KitTemplate::Barrel128
                | KitTemplate::Barrel126
                | KitTemplate::Barrel125
                | KitTemplate::CellarGrate => PropFamily::BarrelGrate,
                KitTemplate::ClockFace
                | KitTemplate::ClockGear14
                | KitTemplate::ClockAxle
                | KitTemplate::ClockCog8 => PropFamily::Clockwork,
            };
            let (tv, tt) = tmpl.data();

            // 1. Transformed
            let dst = expand_template(tv, tt, |p| rot * (p * scale) + trans, false);
            let (mt, fit) = match_template(fam, &dst).expect("transformed fit");
            assert_eq!(mt, tmpl);
            assert!(fit.norm_rms < 1e-4, "{tmpl:?} rms={}", fit.norm_rms);
            let mut out = Vec::new();
            append_transformed_mesh(&mut out, mt.mesh(), &fit, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("xform", &out);
            assert!(vol6 > 0.0 && flipped == 0);

            // 2. Mirrored (det < 0) with both direct and [0, 2, 1] corner swap
            for swap_12 in [false, true] {
                let dst_m = expand_template(tv, tt, |p| rot * (p * mirror) + trans, swap_12);
                let (mt_m, fit_m) = match_template(fam, &dst_m).expect("mirrored fit");
                assert_eq!(mt_m, tmpl);
                assert!(fit_m.det < 0.0);
                let mut out_m = Vec::new();
                append_transformed_mesh(&mut out_m, mt_m.mesh(), &fit_m, [1.0; 4]);
                let (vol6_m, flipped_m) = audit_verts_mesh("mirrored", &out_m);
                assert!(vol6_m > 0.0 && flipped_m == 0, "{tmpl:?} mir swap={swap_12}");
            }
        }
    }

    #[test]
    fn live_campaign_levels_swamp50_razmap_commando_and_swamp60_upgrade_cleanly() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };

        let is_w4_mansion_mat = |scene: &LevelSceneData, mi: usize| -> bool {
            scene.materials.get(mi).is_some_and(|m| {
                m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == MANSION_ALBEDO_TEX_PATH || t.path == CLOCK_ALBEDO_TEX_PATH)
            })
        };
        let reset_mansion_upgrades = |scene: &mut LevelSceneData| -> usize {
            let mut already = 0usize;
            // Remove any hybrid companion draws (`vertices: 0..0`) spawned by `upgrade_mansion_props_wave4`
            let mut keep = Vec::with_capacity(scene.draws.len());
            for mut d in std::mem::take(&mut scene.draws) {
                if (d.vertices.is_empty() || d.modern_only) && is_w4_mansion_mat(scene, d.material) {
                    already += 1;
                    continue;
                }
                if d.modern_material.is_some_and(|mi| is_w4_mansion_mat(scene, mi)) {
                    already += 1;
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
                // Restore original hybrid parent draw's `modern_vertices` (was trimmed to unmatched CCs only)
                let orig_is_mansion = scene.materials.get(d.material).is_some_and(|m| {
                    m.layers.first().and_then(|l| scene.textures.get(l.texture)).is_some_and(|t| {
                        is_raz_chair_texture(&t.path)
                            || is_raz_clock_texture(&t.path)
                            || is_mar_baril_texture(&t.path)
                    })
                });
                if orig_is_mansion && d.modern_vertices.is_some() {
                    d.modern_vertices = None;
                }
                keep.push(d);
            }
            scene.draws = keep;
            already
        };

        // 1. Swamp_50: Chairs (intact + broken SPOs!), Benches, ALL 6 Clockwork pieces, Barrels & 5 Cellar Grates!
        {
            let lvl = r3_data::level::Level::load(&dir, "swamp_50").expect("swamp_50");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            // LevelSceneData::build already runs upgrade_mansion_props_wave4; a 2nd call must be a 0-op!
            let idem = upgrade_mansion_props_wave4_with_stats(&mut scene);
            assert_eq!(idem.draws_upgraded, 0, "swamp_50 idempotency after LevelSceneData::build");
            assert!(reset_mansion_upgrades(&mut scene) >= 15, "swamp_50 must auto-upgrade in LevelSceneData::build");
            let st = upgrade_mansion_props_wave4_with_stats(&mut scene);
            eprintln!("[TEST swamp_50] {st:?}");
            assert!(st.chairs_intact >= 18, "swamp_50 chairs_intact={}", st.chairs_intact);
            assert_eq!(st.chairs_broken, 3, "swamp_50 must upgrade all 3 broken chair SPOs!");
            assert!(st.benches_long >= 9, "swamp_50 benches_long={}", st.benches_long);
            assert!(st.benches_short >= 7, "swamp_50 benches_short={}", st.benches_short);
            assert_eq!(st.clock_faces, 1, "swamp_50 clock face");
            assert_eq!(st.clock_gear14s, 1, "swamp_50 clock gear14");
            assert_eq!(st.clock_axles, 3, "swamp_50 clock axles");
            assert_eq!(st.clock_cog8s, 1, "swamp_50 clock cog8");
            assert!(st.barrels >= 15, "swamp_50 barrels={}", st.barrels);
            assert_eq!(st.cellar_grates, 5, "swamp_50 all 5 cellar grates");
            // Calling the public entry point a second time must be a clean no-op (idempotent!).
            let draws_before = scene.draws.len();
            upgrade_mansion_props_wave4(&mut scene);
            assert_eq!(scene.draws.len(), draws_before, "upgrade_mansion_props_wave4 must be idempotent");
        }

        // 2. raz_map: Chairs, Benches, ALL 6 Clockwork pieces, 4-barrel stack!
        {
            let lvl = r3_data::level::Level::load(&dir, "raz_map").expect("raz_map");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            assert_eq!(upgrade_mansion_props_wave4_with_stats(&mut scene).draws_upgraded, 0, "raz_map idempotency");
            assert!(reset_mansion_upgrades(&mut scene) >= 10, "raz_map must auto-upgrade in LevelSceneData::build");
            let st = upgrade_mansion_props_wave4_with_stats(&mut scene);
            eprintln!("[TEST raz_map] {st:?}");
            assert_eq!(st.chairs_intact, 7, "raz_map 3+4 chairs");
            assert_eq!(st.benches_long, 4, "raz_map benches_long");
            assert_eq!(st.benches_short, 3, "raz_map benches_short");
            assert_eq!(st.clock_faces, 1, "raz_map clock face");
            assert_eq!(st.clock_gear14s, 1, "raz_map clock gear14");
            assert_eq!(st.clock_axles, 3, "raz_map clock axles");
            assert_eq!(st.clock_cog8s, 1, "raz_map clock cog8");
            assert_eq!(st.barrels, 4, "raz_map 4-barrel stack");
        }

        // 3. commando: Non-kit 12t velvet trim draw must stay cleanly untouched (zero crashes/disappearance!)
        {
            let lvl = r3_data::level::Level::load(&dir, "commando").expect("commando");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            assert_eq!(reset_mansion_upgrades(&mut scene), 0, "commando must leave 12t velvet trim untouched");
            let st = upgrade_mansion_props_wave4_with_stats(&mut scene);
            eprintln!("[TEST commando] {st:?}");
            assert_eq!(st.draws_upgraded, 0);
        }

        // 4. Swamp_60: Multi-barrel piles with 120t + 128t/126t/125t + hybrid draw preserving 86t CC!
        {
            let lvl = r3_data::level::Level::load(&dir, "swamp_60").expect("swamp_60");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            assert_eq!(upgrade_mansion_props_wave4_with_stats(&mut scene).draws_upgraded, 0, "swamp_60 idempotency");
            assert!(reset_mansion_upgrades(&mut scene) >= 3, "swamp_60 must auto-upgrade in LevelSceneData::build");
            let st = upgrade_mansion_props_wave4_with_stats(&mut scene);
            eprintln!("[TEST swamp_60] {st:?}");
            assert!(st.barrels >= 12, "swamp_60 barrels={}", st.barrels);
            assert!(st.hybrid_draws >= 1, "swamp_60 hybrid barrel draw expected");
            assert!(st.unmatched_ccs_preserved >= 1, "swamp_60 unmatched 86t CC must be preserved");
        }
    }
}
