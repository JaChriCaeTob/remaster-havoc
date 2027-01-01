//! Surface-conforming 3D interlaced woven cedar / wicker trellis lattice
//! replacement for Rayman 3's Bog of Murk & Razoff Mansion rustic woodwork
//! (`maraisbego/mar_grid1.gf`, 128×128, 27% clear, 9 static draws across 3
//! levels: `swamp_50(4)`, `swamp_60(4)`, `raz_map(1)`).
//!
//! Forensic texture & geometry match to `maraisbego/mar_grid1.gf`:
//! - **Exact 4×4 plain-weave lath layout + mitered wooden perimeter frame**:
//!   - Outer mitered timber frame mullions along integer UV tile boundaries
//!     (`u ∈ Z`, `v ∈ Z`, deduplicated across shared basket edges so curved
//!     7-sided wicker cages never emit overlapping double ribs).
//!   - 4 vertical hand-split cedar laths (`u ∈ {0.210, 0.418, 0.625, 0.810}`,
//!     widths `0.092–0.102` UV) interlaced with 4 horizontal cedar laths
//!     (`v ∈ {0.190, 0.390, 0.585, 0.785}`, widths `0.088–0.092` UV) in the
//!     EXACT alternating plain weave of `mar_grid1.gf` (`(ci + ri) % 2 == 1` =>
//!     vertical arches OVER horizontal; `(ci + ri) % 2 == 0` => horizontal
//!     arches OVER vertical; both return smoothly to `0` at the mitered frame
//!     mortises!).
//! - **Preservation of solid 3D wooden border-mapped beams & corner posts**:
//!   Ubisoft UV-mapped several 3D timber cage frames (`swamp_50` node 229,
//!   `raz_map` node 240), vertical corner posts (`swamp_60` node 97), and
//!   beveled panel surround frames (`swamp_60` nodes 107 & 108, including 26
//!   degenerate-UV triangles each) exclusively onto `mar_grid1.gf`'s solid outer
//!   wooden frame border (`u` or `v` within `0.085` of an integer). All such
//!   solid-timber triangles are detected before backface dedup and preserved as
//!   crisp PBR-upgraded hewn cedar timber geometry matching the woven panels!
//! - **AAA woven wood silhouette & adaptive lean poly budget**:
//!   - Wide flat-oval hand-split chamfered cedar strips (`thickness ≈ 0.28 × width`,
//!     NOT round sticks!), genuine sinusoidal out-of-plane over/under wave
//!     (`amplitude = 1.18 × half_thickness`, strictly non-intersecting with zero
//!     z-fighting!), subtle deterministic hand-split organic wobble, and
//!     **directional front/back crossing contact AO** darkening each lath right
//!     where it tucks beneath its partner.
//!   - Automatic 3-tier adaptive LOD:
//!     - `Hero (<= 10 UV tiles)`: exact 4×4 sinusoidal 8-segment weave + organic
//!       hand-split wobble + wooden corner dowels (`swamp_50 #04`, `swamp_60 #02/#03`).
//!     - `Medium (10..=36 UV tiles)`: genuine 3×3 sinusoidal 4-segment over/under
//!       weave + deduped cedar frames (`swamp_50 #02` awnings, `swamp_60 #04` basket).
//!     - `Mega (> 36 UV tiles)`: lean 3×3 alternating-depth bowed woven-shaded
//!       cedar strips + deduped cedar frames keeping `swamp_50 #03` (84 tiles
//!       across 3 hanging cages) comfortably below `8,000` tris.
//! - **Pure-Rust 512×512 `OnceLock`-cached 4-band procedural cedar/wicker PBR
//!   atlas** (`repeat_u: true, repeat_v: false`, `AlphaUse::None`,
//!   `ModernLook::PbrCharacter` with `emissive_boost: 0.65`, `A = 0` non-emissive):
//!   split cedar horizontal/warp laths (`Band 0`), roasted cedar vertical/weft
//!   laths (`Band 1`), hewn swamp-cedar timber frames & corner posts (`Band 2`),
//!   and cut cedar end-grain caps & wooden pegs (`Band 3`), with crisp fibrous
//!   wood-grain normal relief, `metallic ≈ 0.02`, and matte wood roughness `0.58–0.84`.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

/// Resolution of the shared procedural 4-band PBR woven cedar/wicker atlas.
pub const WICKER_TRELLIS_ATLAS_SIZE: u32 = 512;

const WICKER_ALBEDO_TEX_PATH: &str = "procedural/wicker_trellis_albedo.gf";
const WICKER_PBR_TEX_PATH: &str = "procedural/wicker_trellis_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units, matching `factory_railing.rs` & `rope_net.rs`).
const WELD_SCALE: f32 = 100.0;

/// Quantization scale for deduplicating shared mitered frame mullions & wood pegs (`0.05u`).
const FRAME_DEDUP_SCALE: f32 = 20.0;

/// Smooth crease threshold for welding curved 7-sided wicker baskets & arched awnings (`cos(70°)`).
const SMOOTH_NORMAL_COS: f32 = 0.342;

/// Lean 4-sided chamfered flat-oval split-cedar lath cross-section (`8 tris` per segment).
const LATH_SIDES: usize = 4;

/// Axial wood-grain repeats per world unit along cedar strips & frame timbers.
const WOOD_UV_PER_WORLD_UNIT: f32 = 0.70;

/// Exact pixel-measured 4×4 interior vertical cedar laths from `maraisbego/mar_grid1.gf`.
const HERO_COLS: [(f32, f32); 4] = [
    (0.210, 0.096),
    (0.418, 0.102),
    (0.625, 0.096),
    (0.810, 0.092),
];

/// Exact pixel-measured 4×4 interior horizontal cedar laths from `maraisbego/mar_grid1.gf`.
const HERO_ROWS: [(f32, f32); 4] = [
    (0.190, 0.088),
    (0.390, 0.092),
    (0.585, 0.090),
    (0.785, 0.088),
];

/// Medium 3×3 rustic cedar weave preserving the exact 73% wood / 27% clear silhouette ratio.
const LOD3_COLS: [(f32, f32); 3] = [
    (0.250, 0.122),
    (0.500, 0.128),
    (0.750, 0.122),
];

const LOD3_ROWS: [(f32, f32); 3] = [
    (0.250, 0.118),
    (0.500, 0.124),
    (0.750, 0.118),
];

/// Mega 2×2 wide split-cedar basket weave keeping 84-tile multi-basket draws (`swamp_50 #03`)
/// comfortably below 8,000 triangles while maintaining the exact 73% wood / 27% clear silhouette.
const LOD2_COLS: [(f32, f32); 2] = [(0.340, 0.165), (0.670, 0.165)];
const LOD2_ROWS: [(f32, f32); 2] = [(0.340, 0.160), (0.670, 0.160)];

