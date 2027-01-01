//! High-fidelity Cycles-baked 3D **Knaaren Sculpted Setpieces** upgrade (`knaaren_setpieces`):
//!
//! 1. **Knaaren Bone Portcullis Gates (`knagrott/kna_door03.gf` — 23 standalone/component gates
//!    across `Knaar_10`, `Knaar_30`, and `Knaar_45`):**
//!    - `13× (134v, 240t)` double-sided portcullis gates (`max_nrms <= 0.016`)
//!    - `7×  (138v, 248t)` capped double-sided portcullis gates (`max_nrms <= 0.048`, including
//!      the embedded `248t` gate inside `Knaar_10 node=203`!)
//!    - `3×  (113v, 178t)` single-sided wall portcullis gates (`max_nrms == 0.00000`)
//!    - Replaces matched gates via exact centered `f64` `3×4` affine vertex-correspondence fitting
//!      with watertight sculpted carved sandstone glyph lintels, weathered stepped stone jambs,
//!      3 chunky chiseled sandstone portcullis bars bound with hammered bronze/iron bands, and
//!      9 razor-sharp curved ivory bone spikes (`knaaren_portcullis_{240,248,178}.obj`, shared
//!      1024×1024 Cycles OptiX PBR atlas `knaaren_portcullis_{albedo,pbr}.png`, DirectX `NEG_Y`
//!      normals, strictly non-emissive `albedo.a == 0`), leaving all 14 giant room-embedded draws
//!      untouched on Wave 3 `materials.toml` POM.
//!
//! 2. **Knaaren Carved Skull-Torch Braziers (`knagrott/dead_head.gf` — `Knaar_70` freestanding
//!    skull braziers + `Knaar_10` hybrid components):**
//!    - Connected-component `3×4` affine fitting decomposes varied multi-part brazier IPOs into:
//!      - `12× (93v, 168t)` thick-walled **hollow** carved mossy bone/stone skull-cauldron heads
//!        (`open` top fire-bowl + `open` angular eye sockets & nasal cavity so live flames glow
//!        right through the eyes, charred soot fire-bowl interior, `knaaren_skull_brazier_head.obj`)
//!      - `14× (18v, 24t)` crooked gnarled hardwood stakes with forged dark-iron collar ferrules
//!        (`knaaren_skull_brazier_stake.obj`)
//!      - `42× (12v, 18t)` chunky protruding weathered carved ivory buck-teeth
//!        (`knaaren_skull_brazier_tooth.obj`)
//!    - Shared 1024×1024 Cycles OptiX PBR atlas (`knaaren_skull_brazier_{albedo,pbr}.png`,
//!      DirectX `NEG_Y` normals, strictly non-emissive `albedo.a == 0`).
//!    - Any unmatched connected component inside a hybrid draw (e.g. `Knaar_10 n203`'s `230t` arch
//!      or `Knaar_70 n137`'s `176t` skull) is cleanly preserved on its original 2003 material
//!      (zero missing geometry!), while Classic 2003 (`F1`) & Original Models (`M`) toggle 100%
//!      atomically.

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

// Portcullis Cycles-baked assets (shared 1024x1024 atlas)
const PORT_240_OBJ: &str = include_str!("../../assets/knaaren_portcullis_240.obj");
const PORT_248_OBJ: &str = include_str!("../../assets/knaaren_portcullis_248.obj");
const PORT_178_OBJ: &str = include_str!("../../assets/knaaren_portcullis_178.obj");
const PORT_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/knaaren_portcullis_albedo.png");
const PORT_PBR_PNG: &[u8] = include_bytes!("../../assets/knaaren_portcullis_pbr.png");

// Skull-Torch Brazier Cycles-baked assets (shared 1024x1024 atlas)
const SKULL_HEAD_OBJ: &str = include_str!("../../assets/knaaren_skull_brazier_head.obj");
const SKULL_STAKE_OBJ: &str = include_str!("../../assets/knaaren_skull_brazier_stake.obj");
const SKULL_TOOTH_OBJ: &str = include_str!("../../assets/knaaren_skull_brazier_tooth.obj");
const SKULL_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/knaaren_skull_brazier_albedo.png");
const SKULL_PBR_PNG: &[u8] = include_bytes!("../../assets/knaaren_skull_brazier_pbr.png");

const ATLAS_SIZE: u32 = 1024;

const PORT_ALBEDO_TEX_PATH: &str = "procedural/knaaren_portcullis_albedo.gf";
const PORT_PBR_TEX_PATH: &str = "procedural/knaaren_portcullis_pbr.gf";
const SKULL_ALBEDO_TEX_PATH: &str = "procedural/knaaren_skull_brazier_albedo.gf";
const SKULL_PBR_TEX_PATH: &str = "procedural/knaaren_skull_brazier_pbr.gf";

/// Position welding quantization scale (5mm = 200 units/m), proven 100% identical to index CCs
/// on every `kna_door03.gf` and `dead_head.gf` draw across all 61 levels.
const CC_WELD_SCALE: f32 = 200.0;

/// Minimum absolute affine determinant `|det(A)|` to reject collapsed/degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;

/// Maximum normalized RMS residual per setpiece kit family.
const MAX_PORTCULLIS_NRMS: f64 = 0.08;
const MAX_SKULL_HEAD_NRMS: f64 = 0.08;
const MAX_SKULL_STAKE_NRMS: f64 = 0.12;
const MAX_SKULL_TOOTH_NRMS: f64 = 0.18;

/// Identifies `knagrott/kna_door03.gf` (or `.tga`).
pub(crate) fn is_knaaren_portcullis_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let matches_tail = |needle: &str| norm == needle || norm.ends_with(&format!("/{needle}"));
    matches_tail("knagrott/kna_door03.gf") || matches_tail("knagrott/kna_door03.tga")
}

/// Identifies `knagrott/dead_head.gf` (or `.tga`).
pub(crate) fn is_knaaren_skull_brazier_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let matches_tail = |needle: &str| norm == needle || norm.ends_with(&format!("/{needle}"));
    matches_tail("knagrott/dead_head.gf") || matches_tail("knagrott/dead_head.tga")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetpieceFamily {
    Portcullis,
    SkullBrazier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetpiecePiece {
    Port240,
    Port248,
    Port178,
    SkullHead,
    SkullStake,
    SkullTooth,
}

impl SetpiecePiece {
    #[cfg(test)]
    const ALL: [SetpiecePiece; 6] = [
        Self::Port240,
        Self::Port248,
        Self::Port178,
        Self::SkullHead,
        Self::SkullStake,
        Self::SkullTooth,
    ];

    fn from_family_and_tris(family: SetpieceFamily, n_tris: usize) -> Option<Self> {
        match (family, n_tris) {
            (SetpieceFamily::Portcullis, 240) => Some(Self::Port240),
            (SetpieceFamily::Portcullis, 248) => Some(Self::Port248),
            (SetpieceFamily::Portcullis, 178) => Some(Self::Port178),
            (SetpieceFamily::SkullBrazier, 168) => Some(Self::SkullHead),
            (SetpieceFamily::SkullBrazier, 24) => Some(Self::SkullStake),
            (SetpieceFamily::SkullBrazier, 18) => Some(Self::SkullTooth),
            _ => None,
        }
    }

    fn max_nrms(self) -> f64 {
        match self {
            Self::Port240 | Self::Port248 | Self::Port178 => MAX_PORTCULLIS_NRMS,
            Self::SkullHead => MAX_SKULL_HEAD_NRMS,
            Self::SkullStake => MAX_SKULL_STAKE_NRMS,
            Self::SkullTooth => MAX_SKULL_TOOTH_NRMS,
        }
    }

    fn template(self) -> (&'static [[f32; 3]], &'static [[u8; 3]]) {
        match self {
            Self::Port240 => (TMPL_PORT_240_VERTS, TMPL_PORT_240_TRIS),
            Self::Port248 => (TMPL_PORT_248_VERTS, TMPL_PORT_248_TRIS),
            Self::Port178 => (TMPL_PORT_178_VERTS, TMPL_PORT_178_TRIS),
            Self::SkullHead => (TMPL_SKULL_HEAD_VERTS, TMPL_SKULL_HEAD_TRIS),
            Self::SkullStake => (TMPL_SKULL_STAKE_VERTS, TMPL_SKULL_STAKE_TRIS),
            Self::SkullTooth => (TMPL_SKULL_TOOTH_VERTS, TMPL_SKULL_TOOTH_TRIS),
        }
    }
}

/// Summary statistics returned internally / inspected in tests.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct KnaarenSetpiecesStats {
    pub portcullis_240_matched: usize,
    pub portcullis_248_matched: usize,
    pub portcullis_178_matched: usize,
    pub skull_heads_matched: usize,
    pub skull_stakes_matched: usize,
    pub skull_teeth_matched: usize,
    pub hybrid_preserved_ccs: usize,
    pub added_modern_tris: usize,
}

// =============================================================================
// OnceLock-Cached OBJ & 1024x1024 Cycles-Baked PBR Atlas Decoding
// =============================================================================

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
}

fn parse_obj(src: &str) -> ParsedBakedObj {
    let mut positions = Vec::with_capacity(1024);
    let mut normals = Vec::with_capacity(2048);
    let mut uvs = Vec::with_capacity(4096);
    let mut tris = Vec::with_capacity(2400);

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
                // Match level.rs top-down PNG row orientation.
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

struct ParsedSetpieceMeshes {
    port_240: ParsedBakedObj,
    port_248: ParsedBakedObj,
    port_178: ParsedBakedObj,
    skull_head: ParsedBakedObj,
    skull_stake: ParsedBakedObj,
    skull_tooth: ParsedBakedObj,
}

impl ParsedSetpieceMeshes {
    fn get(&self, piece: SetpiecePiece) -> &ParsedBakedObj {
        match piece {
            SetpiecePiece::Port240 => &self.port_240,
            SetpiecePiece::Port248 => &self.port_248,
            SetpiecePiece::Port178 => &self.port_178,
            SetpiecePiece::SkullHead => &self.skull_head,
            SetpiecePiece::SkullStake => &self.skull_stake,
            SetpiecePiece::SkullTooth => &self.skull_tooth,
        }
    }
}

fn parsed_meshes() -> &'static ParsedSetpieceMeshes {
    static CACHE: OnceLock<ParsedSetpieceMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedSetpieceMeshes {
        port_240: parse_obj(PORT_240_OBJ),
        port_248: parse_obj(PORT_248_OBJ),
        port_178: parse_obj(PORT_178_OBJ),
        skull_head: parse_obj(SKULL_HEAD_OBJ),
        skull_stake: parse_obj(SKULL_STAKE_OBJ),
        skull_tooth: parse_obj(SKULL_TOOTH_OBJ),
    })
}

