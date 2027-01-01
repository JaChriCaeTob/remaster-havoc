//! High-fidelity Cycles-baked 7-piece **Heavy-Metal-Fist Breakable Doors & Barricades**
//! kit (`breakable_door`): upgrades **177 standardized static/SPO IPO draws across 13
//! campaign levels** (`wood_10/11/19`, `moor_00/30/60`, `fact_40/50`, `mount_50`,
//! `tower_10/20`, `knaar_10/70`) referencing:
//! - `objets/obj_breakable.gf` & `objets/obj_breakable_notrans.gf`
//! - `tower/tow_breakable.gf`
//! - `knagrott/kna_dbreakable.gf`
//!
//! ### Exact Vertex-Correspondence `3×4` Affine Fit
//! Across all 13 levels, every instance of a given breakdoor kit piece shares 100%
//! bit-identical triangle corner indexing with per-instance yaw, non-uniform `(W, D, H)`
//! scale, mirroring, and translation baked into its static IPO vertices.
//!
//! By solving the centered `f64` least-squares affine fit `dst ≈ A * src + t` from the
//! canonical 2003 template corners onto the live draw's `scene.vertices[range]` corners
//! (testing both `[0, 1, 2]` and `level.rs`'s mirrored `[0, 2, 1]` corner order), we
//! recover the exact world transform to sub-millimeter precision, automatically reject
//! unrelated architectural draws sharing a plank texture (`rms / diag >= 0.08`), and
//! cleanly flip output triangle winding whenever `det(A) < 0` so backface-culled
//! (`cull: true`) geometry never inverts.
//!
//! ### 7-Piece Lean Watertight Cycles-Baked Kit (Shared 1024×1024 PBR Atlas)
//! - `breakable_door_intact.obj`  (replaces `115t/80v`, 27 doors): double-arched weathered
//!   oak planks, forged blackened-iron cross-battens, steel lashing plates & hemp ropes.
//! - `breakable_door_stump.obj`   (replaces `53t/42v`, 27 lower broken stumps): jagged
//!   splintered oak planks with torn heartwood ends & bent forged-iron band.
//! - `breakable_door_rubble.obj`  (replaces `57t/41v`, 26 floor rubble piles): scattered
//!   beveled fractured oak boards, splinters & rusted iron strap fragment.
//! - `breakable_door_xplate.obj`  (replaces `29t/22v`, 27 steel X-braces): thick beveled
//!   forged pewter-steel crossed X-brace with forged lap collar & 6 domed iron rivets.
//! - `breakable_door_strap.obj`   (replaces `18t/15v`, 27 strap chunks): twin forged plum-
//!   steel & brushed pewter-steel riveted reinforcement brackets.
//! - `breakable_door_bolt.obj`    (replaces `10t/8v`, 27 bolt plates): chunky forged steel
//!   reinforcement bolt plate with twin hex/domed forged bolts.
//! - `breakable_door_frame.obj`   (replaces `56t/38v`, twin timber doorframe posts): heavy
//!   tapered rough-hewn oak jamb posts wrapped with bolted forged-iron collars.
//! - Shared 1024×1024 Cycles OptiX PBR atlas (`breakable_door_{albedo,pbr}.png`, DirectX
//!   `NEG_Y` normals, 32-spp dual local+global AO, strictly non-emissive `albedo.a == 0`).

use std::ops::Range;
use std::sync::OnceLock;

use glam::Vec3;
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const INTACT_OBJ: &str = include_str!("../../assets/breakable_door_intact.obj");
const STUMP_OBJ: &str = include_str!("../../assets/breakable_door_stump.obj");
const RUBBLE_OBJ: &str = include_str!("../../assets/breakable_door_rubble.obj");
const XPLATE_OBJ: &str = include_str!("../../assets/breakable_door_xplate.obj");
const STRAP_OBJ: &str = include_str!("../../assets/breakable_door_strap.obj");
const BOLT_OBJ: &str = include_str!("../../assets/breakable_door_bolt.obj");
const FRAME_OBJ: &str = include_str!("../../assets/breakable_door_frame.obj");

const ALBEDO_PNG: &[u8] = include_bytes!("../../assets/breakable_door_albedo.png");
const PBR_PNG: &[u8] = include_bytes!("../../assets/breakable_door_pbr.png");

const ATLAS_SIZE: u32 = 1024;
const ALBEDO_TEX_PATH: &str = "procedural/breakable_door_albedo.gf";
const PBR_TEX_PATH: &str = "procedural/breakable_door_pbr.gf";

/// Maximum normalized RMS affine residual (`rms / dst_diag`) accepted for a kit match.
const MAX_NORMALIZED_RMS: f64 = 0.08;
/// Minimum absolute affine linear determinant (`|det(A)|`) to reject degenerate fits.
const MIN_ABS_DET: f64 = 1e-4;

/// Identifies whether `path` belongs to Rayman 3's Heavy-Metal-Fist breakable door kit:
/// - `objets/obj_breakable.gf` / `.tga`
/// - `objets/obj_breakable_notrans.gf` / `.tga`
/// - `tower/tow_breakable.gf` / `.tga`
/// - `knagrott/kna_dbreakable.gf` / `.tga`
///
/// Deliberately excludes distinct breakable props such as `knagrott/kna_breakable.gf`
/// (cracked sandstone floor slabs) and `templeptz/ptzblue_wallbreak.gf`.
pub(crate) fn is_breakable_door_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let matches_tail = |needle: &str| norm == needle || norm.ends_with(&format!("/{needle}"));
    matches_tail("objets/obj_breakable.gf")
        || matches_tail("objets/obj_breakable.tga")
        || matches_tail("objets/obj_breakable_notrans.gf")
        || matches_tail("objets/obj_breakable_notrans.tga")
        || matches_tail("tower/tow_breakable.gf")
        || matches_tail("tower/tow_breakable.tga")
        || matches_tail("knagrott/kna_dbreakable.gf")
        || matches_tail("knagrott/kna_dbreakable.tga")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KitPiece {
    Intact,
    Stump,
    Rubble,
    XPlate,
    Strap,
    Bolt,
    Frame,
}

impl KitPiece {
    #[cfg(test)]
    const ALL: [KitPiece; 7] = [
        KitPiece::Intact,
        KitPiece::Stump,
        KitPiece::Rubble,
        KitPiece::XPlate,
        KitPiece::Strap,
        KitPiece::Bolt,
        KitPiece::Frame,
    ];

    fn from_corner_count(n_corners: usize) -> Option<Self> {
        match n_corners {
            345 => Some(Self::Intact), // 115 tris * 3
            159 => Some(Self::Stump),  //  53 tris * 3
            171 => Some(Self::Rubble), //  57 tris * 3
            87 => Some(Self::XPlate),  //  29 tris * 3
            54 => Some(Self::Strap),   //  18 tris * 3
            30 => Some(Self::Bolt),    //  10 tris * 3
            168 => Some(Self::Frame),  //  56 tris * 3
            _ => None,
        }
    }

