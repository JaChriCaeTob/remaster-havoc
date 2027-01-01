//! Procedural 3D Knaaren tribal bone-tooth & braided hemp garland replacement
//! for static 2D alpha-cutout garland draws using `knagrott/dead_chaine_2.gf`
//! (`Knaar_70` tribal bone-spike parapets & strung bone-bead chains).
//!
//! `knagrott/dead_chaine_2.gf` (`128×128`, 49% transparent, `U`-repeating) packs
//! three horizontal bands stacked along `V` (`v = 0` top, `v = 1` bottom after
//! `level.rs`'s `1.0 - v` flip):
//! - **Top Band (`v ∈ [0.00..0.55]`)**: tribal bone-tooth / fang garland strung
//!   along a cord at `v ≈ 0.27`, repeating 4 distinct carved fang silhouettes
//!   per `U` tile (wide notched fang, slender dagger fang, inverted shark-tooth
//!   wedge, tall curved bone blade) separated by small carved bone beads.
//! - **Middle Band (`v ∈ [0.50..0.75]`)**: horizontal carved oval ivory
//!   bone-bead chain (4 grooved oval beads + 4 spacer knots per `U` tile).
//! - **Bottom Band (`v ∈ [0.75..1.00]`)**: opaque weathered horizontal wood
//!   plank trim. In `Knaar_70`, `node=132` reuses ONLY this bottom band on 8
//!   already-3D tapered wooden fence posts — cleanly detected and preserved
//!   untouched (`return None`) so original 3D wooden posts stay 100% intact.
//!
//! Replaces flat/jagged 2D alpha-cutout garlands in Modern + Updated Models mode
//! while leaving Classic 2003 (`F1`) and Original Models (`M`) 100% untouched:
//! - **Dual Topology Extraction**:
//!   - Clean flat/curved ribbon quads (`Knaar_70 node=131`, plus any full-tile
//!     `V ∈ [0..1]` ribbon with wooden rail) via coplanar UV-continuous quad
//!     pairing, UV-seam chaining, and crossed-X centerline collapse.
//!   - Irregular jagged triangulated alpha-cutout fang parapets (`Knaar_70
//!     node=130`) via 2-pass geodesic graph diameter + geodesic slice binning
//!     that recovers the exact smooth curved parapet spine, vertical height,
//!     exact `V`-axis tooth direction, and baked per-vertex RLI lighting.
//! - **Lean-Poly Sculpted 3D Bonecraft**:
//!   - 5-sided twisted braided hemp cord with parallel-transported frames.
//!   - Sculpted 3D curved lenticular-diamond ivory fangs (4 alternating tribal
//!     archetypes matching `dead_chaine_2.gf`) with built-in darkened hemp
//!     lashing collars and natural deterministic lean variation.
//!   - Carved grooved oval ivory bone beads + octahedral hemp/bone spacer knots.
//!   - Beveled weathered 3D wooden rail bar when a flat ribbon covers `V ∈ [0..1]`.
//!   - Hard per-draw ceiling (`<= 5,600` tris/draw) keeping all of `Knaar_70`
//!     comfortably `< 8,000` tris total.
//! - **Pure-Rust 512×512 4-Band `OnceLock`-Cached PBR Atlas**: aged ivory bone
//!   with marrow speckles & enamel striations (`roughness 0.38–0.58`), carved
//!   grooved bone beads, fibrous dark Knaaren braided hemp (`0.84–0.95`), and
//!   weathered dark desert wood (`0.75–0.88`), `metallic <= 0.05`, DirectX `-Y`
//!   Sobel normals, and non-emissive `albedo.a == 0` opaque `PbrCharacter`.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::f32::consts::TAU;
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

/// Resolution of the shared procedural 4-band Knaaren bone-garland PBR atlas.
pub const KNAAREN_GARLAND_ATLAS_SIZE: u32 = 512;

const GARLAND_ALBEDO_TEX_PATH: &str = "procedural/knaaren_garland_albedo.gf";
const GARLAND_PBR_TEX_PATH: &str = "procedural/knaaren_garland_pbr.gf";

/// Spatial welding scale for clean ribbon quads (`0.01` world units).
const RIBBON_WELD_SCALE: f32 = 100.0;

/// Spatial welding scale for connected-component & geodesic graph extraction (`0.02` world units).
const GRAPH_WELD_SCALE: f32 = 50.0;

/// Lean 5-sided twisted braided hemp cord tube.
const CORD_SIDES: usize = 5;

/// Hard per-draw triangle ceiling (`<= 5,600` tris, keeping `Knaar_70` `< 8,000` tris total).
const MAX_DRAW_TRIS: usize = 5_600;

/// Atlas bleed-safe `V` bands inside the 512×512 4-band atlas (`128px` per band, `10px` bleed margin).
const BAND_FANG_V: [f32; 2] = [10.0 / 512.0, 118.0 / 512.0];
const BAND_BEAD_V: [f32; 2] = [138.0 / 512.0, 246.0 / 512.0];
const BAND_HEMP_V: [f32; 2] = [266.0 / 512.0, 374.0 / 512.0];
const BAND_WOOD_V: [f32; 2] = [394.0 / 512.0, 502.0 / 512.0];