/// Returns `true` when `path` is Rayman 3's interlaced woven wicker/wood trellis
/// texture (`maraisbego/mar_grid1.gf` or `.tga`, case- and slash-insensitive).
///
/// Deliberately excludes `maraisbego/raz_grid.gf` (Knaaren metal diamond grate
/// handled by `tower_grate.rs`), Teensie Temple filigrees (`templeptz/ptz_grid*.gf`),
/// rope cargo nets, and factory iron railings.
pub fn is_wicker_trellis_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |dir: &str, file: &str| -> bool {
        let needle = format!("{dir}/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    has_tail("maraisbego", "mar_grid1.gf") || has_tail("maraisbego", "mar_grid1.tga")
}

/// Diagnostics & triangle-budget metrics produced by [`build_wicker_trellis_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WickerTrellisStats {
    pub input_triangles: usize,
    pub deduped_backfaces: usize,
    pub solid_frame_triangles: usize,
    pub merged_faces: usize,
    pub lath_segments: usize,
    pub frame_segments: usize,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized 512×512 PBR atlas for 3D woven cedar/wicker trellises:
/// - `albedo_emissive`: `RGB = warm split cedar & hewn timber albedo`, `A = 0`
///   (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`
///   matching `level.wgsl::shade_pbr_character`), `B = metallic (≈0.02)`,
///   `A = roughness (0.58–0.84)`
#[derive(Clone)]
pub struct WickerTrellisPbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedWickerTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_wicker_textures() -> &'static BakedWickerTextures {
    static CACHE: OnceLock<BakedWickerTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_wicker_trellis_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("wicker trellis procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("wicker trellis procedural normal/metallic/roughness atlas");
        BakedWickerTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-warms the `OnceLock`-cached 512×512 woven cedar/wicker PBR atlas and its
/// full 10-level mip chain on the background startup prewarm thread so entering
/// Bog of Murk or Razoff's Mansion incurs zero texture synthesis latency.
pub fn prewarm() {
    let _ = baked_wicker_textures();
}

/// Registers (or reuses) the shared 512×512 PBR material slot for 3D woven
/// cedar/wicker trellises in `scene`, sharing both GPU textures across all
/// sectors while respecting each draw's `sector_fog`.
pub(super) fn get_or_register_wicker_trellis_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == WICKER_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == WICKER_ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_wicker_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: WICKER_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: WICKER_TRELLIS_ATLAS_SIZE,
                height: WICKER_TRELLIS_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == WICKER_PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_wicker_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: WICKER_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: WICKER_TRELLIS_ATLAS_SIZE,
                height: WICKER_TRELLIS_ATLAS_SIZE,
                mips: baked.normal_pbr_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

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
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` mode on static geometry
        // (full wood-grain normal & matte fiber roughness with `albedo.a == 0` = zero emissive).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.65,
            normal_strength: 1.32,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates a surface-conforming 3D interlaced woven cedar/wicker trellis mesh
/// for the static draw `range`, appends its vertices to `scene.vertices`,
/// registers (or reuses) the shared 512×512 wood PBR material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Leaves `scene.vertices[range]` 100% untouched so Classic 2003 (`F1`) and
/// Original Models (`M`) render the original 2D trellis cleanly.
pub(super) fn append_wicker_trellis_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_wicker_trellis_mesh(&scene.vertices[start..end]);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_wicker_trellis_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Surface Parameterization, Solid-Wood Border Preservation & Coplanar Quads
// =============================================================================

#[inline]
fn vkey(p: Vec3) -> [i32; 3] {
    [
        (p.x * WELD_SCALE).round() as i32,
        (p.y * WELD_SCALE).round() as i32,
        (p.z * WELD_SCALE).round() as i32,
    ]
}

#[inline]
fn ekey(a: [i32; 3], b: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    if a < b { (a, b) } else { (b, a) }
}

/// Returns `true` when `coord` lies inside the solid wooden outer frame strip
/// of `maraisbego/mar_grid1.gf` (within `0.085` UV of any integer tile edge).
#[inline]
fn in_wood_border_strip(coord: f32) -> bool {
    let m = coord.rem_euclid(1.0);
    m <= 0.085 || m >= 0.915
}

/// Detects solid 3D wooden beam/post/surround-frame triangles that Ubisoft UV-mapped
/// exclusively onto the opaque outer wooden border frame of `mar_grid1.gf` (e.g.
/// `swamp_50` node 229 & `raz_map` node 240 cage beams, `swamp_60` node 97 corner
/// posts, and `swamp_60` nodes 107/108 beveled surround frames including 26 degUV tris).
#[inline]
fn is_solid_wood_frame_uv(uv: [Vec2; 3], det_uv: f32) -> bool {
    let ulo = uv[0].x.min(uv[1].x).min(uv[2].x);
    let uhi = uv[0].x.max(uv[1].x).max(uv[2].x);
    let vlo = uv[0].y.min(uv[1].y).min(uv[2].y);
    let vhi = uv[0].y.max(uv[1].y).max(uv[2].y);
    let u_span = uhi - ulo;
    let v_span = vhi - vlo;

    // Narrow U-strip locked onto left/right solid wooden stile (`u` within ±0.085 of integer)
    if u_span < 0.145 && uv.iter().all(|q| in_wood_border_strip(q.x)) {
        return true;
    }
    // Narrow V-strip locked onto top/bottom solid wooden rail (`v` within ±0.085 of integer)
    if v_span < 0.145 && uv.iter().all(|q| in_wood_border_strip(q.y)) {
        return true;
    }
    // Degenerate-UV sliver sitting on a solid wooden border or lath strip
    if det_uv.abs() < 1e-7 {
        let avg = (uv[0] + uv[1] + uv[2]) / 3.0;
        if in_wood_border_strip(avg.x) || in_wood_border_strip(avg.y) {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy)]
struct TriSurf {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    color: [[f32; 4]; 3],
    n_smooth: [Vec3; 3],
    tu_smooth: [Vec3; 3],
    tv_smooth: [Vec3; 3],
    fn_unit: Vec3,
    area: f32,
    centroid: Vec3,
    uv_lo: Vec2,
    uv_hi: Vec2,
    dp_du: Vec3,
    dp_dv: Vec3,
    du1: Vec2,
    du2: Vec2,
    det_uv: f32,
    keys: [[i32; 3]; 3],
}

impl TriSurf {
    #[inline]
    fn bary(&self, q: Vec2) -> [f32; 3] {
        let d = q - self.uv[0];
        let inv = 1.0 / self.det_uv;
        let w1 = (d.x * self.du2.y - d.y * self.du2.x) * inv;
        let w2 = (self.du1.x * d.y - self.du1.y * d.x) * inv;
        [1.0 - w1 - w2, w1, w2]
    }

    #[inline]
    fn eval(&self, q: Vec2) -> SurfSample {
        let w = self.bary(q);
        let pos = self.p[0] * w[0] + self.p[1] * w[1] + self.p[2] * w[2];
        let n = (self.n_smooth[0] * w[0] + self.n_smooth[1] * w[1] + self.n_smooth[2] * w[2])
            .normalize_or(self.fn_unit);
        let mut tu = self.tu_smooth[0] * w[0] + self.tu_smooth[1] * w[1] + self.tu_smooth[2] * w[2];
        let mut tv = self.tv_smooth[0] * w[0] + self.tv_smooth[1] * w[1] + self.tv_smooth[2] * w[2];
        tu -= n * tu.dot(n);
        tv -= n * tv.dot(n);
        if tu.length_squared() < 1e-8 {
            tu = self.dp_du - n * self.dp_du.dot(n);
        }
        if tv.length_squared() < 1e-8 {
            tv = self.dp_dv - n * self.dp_dv.dot(n);
        }
        let mut color = [0.0f32; 4];
        for c in 0..3 {
            let v = self.color[0][c] * w[0] + self.color[1][c] * w[1] + self.color[2][c] * w[2];
            color[c] = v.clamp(0.42, 1.25);
        }
        color[3] = 1.0;

        let du_len = tu.length().clamp(0.35, 10.0);
        let dv_len = tv.length().clamp(0.35, 10.0);
        let iso_scale = (du_len * dv_len).sqrt();
        // Flat-oval hand-split cedar strip half-thickness (`~0.013 * tile`, 1.0–4.4 cm).
        let lath_thick = (iso_scale * 0.0135).clamp(0.010, 0.044);
        SurfSample { pos, n, tu, tv, color, iso_scale, lath_thick }
    }
}

#[derive(Clone, Copy)]
struct SurfSample {
    pos: Vec3,
    n: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
    iso_scale: f32,
    lath_thick: f32,
}

#[derive(Clone, Copy)]
struct ClipEdge {
    uv_a: Vec2,
    uv_inward: Vec2,
    is_boundary: bool,
    world_p: Vec3,
    world_inward: Vec3,
}

struct PlanarFace {
    tris: [usize; 2],
    tri_count: usize,
    edges: Vec<ClipEdge>,
    uv_lo: Vec2,
    uv_hi: Vec2,
}

impl PlanarFace {
    #[inline]
    fn eval(&self, tris: &[TriSurf], q: Vec2) -> SurfSample {
        if self.tri_count == 1 {
            return tris[self.tris[0]].eval(q);
        }
        let t0 = &tris[self.tris[0]];
        let b0 = t0.bary(q);
        let min0 = b0[0].min(b0[1]).min(b0[2]);
        let t1 = &tris[self.tris[1]];
        let b1 = t1.bary(q);
        let min1 = b1[0].min(b1[1]).min(b1[2]);
        if min0 >= min1 { t0.eval(q) } else { t1.eval(q) }
    }

    #[inline]
    fn contains_uv(&self, q: Vec2, eps: f32) -> bool {
        self.edges.iter().all(|e| (q - e.uv_a).dot(e.uv_inward) >= -eps)
    }

    fn clip_segment(&self, a: Vec2, b: Vec2) -> Option<(f32, f32, Option<usize>, Option<usize>)> {
        let d = b - a;
        let mut t0 = 0.0f32;
        let mut t1 = 1.0f32;
        let mut enter_edge = None;
        let mut exit_edge = None;
        for (ei, e) in self.edges.iter().enumerate() {
            let num = (a - e.uv_a).dot(e.uv_inward);
            let denom = d.dot(e.uv_inward);
            if denom.abs() < 1e-8 {
                if num < -1e-6 {
                    return None;
                }
                continue;
            }
            let t = -num / denom;
            if denom > 0.0 {
                if t > t0 {
                    t0 = t;
                    enter_edge = Some(ei);
                }
            } else if t < t1 {
                t1 = t;
                exit_edge = Some(ei);
            }
            if t0 > t1 + 1e-6 {
                return None;
            }
        }
        if t1 <= t0 + 1e-5 {
            return None;
        }
        Some((t0.clamp(0.0, 1.0), t1.clamp(0.0, 1.0), enter_edge, exit_edge))
    }

    #[inline]
    fn clamp_to_open_boundaries(&self, mut p: Vec3) -> Vec3 {
        for e in &self.edges {
            if !e.is_boundary {
                continue;
            }
            let signed = (p - e.world_p).dot(e.world_inward);
            if signed < 0.0 {
                p -= e.world_inward * signed;
            }
        }
        p
    }
}

fn build_clip_edge(
    pa: Vec3,
    pb: Vec3,
    uva: Vec2,
    uvb: Vec2,
    uv_centroid: Vec2,
    world_centroid: Vec3,
    fn_unit: Vec3,
    is_boundary: bool,
) -> Option<ClipEdge> {
    let duv = uvb - uva;
    let len_uv = duv.length();
    if len_uv < 1e-7 {
        return None;
    }
    let mut uv_inward = Vec2::new(-duv.y, duv.x) / len_uv;
    if (uv_centroid - uva).dot(uv_inward) < 0.0 {
        uv_inward = -uv_inward;
    }
    let ew = pb - pa;
    let mut world_inward = fn_unit.cross(ew).normalize_or_zero();
    if (world_centroid - pa).dot(world_inward) < 0.0 {
        world_inward = -world_inward;
    }
    Some(ClipEdge { uv_a: uva, uv_inward, is_boundary, world_p: pa, world_inward })
}

fn build_planar_faces(
    tris: &[TriSurf],
    edge_counts: &HashMap<([i32; 3], [i32; 3]), u16>,
) -> Vec<PlanarFace> {
    let mut edge_to_tris: HashMap<([i32; 3], [i32; 3]), Vec<(usize, usize)>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        for ei in 0..3 {
            let k = ekey(t.keys[ei], t.keys[(ei + 1) % 3]);
            edge_to_tris.entry(k).or_default().push((ti, ei));
        }
    }

    let mut paired = vec![false; tris.len()];
    let mut faces = Vec::with_capacity(tris.len());

    for ti in 0..tris.len() {
        if paired[ti] {
            continue;
        }
        let ta = &tris[ti];
        let mut merged = None;
        for ea in 0..3 {
            let ka = ta.keys[ea];
            let kb = ta.keys[(ea + 1) % 3];
            let key = ekey(ka, kb);
            let Some(inc) = edge_to_tris.get(&key) else { continue };
            if inc.len() != 2 {
                continue;
            }
            let (tj, eb) = if inc[0].0 == ti { inc[1] } else { inc[0] };
            if tj <= ti || paired[tj] {
                continue;
            }
            let tb = &tris[tj];
            if ta.fn_unit.dot(tb.fn_unit) < 0.996 {
                continue;
            }
            if ta.det_uv.signum() != tb.det_uv.signum() {
                continue;
            }
            let du_ref = ta.dp_du.length().max(1e-4);
            let dv_ref = ta.dp_dv.length().max(1e-4);
            if (ta.dp_du - tb.dp_du).length() > du_ref * 0.08
                || (ta.dp_dv - tb.dp_dv).length() > dv_ref * 0.08
            {
                continue;
            }
            let a0 = ea;
            let a1 = (ea + 1) % 3;
            let a_opp = (ea + 2) % 3;
            let b0 = eb;
            let b1 = (eb + 1) % 3;
            let b_opp = (eb + 2) % 3;
            let (b_match_a0, b_match_a1) = if tb.keys[b0] == ka && tb.keys[b1] == kb {
                (b0, b1)
            } else if tb.keys[b1] == ka && tb.keys[b0] == kb {
                (b1, b0)
            } else {
                continue;
            };
            if (ta.uv[a0] - tb.uv[b_match_a0]).length_squared() > 2e-3
                || (ta.uv[a1] - tb.uv[b_match_a1]).length_squared() > 2e-3
            {
                continue;
            }

            let qp = [ta.p[a_opp], ta.p[a0], tb.p[b_opp], ta.p[a1]];
            let quv = [ta.uv[a_opp], ta.uv[a0], tb.uv[b_opp], ta.uv[a1]];
            let qk = [ta.keys[a_opp], ta.keys[a0], tb.keys[b_opp], ta.keys[a1]];

            let mut sign = 0.0f32;
            let mut convex = true;
            for k in 0..4 {
                let e1 = quv[(k + 1) % 4] - quv[k];
                let e2 = quv[(k + 2) % 4] - quv[(k + 1) % 4];
                let c = e1.perp_dot(e2);
                if c.abs() < 1e-6 {
                    convex = false;
                    break;
                }
                if sign == 0.0 {
                    sign = c.signum();
                } else if c.signum() != sign {
                    convex = false;
                    break;
                }
            }
            if !convex {
                continue;
            }

            let uv_centroid = (quv[0] + quv[1] + quv[2] + quv[3]) * 0.25;
            let w_centroid = (qp[0] + qp[1] + qp[2] + qp[3]) * 0.25;
            let mut edges = Vec::with_capacity(4);
            let mut ok = true;
            for k in 0..4 {
                let kn = (k + 1) % 4;
                let is_bnd = edge_counts.get(&ekey(qk[k], qk[kn])).copied().unwrap_or(1) == 1;
                if let Some(ce) = build_clip_edge(
                    qp[k], qp[kn], quv[k], quv[kn], uv_centroid, w_centroid, ta.fn_unit, is_bnd,
                ) {
                    edges.push(ce);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                let mut uv_lo = Vec2::splat(f32::INFINITY);
                let mut uv_hi = Vec2::splat(f32::NEG_INFINITY);
                for q in quv {
                    uv_lo = uv_lo.min(q);
                    uv_hi = uv_hi.max(q);
                }
                paired[ti] = true;
                paired[tj] = true;
                merged = Some(PlanarFace {
                    tris: [ti, tj],
                    tri_count: 2,
                    edges,
                    uv_lo,
                    uv_hi,
                });
                break;
            }
        }
        if let Some(face) = merged {
            faces.push(face);
        }
    }

    for (ti, t) in tris.iter().enumerate() {
        if paired[ti] {
            continue;
        }
        let uv_centroid = (t.uv[0] + t.uv[1] + t.uv[2]) / 3.0;
        let w_centroid = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        let mut edges = Vec::with_capacity(3);
        for k in 0..3 {
            let kn = (k + 1) % 3;
            let is_bnd = edge_counts.get(&ekey(t.keys[k], t.keys[kn])).copied().unwrap_or(1) == 1;
            if let Some(ce) = build_clip_edge(
                t.p[k], t.p[kn], t.uv[k], t.uv[kn], uv_centroid, w_centroid, t.fn_unit, is_bnd,
            ) {
                edges.push(ce);
            }
        }
        if edges.len() == 3 {
            let uv_lo = t.uv[0].min(t.uv[1]).min(t.uv[2]);
            let uv_hi = t.uv[0].max(t.uv[1]).max(t.uv[2]);
            faces.push(PlanarFace { tris: [ti, ti], tri_count: 1, edges, uv_lo, uv_hi });
        }
    }
    faces
}

// =============================================================================
// Low-Level Winding-Safe Geometry Primitives
// =============================================================================

#[inline]
fn make_vertex(pos: Vec3, normal: Vec3, uv: [f32; 2], color: [f32; 4]) -> Vertex {
    let n = normal.normalize_or(Vec3::Z);
    Vertex {
        position: pos.into(),
        color,
        uv0: uv,
        uv1: uv,
        weights: [1.0; 2],
        wind: [0.0; 4],
        normal: n.into(),
    }
}

#[inline]
fn push_tri_oriented(out: &mut Vec<Vertex>, a: Vertex, b: Vertex, c: Vertex, out_hint: Vec3) {
    let pa = Vec3::from(a.position);
    let pb = Vec3::from(b.position);
    let pc = Vec3::from(c.position);
    let geo = (pb - pa).cross(pc - pa);
    if geo.length_squared() < 1e-12 {
        return;
    }
    let avg_n = Vec3::from(a.normal) + Vec3::from(b.normal) + Vec3::from(c.normal);
    let orient = if avg_n.length_squared() > 1e-4 { avg_n } else { out_hint };
    if geo.dot(orient) >= 0.0 {
        out.push(a);
        out.push(b);
        out.push(c);
    } else {
        out.push(a);
        out.push(c);
        out.push(b);
    }
}

#[inline]
fn push_quad_oriented(
    out: &mut Vec<Vertex>,
    v0: Vertex,
    v1: Vertex,
    v2: Vertex,
    v3: Vertex,
    out_hint: Vec3,
) {
    push_tri_oriented(out, v0, v1, v2, out_hint);
    push_tri_oriented(out, v0, v2, v3, out_hint);
}

#[inline]
fn grid_hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

// =============================================================================
// Chamfered Flat-Oval Woven Cedar Lath & Mitered Timber Frame Ring Builders
// =============================================================================

struct LathRing {
    verts: [Vec3; LATH_SIDES],
    norms: [Vec3; LATH_SIDES],
    /// Directional front (`+n`) and back (`-n`) vertex colors encoding crossing contact AO!
    color_front: [f32; 4],
    color_back: [f32; 4],
    color_edge: [f32; 4],
    dir: Vec3,
    u_tex: f32,
}

#[derive(Clone, Copy)]
struct WeaveKnot {
    uv: Vec2,
    /// Out-of-plane sinusoidal wave offset in units of `lath_thick` (`+1.18` OVER, `-1.18` UNDER).
    z_wave: f32,
    /// Derivative `dz_wave / d_along_uv` so the lath's surface normal tilts organically
    /// with the sinusoidal over/under arch slope!
    dz_slope: f32,
    /// Normalized crossing elevation in `[-1, +1]` (`+1` = arching proud on `+n`, `-1` = tucked under).
    ao_phase: f32,
}

#[allow(clippy::too_many_arguments)]
fn build_lath_ring(
    face: &PlanarFace,
    tris: &[TriSurf],
    knot: WeaveKnot,
    duv_tangent: Vec2,
    uv_width: f32,
    depth_mult: f32,
    is_frame: bool,
    boundary_edge: Option<usize>,
    u_tex: f32,
) -> LathRing {
    let s = face.eval(tris, knot.uv);
    let raw_dir = s.tu * duv_tangent.x + s.tv * duv_tangent.y;
    let dir = raw_dir.normalize_or(s.tu.normalize_or(Vec3::X));
    let ref_a = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
    let side = s.n.cross(dir).normalize_or(ref_a.cross(dir).normalize_or(Vec3::Y));

    let duv_len = duv_tangent.length().max(1e-5);
    let uv_perp = Vec2::new(-duv_tangent.y, duv_tangent.x) / duv_len;
    let perp_world = (s.tu * uv_perp.x + s.tv * uv_perp.y).length().clamp(0.35, 10.0);

    // Subtle organic hand-split cedar width variation (±4.5%) along woven strips
    let split_var = if is_frame {
        1.0
    } else {
        1.0 + 0.045 * (knot.uv.x * 15.1 + knot.uv.y * 19.7).sin()
    };
    let r_side = (0.5 * uv_width * perp_world * split_var).clamp(0.012, 0.28);

    // Wide flat-oval hand-split cedar strip (`thickness ≈ 0.28 × width`) vs proud square-hewn frame timber!
    let r_thick = if is_frame {
        (s.lath_thick * 2.55 * depth_mult).clamp(0.018, 0.135)
    } else {
        (s.lath_thick * depth_mult).min(r_side * 0.34).clamp(0.008, 0.048)
    };

    // Out-of-plane center shift along smooth surface normal `s.n` for genuine sinusoidal over/under relief!
    let center = s.pos + s.n * (knot.z_wave * s.lath_thick);

    // Tilt the lath's normal gently along the sinusoidal weave wave slope so highlights roll
    // organically across every woven arch crest!
    let along_world = raw_dir.length().max(0.25);
    let slope_rad = (knot.dz_slope * s.lath_thick / along_world).clamp(-0.42, 0.42);
    let n_wave = (s.n - dir * slope_rad).normalize_or(s.n);

    // Flat-oval chamfered cedar normal weights (`0.42 / 0.91` for broad woven strips;
    // slightly crisper `0.56 / 0.83` for hewn timber perimeter frames).
    let (ns_w, nn_w) = if is_frame { (0.56f32, 0.83f32) } else { (0.42f32, 0.91f32) };
    const CORNERS: [(f32, f32); LATH_SIDES] = [
        (1.0, 1.0),   // 0: front-right
        (-1.0, 1.0),  // 1: front-left
        (-1.0, -1.0), // 2: back-left
        (1.0, -1.0),  // 3: back-right
    ];

    let mut verts = [Vec3::ZERO; LATH_SIDES];
    let mut norms = [Vec3::Z; LATH_SIDES];
    for (k, &(sx, sy)) in CORNERS.iter().enumerate() {
        let mut p = center + side * (sx * r_side) + s.n * (sy * r_thick);
        let n_local = (side * (sx * ns_w) + n_wave * (sy * nn_w)).normalize_or(n_wave * sy);

        if let Some(ei) = boundary_edge {
            let edge = &face.edges[ei];
            if edge.is_boundary {
                let signed = (p - edge.world_p).dot(edge.world_inward);
                if signed < 0.0 {
                    let denom = dir.dot(edge.world_inward);
                    if denom.abs() > 0.22 {
                        let shift = (-signed / denom).clamp(-r_side * 1.5, r_side * 1.5);
                        p += dir * shift;
                    }
                    let rem = (p - edge.world_p).dot(edge.world_inward);
                    if rem < 0.0 {
                        p -= edge.world_inward * rem;
                    }
                }
            }
        }
        p = face.clamp_to_open_boundaries(p);
        verts[k] = p;
        norms[k] = n_local;
    }

    // Genuine directional crossing contact AO:
    // Front (`+n`) brightens on OVER crests (`ao_phase = +1 -> 1.07`) and darkens deeply
    // when tucked UNDER a crossing strip (`ao_phase = -1 -> 0.56`). Back (`-n`) is mirrored!
    let (front_ao, back_ao, edge_ao) = if is_frame {
        (1.02f32, 1.02f32, 0.86f32)
    } else {
        let f_ao = 0.82 + 0.25 * knot.ao_phase;
        let b_ao = 0.82 - 0.25 * knot.ao_phase;
        (f_ao.clamp(0.54, 1.08), b_ao.clamp(0.54, 1.08), 0.78f32)
    };
    let scale_col = |c: [f32; 4], m: f32| -> [f32; 4] {
        [(c[0] * m).min(1.25), (c[1] * m).min(1.25), (c[2] * m).min(1.25), 1.0]
    };

    LathRing {
        verts,
        norms,
        color_front: scale_col(s.color, front_ao),
        color_back: scale_col(s.color, back_ao),
        color_edge: scale_col(s.color, edge_ao),
        dir,
        u_tex,
    }
}

/// Emits a watertight 2-triangle cedar end-grain cap mapped into Atlas Band 3 (`v ∈ [0.80, 0.95]`).
fn emit_wood_cap(out: &mut Vec<Vertex>, ring: &LathRing, outward_dir: Vec3) {
    let n = outward_dir.normalize_or(ring.dir);
    let col = ring.color_edge;
    let v0 = make_vertex(ring.verts[0], n, [0.16, 0.81], col);
    let v1 = make_vertex(ring.verts[1], n, [0.34, 0.81], col);
    let v2 = make_vertex(ring.verts[2], n, [0.34, 0.94], col);
    let v3 = make_vertex(ring.verts[3], n, [0.16, 0.94], col);
    push_quad_oriented(out, v0, v1, v2, v3, n);
}

#[allow(clippy::too_many_arguments)]
fn emit_lath_segment(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    ka: WeaveKnot,
    kb: WeaveKnot,
    tan_a_hint: Vec2,
    tan_b_hint: Vec2,
    uv_width: f32,
    depth_mult: f32,
    is_frame: bool,
    v_band: (f32, f32),
    u_tex_start: f32,
) -> Option<f32> {
    let lo = ka.uv.min(kb.uv);
    let hi = ka.uv.max(kb.uv);
    if hi.x < face.uv_lo.x - 1e-4
        || lo.x > face.uv_hi.x + 1e-4
        || hi.y < face.uv_lo.y - 1e-4
        || lo.y > face.uv_hi.y + 1e-4
    {
        return None;
    }
    let (t_enter, t_exit, enter_edge, exit_edge) = face.clip_segment(ka.uv, kb.uv)?;
    if t_exit - t_enter < 1e-4 {
        return None;
    }

    let lerp_knot = |t: f32| -> WeaveKnot {
        WeaveKnot {
            uv: ka.uv + (kb.uv - ka.uv) * t,
            z_wave: ka.z_wave + (kb.z_wave - ka.z_wave) * t,
            dz_slope: ka.dz_slope + (kb.dz_slope - ka.dz_slope) * t,
            ao_phase: ka.ao_phase + (kb.ao_phase - ka.ao_phase) * t,
        }
    };
    let qa = lerp_knot(t_enter);
    let qb = lerp_knot(t_exit);
    let sa = face.eval(tris, qa.uv);
    let sb = face.eval(tris, qb.uv);
    let world_len = (sb.pos - sa.pos).length();
    if world_len < 0.012 {
        return None;
    }

    let seg_duv = kb.uv - ka.uv;
    let tan_a = if enter_edge.is_none() { tan_a_hint } else { seg_duv };
    let tan_b = if exit_edge.is_none() { tan_b_hint } else { seg_duv };
    let enter_bnd = enter_edge.filter(|&ei| face.edges[ei].is_boundary);
    let exit_bnd = exit_edge.filter(|&ei| face.edges[ei].is_boundary);

    let u_tex_a = u_tex_start;
    let u_tex_b = u_tex_a + world_len * WOOD_UV_PER_WORLD_UNIT;

    let r0 = build_lath_ring(face, tris, qa, tan_a, uv_width, depth_mult, is_frame, enter_bnd, u_tex_a);
    let r1 = build_lath_ring(face, tris, qb, tan_b, uv_width, depth_mult, is_frame, exit_bnd, u_tex_b);

    let (v_lo, v_hi) = v_band;
    for k in 0..LATH_SIDES {
        let kn = (k + 1) % LATH_SIDES;
        let (c0, c1, va, vb) = match k {
            0 => (r0.color_front, r1.color_front, v_lo, v_hi), // broad front face (`+n`)
            2 => (r0.color_back, r1.color_back, v_lo, v_hi),   // broad back face (`-n`)
            _ => {
                // Split cedar side edges sample the darkened bark/edge strip
                let vm0 = v_lo + (v_hi - v_lo) * 0.24;
                let vm1 = v_lo + (v_hi - v_lo) * 0.76;
                (r0.color_edge, r1.color_edge, vm0, vm1)
            }
        };
        let p00 = make_vertex(r0.verts[k], r0.norms[k], [r0.u_tex, va], c0);
        let p10 = make_vertex(r1.verts[k], r1.norms[k], [r1.u_tex, va], c1);
        let p11 = make_vertex(r1.verts[kn], r1.norms[kn], [r1.u_tex, vb], c1);
        let p01 = make_vertex(r0.verts[kn], r0.norms[kn], [r0.u_tex, vb], c0);
        let hint = (r0.norms[k] + r0.norms[kn] + r1.norms[k] + r1.norms[kn]).normalize_or(r0.norms[k]);
        push_quad_oriented(out, p00, p10, p11, p01, hint);
    }

    if enter_bnd.is_some() {
        emit_wood_cap(out, &r0, -r0.dir);
    }
    if exit_bnd.is_some() {
        emit_wood_cap(out, &r1, r1.dir);
    }
    Some(u_tex_b)
}

/// Emits a small proud chamfered wooden corner dowel/peg on Hero mitered timber corners.
fn emit_wood_peg_pair(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    s: &SurfSample,
    peg_radius: f32,
    frame_half_depth: f32,
) {
    let n = s.n;
    let tx = s.tu.normalize_or(Vec3::X);
    let mut ty = n.cross(tx).normalize_or(Vec3::Y);
    if ty.dot(s.tv) < 0.0 {
        ty = -ty;
    }
    let r = peg_radius.clamp(0.010, 0.055);
    let h = (r * 0.45).clamp(0.006, 0.028);
    // Atlas Band 3 right half (`cx = 0.75, cy = 0.875`, concentric wood-peg end grain!)
    const CX: f32 = 0.75;
    const CY: f32 = 0.875;
    const UV_R: f32 = 0.088;

    let c_base = [s.color[0] * 0.80, s.color[1] * 0.78, s.color[2] * 0.76, 1.0];
    let c_top = [s.color[0] * 1.02, s.color[1] * 1.00, s.color[2] * 0.96, 1.0];

    for side_sign in [1.0f32, -1.0f32] {
        let n_side = n * side_sign;
        let base_h = (frame_half_depth * 0.95) * side_sign;
        let peak_h = (frame_half_depth + h) * side_sign;
        let apex_p = face.clamp_to_open_boundaries(s.pos + n * peak_h);
        let apex_v = make_vertex(apex_p, n_side, [CX, CY], c_top);

        let mut ring = [Vertex {
            position: [0.0; 3],
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }; 4];
        for (k, slot) in ring.iter_mut().enumerate() {
            let ang = (k as f32 / 4.0) * TAU + 0.35;
            let (sa, ca) = ang.sin_cos();
            let rd = (tx * ca + ty * sa).normalize_or(tx);
            let bp = face.clamp_to_open_boundaries(s.pos + rd * r + n * base_h);
            let bn = (rd * 0.70 + n_side * 0.71).normalize_or(n_side);
            *slot = make_vertex(bp, bn, [CX + ca * UV_R, CY + sa * UV_R], c_base);
        }
        for k in 0..4 {
            push_tri_oriented(out, ring[k], ring[(k + 1) % 4], apex_v, n_side);
        }
    }
}

/// Preserves solid 3D wooden beam/post/frame triangles UV-mapped onto `mar_grid1.gf`'s
/// wooden border (`swamp_50` node 229, `raz_map` node 240, `swamp_60` nodes 97/107/108),
/// upgrading them to our 512×512 hewn cedar timber PBR band (`Band 2`) with stretch-free
/// world-space grain UVs and full vertex-color lighting inheritance.
fn emit_solid_wood_frame_tri(
    out: &mut Vec<Vertex>,
    p: [Vec3; 3],
    n_smooth: [Vec3; 3],
    fn_unit: Vec3,
    colors: [[f32; 4]; 3],
) {
    // Band 2: Hewn Swamp-Cedar Timber Frame (`v ∈ [0.524, 0.726]`)
    const V_LO: f32 = 0.528;
    const V_HI: f32 = 0.722;
    const V_MID: f32 = 0.625;
    const V_HALF: f32 = 0.088;

    // Align wood grain along the longest triangle edge (matches timber beam length cleanly!)
    let edges = [p[1] - p[0], p[2] - p[1], p[0] - p[2]];
    let longest = edges
        .into_iter()
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap_or(Vec3::X);
    let t_x = longest.normalize_or(Vec3::X);
    let t_y = fn_unit.cross(t_x).normalize_or(Vec3::Y);

    let mut verts = [Vertex {
        position: [0.0; 3],
        color: [1.0; 4],
        uv0: [0.0; 2],
        uv1: [0.0; 2],
        weights: [1.0; 2],
        wind: [0.0; 4],
        normal: [0.0, 0.0, 1.0],
    }; 3];
    for k in 0..3 {
        let rel = p[k] - p[0];
        let u = rel.dot(t_x) * WOOD_UV_PER_WORLD_UNIT;
        let v_off = (rel.dot(t_y) * 2.2).clamp(-1.0, 1.0);
        let v = (V_MID + v_off * V_HALF).clamp(V_LO, V_HI);
        let col = [
            colors[k][0].clamp(0.42, 1.25),
            colors[k][1].clamp(0.42, 1.25),
            colors[k][2].clamp(0.42, 1.25),
            1.0,
        ];
        verts[k] = make_vertex(p[k], n_smooth[k], [u, v], col);
    }
    push_tri_oriented(out, verts[0], verts[1], verts[2], fn_unit);
}

// =============================================================================
// Genuine Sinusoidal Over/Under Plain-Weave Lath Builder
// =============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum WickerLod {
    /// `<= 10` UV tiles: exact 4×4 sinusoidal 8-segment weave + hand-split wobble + wooden dowels.
    Hero,
    /// `10..=36` UV tiles: genuine 3×3 sinusoidal 4-segment over/under weave + deduped frames.
    Medium,
    /// `> 36` UV tiles: lean 3×3 alternating-depth cedar laths + deduped frames (`swamp_50 #03`).
    Mega,
}

/// Evaluates subtle rustic hand-split lateral wobble (`±0.014` UV, vanishing at tile
/// mortises `0.0` & `1.0` so strips stay cleanly anchored inside the mitered frame!).
#[inline]
fn rustic_wobble(tile_a: i32, tile_b: i32, strand_idx: usize, t01: f32, seed: u32) -> f32 {
    let env = (t01 * PI).sin().max(0.0);
    let h1 = grid_hash(tile_a * 5 + strand_idx as i32, tile_b, seed) - 0.5;
    let h2 = grid_hash(tile_a, tile_b * 5 + strand_idx as i32, seed + 41) - 0.5;
    env * (h1 * 0.022 + h2 * 0.014 * (t01 * TAU).sin())
}

/// Emits one genuine sinusoidal over/under woven cedar lath across a single UV tile `(tu, tv)`.
///
/// Weave equation matching `maraisbego/mar_grid1.gf` 1:1:
/// - Vertical lath `ci` at crossing index `s`: `z_wave = -amp * cos(PI * (s + ci))`
/// - Horizontal lath `ri` at crossing index `s`: `z_wave = +amp * cos(PI * (s + ri))`
/// At frame mortises `s = -0.5` and `s = N - 0.5`, `cos(...) = 0` so every strip tucks
/// cleanly dead-center into the mitered wooden perimeter frame!
#[allow(clippy::too_many_arguments)]
fn emit_woven_lath_in_tile(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    tu: i32,
    tv: i32,
    is_vertical: bool,
    strand_idx: usize,
    base_coord: f32,
    uv_width: f32,
    cross_coords: &[(f32, f32)],
    lod: WickerLod,
    u_phase: f32,
) -> usize {
    let n_cross = cross_coords.len();
    // Wave amplitude = `1.18 * lath_thick` -> strictly non-intersecting (`0.36 * lath_thick`
    // clearance between front & back surfaces of crossing laths — ZERO z-fighting!).
    const WAVE_AMP: f32 = 1.18;
    // Vertical laths use Band 1 (`[0.274, 0.476]`, richer roasted cedar weft);
    // Horizontal laths use Band 0 (`[0.024, 0.226]`, warm reddish-chestnut cedar warp).
    let v_band = if is_vertical { (0.274, 0.476) } else { (0.024, 0.476 - 0.250) };

    if lod == WickerLod::Mega {
        // Ultra-lean Mega LOD (`swamp_50 #03` 84 basket tiles): 2×2 wide flat-oval cedar
        // strips strictly depth-separated across the surface (`+0.88` vs `-0.88` in units of
        // `lath_thick`, half-thickness `0.78`) so zero crossings can ever overlap or z-fight,
        // keeping all 3 hanging wicker baskets comfortably below 8,000 triangles!
        let depth_sep = 0.78f32;
        let z_off = if is_vertical { 0.88f32 } else { -0.88f32 };
        let (ua, ub, tan) = if is_vertical {
            (
                Vec2::new(tu as f32 + base_coord, tv as f32 + 0.03),
                Vec2::new(tu as f32 + base_coord, tv as f32 + 0.97),
                Vec2::Y,
            )
        } else {
            (
                Vec2::new(tu as f32 + 0.03, tv as f32 + base_coord),
                Vec2::new(tu as f32 + 0.97, tv as f32 + base_coord),
                Vec2::X,
            )
        };
        let ka = WeaveKnot { uv: ua, z_wave: z_off, dz_slope: 0.0, ao_phase: z_off * 0.45 };
        let kb = WeaveKnot { uv: ub, z_wave: z_off, dz_slope: 0.0, ao_phase: z_off * 0.45 };
        return usize::from(
            emit_lath_segment(
                out, face, tris, ka, kb, tan, tan, uv_width, depth_sep, false, v_band, u_phase,
            )
            .is_some(),
        );
    }

    // Build exact sinusoidal over/under knot sequence for Hero (peak + midpoint inflection = 8 segs)
    // and Medium (mortise -> crossing peaks -> mortise = N + 1 = 4 segs).
    let mut knots: Vec<WeaveKnot> = Vec::with_capacity(n_cross * 2 + 2);
    let sign_base = if is_vertical { -1.0f32 } else { 1.0f32 };
    let wobble_seed = if is_vertical { 211 } else { 347 };
    let step_uv = 0.92 / (n_cross as f32);

    let push_knot = |knots: &mut Vec<WeaveKnot>, along_t: f32, s_param: f32| {
        let phase = PI * (s_param + strand_idx as f32);
        let c = phase.cos();
        let sn = phase.sin();
        let z_wave = sign_base * WAVE_AMP * c;
        let dz_slope = -sign_base * WAVE_AMP * (PI / step_uv) * sn;
        let ao_phase = sign_base * c;
        let wob = if lod == WickerLod::Hero {
            rustic_wobble(tu, tv, strand_idx, along_t, wobble_seed)
        } else {
            0.0
        };
        let uv = if is_vertical {
            Vec2::new(tu as f32 + base_coord + wob, tv as f32 + along_t)
        } else {
            Vec2::new(tu as f32 + along_t, tv as f32 + base_coord + wob)
        };
        knots.push(WeaveKnot { uv, z_wave, dz_slope, ao_phase });
    };

    // Start mortise tucked cleanly into outer wooden frame (`0.04`)
    push_knot(&mut knots, 0.04, -0.5);
    for (idx, &(cross_pos, _)) in cross_coords.iter().enumerate() {
        push_knot(&mut knots, cross_pos, idx as f32);
        // On Hero LOD, add exact midpoint inflection knot halfway between adjacent crossings
        // for silky continuous S-curve undulations!
        if lod == WickerLod::Hero && idx + 1 < n_cross {
            let mid = 0.5 * (cross_pos + cross_coords[idx + 1].0);
            push_knot(&mut knots, mid, idx as f32 + 0.5);
        }
    }
    // End mortise tucked cleanly into opposite outer wooden frame (`0.96`)
    push_knot(&mut knots, 0.96, n_cross as f32 - 0.5);

    let mut emitted = 0usize;
    let mut u_cursor = u_phase;
    for i in 0..(knots.len() - 1) {
        let d_cur = (knots[i + 1].uv - knots[i].uv).normalize_or(if is_vertical { Vec2::Y } else { Vec2::X });
        let tan_a = if i > 0 {
            let d_prev = (knots[i].uv - knots[i - 1].uv).normalize_or(d_cur);
            (d_prev + d_cur).normalize_or(d_cur)
        } else {
            d_cur
        };
        let tan_b = if i + 2 < knots.len() {
            let d_next = (knots[i + 2].uv - knots[i + 1].uv).normalize_or(d_cur);
            (d_cur + d_next).normalize_or(d_cur)
        } else {
            d_cur
        };
        if let Some(u_next) = emit_lath_segment(
            out,
            face,
            tris,
            knots[i],
            knots[i + 1],
            tan_a,
            tan_b,
            uv_width,
            1.0,
            false,
            v_band,
            u_cursor,
        ) {
            u_cursor = u_next;
            emitted += 1;
        }
    }
    emitted
}

// =============================================================================
// Top-Level Surface-Conforming 3D Woven Cedar / Wicker Trellis Generator
// =============================================================================

/// Generates the full surface-conforming 3D interlaced woven cedar/wicker trellis
/// mesh for an input triangle list `orig_verts` (e.g. a static `DrawData`'s vertices).
///
/// Automatically handles flat trellis gates (`swamp_50 #04`), framed panel windows
/// (`swamp_60 #02/#03`), curved arched awnings (`swamp_50 #02`), 7-sided suspended
/// wicker baskets (`swamp_60 #04`, `swamp_50 #03`), solid border-mapped 3D wooden
/// cage frames & corner posts (`swamp_50 #01`, `raz_map #01`, `swamp_60 #01`), and
/// opposite-facing back-to-back cards.
pub fn build_wicker_trellis_mesh(orig_verts: &[Vertex]) -> (Vec<Vertex>, WickerTrellisStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), WickerTrellisStats::default());
    }

    // 1. Parse valid triangles, preserve solid border-mapped 3D wooden beams/posts
    //    BEFORE backface dedup, and collapse coincident opposite-facing woven card pairs.
    let mut tris: Vec<TriSurf> = Vec::with_capacity(input_triangles);
    let mut solid_frames: Vec<([Vec3; 3], Vec3, [[f32; 4]; 3], [[i32; 3]; 3])> = Vec::new();
    let mut deduped_backfaces = 0usize;

    for tri in orig_verts.chunks_exact(3) {
        let p = [
            Vec3::from(tri[0].position),
            Vec3::from(tri[1].position),
            Vec3::from(tri[2].position),
        ];
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            continue;
        }
        let e1 = p[1] - p[0];
        let e2 = p[2] - p[0];
        let face_n = e1.cross(e2);
        let area2 = face_n.length();
        if area2 < 1e-6 {
            continue;
        }
        let fn_unit = face_n / area2;
        let area = area2 * 0.5;
        let centroid = (p[0] + p[1] + p[2]) / 3.0;

        let uv = [
            Vec2::from(tri[0].uv0),
            Vec2::from(tri[1].uv0),
            Vec2::from(tri[2].uv0),
        ];
        if !uv[0].is_finite() || !uv[1].is_finite() || !uv[2].is_finite() {
            continue;
        }
        let du1 = uv[1] - uv[0];
        let du2 = uv[2] - uv[0];
        let det_uv = du1.x * du2.y - du1.y * du2.x;
        let colors = [tri[0].color, tri[1].color, tri[2].color];
        let keys = [vkey(p[0]), vkey(p[1]), vkey(p[2])];

        // Preserve solid border-mapped 3D wooden beams/posts/surround frames FIRST!
        if is_solid_wood_frame_uv(uv, det_uv) {
            solid_frames.push((p, fn_unit, colors, keys));
            continue;
        }
        if det_uv.abs() < 1e-7 {
            continue;
        }

        let inv_det = 1.0 / det_uv;
        let dp_du = (e1 * du2.y - e2 * du1.y) * inv_det;
        let dp_dv = (e2 * du1.x - e1 * du2.x) * inv_det;
        if !dp_du.is_finite() || !dp_dv.is_finite() {
            continue;
        }
        let uv_lo = uv[0].min(uv[1]).min(uv[2]);
        let uv_hi = uv[0].max(uv[1]).max(uv[2]);

        let is_backface_dup = tris.iter().any(|prev| {
            prev.fn_unit.dot(fn_unit) < -0.92
                && (prev.centroid - centroid).length_squared() < 0.0625
                && (prev.area - area).abs() <= 0.18 * prev.area.max(area)
                && prev.uv_lo.x <= uv_hi.x + 0.25
                && prev.uv_hi.x >= uv_lo.x - 0.25
                && prev.uv_lo.y <= uv_hi.y + 0.25
                && prev.uv_hi.y >= uv_lo.y - 0.25
        });
        if is_backface_dup {
            deduped_backfaces += 1;
            continue;
        }

        tris.push(TriSurf {
            p,
            uv,
            color: colors,
            n_smooth: [fn_unit; 3],
            tu_smooth: [dp_du; 3],
            tv_smooth: [dp_dv; 3],
            fn_unit,
            area,
            centroid,
            uv_lo,
            uv_hi,
            dp_du,
            dp_dv,
            du1,
            du2,
            det_uv,
            keys,
        });
    }

    if tris.is_empty() && solid_frames.is_empty() {
        return (
            Vec::new(),
            WickerTrellisStats { input_triangles, deduped_backfaces, ..Default::default() },
        );
    }

    // 2. Weld smooth normals + UV-consistent smooth tangents across woven surface triangles.
    let mut edge_counts: HashMap<([i32; 3], [i32; 3]), u16> = HashMap::with_capacity(tris.len() * 2);
    let mut vert_tris: HashMap<[i32; 3], Vec<usize>> = HashMap::with_capacity(tris.len());
    let mut total_uv_area = 0.0f32;

    for (ti, t) in tris.iter().enumerate() {
        total_uv_area += 0.5 * t.det_uv.abs();
        for k in 0..3 {
            let kn = (k + 1) % 3;
            if t.keys[k] != t.keys[kn] {
                *edge_counts.entry(ekey(t.keys[k], t.keys[kn])).or_insert(0) += 1;
            }
            vert_tris.entry(t.keys[k]).or_default().push(ti);
        }
    }

    let mut smooth_n = vec![[Vec3::Z; 3]; tris.len()];
    let mut smooth_tu = vec![[Vec3::X; 3]; tris.len()];
    let mut smooth_tv = vec![[Vec3::Y; 3]; tris.len()];
    for (ti, t) in tris.iter().enumerate() {
        let du_len = t.dp_du.length().max(1e-5);
        let dv_len = t.dp_dv.length().max(1e-5);
        for k in 0..3 {
            let mut n_acc = Vec3::ZERO;
            let mut tu_acc = Vec3::ZERO;
            let mut tv_acc = Vec3::ZERO;
            let mut t_wsum = 0.0f32;
            if let Some(nbrs) = vert_tris.get(&t.keys[k]) {
                for &ni in nbrs {
                    let nb = &tris[ni];
                    if nb.fn_unit.dot(t.fn_unit) > SMOOTH_NORMAL_COS {
                        n_acc += nb.fn_unit * nb.area;
                        let n_du_len = nb.dp_du.length().max(1e-5);
                        let n_dv_len = nb.dp_dv.length().max(1e-5);
                        if nb.dp_du.dot(t.dp_du) > 0.30 * n_du_len * du_len
                            && nb.dp_dv.dot(t.dp_dv) > 0.30 * n_dv_len * dv_len
                        {
                            tu_acc += nb.dp_du * nb.area;
                            tv_acc += nb.dp_dv * nb.area;
                            t_wsum += nb.area;
                        }
                    }
                }
            }
            smooth_n[ti][k] = n_acc.normalize_or(t.fn_unit);
            if t_wsum > 1e-6 {
                smooth_tu[ti][k] = tu_acc / t_wsum;
                smooth_tv[ti][k] = tv_acc / t_wsum;
            } else {
                smooth_tu[ti][k] = t.dp_du;
                smooth_tv[ti][k] = t.dp_dv;
            }
        }
    }
    for (ti, t) in tris.iter_mut().enumerate() {
        t.n_smooth = smooth_n[ti];
        t.tu_smooth = smooth_tu[ti];
        t.tv_smooth = smooth_tv[ti];
    }

    // 3. Merge coplanar triangle pairs into convex quads & choose adaptive lean LOD tier.
    let faces = build_planar_faces(&tris, &edge_counts);
    let lod = if total_uv_area > 36.0 {
        WickerLod::Mega
    } else if total_uv_area > 10.0 {
        WickerLod::Medium
    } else {
        WickerLod::Hero
    };

    let (cols, rows): (&[(f32, f32)], &[(f32, f32)]) = match lod {
        WickerLod::Hero => (&HERO_COLS, &HERO_ROWS),
        WickerLod::Medium => (&LOD3_COLS, &LOD3_ROWS),
        WickerLod::Mega => (&LOD2_COLS, &LOD2_ROWS),
    };

    let mut out: Vec<Vertex> = Vec::with_capacity(
        ((total_uv_area * 560.0) as usize).clamp(512, 24_000) + solid_frames.len() * 3,
    );
    let mut emitted_frames: HashSet<[i32; 3]> = HashSet::with_capacity(faces.len() * 4);
    let mut emitted_pegs: HashSet<[i32; 3]> = HashSet::with_capacity(64);
    let mut lath_segments = 0usize;
    let mut frame_segments = 0usize;

    // 4. Emit mitered cedar perimeter frame mullions & genuine sinusoidal woven laths.
    for face in &faces {
        let tu_min = face.uv_lo.x.floor() as i32;
        let tu_max = (face.uv_hi.x - 1e-4).floor() as i32;
        let tv_min = face.uv_lo.y.floor() as i32;
        let tv_max = (face.uv_hi.y - 1e-4).floor() as i32;

        if (tu_max - tu_min) > 80 || (tv_max - tv_min) > 80 {
            continue;
        }

        // --- Mitered outer wooden frame mullions at integer tile boundaries (`u ∈ Z`, `v ∈ Z`) ---
        // Deduplicated by clipped 3D segment midpoint so adjacent curved basket facets sharing
        // `u=1 <-> u=0` emit one clean solid cedar rib instead of overlapping doubles!
        // Vertical mullions sit slightly prouder (`1.04`) than horizontal rails (`0.96`) so corners never z-fight.
        const FRAME_BAND: (f32, f32) = (0.524, 0.726); // Band 2: Hewn Cedar Timber Frame
        for tu in tu_min..=(tu_max + 1) {
            let u_line = tu as f32;
            if u_line < face.uv_lo.x - 0.03 || u_line > face.uv_hi.x + 0.03 {
                continue;
            }
            let a = Vec2::new(u_line, face.uv_lo.y - 0.05);
            let b = Vec2::new(u_line, face.uv_hi.y + 0.05);
            if let Some((te, tx, _, _)) = face.clip_segment(a, b) {
                let mid_uv = a + (b - a) * (0.5 * (te + tx));
                let mid_p = face.eval(&tris, mid_uv).pos;
                let fkey = [
                    (mid_p.x * FRAME_DEDUP_SCALE).round() as i32,
                    (mid_p.y * FRAME_DEDUP_SCALE).round() as i32,
                    (mid_p.z * FRAME_DEDUP_SCALE).round() as i32,
                ];
                if emitted_frames.insert(fkey) {
                    let ka = WeaveKnot { uv: a, z_wave: 0.0, dz_slope: 0.0, ao_phase: 0.0 };
                    let kb = WeaveKnot { uv: b, z_wave: 0.0, dz_slope: 0.0, ao_phase: 0.0 };
                    let phase = grid_hash(tu, 0, 509);
                    if emit_lath_segment(
                        &mut out, face, &tris, ka, kb, Vec2::Y, Vec2::Y, 0.112, 1.04, true,
                        FRAME_BAND, phase,
                    )
                    .is_some()
                    {
                        frame_segments += 1;
                    }
                }
            }
        }
        for tv in tv_min..=(tv_max + 1) {
            let v_line = tv as f32;
            if v_line < face.uv_lo.y - 0.03 || v_line > face.uv_hi.y + 0.03 {
                continue;
            }
            let a = Vec2::new(face.uv_lo.x - 0.05, v_line);
            let b = Vec2::new(face.uv_hi.x + 0.05, v_line);
            if let Some((te, tx, _, _)) = face.clip_segment(a, b) {
                let mid_uv = a + (b - a) * (0.5 * (te + tx));
                let mid_p = face.eval(&tris, mid_uv).pos;
                let fkey = [
                    (mid_p.x * FRAME_DEDUP_SCALE).round() as i32,
                    (mid_p.y * FRAME_DEDUP_SCALE).round() as i32,
                    (mid_p.z * FRAME_DEDUP_SCALE).round() as i32,
                ];
                if emitted_frames.insert(fkey) {
                    let ka = WeaveKnot { uv: a, z_wave: 0.0, dz_slope: 0.0, ao_phase: 0.0 };
                    let kb = WeaveKnot { uv: b, z_wave: 0.0, dz_slope: 0.0, ao_phase: 0.0 };
                    let phase = grid_hash(0, tv, 613);
                    if emit_lath_segment(
                        &mut out, face, &tris, ka, kb, Vec2::X, Vec2::X, 0.112, 0.96, true,
                        FRAME_BAND, phase,
                    )
                    .is_some()
                    {
                        frame_segments += 1;
                    }
                }
            }
        }

        // --- Interlaced Sinusoidal Woven Cedar Laths per UV Tile ---
        for tv in tv_min..=tv_max {
            for tu in tu_min..=tu_max {
                // Quick tile overlap check against face UV AABB
                if (tu + 1) as f32 <= face.uv_lo.x - 1e-4
                    || tu as f32 >= face.uv_hi.x + 1e-4
                    || (tv + 1) as f32 <= face.uv_lo.y - 1e-4
                    || tv as f32 >= face.uv_hi.y + 1e-4
                {
                    continue;
                }

                // Vertical cedar laths (Band 1: roasted cedar weft)
                for (ci, &(col_u, col_w)) in cols.iter().enumerate() {
                    let phase = grid_hash(tu * 7 + ci as i32, tv * 5, 733);
                    lath_segments += emit_woven_lath_in_tile(
                        &mut out, face, &tris, tu, tv, true, ci, col_u, col_w, rows, lod, phase,
                    );
                }

                // Horizontal cedar laths (Band 0: warm chestnut cedar warp)
                for (ri, &(row_v, row_w)) in rows.iter().enumerate() {
                    let phase = grid_hash(tu * 5, tv * 7 + ri as i32, 857);
                    lath_segments += emit_woven_lath_in_tile(
                        &mut out, face, &tris, tu, tv, false, ri, row_v, row_w, cols, lod, phase,
                    );
                }

                // Hero-only rustic wooden joinery pegs at mitered frame corners
                if lod == WickerLod::Hero {
                    for &(du, dv) in &[(0.032f32, 0.032f32), (0.968, 0.032), (0.032, 0.968), (0.968, 0.968)] {
                        let q = Vec2::new(tu as f32 + du, tv as f32 + dv);
                        if face.contains_uv(q, 1e-4) {
                            let s = face.eval(&tris, q);
                            let pkey = [
                                (s.pos.x * FRAME_DEDUP_SCALE).round() as i32,
                                (s.pos.y * FRAME_DEDUP_SCALE).round() as i32,
                                (s.pos.z * FRAME_DEDUP_SCALE).round() as i32,
                            ];
                            if emitted_pegs.insert(pkey) {
                                let frame_h = (s.lath_thick * 2.55 * 1.04).clamp(0.018, 0.135);
                                let peg_r = (0.018 * s.iso_scale).clamp(0.012, 0.048);
                                emit_wood_peg_pair(&mut out, face, &s, peg_r, frame_h);
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Preserve solid border-mapped 3D wooden beams/posts/surround frames with welded crease normals.
    if !solid_frames.is_empty() {
        let mut frame_vert_tris: HashMap<[i32; 3], Vec<usize>> = HashMap::with_capacity(solid_frames.len());
        for (fi, &(_, _, _, keys)) in solid_frames.iter().enumerate() {
            for k in keys {
                frame_vert_tris.entry(k).or_default().push(fi);
            }
        }
        for &(p, fn_unit, colors, keys) in &solid_frames {
            let mut n_sm = [fn_unit; 3];
            for k in 0..3 {
                let mut acc = Vec3::ZERO;
                if let Some(nbrs) = frame_vert_tris.get(&keys[k]) {
                    for &ni in nbrs {
                        let nb_n = solid_frames[ni].1;
                        // Keep crisp timber beam corners (`cos(45°) = 0.707`) while smoothing curved posts
                        if nb_n.dot(fn_unit) > 0.707 {
                            acc += nb_n;
                        }
                    }
                }
                n_sm[k] = acc.normalize_or(fn_unit);
            }
            emit_solid_wood_frame_tri(&mut out, p, n_sm, fn_unit, colors);
        }
    }

    let stats = WickerTrellisStats {
        input_triangles,
        deduped_backfaces,
        solid_frame_triangles: solid_frames.len(),
        merged_faces: faces.len(),
        lath_segments,
        frame_segments,
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 4-Band Procedural PBR Woven Swamp-Cedar & Wicker Atlas
//   Band 0 [y =   0..128]: Split Woven Cedar Warp Laths (warm chestnut, U-seamless)
//   Band 1 [y = 128..256]: Split Woven Cedar Weft Laths (roasted mahogany-cedar, U-seamless)
//   Band 2 [y = 256..384]: Hewn Swamp-Cedar Timber Frames & Corner Posts (U-seamless)
//   Band 3 [y = 384..512]: Cut Cedar End-Grain Caps (L) & Concentric Wooden Pegs (R)
// =============================================================================

#[inline]
fn vnoise_periodic(x: f32, y: f32, period_x: i32, period_y: i32, seed: u32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let tx = x - fx;
    let ty = y - fy;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let x0 = ix.rem_euclid(period_x);
    let x1 = (ix + 1).rem_euclid(period_x);
    let y0 = iy.rem_euclid(period_y);
    let y1 = (iy + 1).rem_euclid(period_y);
    let c00 = grid_hash(x0, y0, seed);
    let c10 = grid_hash(x1, y0, seed);
    let c01 = grid_hash(x0, y1, seed);
    let c11 = grid_hash(x1, y1, seed);
    let a = c00 + (c10 - c00) * sx;
    let b = c01 + (c11 - c01) * sx;
    a + (b - a) * sy
}

#[inline]
fn fbm_periodic(u: f32, v: f32, freq_x: i32, freq_y: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut fx = freq_x;
    let mut fy = freq_y;
    for oct in 0..octaves {
        sum += vnoise_periodic(u * fx as f32, v * fy as f32, fx, fy, seed + oct * 47) * amp;
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-6)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Evaluates hand-split swamp cedar / wicker lath wood grain (`Band 0` warm chestnut warp
/// or `Band 1` slightly richer roasted mahogany-cedar weft) matched 1:1 to `mar_grid1.gf`.
fn eval_split_cedar_lath(lu: f32, lv: f32, is_weft: bool) -> (f32, [f32; 3], f32, f32) {
    let seed = if is_weft { 211 } else { 53 };
    let warp_n = fbm_periodic(lu, lv, 4, 3, 3, seed);
    // Elongated split cedar wood fibers running cleanly along strip length `lu`
    let fibers = fbm_periodic(lu, lv + (warp_n - 0.5) * 0.14, 6, 36, 4, seed + 29);
    let fine_splinter = fbm_periodic(lu, lv, 14, 64, 2, seed + 71);
    let cathedral = ((lv * 7.0 + warp_n * 3.8 + (lu * TAU).sin() * 0.35) * PI).sin() * 0.5 + 0.5;

    // Gentle flat-oval rounded-split profile across `lv` with darker chamfered bark edges
    let dc = (lv - 0.5) * 2.0;
    let oval_crown = (1.0 - (dc * 0.90).powi(2)).max(0.0).sqrt();
    let edge_bark = smoothstep(0.76, 0.98, dc.abs());
    let fiber_groove = smoothstep(0.32, 0.14, fibers * 0.72 + fine_splinter * 0.28);

    // Subtle organic wood knot/burl dimple (1 per repeat)
    let kd_u = ((lu - if is_weft { 0.64 } else { 0.32 } + 0.5).rem_euclid(1.0) - 0.5) * 4.5;
    let kd_v = (lv - if is_weft { 0.44 } else { 0.56 }) * 7.5;
    let knot_r = kd_u.hypot(kd_v);
    let knot = (1.0 - smoothstep(0.10, 0.75, knot_r)) * 0.65;

    let h = 1.15 * oval_crown + 0.34 * fibers + 0.18 * cathedral + 0.12 * fine_splinter
        - 0.34 * fiber_groove
        - 0.22 * edge_bark
        - 0.26 * knot;

    // Palette matched directly to measured `maraisbego/mar_grid1.gf` RGB!
    let (dark_crevice, mid_cedar, warm_heart, crest_amber) = if is_weft {
        // Slightly deeper roasted chestnut-mahogany weft strip
        ([0.150, 0.068, 0.044], [0.385, 0.188, 0.122], [0.535, 0.305, 0.195], [0.645, 0.415, 0.275])
    } else {
        // Warm reddish swamp-cedar warp strip
        ([0.168, 0.078, 0.050], [0.435, 0.222, 0.145], [0.585, 0.348, 0.225], [0.690, 0.460, 0.310])
    };

    let grain_t = smoothstep(0.18, 0.85, fibers * 0.58 + cathedral * 0.42);
    let mut col = mix3(mid_cedar, warm_heart, grain_t);
    col = mix3(col, crest_amber, smoothstep(0.60, 0.96, oval_crown) * (0.40 + 0.45 * fine_splinter));
    col = mix3(col, dark_crevice, (fiber_groove * 0.72 + edge_bark * 0.68 + knot * 0.65).min(0.88));

    // Genuine organic matte wood PBR: metallic ≈ 0.02, roughness 0.58 (burnished crest) .. 0.84 (fiber crevice)
    let metallic = 0.02f32;
    let roughness = (0.64 - smoothstep(0.65, 0.96, oval_crown) * 0.06 + fiber_groove * 0.15
        + edge_bark * 0.10
        + knot * 0.08
        + (1.0 - fine_splinter) * 0.06)
        .clamp(0.58, 0.84);
    (h, col, metallic, roughness)
}

/// Band 2: Adze-hewn swamp-cedar timber frames, mullions, and preserved 3D corner posts.
fn eval_hewn_timber_frame(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let warp_n = fbm_periodic(lu, lv, 4, 3, 3, 401);
    let plank_grain = fbm_periodic(lu, lv + (warp_n - 0.5) * 0.10, 6, 28, 4, 439);
    let adze_cut = fbm_periodic(lu, lv, 12, 8, 3, 479);
    let micro = fbm_periodic(lu, lv, 24, 48, 2, 521);

    let edge_dist = lv.min(1.0 - lv);
    let chamfer_slope = smoothstep(0.0, 0.15, edge_dist);
    let chamfer_hi = (1.0 - smoothstep(0.02, 0.14, edge_dist)) * (0.55 + 0.45 * plank_grain);
    let split_crack = smoothstep(0.24, 0.10, plank_grain * 0.75 + micro * 0.25);

    let h = 1.28 * chamfer_slope + 0.30 * plank_grain + 0.22 * adze_cut + 0.10 * micro
        - 0.38 * split_crack;

    // Warm golden-tan hewn border timber matching `mar_grid1.gf`'s mitered wood frame!
    let dark_groove = [0.175, 0.095, 0.058];
    let hewn_cedar = [0.455, 0.268, 0.168];
    let weathered_ochre = [0.635, 0.445, 0.285];
    let worn_bevel = [0.725, 0.545, 0.365];

    let mut col = mix3(hewn_cedar, weathered_ochre, smoothstep(0.22, 0.84, plank_grain * 0.6 + adze_cut * 0.4));
    col = mix3(col, worn_bevel, chamfer_hi * 0.58);
    col = mix3(col, dark_groove, split_crack * 0.78);

    let metallic = 0.02f32;
    let roughness = (0.68 - chamfer_hi * 0.08 + split_crack * 0.15 + (1.0 - micro) * 0.06)
        .clamp(0.58, 0.84);
    (h, col, metallic, roughness)
}

/// Band 3: Cut cedar end-grain caps (left half) and concentric wooden dowel pegs (right half).
fn eval_end_grain_and_peg(x: usize, y: usize, band_h: usize) -> (f32, [f32; 3], f32, f32) {
    let is_peg = x >= 256;
    let cx = if is_peg { 384.0f32 } else { 128.0f32 };
    let cy = band_h as f32 * 0.5;
    let rad_px = 45.0f32;
    let dx = (x as f32 + 0.5 - cx) / rad_px;
    let dy = (y as f32 + 0.5 - cy) / rad_px;
    let r = dx.hypot(dy);
    let ang = dy.atan2(dx);

    let lu = ((x % 256) as f32 + 0.5) / 256.0;
    let lv = (y as f32 + 0.5) / band_h as f32;
    let n = fbm_periodic(lu, lv, 12, 8, 3, if is_peg { 701 } else { 619 });

    // Concentric cedar growth rings + tiny radial seasoning checks
    let rings = ((r * 14.0 + n * 2.2) * PI).sin() * 0.5 + 0.5;
    let check_crack = smoothstep(0.92, 0.99, (ang * 5.0 + n * 1.4).sin().abs()) * smoothstep(0.15, 0.85, r);
    let dome = if is_peg {
        let rc = (r * 0.92).min(1.0);
        (1.0 - rc * rc).max(0.0).sqrt() * 1.85
    } else {
        0.0
    };
    let collar_ao = if is_peg { 1.0 - 0.58 * smoothstep(0.76, 1.02, r) } else { 1.0 };

    let h = dome + 0.28 * rings + 0.16 * n - 0.34 * check_crack;
    let mut col = mix3([0.24, 0.12, 0.075], [0.56, 0.35, 0.22], smoothstep(0.15, 0.85, rings * 0.65 + n * 0.35));
    col = mix3(col, [0.14, 0.068, 0.042], check_crack * 0.72);
    for c in &mut col {
        *c = (*c * collar_ao).clamp(0.04, 0.92);
    }

    let metallic = 0.02f32;
    let roughness = (0.70 + check_crack * 0.12 + (1.0 - n) * 0.08).clamp(0.58, 0.84);
    (h, col, metallic, roughness)
}

/// Synthesizes the 512×512 pure-Rust 4-band PBR albedo and DirectX `-Y` Sobel
/// tangent-space normal + metallic + roughness atlas for 3D woven cedar trellises.
pub fn build_wicker_trellis_pbr_textures() -> WickerTrellisPbrTextures {
    let size = WICKER_TRELLIS_ATLAS_SIZE as usize;
    let band_h = size / 4; // 128 px per band

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * band_h];
    let mut metals = vec![0.0f32; size * band_h];
    let mut roughs = vec![0.0f32; size * band_h];

    let pad = 6.0f32;
    let inner_h = band_h as f32 - 2.0 * pad;

    for band in 0..4usize {
        let y0 = band * band_h;
        let wrap_u = band < 3; // Bands 0, 1, 2 tile seamlessly along cedar strip/timber length U!

        for y in 0..band_h {
            let lv = ((y as f32 + 0.5 - pad) / inner_h).clamp(0.0, 1.0);
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, met, rgh) = match band {
                    0 => eval_split_cedar_lath(lu, lv, false),
                    1 => eval_split_cedar_lath(lu, lv, true),
                    2 => eval_hewn_timber_frame(lu, lv),
                    _ => eval_end_grain_and_peg(x, y, band_h),
                };
                let li = y * size + x;
                heights[li] = h;
                metals[li] = met;
                roughs[li] = rgh;

                let gi = ((y0 + y) * size + x) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive (`PbrCharacter` baked mode)
            }
        }

        // DirectX `-Y` Sobel tangent-space normals (`nx = -dH/du`, `ny = -dH/dv`).
        let strength = match band {
            0 | 1 => 4.2, // split cedar wood fibers & flat-oval crown bevel
            2 => 4.4,     // adze-hewn cedar frame chamfers & wood grain
            _ => 4.0,     // concentric end-grain rings & domed wood pegs
        };

        for y in 0..band_h {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(band_h - 1);
            for x in 0..size {
                let (xm, xp) = if wrap_u {
                    (if x == 0 { size - 1 } else { x - 1 }, if x + 1 == size { 0 } else { x + 1 })
                } else {
                    let (lo_x, hi_x) = if x < 256 { (0, 255) } else { (256, size - 1) };
                    (if x <= lo_x { lo_x } else { x - 1 }, if x >= hi_x { hi_x } else { x + 1 })
                };

                let tl = heights[ym * size + xm];
                let t = heights[ym * size + x];
                let tr = heights[ym * size + xp];
                let l = heights[y * size + xm];
                let r = heights[y * size + xp];
                let bl = heights[yp * size + xm];
                let b = heights[yp * size + x];
                let br = heights[yp * size + xp];

                let dh_dx = ((tr + 2.0 * r + br) - (tl + 2.0 * l + bl)) * 0.125;
                let dh_dy = ((bl + 2.0 * b + br) - (tl + 2.0 * t + tr)) * 0.125;

                let mut n = Vec3::new(-dh_dx * strength, -dh_dy * strength, 1.0).normalize();
                let xy2 = n.x * n.x + n.y * n.y;
                if xy2 > 0.88 {
                    let s = (0.88 / xy2).sqrt();
                    let nx = n.x * s;
                    let ny = n.y * s;
                    n = Vec3::new(nx, ny, (1.0 - nx * nx - ny * ny).max(0.0).sqrt());
                }

                let li = y * size + x;
                let gi = ((y0 + y) * size + x) * 4;
                pbr[gi] = to_u8(n.x * 0.5 + 0.5);
                pbr[gi + 1] = to_u8(n.y * 0.5 + 0.5);
                pbr[gi + 2] = to_u8(metals[li]);
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    WickerTrellisPbrTextures {
        albedo_emissive: Image {
            width: WICKER_TRELLIS_ATLAS_SIZE,
            height: WICKER_TRELLIS_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: WICKER_TRELLIS_ATLAS_SIZE,
            height: WICKER_TRELLIS_ATLAS_SIZE,
            rgba: pbr,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_vert(p: Vec3, uv: [f32; 2], n: Vec3) -> Vertex {
        Vertex {
            position: p.into(),
            color: [0.94, 0.90, 0.84, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize().into(),
        }
    }

    fn build_panel(u_tiles: f32, v_tiles: f32, w: f32, h: f32) -> Vec<Vertex> {
        let p00 = Vec3::new(0.0, 0.0, 0.0);
        let p10 = Vec3::new(w, 0.0, 0.0);
        let p11 = Vec3::new(w, 0.0, h);
        let p01 = Vec3::new(0.0, 0.0, h);
        let n = Vec3::Y;
        vec![
            mk_vert(p00, [0.0, 0.0], n),
            mk_vert(p10, [u_tiles, 0.0], n),
            mk_vert(p11, [u_tiles, v_tiles], n),
            mk_vert(p00, [0.0, 0.0], n),
            mk_vert(p11, [u_tiles, v_tiles], n),
            mk_vert(p01, [0.0, v_tiles], n),
        ]
    }

    fn assert_valid_wicker_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32) {
        assert!(!mesh.is_empty(), "expected non-empty generated 3D wicker mesh");
        assert_eq!(mesh.len() % 3, 0, "vertex count must be a multiple of 3");
        let pad_v = Vec3::splat(pad);
        let mut flipped = 0usize;
        for v in mesh {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "non-finite vertex position: {p:?}");
            assert!(n.is_finite(), "non-finite vertex normal: {n:?}");
            assert!(
                (n.length() - 1.0).abs() < 1e-3,
                "non-unit vertex normal len={}",
                n.length()
            );
            assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite());
            assert!(
                (0.01..=0.99).contains(&v.uv0[1]),
                "atlas V coordinate escaped safe band margin: {:?}",
                v.uv0
            );
            assert!(
                p.cmpge(src_lo - pad_v).all() && p.cmple(src_hi + pad_v).all(),
                "vertex {p:?} escaped surface bounds ({src_lo:?}..{src_hi:?}) + {pad}"
            );
        }
        for tri in mesh.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "degenerate output triangle");
            let avg_n = (Vec3::from(tri[0].normal)
                + Vec3::from(tri[1].normal)
                + Vec3::from(tri[2].normal))
            .normalize_or_zero();
            if gn.dot(avg_n) < -1e-4 {
                flipped += 1;
            }
        }
        assert_eq!(flipped, 0, "expected 100% outward-facing CCW winding");
    }

    #[test]
    fn texture_matcher_identifies_mar_grid1_only() {
        assert!(is_wicker_trellis_texture("maraisbego/mar_grid1.gf"));
        assert!(is_wicker_trellis_texture("MARAISBEGO\\MAR_GRID1.TGA"));
        assert!(is_wicker_trellis_texture("textures/maraisbego/mar_grid1.gf"));

        assert!(!is_wicker_trellis_texture("maraisbego/raz_grid.gf"));
        assert!(!is_wicker_trellis_texture("maraisbego/mar_grid2.gf"));
        assert!(!is_wicker_trellis_texture("templeptz/ptz_grid.gf"));
        assert!(!is_wicker_trellis_texture("tower/tow_grid.gf"));
        assert!(!is_wicker_trellis_texture("factory/fac_railings.gf"));
        assert!(!is_wicker_trellis_texture("other/mar_grid1.gf"));
    }

    #[test]
    fn hero_4x4_sinusoidal_weave_panel_has_genuine_over_under_relief_and_ao() {
        // Mirrors `swamp_50 #04` (`1 × 2` UV tiles, `2.6 × 4.1` world units).
        let src = build_panel(1.0, 2.0, 2.6, 4.1);
        let (mesh, stats) = build_wicker_trellis_mesh(&src);
        assert_eq!(stats.input_triangles, 2);
        assert_eq!(stats.merged_faces, 1);
        assert!(
            (800..=2_200).contains(&stats.output_triangles),
            "expected lean Hero 1x2 4x4 woven panel, got {} tris",
            stats.output_triangles
        );
        assert_valid_wicker_mesh(&mesh, Vec3::ZERO, Vec3::new(2.6, 0.0, 4.1), 0.25);

        // Verify genuine out-of-plane 3D weave relief (Y spread > 0.05u) AND directional crossing AO!
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_lum, mut max_lum) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &mesh {
            min_y = min_y.min(v.position[1]);
            max_y = max_y.max(v.position[1]);
            min_lum = min_lum.min(v.color[0]);
            max_lum = max_lum.max(v.color[0]);
        }
        assert!(max_y - min_y > 0.06, "expected 3D sinusoidal weave relief, got Y span {}", max_y - min_y);
        assert!(max_lum - min_lum > 0.25, "expected directional crossing contact AO, got {min_lum}..{max_lum}");
    }

    #[test]
    fn solid_border_beams_and_backface_cards_are_handled_cleanly() {
        let mut src = build_panel(1.0, 1.0, 3.0, 3.0);
        // Coincident reversed back-face card 3 cm away
        let off = Vec3::new(0.0, 0.03, 0.0);
        src.extend_from_slice(&[
            mk_vert(Vec3::new(0.0, 0.0, 0.0) + off, [0.0, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(3.0, 0.0, 3.0) + off, [1.0, 1.0], -Vec3::Y),
            mk_vert(Vec3::new(3.0, 0.0, 0.0) + off, [1.0, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(0.0, 0.0, 0.0) + off, [0.0, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(0.0, 0.0, 3.0) + off, [0.0, 1.0], -Vec3::Y),
            mk_vert(Vec3::new(3.0, 0.0, 3.0) + off, [1.0, 1.0], -Vec3::Y),
        ]);
        // Two opposing solid border-mapped 3D surround frame triangles (`u ∈ [0.95..1.0]`, 0.20u apart)
        src.extend_from_slice(&[
            mk_vert(Vec3::new(3.0, -0.10, 0.0), [0.95, 0.0], Vec3::Y),
            mk_vert(Vec3::new(3.2, -0.10, 0.0), [1.00, 0.0], Vec3::Y),
            mk_vert(Vec3::new(3.2, -0.10, 3.0), [1.00, 1.0], Vec3::Y),
            mk_vert(Vec3::new(3.0, 0.10, 0.0), [0.95, 0.0], -Vec3::Y),
            mk_vert(Vec3::new(3.2, 0.10, 3.0), [1.00, 1.0], -Vec3::Y),
            mk_vert(Vec3::new(3.2, 0.10, 0.0), [1.00, 0.0], -Vec3::Y),
        ]);
        // Degenerate-UV solid frame sliver (`swamp_60` nodes 107/108 style)
        src.extend_from_slice(&[
            mk_vert(Vec3::new(0.0, 0.0, 3.0), [0.52, 0.005], Vec3::Z),
            mk_vert(Vec3::new(3.0, 0.0, 3.0), [0.98, 0.005], Vec3::Z),
            mk_vert(Vec3::new(3.0, 0.15, 3.0), [0.98, 0.005], Vec3::Z),
        ]);

        let (mesh, stats) = build_wicker_trellis_mesh(&src);
        assert_eq!(stats.deduped_backfaces, 2);
        assert_eq!(stats.solid_frame_triangles, 3, "solid wooden beams & degUV frames must be preserved");
        assert_valid_wicker_mesh(&mesh, Vec3::new(0.0, -0.10, 0.0), Vec3::new(3.2, 0.15, 3.0), 0.25);
    }

    #[test]
    fn mega_lod_keeps_84_tile_swamp50_baskets_under_8k_tris() {
        // Mirrors `swamp_50 #03`: 84 separate 1×1 tiles!
        let mut src = Vec::with_capacity(84 * 6);
        for k in 0..84 {
            let ox = (k % 12) as f32 * 2.0;
            let oz = (k / 12) as f32 * 2.0;
            let p00 = Vec3::new(ox, 0.0, oz);
            let p10 = Vec3::new(ox + 1.2, 0.0, oz);
            let p11 = Vec3::new(ox + 1.2, 0.0, oz + 1.2);
            let p01 = Vec3::new(ox, 0.0, oz + 1.2);
            src.extend_from_slice(&[
                mk_vert(p00, [0.0, 0.0], Vec3::Y),
                mk_vert(p10, [1.0, 0.0], Vec3::Y),
                mk_vert(p11, [1.0, 1.0], Vec3::Y),
                mk_vert(p00, [0.0, 0.0], Vec3::Y),
                mk_vert(p11, [1.0, 1.0], Vec3::Y),
                mk_vert(p01, [0.0, 1.0], Vec3::Y),
            ]);
        }
        let (mesh, stats) = build_wicker_trellis_mesh(&src);
        assert!(
            stats.output_triangles < 8_000,
            "expected Mega-LOD 84-tile draw < 8,000 tris, got {}",
            stats.output_triangles
        );
        assert_valid_wicker_mesh(&mesh, Vec3::ZERO, Vec3::new(24.0, 0.0, 14.0), 0.25);
    }

    #[test]
    fn pbr_atlas_has_10_mips_zero_emissive_matte_cedar_roughness_and_valid_normals() {
        let tex = build_wicker_trellis_pbr_textures();
        assert_eq!(tex.albedo_emissive.width, WICKER_TRELLIS_ATLAS_SIZE);
        assert_eq!(tex.albedo_emissive.height, WICKER_TRELLIS_ATLAS_SIZE);
        let px_count = (WICKER_TRELLIS_ATLAS_SIZE * WICKER_TRELLIS_ATLAS_SIZE) as usize;
        assert_eq!(tex.albedo_emissive.rgba.len(), px_count * 4);
        assert_eq!(tex.normal_metallic_roughness.rgba.len(), px_count * 4);

        let td0 = TextureData::from_images(vec![tex.albedo_emissive.clone()]).expect("albedo mips");
        let td1 = TextureData::from_images(vec![tex.normal_metallic_roughness.clone()]).expect("pbr mips");
        assert_eq!(td0.mips.len(), 10);
        assert_eq!(td1.mips.len(), 10);

        let mut tilted = 0usize;
        let mut min_rough = 255u8;
        let mut max_rough = 0u8;

        for (a, p) in tex
            .albedo_emissive
            .rgba
            .chunks_exact(4)
            .zip(tex.normal_metallic_roughness.rgba.chunks_exact(4))
        {
            assert_eq!(a[3], 0, "wicker albedo alpha (emissive mask) must be 0");
            let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
            let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
            assert!(nx * nx + ny * ny < 0.95, "invalid tangent-space normal");
            if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                tilted += 1;
            }
            assert!(p[2] <= 12, "cedar wood must be non-metallic (~0.02), got byte {}", p[2]);
            min_rough = min_rough.min(p[3]);
            max_rough = max_rough.max(p[3]);
            assert!(
                (145..=220).contains(&p[3]),
                "wood roughness byte out of natural matte cedar range (0.58..0.84): {}",
                p[3]
            );
        }

        assert!(tilted > 60_000, "expected crisp cedar wood-grain normal relief, got {tilted}");
        assert!(max_rough - min_rough >= 50, "expected wood grain roughness contrast: {min_rough}..{max_rough}");
    }
}
