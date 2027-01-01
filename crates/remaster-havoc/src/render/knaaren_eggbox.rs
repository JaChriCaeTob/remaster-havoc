//! High-fidelity Cycles-baked **Knaaren `"21°C"` Egg Vending Machine & Glowing Egg Pods Kit**
//! (`knaaren_eggbox`): upgrades **100% (11/11 draws)** across `Knaar_10` and `Knaar_45` referencing:
//! - `knagrott/kna_eggbox.gf` (5 draws: 3× `350t` carved turquoise-slate egg vending monoliths +
//!   2× `8t` carved sandstone down-arrow dispenser flaps — `0.00000` RMS exact `3×4` affine fit!)
//! - `knagrott/kna_egg.gf`    (6 draws: 3× `60t` standalone single Knaaren eggs + 3× `360t`
//!   7-egg display-window stacks — `0.00000` RMS exact `3×4` affine fit!)
//!
//! ### Dedicated 1024×1024 Cycles OptiX PBR Atlas (`knaaren_eggbox_{albedo,pbr}.png`)
//! - Carved weathered turquoise-slate Knaaren stone shrine with beveled tribal glyphs & warm sandy
//!   ochre chipped stone edges (`albedo.a == 0` strictly!).
//! - 5 sculpted curved fluted 3D ivory bone fangs framing the egg display window (`albedo.a == 0`).
//! - Hammered oxidized Knaaren bronze trim brackets & chute lintel (`albedo.a == 0`).
//! - Crisp carved sandstone **`"21°C"` cracked-egg temperature sign** & olive down-arrow flap
//!   matching `tex_knagrott_kna_eggbox.png` (`albedo.a == 0`).
//! - Smooth organic speckled emerald-jade & olive Knaaren eggs with delicate internal warm-emerald
//!   bioluminescent subsurface vein glow (`albedo.a > 0` ONLY on egg veins!).
//! - Includes `initially_hidden` SPO draws (e.g. dispensed eggs / flaps) and toggles atomically back
//!   to authentic 2003 meshes whenever Classic 2003 (`F1`) or Original Models (`M`) is off.

use std::sync::OnceLock;

use glam::Vec3;
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const EGGBOX_BODY_OBJ: &str = include_str!("../../assets/knaaren_eggbox_body.obj");
const EGGBOX_FLAP_OBJ: &str = include_str!("../../assets/knaaren_eggbox_flap.obj");
const EGG_SINGLE_OBJ: &str = include_str!("../../assets/knaaren_egg_single.obj");
const EGG_STACK7_OBJ: &str = include_str!("../../assets/knaaren_egg_stack7.obj");

const ALBEDO_PNG: &[u8] = include_bytes!("../../assets/knaaren_eggbox_albedo.png");
const PBR_PNG: &[u8] = include_bytes!("../../assets/knaaren_eggbox_pbr.png");

const ATLAS_SIZE: u32 = 1024;
const ALBEDO_TEX_PATH: &str = "procedural/knaaren_eggbox_albedo.gf";
const PBR_TEX_PATH: &str = "procedural/knaaren_eggbox_pbr.gf";

const MAX_NORMALIZED_RMS: f64 = 0.08;
const MIN_ABS_DET: f64 = 1e-4;

#[inline]
fn matches_tail(path: &str, tail: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    norm == tail || norm.ends_with(&format!("/{tail}"))
}

/// Identifies `knagrott/kna_eggbox.gf` / `.tga`.
pub(crate) fn is_knaaren_eggbox_texture(path: &str) -> bool {
    matches_tail(path, "knagrott/kna_eggbox.gf") || matches_tail(path, "knagrott/kna_eggbox.tga")
}