/// Identifies whether `path` is Rayman 3's Knaaren tribal bone-tooth & beaded
/// garland texture (`knagrott/dead_chaine_2.gf` or `.tga`).
///
/// Deliberately rejects `knagrott/dead_chaine.gf` (forged brass chain owned by
/// `hanging_chain.rs`), `knagrott/kna_cord1.gf` (rope net owned by `rope_net.rs`),
/// and all other chain/rope textures.
pub fn is_knaaren_garland_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |file: &str| {
        let needle = format!("knagrott/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    has_tail("dead_chaine_2.gf") || has_tail("dead_chaine_2.tga")
}

/// Diagnostics and triangle-budget metrics produced by [`build_knaaren_garland_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KnaarenGarlandStats {
    pub input_triangles: usize,
    pub skipped_solid_components: usize,
    pub fang_garlands: usize,
    pub bead_garlands: usize,
    pub total_fangs: usize,
    pub total_beads: usize,
    pub total_rails: usize,
    pub used_lean_lod: bool,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized 512×512 4-band Knaaren bone-garland PBR atlas:
/// - `albedo_emissive`: `RGB = carved ivory / grooved bone / braided hemp / dark wood`, `A = 0`
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`),
///   `B = metallic (<= 0.05)`, `A = roughness`
#[derive(Clone)]
pub struct KnaarenGarlandPbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedKnaarenGarlandTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_knaaren_garland_textures() -> &'static BakedKnaarenGarlandTextures {
    static CACHE: OnceLock<BakedKnaarenGarlandTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_knaaren_garland_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("knaaren garland procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("knaaren garland procedural normal/metallic/roughness atlas");
        BakedKnaarenGarlandTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-synthesizes and caches the 512×512 4-band Knaaren bone-garland PBR atlas
/// on a background prewarm thread so entering `Knaar_70` incurs zero hitch.
pub fn prewarm() {
    let _ = baked_knaaren_garland_textures();
}

/// Registers (or reuses) the shared 512×512 4-band PBR material slot for 3D
/// Knaaren bone garlands in `scene`, sharing both GPU textures across all
/// sectors while honoring each draw's `sector_fog`.
pub(super) fn get_or_register_knaaren_garland_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == GARLAND_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot =
        if let Some(slot) = scene.textures.iter().position(|t| t.path == GARLAND_ALBEDO_TEX_PATH) {
            slot
        } else {
            let baked = baked_knaaren_garland_textures();
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: GARLAND_ALBEDO_TEX_PATH.into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: KNAAREN_GARLAND_ATLAS_SIZE,
                    height: KNAAREN_GARLAND_ATLAS_SIZE,
                    mips: baked.albedo_emissive_mips.clone(),
                    alpha: AlphaUse::None,
                    max_alpha: 255,
                },
                transparent: false,
                light: false,
            });
            slot
        };

    let tex1_slot =
        if let Some(slot) = scene.textures.iter().position(|t| t.path == GARLAND_PBR_TEX_PATH) {
            slot
        } else {
            let baked = baked_knaaren_garland_textures();
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: GARLAND_PBR_TEX_PATH.into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: KNAAREN_GARLAND_ATLAS_SIZE,
                    height: KNAAREN_GARLAND_ATLAS_SIZE,
                    mips: baked.normal_pbr_mips.clone(),
                    alpha: AlphaUse::None,
                    max_alpha: 255,
                },
                transparent: false,
                light: false,
            });
            slot
        };

    // Seamless repeat along U (around beads/fangs/cord/wood), strictly clamped along V (4 bands).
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
        // (`albedo.a == 0` = strictly zero emissive, full normal/roughness PBR shading).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.6,
            normal_strength: 1.28,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates sculpted 3D Knaaren tribal bone-tooth & beaded garlands for static
/// `knagrott/dead_chaine_2.gf` draw `range`, appends the new vertices to
/// `scene.vertices`, registers (or reuses) the shared 512×512 4-band PBR
/// material, and returns `Some((modern_vertex_range, modern_material_slot))`.
///
/// Cleanly returns `None` on solid 3D wooden posts using only the bottom wood
/// plank band (`V >= 0.72`, e.g. `Knaar_70 node=132`), leaving their original
/// 3D geometry untouched.
pub(super) fn append_knaaren_garland_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_knaaren_garland_mesh(&scene.vertices[start..end]);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_knaaren_garland_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Input Parsing, Connected Components & Dual Garland Spine Extraction
// =============================================================================

type VertKey = [i32; 3];
type EdgeKey = (VertKey, VertKey);

#[inline]
fn vkey(p: Vec3, scale: f32) -> VertKey {
    [
        (p.x * scale).round() as i32,
        (p.y * scale).round() as i32,
        (p.z * scale).round() as i32,
    ]
}

#[inline]
fn ekey(a: VertKey, b: VertKey) -> EdgeKey {
    if a < b { (a, b) } else { (b, a) }
}

#[inline]
fn clamp_color(c: [f32; 4]) -> [f32; 4] {
    [
        c[0].clamp(0.42, 1.25),
        c[1].clamp(0.42, 1.25),
        c[2].clamp(0.42, 1.25),
        1.0,
    ]
}

#[inline]
fn lerp_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let k = t.clamp(0.0, 1.0);
    clamp_color([
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
        1.0,
    ])
}

#[derive(Clone, Copy)]
struct InputTri {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    color: [[f32; 4]; 3],
    fn_unit: Vec3,
    area: f32,
    rkeys: [VertKey; 3],
    gkeys: [VertKey; 3],
    u_lo: f32,
    u_hi: f32,
    v_lo: f32,
    v_hi: f32,
}

#[derive(Clone, Copy)]
struct QuadCorner {
    p: Vec3,
    u: f32,
    v: f32,
    color: [f32; 4],
    key: VertKey,
}

#[derive(Clone, Copy)]
struct RibbonQuad {
    ek0: EdgeKey,
    ek1: EdgeKey,
    p0_lo: Vec3,
    p0_hi: Vec3,
    p1_lo: Vec3,
    p1_hi: Vec3,
    v0_lo: f32,
    v0_hi: f32,
    v1_lo: f32,
    v1_hi: f32,
    col0: [f32; 4],
    col1: [f32; 4],
    u_span: f32,
    seg_len: f32,
    normal: Vec3,
}

/// Ordered 3D garland strip carrying exact bottom/top edge positions (`p_lo`, `p_hi`)
/// corresponding to UV coordinates `[v_lo, v_hi]` so any band (`fang`, `bead`, `wood`)
/// evaluates at its exact world-space vertical position and tooth polarity.
struct GarlandStrip {
    p_lo: Vec<Vec3>,
    p_hi: Vec<Vec3>,
    colors: Vec<[f32; 4]>,
    cum_lens: Vec<f32>,
    plane_hint: Vec3,
    v_lo: f32,
    v_hi: f32,
    u_tiles: f32,
    total_len: f32,
    avg_height: f32,
    has_fangs: bool,
    has_beads: bool,
    has_wood_rail: bool,
}

impl GarlandStrip {
    #[allow(clippy::too_many_arguments)]
    fn from_edges(
        p_lo: Vec<Vec3>,
        p_hi: Vec<Vec3>,
        colors: Vec<[f32; 4]>,
        plane_hint: Vec3,
        v_lo: f32,
        v_hi: f32,
        u_tiles: f32,
    ) -> Self {
        let n = p_lo.len();
        let mut cum_lens = Vec::with_capacity(n);
        cum_lens.push(0.0f32);
        let mut total_len = 0.0f32;
        let mut h_sum = 0.0f32;
        for i in 0..n {
            h_sum += (p_hi[i] - p_lo[i]).length();
            if i + 1 < n {
                let m0 = 0.5 * (p_lo[i] + p_hi[i]);
                let m1 = 0.5 * (p_lo[i + 1] + p_hi[i + 1]);
                total_len += (m1 - m0).length();
                cum_lens.push(total_len);
            }
        }
        let avg_height = h_sum / n.max(1) as f32;
        let has_fangs = v_lo < 0.42 && v_hi > 0.14;
        let has_beads = v_hi > 0.56 && v_lo < 0.72;
        // Emit 3D wooden rail bar only when a flat garland strip spans the wood trim alongside
        // fangs or beads (pure wood-only 3D posts are skipped before reaching here).
        let has_wood_rail = v_hi > 0.84 && (has_fangs || has_beads);
        Self {
            p_lo,
            p_hi,
            colors,
            cum_lens,
            plane_hint: plane_hint.normalize_or(Vec3::Y),
            v_lo,
            v_hi,
            u_tiles: u_tiles.max(0.5),
            total_len,
            avg_height,
            has_fangs,
            has_beads,
            has_wood_rail,
        }
    }

    /// Evaluates world point at arc distance `s` and UV coordinate `v_target`, plus
    /// unit tangent along the garland, unit `v_dir` (direction of increasing `V`),
    /// local strip thickness `height`, and interpolated baked vertex color.
    fn eval_at(&self, s: f32, v_target: f32) -> (Vec3, Vec3, Vec3, f32, [f32; 4]) {
        let n = self.p_lo.len();
        if n <= 1 || self.total_len <= 1e-6 {
            let v_vec = self.p_hi[0] - self.p_lo[0];
            let h = v_vec.length().max(0.1);
            let frac = ((v_target - self.v_lo) / (self.v_hi - self.v_lo).max(1e-4)).clamp(0.0, 1.0);
            return (
                self.p_lo[0].lerp(self.p_hi[0], frac),
                Vec3::X,
                v_vec.normalize_or(Vec3::Z),
                h,
                self.colors[0],
            );
        }
        let sc = s.clamp(0.0, self.total_len);
        let mut seg = n - 2;
        for i in 0..n - 1 {
            if sc <= self.cum_lens[i + 1] {
                seg = i;
                break;
            }
        }
        let s0 = self.cum_lens[seg];
        let s1 = self.cum_lens[seg + 1];
        let u = ((sc - s0) / (s1 - s0).max(1e-6)).clamp(0.0, 1.0);

        let lo_p = self.p_lo[seg].lerp(self.p_lo[seg + 1], u);
        let hi_p = self.p_hi[seg].lerp(self.p_hi[seg + 1], u);
        let v_vec = hi_p - lo_p;
        let h = v_vec.length().max(0.08);
        let v_dir = v_vec / h;

        let frac = ((v_target - self.v_lo) / (self.v_hi - self.v_lo).max(1e-4)).clamp(0.0, 1.0);
        let pos = lo_p.lerp(hi_p, frac);

        let m0 = self.p_lo[seg].lerp(self.p_hi[seg], frac);
        let m1 = self.p_lo[seg + 1].lerp(self.p_hi[seg + 1], frac);
        let tan = (m1 - m0).normalize_or(Vec3::X);
        let col = lerp_color(self.colors[seg], self.colors[seg + 1], u);
        (pos, tan, v_dir, h, col)
    }

    fn midpoint_at_frac(&self, t: f32) -> Vec3 {
        let mid_v = 0.5 * (self.v_lo + self.v_hi);
        self.eval_at(t * self.total_len, mid_v).0
    }
}

fn split_components(tris: &[InputTri]) -> Vec<Vec<usize>> {
    let mut v2t: HashMap<VertKey, Vec<usize>> = HashMap::with_capacity(tris.len() * 2);
    for (ti, t) in tris.iter().enumerate() {
        for &k in &t.gkeys {
            v2t.entry(k).or_default().push(ti);
        }
    }
    let mut visited = vec![false; tris.len()];
    let mut comps = Vec::new();
    for start in 0..tris.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        let mut comp = Vec::new();
        while let Some(u) = stack.pop() {
            comp.push(u);
            for &k in &tris[u].gkeys {
                if let Some(nbrs) = v2t.get(&k) {
                    for &v in nbrs {
                        if !visited[v] {
                            visited[v] = true;
                            stack.push(v);
                        }
                    }
                }
            }
        }
        comps.push(comp);
    }
    comps
}

/// Extracts clean coplanar UV-continuous ribbon quads (`U` along length, `V` across height)
/// from component `comp_indices`. Returns `(quads, paired_triangle_count)`.
fn extract_ribbon_quads(tris: &[InputTri], comp_indices: &[usize]) -> (Vec<RibbonQuad>, usize) {
    let mut edge_to_tris: HashMap<EdgeKey, Vec<(usize, usize)>> =
        HashMap::with_capacity(comp_indices.len() * 2);
    for (li, &ti) in comp_indices.iter().enumerate() {
        let t = &tris[ti];
        for ei in 0..3 {
            let ka = t.rkeys[ei];
            let kb = t.rkeys[(ei + 1) % 3];
            if ka != kb {
                edge_to_tris.entry(ekey(ka, kb)).or_default().push((li, ei));
            }
        }
    }

    let mut paired = vec![false; comp_indices.len()];
    let mut raw_quads: Vec<RibbonQuad> = Vec::with_capacity(comp_indices.len() / 2);
    let mut paired_tris = 0usize;

    for (li, &ti) in comp_indices.iter().enumerate() {
        if paired[li] {
            continue;
        }
        let ta = &tris[ti];
        let mut best: Option<(f32, usize, usize, usize, usize, usize)> = None;

        for ea in 0..3 {
            let ka = ta.rkeys[ea];
            let kb = ta.rkeys[(ea + 1) % 3];
            let Some(inc) = edge_to_tris.get(&ekey(ka, kb)) else { continue };
            for &(lj, eb) in inc {
                if lj <= li || paired[lj] {
                    continue;
                }
                let tb = &tris[comp_indices[lj]];
                if ta.fn_unit.dot(tb.fn_unit) < 0.86 {
                    continue;
                }
                let a0 = ea;
                let a1 = (ea + 1) % 3;
                let a_opp = (ea + 2) % 3;
                let b0 = eb;
                let b1 = (eb + 1) % 3;
                let b_opp = (eb + 2) % 3;
                let (bm0, bm1) = if tb.rkeys[b0] == ka && tb.rkeys[b1] == kb {
                    (b0, b1)
                } else if tb.rkeys[b1] == ka && tb.rkeys[b0] == kb {
                    (b1, b0)
                } else {
                    continue;
                };
                if (ta.uv[a0] - tb.uv[bm0]).length_squared() > 2e-2
                    || (ta.uv[a1] - tb.uv[bm1]).length_squared() > 2e-2
                {
                    continue;
                }
                let u_span = (ta.u_hi - ta.u_lo).max(tb.u_hi - tb.u_lo);
                let v_span = (ta.v_hi - ta.v_lo).max(tb.v_hi - tb.v_lo);
                if u_span < 0.05 || v_span < 0.05 {
                    continue;
                }
                let e_du = (ta.uv[a0].x - ta.uv[a1].x).abs();
                let e_dv = (ta.uv[a0].y - ta.uv[a1].y).abs();
                if e_du < 0.40 * u_span || e_dv < 0.40 * v_span {
                    continue;
                }
                let overlap_u = ta.u_hi.min(tb.u_hi) - ta.u_lo.max(tb.u_lo);
                if overlap_u < 0.45 * u_span {
                    continue;
                }
                let opp_dv = (ta.uv[a_opp].y - tb.uv[b_opp].y).abs();
                if opp_dv < 0.40 * v_span {
                    continue;
                }
                let score = (e_du / u_span) + (e_dv / v_span) + ta.fn_unit.dot(tb.fn_unit);
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, lj, a0, a1, a_opp, b_opp));
                }
            }
        }

        if let Some((_, lj, a0, a1, a_opp, b_opp)) = best {
            let tb = &tris[comp_indices[lj]];
            paired[li] = true;
            paired[lj] = true;
            paired_tris += 2;

            let mut corners = [
                QuadCorner { p: ta.p[a0], u: ta.uv[a0].x, v: ta.uv[a0].y, color: ta.color[a0], key: ta.rkeys[a0] },
                QuadCorner { p: ta.p[a1], u: ta.uv[a1].x, v: ta.uv[a1].y, color: ta.color[a1], key: ta.rkeys[a1] },
                QuadCorner { p: ta.p[a_opp], u: ta.uv[a_opp].x, v: ta.uv[a_opp].y, color: ta.color[a_opp], key: ta.rkeys[a_opp] },
                QuadCorner { p: tb.p[b_opp], u: tb.uv[b_opp].x, v: tb.uv[b_opp].y, color: tb.color[b_opp], key: tb.rkeys[b_opp] },
            ];
            corners.sort_by(|x, y| x.v.total_cmp(&y.v));
            let (lo0, lo1) = if corners[0].u <= corners[1].u {
                (corners[0], corners[1])
            } else {
                (corners[1], corners[0])
            };
            let (hi0, hi1) = if corners[2].u <= corners[3].u {
                (corners[2], corners[3])
            } else {
                (corners[3], corners[2])
            };

            let c0 = 0.5 * (lo0.p + hi0.p);
            let c1 = 0.5 * (lo1.p + hi1.p);
            let seg_len = (c1 - c0).length();
            if seg_len < 0.08 {
                continue;
            }
            let u_span = ((lo1.u - lo0.u).abs() + (hi1.u - hi0.u).abs()) * 0.5;
            let normal = (ta.fn_unit + tb.fn_unit).normalize_or(ta.fn_unit);
            raw_quads.push(RibbonQuad {
                ek0: ekey(lo0.key, hi0.key),
                ek1: ekey(lo1.key, hi1.key),
                p0_lo: lo0.p,
                p0_hi: hi0.p,
                p1_lo: lo1.p,
                p1_hi: hi1.p,
                v0_lo: lo0.v,
                v0_hi: hi0.v,
                v1_lo: lo1.v,
                v1_hi: hi1.v,
                col0: lerp_color(lo0.color, hi0.color, 0.5),
                col1: lerp_color(lo1.color, hi1.color, 0.5),
                u_span: u_span.max(0.05),
                seg_len,
                normal,
            });
        }
    }

    // Deduplicate exact back-to-back double-sided quads sharing identical cross-edges.
    let mut seen: HashSet<(EdgeKey, EdgeKey)> = HashSet::with_capacity(raw_quads.len());
    let mut deduped = Vec::with_capacity(raw_quads.len());
    for q in raw_quads {
        let qk = if q.ek0 < q.ek1 { (q.ek0, q.ek1) } else { (q.ek1, q.ek0) };
        if seen.insert(qk) {
            deduped.push(q);
        }
    }
    (deduped, paired_tris)
}

fn chain_ribbon_quads(quads: &[RibbonQuad]) -> Vec<GarlandStrip> {
    if quads.is_empty() {
        return Vec::new();
    }
    let mut node_quads: HashMap<EdgeKey, Vec<usize>> = HashMap::with_capacity(quads.len() * 2);
    for (qi, q) in quads.iter().enumerate() {
        node_quads.entry(q.ek0).or_default().push(qi);
        node_quads.entry(q.ek1).or_default().push(qi);
    }

    let mut used = vec![false; quads.len()];
    let mut strips = Vec::new();

    let walk = |start_ek: EdgeKey, start_qi: usize, used: &mut [bool], strips: &mut Vec<GarlandStrip>| {
        let mut p_lo = Vec::with_capacity(4);
        let mut p_hi = Vec::with_capacity(4);
        let mut colors = Vec::with_capacity(4);
        let mut v_lo_acc = 0.0f32;
        let mut v_hi_acc = 0.0f32;
        let mut w_acc = 0.0f32;
        let mut u_acc = 0.0f32;

        let q0 = quads[start_qi];
        used[start_qi] = true;
        let (mut cur_ek, plane_hint) = if q0.ek0 == start_ek {
            p_lo.push(q0.p0_lo);
            p_hi.push(q0.p0_hi);
            colors.push(q0.col0);
            p_lo.push(q0.p1_lo);
            p_hi.push(q0.p1_hi);
            colors.push(q0.col1);
            (q0.ek1, q0.normal)
        } else {
            p_lo.push(q0.p1_lo);
            p_hi.push(q0.p1_hi);
            colors.push(q0.col1);
            p_lo.push(q0.p0_lo);
            p_hi.push(q0.p0_hi);
            colors.push(q0.col0);
            (q0.ek0, q0.normal)
        };
        v_lo_acc += 0.5 * (q0.v0_lo + q0.v1_lo) * q0.seg_len;
        v_hi_acc += 0.5 * (q0.v0_hi + q0.v1_hi) * q0.seg_len;
        w_acc += q0.seg_len;
        u_acc += q0.u_span;

        loop {
            let Some(inc) = node_quads.get(&cur_ek) else { break };
            let last_mid = 0.5 * (p_lo[p_lo.len() - 1] + p_hi[p_hi.len() - 1]);
            let prev_mid = 0.5 * (p_lo[p_lo.len() - 2] + p_hi[p_hi.len() - 2]);
            let prev_dir = (last_mid - prev_mid).normalize_or(Vec3::X);

            let mut best_qi: Option<(f32, usize)> = None;
            for &qi in inc {
                if used[qi] {
                    continue;
                }
                let qq = quads[qi];
                let next_mid = if qq.ek0 == cur_ek {
                    0.5 * (qq.p1_lo + qq.p1_hi)
                } else {
                    0.5 * (qq.p0_lo + qq.p0_hi)
                };
                let dir = (next_mid - last_mid).normalize_or(Vec3::X);
                let dot = prev_dir.dot(dir);
                if best_qi.is_none_or(|b| dot > b.0) {
                    best_qi = Some((dot, qi));
                }
            }
            let Some((_, qi)) = best_qi else { break };
            let qq = quads[qi];
            used[qi] = true;
            if qq.ek0 == cur_ek {
                p_lo.push(qq.p1_lo);
                p_hi.push(qq.p1_hi);
                colors.push(qq.col1);
                cur_ek = qq.ek1;
            } else {
                p_lo.push(qq.p0_lo);
                p_hi.push(qq.p0_hi);
                colors.push(qq.col0);
                cur_ek = qq.ek0;
            }
            v_lo_acc += 0.5 * (qq.v0_lo + qq.v1_lo) * qq.seg_len;
            v_hi_acc += 0.5 * (qq.v0_hi + qq.v1_hi) * qq.seg_len;
            w_acc += qq.seg_len;
            u_acc += qq.u_span;
        }

        let inv_w = 1.0 / w_acc.max(1e-5);
        strips.push(GarlandStrip::from_edges(
            p_lo,
            p_hi,
            colors,
            plane_hint,
            v_lo_acc * inv_w,
            v_hi_acc * inv_w,
            u_acc,
        ));
    };

    for (qi, q) in quads.iter().enumerate() {
        if used[qi] {
            continue;
        }
        if node_quads.get(&q.ek0).is_some_and(|v| v.len() == 1) {
            walk(q.ek0, qi, &mut used, &mut strips);
        } else if node_quads.get(&q.ek1).is_some_and(|v| v.len() == 1) {
            walk(q.ek1, qi, &mut used, &mut strips);
        }
    }
    for (qi, q) in quads.iter().enumerate() {
        if !used[qi] {
            walk(q.ek0, qi, &mut used, &mut strips);
        }
    }

    // Collapse coincident crossed-X / back-to-back partner ribbons.
    let mut collapsed = Vec::with_capacity(strips.len());
    let mut merged_flag = vec![false; strips.len()];
    for i in 0..strips.len() {
        if merged_flag[i] {
            continue;
        }
        merged_flag[i] = true;
        let sa = &strips[i];
        let samples_a = [
            sa.midpoint_at_frac(0.0),
            sa.midpoint_at_frac(0.25),
            sa.midpoint_at_frac(0.5),
            sa.midpoint_at_frac(0.75),
            sa.midpoint_at_frac(1.0),
        ];
        for j in i + 1..strips.len() {
            if merged_flag[j] {
                continue;
            }
            let sb = &strips[j];
            if (sa.total_len - sb.total_len).abs() > 0.14 * sa.total_len.max(sb.total_len) + 0.35 {
                continue;
            }
            let samples_b = [
                sb.midpoint_at_frac(0.0),
                sb.midpoint_at_frac(0.25),
                sb.midpoint_at_frac(0.5),
                sb.midpoint_at_frac(0.75),
                sb.midpoint_at_frac(1.0),
            ];
            let mut d_fwd = 0.0f32;
            let mut d_rev = 0.0f32;
            for k in 0..5 {
                d_fwd = d_fwd.max((samples_a[k] - samples_b[k]).length());
                d_rev = d_rev.max((samples_a[k] - samples_b[4 - k]).length());
            }
            let tol = (0.55 * sa.avg_height.max(sb.avg_height)).clamp(0.18, 0.90);
            if d_fwd.min(d_rev) <= tol {
                merged_flag[j] = true;
            }
        }
        collapsed.push(GarlandStrip::from_edges(
            sa.p_lo.clone(),
            sa.p_hi.clone(),
            sa.colors.clone(),
            sa.plane_hint,
            sa.v_lo,
            sa.v_hi,
            sa.u_tiles,
        ));
    }
    collapsed
}

#[derive(Copy, Clone)]
struct HeapNode {
    dist: f32,
    idx: usize,
}
impl PartialEq for HeapNode {
    fn eq(&self, other: &Self) -> bool {
        self.dist.to_bits() == other.dist.to_bits() && self.idx == other.idx
    }
}
impl Eq for HeapNode {}
impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.dist.total_cmp(&self.dist).then_with(|| self.idx.cmp(&other.idx))
    }
}

fn dijkstra_distances(adj: &[Vec<(usize, f32)>], start: usize) -> (Vec<f32>, usize) {
    let mut dist = vec![f32::INFINITY; adj.len()];
    let mut heap = BinaryHeap::new();
    dist[start] = 0.0;
    heap.push(HeapNode { dist: 0.0, idx: start });
    while let Some(HeapNode { dist: d, idx: u }) = heap.pop() {
        if d > dist[u] + 1e-6 {
            continue;
        }
        for &(v, w) in &adj[u] {
            let nd = d + w;
            if nd < dist[v] {
                dist[v] = nd;
                heap.push(HeapNode { dist: nd, idx: v });
            }
        }
    }
    let mut far_idx = start;
    let mut far_d = -1.0f32;
    for (i, &d) in dist.iter().enumerate() {
        if d.is_finite() && d > far_d {
            far_d = d;
            far_idx = i;
        }
    }
    (dist, far_idx)
}

/// Extracts a smooth curved 3D garland spine from an irregularly triangulated
/// alpha-cutout parapet/garland component (such as `Knaar_70 node=130`) using
/// 2-pass geodesic diameter + geodesic slice binning.
fn extract_geodesic_garland(tris: &[InputTri], comp_indices: &[usize]) -> Option<GarlandStrip> {
    if comp_indices.len() < 4 {
        return None;
    }

    // Weld vertices at 2cm and accumulate position, UV `v`, and baked lighting color.
    let mut key_to_id: HashMap<VertKey, usize> = HashMap::with_capacity(comp_indices.len());
    let mut pos_acc: Vec<Vec3> = Vec::new();
    let mut v_acc: Vec<f32> = Vec::new();
    let mut col_acc: Vec<[f32; 3]> = Vec::new();
    let mut cnt_acc: Vec<u32> = Vec::new();
    let mut adj: Vec<Vec<(usize, f32)>> = Vec::new();

    let mut v_min = f32::INFINITY;
    let mut v_max = f32::NEG_INFINITY;
    let mut dp_du_sum = 0.0f32;
    let mut dp_du_w = 0.0f32;
    let mut norm_acc = Vec3::ZERO;

    for &ti in comp_indices {
        let t = &tris[ti];
        let mut ids = [0usize; 3];
        for k in 0..3 {
            v_min = v_min.min(t.uv[k].y);
            v_max = v_max.max(t.uv[k].y);
            let id = match key_to_id.get(&t.gkeys[k]) {
                Some(&id) => id,
                None => {
                    let id = pos_acc.len();
                    key_to_id.insert(t.gkeys[k], id);
                    pos_acc.push(Vec3::ZERO);
                    v_acc.push(0.0);
                    col_acc.push([0.0; 3]);
                    cnt_acc.push(0);
                    adj.push(Vec::new());
                    id
                }
            };
            pos_acc[id] += t.p[k];
            v_acc[id] += t.uv[k].y;
            col_acc[id][0] += t.color[k][0];
            col_acc[id][1] += t.color[k][1];
            col_acc[id][2] += t.color[k][2];
            cnt_acc[id] += 1;
            ids[k] = id;
        }
        // Accumulate horizontal face normal orientation & |dP/dU| tile length.
        let h_n = Vec3::new(t.fn_unit.x, t.fn_unit.y, 0.0);
        if norm_acc.length_squared() < 1e-6 || norm_acc.dot(h_n) >= 0.0 {
            norm_acc += h_n * t.area;
        } else {
            norm_acc -= h_n * t.area;
        }
        let du1 = t.uv[1] - t.uv[0];
        let du2 = t.uv[2] - t.uv[0];
        let det = du1.x * du2.y - du1.y * du2.x;
        if det.abs() > 1e-4 {
            let e1 = t.p[1] - t.p[0];
            let e2 = t.p[2] - t.p[0];
            let dp_du = (e1 * du2.y - e2 * du1.y) / det;
            let l = dp_du.length();
            if l.is_finite() && (1.0..=25.0).contains(&l) {
                dp_du_sum += l * t.area;
                dp_du_w += t.area;
            }
        }
        for e in 0..3 {
            let a = ids[e];
            let b = ids[(e + 1) % 3];
            if a != b {
                let w = (t.p[e] - t.p[(e + 1) % 3]).length().max(1e-3);
                adj[a].push((b, w));
                adj[b].push((a, w));
            }
        }
    }

    let n_verts = pos_acc.len();
    if n_verts < 4 || (v_max - v_min) < 0.10 {
        return None;
    }
    let verts: Vec<Vec3> = (0..n_verts).map(|i| pos_acc[i] / cnt_acc[i] as f32).collect();
    let v_uvs: Vec<f32> = (0..n_verts).map(|i| v_acc[i] / cnt_acc[i] as f32).collect();
    let v_cols: Vec<[f32; 4]> = (0..n_verts)
        .map(|i| {
            let inv = 1.0 / cnt_acc[i] as f32;
            clamp_color([col_acc[i][0] * inv, col_acc[i][1] * inv, col_acc[i][2] * inv, 1.0])
        })
        .collect();

    // Two-pass geodesic diameter along the welded edge graph.
    let (_, end_a) = dijkstra_distances(&adj, 0);
    let (dist_a, end_b) = dijkstra_distances(&adj, end_a);
    let d_max = dist_a[end_b];
    if !d_max.is_finite() || d_max < 0.60 {
        return None;
    }

    // Bin vertices into uniform geodesic slices to recover exact bottom (`v_min`) & top (`v_max`)
    // curves along the bent/curved parapet.
    let n_bins = (d_max / 1.85).round().clamp(4.0, 26.0) as usize;
    let v_span = v_max - v_min;
    let lo_cut = v_min + 0.28 * v_span;
    let hi_cut = v_max - 0.28 * v_span;

    let mut lo_sum = vec![Vec3::ZERO; n_bins];
    let mut lo_cnt = vec![0u32; n_bins];
    let mut hi_sum = vec![Vec3::ZERO; n_bins];
    let mut hi_cnt = vec![0u32; n_bins];
    let mut all_sum = vec![Vec3::ZERO; n_bins];
    let mut all_cnt = vec![0u32; n_bins];
    let mut col_sum = vec![[0.0f32; 3]; n_bins];

    for i in 0..n_verts {
        let d = dist_a[i];
        if !d.is_finite() {
            continue;
        }
        let b = ((d / d_max) * (n_bins - 1) as f32).round() as usize;
        let b = b.min(n_bins - 1);
        all_sum[b] += verts[i];
        all_cnt[b] += 1;
        col_sum[b][0] += v_cols[i][0];
        col_sum[b][1] += v_cols[i][1];
        col_sum[b][2] += v_cols[i][2];
        if v_uvs[i] <= lo_cut {
            lo_sum[b] += verts[i];
            lo_cnt[b] += 1;
        } else if v_uvs[i] >= hi_cut {
            hi_sum[b] += verts[i];
            hi_cnt[b] += 1;
        }
    }

    // Compute average `hi - lo` vertical vector across populated bins as fallback for any sparse bin.
    let mut avg_v_vec = Vec3::ZERO;
    let mut valid_v_bins = 0u32;
    for b in 0..n_bins {
        if lo_cnt[b] > 0 && hi_cnt[b] > 0 {
            avg_v_vec += (hi_sum[b] / hi_cnt[b] as f32) - (lo_sum[b] / lo_cnt[b] as f32);
            valid_v_bins += 1;
        }
    }
    if valid_v_bins == 0 {
        return None;
    }
    avg_v_vec /= valid_v_bins as f32;
    if avg_v_vec.length() < 0.15 {
        return None;
    }

    let mut p_lo = Vec::with_capacity(n_bins);
    let mut p_hi = Vec::with_capacity(n_bins);
    let mut colors = Vec::with_capacity(n_bins);
    for b in 0..n_bins {
        if all_cnt[b] == 0 {
            continue;
        }
        let inv_all = 1.0 / all_cnt[b] as f32;
        let center = all_sum[b] * inv_all;
        let col = clamp_color([col_sum[b][0] * inv_all, col_sum[b][1] * inv_all, col_sum[b][2] * inv_all, 1.0]);
        let (blo, bhi) = match (lo_cnt[b] > 0, hi_cnt[b] > 0) {
            (true, true) => (lo_sum[b] / lo_cnt[b] as f32, hi_sum[b] / hi_cnt[b] as f32),
            (true, false) => {
                let lo = lo_sum[b] / lo_cnt[b] as f32;
                (lo, lo + avg_v_vec)
            }
            (false, true) => {
                let hi = hi_sum[b] / hi_cnt[b] as f32;
                (hi - avg_v_vec, hi)
            }
            (false, false) => (center - avg_v_vec * 0.5, center + avg_v_vec * 0.5),
        };
        p_lo.push(blo);
        p_hi.push(bhi);
        colors.push(col);
    }

    if p_lo.len() < 2 {
        return None;
    }

    // Two gentle Laplacian passes on interior stations remove artist card zig-zag noise
    // while keeping start/end parapet anchor points pinned exact.
    for _ in 0..2 {
        let prev_lo = p_lo.clone();
        let prev_hi = p_hi.clone();
        for k in 1..p_lo.len() - 1 {
            p_lo[k] = prev_lo[k - 1] * 0.25 + prev_lo[k] * 0.50 + prev_lo[k + 1] * 0.25;
            p_hi[k] = prev_hi[k - 1] * 0.25 + prev_hi[k] * 0.50 + prev_hi[k + 1] * 0.25;
        }
    }

    let mut arc_len = 0.0f32;
    for k in 0..p_lo.len() - 1 {
        let m0 = 0.5 * (p_lo[k] + p_hi[k]);
        let m1 = 0.5 * (p_lo[k + 1] + p_hi[k + 1]);
        arc_len += (m1 - m0).length();
    }
    let avg_dp_du = if dp_du_w > 1e-4 { (dp_du_sum / dp_du_w).clamp(4.0, 11.0) } else { 7.0 };
    let u_tiles = (arc_len / avg_dp_du).max(1.0);
    let plane_hint = norm_acc.normalize_or(Vec3::Y);

    Some(GarlandStrip::from_edges(p_lo, p_hi, colors, plane_hint, v_min, v_max, u_tiles))
}

// =============================================================================
// Winding-Safe 3D Primitive Builders (Cord, Ivory Fangs, Bone Beads, Wood Rail)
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
fn garland_hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

/// Emits a watertight 5-sided twisted braided hemp cord tube along `strip` at UV height `v_line`.
fn emit_twisted_cord(
    out: &mut Vec<Vertex>,
    strip: &GarlandStrip,
    v_line: f32,
    cord_radius: f32,
    spans: usize,
    u_phase: f32,
) {
    let spans = spans.max(1);
    let mut centers = Vec::with_capacity(spans + 1);
    let mut tans = Vec::with_capacity(spans + 1);
    let mut v_dirs = Vec::with_capacity(spans + 1);
    let mut cols = Vec::with_capacity(spans + 1);
    let mut u_coords = Vec::with_capacity(spans + 1);

    let mut acc_s = 0.0f32;
    let mut prev_p = Vec3::ZERO;
    let uv_rate = 1.0 / (cord_radius * 7.5).max(0.40);
    for i in 0..=spans {
        let s = (i as f32 / spans as f32) * strip.total_len;
        let (p, tan, v_dir, _, col) = strip.eval_at(s, v_line);
        if i > 0 {
            acc_s += (p - prev_p).length();
        }
        prev_p = p;
        centers.push(p);
        tans.push(tan);
        v_dirs.push(v_dir);
        cols.push(col);
        u_coords.push(u_phase + acc_s * uv_rate);
    }

    // Parallel-transport orthonormal cross-section frame along the cord.
    let mut frame_u = v_dirs[0] - tans[0] * v_dirs[0].dot(tans[0]);
    if frame_u.length_squared() < 1e-4 {
        let ref_a = if tans[0].z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
        frame_u = ref_a.cross(tans[0]);
    }
    frame_u = frame_u.normalize_or(Vec3::Z);
    let mut ring_pos: Vec<[Vec3; CORD_SIDES]> = Vec::with_capacity(spans + 1);
    let mut ring_nrm: Vec<[Vec3; CORD_SIDES]> = Vec::with_capacity(spans + 1);

    for i in 0..=spans {
        let tan = tans[i];
        frame_u -= tan * frame_u.dot(tan);
        if frame_u.length_squared() < 1e-5 {
            let ref_a = if tan.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
            frame_u = ref_a.cross(tan);
        }
        frame_u = frame_u.normalize_or(Vec3::Z);
        let frame_v = tan.cross(frame_u).normalize_or(Vec3::Y);

        let mut rp = [Vec3::ZERO; CORD_SIDES];
        let mut rn = [Vec3::Z; CORD_SIDES];
        for k in 0..CORD_SIDES {
            let ang = (k as f32 / CORD_SIDES as f32) * TAU;
            let (sa, ca) = ang.sin_cos();
            let radial = (frame_u * ca + frame_v * sa).normalize_or(frame_u);
            rp[k] = centers[i] + radial * cord_radius;
            rn[k] = radial;
        }
        ring_pos.push(rp);
        ring_nrm.push(rn);
    }

    let [v_lo, v_hi] = BAND_HEMP_V;
    for i in 0..spans {
        for k in 0..CORD_SIDES {
            let kn = (k + 1) % CORD_SIDES;
            let va = v_lo + (k as f32 / CORD_SIDES as f32) * (v_hi - v_lo);
            let vb = v_lo + ((k + 1) as f32 / CORD_SIDES as f32) * (v_hi - v_lo);
            let v00 = make_vertex(ring_pos[i][k], ring_nrm[i][k], [u_coords[i], va], cols[i]);
            let v10 = make_vertex(ring_pos[i + 1][k], ring_nrm[i + 1][k], [u_coords[i + 1], va], cols[i + 1]);
            let v11 = make_vertex(ring_pos[i + 1][kn], ring_nrm[i + 1][kn], [u_coords[i + 1], vb], cols[i + 1]);
            let v01 = make_vertex(ring_pos[i][kn], ring_nrm[i][kn], [u_coords[i], vb], cols[i]);
            let hint = (ring_nrm[i][k] + ring_nrm[i + 1][k] + ring_nrm[i + 1][kn] + ring_nrm[i][kn])
                .normalize_or(ring_nrm[i][k]);
            push_quad_oriented(out, v00, v10, v11, v01, hint);
        }
    }

    // Watertight end caps (`3` tris per 5-sided end).
    let v_mid = 0.5 * (v_lo + v_hi);
    for (end_idx, outward) in [(0usize, -tans[0]), (spans, tans[spans])] {
        let n = outward.normalize_or(Vec3::X);
        let c = [cols[end_idx][0] * 0.80, cols[end_idx][1] * 0.80, cols[end_idx][2] * 0.80, 1.0];
        let v0 = make_vertex(ring_pos[end_idx][0], n, [0.15, v_mid], c);
        for k in 1..CORD_SIDES - 1 {
            let vk = make_vertex(ring_pos[end_idx][k], n, [0.35, v_mid], c);
            let vkn = make_vertex(ring_pos[end_idx][k + 1], n, [0.55, v_mid], c);
            push_tri_oriented(out, v0, vk, vkn, n);
        }
    }
}

/// Emits one sculpted 3D curved Knaaren ivory fang/tooth (`30 tris` hero, `22 tris` lean)
/// with lenticular-diamond blade cross-section and a built-in darkened hemp lashing collar
/// where it crosses the garland cord!
///
/// `archetype % 4` reproduces `dead_chaine_2.gf`'s exact 4-tooth repeating rhythm:
/// - `0`: Wide strong tribal fang pointing along `+v_dir`
/// - `1`: Slender sharp dagger tooth pointing along `+v_dir`
/// - `2`: Broad curved inverted shark-tooth wedge pointing along `-v_dir`
/// - `3`: Tall curved bone blade pointing along `+v_dir`
#[allow(clippy::too_many_arguments)]
fn emit_tribal_fang(
    out: &mut Vec<Vertex>,
    cord_pos: Vec3,
    tan: Vec3,
    v_dir: Vec3,
    side_n: Vec3,
    strip_h: f32,
    archetype: usize,
    seed: i32,
    lean_lod: bool,
    base_color: [f32; 4],
) {
    let (point_sign, h_frac, w_frac, thick_frac, curve_tan, curve_side) = match archetype % 4 {
        0 => (1.0f32, 0.84, 0.21, 0.11, 0.10, 0.05),
        1 => (1.0f32, 0.76, 0.15, 0.085, -0.08, -0.04),
        2 => (-1.0f32, 0.82, 0.25, 0.12, 0.14, 0.06),
        _ => (1.0f32, 0.86, 0.19, 0.105, -0.11, 0.05),
    };

    let jitter_h = 0.92 + 0.16 * garland_hash(seed, archetype as i32, 101);
    let jitter_lean = (garland_hash(seed, archetype as i32, 211) * 2.0 - 1.0) * 0.11;
    let jitter_out = (garland_hash(seed, archetype as i32, 307) * 2.0 - 1.0) * 0.08;

    let fang_len = (strip_h * h_frac * jitter_h).clamp(0.28, 2.30);
    let half_w = (strip_h * w_frac * 0.5).clamp(0.06, 0.36);
    let half_t = (strip_h * thick_frac * 0.5).clamp(0.04, 0.20);

    // Axis along fang from root -> tip (`point_sign` flips Tooth 2 cleanly!).
    let ax_v = (v_dir * point_sign + tan * jitter_lean + side_n * jitter_out).normalize_or(v_dir * point_sign);
    let ax_t = (tan - ax_v * tan.dot(ax_v)).normalize_or(tan);
    let ax_s = ax_t.cross(ax_v).normalize_or(side_n);

    // Cord passes near `0.42` along fang length (matching `dead_chaine_2.gf`'s mid-fang lashing).
    let root_p = cord_pos - ax_v * (fang_len * 0.42);
    let tip_p = root_p + ax_v * fang_len + ax_t * (fang_len * curve_tan) + ax_s * (fang_len * curve_side);

    // Evaluate centerline with smooth quadratic tusk curvature.
    let eval_spine = |t: f32| -> Vec3 {
        let bend = t * t;
        root_p + ax_v * (fang_len * t) + ax_t * (fang_len * curve_tan * bend) + ax_s * (fang_len * curve_side * bend)
    };

    // Axial stations `(t, width_scale, thick_scale)`:
    //   Hero (4 rings + tip = 30 tris): root(0.00) -> lash_lo(0.35) -> lash_hi(0.49) -> belly(0.74) -> tip(1.00)
    //   Lean (3 rings + tip = 22 tris): root(0.00) -> lash_lo(0.36) -> lash_hi(0.52) -> tip(1.00)
    let stations: &[(f32, f32, f32)] = if lean_lod {
        &[(0.00, 0.96, 0.88), (0.36, 1.06, 1.12), (0.52, 0.92, 1.04)]
    } else {
        &[
            (0.00, 0.96, 0.88),
            (0.35, 1.06, 1.12),
            (0.49, 1.02, 1.10),
            (0.74, 0.56, 0.60),
        ]
    };

    let dirs = [ax_t, ax_s, -ax_t, -ax_s];
    let n_rings = stations.len();
    let mut rings = [[Vec3::ZERO; 4]; 4];
    let mut norms = [[Vec3::Z; 4]; 4];
    for (ri, &(t, ws, ts)) in stations.iter().enumerate() {
        let c = eval_spine(t);
        let rw = half_w * ws;
        let rt = half_t * ts;
        let rads = [rw, rt, rw, rt];
        for k in 0..4 {
            rings[ri][k] = c + dirs[k] * rads[k];
            // Crisp sculpted blade normals tilted gently toward tip for specular edge highlights.
            norms[ri][k] = (dirs[k] * 0.92 + ax_v * (0.28 * t - 0.08)).normalize_or(dirs[k]);
        }
    }

    let u_phase = garland_hash(seed, archetype as i32, 419);
    let [fv_lo, fv_hi] = BAND_FANG_V;
    let [hv_lo, hv_hi] = BAND_HEMP_V;

    // 1. Watertight root base cap (2 tris, darkened root marrow occlusion).
    let root_n = -ax_v;
    let c_root = clamp_color([base_color[0] * 0.72, base_color[1] * 0.70, base_color[2] * 0.66, 1.0]);
    let rv0 = make_vertex(rings[0][0], root_n, [u_phase, fv_lo], c_root);
    let rv1 = make_vertex(rings[0][1], root_n, [u_phase + 0.25, fv_lo], c_root);
    let rv2 = make_vertex(rings[0][2], root_n, [u_phase + 0.50, fv_lo], c_root);
    let rv3 = make_vertex(rings[0][3], root_n, [u_phase + 0.75, fv_lo], c_root);
    push_quad_oriented(out, rv0, rv1, rv2, rv3, root_n);

    // 2. Sculpted shaft rings — span `ri == 1` (`lash_lo -> lash_hi`) maps directly to darkened
    //    Knaaren hemp Band 2 so every fang sits tightly lashed to the garland cord at zero extra cost!
    for ri in 0..n_rings - 1 {
        let is_lashing = ri == 1;
        let (v0, v1, shade0, shade1) = if is_lashing {
            (hv_lo, hv_hi, 0.74f32, 0.74f32)
        } else {
            let t0 = stations[ri].0;
            let t1 = stations[ri + 1].0;
            (
                fv_lo + t0 * (fv_hi - fv_lo),
                fv_lo + t1 * (fv_hi - fv_lo),
                0.86 + 0.16 * t0,
                0.86 + 0.16 * t1,
            )
        };
        let c0 = clamp_color([base_color[0] * shade0, base_color[1] * shade0, base_color[2] * shade0, 1.0]);
        let c1 = clamp_color([base_color[0] * shade1, base_color[1] * shade1, base_color[2] * shade1, 1.0]);

        for k in 0..4 {
            let kn = (k + 1) % 4;
            let ua = u_phase + (k as f32) * 0.25;
            let ub = u_phase + ((k + 1) as f32) * 0.25;
            let q00 = make_vertex(rings[ri][k], norms[ri][k], [ua, v0], c0);
            let q10 = make_vertex(rings[ri + 1][k], norms[ri + 1][k], [ua, v1], c1);
            let q11 = make_vertex(rings[ri + 1][kn], norms[ri + 1][kn], [ub, v1], c1);
            let q01 = make_vertex(rings[ri][kn], norms[ri][kn], [ub, v0], c0);
            let hint = (norms[ri][k] + norms[ri + 1][k] + norms[ri + 1][kn] + norms[ri][kn])
                .normalize_or(dirs[k]);
            push_quad_oriented(out, q00, q10, q11, q01, hint);
        }
    }

    // 3. Tapered ivory enamel tip cone (4 tris).
    let last = n_rings - 1;
    let t_last = stations[last].0;
    let v_last = fv_lo + t_last * (fv_hi - fv_lo);
    let c_last = clamp_color([
        base_color[0] * (0.88 + 0.14 * t_last),
        base_color[1] * (0.88 + 0.14 * t_last),
        base_color[2] * (0.88 + 0.14 * t_last),
        1.0,
    ]);
    let c_tip = clamp_color([base_color[0] * 1.06, base_color[1] * 1.05, base_color[2] * 1.03, 1.0]);
    for k in 0..4 {
        let kn = (k + 1) % 4;
        let ua = u_phase + (k as f32) * 0.25;
        let ub = u_phase + ((k + 1) as f32) * 0.25;
        let tip_n = (norms[last][k] + norms[last][kn] + ax_v * 1.35).normalize_or(ax_v);
        let va = make_vertex(rings[last][k], norms[last][k], [ua, v_last], c_last);
        let vb = make_vertex(rings[last][kn], norms[last][kn], [ub, v_last], c_last);
        let vt = make_vertex(tip_p, tip_n, [0.5 * (ua + ub), fv_hi], c_tip);
        push_tri_oriented(out, va, vb, vt, tip_n);
    }
}

/// Emits one carved 3D oval grooved bone bead (`16 tris` watertight smooth-normal barrel)
/// strung along tangent `tan` (matching `dead_chaine_2.gf`'s middle bone-bead chain!).
#[allow(clippy::too_many_arguments)]
fn emit_oval_bone_bead(
    out: &mut Vec<Vertex>,
    center: Vec3,
    tan: Vec3,
    v_dir: Vec3,
    side_n: Vec3,
    half_len: f32,
    radius_v: f32,
    radius_s: f32,
    u_phase: f32,
    base_color: [f32; 4],
) {
    let ax_v = (v_dir - tan * v_dir.dot(tan)).normalize_or(v_dir);
    let ax_s = tan.cross(ax_v).normalize_or(side_n);
    let dirs = [ax_v, ax_s, -ax_v, -ax_s];
    let rads = [radius_v, radius_s, radius_v, radius_s];

    let cap_a = center - tan * half_len;
    let cap_b = center + tan * half_len;
    let ring_a_c = center - tan * (half_len * 0.36);
    let ring_b_c = center + tan * (half_len * 0.36);

    let mut ra = [Vec3::ZERO; 4];
    let mut rb = [Vec3::ZERO; 4];
    let mut na = [Vec3::Z; 4];
    let mut nb = [Vec3::Z; 4];
    for k in 0..4 {
        ra[k] = ring_a_c + dirs[k] * rads[k];
        rb[k] = ring_b_c + dirs[k] * rads[k];
        na[k] = (dirs[k] * 0.90 - tan * 0.43).normalize_or(dirs[k]);
        nb[k] = (dirs[k] * 0.90 + tan * 0.43).normalize_or(dirs[k]);
    }

    let [bv_lo, bv_hi] = BAND_BEAD_V;
    let v_span = bv_hi - bv_lo;
    let v_a = bv_lo + 0.24 * v_span;
    let v_b = bv_lo + 0.76 * v_span;

    let c_body = clamp_color([base_color[0] * 1.03, base_color[1] * 1.02, base_color[2] * 0.99, 1.0]);
    let c_end = clamp_color([base_color[0] * 0.80, base_color[1] * 0.78, base_color[2] * 0.75, 1.0]);

    for k in 0..4 {
        let kn = (k + 1) % 4;
        let ua = u_phase + (k as f32) * 0.25;
        let ub = u_phase + ((k + 1) as f32) * 0.25;
        let um = 0.5 * (ua + ub);

        // Central carved bone barrel (`8 tris`)
        let v00 = make_vertex(ra[k], na[k], [ua, v_a], c_body);
        let v10 = make_vertex(rb[k], nb[k], [ua, v_b], c_body);
        let v11 = make_vertex(rb[kn], nb[kn], [ub, v_b], c_body);
        let v01 = make_vertex(ra[kn], na[kn], [ub, v_a], c_body);
        let hint = (na[k] + nb[k] + nb[kn] + na[kn]).normalize_or(dirs[k]);
        push_quad_oriented(out, v00, v10, v11, v01, hint);

        // Tapered collar ends (`4 + 4 = 8 tris`)
        let na_cap = (na[k] + na[kn] - tan * 1.1).normalize_or(-tan);
        let nb_cap = (nb[k] + nb[kn] + tan * 1.1).normalize_or(tan);
        let pa = make_vertex(cap_a, na_cap, [um, bv_lo], c_end);
        let pb = make_vertex(cap_b, nb_cap, [um, bv_hi], c_end);
        push_tri_oriented(out, v01, v00, pa, na_cap);
        push_tri_oriented(out, v10, v11, pb, nb_cap);
    }
}

/// Emits a compact 8-triangle octahedral carved bone or hemp spacer knot bead.
#[allow(clippy::too_many_arguments)]
fn emit_spacer_bead(
    out: &mut Vec<Vertex>,
    center: Vec3,
    tan: Vec3,
    v_dir: Vec3,
    side_n: Vec3,
    radius: f32,
    use_hemp_band: bool,
    base_color: [f32; 4],
) {
    let ax_v = (v_dir - tan * v_dir.dot(tan)).normalize_or(v_dir);
    let ax_s = tan.cross(ax_v).normalize_or(side_n);
    let dirs = [ax_v, ax_s, -ax_v, -ax_s];
    let eq = dirs.map(|d| center + d * radius);
    let cap_a = center - tan * (radius * 1.10);
    let cap_b = center + tan * (radius * 1.10);

    let [v_lo, v_hi] = if use_hemp_band { BAND_HEMP_V } else { BAND_BEAD_V };
    let v_mid = 0.5 * (v_lo + v_hi);
    let c_mid = clamp_color([base_color[0] * 0.92, base_color[1] * 0.90, base_color[2] * 0.86, 1.0]);
    let c_end = clamp_color([base_color[0] * 0.78, base_color[1] * 0.76, base_color[2] * 0.72, 1.0]);

    for k in 0..4 {
        let kn = (k + 1) % 4;
        let ua = (k as f32) * 0.25;
        let ub = ((k + 1) as f32) * 0.25;
        let um = 0.5 * (ua + ub);
        let na = (dirs[k] + dirs[kn] - tan).normalize_or(-tan);
        let nb = (dirs[k] + dirs[kn] + tan).normalize_or(tan);
        let ek = make_vertex(eq[k], dirs[k], [ua, v_mid], c_mid);
        let ekn = make_vertex(eq[kn], dirs[kn], [ub, v_mid], c_mid);
        let pa = make_vertex(cap_a, na, [um, v_lo], c_end);
        let pb = make_vertex(cap_b, nb, [um, v_hi], c_end);
        push_tri_oriented(out, ekn, ek, pa, na);
        push_tri_oriented(out, ek, ekn, pb, nb);
    }
}

/// Emits a weathered 3D wooden rail bar along the bottom `v = 0.875` band of a full-tile ribbon.
fn emit_wood_rail(out: &mut Vec<Vertex>, strip: &GarlandStrip, spans: usize) {
    let spans = spans.max(1);
    let [v_lo, v_hi] = BAND_WOOD_V;
    let v_mid = 0.5 * (v_lo + v_hi);
    let v_span_total = (strip.v_hi - strip.v_lo).max(0.25);
    let rail_h = (strip.avg_height * (0.24 / v_span_total)).clamp(0.12, 0.75);
    let half_h = rail_h * 0.5;
    let half_t = (rail_h * 0.34).clamp(0.05, 0.28);

    let mut rings = Vec::with_capacity(spans + 1);
    let mut norms = Vec::with_capacity(spans + 1);
    let mut cols = Vec::with_capacity(spans + 1);
    let mut us = Vec::with_capacity(spans + 1);
    let mut tans = Vec::with_capacity(spans + 1);

    let mut acc_s = 0.0f32;
    let mut prev_p = Vec3::ZERO;
    for i in 0..=spans {
        let s = (i as f32 / spans as f32) * strip.total_len;
        let (p, tan, v_dir, _, col) = strip.eval_at(s, 0.875);
        if i > 0 {
            acc_s += (p - prev_p).length();
        }
        prev_p = p;
        let ax_v = (v_dir - tan * v_dir.dot(tan)).normalize_or(v_dir);
        let ax_s = tan.cross(ax_v).normalize_or(strip.plane_hint);
        rings.push([
            p - ax_v * half_h - ax_s * half_t,
            p + ax_v * half_h - ax_s * half_t,
            p + ax_v * half_h + ax_s * half_t,
            p - ax_v * half_h + ax_s * half_t,
        ]);
        norms.push([-ax_s, ax_v, ax_s, -ax_v]);
        cols.push(col);
        us.push(acc_s / (rail_h * 2.5).max(0.5));
        tans.push(tan);
    }

    let face_v = [[v_lo, v_hi], [v_lo, v_mid], [v_lo, v_hi], [v_mid, v_hi]];
    for i in 0..spans {
        for f in 0..4 {
            let fn_dir = norms[i][f];
            let k0 = f;
            let k1 = (f + 1) % 4;
            let [fva, fvb] = face_v[f];
            let v00 = make_vertex(rings[i][k0], fn_dir, [us[i], fva], cols[i]);
            let v10 = make_vertex(rings[i + 1][k0], fn_dir, [us[i + 1], fva], cols[i + 1]);
            let v11 = make_vertex(rings[i + 1][k1], fn_dir, [us[i + 1], fvb], cols[i + 1]);
            let v01 = make_vertex(rings[i][k1], fn_dir, [us[i], fvb], cols[i]);
            push_quad_oriented(out, v00, v10, v11, v01, fn_dir);
        }
    }
    for (ei, outward) in [(0usize, -tans[0]), (spans, tans[spans])] {
        let n = outward.normalize_or(Vec3::X);
        let c = clamp_color([cols[ei][0] * 0.78, cols[ei][1] * 0.78, cols[ei][2] * 0.78, 1.0]);
        let q0 = make_vertex(rings[ei][0], n, [0.1, v_lo], c);
        let q1 = make_vertex(rings[ei][1], n, [0.1, v_hi], c);
        let q2 = make_vertex(rings[ei][2], n, [0.3, v_hi], c);
        let q3 = make_vertex(rings[ei][3], n, [0.3, v_lo], c);
        push_quad_oriented(out, q0, q1, q2, q3, n);
    }
}

// =============================================================================
// Top-Level Knaaren Bone Garland Mesh Builder
// =============================================================================

/// Converts a static `knagrott/dead_chaine_2.gf` draw (`orig_verts`) into
/// sculpted 3D Knaaren bone-tooth & braided hemp garlands while preserving
/// already-3D solid wooden posts (`V >= 0.72`) untouched and respecting the
/// hard per-draw triangle ceiling (`<= 5,600` tris).
pub fn build_knaaren_garland_mesh(orig_verts: &[Vertex]) -> (Vec<Vertex>, KnaarenGarlandStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), KnaarenGarlandStats::default());
    }

    let mut tris = Vec::with_capacity(input_triangles);
    for chunk in orig_verts.chunks_exact(3) {
        let p = [
            Vec3::from(chunk[0].position),
            Vec3::from(chunk[1].position),
            Vec3::from(chunk[2].position),
        ];
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            continue;
        }
        let g = (p[1] - p[0]).cross(p[2] - p[0]);
        let len2 = g.length();
        if len2 < 1e-6 {
            continue;
        }
        let uv = [
            Vec2::from(chunk[0].uv0),
            Vec2::from(chunk[1].uv0),
            Vec2::from(chunk[2].uv0),
        ];
        if !uv[0].is_finite() || !uv[1].is_finite() || !uv[2].is_finite() {
            continue;
        }
        tris.push(InputTri {
            p,
            uv,
            color: [chunk[0].color, chunk[1].color, chunk[2].color],
            fn_unit: g / len2,
            area: len2 * 0.5,
            rkeys: [
                vkey(p[0], RIBBON_WELD_SCALE),
                vkey(p[1], RIBBON_WELD_SCALE),
                vkey(p[2], RIBBON_WELD_SCALE),
            ],
            gkeys: [
                vkey(p[0], GRAPH_WELD_SCALE),
                vkey(p[1], GRAPH_WELD_SCALE),
                vkey(p[2], GRAPH_WELD_SCALE),
            ],
            u_lo: uv[0].x.min(uv[1].x).min(uv[2].x),
            u_hi: uv[0].x.max(uv[1].x).max(uv[2].x),
            v_lo: uv[0].y.min(uv[1].y).min(uv[2].y),
            v_hi: uv[0].y.max(uv[1].y).max(uv[2].y),
        });
    }

    if tris.is_empty() {
        return (Vec::new(), KnaarenGarlandStats { input_triangles, ..Default::default() });
    }

    let comps = split_components(&tris);
    let mut skipped_solid_components = 0usize;
    let mut strips: Vec<GarlandStrip> = Vec::new();

    for comp in &comps {
        let mut total_area = 0.0f32;
        let mut wood_only_area = 0.0f32;
        let mut comp_v_lo = f32::INFINITY;
        let mut comp_v_hi = f32::NEG_INFINITY;
        for &ti in comp {
            let t = &tris[ti];
            total_area += t.area;
            comp_v_lo = comp_v_lo.min(t.v_lo);
            comp_v_hi = comp_v_hi.max(t.v_hi);
            if t.v_lo >= 0.72 {
                wood_only_area += t.area;
            }
        }
        // Solid 3D wooden fence posts (`Knaar_70 node=132`, `V ∈ [0.75..0.99]`) must stay untouched!
        if total_area <= 1e-6 || wood_only_area >= 0.90 * total_area || comp_v_lo >= 0.72 {
            skipped_solid_components += 1;
            continue;
        }

        let (quads, paired_tris) = extract_ribbon_quads(&tris, comp);
        let comp_v_span = (comp_v_hi - comp_v_lo).max(1e-4);
        let avg_quad_v_span = if quads.is_empty() {
            0.0
        } else {
            quads
                .iter()
                .map(|q| 0.5 * ((q.v0_hi - q.v0_lo).abs() + (q.v1_hi - q.v1_lo).abs()))
                .sum::<f32>()
                / quads.len() as f32
        };
        let chained = if !quads.is_empty() && paired_tris * 5 >= comp.len() * 4 && avg_quad_v_span >= 0.70 * comp_v_span {
            chain_ribbon_quads(&quads)
        } else {
            Vec::new()
        };
        // A clean connected ribbon component chains into 1–2 continuous strips; if an irregular
        // triangulated fang parapet fragments into >2 tiny quads (or fails pairing), extract its
        // smooth geodesic curve spine instead!
        if !chained.is_empty() && chained.len() <= 2 {
            strips.extend(chained);
        } else if comp_v_lo < 0.48 && comp_v_hi <= 0.68 {
            if let Some(strip) = extract_geodesic_garland(&tris, comp) {
                strips.push(strip);
            }
        } else if !chained.is_empty() {
            strips.extend(chained);
        } else if !quads.is_empty() {
            strips.extend(chain_ribbon_quads(&quads));
        }
    }

    if strips.is_empty() {
        return (
            Vec::new(),
            KnaarenGarlandStats {
                input_triangles,
                skipped_solid_components,
                ..Default::default()
            },
        );
    }

    // Plan element counts across all strips and apply adaptive LOD so every draw stays
    // strictly `<= MAX_DRAW_TRIS` (`5,600`) and `Knaar_70` stays `< 8,000` tris total.
    struct StripPlan {
        cord_spans: usize,
        fang_count: usize,
        bead_count: usize,
        rail_spans: usize,
    }
    let mut plans: Vec<StripPlan> = Vec::with_capacity(strips.len());
    for s in &strips {
        let cord_spans = (s.total_len / 2.2).round().clamp(2.0, 24.0) as usize;
        let fang_count = if s.has_fangs {
            // 4 alternating carved tribal fangs per U tile (sized to the fang band height, not full tile).
            let v_span_eff = (s.v_hi - s.v_lo).max(0.25);
            let fang_band_h = (s.avg_height * (0.50 / v_span_eff)).min(s.avg_height * 1.05);
            let by_u = (s.u_tiles * 4.0).round() as usize;
            let by_len = (s.total_len / (fang_band_h * 0.65).clamp(0.42, 2.2)).round() as usize;
            by_u.min(by_len.max(2)).max(2)
        } else {
            0
        };
        let bead_count = if s.has_beads {
            // Plump oval bone beads along the middle chain band (`node=131`: ~206m -> ~100 oval beads).
            let v_span_eff = (s.v_hi - s.v_lo).max(0.18);
            let bead_band_h = (s.avg_height * (0.20 / v_span_eff)).min(s.avg_height * 0.92);
            let pitch = (bead_band_h * 2.45).clamp(1.55, 2.85);
            let by_len = (s.total_len / pitch).round() as usize;
            let by_u = (s.u_tiles * 3.0).round() as usize;
            by_len.min(by_u.max(3)).max(2)
        } else {
            0
        };
        let rail_spans = if s.has_wood_rail { (s.total_len / 3.0).round().clamp(1.0, 12.0) as usize } else { 0 };
        plans.push(StripPlan { cord_spans, fang_count, bead_count, rail_spans });
    }

    let estimate_tris = |plans: &[StripPlan], lean: bool| -> usize {
        let fang_t = if lean { 22 } else { 30 };
        let fang_spacer_t = 8; // 1 compact bone spacer bead between adjacent fangs
        let oval_bead_t = 16;
        let bead_spacer_t = 8;
        let mut tot = 0usize;
        for (s, p) in strips.iter().zip(plans) {
            if s.has_fangs {
                tot += p.cord_spans * (CORD_SIDES * 2) + 6;
                tot += p.fang_count * fang_t + p.fang_count.saturating_sub(1) * fang_spacer_t;
            }
            if s.has_beads {
                tot += p.cord_spans * (CORD_SIDES * 2) + 6;
                tot += p.bead_count * oval_bead_t + p.bead_count.saturating_sub(1) * bead_spacer_t;
            }
            if s.has_wood_rail {
                tot += p.rail_spans * 8 + 4;
            }
        }
        tot
    };

    let mut use_lean_lod = false;
    if estimate_tris(&plans, false) > MAX_DRAW_TRIS {
        use_lean_lod = true;
    }
    let mut est = estimate_tris(&plans, use_lean_lod);
    if est > MAX_DRAW_TRIS {
        // Proportionally trim ornament density (and cord spans if extreme) to guarantee strict cap.
        let scale = (MAX_DRAW_TRIS as f32 * 0.94) / est as f32;
        for p in &mut plans {
            if p.fang_count > 2 {
                p.fang_count = ((p.fang_count as f32 * scale).floor() as usize).max(2);
            }
            if p.bead_count > 2 {
                p.bead_count = ((p.bead_count as f32 * scale).floor() as usize).max(2);
            }
            if p.cord_spans > 2 {
                p.cord_spans = ((p.cord_spans as f32 * scale.max(0.5)).floor() as usize).max(2);
            }
        }
        est = estimate_tris(&plans, use_lean_lod);
        // Final deterministic trim if rounding still sits marginally above ceiling.
        while est > MAX_DRAW_TRIS {
            let mut trimmed = false;
            for pi in 0..plans.len() {
                if plans[pi].fang_count > 2 && est > MAX_DRAW_TRIS {
                    plans[pi].fang_count -= 1;
                    est = estimate_tris(&plans, use_lean_lod);
                    trimmed = true;
                }
                if plans[pi].bead_count > 2 && est > MAX_DRAW_TRIS {
                    plans[pi].bead_count -= 1;
                    est = estimate_tris(&plans, use_lean_lod);
                    trimmed = true;
                }
            }
            if !trimmed {
                break;
            }
        }
    }

    let mut out = Vec::with_capacity(est * 3 + 128);
    let mut fang_garlands = 0usize;
    let mut bead_garlands = 0usize;
    let mut total_fangs = 0usize;
    let mut total_beads = 0usize;
    let mut total_rails = 0usize;

    for (si, (strip, plan)) in strips.iter().zip(&plans).enumerate() {
        if strip.total_len < 0.08 {
            continue;
        }
        let seed_base = (strip.p_lo[0].x * 7.0).round() as i32
            ^ ((strip.p_lo[0].y * 13.0).round() as i32)
            ^ (si as i32 * 53);
        let u_phase = garland_hash(seed_base, si as i32, 613);

        // 1. Top Band (`v ≈ 0.27`): Twisted hemp cord + carved tribal ivory fangs + spacer beads.
        if strip.has_fangs && plan.fang_count > 0 {
            fang_garlands += 1;
            let v_cord = 0.27_f32.clamp(strip.v_lo, strip.v_hi);
            let v_span_eff = (strip.v_hi - strip.v_lo).max(0.25);
            let fang_band_h = (strip.avg_height * (0.50 / v_span_eff)).min(strip.avg_height * 1.05);
            let cord_r = (fang_band_h * 0.048).clamp(0.032, 0.125);

            emit_twisted_cord(&mut out, strip, v_cord, cord_r, plan.cord_spans, u_phase);

            let step = strip.total_len / plan.fang_count as f32;
            for fi in 0..plan.fang_count {
                let s = (fi as f32 + 0.5) * step;
                let (pos, tan, v_dir, _, col) = strip.eval_at(s, v_cord);
                let side_n = tan.cross(v_dir).normalize_or(strip.plane_hint);
                emit_tribal_fang(
                    &mut out,
                    pos,
                    tan,
                    v_dir,
                    side_n,
                    fang_band_h,
                    fi,
                    seed_base + fi as i32,
                    use_lean_lod,
                    col,
                );
                total_fangs += 1;

                // Small carved bone bead strung on the cord midway between consecutive fangs.
                if fi + 1 < plan.fang_count {
                    let s_mid = (fi as f32 + 1.0) * step;
                    let (bp, btan, bv, _, bcol) = strip.eval_at(s_mid, v_cord);
                    let bs = btan.cross(bv).normalize_or(strip.plane_hint);
                    let bead_r = (cord_r * 1.95).clamp(0.065, 0.24);
                    emit_spacer_bead(&mut out, bp, btan, bv, bs, bead_r, false, bcol);
                    total_beads += 1;
                }
            }
        }

        // 2. Middle Band (`v ≈ 0.64`): Twisted hemp cord + carved oval grooved bone beads + knots.
        if strip.has_beads && plan.bead_count > 0 {
            bead_garlands += 1;
            let v_cord = 0.64_f32.clamp(strip.v_lo, strip.v_hi);
            let v_span_eff = (strip.v_hi - strip.v_lo).max(0.18);
            let bead_band_h = (strip.avg_height * (0.20 / v_span_eff)).min(strip.avg_height * 0.92);
            let cord_r = (bead_band_h * 0.14).clamp(0.032, 0.115);

            emit_twisted_cord(&mut out, strip, v_cord, cord_r, plan.cord_spans, u_phase + 0.37);

            let step = strip.total_len / plan.bead_count as f32;
            let bead_half_len = (step * 0.39).clamp(0.12, 0.85);
            let bead_rv = (bead_band_h * 0.44).clamp(0.075, 0.38);
            let bead_rs = (bead_rv * 0.84).clamp(0.065, 0.32);

            for bi in 0..plan.bead_count {
                let s = (bi as f32 + 0.5) * step;
                let (pos, tan, v_dir, _, col) = strip.eval_at(s, v_cord);
                let side_n = tan.cross(v_dir).normalize_or(strip.plane_hint);
                let b_phase = garland_hash(seed_base + bi as i32, 7, 733);
                emit_oval_bone_bead(
                    &mut out,
                    pos,
                    tan,
                    v_dir,
                    side_n,
                    bead_half_len,
                    bead_rv,
                    bead_rs,
                    b_phase,
                    col,
                );
                total_beads += 1;

                // Small hemp/bone spacer knot between adjacent oval beads.
                if bi + 1 < plan.bead_count {
                    let s_mid = (bi as f32 + 1.0) * step;
                    let (kp, ktan, kv, _, kcol) = strip.eval_at(s_mid, v_cord);
                    let ks = ktan.cross(kv).normalize_or(strip.plane_hint);
                    let knot_r = (cord_r * 1.65).clamp(0.055, 0.18);
                    emit_spacer_bead(&mut out, kp, ktan, kv, ks, knot_r, true, kcol);
                    total_beads += 1;
                }
            }
        }

        // 3. Bottom Band (`v ≈ 0.875`): Weathered 3D wooden rail bar (only on full-tile ribbons).
        if strip.has_wood_rail && plan.rail_spans > 0 {
            emit_wood_rail(&mut out, strip, plan.rail_spans);
            total_rails += 1;
        }
    }

    let stats = KnaarenGarlandStats {
        input_triangles,
        skipped_solid_components,
        fang_garlands,
        bead_garlands,
        total_fangs,
        total_beads,
        total_rails,
        used_lean_lod: use_lean_lod,
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 4-Band Procedural Knaaren Bone-Garland PBR Atlas
//   Band 0 [y =   0..128]: Carved Aged Ivory Fang (root -> ivory body -> enamel tip)
//   Band 1 [y = 128..256]: Carved Grooved Oval Ivory Bone Bead
//   Band 2 [y = 256..384]: Braided Twisted Dark Knaaren Hemp Cord & Lashings
//   Band 3 [y = 384..512]: Weathered Dark Desert Knaaren Wooden Rail
// =============================================================================

#[inline]
fn vnoise_periodic(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let tx = x - fx;
    let ty = y - fy;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let x0 = ix.rem_euclid(px);
    let x1 = (ix + 1).rem_euclid(px);
    let y0 = iy.rem_euclid(py);
    let y1 = (iy + 1).rem_euclid(py);
    let c00 = garland_hash(x0, y0, seed);
    let c10 = garland_hash(x1, y0, seed);
    let c01 = garland_hash(x0, y1, seed);
    let c11 = garland_hash(x1, y1, seed);
    let a = c00 + (c10 - c00) * sx;
    let b = c01 + (c11 - c01) * sx;
    a + (b - a) * sy
}

#[inline]
fn fbm_periodic(u: f32, v: f32, fx: i32, fy: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut cx = fx;
    let mut cy = fy;
    for oct in 0..octaves {
        sum += vnoise_periodic(u * cx as f32, v * cy as f32, cx, cy, seed + oct * 37) * amp;
        norm += amp;
        amp *= 0.5;
        cx *= 2;
        cy *= 2;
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

/// Evaluates height, albedo RGB, metallic (`<= 0.05`), and roughness for one pixel of band `0..4`.
fn eval_garland_band(band: usize, lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    match band {
        // Band 0: Carved Aged Ivory Fang / Tooth
        // `lv = 0` darkened marrow root -> `lv = 0.5` striated warm bone -> `lv = 1.0` polished tip
        0 => {
            let striation = fbm_periodic(lu, lv, 36, 4, 3, 19);
            let macro_age = fbm_periodic(lu, lv, 6, 4, 3, 53);
            let marrow_speck = fbm_periodic(lu, lv, 48, 24, 2, 97);
            let crack = smoothstep(0.76, 0.90, fbm_periodic(lu, lv, 18, 3, 2, 131)) * (1.0 - lv * 0.65);

            // Root fluting grooves near `lv < 0.30`
            let root_mask = 1.0 - smoothstep(0.08, 0.38, lv + (macro_age - 0.5) * 0.14);
            let flute = 0.5 + 0.5 * (TAU * (lu * 8.0 + (macro_age - 0.5) * 0.3)).sin();
            let tip_polish = smoothstep(0.55, 0.98, lv);
            let pit = smoothstep(0.70, 0.88, marrow_speck) * (1.0 - tip_polish * 0.72);

            let h = 0.50
                + 0.24 * striation
                + 0.20 * flute * (0.35 + 0.65 * root_mask)
                - 0.26 * pit
                - 0.24 * crack;

            let root_stain = [0.320, 0.255, 0.145];
            let aged_bone = [0.640, 0.555, 0.365];
            let warm_ivory = [0.805, 0.735, 0.545];
            let enamel_tip = [0.895, 0.855, 0.715];
            let marrow_dark = [0.265, 0.210, 0.120];

            let mut col = mix3(aged_bone, warm_ivory, smoothstep(0.18, 0.82, striation * 0.55 + macro_age * 0.45));
            col = mix3(col, enamel_tip, tip_polish * 0.78);
            col = mix3(col, root_stain, root_mask * 0.74);
            col = mix3(col, marrow_dark, (pit * 0.62 + crack * 0.55).clamp(0.0, 0.85));
            let ao = 0.82 + 0.18 * smoothstep(0.15, 0.75, h);
            for c in &mut col {
                *c = (*c * ao).clamp(0.06, 0.95);
            }

            // Polished ivory enamel tip (`0.38`) -> aged mid-bone (`0.46–0.52`) -> porous root (`0.58`).
            let roughness = (0.52 - 0.13 * tip_polish + 0.06 * root_mask + 0.05 * pit - 0.03 * striation)
                .clamp(0.38, 0.58);
            let metallic = (0.025 * tip_polish).clamp(0.0, 0.04);
            (h, col, metallic, roughness)
        }
        // Band 1: Carved Oval Ivory Bone Bead (central recessed tribal groove at `lv = 0.50`)
        1 => {
            let dist_eq = (lv - 0.50).abs() * 2.0; // 0 at equator groove, 1 at ends
            let grain = fbm_periodic(lu, lv, 28, 6, 3, 173);
            let macro_n = fbm_periodic(lu, lv, 8, 4, 3, 211);
            let pores = fbm_periodic(lu, lv, 44, 22, 2, 251);

            // Recessed horizontal groove right at `lv = 0.50` matching `dead_chaine_2.gf` row 2!
            let groove = 1.0 - smoothstep(0.05, 0.24, dist_eq + (macro_n - 0.5) * 0.06);
            let lobe = (1.0 - ((dist_eq - 0.52) / 0.50).powi(2)).max(0.0).powf(0.65);
            let pit = smoothstep(0.72, 0.90, pores);

            let h = 0.34 + 0.44 * lobe - 0.34 * groove + 0.12 * grain - 0.14 * pit;

            let groove_dark = [0.225, 0.175, 0.095];
            let aged_bone = [0.560, 0.475, 0.295];
            let polished_bone = [0.785, 0.700, 0.485];

            let mut col = mix3(aged_bone, polished_bone, smoothstep(0.20, 0.85, lobe * 0.65 + grain * 0.35));
            col = mix3(col, groove_dark, (groove * 0.82 + pit * 0.45).clamp(0.0, 0.90));
            let end_ao = 1.0 - 0.28 * smoothstep(0.72, 1.0, dist_eq);
            for c in &mut col {
                *c = (*c * end_ao).clamp(0.05, 0.92);
            }

            let roughness = (0.44 + 0.12 * groove + 0.04 * pit + 0.04 * (1.0 - lobe)).clamp(0.39, 0.58);
            let metallic = (0.02 * lobe * (1.0 - groove)).clamp(0.0, 0.04);
            (h, col, metallic, roughness)
        }
        // Band 2: Twisted 3-Strand Dark Knaaren Hemp Cord & Lashings (periodic in U & V!)
        2 => {
            let macro_v = fbm_periodic(lu, lv, 6, 3, 3, 313);
            let warp = (macro_v - 0.5) * 0.12;
            let helix = (6.0 * lu + 3.0 * lv + warp).rem_euclid(1.0);
            let s = (helix - 0.5) * 2.0;
            let dome = (1.0 - s * s).max(0.0).powf(0.72);

            let along_u = (lu - 2.0 * lv).rem_euclid(1.0);
            let across_v = (2.0 * lu + lv).rem_euclid(1.0);
            let fib_long = fbm_periodic(along_u, across_v, 6, 36, 3, 353);
            let fib_micro = fbm_periodic(along_u, across_v, 12, 72, 2, 389);
            let sub_yarn = 0.5 + 0.5 * (TAU * (12.0 * lu - 6.0 * lv + warp * 3.0)).sin();

            let h = 0.54 * dome + 0.13 * sub_yarn * (0.3 + 0.7 * dome) + 0.21 * fib_long + 0.12 * fib_micro;

            let crevice = [0.135, 0.095, 0.045];
            let dark_hemp = [0.295, 0.220, 0.115];
            let mid_hemp = [0.460, 0.355, 0.195];
            let ridge_hemp = [0.625, 0.495, 0.285];

            let ft = fib_long * 0.65 + fib_micro * 0.35;
            let mut col = mix3(dark_hemp, mid_hemp, smoothstep(0.18, 0.76, ft));
            col = mix3(col, ridge_hemp, smoothstep(0.38, 0.92, dome * 0.65 + ft * 0.35) * 0.74);
            col = mix3(crevice, col, smoothstep(0.0, 0.30, dome));
            let ao = 0.38 + 0.62 * smoothstep(0.02, 0.48, dome);
            for c in &mut col {
                *c = (*c * ao * (0.86 + 0.24 * macro_v)).clamp(0.03, 0.90);
            }

            let roughness = (0.935 - 0.075 * dome - 0.015 * ft).clamp(0.84, 0.95);
            (h, col, 0.0, roughness)
        }
        // Band 3: Weathered Dark Desert Knaaren Wooden Rail
        _ => {
            let grain_w = fbm_periodic(lu, lv, 6, 28, 3, 443);
            let grain_f = fbm_periodic(lu, lv, 12, 64, 2, 479);
            let knot_n = fbm_periodic(lu, lv, 4, 8, 3, 521);
            let planks = 0.5 + 0.5 * (TAU * (lv * 4.0 + (knot_n - 0.5) * 0.65)).sin();
            let crack = smoothstep(0.76, 0.90, fbm_periodic(lu, lv, 6, 40, 2, 563));
            let top_shadow = 1.0 - 0.42 * (1.0 - smoothstep(0.0, 0.22, lv));

            let h = 0.42 * grain_w + 0.22 * planks + 0.22 * grain_f - 0.26 * crack;

            let dark_wood = [0.215, 0.165, 0.088];
            let mid_wood = [0.435, 0.355, 0.200];
            let bleached_wood = [0.585, 0.495, 0.300];

            let mut col = mix3(dark_wood, mid_wood, smoothstep(0.18, 0.78, grain_w * 0.6 + planks * 0.4));
            col = mix3(col, bleached_wood, smoothstep(0.55, 0.90, grain_f) * 0.42);
            col = mix3(col, [0.11, 0.08, 0.04], crack * 0.72);
            for c in &mut col {
                *c = (*c * top_shadow * (0.88 + 0.22 * knot_n)).clamp(0.03, 0.88);
            }

            let roughness = (0.86 - 0.08 * grain_w + 0.04 * crack).clamp(0.75, 0.88);
            (h, col, 0.0, roughness)
        }
    }
}

/// Synthesizes the 512×512 pure-Rust 4-band PBR atlas for 3D Knaaren bone garlands.
pub fn build_knaaren_garland_pbr_textures() -> KnaarenGarlandPbrTextures {
    let size = KNAAREN_GARLAND_ATLAS_SIZE as usize;
    let band_h = size / 4; // 128px per band

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * band_h];
    let mut mets = vec![0.0f32; size * band_h];
    let mut roughs = vec![0.0f32; size * band_h];

    let pad = 10.0f32;
    let inner_h = band_h as f32 - 2.0 * pad;

    for band in 0..4usize {
        let y0 = band * band_h;
        let periodic_v = band == 2; // hemp cord wraps 360° seamlessly around V!

        for y in 0..band_h {
            let lv = if periodic_v {
                ((y as f32 + 0.5 - pad) / inner_h).rem_euclid(1.0)
            } else {
                ((y as f32 + 0.5 - pad) / inner_h).clamp(0.0, 1.0)
            };
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, met, rgh) = eval_garland_band(band, lu, lv);
                let li = y * size + x;
                heights[li] = h;
                mets[li] = met;
                roughs[li] = rgh;

                let gi = ((y0 + y) * size + x) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive opaque `PbrCharacter`
            }
        }

        // Crisp DirectX `-Y` Sobel normals (`nx = -dH/du`, `ny = -dH/dv`), periodic along X.
        let strength = match band {
            0 => 6.8,
            1 => 6.2,
            2 => 6.4,
            _ => 5.4,
        };
        for y in 0..band_h {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(band_h - 1);
            for x in 0..size {
                let xm = if x == 0 { size - 1 } else { x - 1 };
                let xp = if x + 1 == size { 0 } else { x + 1 };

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
                let n = Vec3::new(-dh_dx * strength, -dh_dy * strength, 1.0).normalize();

                let li = y * size + x;
                let gi = ((y0 + y) * size + x) * 4;
                pbr[gi] = to_u8(n.x * 0.5 + 0.5);
                pbr[gi + 1] = to_u8(n.y * 0.5 + 0.5);
                pbr[gi + 2] = to_u8(mets[li]);
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    KnaarenGarlandPbrTextures {
        albedo_emissive: Image {
            width: KNAAREN_GARLAND_ATLAS_SIZE,
            height: KNAAREN_GARLAND_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: KNAAREN_GARLAND_ATLAS_SIZE,
            height: KNAAREN_GARLAND_ATLAS_SIZE,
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
            color: [0.96, 0.92, 0.84, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize_or(Vec3::Y).into(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad(
        out: &mut Vec<Vertex>,
        p00: Vec3,
        p10: Vec3,
        p11: Vec3,
        p01: Vec3,
        uv00: [f32; 2],
        uv10: [f32; 2],
        uv11: [f32; 2],
        uv01: [f32; 2],
    ) {
        let n = (p10 - p00).cross(p11 - p00).normalize_or(Vec3::Y);
        out.push(mk_vert(p00, uv00, n));
        out.push(mk_vert(p10, uv10, n));
        out.push(mk_vert(p11, uv11, n));
        out.push(mk_vert(p00, uv00, n));
        out.push(mk_vert(p11, uv11, n));
        out.push(mk_vert(p01, uv01, n));
    }

    fn assert_valid_garland_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32) {
        assert!(!mesh.is_empty(), "expected non-empty 3D Knaaren garland mesh");
        assert_eq!(mesh.len() % 3, 0);
        let pad_v = Vec3::splat(pad);
        let mut flipped = 0usize;
        for v in mesh {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "non-finite position {p:?}");
            assert!(n.is_finite(), "non-finite normal {n:?}");
            assert!((n.length() - 1.0).abs() < 1e-3, "non-unit normal len={}", n.length());
            assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite());
            assert!(
                (0.01..=0.99).contains(&v.uv0[1]),
                "atlas V escaped safe band margin: {:?}",
                v.uv0
            );
            assert!(
                p.cmpge(src_lo - pad_v).all() && p.cmple(src_hi + pad_v).all(),
                "vertex {p:?} escaped source bounds ({src_lo:?}..{src_hi:?}) + {pad}"
            );
        }
        for tri in mesh.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "degenerate triangle");
            let avg_n = (Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal))
                .normalize_or_zero();
            if gn.dot(avg_n) < -1e-4 {
                flipped += 1;
            }
        }
        assert_eq!(flipped, 0, "expected 100% outward-facing CCW winding");
    }

    #[test]
    fn matcher_identifies_dead_chaine_2_only() {
        assert!(is_knaaren_garland_texture("knagrott/dead_chaine_2.gf"));
        assert!(is_knaaren_garland_texture("KNAGROTT\\DEAD_CHAINE_2.TGA"));
        assert!(is_knaaren_garland_texture("textures/knagrott/dead_chaine_2.gf"));

        assert!(!is_knaaren_garland_texture("knagrott/dead_chaine.gf"));
        assert!(!is_knaaren_garland_texture("knagrott/kna_cord1.gf"));
        assert!(!is_knaaren_garland_texture("maraisbego/mar_chaine1.gf"));
        assert!(!is_knaaren_garland_texture("factory/fac_rope.gf"));
        assert!(!is_knaaren_garland_texture("wood/wood_rope01.gf"));
    }

    #[test]
    fn solid_wood_posts_v_ge_075_are_preserved_untouched() {
        // Mirrors `Knaar_70 node=132`: 3D tapered wooden post using only `V ∈ [0.75..0.99]`.
        let mut post = Vec::new();
        let r = 0.65f32;
        for s in 0..6usize {
            let a0 = (s as f32 / 6.0) * TAU;
            let a1 = ((s + 1) as f32 / 6.0) * TAU;
            let p00 = Vec3::new(a0.cos() * r, a0.sin() * r, 0.0);
            let p10 = Vec3::new(a1.cos() * r, a1.sin() * r, 0.0);
            let p11 = Vec3::new(a1.cos() * r, a1.sin() * r, 10.0);
            let p01 = Vec3::new(a0.cos() * r, a0.sin() * r, 10.0);
            push_quad(&mut post, p00, p10, p11, p01, [1.2, 0.75], [1.2, 0.99], [3.3, 0.99], [3.3, 0.75]);
        }
        let (mesh, stats) = build_knaaren_garland_mesh(&post);
        assert!(mesh.is_empty(), "3D wooden post (V>=0.75) must return empty so original stays untouched");
        assert_eq!(stats.skipped_solid_components, 1);
        assert_eq!(stats.output_triangles, 0);
    }

    #[test]
    fn bead_chain_ribbon_and_full_tile_ribbon_with_wood_rail_are_valid() {
        // 1. Middle-band beaded bone-chain ribbon (`Knaar_70 node=131`, `V ∈ [0.50..0.75]`).
        let mut bead_ribbon = Vec::new();
        push_quad(
            &mut bead_ribbon,
            Vec3::new(0.0, 0.0, 50.0),
            Vec3::new(15.0, 0.0, 52.0),
            Vec3::new(15.0, 0.0, 53.2),
            Vec3::new(0.0, 0.0, 51.2),
            [1.0, 0.50],
            [11.0, 0.50],
            [11.0, 0.75],
            [1.0, 0.75],
        );
        let (mesh, stats) = build_knaaren_garland_mesh(&bead_ribbon);
        assert_eq!(stats.bead_garlands, 1);
        assert_eq!(stats.fang_garlands, 0);
        assert_eq!(stats.total_rails, 0);
        assert!(stats.total_beads >= 6);
        assert!(stats.output_triangles <= MAX_DRAW_TRIS);
        assert_valid_garland_mesh(&mesh, Vec3::new(0.0, 0.0, 50.0), Vec3::new(15.0, 0.0, 53.2), 0.55);

        // 2. Full-tile ribbon (`V ∈ [0.00..1.00]`) emits fangs + beads + weathered wooden rail.
        let mut full_ribbon = Vec::new();
        push_quad(
            &mut full_ribbon,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(12.0, 0.0, 0.0),
            Vec3::new(12.0, 0.0, 3.2),
            Vec3::new(0.0, 0.0, 3.2),
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 1.0],
            [0.0, 1.0],
        );
        let (fmesh, fstats) = build_knaaren_garland_mesh(&full_ribbon);
        assert_eq!(fstats.fang_garlands, 1);
        assert_eq!(fstats.bead_garlands, 1);
        assert_eq!(fstats.total_rails, 1);
        assert!(fstats.total_fangs >= 8);
        assert!(fstats.output_triangles <= MAX_DRAW_TRIS);
        assert_valid_garland_mesh(&fmesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(12.0, 0.0, 3.2), 0.55);
    }

    #[test]
    fn irregular_jagged_fang_parapet_and_lod_cap() {
        // Mirrors `Knaar_70 node=130`: irregularly triangulated jagged curved fang parapet (`V ∈ [0..0.52]`).
        let mut jagged = Vec::new();
        let segs = 28usize;
        for i in 0..segs {
            let x0 = i as f32 * 2.0;
            let x1 = (i + 1) as f32 * 2.0;
            let y0 = (x0 * 0.08).sin() * 2.5 + if i % 2 == 0 { 0.2 } else { -0.2 };
            let y1 = (x1 * 0.08).sin() * 2.5 + if i % 2 == 1 { 0.2 } else { -0.2 };
            let xm = 0.5 * (x0 + x1);
            let ym = 0.5 * (y0 + y1) + 0.25;
            let p_bl = Vec3::new(x0, y0, 58.0);
            let p_br = Vec3::new(x1, y1, 58.0);
            let p_tl = Vec3::new(x0, y0, 60.4);
            let p_tr = Vec3::new(x1, y1, 60.4);
            let p_mid = Vec3::new(xm, ym, 59.2);
            let u0 = 18.0 + (i as f32 * 0.30).fract();
            let u1 = (u0 + 0.28).min(19.0);
            let um = 0.5 * (u0 + u1);
            // 4 jagged fan triangles around displaced center vertex (non-quad topology!).
            for (a, b, c, ua, ub, uc) in [
                (p_bl, p_br, p_mid, [u0, 0.0], [u1, 0.0], [um, 0.26]),
                (p_br, p_tr, p_mid, [u1, 0.0], [u1, 0.52], [um, 0.26]),
                (p_tr, p_tl, p_mid, [u1, 0.52], [u0, 0.52], [um, 0.26]),
                (p_tl, p_bl, p_mid, [u0, 0.52], [u0, 0.0], [um, 0.26]),
            ] {
                let n = (b - a).cross(c - a).normalize_or(Vec3::Y);
                jagged.push(mk_vert(a, ua, n));
                jagged.push(mk_vert(b, ub, n));
                jagged.push(mk_vert(c, uc, n));
            }
        }
        let (src_lo, src_hi) = jagged.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );
        let (mesh, stats) = build_knaaren_garland_mesh(&jagged);
        assert_eq!(stats.fang_garlands, 1);
        assert!(stats.total_fangs >= 16, "expected >= 16 carved fangs, got {}", stats.total_fangs);
        assert!(stats.output_triangles <= MAX_DRAW_TRIS);
        assert_valid_garland_mesh(&mesh, src_lo, src_hi, 0.85);
    }

    #[test]
    fn pbr_atlas_512_has_10_mips_zero_emissive_low_metallic_and_material_roughness() {
        prewarm();
        let pbr = build_knaaren_garland_pbr_textures();
        assert_eq!(pbr.albedo_emissive.width, 512);
        assert_eq!(pbr.albedo_emissive.height, 512);
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive.clone()]).expect("albedo mips");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness.clone()]).expect("pbr mips");
        assert_eq!(td0.mips.len(), 10);
        assert_eq!(td1.mips.len(), 10);

        assert!(pbr.albedo_emissive.rgba.chunks_exact(4).all(|px| px[3] == 0));
        assert!(
            pbr.normal_metallic_roughness.rgba.chunks_exact(4).all(|px| px[2] <= 14),
            "bone/hemp/wood atlas must keep metallic <= 0.05 (<= 14)"
        );

        let size = KNAAREN_GARLAND_ATLAS_SIZE as usize;
        // Verify bone band (0): roughness in ~[0.38..0.58] (96..149)
        let mut bone_min_r = 255u8;
        let mut bone_max_r = 0u8;
        let mut hemp_min_r = 255u8;
        let mut tilted = 0usize;
        for y in 12..116 {
            for x in 0..size {
                let p = &pbr.normal_metallic_roughness.rgba[(y * size + x) * 4..][..4];
                bone_min_r = bone_min_r.min(p[3]);
                bone_max_r = bone_max_r.max(p[3]);
                if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                    tilted += 1;
                }
            }
        }
        for y in 268..372 {
            for x in 0..size {
                let p = &pbr.normal_metallic_roughness.rgba[(y * size + x) * 4..][..4];
                hemp_min_r = hemp_min_r.min(p[3]);
            }
        }
        assert!(bone_min_r >= 94 && bone_max_r <= 152, "bone roughness byte range {bone_min_r}..{bone_max_r}");
        assert!(hemp_min_r >= 210, "hemp roughness must stay strictly matte >= 210, got {hemp_min_r}");
        assert!(tilted > 10_000, "expected crisp carved bone normal relief, got {tilted}");
    }
}