struct BakedSetpieceAtlases {
    port_albedo_mips: Vec<Vec<u8>>,
    port_pbr_mips: Vec<Vec<u8>>,
    skull_albedo_mips: Vec<Vec<u8>>,
    skull_pbr_mips: Vec<Vec<u8>>,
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

fn baked_atlases() -> &'static BakedSetpieceAtlases {
    static CACHE: OnceLock<BakedSetpieceAtlases> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pa = TextureData::from_images(vec![decode_rgba_png(PORT_ALBEDO_PNG, "knaaren_portcullis_albedo")])
            .expect("portcullis albedo mips");
        let pp = TextureData::from_images(vec![decode_rgba_png(PORT_PBR_PNG, "knaaren_portcullis_pbr")])
            .expect("portcullis pbr mips");
        let sa = TextureData::from_images(vec![decode_rgba_png(SKULL_ALBEDO_PNG, "knaaren_skull_brazier_albedo")])
            .expect("skull brazier albedo mips");
        let sp = TextureData::from_images(vec![decode_rgba_png(SKULL_PBR_PNG, "knaaren_skull_brazier_pbr")])
            .expect("skull brazier pbr mips");
        BakedSetpieceAtlases {
            port_albedo_mips: pa.mips,
            port_pbr_mips: pp.mips,
            skull_albedo_mips: sa.mips,
            skull_pbr_mips: sp.mips,
        }
    })
}

/// Pre-parses all 6 Knaaren setpiece OBJs and decodes both 1024×1024 Cycles-baked PBR
/// atlases off the render thread so entering `Knaar_10..70` has zero hitch.
pub(crate) fn prewarm() {
    let _ = parsed_meshes();
    let _ = baked_atlases();
}

// =============================================================================
// Position-Welded Connected Component Splitting (100% Parity with Index CCs)
// =============================================================================

fn find_root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union_roots(parent: &mut [usize], a: usize, b: usize) {
    let ra = find_root(parent, a);
    let rb = find_root(parent, b);
    if ra != rb {
        if ra < rb {
            parent[rb] = ra;
        } else {
            parent[ra] = rb;
        }
    }
}

/// Splits a flattened triangle slice `verts` (`len = 3 * n_tris`) into position-welded
/// connected components, preserving ascending original triangle index order inside each CC.
fn split_connected_components(verts: &[Vertex]) -> Vec<Vec<usize>> {
    let n_tris = verts.len() / 3;
    if n_tris == 0 {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..n_tris).collect();
    let mut owner_tri: HashMap<[i32; 3], usize> = HashMap::with_capacity(n_tris * 2);

    for ti in 0..n_tris {
        for k in 0..3 {
            let p = verts[ti * 3 + k].position;
            let key = [
                (p[0] * CC_WELD_SCALE).round() as i32,
                (p[1] * CC_WELD_SCALE).round() as i32,
                (p[2] * CC_WELD_SCALE).round() as i32,
            ];
            if let Some(&prev_ti) = owner_tri.get(&key) {
                union_roots(&mut parent, prev_ti, ti);
            } else {
                owner_tri.insert(key, ti);
            }
        }
    }

    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for ti in 0..n_tris {
        let r = find_root(&mut parent, ti);
        groups.entry(r).or_default().push(ti);
    }

    let mut comps: Vec<Vec<usize>> = groups.into_values().collect();
    // Deterministic ordering by first triangle index in each component
    comps.sort_unstable_by_key(|c| c[0]);
    comps
}

// =============================================================================
// Exact Centered f64 3×4 Least-Squares Affine Fit (breakable_door.rs Engine!)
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
    let nt = [
        [
            (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv_d,
            -(m[1][0] * m[2][2] - m[1][2] * m[2][0]) * inv_d,
            (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv_d,
        ],
        [
            -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv_d,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_d,
            -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv_d,
        ],
        [
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_d,
            -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv_d,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_d,
        ],
    ];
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

fn fit_affine_cc_with_order(
    tmpl_verts: &[[f32; 3]],
    tmpl_tris: &[[u8; 3]],
    draw_verts: &[Vertex],
    cc_tris: &[usize],
    swap_12: bool,
    max_nrms: f64,
) -> Option<AffineFit> {
    if cc_tris.len() != tmpl_tris.len() || cc_tris.len() < 4 {
        return None;
    }
    let n = cc_tris.len() * 3;
    let order = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };

    let mut s_mean = [0.0f64; 3];
    let mut d_mean = [0.0f64; 3];
    let mut d_lo = [f64::INFINITY; 3];
    let mut d_hi = [f64::NEG_INFINITY; 3];

    for (&src_ti, tmpl_tri) in cc_tris.iter().zip(tmpl_tris.iter()) {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tmpl_tri[c] as usize];
            let dp = draw_verts[src_ti * 3 + k].position;
            for ax in 0..3 {
                let sv = sp[ax] as f64;
                let dv = dp[ax] as f64;
                if !dv.is_finite() {
                    return None;
                }
                s_mean[ax] += sv;
                d_mean[ax] += dv;
                d_lo[ax] = d_lo[ax].min(dv);
                d_hi[ax] = d_hi[ax].max(dv);
            }
        }
    }
    let inv_n = 1.0 / (n as f64);
    for ax in 0..3 {
        s_mean[ax] *= inv_n;
        d_mean[ax] *= inv_n;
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
    for (&src_ti, tmpl_tri) in cc_tris.iter().zip(tmpl_tris.iter()) {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tmpl_tri[c] as usize];
            let dp = draw_verts[src_ti * 3 + k].position;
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
                for ci in 0..3 {
                    sts[r][ci] += sc[r] * sc[ci];
                    std[r][ci] += sc[r] * dc[ci];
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
        if !col_len.is_finite() || !(1e-2..=50.0).contains(&col_len) {
            return None;
        }
    }

    let t = [
        d_mean[0] - (a[0][0] * s_mean[0] + a[0][1] * s_mean[1] + a[0][2] * s_mean[2]),
        d_mean[1] - (a[1][0] * s_mean[0] + a[1][1] * s_mean[1] + a[1][2] * s_mean[2]),
        d_mean[2] - (a[2][0] * s_mean[0] + a[2][1] * s_mean[1] + a[2][2] * s_mean[2]),
    ];

    let mut err_sq = 0.0f64;
    for (&src_ti, tmpl_tri) in cc_tris.iter().zip(tmpl_tris.iter()) {
        for (k, &c) in order.iter().enumerate() {
            let sp = tmpl_verts[tmpl_tri[c] as usize];
            let dp = draw_verts[src_ti * 3 + k].position;
            let (sx, sy, sz) = (sp[0] as f64, sp[1] as f64, sp[2] as f64);
            let ex = a[0][0] * sx + a[0][1] * sy + a[0][2] * sz + t[0] - dp[0] as f64;
            let ey = a[1][0] * sx + a[1][1] * sy + a[1][2] * sz + t[1] - dp[1] as f64;
            let ez = a[2][0] * sx + a[2][1] * sy + a[2][2] * sz + t[2] - dp[2] as f64;
            err_sq += ex * ex + ey * ey + ez * ez;
        }
    }
    let norm_rms = (err_sq * inv_n).sqrt() / dst_diag;
    if !norm_rms.is_finite() || norm_rms >= max_nrms {
        return None;
    }
    Some(AffineFit { a, t, normal_mat, det, norm_rms })
}