    fn template(self) -> (&'static [[f32; 3]], &'static [[u8; 3]]) {
        match self {
            Self::Intact => (TMPL_INTACT_VERTS, TMPL_INTACT_TRIS),
            Self::Stump => (TMPL_STUMP_VERTS, TMPL_STUMP_TRIS),
            Self::Rubble => (TMPL_RUBBLE_VERTS, TMPL_RUBBLE_TRIS),
            Self::XPlate => (TMPL_XPLATE_VERTS, TMPL_XPLATE_TRIS),
            Self::Strap => (TMPL_STRAP_VERTS, TMPL_STRAP_TRIS),
            Self::Bolt => (TMPL_BOLT_VERTS, TMPL_BOLT_TRIS),
            Self::Frame => (TMPL_FRAME_VERTS, TMPL_FRAME_TRIS),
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
    let mut normals = Vec::with_capacity(1024);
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
                // Match level.rs / vortex_screw.rs top-down texture row orientation.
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

struct ParsedKitMeshes {
    intact: ParsedBakedObj,
    stump: ParsedBakedObj,
    rubble: ParsedBakedObj,
    xplate: ParsedBakedObj,
    strap: ParsedBakedObj,
    bolt: ParsedBakedObj,
    frame: ParsedBakedObj,
}

impl ParsedKitMeshes {
    fn get(&self, piece: KitPiece) -> &ParsedBakedObj {
        match piece {
            KitPiece::Intact => &self.intact,
            KitPiece::Stump => &self.stump,
            KitPiece::Rubble => &self.rubble,
            KitPiece::XPlate => &self.xplate,
            KitPiece::Strap => &self.strap,
            KitPiece::Bolt => &self.bolt,
            KitPiece::Frame => &self.frame,
        }
    }
}

fn parsed_kit_meshes() -> &'static ParsedKitMeshes {
    static CACHE: OnceLock<ParsedKitMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedKitMeshes {
        intact: parse_obj(INTACT_OBJ),
        stump: parse_obj(STUMP_OBJ),
        rubble: parse_obj(RUBBLE_OBJ),
        xplate: parse_obj(XPLATE_OBJ),
        strap: parse_obj(STRAP_OBJ),
        bolt: parse_obj(BOLT_OBJ),
        frame: parse_obj(FRAME_OBJ),
    })
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("breakable_door PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("breakable_door PNG size")];
    let info = reader.next_frame(&mut buf).expect("breakable_door PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected breakable_door PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_atlas_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(ALBEDO_PNG)])
            .expect("breakable_door albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(PBR_PNG)])
            .expect("breakable_door pbr atlas");
        BakedAtlasTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-parses all 7 breakdoor kit OBJs and decodes the shared 1024×1024 Cycles-baked
/// PBR atlas off the render thread so entering any of the 13 campaign levels has zero hitch.
pub(crate) fn prewarm() {
    let _ = parsed_kit_meshes();
    let _ = baked_atlas_textures();
}

// =============================================================================
// Exact Centered f64 3×4 Least-Squares Affine Fit
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct AffineFit {
    /// Linear `3×3` matrix `A` stored row-major: `dst = A * src + t`.
    a: [[f64; 3]; 3],
    /// Translation vector `t`.
    t: [f64; 3],
    /// Inverse-transpose `A^{-T}` stored row-major for exact normal transformation.
    normal_mat: [[f64; 3]; 3],
    /// `det(A)`: if `< 0.0`, the target instance is mirrored and output triangle winding
    /// must swap `(v1, v2)` to remain outward CCW under `cull: true`.
    det: f64,
    /// Normalized RMS residual (`rms / dst_diag`).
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

/// Computes `M^{-T}` (inverse-transpose of a `3×3` row-major matrix).
fn inv_transpose3(m: &[[f64; 3]; 3]) -> Option<([[f64; 3]; 3], f64)> {
    let d = det3(m);
    if !d.is_finite() || d.abs() < MIN_ABS_DET {
        return None;
    }
    let inv_d = 1.0 / d;
    // Cofactor matrix C has C[i][j] = (-1)^(i+j) * minor(i, j).
    // Since M^{-1} = C^T / det(M), M^{-T} = C / det(M)!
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

/// Solves `lhs * X = rhs` where `lhs` is `3×3` and `rhs` is `3×3` using Gaussian elimination
/// with partial pivoting in `f64`.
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

/// Fits `dst ≈ A * src + t` in `f64` for a given corner ordering (`swap_12 = false` for
/// canonical `[0, 1, 2]`, or `true` for mirrored `[0, 2, 1]` emitted by `level.rs`).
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

    // 1. Compute exact centroids so normal equations are perfectly conditioned even at
    //    large world offsets (e.g. `frame` at `(942, -424, 1025)`).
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

    // 2. Accumulate centered normal equations: (S_c^T S_c) * X = S_c^T D_c (where X = A^T).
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
    // A = X^T (row-major)
    let a = [
        [x[0][0], x[1][0], x[2][0]],
        [x[0][1], x[1][1], x[2][1]],
        [x[0][2], x[1][2], x[2][2]],
    ];
    let (normal_mat, det) = inv_transpose3(&a)?;

    // Reject implausibly extreme shears/scales (guards against degenerate coincidental fits).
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

    // 3. Evaluate normalized RMS fit residual across ALL N triangle corners.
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
    let rms = (err_sq_sum * inv_n).sqrt();
    let norm_rms = rms / dst_diag;
    if !norm_rms.is_finite() || norm_rms >= MAX_NORMALIZED_RMS {
        return None;
    }

    Some(AffineFit { a, t, normal_mat, det, norm_rms })
}

/// Identifies the matching kit piece and solves its exact `3×4` affine transform from
/// `dst_verts` (`scene.vertices[start..end]`).
fn match_kit_piece(dst_verts: &[Vertex]) -> Option<(KitPiece, AffineFit)> {
    let piece = KitPiece::from_corner_count(dst_verts.len())?;
    let (tmpl_verts, tmpl_tris) = piece.template();

    let direct = fit_affine_with_order(tmpl_verts, tmpl_tris, dst_verts, false);
    // If direct fit is already sub-percent, return immediately without testing swapped order.
    if let Some(fit) = direct {
        if fit.norm_rms < 0.01 {
            return Some((piece, fit));
        }
    }
    let swapped = fit_affine_with_order(tmpl_verts, tmpl_tris, dst_verts, true);
    let best = match (direct, swapped) {
        (Some(a), Some(b)) => if a.norm_rms <= b.norm_rms { a } else { b },
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some((piece, best))
}

/// Subtle per-biome vertex tint preserving native palette character across Knaaren caves
/// (`kna_dbreakable.gf`), Tower of the Leptys (`tow_breakable.gf`), and alpine summits.
fn biome_tint_for_level(level_name: &str) -> [f32; 3] {
    if level_name.starts_with("knaar_") {
        [1.06, 0.99, 0.90]
    } else if level_name.starts_with("tower_") {
        [0.98, 1.01, 1.06]
    } else if level_name.starts_with("mount_") {
        [0.96, 1.00, 1.05]
    } else {
        [1.0, 1.0, 1.0]
    }
}

/// Computes the draw's lightly clamped average baked RLI color multiplied by any subtle
/// biome tint so indoor/shadowed doors blend seamlessly with their room lighting.
fn draw_vertex_color(dst_verts: &[Vertex], level_name: &str) -> [f32; 4] {
    if dst_verts.is_empty() {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let mut sum = [0.0f64; 3];
    for v in dst_verts {
        sum[0] += v.color[0] as f64;
        sum[1] += v.color[1] as f64;
        sum[2] += v.color[2] as f64;
    }
    let inv = 1.0 / (dst_verts.len() as f64);
    let tint = biome_tint_for_level(level_name);
    [
        ((sum[0] * inv) as f32 * tint[0]).clamp(0.78, 1.25),
        ((sum[1] * inv) as f32 * tint[1]).clamp(0.78, 1.25),
        ((sum[2] * inv) as f32 * tint[2]).clamp(0.78, 1.25),
        1.0,
    ]
}

fn get_or_register_breakable_door_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_atlas_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: ALBEDO_TEX_PATH.into(),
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
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_atlas_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: PBR_TEX_PATH.into(),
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
        slot
    };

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
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` mode on static geometry
        // (`albedo.a == 0` guarantees strictly zero emissive glow on wood & forged steel).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.65,
            normal_strength: 1.28,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates transformed Cycles-baked 3D geometry for a single matched breakable door kit
/// piece, cleanly flipping triangle winding when `fit.det < 0.0`.
fn build_transformed_vertices(
    piece: KitPiece,
    fit: &AffineFit,
    color: [f32; 4],
) -> Vec<Vertex> {
    let mesh = parsed_kit_meshes().get(piece);
    let mut out = Vec::with_capacity(mesh.tris.len() * 3);
    let flip_winding = fit.det < 0.0;
    let order = if flip_winding { [0usize, 2, 1] } else { [0, 1, 2] };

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
    out
}

/// Matches a static/SPO breakable door draw `scene.vertices[range]` against the 7-piece
/// canonical Heavy-Metal-Fist kit via exact vertex-correspondence `3×4` affine fitting.
///
/// Returns `Some((modern_vertex_range, modern_material_slot))` on a verified kit match, or
/// cleanly returns `None` on non-kit architectural/platform draws (leaving original 2003
/// geometry untouched).
pub(super) fn append_breakable_door_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }

    let (piece, fit) = match_kit_piece(&scene.vertices[start..end])?;
    let color = draw_vertex_color(&scene.vertices[start..end], &scene.level_name);
    let generated = build_transformed_vertices(piece, &fit, color);
    if generated.is_empty() {
        return None;
    }

    let mat_slot = get_or_register_breakable_door_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Canonical 2003 Breakdoor Kit Vertex & Triangle Templates
// =============================================================================

// Auto-generated from canonical 2003 Rayman 3 breakable door templates.
const TMPL_INTACT_VERTS: &[[f32; 3]] = &[
    [-0.136312, 0.801936, 0.172958], [-0.149353, 1.18107, 0.423476], [-0.143244, 1.54101, 0.269529],
    [-0.124293, 1.46202, -0.292429], [-0.110929, 1.13245, -0.690953], [-0.103456, 0.745436, -0.741084],
    [-0.172814, 2.0374, 1.07944], [-0.17396, 0.993837, 1.27957], [-0.099642, 2.7591, -2.30964],
    [-0.118076, 2.67559, -0.535624], [-0.138317, 2.00066, 0.033385], [-0.137277, -0.242339, 0.272138],
    [-0.210687, 0.975207, 2.30964], [-0.20404, 0.299791, 2.17691], [-0.170454, 0.277398, 1.21713],
    [-0.201985, -0.083542, 2.15076], [-0.192207, -0.258823, 1.88338], [-0.20355, -1.56518, 2.23442],
    [-0.147129, -1.50836, 0.690134], [-0.137637, -1.12841, 0.400221], [-0.121341, -0.944272, -0.123622],
    [-0.113123, -1.16772, -0.386055], [-0.102005, -1.35079, -0.599617], [-0.103315, -1.49138, -0.550124],
    [-0.18322, -0.447836, 1.6297], [-0.1915, -1.08829, 1.82972], [-0.141941, -2.59746, 0.70951],
    [-0.079037, -2.75911, -2.19049], [-0.10218, -1.6672, -0.499169], [-0.124187, -1.93676, 0.127836],
    [-0.144819, -1.80947, 0.746259], [-0.150169, -1.54513, 0.827677], [-0.18522, -1.82156, 1.78101],
    [0.102473, 1.069, 0.781314], [0.105778, 1.71348, 0.561426], [0.135225, 1.69754, -0.285224],
    [0.151637, 1.34501, -0.776652], [0.158448, 0.883731, -0.826244], [0.091678, 1.9097, 0.854221],
    [0.092238, 1.1534, 1.07676], [0.154563, 2.67573, -2.22885], [0.210686, 2.37536, -2.17137],
    [0.139472, 2.57136, -0.555711], [0.132064, 2.09214, -0.305377], [0.122529, 0.024774, 0.279874],
    [0.146754, 0.415001, -0.550653], [0.100864, 0.846989, 2.17578], [0.05765, 0.403107, 2.0901],
    [0.122889, 0.315424, 0.20838], [0.064006, -0.046164, 1.93481], [0.070172, -0.159719, 1.76558],
    [0.039038, -1.48286, 2.06732], [0.109352, -1.37014, 0.760624], [0.116338, -1.04733, 0.528259],
    [0.154134, -0.653037, -0.087864], [0.152798, -0.896317, -0.552686], [0.16078, -1.22959, -0.713768],
    [0.15947, -1.37019, -0.664276], [0.075989, -0.539402, 1.56516], [0.06771, -1.17986, 1.76518],
    [0.120546, -2.53911, 0.588843], [0.176439, -2.6197, -2.09047], [0.154453, -1.79868, -0.499388],
    [0.12894, -2.19417, 0.196751], [0.103532, -2.04578, 0.957079], [0.101826, -1.64291, 0.968578],
    [0.082438, -1.94069, 1.45417], [0.16767, -1.7103, -1.41278], [-0.083614, -1.48803, -1.4413],
    [0.17766, -1.3391, -1.31768], [0.160041, -0.427131, -1.19973], [-0.094838, -0.258467, -1.28332],
    [0.16113, -0.053965, -1.21333], [0.164264, 0.393495, -1.25765], [-0.087236, 0.610799, -1.41063],
    [0.169247, 0.825252, -1.31274], [0.156834, 1.66598, -1.54816], [-0.095692, 1.75611, -1.70147],
    [0.160947, 1.92322, -1.57604], [-0.084008, 2.28541, -2.18153],
];
const TMPL_INTACT_TRIS: &[[u8; 3]] = &[
    [37, 75, 76], [36, 37, 76], [39, 33, 34], [38, 39, 34], [35, 38, 34], [76, 38, 35], [36, 76, 35], [42, 43, 78],
    [48, 46, 47], [45, 46, 48], [48, 49, 50], [48, 50, 44], [44, 72, 73], [44, 73, 45], [44, 45, 48], [59, 51, 52],
    [56, 57, 69], [54, 70, 58], [53, 59, 52], [58, 59, 53], [58, 53, 54], [55, 56, 69], [55, 70, 54], [61, 67, 62],
    [61, 62, 63], [65, 66, 64], [60, 63, 64], [60, 64, 66], [60, 61, 63], [7, 0, 33], [33, 39, 7], [0, 1, 33],
    [5, 74, 75], [75, 37, 5], [4, 5, 37], [37, 36, 4], [33, 2, 34], [2, 33, 1], [6, 7, 39], [39, 38, 6],
    [2, 3, 35], [35, 34, 2], [77, 6, 38], [38, 76, 77], [3, 4, 36], [36, 35, 3], [9, 10, 43], [43, 42, 9],
    [10, 77, 78], [78, 43, 10], [8, 9, 42], [42, 40, 8], [5, 12, 46], [46, 45, 5], [12, 13, 47], [47, 46, 12],
    [13, 14, 48], [48, 47, 13], [14, 15, 49], [49, 48, 14], [15, 16, 50], [50, 49, 15], [50, 11, 44], [11, 50, 16],
    [11, 71, 72], [72, 44, 11], [74, 5, 45], [45, 73, 74], [25, 17, 51], [51, 59, 25], [51, 18, 52], [18, 51, 17],
    [22, 23, 57], [57, 56, 22], [23, 68, 69], [69, 57, 23], [11, 24, 58], [58, 70, 71], [24, 25, 59], [59, 58, 24],
    [18, 19, 53], [53, 52, 18], [19, 20, 54], [54, 53, 19], [21, 22, 56], [56, 55, 21], [20, 21, 55], [55, 54, 20],
    [68, 28, 62], [62, 67, 68], [28, 29, 63], [63, 62, 28], [29, 30, 64], [64, 63, 29], [30, 31, 65], [65, 64, 30],
    [65, 32, 66], [32, 65, 31], [32, 26, 60], [60, 66, 32], [26, 27, 61], [61, 60, 26], [55, 69, 70], [42, 78, 41],
    [61, 68, 67], [68, 71, 70], [68, 70, 69], [71, 74, 73], [71, 73, 72], [74, 77, 76], [74, 76, 75], [78, 79, 41],
    [42, 41, 40], [77, 79, 78], [71, 11, 58],
];

const TMPL_STUMP_VERTS: &[[f32; 3]] = &[
    [-0.092528, 0.525254, -1.16849], [-0.104733, 1.34445, -0.989106], [-0.099821, 2.45189, -1.17167],
    [-0.160114, 2.76091, 0.356605], [-0.098535, -0.282867, -0.962956], [-0.100067, 0.513733, -0.908763],
    [-0.084879, -1.23696, -1.16554], [-0.089728, -0.266885, -1.16718], [-0.139509, -2.75729, 0.475753],
    [-0.082349, -2.34306, -1.10014], [-0.094205, -1.61488, -0.889264], [-0.142466, -1.37714, 0.535025],
    [0.164287, 0.652389, -1.11087], [0.153663, 1.22853, -0.990046], [0.154032, 1.4456, -1.04004],
    [0.156626, 2.33348, -1.16381], [0.094091, 2.67755, 0.437392], [0.150214, 2.37717, 0.494876],
    [0.160004, -0.226452, -0.971241], [0.156803, 0.419847, -0.90656], [0.173298, -1.15609, -1.15785],
    [0.167208, -0.328806, -1.15932], [0.115968, -2.61789, 0.57578], [0.174825, -2.23753, -1.05704],
    [0.163189, -1.69634, -0.898895], [0.114022, -1.49132, 0.543215], [0.120088, 1.8767, 0.480908],
    [-0.143176, 1.79283, 0.603047], [-0.150519, 1.70339, 0.75353], [0.108627, 1.57841, 0.70363],
    [0.125397, 0.762199, 0.802121], [-0.139182, 0.593865, 0.934306], [0.121263, 0.386162, 0.825252],
    [0.120741, -0.131218, 0.800142], [-0.143842, -0.242719, 0.96367], [-0.14873, -0.339108, 1.16105],
    [0.112079, -0.418494, 1.0627], [0.125565, -1.32639, 0.987028], [-0.137632, -1.43052, 1.08829],
    [-0.14231, -1.50604, 0.993476], [0.11819, -1.61751, 0.849561], [-0.144479, 2.28722, 0.48472],
];
const TMPL_STUMP_TRIS: &[[u8; 3]] = &[
    [17, 14, 15], [17, 15, 16], [21, 37, 20], [22, 23, 24], [22, 24, 25], [0, 1, 13], [13, 12, 0], [1, 2, 15],
    [15, 14, 1], [2, 3, 16], [16, 15, 2], [4, 5, 19], [19, 18, 4], [6, 7, 21], [21, 20, 6], [8, 9, 23],
    [23, 22, 8], [9, 10, 24], [24, 23, 9], [10, 11, 25], [25, 24, 10], [40, 25, 11], [22, 25, 40], [11, 39, 40],
    [38, 6, 20], [20, 37, 38], [36, 37, 21], [36, 21, 7], [7, 35, 36], [34, 4, 18], [18, 33, 34], [33, 18, 19],
    [33, 19, 32], [32, 19, 5], [5, 31, 32], [31, 0, 12], [12, 30, 31], [30, 12, 13], [29, 30, 13], [29, 13, 1],
    [1, 28, 29], [27, 1, 14], [14, 26, 27], [17, 26, 14], [40, 39, 22], [27, 26, 17], [34, 33, 32], [34, 32, 31],
    [31, 30, 29], [31, 29, 28], [38, 37, 36], [38, 36, 35], [27, 17, 41],
];

const TMPL_RUBBLE_VERTS: &[[f32; 3]] = &[
    [0.033446, 1.02698, 0.057564], [-1.13903, 0.207753, 0.062803], [-0.861983, 0.052946, 0.057182],
    [0.321971, 1.48062, 0.057262], [-0.550137, -0.065783, 0.057779], [-0.412725, -0.025783, 0.057958],
    [0.157693, 0.857581, 0.05812], [0.873029, 1.6261, 0.0567], [0.652167, 1.85158, 0.056474],
    [-0.920678, -1.42546, 0.057949], [-1.16677, -1.59847, 0.055848], [-0.248451, -1.67843, 0.058948],
    [0.788642, -1.75942, 0.058762], [0.737428, -1.85066, 0.058944], [1.19315, -1.90813, 0.058285],
    [0.425597, -1.28512, 0.060268], [1.22135, -1.2633, 0.055696], [-0.704902, -1.00679, 0.057538],
    [-0.048721, -1.4833, 0.058501], [0.71738, -1.50951, 0.058159], [0.227115, 1.72654, -0.052607],
    [-1.27177, 0.186834, -0.05732], [-0.848351, -0.0459, -0.052294], [-0.403652, 0.460975, -0.051173],
    [-0.630214, -0.204483, -0.04949], [-0.415328, -0.139416, -0.04801], [0.219105, -0.957771, -0.052335],
    [1.29307, -1.15691, -0.060735], [0.601326, 2.02637, -0.056177], [-0.960737, -1.35447, -0.047957],
    [-1.29829, -1.63531, -0.044206], [-0.222883, -1.78265, -0.04304], [0.688517, -1.82956, -0.043961],
    [0.637304, -1.9208, -0.043003], [1.25402, -2.02618, -0.051054], [-0.744961, -0.935801, -0.05011],
    [0.023576, -1.55497, -0.045315], [0.408207, -1.49095, -0.047653], [0.562773, -1.67717, -0.047304],
    [0.302093, 0.735837, -0.047411], [1.01181, 1.56613, -0.053965],
];
const TMPL_RUBBLE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 1, 0], [0, 4, 5], [0, 5, 6], [6, 7, 8], [6, 8, 3], [6, 3, 0], [9, 10, 11],
    [12, 13, 14], [15, 16, 17], [18, 9, 11], [17, 9, 18], [17, 18, 15], [19, 12, 14], [19, 16, 15], [20, 21, 1],
    [1, 3, 20], [21, 22, 2], [2, 1, 21], [22, 23, 0], [0, 2, 22], [23, 24, 4], [4, 0, 23], [24, 25, 5],
    [5, 4, 24], [5, 39, 6], [39, 5, 25], [39, 40, 7], [7, 6, 39], [28, 20, 3], [3, 8, 28], [29, 30, 10],
    [10, 9, 29], [10, 31, 11], [31, 10, 30], [32, 33, 13], [13, 12, 32], [33, 34, 14], [14, 13, 33], [26, 35, 17],
    [17, 16, 27], [35, 29, 9], [9, 17, 35], [31, 36, 18], [18, 11, 31], [36, 37, 15], [15, 18, 36], [38, 32, 12],
    [12, 19, 38], [37, 38, 19], [19, 15, 37], [19, 14, 16], [34, 27, 16], [34, 16, 14], [40, 28, 8], [40, 8, 7],
    [27, 26, 17],
];

const TMPL_XPLATE_VERTS: &[[f32; 3]] = &[
    [-0.060983, 0.182284, -0.758431], [-0.069306, 0.613684, -0.532463], [-0.095396, 0.140213, 0.304505],
    [-0.102039, 0.545916, 0.479909], [-0.087609, 0.780263, 0.008771], [-0.081966, 0.409942, -0.138106],
    [-0.074367, -0.052061, -0.338923], [-0.066878, -0.54583, -0.533684], [-0.079281, -0.778956, -0.126198],
    [-0.08751, -0.333605, 0.095679], [-0.100986, -0.616315, 0.540802], [-0.108908, -0.163358, 0.752468],
    [0.087467, -0.222908, 0.133009], [0.079951, 0.248184, -0.634171], [0.045103, -0.509215, 0.500189],
    [-0.107298, -0.127176, 0.699076], [0.068525, -0.095971, -0.267188], [0.058815, -0.303991, 0.05392],
    [0.066204, -0.651149, -0.149582], [0.075167, -0.485409, -0.443827], [0.04564, 0.502231, 0.401627],
    [0.055345, 0.663517, 0.084486],
];
const TMPL_XPLATE_TRIS: &[[u8; 3]] = &[
    [3, 2, 20], [19, 7, 6], [16, 19, 6], [10, 14, 11], [12, 13, 5], [15, 12, 2], [3, 20, 4], [2, 5, 21],
    [2, 12, 5], [10, 9, 14], [16, 6, 13], [6, 0, 13], [12, 16, 13], [13, 1, 5], [13, 0, 1], [14, 15, 11],
    [14, 9, 12], [14, 12, 15], [17, 18, 16], [17, 16, 12], [8, 7, 19], [9, 8, 17], [9, 17, 12], [8, 18, 17],
    [18, 19, 16], [18, 8, 19], [20, 21, 4], [20, 2, 21], [21, 5, 4],
];

const TMPL_STRAP_VERTS: &[[f32; 3]] = &[
    [-0.050186, -0.379067, -0.724107], [-0.042744, 0.307428, -0.766911], [-0.101481, -0.306182, 0.761871],
    [-0.094038, 0.380313, 0.719067], [0.092251, -0.291827, -0.646778], [0.054291, 0.281869, 0.581797],
    [0.09749, 0.221623, -0.66939], [0.047218, -0.234111, 0.656286], [-0.03067, 0.847663, -0.526101],
    [-0.028685, 1.1543, -0.506884], [-0.064656, 0.728152, 0.416887], [-0.062726, 1.27359, 0.496867],
    [0.081794, 0.903435, -0.451393], [0.055687, 1.22064, 0.374368], [0.053016, 0.802347, 0.347104],
];
const TMPL_STRAP_TRIS: &[[u8; 3]] = &[
    [2, 0, 4], [1, 4, 0], [2, 4, 7], [1, 3, 5], [2, 7, 3], [1, 5, 6], [7, 4, 5], [6, 5, 4],
    [1, 6, 4], [3, 7, 5], [10, 8, 12], [9, 12, 8], [10, 12, 14], [9, 11, 13], [10, 14, 11], [9, 13, 12],
    [14, 12, 13], [11, 14, 13],
];

const TMPL_BOLT_VERTS: &[[f32; 3]] = &[
    [-0.295926, 0.296619, 0.189481], [-0.046556, 0.09826, -0.509711], [-0.08333, 0.005055, -0.43967],
    [0.355585, -0.221617, -0.189481], [-0.294866, 0.17332, 0.147535], [0.106215, -0.023258, 0.509711],
    [0.036824, -0.090518, 0.395895], [0.234497, -0.247755, -0.161683],
];
const TMPL_BOLT_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 2, 1], [0, 2, 4], [3, 5, 6], [0, 4, 5], [3, 6, 7], [4, 2, 6], [7, 6, 2],
    [3, 7, 2], [5, 4, 6],
];

const TMPL_FRAME_VERTS: &[[f32; 3]] = &[
    [945.567, -423.584, 1023.81], [946.206, -423.401, 1023.71], [946.445, -423.315, 1024.99],
    [945.649, -423.578, 1025.09], [946.528, -423.273, 1027.66], [945.822, -423.472, 1027.79],
    [945.335, -423.607, 1025.11], [945.383, -423.331, 1023.81], [946.089, -423.121, 1023.7],
    [945.183, -423.39, 1025.14], [946.553, -422.984, 1027.6], [945.633, -423.256, 1027.79],
    [939.904, -425.262, 1027.33], [939.268, -425.456, 1027.87], [938.773, -425.587, 1025.75],
    [939.511, -425.396, 1025.45], [938.219, -425.734, 1023.72], [939.592, -425.318, 1023.59],
    [939.789, -425.249, 1025.39], [939.92, -424.949, 1027.36], [939.214, -425.158, 1027.94],
    [939.798, -424.985, 1025.32], [938.04, -425.505, 1023.78], [939.633, -425.034, 1023.6],
    [945.399, -423.017, 1023.81], [946.035, -422.823, 1023.71], [946.282, -422.765, 1024.99],
    [945.471, -422.978, 1025.09], [946.374, -422.755, 1027.66], [945.674, -422.972, 1027.79],
    [945.192, -423.125, 1025.11], [939.735, -424.695, 1027.33], [939.097, -424.878, 1027.87],
    [938.61, -425.038, 1025.75], [939.333, -424.796, 1025.45], [938.066, -425.216, 1023.72],
    [939.444, -424.817, 1023.59], [939.647, -424.768, 1025.39],
];
const TMPL_FRAME_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 4, 5], [3, 5, 6], [7, 8, 1], [1, 0, 7], [9, 7, 0], [0, 6, 9], [10, 11, 5],
    [5, 4, 10], [11, 9, 6], [6, 5, 11], [0, 2, 3], [3, 2, 4], [0, 3, 6], [12, 13, 14], [15, 16, 17],
    [15, 17, 18], [19, 20, 13], [13, 12, 19], [21, 19, 12], [12, 18, 21], [22, 23, 17], [17, 16, 22], [23, 21, 18],
    [18, 17, 23], [12, 14, 15], [15, 14, 16], [12, 15, 18], [25, 24, 26], [28, 27, 29], [29, 27, 30], [8, 7, 25],
    [24, 25, 7], [7, 9, 24], [30, 24, 9], [11, 10, 29], [28, 29, 10], [9, 11, 30], [29, 30, 11], [26, 24, 27],
    [26, 27, 28], [27, 24, 30], [32, 31, 33], [35, 34, 36], [36, 34, 37], [20, 19, 32], [31, 32, 19], [19, 21, 31],
    [37, 31, 21], [23, 22, 36], [35, 36, 22], [21, 23, 37], [36, 37, 23], [33, 31, 34], [33, 34, 35], [34, 31, 37],
];

// Cross-level wood_11 test fixtures (used in #[cfg(test)]):
#[cfg(test)]
const TEST_WOOD11_INTACT_VERTS: &[[f32; 3]] = &[
    [0.708342, -0.408444, 0.172724], [1.01322, -0.641165, 0.427291], [1.30015, -0.866313, 0.271837],
    [1.23823, -0.817053, -0.29765], [0.976093, -0.611508, -0.701933], [0.663792, -0.374826, -0.753526],
    [1.69603, -1.17401, 1.09327], [0.85949, -0.527843, 1.29424], [2.30416, -1.59114, -2.33792],
    [2.20825, -1.5721, -0.542112], [1.66926, -1.15047, 0.033395], [-0.126565, 0.240739, 0.271519],
    [0.843839, -0.514654, 2.33792], [0.303831, -0.095276, 2.20232], [0.287091, -0.082275, 1.22982],
    [-0.002711, 0.142787, 2.1752], [-0.142516, 0.251469, 1.90399], [-1.18586, 1.06556, 2.25763],
    [-1.1402, 1.02669, 0.692925], [-0.836282, 0.790026, 0.399786], [-0.687475, 0.676319, -0.130631],
    [-0.864853, 0.816141, -0.396845], [-1.01294, 0.927161, -0.613642], [-1.12545, 1.01453, -0.563727],
    [-0.293101, 0.368973, 1.64667], [-0.803558, 0.769503, 1.84839], [-2.01287, 1.70106, 0.710672],
    [-2.1144, 1.8297, -2.22658], [-1.26761, 1.12187, -0.512471], [-1.48338, 1.29062, 0.122415],
    [-1.38318, 1.21107, 0.749177], [-1.1708, 1.04833, 0.832168], [-1.39143, 1.22299, 1.79774],
    [0.758675, -0.781738, 0.780345], [1.2759, -1.18028, 0.558697], [1.26429, -1.17104, -0.29917],
    [0.984074, -0.951114, -0.797614], [0.612914, -0.667614, -0.848751], [1.43452, -1.29925, 0.855803],
    [0.825607, -0.834149, 1.07983], [2.07741, -1.74405, -2.26528], [1.80145, -1.60308, -2.20955],
    [1.96508, -1.71196, -0.571705], [1.58158, -1.41401, -0.318846], [-0.075487, -0.13319, 0.270575],
    [0.239867, -0.37346, -0.570165], [0.550495, -0.679559, 2.19125], [0.225214, -0.366041, 2.10538],
    [0.157842, -0.312767, 0.19866], [-0.133652, -0.08682, 1.94731], [-0.224212, -0.016385, 1.77566],
    [-1.26748, 0.825272, 2.08008], [-1.19133, 0.73408, 0.755407], [-0.932768, 0.533494, 0.520506],
    [-0.627556, 0.274102, -0.103733], [-0.810156, 0.439353, -0.574456], [-1.07735, 0.645109, -0.738265],
    [-1.18985, 0.732482, -0.688349], [-0.52618, 0.221093, 1.57204], [-1.03664, 0.621622, 1.77377],
    [-2.12708, 1.4586, 0.579369], [-2.16465, 1.53637, -2.13416], [-1.53241, 0.999201, -0.521967],
    [-1.84808, 1.2474, 0.182811], [-1.73131, 1.15468, 0.953382], [-1.40907, 0.904556, 0.9657],
    [-1.64574, 1.09261, 1.45735], [-1.44914, 0.958137, -1.44664], [-1.11457, 1.02071, -1.46628],
    [-1.16137, 0.716175, -1.35018], [-0.425436, 0.158459, -1.2288], [-0.130134, 0.258803, -1.30411],
    [-0.128053, -0.074705, -1.24202], [0.228043, -0.354993, -1.28629], [0.561644, -0.285802, -1.43188],
    [0.570704, -0.626675, -1.34155], [1.25467, -1.13462, -1.57807], [1.48744, -0.985307, -1.72414],
    [1.458, -1.29754, -1.60602], [1.91352, -1.31172, -2.20956],
];
#[cfg(test)]
const TEST_WOOD11_STUMP_VERTS: &[[f32; 3]] = &[
    [0.503595, -0.222269, -1.17842], [1.16072, -0.728115, -0.995193], [2.04548, -1.41758, -1.17842],
    [2.2945, -1.60329, 0.370793], [-0.142186, 0.280837, -0.971455], [0.493132, -0.216062, -0.915331],
    [-0.907309, 0.870251, -1.17842], [-0.130229, 0.269344, -1.17842], [-2.12407, 1.81755, 0.482142],
    [-1.79296, 1.55611, -1.11403], [-1.2094, 1.10588, -0.899084], [-1.02236, 0.957821, 0.544355],
    [0.443702, -0.507883, -1.12899], [0.907247, -0.86187, -1.00546], [1.08137, -0.996161, -1.05573],
    [1.79104, -1.54847, -1.17971], [2.06774, -1.75621, 0.443435], [1.79178, -1.61523, 0.499162],
    [-0.258067, 0.039714, -0.988892], [0.258124, -0.362426, -0.922326], [-1.00383, 0.613746, -1.17964],
    [-0.339903, 0.102846, -1.17964], [-2.17431, 1.52422, 0.574552], [-1.86997, 1.28407, -1.07934],
    [-1.43454, 0.951669, -0.918054], [-1.27346, 0.824255, 0.5434], [1.41154, -1.27879, 0.48532],
    [1.50585, -1.01985, 0.6181], [1.43561, -0.962283, 0.770509], [1.17556, -1.08967, 0.710658],
    [0.511594, -0.596804, 0.80848], [0.53909, -0.28442, 0.951343], [0.213597, -0.359679, 0.831455],
    [-0.198319, -0.036012, 0.805265], [-0.126194, 0.240098, 0.979936], [-0.204593, 0.298782, 1.17971],
    [-0.428174, 0.142941, 1.07084], [-1.15925, 0.700274, 0.992381], [-1.08068, 0.97236, 1.104],
    [-1.13584, 1.02573, 1.0081], [-1.38378, 0.891364, 0.853078], [1.90386, -1.32387, 0.499162],
];
#[cfg(test)]
const TEST_WOOD11_RUBBLE_VERTS: &[[f32; 3]] = &[
    [-2.16067, 0.785789, -0.029672], [-1.50432, -1.28525, -0.069446], [-1.12748, -0.952778, -0.084154],
    [-2.70688, 1.40681, -0.022833], [-0.788491, -0.547459, -0.038737], [-0.77999, -0.328501, -0.023973],
    [-1.83931, 0.894101, -0.002719], [-2.64992, 2.2771, 0.025165], [-3.1058, 2.05218, -0.01199],
    [-0.086476, -1.73358, -0.102679], [0.041932, -2.17456, -0.133222], [0.658117, -0.883539, -0.09207],
    [1.33822, 0.57429, -0.07971], [1.44877, 0.456763, -0.082434], [1.78046, 1.08613, -0.083266],
    [0.426217, 0.280027, -0.053058], [0.818991, 1.43338, -0.081709], [-0.60396, -1.22149, -0.086498],
    [0.470141, -0.502055, -0.085257], [0.921587, 0.590737, -0.076731], [-3.12796, 1.34234, -0.363217],
    [-1.53695, -1.5284, -0.461218], [-0.96753, -1.00925, -0.394717], [-1.51596, -0.135661, -0.368553],
    [-0.615147, -0.758702, -0.358207], [-0.60569, -0.415188, -0.33521], [-0.197085, 0.092702, -0.390038],
    [0.680894, 1.54521, -0.394956], [-3.39605, 2.02111, -0.343124], [-0.231033, -1.79987, -0.417446],
    [0.012616, -2.42112, -0.427396], [0.813859, -0.939357, -0.413182], [1.37481, 0.353433, -0.401484],
    [1.48537, 0.235906, -0.404207], [1.9757, 1.07353, -0.412442], [-0.748518, -1.28778, -0.401264],
    [0.601768, -0.474765, -0.404201], [0.71155, 0.11062, -0.399455], [1.07638, 0.244342, -0.403565],
    [-1.57822, 1.01912, -0.297931], [-2.48596, 2.42112, -0.27207],
];
#[cfg(test)]
const TEST_WOOD11_XPLATE_VERTS: &[[f32; 3]] = &[
    [0.189369, -0.080478, -0.765088], [0.4789, -0.407121, -0.535452], [0.157999, -0.049164, 0.311745],
    [0.430406, -0.356318, 0.490111], [0.589652, -0.533242, 0.013175], [0.340958, -0.252887, -0.136233],
    [0.030751, 0.096893, -0.340438], [-0.30085, 0.470705, -0.53856], [-0.459063, 0.646761, -0.126108],
    [-0.160131, 0.309564, 0.099405], [-0.351832, 0.523108, 0.549907], [-0.047749, 0.180163, 0.765088],
    [-0.219512, 0.107444, 0.131169], [0.123346, -0.22773, -0.644219], [-0.389588, 0.344822, 0.503807],
    [-0.023226, 0.152831, 0.711055], [-0.108986, 0.032782, -0.272962], [-0.250021, 0.189914, 0.052019],
    [-0.482941, 0.452791, -0.154719], [-0.370445, 0.327629, -0.452553], [0.291317, -0.420469, 0.405603],
    [0.400891, -0.542241, 0.084565],
];
#[cfg(test)]
const TEST_WOOD11_STRAP_VERTS: &[[f32; 3]] = &[
    [-0.608711, 0.577538, -0.731599], [-0.064608, 0.14474, -0.774122], [-0.552741, 0.533019, 0.774122],
    [-0.008639, 0.10022, 0.731599], [-0.629626, 0.407478, -0.658244], [-0.176451, 0.047007, 0.587288],
    [-0.222686, 0.083784, -0.68052], [-0.585458, 0.372346, 0.662125], [0.35339, -0.208192, -0.530019],
    [0.596378, -0.401473, -0.51017], [0.257539, -0.131949, 0.425293], [0.689707, -0.475711, 0.507003],
    [0.326103, -0.33466, -0.458305], [0.576492, -0.533828, 0.378768], [0.245027, -0.270169, 0.350628],
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn mk_vert(p: [f32; 3]) -> Vertex {
        Vertex {
            position: p,
            color: [0.90, 0.86, 0.82, 1.0],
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
            assert!(n.is_finite(), "{label}: non-finite normal");
            assert!((n.length() - 1.0).abs() < 1e-3, "{label}: non-unit normal {}", n.length());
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
            let cx = p1[1] * p2[2] - p1[2] * p2[1];
            let cy = p1[2] * p2[0] - p1[0] * p2[2];
            let cz = p1[0] * p2[1] - p1[1] * p2[0];
            vol6 += p0[0] * cx + p0[1] * cy + p0[2] * cz;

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
    fn texture_matcher_accepts_all_breakdoor_variants_and_rejects_others() {
        for ok in [
            "objets/obj_breakable.gf",
            "OBJETS\\OBJ_BREAKABLE.GF",
            "world/objets/obj_breakable.tga",
            "objets/obj_breakable_notrans.gf",
            "objets/obj_breakable_notrans.tga",
            "tower/tow_breakable.gf",
            "tower/tow_breakable.tga",
            "knagrott/kna_dbreakable.gf",
            "knagrott/kna_dbreakable.tga",
        ] {
            assert!(is_breakable_door_texture(ok), "expected match for {ok}");
        }
        for bad in [
            "knagrott/kna_breakable.gf",
            "templeptz/ptzblue_wallbreak.gf",
            "sfx/reflet_chrome01.gf",
            "sfx/bronze.gf",
            "objets/obj_breakable_extra.gf",
            "",
        ] {
            assert!(!is_breakable_door_texture(bad), "unexpected match for {bad}");
        }
    }

    #[test]
    fn all_seven_objs_meet_budget_manifold_vol6_and_unit_normals() {
        let kit = parsed_kit_meshes();
        let budgets = [
            (KitPiece::Intact, "intact", 650usize, 950usize),
            (KitPiece::Stump, "stump", 320, 520),
            (KitPiece::Rubble, "rubble", 280, 450),
            (KitPiece::XPlate, "xplate", 220, 360),
            (KitPiece::Strap, "strap", 140, 260),
            (KitPiece::Bolt, "bolt", 80, 160),
            (KitPiece::Frame, "frame", 340, 540),
        ];

        for (piece, name, lo_t, hi_t) in budgets {
            let mesh = kit.get(piece);
            let n_tris = mesh.tris.len();
            assert!(
                (lo_t..=hi_t).contains(&n_tris),
                "{name}: tri count {n_tris} outside [{lo_t}..={hi_t}]"
            );

            // Check unit normals & finite [0..1] UVs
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

            // Welded manifold + signed volume + flipped check
            let mut qmap: HashMap<[i64; 3], usize> = HashMap::new();
            let mut v_canon = Vec::with_capacity(mesh.positions.len());
            let mut ctr = [0.0f64; 3];
            for &p in &mesh.positions {
                assert!(p.is_finite(), "{name}: non-finite pos");
                ctr[0] += p.x as f64;
                ctr[1] += p.y as f64;
                ctr[2] += p.z as f64;
                let key = [
                    (p.x as f64 * 1e4).round() as i64,
                    (p.y as f64 * 1e4).round() as i64,
                    (p.z as f64 * 1e4).round() as i64,
                ];
                let next_id = qmap.len();
                let id = *qmap.entry(key).or_insert(next_id);
                v_canon.push(id);
            }
            let inv = 1.0 / (mesh.positions.len() as f64);
            ctr[0] *= inv;
            ctr[1] *= inv;
            ctr[2] *= inv;

            let mut vol6_c = 0.0f64;
            let mut vol6_0 = 0.0f64;
            let mut flipped = 0usize;
            let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
            for &tri in &mesh.tris {
                let p = [
                    mesh.positions[tri[0].0],
                    mesh.positions[tri[1].0],
                    mesh.positions[tri[2].0],
                ];
                let d0 = [p[0].x as f64, p[0].y as f64, p[0].z as f64];
                let d1 = [p[1].x as f64, p[1].y as f64, p[1].z as f64];
                let d2 = [p[2].x as f64, p[2].y as f64, p[2].z as f64];
                vol6_0 += d0[0] * (d1[1] * d2[2] - d1[2] * d2[1])
                    + d0[1] * (d1[2] * d2[0] - d1[0] * d2[2])
                    + d0[2] * (d1[0] * d2[1] - d1[1] * d2[0]);

                let c0 = [d0[0] - ctr[0], d0[1] - ctr[1], d0[2] - ctr[2]];
                let c1 = [d1[0] - ctr[0], d1[1] - ctr[1], d1[2] - ctr[2]];
                let c2 = [d2[0] - ctr[0], d2[1] - ctr[1], d2[2] - ctr[2]];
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
            assert!(vol6_c > 0.0 && vol6_0 > 0.0, "{name}: vol6_c={vol6_c} vol6_0={vol6_0}");
            assert_eq!(flipped, 0, "{name}: flipped={flipped}");
            assert_eq!(open_e, 0, "{name}: open_edges={open_e}");
            assert_eq!(nm_e, 0, "{name}: non_manifold_edges={nm_e}");
        }
    }

    #[test]
    fn affine_fit_round_trip_identity_transformed_and_mirrored() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, 1.17, -0.14, 0.08);
        let scale = Vec3::new(1.35, 0.82, 1.18);
        let trans = Vec3::new(42.5, -18.3, 7.1);
        let mirror = Vec3::new(-1.12, 0.94, 1.05);

        for piece in KitPiece::ALL {
            let (tv, tt) = piece.template();

            // 1. Identity round-trip
            let id_dst = expand_template(tv, tt, |p| p, false);
            let (mp, fit) = match_kit_piece(&id_dst).expect("identity fit");
            assert_eq!(mp, piece);
            assert!(fit.norm_rms < 1e-5, "{piece:?} id rms={}", fit.norm_rms);
            assert!((fit.det - 1.0).abs() < 1e-4, "{piece:?} id det={}", fit.det);
            let out_id = build_transformed_vertices(mp, &fit, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("identity", &out_id);
            assert!(vol6 > 0.0 && flipped == 0, "{piece:?} id vol6={vol6} flipped={flipped}");

            // 2. Arbitrary rotated + non-uniformly scaled + translated round-trip
            let xf_dst = expand_template(tv, tt, |p| rot * (p * scale) + trans, false);
            let (mp2, fit2) = match_kit_piece(&xf_dst).expect("transformed fit");
            assert_eq!(mp2, piece);
            assert!(fit2.norm_rms < 1e-4, "{piece:?} xf rms={}", fit2.norm_rms);
            let expected_det = (scale.x * scale.y * scale.z) as f64;
            assert!(
                (fit2.det - expected_det).abs() < 1e-3,
                "{piece:?} xf det={} expected={expected_det}",
                fit2.det
            );
            let out_xf = build_transformed_vertices(mp2, &fit2, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("xformed", &out_xf);
            assert!(vol6 > 0.0 && flipped == 0, "{piece:?} xf vol6={vol6} flipped={flipped}");

            // 3. Mirrored transform — both direct order AND level.rs's [0, 2, 1] corner swap!
            for swap_12 in [false, true] {
                let mir_dst = expand_template(tv, tt, |p| rot * (p * mirror) + trans, swap_12);
                let (mp3, fit3) = match_kit_piece(&mir_dst).expect("mirrored fit");
                assert_eq!(mp3, piece);
                assert!(fit3.norm_rms < 1e-4, "{piece:?} mir(swap={swap_12}) rms={}", fit3.norm_rms);
                assert!(fit3.det < 0.0, "{piece:?} mir(swap={swap_12}) expected det < 0, got {}", fit3.det);
                let out_mir = build_transformed_vertices(mp3, &fit3, [1.0; 4]);
                let (vol6, flipped) = audit_verts_mesh("mirrored", &out_mir);
                assert!(
                    vol6 > 0.0 && flipped == 0,
                    "{piece:?} mir(swap={swap_12}) vol6={vol6} flipped={flipped}"
                );
            }
        }
    }

    #[test]
    fn cross_level_moor60_to_wood11_live_fit_precision() {
        let cases: &[(KitPiece, &[[f32; 3]], f64)] = &[
            (KitPiece::Intact, TEST_WOOD11_INTACT_VERTS, 1e-4),
            (KitPiece::Stump, TEST_WOOD11_STUMP_VERTS, 1e-4),
            (KitPiece::Rubble, TEST_WOOD11_RUBBLE_VERTS, 0.04),
            (KitPiece::XPlate, TEST_WOOD11_XPLATE_VERTS, 1e-4),
            (KitPiece::Strap, TEST_WOOD11_STRAP_VERTS, 1e-4),
        ];
        for &(piece, w11_verts, max_rms) in cases {
            let (_, tmpl_tris) = piece.template();
            let dst = expand_template(w11_verts, tmpl_tris, |p| p, false);
            let (matched, fit) = match_kit_piece(&dst).expect("wood_11 cross-level fit");
            assert_eq!(matched, piece);
            assert!(
                fit.norm_rms < max_rms,
                "{piece:?}: wood_11 norm_rms={} >= {max_rms}",
                fit.norm_rms
            );
            assert!(fit.det > 0.5, "{piece:?}: wood_11 det={}", fit.det);
            let out = build_transformed_vertices(matched, &fit, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("wood_11", &out);
            assert!(vol6 > 0.0 && flipped == 0);
        }
    }

    #[test]
    fn rejects_non_kit_and_degenerate_meshes() {
        // 1. Wrong triangle count (e.g. 40 tris = 120 corners)
        let wrong_cnt: Vec<Vertex> = (0..120)
            .map(|i| mk_vert([i as f32, (i * 3 % 11) as f32, (i * 7 % 13) as f32]))
            .collect();
        assert!(match_kit_piece(&wrong_cnt).is_none());

        // 2. Unrelated geometry that happens to share intact's 115*3 = 345 corners
        let unrelated: Vec<Vertex> = (0..345)
            .map(|i| {
                let a = i as f32 * 0.71;
                mk_vert([(a * 1.7).sin() * 5.0, (a * 2.3).cos() * 4.0, (a * 3.1).sin() * 3.0])
            })
            .collect();
        assert!(match_kit_piece(&unrelated).is_none());

        // 3. Collapsed planar mesh (zero volume, det == 0)
        let (_, tt) = KitPiece::XPlate.template();
        let flat = expand_template(TMPL_XPLATE_VERTS, tt, |p| Vec3::new(0.0, p.y, p.z), false);
        assert!(match_kit_piece(&flat).is_none());
    }

    #[test]
    fn shared_pbr_atlas_channels_valid_and_non_emissive() {
        prewarm();
        let atlas = baked_atlas_textures();
        assert!(!atlas.albedo_emissive_mips.is_empty());
        assert!(!atlas.normal_pbr_mips.is_empty());
        let expected_bytes = (ATLAS_SIZE * ATLAS_SIZE * 4) as usize;
        let alb = &atlas.albedo_emissive_mips[0];
        let pbr = &atlas.normal_pbr_mips[0];
        assert_eq!(alb.len(), expected_bytes);
        assert_eq!(pbr.len(), expected_bytes);

        let mut alb_max_a = 0u8;
        let mut alb_luma_lo = 255u8;
        let mut alb_luma_hi = 0u8;
        for px in alb.chunks_exact(4) {
            alb_max_a = alb_max_a.max(px[3]);
            let luma = ((px[0] as u16 + px[1] as u16 + px[2] as u16) / 3) as u8;
            alb_luma_lo = alb_luma_lo.min(luma);
            alb_luma_hi = alb_luma_hi.max(luma);
        }
        assert_eq!(alb_max_a, 0, "breakable door atlas must be strictly non-emissive (albedo.a == 0)");
        assert!(alb_luma_hi - alb_luma_lo >= 60, "albedo contrast too flat: {alb_luma_lo}..{alb_luma_hi}");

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
        assert!(nx_hi - nx_lo >= 80, "normal X range too flat: {nx_lo}..{nx_hi}");
        assert!(ny_hi - ny_lo >= 80, "normal Y range too flat: {ny_lo}..{ny_hi}");
        assert!(m_lo <= 15 && m_hi >= 235, "metallic range missing wood/steel contrast: {m_lo}..{m_hi}");
        assert!(r_lo <= 72 && r_hi >= 170, "roughness range missing steel/wood contrast: {r_lo}..{r_hi}");
    }

    #[test]
    fn live_levels_moor60_and_wood11_relative_door_layout() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let dump = std::env::var_os("DUMP_DOOR_LAYOUT").is_some();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };

        for lvl_name in ["moor_60", "wood_11"] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());

            let mut matched = Vec::new();
            for (di, d) in scene.draws.iter().enumerate() {
                let mat = &scene.materials[d.material];
                let is_door = mat.layers.iter().any(|l| {
                    scene.textures.get(l.texture).is_some_and(|t| is_breakable_door_texture(&t.path))
                });
                if !is_door {
                    continue;
                }
                let verts = &scene.vertices[d.vertices.start as usize..d.vertices.end as usize];
                if let Some((piece, fit)) = match_kit_piece(verts) {
                    let ctr = (Vec3::from(d.lo) + Vec3::from(d.hi)) * 0.5;
                    matched.push((di, piece, fit, ctr, d.initially_hidden));
                }
            }
            assert!(
                matched.iter().any(|m| m.1 == KitPiece::Intact),
                "{lvl_name}: expected at least one matched Intact door"
            );
            if dump {
                eprintln!("=== LIVE LAYOUT {lvl_name} ({} matched draws) ===", matched.len());
                // Find first visible intact door
                if let Some(hero) = matched.iter().find(|m| m.1 == KitPiece::Intact && !m.4) {
                    let hmat = glam::DMat4::from_cols(
                        glam::DVec4::new(hero.2.a[0][0], hero.2.a[1][0], hero.2.a[2][0], 0.0),
                        glam::DVec4::new(hero.2.a[0][1], hero.2.a[1][1], hero.2.a[2][1], 0.0),
                        glam::DVec4::new(hero.2.a[0][2], hero.2.a[1][2], hero.2.a[2][2], 0.0),
                        glam::DVec4::new(hero.2.t[0], hero.2.t[1], hero.2.t[2], 1.0),
                    );
                    let hinv = hmat.inverse();
                    for (di, piece, fit, ctr, hid) in &matched {
                        if (*ctr - hero.3).length() > 14.0 {
                            continue;
                        }
                        let pmat = glam::DMat4::from_cols(
                            glam::DVec4::new(fit.a[0][0], fit.a[1][0], fit.a[2][0], 0.0),
                            glam::DVec4::new(fit.a[0][1], fit.a[1][1], fit.a[2][1], 0.0),
                            glam::DVec4::new(fit.a[0][2], fit.a[1][2], fit.a[2][2], 0.0),
                            glam::DVec4::new(fit.t[0], fit.t[1], fit.t[2], 1.0),
                        );
                        let rel = hinv * pmat;
                        let (tv, _) = piece.template();
                        let mut rlo = [f64::INFINITY; 3];
                        let mut rhi = [f64::NEG_INFINITY; 3];
                        for &p in tv {
                            let rp = rel.transform_point3(glam::DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64));
                            for k in 0..3 {
                                rlo[k] = rlo[k].min(rp[k]);
                                rhi[k] = rhi[k].max(rp[k]);
                            }
                        }
                        let c0 = rel.x_axis;
                        let c1 = rel.y_axis;
                        let c2 = rel.z_axis;
                        let c3 = rel.w_axis;
                        eprintln!(
                            "  draw={di:4} {piece:?} hid={hid} det={:.3} | rel_box lo=({:.3},{:.3},{:.3}) hi=({:.3},{:.3},{:.3})",
                            fit.det, rlo[0], rlo[1], rlo[2], rhi[0], rhi[1], rhi[2]
                        );
                        eprintln!(
                            "    M_rel = [[{:.5},{:.5},{:.5},{:.5}], [{:.5},{:.5},{:.5},{:.5}], [{:.5},{:.5},{:.5},{:.5}], [0,0,0,1]]",
                            c0.x, c1.x, c2.x, c3.x,
                            c0.y, c1.y, c2.y, c3.y,
                            c0.z, c1.z, c2.z, c3.z,
                        );
                    }
                }
            }
        }
    }
}