/// Identifies `knagrott/kna_egg.gf` / `.tga`.
pub(crate) fn is_knaaren_egg_texture(path: &str) -> bool {
    matches_tail(path, "knagrott/kna_egg.gf") || matches_tail(path, "knagrott/kna_egg.tga")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EggboxPiece {
    Body,
    Flap,
    EggSingle,
    EggStack7,
}

impl EggboxPiece {
    #[cfg(test)]
    const ALL: [EggboxPiece; 4] = [Self::Body, Self::Flap, Self::EggSingle, Self::EggStack7];

    fn from_kind_and_tris(is_egg: bool, n_tris: usize) -> Option<Self> {
        match (is_egg, n_tris) {
            (false, 350) => Some(Self::Body),
            (false, 8) => Some(Self::Flap),
            (true, 60) => Some(Self::EggSingle),
            (true, 360) => Some(Self::EggStack7),
            _ => None,
        }
    }

    fn template(self) -> (&'static [[f32; 3]], &'static [[u8; 3]]) {
        match self {
            Self::Body => (TMPL_EGGBOX_BODY_VERTS, TMPL_EGGBOX_BODY_TRIS),
            Self::Flap => (TMPL_EGGBOX_FLAP_VERTS, TMPL_EGGBOX_FLAP_TRIS),
            Self::EggSingle => (TMPL_EGG_SINGLE_VERTS, TMPL_EGG_SINGLE_TRIS),
            Self::EggStack7 => (TMPL_EGG_STACK7_VERTS, TMPL_EGG_STACK7_TRIS),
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
    let mut tris = Vec::with_capacity(1536);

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

struct ParsedEggboxMeshes {
    body: ParsedBakedObj,
    flap: ParsedBakedObj,
    egg_single: ParsedBakedObj,
    egg_stack7: ParsedBakedObj,
}

impl ParsedEggboxMeshes {
    fn get(&self, piece: EggboxPiece) -> &ParsedBakedObj {
        match piece {
            EggboxPiece::Body => &self.body,
            EggboxPiece::Flap => &self.flap,
            EggboxPiece::EggSingle => &self.egg_single,
            EggboxPiece::EggStack7 => &self.egg_stack7,
        }
    }
}

fn parsed_meshes() -> &'static ParsedEggboxMeshes {
    static CACHE: OnceLock<ParsedEggboxMeshes> = OnceLock::new();
    CACHE.get_or_init(|| ParsedEggboxMeshes {
        body: parse_obj(EGGBOX_BODY_OBJ),
        flap: parse_obj(EGGBOX_FLAP_OBJ),
        egg_single: parse_obj(EGG_SINGLE_OBJ),
        egg_stack7: parse_obj(EGG_STACK7_OBJ),
    })
}

struct BakedAtlas {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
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

fn baked_atlas() -> &'static BakedAtlas {
    static CACHE: OnceLock<BakedAtlas> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(ALBEDO_PNG, "knaaren_eggbox_albedo")])
            .expect("knaaren_eggbox albedo mips");
        let td1 = TextureData::from_images(vec![decode_rgba_png(PBR_PNG, "knaaren_eggbox_pbr")])
            .expect("knaaren_eggbox pbr mips");
        BakedAtlas {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-parses all 4 Knaaren egg vending machine & egg OBJs and decodes the 1024×1024
/// Cycles-baked PBR atlas off the render thread for zero load-time stutter.
pub(crate) fn prewarm() {
    let _ = parsed_meshes();
    let _ = baked_atlas();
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

fn match_piece(is_egg: bool, dst_verts: &[Vertex]) -> Option<(EggboxPiece, AffineFit)> {
    if dst_verts.len() % 3 != 0 {
        return None;
    }
    let piece = EggboxPiece::from_kind_and_tris(is_egg, dst_verts.len() / 3)?;
    let (tv, tt) = piece.template();
    let direct = fit_affine_with_order(tv, tt, dst_verts, false);
    if let Some(fit) = direct {
        if fit.norm_rms < 0.01 {
            return Some((piece, fit));
        }
    }
    let swapped = fit_affine_with_order(tv, tt, dst_verts, true);
    let best = match (direct, swapped) {
        (Some(a), Some(b)) => if a.norm_rms <= b.norm_rms { a } else { b },
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    Some((piece, best))
}

fn draw_vertex_color(dst_verts: &[Vertex]) -> [f32; 4] {
    if dst_verts.is_empty() {
        return [1.0; 4];
    }
    let mut sum = [0.0f64; 3];
    for v in dst_verts {
        sum[0] += v.color[0] as f64;
        sum[1] += v.color[1] as f64;
        sum[2] += v.color[2] as f64;
    }
    let inv = 1.0 / (dst_verts.len() as f64);
    [
        ((sum[0] * inv) as f32).clamp(0.78, 1.26),
        ((sum[1] * inv) as f32).clamp(0.78, 1.26),
        ((sum[2] * inv) as f32).clamp(0.78, 1.26),
        1.0,
    ]
}

fn build_transformed_vertices(piece: EggboxPiece, fit: &AffineFit, color: [f32; 4]) -> Vec<Vertex> {
    let mesh = parsed_meshes().get(piece);
    let mut out = Vec::with_capacity(mesh.tris.len() * 3);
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
    out
}

fn get_or_register_eggbox_material(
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

    let tex0 = if let Some(slot) = scene.textures.iter().position(|t| t.path == ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_atlas();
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

    let tex1 = if let Some(slot) = scene.textures.iter().position(|t| t.path == PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_atlas();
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
        // Gentle bioluminescent vein glow on Knaaren eggs (`albedo.a > 0`), strictly zero glow on
        // the carved turquoise stone monolith, ivory fangs, bronze trim & "21°C" sign (`albedo.a == 0`).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 1.35,
            normal_strength: 1.25,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Summary statistics for Wave 4 Knaaren egg vending machine upgrades (used in verification tests).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EggboxUpgradeStats {
    pub bodies: usize,
    pub flaps: usize,
    pub single_eggs: usize,
    pub egg_stacks: usize,
}

/// Upgrades all static & SPO Knaaren `"21°C"` Egg Vending Machines (`kna_eggbox.gf`) and
/// Glowing Knaaren Eggs (`kna_egg.gf`) across `Knaar_10` and `Knaar_45` (including `initially_hidden`
/// dispensed eggs/flaps!).
pub(crate) fn upgrade_knaaren_eggboxes(scene: &mut LevelSceneData) {
    let _ = upgrade_knaaren_eggboxes_with_stats(scene);
}

pub(crate) fn upgrade_knaaren_eggboxes_with_stats(scene: &mut LevelSceneData) -> EggboxUpgradeStats {
    let mut stats = EggboxUpgradeStats::default();
    let orig_draw_count = scene.draws.len();

    let mut targets: Vec<(usize, bool)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        // Deliberately include `d.initially_hidden` so dispensed eggs & hidden flaps upgrade cleanly!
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
        let kind = mat.layers.first().and_then(|l| scene.textures.get(l.texture)).and_then(|t| {
            if is_knaaren_eggbox_texture(&t.path) {
                Some(false)
            } else if is_knaaren_egg_texture(&t.path) {
                Some(true)
            } else {
                None
            }
        });
        if let Some(is_egg) = kind {
            targets.push((di, is_egg));
        }
    }

    if targets.is_empty() {
        return stats;
    }

    let mut added_modern_tris = 0usize;
    for (di, is_egg) in targets {
        let orig_range = scene.draws[di].vertices.clone();
        let start = orig_range.start as usize;
        let end = orig_range.end as usize;
        if end < start + 3 || end > scene.vertices.len() {
            continue;
        }
        let Some((piece, fit)) = match_piece(is_egg, &scene.vertices[start..end]) else {
            continue;
        };
        let color = draw_vertex_color(&scene.vertices[start..end]);
        let generated = build_transformed_vertices(piece, &fit, color);
        if generated.is_empty() {
            continue;
        }

        let sector_fog = scene.materials[scene.draws[di].material].sector_fog;
        let mat_slot = get_or_register_eggbox_material(scene, sector_fog);
        let mod_start = scene.vertices.len() as u32;
        added_modern_tris += generated.len() / 3;
        scene.vertices.extend_from_slice(&generated);
        let mod_end = scene.vertices.len() as u32;

        let draw = &mut scene.draws[di];
        draw.modern_vertices = Some(mod_start..mod_end);
        draw.modern_material = Some(mat_slot);

        match piece {
            EggboxPiece::Body => stats.bodies += 1,
            EggboxPiece::Flap => stats.flaps += 1,
            EggboxPiece::EggSingle => stats.single_eggs += 1,
            EggboxPiece::EggStack7 => stats.egg_stacks += 1,
        }
    }

    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
    stats
}

// =============================================================================
// Canonical 2003 Vertex & Triangle Templates (Appended Below)
// =============================================================================
const TMPL_EGGBOX_BODY_VERTS: &[[f32; 3]] = &[
    [-1.089462, 1.669113, 0.753036], [-0.962997, 1.569901, -0.459366], [-0.961914, 1.312637, -0.449295],
    [-1.343979, 2.039627, 4.139069], [-1.148270, 1.535675, 3.855026], [-1.157867, -1.228470, -2.216599],
    [-1.074341, -1.655685, -2.286758], [-0.725189, -1.779572, -0.997406], [-1.597763, 0.591080, -4.491470],
    [-1.220535, 0.543091, -2.675323], [-1.725372, 1.916367, -4.491470], [-0.470795, 0.606140, -4.491699],
    [-0.405334, 0.541626, -2.789062], [-0.264893, -0.968750, -2.658676], [-1.063873, -1.127167, -2.542725],
    [-0.322342, -0.998215, -4.491699], [-1.431793, -1.195343, -4.491470], [-1.336624, -2.183609, -4.491470],
    [-0.980331, -1.849289, -2.562790], [-0.567230, -1.542374, -0.659103], [-0.992676, -2.044098, 4.491699],
    [-0.845978, -1.796417, 2.147263], [-0.871948, -1.519730, 4.006180], [-0.634384, -1.784775, -0.520126],
    [1.703735, -1.440933, -1.039932], [1.359573, 2.183609, 4.121735], [1.404236, 1.724777, 0.753036],
    [1.397522, 1.793915, -2.800278], [1.396713, 1.799042, -4.491455], [1.705093, -1.457169, 2.212097],
    [1.717514, -1.590088, -4.491455], [1.725372, -1.676147, 4.491699], [1.443130, 1.408539, -0.362961],
    [1.421844, 1.630402, 3.751755], [-0.180588, 1.366989, -0.421173], [0.082336, -1.459106, -0.631119],
    [1.683350, -1.133499, 3.898117], [1.408112, 1.684647, -0.961945], [-1.049301, 1.565231, -0.904099],
    [1.701065, -1.414200, -2.647308], [-1.359512, 1.401810, -2.381424], [-1.026077, -1.165421, -2.363373],
    [-1.325729, 1.659592, -2.716721], [1.688492, -1.183365, -0.572754], [-0.959579, -1.739014, -2.420364],
    [-1.277573, 1.498871, -2.550171], [-1.191437, 0.587845, -2.491379], [-0.586639, 1.499039, -0.542969],
    [-0.739517, 1.213791, 0.152512], [-0.567856, 1.303864, 0.163879], [-0.827209, 1.371231, -0.547516],
    [-0.797165, 1.028671, 0.126587], [-0.906906, 1.110916, -0.558487], [-0.706390, 0.856796, 0.109131],
    [-0.779007, 0.870590, -0.569473], [-0.519348, 0.800095, 0.102463], [-0.518463, 0.791031, -0.574020],
    [-0.346558, 0.891449, 0.109116], [-0.277893, 0.918839, -0.569473], [-0.290253, 1.077469, 0.126556],
    [-0.198212, 1.179153, -0.558487], [-0.382156, 1.248215, 0.152496], [-0.326096, 1.419479, -0.547516],
    [-0.669449, 1.027115, 1.038986], [-0.547394, 1.091415, 1.045837], [-0.710327, 0.895935, 1.022415],
    [-0.645676, 0.774338, 1.005768], [-0.512985, 0.733994, 0.998856], [-0.390427, 0.798904, 1.005768],
    [-0.350159, 0.930618, 1.022415], [-0.415329, 1.051590, 1.038986], [-0.615540, 0.839554, 1.859894],
    [-0.527557, 0.885452, 1.867172], [-0.644943, 0.746262, 1.842331], [-0.598419, 0.660110, 1.824783],
    [-0.503128, 0.631729, 1.817535], [-0.415009, 0.677780, 1.824783], [-0.385773, 0.771210, 1.842331],
    [-0.432434, 0.857193, 1.859894], [-0.546600, 0.617050, 2.780624], [-0.503876, 0.639587, 2.784622],
    [-0.561081, 0.571945, 2.770172], [-0.538239, 0.530426, 2.760269], [-0.492035, 0.516647, 2.755722],
    [-0.449310, 0.538986, 2.760269], [-0.434814, 0.584106, 2.770172], [-0.457642, 0.625610, 2.780624],
    [-0.488846, 0.483429, 3.166931], [-0.377731, -0.670670, -0.614670], [-0.442825, -0.954269, 0.117691],
    [-0.354828, -0.908432, 0.125305], [-0.499756, -0.735214, -0.619232], [-0.472229, -1.047409, 0.099350],
    [-0.540588, -0.867004, -0.630280], [-0.425720, -1.133377, 0.081024], [-0.475876, -0.989212, -0.641357],
    [-0.330444, -1.161728, 0.073441], [-0.343155, -1.029800, -0.645950], [-0.242310, -1.115723, 0.081024],
    [-0.220612, -0.964630, -0.641357], [-0.213058, -1.022446, 0.099350], [-0.180405, -0.832321, -0.630280],
    [-0.259705, -0.936630, 0.117691], [-0.245636, -0.710739, -0.619232], [-0.402435, -1.132126, 0.700714],
    [-0.336517, -1.098557, 0.709793], [-0.424576, -1.199997, 0.678726], [-0.389923, -1.262390, 0.656799],
    [-0.318771, -1.282761, 0.647675], [-0.252838, -1.249191, 0.656799], [-0.230713, -1.181320, 0.678726],
    [-0.265411, -1.118927, 0.700714], [-0.362106, -1.299057, 1.138412], [-0.319336, -1.276932, 1.143997],
    [-0.376678, -1.343094, 1.124207], [-0.353943, -1.383591, 1.110550], [-0.307785, -1.396896, 1.104446],
    [-0.265015, -1.375015, 1.110550], [-0.250427, -1.330933, 1.124207], [-0.273132, -1.290497, 1.138412],
    [-0.301163, -1.465652, 1.511185], [-0.446899, -1.382080, 4.051987], [-0.667725, -1.098587, 3.241821],
    [-0.468353, -1.159149, 3.241043], [-0.761414, -1.287857, 4.044464], [-0.767380, -0.914688, 3.241638],
    [-0.916229, -0.999374, 4.028442], [-0.706390, -0.715530, 3.233795], [-0.820908, -0.685425, 4.010727],
    [-0.520523, -0.617386, 3.228912], [-0.528839, -0.531113, 4.004318], [-0.319351, -0.678268, 3.233795],
    [-0.212692, -0.626862, 4.010727], [-0.221481, -0.862122, 3.241653], [-0.059219, -0.916855, 4.028442],
    [-0.284210, -1.061661, 3.241837], [-0.156128, -1.229568, 4.044464], [-0.609283, -0.992401, 2.475479],
    [-0.480637, -1.031586, 2.474258], [-0.672440, -0.873947, 2.478378], [-0.633087, -0.745605, 2.481293],
    [-0.514252, -0.682541, 2.482498], [-0.385559, -0.721771, 2.481293], [-0.322433, -0.840256, 2.478378],
    [-0.361832, -0.968582, 2.475479], [-0.585449, -0.927643, 1.993347], [-0.487762, -0.957458, 1.991562],
    [-0.633453, -0.837585, 1.997742], [-0.603577, -0.739975, 2.002075], [-0.513321, -0.692001, 2.003906],
    [-0.415588, -0.721863, 2.002075], [-0.367630, -0.811996, 1.997742], [-0.397568, -0.909561, 1.993347],
    [-0.557251, -0.873032, 1.700089], [-0.494003, -0.892685, 1.699203], [-0.588593, -0.814804, 1.702957],
    [-0.568924, -0.751663, 1.705399], [-0.510590, -0.720444, 1.706741], [-0.447357, -0.739960, 1.705399],
    [-0.416000, -0.798172, 1.702957], [-0.435669, -0.861328, 1.700089], [-0.506195, -0.766037, 1.364288],
    [-0.413620, 0.401825, -0.601486], [-0.525101, 0.084595, 0.176544], [-0.389984, 0.156357, 0.180435],
    [-0.656494, 0.277512, -0.600952], [-0.569824, -0.061325, 0.167099], [-0.741653, 0.018768, -0.603333],
    [-0.498016, -0.195999, 0.157700], [-0.614639, -0.225052, -0.601471], [-0.351761, -0.240616, 0.153763],
    [-0.345322, -0.307510, -0.602036], [-0.216705, -0.168900, 0.157700], [-0.096695, -0.175186, -0.601471],
    [-0.171906, -0.023010, 0.167099], [-0.018539, 0.088394, -0.603333], [-0.243652, 0.111694, 0.176544],
    [-0.151505, 0.326126, -0.600952], [-0.469864, 0.001465, 0.620499], [-0.379715, 0.049835, 0.622482],
    [-0.500244, -0.095947, 0.614624], [-0.451828, -0.185852, 0.609421], [-0.354111, -0.216064, 0.606750],
    [-0.263962, -0.167770, 0.609421], [-0.233582, -0.070267, 0.614624], [-0.281998, 0.019547, 0.620499],
    [-0.360519, -0.149475, 1.132294], [-0.663254, 0.865005, 3.910751], [-0.768066, 0.968948, 3.187820],
    [-0.670395, 0.939133, 3.186020], [-0.791901, 0.904190, 3.911957], [-0.816086, 1.059006, 3.192200],
    [-0.855057, 1.022629, 3.914871], [-0.786209, 1.156631, 3.196548], [-0.815704, 1.151001, 3.917786],
    [-0.695953, 1.204590, 3.198364], [-0.696869, 1.214050, 3.918991], [-0.598206, 1.174728, 3.196548],
    [-0.568176, 1.174835, 3.917786], [-0.550247, 1.084610, 3.192200], [-0.505051, 1.056335, 3.914871],
    [-0.580200, 0.987045, 3.187820], [-0.544449, 0.928024, 3.911957], [-0.739868, 1.023560, 2.894547],
    [-0.676620, 1.003906, 2.893661], [-0.771210, 1.081802, 2.897430], [-0.751556, 1.144913, 2.899857],
    [-0.693207, 1.176163, 2.901199], [-0.629974, 1.156631, 2.899857], [-0.598633, 1.098419, 2.897430],
    [-0.618286, 1.035263, 2.894547], [-0.688812, 1.130554, 2.558746],
];
const TMPL_EGGBOX_BODY_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [3, 0, 4], [2, 4, 0], [5, 6, 7], [8, 9, 10], [9, 8, 11], [12, 13, 14], [14, 9, 12],
    [13, 15, 16], [16, 14, 13], [17, 18, 16], [16, 18, 14], [11, 12, 9], [19, 2, 7], [3, 4, 20], [21, 20, 22],
    [19, 21, 22], [22, 20, 4], [23, 24, 21], [23, 7, 24], [25, 26, 0], [0, 3, 25], [27, 28, 10], [1, 0, 26],
    [24, 29, 21], [18, 17, 30], [31, 25, 3], [3, 20, 31], [29, 31, 20], [20, 21, 29], [32, 33, 4], [4, 2, 34],
    [35, 34, 2], [2, 19, 35], [36, 35, 19], [19, 22, 36], [33, 36, 22], [22, 4, 33], [23, 21, 19], [37, 1, 26],
    [37, 38, 1], [39, 18, 30], [5, 40, 41], [37, 42, 38], [42, 10, 9], [18, 39, 7], [39, 24, 7], [42, 37, 27],
    [42, 27, 10], [4, 34, 32], [36, 43, 35], [14, 18, 44], [18, 7, 44], [42, 45, 38], [45, 42, 9], [14, 41, 9],
    [14, 44, 41], [45, 9, 46], [41, 46, 9], [1, 38, 2], [2, 38, 7], [7, 23, 19], [47, 48, 49], [47, 50, 48],
    [50, 51, 48], [50, 52, 51], [52, 53, 51], [52, 54, 53], [54, 55, 53], [54, 56, 55], [56, 57, 55], [56, 58, 57],
    [58, 59, 57], [58, 60, 59], [60, 61, 59], [60, 62, 61], [62, 49, 61], [62, 47, 49], [49, 63, 64], [49, 48, 63],
    [48, 65, 63], [48, 51, 65], [51, 66, 65], [51, 53, 66], [53, 67, 66], [53, 55, 67], [55, 68, 67], [55, 57, 68],
    [57, 69, 68], [57, 59, 69], [59, 70, 69], [59, 61, 70], [61, 64, 70], [61, 49, 64], [64, 71, 72], [64, 63, 71],
    [63, 73, 71], [63, 65, 73], [65, 74, 73], [65, 66, 74], [66, 75, 74], [66, 67, 75], [67, 76, 75], [67, 68, 76],
    [68, 77, 76], [68, 69, 77], [69, 78, 77], [69, 70, 78], [70, 72, 78], [70, 64, 72], [72, 79, 80], [72, 71, 79],
    [71, 81, 79], [71, 73, 81], [73, 82, 81], [73, 74, 82], [74, 83, 82], [74, 75, 83], [75, 84, 83], [75, 76, 84],
    [76, 85, 84], [76, 77, 85], [77, 86, 85], [77, 78, 86], [78, 80, 86], [78, 72, 80], [87, 80, 79], [87, 79, 81],
    [87, 81, 82], [87, 82, 83], [87, 83, 84], [87, 84, 85], [87, 85, 86], [87, 86, 80], [88, 89, 90], [88, 91, 89],
    [91, 92, 89], [91, 93, 92], [93, 94, 92], [93, 95, 94], [95, 96, 94], [95, 97, 96], [97, 98, 96], [97, 99, 98],
    [99, 100, 98], [99, 101, 100], [101, 102, 100], [101, 103, 102], [103, 90, 102], [103, 88, 90], [90, 104, 105], [90, 89, 104],
    [89, 106, 104], [89, 92, 106], [92, 107, 106], [92, 94, 107], [94, 108, 107], [94, 96, 108], [96, 109, 108], [96, 98, 109],
    [98, 110, 109], [98, 100, 110], [100, 111, 110], [100, 102, 111], [102, 105, 111], [102, 90, 105], [105, 112, 113], [105, 104, 112],
    [104, 114, 112], [104, 106, 114], [106, 115, 114], [106, 107, 115], [107, 116, 115], [107, 108, 116], [108, 117, 116], [108, 109, 117],
    [109, 118, 117], [109, 110, 118], [110, 119, 118], [110, 111, 119], [111, 113, 119], [111, 105, 113], [120, 113, 112], [120, 112, 114],
    [120, 114, 115], [120, 115, 116], [120, 116, 117], [120, 117, 118], [120, 118, 119], [120, 119, 113], [121, 122, 123], [121, 124, 122],
    [124, 125, 122], [124, 126, 125], [126, 127, 125], [126, 128, 127], [128, 129, 127], [128, 130, 129], [130, 131, 129], [130, 132, 131],
    [132, 133, 131], [132, 134, 133], [134, 135, 133], [134, 136, 135], [136, 123, 135], [136, 121, 123], [123, 137, 138], [123, 122, 137],
    [122, 139, 137], [122, 125, 139], [125, 140, 139], [125, 127, 140], [127, 141, 140], [127, 129, 141], [129, 142, 141], [129, 131, 142],
    [131, 143, 142], [131, 133, 143], [133, 144, 143], [133, 135, 144], [135, 138, 144], [135, 123, 138], [138, 145, 146], [138, 137, 145],
    [137, 147, 145], [137, 139, 147], [139, 148, 147], [139, 140, 148], [140, 149, 148], [140, 141, 149], [141, 150, 149], [141, 142, 150],
    [142, 151, 150], [142, 143, 151], [143, 152, 151], [143, 144, 152], [144, 146, 152], [144, 138, 146], [146, 153, 154], [146, 145, 153],
    [145, 155, 153], [145, 147, 155], [147, 156, 155], [147, 148, 156], [148, 157, 156], [148, 149, 157], [149, 158, 157], [149, 150, 158],
    [150, 159, 158], [150, 151, 159], [151, 160, 159], [151, 152, 160], [152, 154, 160], [152, 146, 154], [161, 154, 153], [161, 153, 155],
    [161, 155, 156], [161, 156, 157], [161, 157, 158], [161, 158, 159], [161, 159, 160], [161, 160, 154], [162, 163, 164], [162, 165, 163],
    [165, 166, 163], [165, 167, 166], [167, 168, 166], [167, 169, 168], [169, 170, 168], [169, 171, 170], [171, 172, 170], [171, 173, 172],
    [173, 174, 172], [173, 175, 174], [175, 176, 174], [175, 177, 176], [177, 164, 176], [177, 162, 164], [164, 178, 179], [164, 163, 178],
    [163, 180, 178], [163, 166, 180], [166, 181, 180], [166, 168, 181], [168, 182, 181], [168, 170, 182], [170, 183, 182], [170, 172, 183],
    [172, 184, 183], [172, 174, 184], [174, 185, 184], [174, 176, 185], [176, 179, 185], [176, 164, 179], [186, 179, 178], [186, 178, 180],
    [186, 180, 181], [186, 181, 182], [186, 182, 183], [186, 183, 184], [186, 184, 185], [186, 185, 179], [187, 188, 189], [187, 190, 188],
    [190, 191, 188], [190, 192, 191], [192, 193, 191], [192, 194, 193], [194, 195, 193], [194, 196, 195], [196, 197, 195], [196, 198, 197],
    [198, 199, 197], [198, 200, 199], [200, 201, 199], [200, 202, 201], [202, 189, 201], [202, 187, 189], [189, 203, 204], [189, 188, 203],
    [188, 205, 203], [188, 191, 205], [191, 206, 205], [191, 193, 206], [193, 207, 206], [193, 195, 207], [195, 208, 207], [195, 197, 208],
    [197, 209, 208], [197, 199, 209], [199, 210, 209], [199, 201, 210], [201, 204, 210], [201, 189, 204], [211, 204, 203], [211, 203, 205],
    [211, 205, 206], [211, 206, 207], [211, 207, 208], [211, 208, 209], [211, 209, 210], [211, 210, 204], [41, 44, 6], [45, 40, 38],
    [6, 44, 7], [5, 7, 38], [45, 46, 40], [40, 46, 41], [40, 5, 38], [41, 6, 5],
];

const TMPL_EGGBOX_FLAP_VERTS: &[[f32; 3]] = &[
    [0.827240, 0.285751, 0.793045], [0.696396, 0.399170, -0.976013], [0.432236, 0.748688, -0.945145],
    [0.572617, 0.640198, 0.848038], [-0.827240, -0.235321, -0.945145], [-0.758636, -0.409775, 0.976013],
    [-0.556381, -0.582001, -0.975906], [-0.493988, -0.748703, 0.852646],
];
const TMPL_EGGBOX_FLAP_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [2, 3, 0], [4, 3, 2], [4, 5, 3], [6, 7, 5], [5, 4, 6], [1, 6, 4], [1, 4, 2],
];

const TMPL_EGG_SINGLE_VERTS: &[[f32; 3]] = &[
    [0.074524, 0.007492, -0.866577], [-0.240204, -0.139771, -0.797089], [-0.227112, 0.179733, -0.796524],
    [0.073318, 0.355103, -0.781830], [0.371902, 0.150513, -0.767120], [0.308807, -0.197952, -0.770126],
    [0.014999, -0.332062, -0.784500], [-0.491135, -0.253250, -0.574112], [-0.467972, 0.312576, -0.573120],
    [0.052216, 0.620239, -0.547684], [0.592850, 0.260818, -0.521042], [0.500565, -0.367981, -0.525406],
    [-0.039200, -0.593765, -0.551834], [-0.616165, -0.302658, -0.143661], [-0.589813, 0.340744, -0.142548],
    [-0.001266, 0.689850, -0.114639], [0.616180, 0.281830, -0.077866], [0.516037, -0.436127, -0.080627],
    [-0.102249, -0.689850, -0.118347], [-0.464584, 0.278915, 0.366974], [-0.485291, -0.226730, 0.366089],
    [0.483170, 0.232620, 0.417786], [0.403305, -0.330933, 0.415894], [-0.081421, -0.531021, 0.386002],
    [-0.283127, -0.121353, 0.689590], [-0.271729, 0.156876, 0.690079], [-0.014084, 0.308624, 0.702240],
    [-0.001358, 0.553436, 0.388901], [0.249832, 0.131409, 0.717468], [0.201370, -0.176010, 0.716980],
    [-0.060883, -0.288803, 0.700546], [-0.014160, 0.007431, 0.866577],
];
const TMPL_EGG_SINGLE_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5], [0, 5, 6], [0, 6, 1], [1, 7, 8], [1, 8, 2],
    [2, 8, 9], [2, 9, 3], [3, 9, 10], [3, 10, 4], [4, 10, 11], [4, 11, 5], [5, 11, 12], [5, 12, 6],
    [6, 12, 7], [6, 7, 1], [7, 13, 14], [7, 14, 8], [8, 14, 15], [8, 15, 9], [9, 15, 16], [9, 16, 10],
    [10, 16, 17], [10, 17, 11], [11, 17, 18], [11, 18, 12], [12, 18, 13], [12, 13, 7], [19, 13, 20], [14, 13, 19],
    [16, 15, 21], [17, 16, 22], [18, 17, 23], [20, 24, 25], [20, 25, 19], [19, 25, 26], [19, 26, 27], [27, 26, 28],
    [27, 28, 21], [21, 28, 29], [21, 29, 22], [22, 29, 30], [22, 30, 23], [23, 30, 24], [23, 24, 20], [31, 25, 24],
    [31, 26, 25], [31, 28, 26], [31, 29, 28], [31, 30, 29], [31, 24, 30], [22, 16, 21], [15, 14, 27], [21, 15, 27],
    [23, 17, 22], [27, 14, 19], [13, 18, 20], [20, 18, 23],
];

const TMPL_EGG_STACK7_VERTS: &[[f32; 3]] = &[
    [-0.151367, 0.627167, -2.252502], [-0.459366, 0.466324, -2.183014], [-0.460220, 0.786102, -2.182449],
    [-0.167725, 0.974396, -2.167755], [0.139511, 0.783020, -2.153046], [0.091660, 0.432129, -2.156052],
    [-0.196014, 0.285355, -2.170425], [-0.705109, 0.342010, -1.960037], [-0.706650, 0.908310, -1.959045],
    [-0.200378, 1.238358, -1.933609], [0.355423, 0.902863, -1.906967], [0.290649, 0.270645, -1.911331],
    [-0.238739, 0.021530, -1.937759], [-0.827850, 0.287186, -1.529587], [-0.829590, 0.931137, -1.528473],
    [-0.256836, 1.305573, -1.500565], [0.377808, 0.924881, -1.463791], [0.309082, 0.203232, -1.466553],
    [-0.297546, -0.077225, -1.504272], [-0.701797, 0.874817, -1.018951], [-0.700424, 0.368759, -1.019836],
    [0.247086, 0.869904, -0.968140], [0.191879, 0.303421, -0.970032], [-0.283676, 0.082367, -0.999924],
    [-0.503052, 0.482834, -0.696335], [-0.503799, 0.761307, -0.695847], [-0.253021, 0.924149, -0.683685],
    [-0.250977, 1.169281, -0.997025], [0.018372, 0.758621, -0.668457], [-0.016632, 0.449371, -0.668945],
    [-0.273712, 0.325241, -0.685379], [-0.239960, 0.623230, -0.519348], [-0.033646, -0.718262, -2.252502],
    [-0.341660, -0.879105, -2.183014], [-0.342514, -0.559326, -2.182449], [-0.050018, -0.371017, -2.167755],
    [0.257217, -0.562393, -2.153046], [0.209366, -0.913284, -2.156052], [-0.078308, -1.060074, -2.170425],
    [-0.587402, -1.003418, -1.960037], [-0.588928, -0.437119, -1.959045], [-0.082672, -0.107056, -1.933609],
    [0.473129, -0.442566, -1.906967], [0.408356, -1.074783, -1.911331], [-0.121033, -1.323898, -1.937759],
    [-0.710144, -1.058228, -1.529587], [-0.711884, -0.414291, -1.528473], [-0.139130, -0.039841, -1.500565],
    [0.495514, -0.420532, -1.463791], [0.426788, -1.142181, -1.466553], [-0.179840, -1.422638, -1.504272],
    [-0.584091, -0.470596, -1.018951], [-0.582718, -0.976654, -1.019836], [0.364792, -0.475510, -0.968140],
    [0.309586, -1.042007, -0.970032], [-0.165970, -1.263046, -0.999924], [-0.385345, -0.862579, -0.696335],
    [-0.386093, -0.584106, -0.695847], [-0.135315, -0.421280, -0.683685], [-0.133270, -0.176132, -0.997025],
    [0.136078, -0.586807, -0.668457], [0.101074, -0.896042, -0.668945], [-0.156006, -1.020172, -0.685379],
    [-0.122253, -0.722183, -0.519348], [-0.124008, 0.314423, -0.437988], [-0.436783, 0.208221, -0.309723],
    [-0.433701, 0.482941, -0.473358], [-0.139847, 0.655731, -0.544250], [0.164017, 0.502823, -0.419647],
    [0.112015, 0.199554, -0.244339], [-0.176529, 0.062622, -0.194275], [-0.693817, 0.212891, -0.065842],
    [-0.688370, 0.699402, -0.355621], [-0.179703, 1.001999, -0.480423], [0.370148, 0.734619, -0.260513],
    [0.297791, 0.188965, 0.057220], [-0.232925, -0.044952, 0.138611], [-0.836426, 0.385162, 0.325729],
    [-0.830231, 0.938385, -0.003784], [-0.254700, 1.281174, -0.146271], [0.372879, 0.981186, 0.109070],
    [0.295410, 0.359558, 0.473877], [-0.312363, 0.091980, 0.558212], [-0.726135, 1.153061, 0.467590],
    [-0.731003, 0.718292, 0.726547], [0.219360, 1.186676, 0.556259], [0.157272, 0.698837, 0.842819],
    [-0.319153, 0.487885, 0.909256], [-0.546951, 0.984650, 0.954178], [-0.544266, 1.223877, 0.811676],
    [-0.292297, 1.372986, 0.749817], [-0.273148, 1.422638, 0.355530], [-0.023926, 1.242096, 0.859985],
    [-0.062714, 0.976013, 1.016663], [-0.320312, 0.857849, 1.054718], [-0.290359, 1.199203, 1.045654],
    [0.064484, -1.002808, -0.488785], [-0.285095, -1.024979, -0.542358], [-0.150467, -0.738083, -0.585114],
    [0.168045, -0.660965, -0.467499], [0.371384, -0.800323, -0.285645], [0.209534, -1.113220, -0.322037],
    [-0.146637, -1.269730, -0.390076], [-0.621552, -0.988831, -0.437225], [-0.383163, -0.480759, -0.512939],
    [0.169876, -0.343597, -0.309921], [0.492950, -0.730576, 0.033554], [0.218918, -1.301315, -0.021881],
    [-0.376373, -1.422256, -0.167526], [-0.899353, -0.868576, -0.102997], [-0.628281, -0.290848, -0.189087],
    [-0.001846, -0.134979, 0.039673], [0.336060, -0.664795, 0.444000], [0.026733, -1.317734, 0.384949],
    [-0.620560, -1.361404, 0.203690], [-0.725754, -0.230423, 0.326614], [-0.938797, -0.684448, 0.394287],
    [0.001846, -0.614075, 0.833221], [-0.242157, -1.126175, 0.786591], [-0.719696, -1.071747, 0.635300],
    [-0.840256, -0.549988, 0.753235], [-0.723038, -0.300156, 0.716003], [-0.449203, -0.232925, 0.816269],
    [-0.232803, -0.107971, 0.506683], [-0.353333, -0.606827, 1.001465], [-0.490845, -0.884705, 0.974411],
    [-0.719696, -0.763123, 0.885849], [-0.623962, -0.457474, 1.007996], [-0.015656, -0.223007, 0.883972],
    [-0.352493, -0.331329, 0.864639], [-0.283051, -0.050797, 0.727753], [0.011932, 0.122086, 0.793579],
    [0.236328, -0.037766, 1.028793], [0.117813, -0.346863, 1.154617], [-0.163864, -0.483185, 1.073471],
    [-0.688339, -0.333557, 0.977615], [-0.565353, 0.163239, 0.735199], [-0.053894, 0.466080, 0.847397],
    [0.354416, 0.186310, 1.268341], [0.159454, -0.370056, 1.505753], [-0.354294, -0.602493, 1.347458],
    [-0.983948, -0.174652, 1.278809], [-0.844101, 0.390244, 1.003159], [-0.264893, 0.733368, 1.128952],
    [0.199280, 0.419067, 1.613541], [-0.019516, -0.214920, 1.888657], [-0.604095, -0.480469, 1.699356],
    [-0.949890, 0.586563, 1.482101], [-1.059799, 0.142609, 1.698730], [-0.129898, 0.609207, 1.961761],
    [-0.302887, 0.111649, 2.177368], [-0.761276, -0.097717, 2.029221], [-0.990845, 0.398880, 1.992325],
    [-0.930374, 0.643188, 1.873123], [-0.676987, 0.792404, 1.928635], [-0.494034, 0.856384, 1.581192],
    [-0.478897, 0.655365, 2.136642], [-0.577866, 0.384018, 2.252502], [-0.826584, 0.266647, 2.174194],
    [-0.798370, 0.607834, 2.191177], [0.855042, -0.260300, -1.811020], [0.544846, -0.396011, -1.706497],
    [0.545105, -0.089157, -1.796463], [0.837830, 0.096664, -1.828400], [0.807144, -0.565094, -1.636719],
    [0.293198, -0.453033, -1.463608], [0.293671, 0.090393, -1.622925], [0.800339, 0.415955, -1.679382],
    [0.757721, -0.752457, -1.340042], [0.159653, -0.384262, -1.038422], [0.160187, 0.233673, -1.219589],
    [0.733414, 0.602753, -1.284592], [0.687851, -0.724731, -0.897919], [0.275131, 0.324280, -0.711960],
    [0.274704, -0.161346, -0.569580], [0.464432, 0.040314, -0.286789], [0.464661, 0.307541, -0.365143],
    [0.715637, 0.468048, -0.393341], [0.726318, 0.614532, -0.763092], [0.689819, -0.428909, -0.459152],
    [0.692856, -0.106918, -0.226028], [0.723557, 0.225983, -0.150314], [1.059799, -0.138443, -0.229752],
    [0.753250, -0.315964, -0.238876], [0.756378, -0.041809, -0.074295], [1.051559, 0.115891, 0.021790],
    [1.014633, -0.474472, -0.332779], [0.516235, -0.540115, -0.100510], [0.521774, -0.054596, 0.190964],
    [1.032730, 0.221893, 0.359390], [0.979126, -0.820801, -0.266785], [0.412262, -0.809525, 0.245834],
    [0.418564, -0.257446, 0.577271], [0.996597, 0.056702, 0.767609], [0.938614, -1.128693, 0.056778],
    [0.568405, -0.565628, 0.979385], [0.563446, -0.999481, 0.718918], [0.776550, -1.065109, 1.045898],
    [0.779282, -0.826370, 1.189224], [1.032349, -0.689743, 1.271927], [1.023361, -0.318558, 1.129028],
    [0.977097, -1.250320, 0.570328], [1.004166, -1.203140, 0.964127], [1.049042, -1.032150, 1.257812],
];
const TMPL_EGG_STACK7_TRIS: &[[u8; 3]] = &[
    [0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5], [0, 5, 6], [0, 6, 1], [1, 7, 8], [1, 8, 2],
    [2, 8, 9], [2, 9, 3], [3, 9, 10], [3, 10, 4], [4, 10, 11], [4, 11, 5], [5, 11, 12], [5, 12, 6],
    [6, 12, 7], [6, 7, 1], [7, 13, 14], [7, 14, 8], [8, 14, 15], [8, 15, 9], [9, 15, 16], [9, 16, 10],
    [10, 16, 17], [10, 17, 11], [11, 17, 18], [11, 18, 12], [12, 18, 13], [12, 13, 7], [19, 13, 20], [14, 13, 19],
    [16, 15, 21], [17, 16, 22], [18, 17, 23], [20, 24, 25], [20, 25, 19], [19, 25, 26], [19, 26, 27], [27, 26, 28],
    [27, 28, 21], [21, 28, 29], [21, 29, 22], [22, 29, 30], [22, 30, 23], [23, 30, 24], [23, 24, 20], [31, 25, 24],
    [31, 26, 25], [31, 28, 26], [31, 29, 28], [31, 30, 29], [31, 24, 30], [22, 16, 21], [15, 14, 27], [21, 15, 27],
    [23, 17, 22], [27, 14, 19], [13, 18, 20], [20, 18, 23], [32, 33, 34], [32, 34, 35], [32, 35, 36], [32, 36, 37],
    [32, 37, 38], [32, 38, 33], [33, 39, 40], [33, 40, 34], [34, 40, 41], [34, 41, 35], [35, 41, 42], [35, 42, 36],
    [36, 42, 43], [36, 43, 37], [37, 43, 44], [37, 44, 38], [38, 44, 39], [38, 39, 33], [39, 45, 46], [39, 46, 40],
    [40, 46, 47], [40, 47, 41], [41, 47, 48], [41, 48, 42], [42, 48, 49], [42, 49, 43], [43, 49, 50], [43, 50, 44],
    [44, 50, 45], [44, 45, 39], [51, 45, 52], [46, 45, 51], [48, 47, 53], [49, 48, 54], [50, 49, 55], [52, 56, 57],
    [52, 57, 51], [51, 57, 58], [51, 58, 59], [59, 58, 60], [59, 60, 53], [53, 60, 61], [53, 61, 54], [54, 61, 62],
    [54, 62, 55], [55, 62, 56], [55, 56, 52], [63, 57, 56], [63, 58, 57], [63, 60, 58], [63, 61, 60], [63, 62, 61],
    [63, 56, 62], [54, 48, 53], [47, 46, 59], [53, 47, 59], [55, 49, 54], [59, 46, 51], [45, 50, 52], [52, 50, 55],
    [64, 65, 66], [64, 66, 67], [64, 67, 68], [64, 68, 69], [64, 69, 70], [64, 70, 65], [65, 71, 72], [65, 72, 66],
    [66, 72, 73], [66, 73, 67], [67, 73, 74], [67, 74, 68], [68, 74, 75], [68, 75, 69], [69, 75, 76], [69, 76, 70],
    [70, 76, 71], [70, 71, 65], [71, 77, 78], [71, 78, 72], [72, 78, 79], [72, 79, 73], [73, 79, 80], [73, 80, 74],
    [74, 80, 81], [74, 81, 75], [75, 81, 82], [75, 82, 76], [76, 82, 77], [76, 77, 71], [83, 77, 84], [78, 77, 83],
    [80, 79, 85], [81, 80, 86], [82, 81, 87], [84, 88, 89], [84, 89, 83], [83, 89, 90], [83, 90, 91], [91, 90, 92],
    [91, 92, 85], [85, 92, 93], [85, 93, 86], [86, 93, 94], [86, 94, 87], [87, 94, 88], [87, 88, 84], [95, 89, 88],
    [95, 90, 89], [95, 92, 90], [95, 93, 92], [95, 94, 93], [95, 88, 94], [86, 80, 85], [79, 78, 91], [85, 79, 91],
    [87, 81, 86], [91, 78, 83], [77, 82, 84], [84, 82, 87], [96, 97, 98], [96, 98, 99], [96, 99, 100], [96, 100, 101],
    [96, 101, 102], [96, 102, 97], [97, 103, 104], [97, 104, 98], [98, 104, 105], [98, 105, 99], [99, 105, 106], [99, 106, 100],
    [100, 106, 107], [100, 107, 101], [101, 107, 108], [101, 108, 102], [102, 108, 103], [102, 103, 97], [103, 109, 110], [103, 110, 104],
    [104, 110, 111], [104, 111, 105], [105, 111, 112], [105, 112, 106], [106, 112, 113], [106, 113, 107], [107, 113, 114], [107, 114, 108],
    [108, 114, 109], [108, 109, 103], [115, 109, 116], [110, 109, 115], [112, 111, 117], [113, 112, 118], [114, 113, 119], [116, 120, 121],
    [116, 121, 115], [115, 121, 122], [115, 122, 123], [123, 122, 124], [123, 124, 117], [117, 124, 125], [117, 125, 118], [118, 125, 126],
    [118, 126, 119], [119, 126, 120], [119, 120, 116], [127, 121, 120], [127, 122, 121], [127, 124, 122], [127, 125, 124], [127, 126, 125],
    [127, 120, 126], [118, 112, 117], [111, 110, 123], [117, 111, 123], [119, 113, 118], [123, 110, 115], [109, 114, 116], [116, 114, 119],
    [128, 129, 130], [128, 130, 131], [128, 131, 132], [128, 132, 133], [128, 133, 134], [128, 134, 129], [129, 135, 136], [129, 136, 130],
    [130, 136, 137], [130, 137, 131], [131, 137, 138], [131, 138, 132], [132, 138, 139], [132, 139, 133], [133, 139, 140], [133, 140, 134],
    [134, 140, 135], [134, 135, 129], [135, 141, 142], [135, 142, 136], [136, 142, 143], [136, 143, 137], [137, 143, 144], [137, 144, 138],
    [138, 144, 145], [138, 145, 139], [139, 145, 146], [139, 146, 140], [140, 146, 141], [140, 141, 135], [147, 141, 148], [142, 141, 147],
    [144, 143, 149], [145, 144, 150], [146, 145, 151], [148, 152, 153], [148, 153, 147], [147, 153, 154], [147, 154, 155], [155, 154, 156],
    [155, 156, 149], [149, 156, 157], [149, 157, 150], [150, 157, 158], [150, 158, 151], [151, 158, 152], [151, 152, 148], [159, 153, 152],
    [159, 154, 153], [159, 156, 154], [159, 157, 156], [159, 158, 157], [159, 152, 158], [150, 144, 149], [143, 142, 155], [149, 143, 155],
    [151, 145, 150], [155, 142, 147], [141, 146, 148], [148, 146, 151], [160, 161, 162], [160, 162, 163], [160, 164, 161], [161, 165, 166],
    [161, 166, 162], [162, 166, 167], [162, 167, 163], [164, 168, 165], [164, 165, 161], [165, 169, 170], [165, 170, 166], [166, 170, 171],
    [166, 171, 167], [168, 172, 169], [168, 169, 165], [173, 169, 174], [170, 169, 173], [174, 175, 176], [174, 176, 173], [173, 176, 177],
    [173, 177, 178], [179, 180, 175], [179, 175, 174], [181, 176, 175], [181, 177, 176], [181, 175, 180], [171, 170, 178], [178, 170, 173],
    [169, 172, 174], [174, 172, 179], [182, 183, 184], [182, 184, 185], [182, 186, 183], [183, 187, 188], [183, 188, 184], [184, 188, 189],
    [184, 189, 185], [186, 190, 187], [186, 187, 183], [187, 191, 192], [187, 192, 188], [188, 192, 193], [188, 193, 189], [190, 194, 191],
    [190, 191, 187], [195, 191, 196], [192, 191, 195], [196, 197, 198], [196, 198, 195], [195, 198, 199], [195, 199, 200], [201, 202, 197],
    [201, 197, 196], [203, 198, 197], [203, 199, 198], [203, 197, 202], [193, 192, 200], [200, 192, 195], [191, 194, 196], [196, 194, 201],
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn mk_vert(p: [f32; 3]) -> Vertex {
        Vertex {
            position: p,
            color: [0.92, 0.90, 0.86, 1.0],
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
        assert!(is_knaaren_eggbox_texture("knagrott/kna_eggbox.gf"));
        assert!(is_knaaren_eggbox_texture("KNAGROTT\\KNA_EGGBOX.TGA"));
        assert!(!is_knaaren_eggbox_texture("knagrott/kna_egg.gf"));
        assert!(is_knaaren_egg_texture("knagrott/kna_egg.gf"));
        assert!(is_knaaren_egg_texture("world/knagrott/kna_egg.tga"));
        assert!(!is_knaaren_egg_texture("knagrott/kna_eggbox.gf"));
    }

    #[test]
    fn all_four_eggbox_and_egg_objs_are_watertight_and_in_budget() {
        let kit = parsed_meshes();
        let specs = [
            (EggboxPiece::Body, "knaaren_eggbox_body", 1100usize, 1450usize),
            (EggboxPiece::Flap, "knaaren_eggbox_flap", 90, 140),
            (EggboxPiece::EggSingle, "knaaren_egg_single", 220, 300),
            (EggboxPiece::EggStack7, "knaaren_egg_stack7", 950, 1250),
        ];

        for (piece, name, lo_t, hi_t) in specs {
            let mesh = kit.get(piece);
            let nt = mesh.tris.len();
            assert!((lo_t..=hi_t).contains(&nt), "{name}: tris {nt} outside [{lo_t}..={hi_t}]");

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
    fn eggbox_pbr_atlas_has_subtle_egg_vein_glow_and_non_emissive_stone() {
        prewarm();
        let atlas = baked_atlas();
        let alb = &atlas.albedo_emissive_mips[0];
        let pbr = &atlas.normal_pbr_mips[0];
        assert_eq!(alb.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(pbr.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let mut max_a = 0u8;
        let mut zero_a_px = 0usize;
        for px in alb.chunks_exact(4) {
            max_a = max_a.max(px[3]);
            if px[3] == 0 {
                zero_a_px += 1;
            }
        }
        let zero_ratio = zero_a_px as f64 / (ATLAS_SIZE * ATLAS_SIZE) as f64;
        assert!(max_a >= 40 && max_a <= 190, "expected gentle egg vein emissive, got max_a={max_a}");
        assert!(zero_ratio >= 0.65, "stone dispenser must stay albedo.a == 0 (zero_ratio={zero_ratio:.2})");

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
        assert!(nx_hi - nx_lo >= 80 && ny_hi - ny_lo >= 80);
        assert!(m_lo <= 12 && m_hi >= 210);
        assert!(r_lo <= 82 && r_hi >= 190);
    }

    #[test]
    fn affine_fit_round_trip_and_mirror_winding_flip_all_pieces() {
        let rot = glam::Mat3::from_euler(glam::EulerRot::ZYX, -1.32, 0.08, -0.05);
        let scale = Vec3::new(1.18, 0.91, 1.07);
        let mirror = Vec3::new(-1.05, 0.96, 1.02);
        let trans = Vec3::new(14.0, -29.5, 6.2);

        for piece in EggboxPiece::ALL {
            let is_egg = matches!(piece, EggboxPiece::EggSingle | EggboxPiece::EggStack7);
            let (tv, tt) = piece.template();

            let dst = expand_template(tv, tt, |p| rot * (p * scale) + trans, false);
            let (mp, fit) = match_piece(is_egg, &dst).expect("transformed fit");
            assert_eq!(mp, piece);
            assert!(fit.norm_rms < 1e-4);
            let out = build_transformed_vertices(mp, &fit, [1.0; 4]);
            let (vol6, flipped) = audit_verts_mesh("xform", &out);
            assert!(vol6 > 0.0 && flipped == 0);

            for swap_12 in [false, true] {
                let dst_m = expand_template(tv, tt, |p| rot * (p * mirror) + trans, swap_12);
                let (mp_m, fit_m) = match_piece(is_egg, &dst_m).expect("mirrored fit");
                assert_eq!(mp_m, piece);
                assert!(fit_m.det < 0.0);
                let out_m = build_transformed_vertices(mp_m, &fit_m, [1.0; 4]);
                let (vol6_m, flipped_m) = audit_verts_mesh("mirrored", &out_m);
                assert!(vol6_m > 0.0 && flipped_m == 0);
            }
        }
    }

    #[test]
    fn live_campaign_levels_knaar10_and_knaar45_upgrade_all_eleven_draws() {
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

        let reset_eggbox_upgrades = |scene: &mut LevelSceneData| -> usize {
            let mut already = 0usize;
            for d in &mut scene.draws {
                let is_eggbox_mod = d.modern_material.is_some_and(|mi| {
                    scene.materials.get(mi).is_some_and(|m| {
                        m.layers
                            .first()
                            .and_then(|l| scene.textures.get(l.texture))
                            .is_some_and(|t| t.path == ALBEDO_TEX_PATH)
                    })
                });
                if is_eggbox_mod {
                    already += 1;
                    d.modern_material = None;
                    d.modern_vertices = None;
                }
            }
            already
        };

        // Knaar_10: 2 vending machines + 1 flap + 2 single eggs + 2 egg stacks = 7/7 draws!
        {
            let lvl = r3_data::level::Level::load(&dir, "knaar_10").expect("knaar_10");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            // LevelSceneData::build already runs upgrade_knaaren_eggboxes; a 2nd call must be a 0-op!
            let idem = upgrade_knaaren_eggboxes_with_stats(&mut scene);
            assert_eq!(idem.bodies + idem.flaps + idem.single_eggs + idem.egg_stacks, 0, "knaar_10 idempotency");
            assert_eq!(reset_eggbox_upgrades(&mut scene), 7, "knaar_10 must auto-upgrade all 7 draws in LevelSceneData::build");
            let st = upgrade_knaaren_eggboxes_with_stats(&mut scene);
            eprintln!("[TEST knaar_10] {st:?}");
            assert_eq!(st.bodies, 2, "knaar_10 bodies");
            assert_eq!(st.flaps, 1, "knaar_10 flaps");
            assert_eq!(st.single_eggs, 2, "knaar_10 single eggs");
            assert_eq!(st.egg_stacks, 2, "knaar_10 egg stacks");
        }

        // Knaar_45: 1 vending machine + 1 flap + 1 single egg + 1 egg stack = 4/4 draws!
        {
            let lvl = r3_data::level::Level::load(&dir, "knaar_45").expect("knaar_45");
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let mut scene = LevelSceneData::build(&lvl, &geo, &modern, &mut |_| dummy());
            let idem = upgrade_knaaren_eggboxes_with_stats(&mut scene);
            assert_eq!(idem.bodies + idem.flaps + idem.single_eggs + idem.egg_stacks, 0, "knaar_45 idempotency");
            assert_eq!(reset_eggbox_upgrades(&mut scene), 4, "knaar_45 must auto-upgrade all 4 draws in LevelSceneData::build");
            let st = upgrade_knaaren_eggboxes_with_stats(&mut scene);
            eprintln!("[TEST knaar_45] {st:?}");
            assert_eq!(st.bodies, 1, "knaar_45 bodies");
            assert_eq!(st.flaps, 1, "knaar_45 flaps");
            assert_eq!(st.single_eggs, 1, "knaar_45 single eggs");
            assert_eq!(st.egg_stacks, 1, "knaar_45 egg stacks");
            // Calling the public entry point a second time must be a clean no-op (idempotent!).
            let verts_before = scene.vertices.len();
            upgrade_knaaren_eggboxes(&mut scene);
            assert_eq!(scene.vertices.len(), verts_before, "upgrade_knaaren_eggboxes must be idempotent");
        }
    }
}