fn match_cc_piece(
    family: SetpieceFamily,
    draw_verts: &[Vertex],
    cc_tris: &[usize],
) -> Option<(SetpiecePiece, AffineFit)> {
    let piece = SetpiecePiece::from_family_and_tris(family, cc_tris.len())?;
    let (tv, tt) = piece.template();
    let max_nrms = piece.max_nrms();

    let direct = fit_affine_cc_with_order(tv, tt, draw_verts, cc_tris, false, max_nrms);
    if let Some(fit) = direct {
        if fit.norm_rms < 0.01 {
            return Some((piece, fit));
        }
    }
    let swapped = fit_affine_cc_with_order(tv, tt, draw_verts, cc_tris, true, max_nrms);
    let best = match (direct, swapped) {
        (Some(a), Some(b)) => if a.norm_rms <= b.norm_rms { a } else { b },
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some((piece, best))
}

fn cc_average_color(draw_verts: &[Vertex], cc_tris: &[usize]) -> [f32; 4] {
    if cc_tris.is_empty() {
        return [1.0; 4];
    }
    let mut sum = [0.0f64; 3];
    for &ti in cc_tris {
        for k in 0..3 {
            let c = draw_verts[ti * 3 + k].color;
            sum[0] += c[0] as f64;
            sum[1] += c[1] as f64;
            sum[2] += c[2] as f64;
        }
    }
    let inv = 1.0 / ((cc_tris.len() * 3) as f64);
    [
        ((sum[0] * inv) as f32).clamp(0.76, 1.28),
        ((sum[1] * inv) as f32).clamp(0.76, 1.28),
        ((sum[2] * inv) as f32).clamp(0.74, 1.25),
        1.0,
    ]
}

fn emit_transformed_piece(
    out: &mut Vec<Vertex>,
    piece: SetpiecePiece,
    fit: &AffineFit,
    color: [f32; 4],
) {
    let mesh = parsed_meshes().get(piece);
    let flip = fit.det < 0.0;
    let order = if flip { [0usize, 2, 1] } else { [0, 1, 2] };
    out.reserve(mesh.tris.len() * 3);

    for &tri in &mesh.tris {
        let mut wps = [Vec3::ZERO; 3];
        let mut wns = [Vec3::Z; 3];
        let mut uvs = [[0.0f32; 2]; 3];
        for (slot, &k) in order.iter().enumerate() {
            let (vi, ti, ni) = tri[k];
            wps[slot] = fit.transform_point(mesh.positions[vi]);
            wns[slot] = fit.transform_normal(mesh.normals[ni]);
            uvs[slot] = mesh.uvs[ti];
        }
        // Under extreme non-uniform affine shear (e.g. strongly bent buck-teeth/stakes),
        // a grazing smooth vertex normal can tilt past the triangle's transformed plane;
        // gently project any inverted corner normal back onto the outward geometric hemisphere.
        let geo = (wps[1] - wps[0]).cross(wps[2] - wps[0]).normalize_or(Vec3::Z);
        if geo.dot(wns[0] + wns[1] + wns[2]) <= 0.0 {
            for wn in &mut wns {
                if wn.dot(geo) <= 0.05 {
                    *wn = (*wn - geo * wn.dot(geo) + geo * 0.65).normalize_or(geo);
                }
            }
        }
        for slot in 0..3 {
            out.push(Vertex {
                position: wps[slot].into(),
                color,
                uv0: uvs[slot],
                uv1: uvs[slot],
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wns[slot].into(),
            });
        }
    }
}

// =============================================================================
// Material & Texture Slot Registration
// =============================================================================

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

fn get_or_register_setpiece_material(
    scene: &mut LevelSceneData,
    family: SetpieceFamily,
    sector_fog: SectorFogOverride,
) -> usize {
    let (alb_path, pbr_path, normal_strength) = match family {
        SetpieceFamily::Portcullis => (PORT_ALBEDO_TEX_PATH, PORT_PBR_TEX_PATH, 1.25),
        SetpieceFamily::SkullBrazier => (SKULL_ALBEDO_TEX_PATH, SKULL_PBR_TEX_PATH, 1.28),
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
    let (alb_mips, pbr_mips) = match family {
        SetpieceFamily::Portcullis => (&atlases.port_albedo_mips, &atlases.port_pbr_mips),
        SetpieceFamily::SkullBrazier => (&atlases.skull_albedo_mips, &atlases.skull_pbr_mips),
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
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` mode (`albedo.a == 0` -> zero glow!)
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

// =============================================================================
// Public Scene Upgrade Entry Point (Exact + Hybrid CC Replacement)
// =============================================================================

/// Upgrades all matching Knaaren Bone Portcullis Gates (`knagrott/kna_door03.gf`) and
/// Knaaren Carved Skull-Torch Braziers (`knagrott/dead_head.gf`) in `scene`, preserving
/// any unmatched architectural/hybrid connected components cleanly and keeping Classic 2003
/// (`F1`) & Original Models (`M`) 100% atomic.
pub(crate) fn upgrade_knaaren_setpieces(scene: &mut LevelSceneData) {
    let _ = upgrade_knaaren_setpieces_with_stats(scene);
}

fn upgrade_knaaren_setpieces_with_stats(scene: &mut LevelSceneData) -> KnaarenSetpiecesStats {
    let orig_draw_count = scene.draws.len();
    let mut stats = KnaarenSetpiecesStats::default();
    let mut candidates: Vec<(usize, SetpieceFamily)> = Vec::new();

    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        if d.is_flame
            || d.is_cauldron_legacy
            || d.modern_only
            || d.reflection_only
            || d.vertices.len() < 12
        {
            continue;
        }
        let Some(mat) = scene.materials.get(d.material) else { continue };
        let Some(l0) = mat.layers.first() else { continue };
        let Some(tex) = scene.textures.get(l0.texture) else { continue };
        if is_knaaren_portcullis_texture(&tex.path) {
            candidates.push((di, SetpieceFamily::Portcullis));
        } else if is_knaaren_skull_brazier_texture(&tex.path) {
            candidates.push((di, SetpieceFamily::SkullBrazier));
        }
    }

    if candidates.is_empty() {
        return stats;
    }

    let mut companion_draws: Vec<DrawData> = Vec::new();

    for (di, family) in candidates {
        // Always inspect the authentic 2003 static vertices (`d.vertices`, untouched by PN-subdiv!)
        let orig_range = scene.draws[di].vertices.clone();
        let start = orig_range.start as usize;
        let end = orig_range.end as usize;
        if end < start + 12 || end > scene.vertices.len() {
            continue;
        }

        let draw_verts = &scene.vertices[start..end];
        let comps = split_connected_components(draw_verts);
        if comps.is_empty() {
            continue;
        }

        let mut matched_verts: Vec<Vertex> = Vec::new();
        let mut unmatched_verts: Vec<Vertex> = Vec::new();
        let mut matched_cc_count = 0usize;
        let mut unmatched_cc_count = 0usize;

        for cc_tris in &comps {
            if let Some((piece, fit)) = match_cc_piece(family, draw_verts, cc_tris) {
                let color = cc_average_color(draw_verts, cc_tris);
                emit_transformed_piece(&mut matched_verts, piece, &fit, color);
                matched_cc_count += 1;
                match piece {
                    SetpiecePiece::Port240 => stats.portcullis_240_matched += 1,
                    SetpiecePiece::Port248 => stats.portcullis_248_matched += 1,
                    SetpiecePiece::Port178 => stats.portcullis_178_matched += 1,
                    SetpiecePiece::SkullHead => stats.skull_heads_matched += 1,
                    SetpiecePiece::SkullStake => stats.skull_stakes_matched += 1,
                    SetpiecePiece::SkullTooth => stats.skull_teeth_matched += 1,
                }
            } else {
                unmatched_cc_count += 1;
                for &ti in cc_tris {
                    unmatched_verts.push(draw_verts[ti * 3]);
                    unmatched_verts.push(draw_verts[ti * 3 + 1]);
                    unmatched_verts.push(draw_verts[ti * 3 + 2]);
                }
            }
        }

        if matched_cc_count == 0 || matched_verts.is_empty() {
            continue;
        }

        let orig_mat_idx = scene.draws[di].material;
        let sector_fog = scene.materials[orig_mat_idx].sector_fog;
        let pbr_mat = get_or_register_setpiece_material(scene, family, sector_fog);

        if unmatched_cc_count == 0 {
            // 100% full draw replacement (zero extra draw calls, atomic F1 / M toggle!)
            let mod_start = scene.vertices.len() as u32;
            let added_tris = matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let mod_end = scene.vertices.len() as u32;

            let d = &mut scene.draws[di];
            d.modern_vertices = Some(mod_start..mod_end);
            d.modern_material = Some(pbr_mat);
            stats.added_modern_tris += added_tris;
        } else {
            // Hybrid CC replacement:
            //   1) Keep unmatched CCs in `d.modern_vertices` on original material (zero missing geo!)
            //   2) Emit companion DrawData (`vertices: 0..0`, `modern_vertices: Some(matched)`)
            stats.hybrid_preserved_ccs += unmatched_cc_count;

            let unm_start = scene.vertices.len() as u32;
            scene.vertices.extend_from_slice(&unmatched_verts);
            let unm_end = scene.vertices.len() as u32;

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
            let added_tris = matched_verts.len() / 3;
            scene.vertices.extend_from_slice(&matched_verts);
            let m_end = scene.vertices.len() as u32;

            let (node, sector, initially_hidden, no_reflection) = {
                let d = &mut scene.draws[di];
                d.modern_vertices = Some(unm_start..unm_end);
                d.modern_material = None;
                (d.node, d.sector, d.initially_hidden, d.no_reflection)
            };

            companion_draws.push(DrawData {
                vertices: 0..0,
                modern_vertices: Some(m_start..m_end),
                modern_material: Some(pbr_mat),
                node,
                sector,
                material: pbr_mat,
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
            stats.added_modern_tris += added_tris;
        }
    }

    scene.draws.extend(companion_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(stats.added_modern_tris);
    stats
}

// =============================================================================
// Unit & Real-Campaign Ground-Truth Verification Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn mk_vert(pos: [f32; 3]) -> Vertex {
        Vertex {
            position: pos,
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }
    }

    fn audit_closed_verts(label: &str, verts: &[Vertex]) {
        assert!(!verts.is_empty() && verts.len() % 3 == 0, "{label}: empty/non-tri");
        let mut ctr = Vec3::ZERO;
        for v in verts {
            ctr += Vec3::from(v.position);
        }
        ctr /= verts.len() as f32;

        let mut pos_map: HashMap<[i32; 3], usize> = HashMap::new();
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        let mut vol6 = 0.0f64;
        let mut flipped = 0usize;

        for tri in verts.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let geo = (b - a).cross(c - a);
            let an = Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal);
            if geo.dot(an) < 0.0 {
                flipped += 1;
            }
            let ac = a - ctr;
            let bc = b - ctr;
            let cc = c - ctr;
            vol6 += ac.dot(bc.cross(cc)) as f64;

            let mut idx = [0usize; 3];
            for (k, p) in [a, b, c].iter().enumerate() {
                let key = [
                    (p.x * 10_000.0).round() as i32,
                    (p.y * 10_000.0).round() as i32,
                    (p.z * 10_000.0).round() as i32,
                ];
                let next_id = pos_map.len();
                idx[k] = *pos_map.entry(key).or_insert(next_id);
            }
            for (u, v) in [(idx[0], idx[1]), (idx[1], idx[2]), (idx[2], idx[0])] {
                let ek = if u < v { (u, v) } else { (v, u) };
                *edges.entry(ek).or_insert(0) += 1;
            }
        }
        let open_e = edges.values().filter(|&&c| c == 1).count();
        let nm_e = edges.values().filter(|&&c| c > 2).count();
        assert!(vol6 > 0.0, "{label}: vol6={vol6} <= 0");
        assert_eq!(flipped, 0, "{label}: flipped={flipped}");
        assert_eq!(open_e, 0, "{label}: open_edges={open_e}");
        assert_eq!(nm_e, 0, "{label}: non_manifold={nm_e}");
    }

    #[test]
    fn all_6_baked_objs_are_strictly_watertight_and_outward() {
        prewarm();
        let meshes = parsed_meshes();
        for piece in SetpiecePiece::ALL {
            let m = meshes.get(piece);
            let mut verts = Vec::with_capacity(m.tris.len() * 3);
            for &tri in &m.tris {
                for &(vi, ti, ni) in &tri {
                    verts.push(Vertex {
                        position: m.positions[vi].into(),
                        color: [1.0; 4],
                        uv0: m.uvs[ti],
                        uv1: m.uvs[ti],
                        weights: [1.0; 2],
                        wind: [0.0; 4],
                        normal: m.normals[ni].into(),
                    });
                }
            }
            audit_closed_verts(&format!("{piece:?}"), &verts);
        }
    }

    #[test]
    fn both_pbr_atlases_pass_channel_and_non_emissive_invariants() {
        prewarm();
        let atlases = baked_atlases();
        for (name, alb, pbr) in [
            ("portcullis", &atlases.port_albedo_mips[0], &atlases.port_pbr_mips[0]),
            ("skull_brazier", &atlases.skull_albedo_mips[0], &atlases.skull_pbr_mips[0]),
        ] {
            assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
            assert!(
                alb.chunks_exact(4).all(|px| px[3] == 0),
                "{name}: albedo.a must be strictly 0 (non-emissive)"
            );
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
            assert!(nx_hi - nx_lo >= 80, "{name}: normal X range flat {nx_lo}..{nx_hi}");
            assert!(ny_hi - ny_lo >= 80, "{name}: normal Y range flat {ny_lo}..{ny_hi}");
            assert!(m_lo <= 10 && m_hi >= 210, "{name}: metallic contrast missing {m_lo}..{m_hi}");
            assert!(r_lo <= 90 && r_hi >= 190, "{name}: roughness contrast missing {r_lo}..{r_hi}");
        }
    }

    #[test]
    fn affine_fit_round_trip_and_mirror_winding_preservation() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, 0.87, -0.05, 0.04);
        let mirror = Vec3::new(-1.15, 0.92, 1.08);
        let trans = Vec3::new(-12.4, 34.8, 9.2);

        for piece in SetpiecePiece::ALL {
            let family = match piece {
                SetpiecePiece::Port240 | SetpiecePiece::Port248 | SetpiecePiece::Port178 => {
                    SetpieceFamily::Portcullis
                }
                _ => SetpieceFamily::SkullBrazier,
            };
            let (tv, tt) = piece.template();
            for swap_12 in [false, true] {
                let ord = if swap_12 { [0usize, 2, 1] } else { [0, 1, 2] };
                let mut dst = Vec::with_capacity(tt.len() * 3);
                for tri in tt {
                    for &k in &ord {
                        let p = Vec3::from(tv[tri[k] as usize]);
                        dst.push(mk_vert((rot * (p * mirror) + trans).into()));
                    }
                }
                let cc: Vec<usize> = (0..tt.len()).collect();
                let (mp, fit) = match_cc_piece(family, &dst, &cc).expect("mirrored fit");
                assert_eq!(mp, piece);
                assert!(fit.norm_rms < 1e-4, "{piece:?}: norm_rms={}", fit.norm_rms);
                assert!(fit.det < 0.0, "{piece:?}: expected det < 0, got {}", fit.det);

                let mut out = Vec::new();
                emit_transformed_piece(&mut out, mp, &fit, [1.0; 4]);
                audit_closed_verts(&format!("{piece:?}_mir_{swap_12}"), &out);
            }
        }
    }

    #[test]
    fn real_campaign_levels_knaar_10_to_70_match_all_portcullis_and_skull_braziers() {
        let dir = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    "/home/stabilergott/Games/gog/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3/Gamedatabin",
                )
            });
        if !dir.exists() {
            return;
        }
        let modern = crate::modern::ModernMaterials::load(Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![190, 175, 150, 255] }]),
        };

        let mut tot = KnaarenSetpiecesStats::default();
        for lvl_name in ["Knaar_10", "Knaar_20", "Knaar_30", "Knaar_45", "Knaar_60", "Knaar_70"] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());

            let st = upgrade_knaaren_setpieces_with_stats(&mut scene);
            println!(
                "[{lvl_name}] port(240={}, 248={}, 178={}) skull(head={}, stake={}, tooth={}) hybrid_kept={} added_tris={}",
                st.portcullis_240_matched,
                st.portcullis_248_matched,
                st.portcullis_178_matched,
                st.skull_heads_matched,
                st.skull_stakes_matched,
                st.skull_teeth_matched,
                st.hybrid_preserved_ccs,
                st.added_modern_tris,
            );
            tot.portcullis_240_matched += st.portcullis_240_matched;
            tot.portcullis_248_matched += st.portcullis_248_matched;
            tot.portcullis_178_matched += st.portcullis_178_matched;
            tot.skull_heads_matched += st.skull_heads_matched;
            tot.skull_stakes_matched += st.skull_stakes_matched;
            tot.skull_teeth_matched += st.skull_teeth_matched;
            tot.hybrid_preserved_ccs += st.hybrid_preserved_ccs;
            tot.added_modern_tris += st.added_modern_tris;

            // Verify every upgraded portcullis/skull modern draw has strictly watertight outward geometry
            for d in &scene.draws {
                let is_our_pbr = d
                    .modern_material
                    .and_then(|mi| scene.materials.get(mi))
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| {
                        t.path == PORT_ALBEDO_TEX_PATH || t.path == SKULL_ALBEDO_TEX_PATH
                    });
                if is_our_pbr {
                    let r = d.modern_vertices.as_ref().expect("modern_vertices present");
                    audit_closed_verts(
                        &format!("{lvl_name}_node{}", d.node),
                        &scene.vertices[r.start as usize..r.end as usize],
                    );
                }
            }
        }

        // Exact ground-truth campaign counts across Knaar_10/20/30/45/60/70!
        assert_eq!(tot.portcullis_240_matched, 13, "expected all 13x 240t portcullis gates");
        assert_eq!(tot.portcullis_248_matched, 7, "expected all 7x 248t portcullis gates");
        assert_eq!(tot.portcullis_178_matched, 3, "expected all 3x 178t portcullis gates");
        assert_eq!(tot.skull_heads_matched, 12, "expected all 12x 168t hollow skull braziers");
        assert_eq!(tot.skull_stakes_matched, 14, "expected all 14x 24t crooked wooden stakes");
        assert_eq!(tot.skull_teeth_matched, 42, "expected all 42x 18t carved buck-teeth");
        assert!(tot.hybrid_preserved_ccs > 0, "expected hybrid draws to cleanly preserve unmatched CCs");
    }
}

// =============================================================================
// Canonical 2003 Vertex & Triangle Templates (appended below)
// =============================================================================
// Auto-generated canonical 2003 W4-B template vertices & triangles
const TMPL_PORT_240_VERTS: &[[f32; 3]] = &[
    [-3.354843, 0.474136, -2.845597], [-3.358688, 0.568115, -0.135329], [-2.370636, 0.223053, -4.238753],
    [-1.965210, 0.186768, -3.830992], [-1.941589, 0.226257, -4.323710], [-1.807037, 0.051834, -2.566014],
    [-1.895752, 0.484985, 0.538033], [1.834869, -0.283417, -3.147288], [2.118790, -0.632111, -4.682163],
    [1.980392, -0.624374, -3.619456], [3.379593, -0.344589, -2.163331], [2.376465, 0.516754, 1.539858],
    [3.037109, 0.521652, 1.277100], [2.529449, -0.741623, -4.643769], [-3.382385, 0.340332, -1.819386],
    [-3.499985, 0.133255, -0.484377], [-2.645889, 0.045578, -4.356333], [-3.444946, 0.039642, -3.059104],
    [-3.435257, 0.039719, -2.009730], [-1.828430, 0.051682, -4.596520], [-1.575256, 0.053558, 0.389686],
    [-1.787689, 0.051956, -0.906451], [-1.832703, 0.051636, -3.896697], [-1.838013, 0.117752, -1.616390],
    [-1.799149, 0.051895, -1.763928], [-1.815048, 0.068954, -3.483713], [-0.534622, -0.205566, -3.309446],
    [-0.541504, 0.092728, -2.956171], [-0.245712, -0.336960, -4.835908], [-0.165588, -0.152008, -4.709370],
    [-0.617340, 0.494476, 0.899340], [-0.655731, 0.060394, 0.764191], [-1.477875, -0.173172, -2.859606],
    [-0.630371, -0.146820, -2.629790], [1.809082, 0.014633, -2.545450], [1.807190, 0.563065, 1.359215],
    [1.758667, -0.064102, -1.619869], [1.700836, -0.191330, -1.271896], [1.691406, 0.077835, 1.076266],
    [0.340881, 0.501617, -4.471138], [0.696793, 0.231995, -3.389115], [0.468063, -0.313522, -4.627859],
    [0.851929, 0.071609, 1.109108], [0.838120, 0.082977, -0.126383], [0.678024, 0.504120, 1.194962],
    [0.772949, -0.203873, -3.400281], [0.584442, -0.269058, -3.845415], [0.776566, 0.321945, -0.286247],
    [0.729492, 0.504501, -1.826947], [0.825806, -0.070389, -1.878614], [3.661560, 0.092499, 0.965045],
    [3.550079, -0.077911, -0.730761], [3.506256, -0.001572, -1.192780], [-3.926834, 0.768784, 1.671247],
    [-1.894058, 0.707718, 0.538033], [-3.926834, 0.768784, -0.414519], [-1.552383, 0.692429, 1.654838],
    [2.359039, 0.721512, 1.671247], [0.631195, 0.708664, 1.408467], [-1.495483, 0.692856, 0.882929],
    [3.973007, 0.733505, 1.244235], [3.973007, 0.733505, 1.720522], [-3.950653, 0.129898, -0.744098],
    [3.949097, 0.094620, 0.850086], [-3.966370, 0.562607, 1.769796], [3.952393, 0.527481, 1.819070],
    [-1.535126, 0.486679, 1.777182], [3.761841, 0.569321, 4.408916], [-3.932220, 0.662399, 3.965878],
    [3.787842, 0.774719, 4.507442], [-3.925262, 0.868179, 4.031584], [3.787842, 0.774719, 4.835907],
    [-3.925262, 0.868179, 4.376459], [1.748672, -0.496689, -2.921493], [1.123474, -0.572083, -3.304374],
    [-1.944580, -0.164124, -4.323710], [-3.359177, -0.091583, -2.987192], [-2.373627, -0.167297, -4.238753],
    [-1.967758, -0.147339, -3.830992], [-1.958008, -0.383102, -2.566014], [-3.365326, -0.299561, -0.135329],
    [-1.903549, -0.535324, 0.538033], [1.803619, -0.650787, -2.422192], [2.417664, -0.868179, -4.503950],
    [3.293854, -0.569839, -2.088591], [2.369843, -0.350922, 1.539858], [3.030487, -0.346008, 1.277100],
    [1.799911, -0.389893, 1.359215], [1.829849, -0.699142, -3.199027], [-3.385956, -0.045685, -1.804222],
    [-1.839920, -0.054733, -3.658411], [-0.546661, -0.570175, -2.898206], [-0.623978, -0.373199, 0.899340],
    [1.753723, -0.343292, -1.542210], [0.671387, -0.363541, 1.194962], [0.692184, -0.361099, -3.337254],
    [0.818939, 0.036758, -0.653221], [0.726425, -0.498993, -1.791895], [3.510162, -0.235489, -1.579596],
    [-3.177063, -0.503067, 0.242409], [-3.936584, -0.508698, 1.671247], [-3.936584, -0.508698, -0.414519],
    [-1.562149, -0.585052, 1.654838], [0.621429, -0.568832, 1.408467], [2.349289, -0.555969, 1.671247],
    [-1.505249, -0.584641, 0.882929], [3.963242, -0.543976, 1.244235], [3.963242, -0.543976, 1.720522],
    [-3.972992, -0.303116, 1.769796], [3.945786, -0.338226, 1.819070], [-1.507416, -0.400711, 1.777182],
    [-3.961502, -0.202835, 4.425328], [3.732574, -0.295914, 4.408916], [3.744644, -0.502060, 4.507442],
    [-3.968460, -0.408630, 4.491034], [3.744659, -0.502045, 4.835907], [-3.891571, -0.502075, 4.835909],
    [-3.877289, 0.036423, -1.818185], [-3.426590, 0.039780, -1.451306], [-1.839600, -0.095337, -1.616172],
    [-1.420120, 0.005005, -1.613971], [-1.459747, 0.018143, -1.184352], [0.797867, -0.158081, -0.322916],
    [1.316330, 0.060959, -0.418489], [1.723816, -0.418564, -2.499005], [1.725754, -0.271347, -1.704569],
    [0.959106, -0.208176, -1.334266], [3.502716, -0.320892, -1.146191], [3.919708, -0.188309, -1.340828],
    [-1.054123, 0.057434, -3.704452], [0.550385, -0.269669, -4.133724], [0.565247, -0.107895, -3.893311],
    [1.041397, -0.256226, -4.021383], [-0.851791, 0.058929, -1.285173],
];
const TMPL_PORT_240_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 1, 3], [4, 2, 3], [3, 1, 5], [5, 1, 6], [7, 8, 9], [10, 11, 12], [7, 13, 8],
    [1, 14, 15], [16, 17, 2], [18, 0, 17], [2, 17, 0], [19, 16, 4], [4, 16, 2], [4, 3, 19], [20, 21, 6],
    [3, 22, 19], [5, 23, 24], [25, 3, 5], [26, 27, 28], [29, 28, 27], [30, 27, 31], [27, 32, 33], [10, 13, 34],
    [35, 34, 36], [36, 37, 38], [39, 40, 41], [42, 43, 44], [40, 45, 46], [44, 47, 48], [49, 40, 48], [50, 51, 12],
    [12, 51, 52], [28, 29, 41], [39, 41, 29], [53, 54, 55], [53, 56, 54], [57, 58, 56], [54, 56, 59], [58, 59, 56],
    [60, 57, 61], [55, 1, 62], [15, 62, 1], [20, 6, 59], [55, 54, 1], [6, 54, 59], [6, 1, 54], [59, 31, 20],
    [31, 59, 30], [42, 44, 58], [44, 30, 58], [58, 30, 59], [58, 35, 42], [38, 42, 35], [11, 35, 57], [35, 58, 57],
    [50, 12, 63], [57, 60, 11], [63, 12, 60], [11, 60, 12], [27, 30, 40], [29, 27, 40], [39, 29, 40], [40, 30, 44],
    [48, 40, 44], [64, 56, 53], [56, 65, 57], [61, 57, 65], [66, 56, 64], [56, 66, 65], [67, 68, 69], [69, 68, 70],
    [69, 70, 71], [71, 70, 72], [73, 7, 74], [67, 66, 68], [66, 64, 68], [65, 66, 67], [75, 76, 77], [78, 76, 75],
    [79, 76, 78], [80, 76, 79], [80, 79, 81], [82, 83, 84], [85, 84, 86], [87, 84, 85], [82, 84, 87], [9, 83, 88],
    [76, 80, 89], [17, 16, 77], [76, 18, 17], [17, 77, 76], [16, 19, 75], [16, 75, 77], [78, 75, 19], [79, 25, 5],
    [21, 20, 81], [22, 78, 19], [5, 24, 79], [78, 90, 79], [26, 28, 91], [91, 92, 31], [32, 91, 33], [9, 8, 83],
    [93, 87, 38], [37, 93, 38], [43, 42, 94], [49, 95, 45], [49, 96, 97], [95, 49, 97], [51, 50, 86], [84, 83, 13],
    [10, 98, 84], [84, 13, 10], [8, 13, 83], [99, 100, 101], [102, 100, 99], [103, 104, 102], [102, 99, 105], [105, 103, 102],
    [104, 106, 107], [80, 101, 62], [62, 15, 80], [81, 20, 105], [99, 101, 80], [99, 81, 105], [80, 81, 99], [31, 105, 20],
    [105, 31, 92], [94, 42, 103], [92, 94, 103], [92, 103, 105], [87, 103, 42], [42, 38, 87], [87, 85, 104], [103, 87, 104],
    [86, 50, 63], [106, 104, 85], [86, 63, 106], [106, 85, 86], [97, 91, 28], [95, 28, 41], [97, 28, 95], [92, 91, 97],
    [92, 97, 94], [102, 108, 100], [109, 102, 104], [104, 107, 109], [102, 110, 108], [110, 102, 109], [111, 110, 112], [111, 113, 114],
    [114, 113, 115], [114, 115, 116], [88, 73, 74], [111, 112, 113], [108, 110, 111], [110, 109, 112], [117, 89, 118], [15, 14, 118],
    [1, 0, 14], [14, 0, 18], [118, 14, 117], [76, 89, 18], [89, 80, 15], [89, 15, 118], [117, 14, 18], [18, 89, 117],
    [6, 23, 5], [119, 21, 81], [6, 21, 23], [23, 120, 24], [79, 119, 81], [79, 24, 119], [23, 21, 121], [119, 121, 21],
    [33, 91, 31], [27, 33, 31], [32, 26, 91], [32, 27, 26], [97, 96, 122], [43, 47, 44], [122, 96, 123], [96, 49, 48],
    [94, 122, 43], [97, 122, 94], [123, 96, 47], [47, 96, 48], [43, 123, 47], [122, 123, 43], [34, 124, 125], [124, 82, 125],
    [126, 93, 37], [36, 126, 37], [35, 36, 38], [34, 125, 36], [125, 82, 93], [93, 82, 87], [36, 125, 126], [125, 93, 126],
    [82, 124, 73], [124, 34, 73], [73, 34, 7], [13, 7, 34], [88, 83, 82], [82, 73, 88], [74, 7, 9], [88, 74, 9],
    [84, 127, 86], [128, 98, 52], [98, 127, 84], [52, 98, 10], [12, 52, 10], [98, 128, 127], [127, 51, 86], [10, 34, 35],
    [10, 35, 11], [51, 128, 52], [128, 51, 127], [79, 90, 25], [78, 22, 90], [90, 22, 129], [22, 25, 129], [22, 3, 25],
    [90, 129, 25], [40, 49, 45], [45, 95, 46], [130, 46, 41], [40, 131, 41], [40, 46, 131], [132, 46, 130], [131, 132, 130],
    [131, 130, 41], [46, 95, 41], [131, 46, 132], [120, 133, 121], [23, 121, 120], [119, 120, 121], [119, 24, 120], [120, 121, 133],
];

const TMPL_PORT_248_VERTS: &[[f32; 3]] = &[
    [-0.257942, -2.002279, -1.810799], [-0.257942, -1.959212, 0.054512], [-0.101074, -1.420795, -2.769638],
    [-0.077217, -1.181559, -2.488998], [-0.101074, -1.167816, -2.828094], [0.005417, -1.087691, -1.618378],
    [-0.257942, -1.141953, 0.517952], [-0.146500, 1.049109, -1.995293], [-0.065964, 1.213741, -2.827911],
    [0.005417, 1.134614, -2.358040], [0.005417, 1.963782, -1.342163], [-0.257942, 1.377071, 1.207451],
    [-0.257942, 1.766609, 1.026604], [0.005417, 1.456486, -2.817001], [-0.176849, -2.017916, -1.104523],
    [0.005417, -2.040565, -0.185715], [0.005417, -1.582304, -2.850548], [0.005417, -2.053441, -1.957741],
    [0.005417, -2.047733, -1.235527], [0.005417, -1.100303, -3.015862], [0.005417, -0.951019, 0.415848],
    [0.005417, -1.076285, -0.476204], [0.005417, -1.102822, -2.534210], [-0.034752, -1.106246, -0.964813],
    [0.005417, -1.083039, -1.066353], [-0.015450, -1.106325, -2.273888], [0.005417, -0.341550, -2.130623],
    [-0.156326, -0.346325, -1.870514], [0.005417, -0.173271, -3.185532], [-0.099388, -0.126616, -3.087807],
    [-0.257942, -0.388169, 0.766624], [0.005417, -0.408849, 0.673599], [0.005417, -0.897120, -1.818779],
    [0.005417, -0.397086, -1.660950], [-0.257942, 1.034842, -1.550552], [-0.288635, 1.041183, 1.083115],
    [-0.108780, 1.008800, -0.933914], [0.005417, 0.976502, -0.714195], [0.005417, 0.975101, 0.888382],
    [-0.257942, 0.176837, -2.929558], [-0.257942, 0.382484, -2.160934], [0.005417, 0.247874, -3.042595],
    [0.005417, 0.480118, 0.910988], [0.005417, 0.472153, 0.066910], [-0.257942, 0.375624, 0.970085],
    [0.005417, 0.429302, -2.194847], [0.005417, 0.330202, -2.471619], [-0.147827, 0.434514, -0.028282],
    [-0.257942, 0.405972, -1.109726], [0.005417, 0.462522, -1.143639], [0.005417, 2.136756, 0.811836],
    [0.005417, 2.068403, -0.339836], [-0.091438, 2.040568, -0.642784], [-0.382332, -2.295129, 1.297882],
    [-0.393158, -1.141953, 0.517952], [-0.382332, -2.295129, -0.137642], [-0.382332, -0.940415, 1.286575],
    [-0.382332, 1.365878, 1.297882], [-0.382332, 0.347080, 1.117027], [-0.382332, -0.906864, 0.755318],
    [-0.382332, 2.317515, 1.003990], [-0.382332, 2.317515, 1.331787], [0.005417, -2.306293, -0.364464],
    [0.005417, 2.306293, 0.732712], [-0.257347, -2.317515, 1.365700], [-0.257347, 2.306293, 1.399612],
    [-0.257347, -0.929318, 1.370789], [-0.257347, 2.306293, 2.891647], [-0.257347, -2.306293, 2.902946],
    [-0.382332, 2.317515, 2.959465], [-0.382332, -2.306293, 2.948166], [-0.382332, 2.317515, 3.185532],
    [-0.382332, -2.306293, 3.185532], [0.005417, 0.999986, -1.868950], [0.005417, 0.630256, -2.135445],
    [0.135895, -1.167816, -2.828094], [0.085472, -2.002279, -1.908249], [0.135895, -1.420795, -2.769638],
    [0.125603, -1.181559, -2.488998], [0.268776, -1.174750, -1.618378], [0.268776, -1.959212, 0.054512],
    [0.361420, -1.141953, 0.517952], [0.152855, 1.034842, -1.550552], [0.095932, 1.391601, -2.737877],
    [0.147774, 1.914439, -1.319550], [0.268776, 1.377071, 1.207451], [0.268776, 1.766609, 1.026604],
    [0.289856, 1.041183, 1.083115], [0.095909, 1.047687, -2.082397], [0.057487, -2.018282, -1.094086],
    [0.005417, -1.078654, -2.226067], [0.069962, -1.106598, -2.370209], [0.247620, -0.346325, -1.870514],
    [0.268776, -0.388169, 0.766624], [0.066444, 1.007332, -0.916336], [0.268776, 0.375624, 0.970085],
    [0.103470, 0.382484, -2.160934], [0.005417, 0.460133, -0.297043], [0.268776, 0.405972, -1.109726],
    [0.005417, 2.042441, -0.933899], [0.393166, -1.847279, 0.314491], [0.393166, -2.295129, 1.297882],
    [0.393166, -2.295129, -0.137642], [0.393166, -0.940415, 1.286575], [0.393166, 0.347080, 1.117027],
    [0.393166, 1.365878, 1.297882], [0.393166, -0.906864, 0.755318], [0.393166, 2.317515, 1.003990],
    [0.393166, 2.317515, 1.331787], [0.268173, -2.317515, 1.365700], [0.268173, 2.306293, 1.399612],
    [0.281487, -0.908976, 1.370789], [0.268173, -2.306293, 2.902946], [0.268173, 2.306293, 2.891647],
    [0.393166, 2.317515, 2.959465], [0.393166, -2.306293, 2.948166], [0.393166, 2.317515, 3.185532],
    [0.393166, -2.306293, 3.185532], [0.005417, -2.308367, -1.103699], [0.005417, -2.042624, -0.851189],
    [0.080978, -0.911189, -0.952431], [0.027428, -0.826713, -0.978821], [0.094612, -1.106226, -0.964668],
    [0.006485, -0.872695, -0.942520], [0.027428, -0.882751, -0.667458], [0.140625, 0.449139, -0.082230],
    [0.005417, 0.753723, -0.135445], [0.005417, 0.986540, -1.573166], [0.005417, 0.989957, -1.017097],
    [0.005417, 0.538981, -0.756073], [0.104301, 2.039982, -0.651283], [0.005417, 2.284599, -0.767746],
    [0.005417, -0.643746, -2.401894], [0.005417, 0.297084, -2.701309], [0.035469, 0.305117, -2.535683],
    [-0.079643, 0.305548, -2.526794], [0.005417, 0.586751, -2.624245], [0.005417, -0.524448, -0.736862],
];
const TMPL_PORT_248_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 1, 3], [4, 2, 3], [3, 1, 5], [5, 1, 6], [7, 8, 9], [10, 11, 12], [7, 13, 8],
    [1, 14, 15], [16, 17, 2], [18, 0, 17], [2, 17, 0], [19, 16, 4], [4, 16, 2], [4, 3, 19], [20, 21, 6],
    [3, 22, 19], [5, 23, 24], [25, 3, 5], [26, 27, 28], [29, 28, 27], [30, 27, 31], [27, 32, 33], [10, 13, 34],
    [35, 34, 36], [36, 37, 38], [39, 40, 41], [42, 43, 44], [40, 45, 46], [44, 47, 48], [49, 40, 48], [50, 51, 12],
    [12, 51, 52], [28, 29, 41], [39, 41, 29], [53, 54, 55], [53, 56, 54], [57, 58, 56], [54, 56, 59], [58, 59, 56],
    [60, 57, 61], [55, 1, 62], [15, 62, 1], [20, 6, 59], [55, 54, 1], [6, 54, 59], [6, 1, 54], [59, 31, 20],
    [31, 59, 30], [42, 44, 58], [44, 30, 58], [58, 30, 59], [58, 35, 42], [38, 42, 35], [11, 35, 57], [35, 58, 57],
    [50, 12, 63], [57, 60, 11], [63, 12, 60], [11, 60, 12], [27, 30, 40], [29, 27, 40], [39, 29, 40], [40, 30, 44],
    [48, 40, 44], [64, 56, 53], [56, 65, 57], [61, 57, 65], [66, 56, 64], [56, 66, 65], [67, 68, 69], [69, 68, 70],
    [69, 70, 71], [71, 70, 72], [73, 7, 74], [67, 66, 68], [66, 64, 68], [65, 66, 67], [75, 76, 77], [78, 76, 75],
    [79, 76, 78], [80, 76, 79], [80, 79, 81], [82, 83, 84], [85, 84, 86], [87, 84, 85], [82, 84, 87], [9, 83, 88],
    [76, 80, 89], [17, 16, 77], [76, 18, 17], [17, 77, 76], [16, 19, 75], [16, 75, 77], [78, 75, 19], [79, 90, 5],
    [21, 20, 81], [22, 78, 19], [5, 24, 79], [78, 91, 79], [26, 28, 92], [92, 93, 31], [32, 92, 33], [9, 8, 83],
    [94, 87, 38], [37, 94, 38], [43, 42, 95], [49, 96, 45], [49, 97, 98], [96, 49, 98], [51, 50, 86], [84, 83, 13],
    [10, 99, 84], [84, 13, 10], [8, 13, 83], [100, 101, 102], [103, 101, 100], [104, 105, 103], [103, 100, 106], [106, 104, 103],
    [105, 107, 108], [80, 102, 62], [62, 15, 80], [81, 20, 106], [100, 102, 80], [100, 81, 106], [80, 81, 100], [31, 106, 20],
    [106, 31, 93], [95, 42, 104], [93, 95, 104], [93, 104, 106], [87, 104, 42], [42, 38, 87], [87, 85, 105], [104, 87, 105],
    [86, 50, 63], [107, 105, 85], [86, 63, 107], [107, 85, 86], [98, 92, 28], [96, 28, 41], [98, 28, 96], [93, 92, 98],
    [93, 98, 95], [103, 109, 101], [110, 103, 105], [105, 108, 110], [103, 111, 109], [111, 103, 110], [112, 111, 113], [112, 114, 115],
    [115, 114, 116], [115, 116, 117], [88, 73, 74], [112, 113, 114], [109, 111, 112], [111, 110, 113], [118, 89, 119], [15, 14, 119],
    [1, 0, 14], [14, 0, 18], [119, 14, 118], [76, 89, 18], [89, 80, 15], [89, 15, 119], [118, 14, 18], [18, 89, 118],
    [120, 24, 121], [6, 23, 5], [122, 21, 81], [6, 21, 23], [23, 123, 24], [79, 122, 81], [79, 24, 122], [23, 21, 124],
    [122, 124, 21], [33, 92, 31], [27, 33, 31], [32, 26, 92], [32, 27, 26], [98, 97, 125], [43, 47, 44], [125, 97, 126],
    [97, 49, 48], [95, 125, 43], [98, 125, 95], [126, 97, 47], [47, 97, 48], [43, 126, 47], [125, 126, 43], [34, 127, 128],
    [127, 82, 128], [129, 94, 37], [36, 129, 37], [35, 36, 38], [34, 128, 36], [128, 82, 94], [94, 82, 87], [36, 128, 129],
    [128, 94, 129], [82, 127, 73], [127, 34, 73], [73, 34, 7], [13, 7, 34], [88, 83, 82], [82, 73, 88], [74, 7, 9],
    [88, 74, 9], [84, 130, 86], [131, 99, 52], [99, 130, 84], [52, 99, 10], [12, 52, 10], [99, 131, 130], [130, 51, 86],
    [10, 34, 35], [10, 35, 11], [51, 131, 52], [131, 51, 130], [79, 91, 90], [25, 5, 90], [78, 22, 91], [91, 22, 132],
    [22, 25, 132], [22, 3, 25], [132, 25, 90], [91, 132, 90], [40, 49, 45], [45, 96, 46], [133, 134, 41], [40, 135, 41],
    [40, 46, 135], [136, 134, 133], [135, 136, 133], [135, 133, 41], [46, 96, 134], [134, 96, 41], [135, 46, 136], [46, 134, 136],
    [120, 137, 124], [23, 124, 123], [122, 120, 124], [122, 24, 120], [123, 124, 137], [123, 121, 24], [123, 137, 121], [120, 121, 137],
];

const TMPL_PORT_178_VERTS: &[[f32; 3]] = &[
    [-0.193726, 1.384033, -2.126055], [-0.090973, 1.597992, -2.925497], [-0.000336, 1.492874, -2.474352],
    [-0.340576, -2.553864, -0.157940], [-0.237518, -2.632446, -1.270792], [-0.005707, -2.665894, -0.388597],
    [-0.004913, -2.065674, -2.947246], [-0.005737, -2.682770, -2.090017], [-0.140106, -1.851929, -2.869543],
    [-0.005707, -2.675293, -1.396574], [-0.340637, -2.610275, -1.948927], [-0.004120, -1.434372, -3.105963],
    [-0.139709, -1.520584, -2.925684], [-0.002838, -0.440582, -2.255999], [-0.208588, -0.443466, -2.006250],
    [-0.002563, -0.220169, -3.268869], [-0.135773, -0.156876, -3.175039], [-0.337921, -0.496155, 0.525782],
    [-0.002960, -0.528717, 0.436474], [-0.003754, -1.168243, -1.956575], [-0.002930, -0.513321, -1.805052],
    [-0.374542, 1.376617, 0.829676], [-0.335510, 1.367676, -1.699053], [-0.145813, 1.330460, -1.106975],
    [-0.000610, 1.285782, -0.896017], [-0.000610, 1.283951, 0.642698], [-0.336945, 0.243881, -3.023107],
    [-0.336609, 0.513229, -2.285109], [-0.001831, 0.331436, -3.131632], [-0.001434, 0.635620, 0.664400],
    [-0.001465, 0.625198, -0.146042], [-0.494904, 0.469452, 0.862221], [-0.001526, 0.569077, -2.317667],
    [0.017395, 0.422531, -2.614168], [-0.196442, 0.579086, -0.237431], [-0.336578, 0.543991, -1.275789],
    [-0.001465, 0.612579, -1.308348], [0.001343, 2.805450, 0.569201], [0.001251, 2.715927, -0.536589],
    [-0.334259, 2.326126, 0.775412], [-0.122009, 2.681488, -0.827456], [-0.000549, 1.316528, -2.004751],
    [-0.001190, 0.832275, -2.260633], [0.161743, -1.525513, -2.925684], [0.096191, -2.617416, -2.042494],
    [0.161316, -1.856857, -2.869543], [0.148621, -1.543304, -2.600088], [0.330750, -1.537369, -1.764174],
    [0.329437, -2.564835, -0.157940], [0.448669, -1.496338, 0.287025], [0.187042, 1.359116, -1.699053],
    [0.115265, 1.827576, -2.839065], [0.182068, 2.511307, -1.477247], [0.335052, 1.804947, 0.949047],
    [0.335724, 2.315155, 0.775412], [0.361328, 1.364578, 0.829676], [0.114624, 1.377136, -2.209703],
    [0.060577, -2.637802, -1.260771], [-0.017365, -1.423920, -2.370600], [-0.004089, -1.417847, -1.764174],
    [-0.004059, -1.402908, -0.667509], [-0.003876, -1.238846, 0.188996], [-0.004120, -1.437668, -2.643511],
    [-0.004089, -1.411758, -1.234144], [0.077972, -1.443954, -2.486048], [0.305267, -0.451874, -2.006250],
    [0.332092, -0.507111, 0.525782], [0.077087, 1.324890, -1.090109], [0.333374, 0.493286, 0.721136],
    [0.123108, 0.505707, -2.285109], [-0.001495, 0.609451, -0.495493], [0.333435, 0.533020, -1.275789],
    [0.000214, 1.914444, -2.915030], [0.001068, 2.578888, -1.498964], [0.001190, 2.681915, -1.106962],
    [0.487854, -2.420822, 0.091675], [0.487091, -3.007401, 1.035872], [0.487091, -3.007401, -0.342436],
    [0.489380, -1.233032, 1.025026], [0.491577, 0.453308, 0.862221], [0.493286, 1.787704, 1.035872],
    [0.489441, -1.189087, 0.514937], [0.494904, 3.034134, 0.753695], [0.494904, 3.034134, 1.068434],
    [-0.006165, -3.013947, -0.560225], [0.001648, 3.027512, 0.493237], [0.328064, -3.034119, 1.100992],
    [0.335876, 3.022034, 1.133554], [0.347382, -1.189529, 1.105873], [0.328064, -3.019424, 2.855808],
    [0.335876, 3.022034, 2.844963], [0.494904, 3.034134, 2.910072], [0.487091, -3.022018, 2.899227],
    [0.494904, 3.034134, 3.268869], [0.487091, -3.022018, 3.127125], [-0.006165, -3.016663, -1.269999],
    [-0.005707, -2.668594, -1.027559], [0.109344, -1.443985, -1.136503], [-0.055206, -1.441315, -1.136648],
    [0.034668, -1.119370, -1.135050], [0.024261, -1.149887, -0.851152], [0.170502, 0.592239, -0.289236],
    [-0.000977, 0.993988, -0.340326], [-0.000580, 1.298920, -1.720754], [-0.000580, 1.303406, -1.186853],
    [-0.001343, 0.712723, -0.936228], [0.126984, 2.676636, -0.835615], [0.001617, 2.999100, -0.947435],
    [-0.003357, -0.836380, -2.516470], [-0.001740, 0.395889, -2.803942], [-0.109924, 0.408752, -2.636389],
    [-0.001282, 0.775299, -2.729959], [-0.003143, -0.680130, -0.917776],
];
const TMPL_PORT_178_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 7], [8, 7, 10], [11, 6, 12], [12, 6, 8], [13, 14, 15],
    [16, 15, 14], [17, 14, 18], [14, 19, 20], [21, 22, 23], [23, 24, 25], [26, 27, 28], [29, 30, 31], [27, 32, 33],
    [31, 34, 35], [36, 27, 35], [37, 38, 39], [39, 38, 40], [15, 16, 28], [26, 28, 16], [41, 0, 42], [43, 44, 45],
    [46, 44, 43], [47, 44, 46], [48, 44, 47], [48, 47, 49], [50, 51, 52], [53, 52, 54], [55, 52, 53], [50, 52, 55],
    [2, 51, 56], [44, 48, 57], [7, 6, 45], [44, 9, 7], [7, 45, 44], [6, 11, 43], [6, 43, 45], [46, 43, 11],
    [47, 58, 59], [60, 61, 49], [62, 46, 11], [59, 63, 47], [46, 64, 47], [13, 15, 65], [65, 66, 18], [19, 65, 20],
    [2, 1, 51], [67, 55, 25], [24, 67, 25], [30, 29, 68], [36, 69, 32], [36, 70, 71], [69, 36, 71], [38, 37, 54],
    [52, 51, 72], [73, 74, 52], [52, 72, 73], [1, 72, 51], [75, 76, 77], [78, 76, 75], [79, 80, 78], [78, 75, 81],
    [81, 79, 78], [80, 82, 83], [48, 77, 84], [84, 5, 48], [49, 61, 81], [75, 77, 48], [75, 49, 81], [48, 49, 75],
    [18, 81, 61], [81, 18, 66], [68, 29, 79], [66, 68, 79], [66, 79, 81], [55, 79, 29], [29, 25, 55], [55, 53, 80],
    [79, 55, 80], [54, 37, 85], [82, 80, 53], [54, 85, 82], [82, 53, 54], [71, 65, 15], [69, 15, 28], [71, 15, 69],
    [66, 65, 71], [66, 71, 68], [78, 86, 76], [87, 78, 80], [80, 83, 87], [78, 88, 86], [88, 78, 87], [89, 88, 90],
    [89, 91, 92], [92, 91, 93], [92, 93, 94], [56, 41, 42], [89, 90, 91], [86, 88, 89], [88, 87, 90], [95, 57, 96],
    [5, 4, 96], [3, 10, 4], [4, 10, 9], [96, 4, 95], [44, 57, 9], [57, 48, 5], [57, 5, 96], [95, 4, 9],
    [9, 57, 95], [97, 60, 49], [98, 99, 63], [47, 97, 49], [47, 63, 97], [98, 60, 100], [97, 100, 60], [20, 65, 18],
    [14, 20, 18], [19, 13, 65], [19, 14, 13], [71, 70, 101], [30, 34, 31], [101, 70, 102], [70, 36, 35], [68, 101, 30],
    [71, 101, 68], [102, 70, 34], [34, 70, 35], [30, 102, 34], [101, 102, 30], [22, 103, 104], [103, 50, 104], [105, 67, 24],
    [23, 105, 24], [21, 23, 25], [22, 104, 23], [104, 50, 67], [67, 50, 55], [23, 104, 105], [104, 67, 105], [50, 103, 41],
    [103, 22, 41], [41, 22, 0], [56, 51, 50], [50, 41, 56], [42, 0, 2], [56, 42, 2], [52, 106, 54], [107, 74, 40],
    [74, 106, 52], [40, 74, 73], [74, 107, 106], [106, 38, 54], [38, 107, 40], [107, 38, 106], [47, 64, 58], [46, 62, 64],
    [64, 62, 108], [62, 58, 108], [64, 108, 58], [27, 36, 32], [32, 69, 33], [109, 33, 28], [27, 110, 28], [27, 33, 110],
    [111, 33, 109], [110, 111, 109], [110, 109, 28], [33, 69, 28], [110, 33, 111], [99, 112, 100], [98, 100, 99], [97, 99, 100],
    [97, 63, 99], [99, 100, 112],
];

const TMPL_SKULL_HEAD_VERTS: &[[f32; 3]] = &[
    [-102.572845, -414.429199, 73.485336], [-102.283333, -413.747864, 73.457275], [-101.925896, -415.654144, 72.991058],
    [-101.032021, -414.811890, 75.498169], [-102.256706, -413.963867, 75.542587], [-100.503395, -414.928192, 73.256386],
    [-100.871223, -414.781769, 73.546669], [-100.606003, -414.860382, 74.005844], [-100.716675, -415.030243, 75.299255],
    [-100.790840, -414.978882, 75.256004], [-102.655769, -413.489990, 75.065536], [-102.555557, -413.559357, 75.050606],
    [-100.963463, -414.914978, 73.548531], [-100.990311, -415.119812, 73.733528], [-101.343941, -415.791840, 73.193382],
    [-101.463585, -415.326569, 73.694633], [-102.823280, -413.373993, 73.968880], [-102.660652, -414.831116, 75.452782],
    [-102.747757, -414.817749, 75.595245], [-102.319878, -414.792023, 75.793602], [-102.118538, -414.981018, 73.600090],
    [-101.883636, -415.272797, 75.416580], [-101.892624, -415.331329, 75.562775], [-101.874329, -415.111359, 75.815140],
    [-103.162804, -414.800293, 74.144196], [-102.441994, -415.574738, 74.021347], [-100.978691, -415.544403, 73.864304],
    [-101.369995, -416.040955, 74.166306], [-101.695419, -416.008667, 74.865067], [-103.052666, -414.859955, 74.899696],
    [-100.791031, -414.846863, 74.333916], [-101.106926, -415.318115, 75.325485], [-101.039391, -415.368927, 75.358978],
    [-101.334381, -415.166107, 75.586853], [-101.558662, -414.249664, 73.342171], [-101.509972, -414.283356, 72.865662],
    [-102.753021, -414.825348, 75.756218], [-102.640800, -413.500336, 75.641930], [-101.895042, -415.334808, 75.772461],
    [-100.988075, -415.398346, 75.488991], [-100.670372, -415.062317, 75.401688], [-101.013458, -415.225586, 75.224770],
    [-100.954018, -415.086151, 74.228340], [-101.359810, -415.635925, 75.014275], [-101.426247, -415.800629, 74.636955],
    [-101.088112, -415.545563, 74.268593], [-100.870865, -414.907257, 74.403084], [-101.226746, -415.161560, 75.086647],
    [-101.081711, -414.817963, 74.293777], [-101.286461, -415.367706, 74.313606], [-101.509567, -415.609619, 74.636620],
    [-101.461845, -415.499481, 74.954697], [-101.008850, -414.686462, 73.575211], [-100.721977, -414.780060, 73.914337],
    [-101.143219, -414.971252, 73.720581], [-102.818657, -413.377197, 75.342041], [-101.747437, -413.237152, 73.485336],
    [-100.612221, -413.365509, 72.819580], [-100.759567, -414.620514, 73.548531], [-100.619591, -414.584442, 73.697495],
    [-100.142479, -413.892456, 73.140198], [-100.545937, -414.087494, 73.555237], [-101.402092, -413.013550, 75.452782],
    [-101.445267, -412.936707, 75.595245], [-101.318802, -413.346283, 75.793602], [-101.071045, -413.468262, 73.460693],
    [-100.715279, -413.585480, 75.416580], [-100.663643, -413.556458, 75.562775], [-100.863129, -413.651001, 75.815140],
    [-101.607635, -412.554352, 74.144196], [-100.678589, -413.028076, 73.781601], [-100.142647, -414.337006, 73.724899],
    [-100.151878, -413.802856, 74.042862], [-99.919754, -413.248291, 74.931503], [-101.459396, -412.323608, 74.899696],
    [-100.399590, -414.296570, 75.325485], [-100.328255, -414.341919, 75.358978], [-100.621895, -414.137146, 75.586853],
    [-101.440002, -412.929108, 75.756218], [-100.661232, -413.552979, 75.772461], [-100.282654, -414.379608, 75.488991],
    [-100.426781, -414.378326, 74.844002], [-100.638206, -414.630035, 74.326256], [-100.150734, -413.769104, 74.970200],
    [-100.048843, -413.690674, 74.636955], [-100.180054, -414.234161, 74.373955], [-100.752228, -414.663574, 74.576218],
    [-100.561768, -414.201202, 74.705887], [-100.934174, -414.604889, 74.466911], [-100.416328, -414.111084, 74.418968],
    [-100.297272, -413.858856, 74.636620], [-100.354668, -413.900543, 74.910614], [-100.812447, -414.493561, 73.684555],
];
const TMPL_SKULL_HEAD_TRIS: &[[u8; 3]] = &[
    [5, 2, 35], [2, 14, 15], [37, 36, 4], [15, 20, 2], [2, 5, 14], [5, 6, 12], [53, 7, 54], [31, 8, 32],
    [13, 7, 26], [28, 43, 31], [0, 16, 1], [54, 7, 13], [15, 12, 13], [31, 41, 9], [15, 13, 26], [14, 5, 12],
    [0, 1, 20], [10, 18, 55], [10, 11, 18], [0, 24, 16], [20, 25, 24], [17, 21, 22], [16, 29, 11], [18, 11, 17],
    [38, 32, 39], [38, 23, 19], [15, 25, 20], [21, 32, 22], [29, 21, 17], [18, 22, 36], [17, 22, 18], [38, 39, 23],
    [11, 29, 17], [20, 24, 0], [15, 27, 25], [25, 28, 24], [15, 26, 27], [14, 12, 15], [30, 26, 7], [27, 28, 25],
    [44, 45, 49], [28, 21, 29], [16, 24, 29], [24, 28, 29], [42, 26, 30], [21, 28, 31], [9, 8, 31], [21, 31, 32],
    [32, 8, 39], [40, 3, 33], [20, 35, 2], [34, 20, 1], [35, 20, 34], [36, 22, 38], [36, 19, 4], [37, 55, 36],
    [36, 38, 19], [22, 32, 38], [39, 8, 40], [39, 33, 23], [39, 40, 33], [28, 44, 43], [41, 46, 9], [27, 42, 45],
    [27, 26, 42], [43, 51, 47], [31, 43, 41], [46, 42, 30], [27, 44, 28], [45, 42, 49], [27, 45, 44], [43, 44, 50],
    [46, 30, 9], [47, 46, 41], [43, 47, 41], [48, 42, 46], [47, 48, 46], [49, 42, 48], [43, 50, 51], [44, 49, 50],
    [6, 52, 12], [12, 54, 13], [52, 54, 12], [55, 18, 36], [5, 35, 57], [57, 61, 60], [37, 4, 78], [61, 57, 65],
    [57, 60, 5], [5, 58, 6], [53, 92, 7], [75, 76, 8], [59, 71, 7], [73, 75, 83], [56, 1, 16], [92, 59, 7],
    [61, 59, 58], [75, 9, 81], [61, 71, 59], [60, 58, 5], [56, 65, 1], [10, 55, 63], [10, 63, 11], [56, 16, 69],
    [65, 69, 70], [62, 67, 66], [16, 11, 74], [63, 62, 11], [79, 80, 76], [79, 64, 68], [61, 65, 70], [66, 67, 76],
    [74, 62, 66], [63, 78, 67], [62, 63, 67], [79, 68, 80], [11, 62, 74], [65, 56, 69], [61, 70, 72], [70, 69, 73],
    [61, 72, 71], [60, 61, 58], [30, 7, 71], [72, 70, 73], [84, 89, 85], [73, 74, 66], [16, 74, 69], [69, 74, 73],
    [82, 30, 71], [66, 75, 73], [9, 75, 8], [66, 76, 75], [76, 80, 8], [40, 77, 3], [65, 57, 35], [34, 1, 65],
    [35, 34, 65], [78, 79, 67], [78, 4, 64], [37, 78, 55], [78, 64, 79], [67, 79, 76], [80, 40, 8], [80, 68, 77],
    [80, 77, 40], [73, 83, 84], [81, 9, 86], [72, 85, 82], [72, 82, 71], [83, 87, 91], [75, 81, 83], [86, 30, 82],
    [72, 73, 84], [85, 89, 82], [72, 84, 85], [83, 90, 84], [86, 9, 30], [87, 81, 86], [83, 81, 87], [88, 86, 82],
    [87, 86, 88], [89, 88, 82], [83, 91, 90], [84, 90, 89], [6, 58, 52], [58, 59, 92], [52, 58, 92], [55, 78, 63],
];

const TMPL_SKULL_STAKE_VERTS: &[[f32; 3]] = &[
    [-103.935234, -413.266418, 66.293411], [-103.209373, -412.947693, 66.275139], [-103.460945, -412.580139, 66.379356],
    [-102.294868, -414.209595, 69.869820], [-101.936081, -414.062592, 69.813210], [-102.045296, -413.849152, 69.869820],
    [-102.248291, -414.153687, 73.603653], [-101.938248, -414.023590, 73.555199], [-102.034698, -413.845215, 73.603653],
    [-102.042450, -414.174072, 73.555199], [-102.043915, -414.218323, 69.813210], [-103.433929, -413.272003, 66.236565],
    [-102.376495, -413.988037, 69.921600], [-104.087639, -412.819336, 66.409836], [-103.863083, -412.495056, 66.458496],
    [-102.268654, -413.832306, 69.921600], [-102.327080, -413.976959, 73.647964], [-102.222878, -413.826477, 73.647964],
];
const TMPL_SKULL_STAKE_TRIS: &[[u8; 3]] = &[
    [10, 0, 11], [1, 4, 11], [2, 5, 1], [9, 3, 10], [4, 7, 10], [5, 8, 4], [6, 3, 9], [10, 7, 9],
    [3, 0, 10], [11, 4, 10], [1, 5, 4], [4, 8, 7], [0, 12, 13], [15, 14, 13], [5, 2, 14], [3, 16, 12],
    [17, 15, 12], [8, 5, 15], [3, 6, 16], [17, 12, 16], [0, 3, 12], [15, 13, 12], [5, 14, 15], [8, 15, 17],
];

const TMPL_SKULL_TOOTH_VERTS: &[[f32; 3]] = &[
    [-101.239471, -414.918915, 72.306458], [-101.315445, -414.994476, 73.083237], [-101.553368, -415.357300, 72.415031],
    [-101.437332, -415.164703, 73.125397], [-101.275391, -415.137146, 73.095146], [-101.181381, -415.407471, 72.324768],
    [-101.052094, -415.225494, 72.290375], [-101.600983, -415.071716, 72.358253], [-101.454559, -415.013092, 73.108574],
    [-101.519157, -414.956543, 72.336487], [-101.449425, -415.232544, 72.230682], [-101.330696, -415.066742, 72.189613],
];
const TMPL_SKULL_TOOTH_TRIS: &[[u8; 3]] = &[
    [2, 10, 5], [4, 3, 5], [1, 4, 6], [5, 11, 6], [2, 5, 3], [6, 0, 1], [5, 6, 4], [10, 2, 7],
    [3, 8, 7], [8, 1, 9], [0, 11, 9], [7, 2, 3], [0, 9, 1], [9, 7, 8], [11, 10, 7], [10, 11, 5],
    [9, 11, 7], [11, 0, 6],
];

