//! Surface-conforming 3D forged rusted-iron factory & tower railing replacement
//! for Rayman 3's two most prominent industrial alpha-cutout metalwork cards
//! (45 static draws across 7 core levels in Hoodlum Headquarters & Tower of the
//! Leptys):
//! - `factory/fac_railings.gf` (29 draws: `Tower_10`, `Fact_40`, `Fact_55`,
//!   `fact_34`): 4×4 hand-forged slightly crooked rusted-iron square-grid
//!   catwalk bars (`u ∈ {0.000, 0.285, 0.497, 0.783}`, `v ∈ {0.000, 0.248,
//!   0.497, 0.715}` per UV tile) with proud clamped strap-iron rails and raised
//!   domed metallic rivets at bar intersections.
//! - `factory/fac_railings2.gf` (16 draws: `Fact_50`, `Fact_22`, `Tower_10`,
//!   `Tower_20`): 4 periodic vertical hand-forged iron picket bars (5 visible
//!   bars across `u ∈ [0, 1]` at `u ∈ {0.000, 0.281, 0.494, 0.782}`) clamped
//!   across hammered horizontal strap-iron cross-rails (`v = 0.881` per UV tile,
//!   yielding 2 cross-rails on standard railings and clean vertical-only prison
//!   bars where artists cropped `v ∈ [0.09, 0.83]`) with raised domed rivets.
//!
//! Replaces Ubisoft's flat 2D alpha-cutout iron cards with genuine watertight
//! 3D forged metalwork in Modern + Updated Models mode while leaving Classic
//! 2003 (`F1`) and Original Models (`M`) geometry 100% untouched:
//! - **Exact UV-to-3D surface conforming**: builds welded smooth normals and
//!   UV-consistent smooth tangents across flat catwalks, angled walkways,
//!   circular vent discs (`Fact_22`), and curved spherical cages (`fact_34`);
//!   collapses coincident back-to-back two-sided card pairs (`Fact_40`,
//!   `Fact_55`) so 3D bars never double-emit or z-fight; merges coplanar quad
//!   pairs and clips cleanly against open architectural boundaries with flush
//!   miter clamping and 2-triangle watertight end caps.
//! - **Authentic Hoodlum hand-forged silhouette & lean poly budget**:
//!   - 4-sided smooth-chamfered rectangular/strap-iron bars (broad front/back
//!     faces + solid forged side thickness, strictly separated over/under bar
//!     depths so zero intersections z-fight!), 1-span straight segments (with
//!     seamless UV-knot-indexed hand-forged wobble on Hero draws and 1-span
//!     per-face straight runs on Medium/Mega draws).
//!   - Lean 6-sided single-ring domed hammered rivets front & back (`12 tris`
//!     per intersection pair), backed by a baked hemispherical + forge-peen
//!     tangent-space normal map.
//!   - Automatic 3-tier adaptive LOD (`Hero <= 160`, `Medium <= 600`,
//!     `Mega > 600` junctions) keeping massive multi-thousand-junction walls
//!     (`Fact_40`, `Fact_55`) and dense levels (`Tower_10`) razor-lean.
//! - **Pure-Rust 512×512 `OnceLock`-cached 4-band PBR atlas** (`repeat_u: true`,
//!   `repeat_v: false`, `AlphaUse::None`, `ModernLook::PbrCharacter`): warm
//!   oxidized reddish-mahogany Hoodlum rust-iron bars, dark gunmetal hammered
//!   strap-iron cross-rails with worn metallic chamfers, bright brushed
//!   steel/bronze & dark iron domed rivet heads, and forged cut-iron end caps.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::ops::Range;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

/// Resolution of the shared procedural 4-band PBR forged-iron atlas.
pub const FACTORY_RAILING_ATLAS_SIZE: u32 = 512;

const RAILING_ALBEDO_TEX_PATH: &str = "procedural/factory_railing_albedo.gf";
const RAILING_PBR_TEX_PATH: &str = "procedural/factory_railing_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units, matching `tower_grate.rs` & `rope_net.rs`).
const WELD_SCALE: f32 = 100.0;

/// Quantization scale for rivet deduplication across shared internal edges (`0.05` world units).
const RIVET_DEDUP_SCALE: f32 = 20.0;

/// Smooth crease threshold for welding curved cages & angled railings (`cos(70°) ≈ 0.342`).
const SMOOTH_NORMAL_COS: f32 = 0.342;

/// Lean 4-sided rectangular chamfered bar cross-section (`8 tris` per bar span).
const BAR_SIDES: usize = 4;

/// Axial texture repeats per world unit along forged iron bars (`~0.75` repeats/u).
const BAR_UV_PER_WORLD_UNIT: f32 = 0.75;

/// Junction threshold above which large draws switch from 1.0-UV crooked Hero bars +
/// all-intersection rivets to 1-span straight per-face bars + signature primary bolts.
const HERO_LOD_JUNCTION_THRESHOLD: usize = 160;

/// Junction threshold above which massive draws (e.g. `Fact_40` 61m×49m wall & `Fact_55`
/// catwalk network) switch to ultra-lean Mega-LOD (4-sided domed rivets on primary bolts).
const MEGA_LOD_JUNCTION_THRESHOLD: usize = 600;

/// Architectural preset for Rayman 3's Hoodlum Factory & Tower iron railings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RailingKind {
    /// `factory/fac_railings.gf` (256×256): 4×4 hand-forged rusted-iron square-grid
    /// catwalk & cage bars with clamped horizontal strap rails and raised domed rivets.
    SquareGrid4x4,
    /// `factory/fac_railings2.gf` (256×256): 4 periodic vertical forged iron pickets
    /// (5 visible bars across `u ∈ [0, 1]`) clamped across horizontal riveted strap-iron
    /// cross-rails (`v = 0.881` per tile) with raised domed rivets.
    PicketFence5x2,
}

#[derive(Clone, Copy)]
struct BarLineSpec {
    /// Measured bar centerline coordinate in `[0, 1)` UV space.
    coord: f32,
    /// Measured bar width in UV units (`px / 256.0`).
    uv_width: f32,
    /// Out-of-plane depth multiplier relative to base bar depth (strictly distinct between
    /// crossing vertical & horizontal bars so zero intersections can ever z-fight!).
    depth_mult: f32,
    /// True for flat hammered strap-iron rails (Atlas Band 1, flatter bevel normal).
    is_strap: bool,
}

/// Exact pixel-measured vertical bar lines from `factory/fac_railings.gf` (`tex32_2.cnt`).
const GRID4_COLS: [BarLineSpec; 4] = [
    BarLineSpec { coord: 0.000, uv_width: 0.088, depth_mult: 1.00, is_strap: false },
    BarLineSpec { coord: 0.285, uv_width: 0.068, depth_mult: 0.92, is_strap: false },
    BarLineSpec { coord: 0.497, uv_width: 0.082, depth_mult: 1.00, is_strap: false },
    BarLineSpec { coord: 0.783, uv_width: 0.072, depth_mult: 1.08, is_strap: false },
];

/// Exact pixel-measured horizontal bar lines from `factory/fac_railings.gf` (`tex32_2.cnt`).
/// Rows 1 & 3 are clamped strap-iron rails sitting proudly across the verticals (`1.22×`),
/// while Rows 0 & 2 sit neatly behind the verticals (`0.82×`), guaranteeing zero z-fighting.
const GRID4_ROWS: [BarLineSpec; 4] = [
    BarLineSpec { coord: 0.000, uv_width: 0.080, depth_mult: 0.82, is_strap: false },
    BarLineSpec { coord: 0.248, uv_width: 0.062, depth_mult: 1.22, is_strap: true },
    BarLineSpec { coord: 0.497, uv_width: 0.078, depth_mult: 0.82, is_strap: false },
    BarLineSpec { coord: 0.715, uv_width: 0.068, depth_mult: 1.22, is_strap: true },
];

/// Exact pixel-measured vertical picket lines from `factory/fac_railings2.gf` (`tex32_2.cnt`).
const PICKET_COLS: [BarLineSpec; 4] = [
    BarLineSpec { coord: 0.000, uv_width: 0.086, depth_mult: 1.00, is_strap: false },
    BarLineSpec { coord: 0.281, uv_width: 0.066, depth_mult: 0.95, is_strap: false },
    BarLineSpec { coord: 0.494, uv_width: 0.076, depth_mult: 1.00, is_strap: false },
    BarLineSpec { coord: 0.782, uv_width: 0.072, depth_mult: 0.95, is_strap: false },
];

/// Exact pixel-measured horizontal riveted strap-iron cross-rail from `factory/fac_railings2.gf`.
/// Clamps proudly over both faces of the vertical pickets (`1.24×`) with zero z-fighting.
const PICKET_ROWS: [BarLineSpec; 1] = [
    BarLineSpec { coord: 0.881, uv_width: 0.074, depth_mult: 1.24, is_strap: true },
];

/// Two signature forged mounting bolts painted on vertical pickets 1 & 3 in `fac_railings2.gf`.
const PICKET_MID_BOLTS: [(usize, f32); 2] = [
    (1, 0.404), // Col 1 (`u ≈ 0.281`), `y ≈ 103px`
    (3, 0.124), // Col 3 (`u ≈ 0.782`), `y ≈ 31px`
];

impl RailingKind {
    #[inline]
    fn cols(self) -> &'static [BarLineSpec] {
        match self {
            Self::SquareGrid4x4 => &GRID4_COLS,
            Self::PicketFence5x2 => &PICKET_COLS,
        }
    }

    #[inline]
    fn rows(self) -> &'static [BarLineSpec] {
        match self {
            Self::SquareGrid4x4 => &GRID4_ROWS,
            Self::PicketFence5x2 => &PICKET_ROWS,
        }
    }

    #[inline]
    fn junctions_per_tile(self) -> f32 {
        (self.cols().len() * self.rows().len()) as f32
    }
}

/// Identifies whether `path` is one of Rayman 3's Hoodlum Factory / Tower iron
/// railing textures (`factory/fac_railings.gf` or `factory/fac_railings2.gf`,
/// plus `.tga`, case- and slash-insensitive) and returns its [`RailingKind`].
///
/// Deliberately excludes `factory/fac_grid.gf`, `tower/tow_grid*.gf`,
/// `tower/tow_net1.gf`, and all other non-railing metal textures.
pub fn railing_kind(path: &str) -> Option<RailingKind> {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |dir: &str, file: &str| -> bool {
        let needle = format!("{dir}/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    if has_tail("factory", "fac_railings.gf") || has_tail("factory", "fac_railings.tga") {
        return Some(RailingKind::SquareGrid4x4);
    }
    if has_tail("factory", "fac_railings2.gf") || has_tail("factory", "fac_railings2.tga") {
        return Some(RailingKind::PicketFence5x2);
    }
    None
}

/// Returns `true` when `path` is any supported 3D Factory/Tower iron railing texture.
#[cfg(test)]
pub fn is_factory_railing_texture(path: &str) -> bool {
    railing_kind(path).is_some()
}

/// Diagnostics & triangle-budget metrics produced by [`build_factory_railing_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FactoryRailingStats {
    pub input_triangles: usize,
    pub deduped_backfaces: usize,
    pub merged_faces: usize,
    pub bar_segments: usize,
    pub rivets: usize,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized 512×512 PBR atlas for 3D forged rusted-iron railings:
/// - `albedo_emissive`: `RGB = forged iron / rust / steel albedo`, `A = 0`
///   (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`
///   matching `level.wgsl::shade_pbr_character`), `B = metallic`, `A = roughness`
#[derive(Clone)]
pub struct FactoryRailingPbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedRailingTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_railing_textures() -> &'static BakedRailingTextures {
    static CACHE: OnceLock<BakedRailingTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_factory_railing_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("factory railing procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("factory railing procedural normal/metallic/roughness atlas");
        BakedRailingTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-warms the `OnceLock`-cached 512×512 forged-iron PBR atlas and its full
/// mip chain on the background startup prewarm thread so entering Factory or
/// Tower levels incurs zero procedural texture synthesis latency.
pub fn prewarm() {
    let _ = baked_railing_textures();
}

/// Registers (or reuses) the shared 512×512 PBR material slot for 3D forged
/// Factory/Tower iron railings in `scene`, sharing both GPU textures across all
/// sectors and both railing presets while respecting each draw's `sector_fog`.
pub(super) fn get_or_register_factory_railing_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == RAILING_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == RAILING_ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_railing_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: RAILING_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: FACTORY_RAILING_ATLAS_SIZE,
                height: FACTORY_RAILING_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == RAILING_PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_railing_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: RAILING_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: FACTORY_RAILING_ATLAS_SIZE,
                height: FACTORY_RAILING_ATLAS_SIZE,
                mips: baked.normal_pbr_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    // Seamless repeat along U (forged bar length), clamped along V (isolated 4 horizontal bands).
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
        // (100% PBR normal/metallic/roughness with `albedo.a == 0` = zero emissive glow).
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

/// Generates a surface-conforming 3D forged rusted-iron railing mesh for the
/// static draw `range`, appends its vertices to `scene.vertices`, registers
/// (or reuses) the shared 512×512 PBR material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Leaves `scene.vertices[range]` 100% untouched so Classic 2003 (`F1`) and
/// Original Models (`M`) render the original 2D railing cleanly.
pub(super) fn append_factory_railing_modern_geometry(
    scene: &mut LevelSceneData,
    range: Range<u32>,
    kind: RailingKind,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = range.start as usize;
    let end = range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_factory_railing_mesh(&scene.vertices[start..end], kind);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_factory_railing_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Surface Parameterization, Backface Deduplication, Smooth Welding & Quads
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

        // Characteristic world-units-per-UV-tile scale for realistic bar thickness
        // spanning tiny vent discs (`Fact_22` ~0.45u/tile) to massive walls (`Fact_40` ~5u/tile).
        let du_len = tu.length().clamp(0.25, 16.0);
        let dv_len = tv.length().clamp(0.25, 16.0);
        let iso_scale = (du_len * dv_len).sqrt();
        // Base half-thickness of a standard forged iron bar (`~0.025 * tile`, capped at 11 cm).
        let base_depth = (iso_scale * 0.025).clamp(0.010, 0.110);
        SurfSample { pos, n, tu, tv, color, du_len, dv_len, base_depth }
    }
}

#[derive(Clone, Copy)]
struct SurfSample {
    pos: Vec3,
    n: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
    du_len: f32,
    dv_len: f32,
    base_depth: f32,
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

    /// Exact 2D Cyrus-Beck clipping of segment `a -> b` against this convex UV polygon.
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

    /// Softly clamps a world-space point inside all open boundary half-planes so iron
    /// bars & rivets sit cleanly flush against catwalk curbs, posts, and stone walls.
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

    // Pass 1: merge coplanar triangle pairs sharing a consistent UV Jacobian into convex quads.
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

    // Pass 2: emit remaining unpaired triangles as 3-edge convex faces.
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
// Winding-Safe Low-Level Geometry Primitives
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

// =============================================================================
// Deterministic Seamless Hand-Forged Bar Wobble & Exact Intersection Solver
// =============================================================================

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

/// Subtle deterministic lateral hand-forged crook (`±0.009` UV ≈ `±2.3 px`) for
/// vertical bar `gcol = tu * 4 + ci` at integer V knot `kv`.
#[inline]
fn vert_bar_wobble(gcol: i32, kv: i32) -> f32 {
    (grid_hash(gcol, kv, 109) - 0.5) * 0.018
}

/// Subtle deterministic vertical hand-forged crook (`±0.009` UV ≈ `±2.3 px`) for
/// horizontal bar `grow = tv * 4 + ri` at integer U knot `ku`.
#[inline]
fn horiz_bar_wobble(grow: i32, ku: i32) -> f32 {
    (grid_hash(ku, grow, 233) - 0.5) * 0.018
}

/// Evaluates the exact UV `u` coordinate of vertical bar `(tu, ci)` at height `v`.
#[inline]
fn eval_vert_u(tu: i32, ci: usize, col_u: f32, v: f32, organic: bool) -> f32 {
    let u0 = tu as f32 + col_u;
    if !organic {
        return u0;
    }
    let kv = v.floor() as i32;
    let f = v - kv as f32;
    let gcol = tu * 4 + ci as i32;
    let w0 = vert_bar_wobble(gcol, kv);
    let w1 = vert_bar_wobble(gcol, kv + 1);
    u0 + w0 + (w1 - w0) * f
}

/// Evaluates the exact UV `v` coordinate of horizontal bar `(tv, ri)` at position `u`.
#[inline]
fn eval_horiz_v(tv: i32, ri: usize, row_v: f32, u: f32, organic: bool) -> f32 {
    let v0 = tv as f32 + row_v;
    if !organic {
        return v0;
    }
    let ku = u.floor() as i32;
    let f = u - ku as f32;
    let grow = tv * 4 + ri as i32;
    let w0 = horiz_bar_wobble(grow, ku);
    let w1 = horiz_bar_wobble(grow, ku + 1);
    v0 + w0 + (w1 - w0) * f
}

/// Solves the exact 2D UV intersection of crooked vertical bar `(tu, ci)` and
/// crooked horizontal bar `(tv, ri)` via 2 fixed-point steps (converges `< 1e-5` UV).
#[inline]
fn bar_intersection_uv(
    tu: i32,
    ci: usize,
    col_u: f32,
    tv: i32,
    ri: usize,
    row_v: f32,
    organic: bool,
) -> Vec2 {
    let mut u = tu as f32 + col_u;
    let mut v = tv as f32 + row_v;
    if organic {
        for _ in 0..2 {
            u = eval_vert_u(tu, ci, col_u, v, true);
            v = eval_horiz_v(tv, ri, row_v, u, true);
        }
    }
    Vec2::new(u, v)
}

// =============================================================================
// 4-Sided Smooth-Chamfered Rectangular & Strap-Iron Bar Tube Builder
// =============================================================================

struct BarRing {
    verts: [Vec3; BAR_SIDES],
    norms: [Vec3; BAR_SIDES],
    color: [f32; 4],
    dir: Vec3,
    u_tex: f32,
}

/// Builds one 4-corner forged rectangular/strap-iron cross-section ring:
/// - Corner 0: `(+side, +n)` (front-right)
/// - Corner 1: `(-side, +n)` (front-left)  -> Quad `0-1` = broad front face
/// - Corner 2: `(-side, -n)` (back-left)   -> Quad `1-2` = left forged edge
/// - Corner 3: `(+side, -n)` (back-right)  -> Quad `2-3` = broad back face
///                                         -> Quad `3-0` = right forged edge
fn build_bar_ring(
    face: &PlanarFace,
    tris: &[TriSurf],
    q: Vec2,
    duv_tangent: Vec2,
    bar: BarLineSpec,
    boundary_edge: Option<usize>,
    u_tex: f32,
) -> BarRing {
    let s = face.eval(tris, q);
    let raw_dir = s.tu * duv_tangent.x + s.tv * duv_tangent.y;
    let dir = raw_dir.normalize_or(s.tu.normalize_or(Vec3::X));
    let ref_a = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
    let side = s.n.cross(dir).normalize_or(ref_a.cross(dir).normalize_or(Vec3::Y));

    // Local perpendicular UV-to-world scale so vertical bars use `|s.tu|` and horizontal
    // rails use `|s.tv|` cleanly without stretch distortion on rectangular panels!
    let duv_len = duv_tangent.length().max(1e-5);
    let uv_perp = Vec2::new(-duv_tangent.y, duv_tangent.x) / duv_len;
    let perp_world = (s.tu * uv_perp.x + s.tv * uv_perp.y).length();

    // Subtle forged hand-hammered width undulation (±4%) along bar length.
    let forge_var = 1.0 + 0.04 * (q.x * 13.7 + q.y * 17.3).sin();
    let r_side = (0.5 * bar.uv_width * perp_world * forge_var).clamp(0.008, 0.235);
    let r_depth = (s.base_depth * bar.depth_mult).clamp(0.006, 0.145);

    // Gently chamfered rectangular normals: flatter strap-iron front/back on horizontal
    // cross-rails (`0.48 / 0.88`), slightly rounder square-forged rod chamfers (`0.60 / 0.80`).
    let (ns_w, nn_w) = if bar.is_strap { (0.48f32, 0.88f32) } else { (0.60f32, 0.80f32) };
    const CORNERS: [(f32, f32); BAR_SIDES] = [
        (1.0, 1.0),   // 0: front-right
        (-1.0, 1.0),  // 1: front-left
        (-1.0, -1.0), // 2: back-left
        (1.0, -1.0),  // 3: back-right
    ];

    let mut verts = [Vec3::ZERO; BAR_SIDES];
    let mut norms = [Vec3::Z; BAR_SIDES];
    for (k, &(sx, sy)) in CORNERS.iter().enumerate() {
        let mut p = s.pos + side * (sx * r_side) + s.n * (sy * r_depth);
        let n_local = (side * (sx * ns_w) + s.n * (sy * nn_w)).normalize_or(s.n * sy);

        // Flush architectural miter clamp at open boundary edges (curbs, pillars, walls).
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

    BarRing { verts, norms, color: s.color, dir, u_tex }
}

/// Emits a watertight 2-triangle quad cap closing a 4-sided bar at an open boundary.
/// Maps into Atlas Band 3 (`v ∈ [0.79, 0.96]`, cut forged-iron end cap).
fn emit_bar_cap(out: &mut Vec<Vertex>, ring: &BarRing, outward_dir: Vec3) {
    let n = outward_dir.normalize_or(ring.dir);
    let col = [ring.color[0] * 0.84, ring.color[1] * 0.83, ring.color[2] * 0.82, 1.0];
    let v0 = make_vertex(ring.verts[0], n, [0.16, 0.82], col);
    let v1 = make_vertex(ring.verts[1], n, [0.34, 0.82], col);
    let v2 = make_vertex(ring.verts[2], n, [0.34, 0.93], col);
    let v3 = make_vertex(ring.verts[3], n, [0.16, 0.93], col);
    push_quad_oriented(out, v0, v1, v2, v3, n);
}

fn emit_bar_segment(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    uv_a: Vec2,
    uv_b: Vec2,
    duv_a: Vec2,
    duv_b: Vec2,
    bar: BarLineSpec,
    is_vertical: bool,
    u_phase: f32,
) -> bool {
    let lo = uv_a.min(uv_b);
    let hi = uv_a.max(uv_b);
    if hi.x < face.uv_lo.x - 1e-4
        || lo.x > face.uv_hi.x + 1e-4
        || hi.y < face.uv_lo.y - 1e-4
        || lo.y > face.uv_hi.y + 1e-4
    {
        return false;
    }
    let Some((t_enter, t_exit, enter_edge, exit_edge)) = face.clip_segment(uv_a, uv_b) else {
        return false;
    };
    if t_exit - t_enter < 1e-4 {
        return false;
    }

    let seg_duv = uv_b - uv_a;
    let qa = uv_a + seg_duv * t_enter;
    let qb = uv_a + seg_duv * t_exit;
    let sa = face.eval(tris, qa);
    let sb = face.eval(tris, qb);
    let world_len = (sb.pos - sa.pos).length();
    if world_len < 0.015 {
        return false;
    }

    // Use continuous knot tangents at unclipped endpoints so adjacent bent segments
    // generate bit-for-bit identical cross-section rings (zero cracks!).
    let tan_a = if enter_edge.is_none() { duv_a } else { seg_duv };
    let tan_b = if exit_edge.is_none() { duv_b } else { seg_duv };
    let enter_bnd = enter_edge.filter(|&ei| face.edges[ei].is_boundary);
    let exit_bnd = exit_edge.filter(|&ei| face.edges[ei].is_boundary);

    let axis_coord = if is_vertical { qa.y * sa.dv_len } else { qa.x * sa.du_len };
    let u_tex_a = u_phase + axis_coord * BAR_UV_PER_WORLD_UNIT;
    let u_tex_b = u_tex_a + world_len * BAR_UV_PER_WORLD_UNIT;

    let r0 = build_bar_ring(face, tris, qa, tan_a, bar, enter_bnd, u_tex_a);
    let r1 = build_bar_ring(face, tris, qb, tan_b, bar, exit_bnd, u_tex_b);

    // Atlas Band 0 (`v ∈ [0.024, 0.226]`): forged rusted iron bars
    // Atlas Band 1 (`v ∈ [0.274, 0.476]`): hammered strap-iron horizontal cross-rails
    let (v_lo, v_hi) = if bar.is_strap { (0.274f32, 0.476f32) } else { (0.024f32, 0.226f32) };

    // Emit 4 smooth-chamfered sides (`8 tris` total). Both broad faces (`k = 0` front, `k = 2` back)
    // span the full `[v_lo, v_hi]` beveled strip so the baked edge-chamfer highlights line up
    // crisply along every bar edge; narrow side faces (`k = 1, 3`) carry subtle edge AO (`0.88`).
    for k in 0..BAR_SIDES {
        let kn = (k + 1) % BAR_SIDES;
        let is_side_flank = (k & 1) == 1;
        let ao = if is_side_flank { 0.88 } else { 1.0 };
        let c0 = [r0.color[0] * ao, r0.color[1] * ao, r0.color[2] * ao, 1.0];
        let c1 = [r1.color[0] * ao, r1.color[1] * ao, r1.color[2] * ao, 1.0];
        let (va, vb) = if is_side_flank {
            // Sample the darker hammered mid-strip on side edges without duplicating front bevels.
            let vm0 = v_lo + (v_hi - v_lo) * 0.24;
            let vm1 = v_lo + (v_hi - v_lo) * 0.76;
            (vm0, vm1)
        } else {
            (v_lo, v_hi)
        };
        let p00 = make_vertex(r0.verts[k], r0.norms[k], [r0.u_tex, va], c0);
        let p10 = make_vertex(r1.verts[k], r1.norms[k], [r1.u_tex, va], c1);
        let p11 = make_vertex(r1.verts[kn], r1.norms[kn], [r1.u_tex, vb], c1);
        let p01 = make_vertex(r0.verts[kn], r0.norms[kn], [r0.u_tex, vb], c0);
        let hint = (r0.norms[k] + r0.norms[kn] + r1.norms[k] + r1.norms[kn]).normalize_or(r0.norms[k]);
        push_quad_oriented(out, p00, p10, p11, p01, hint);
    }

    if enter_bnd.is_some() {
        emit_bar_cap(out, &r0, -r0.dir);
    }
    if exit_bnd.is_some() {
        emit_bar_cap(out, &r1, r1.dir);
    }
    true
}

// =============================================================================
// Lean 6-Sided Single-Ring Domed Metallic Rivets (Front & Back = 12 tris/pair)
// (Drops to 4-sided 8 tris/pair in Mega-LOD > 600 junctions)
// =============================================================================

fn emit_rivet_pair(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    s: &SurfSample,
    rivet_radius_world: f32,
    proud_depth: f32,
    primary_bright: bool,
    sides: usize,
    rot_angle: f32,
) {
    let n = s.n;
    let t_iso_x = s.tu.normalize_or(Vec3::X);
    let mut t_iso_y = n.cross(t_iso_x).normalize_or(Vec3::Y);
    if t_iso_y.dot(s.tv) < 0.0 {
        t_iso_y = -t_iso_y;
    }

    let r_rivet = rivet_radius_world.clamp(0.008, 0.115);
    let h_dome = (r_rivet * 0.64).clamp(0.005, 0.072);

    // Atlas Band 2 (`v ∈ [0.524, 0.726]`): 1:1 isotropic circular rivet heads!
    // Left half (`cx = 0.25`): bright hammered steel/bronze bolt (`fac_railings` primary bolts)
    // Right half (`cx = 0.75`): darker forged wrought-iron pin rivet (secondary joints)
    let cx = if primary_bright { 0.25f32 } else { 0.75f32 };
    const CY: f32 = 0.625;
    const UV_R: f32 = 0.092;

    let c_base = [s.color[0] * 0.84, s.color[1] * 0.83, s.color[2] * 0.80, 1.0];
    let c_apex = [
        (s.color[0] * 1.10).min(1.25),
        (s.color[1] * 1.08).min(1.25),
        (s.color[2] * 1.05).min(1.25),
        1.0,
    ];

    for side_sign in [1.0f32, -1.0f32] {
        let n_side = n * side_sign;
        let base_h = (proud_depth - 0.003 * s.base_depth).max(0.002) * side_sign;
        let peak_h = (proud_depth + h_dome) * side_sign;

        let apex_p = face.clamp_to_open_boundaries(s.pos + n * peak_h);
        let apex_v = make_vertex(apex_p, n_side, [cx, CY], c_apex);

        let mut ring = [Vertex {
            position: [0.0; 3],
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }; 6];
        let count = sides.clamp(4, 6);

        for (k, slot) in ring.iter_mut().enumerate().take(count) {
            let ang = (k as f32 / count as f32) * TAU + rot_angle;
            let (sa, ca) = ang.sin_cos();
            let rad_dir = (t_iso_x * ca + t_iso_y * sa).normalize_or(t_iso_x);
            let bp = face.clamp_to_open_boundaries(s.pos + rad_dir * r_rivet + n * base_h);
            let bn = (rad_dir * 0.76 + n_side * 0.65).normalize_or(n_side);
            let buv = [cx + ca * UV_R, CY + sa * UV_R];
            *slot = make_vertex(bp, bn, buv, c_base);
        }

        for k in 0..count {
            let kn = (k + 1) % count;
            push_tri_oriented(out, ring[k], ring[kn], apex_v, n_side);
        }
    }
}

// =============================================================================
// Top-Level Surface-Conforming 3D Factory & Tower Iron Railing Generator
// =============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum RailingLod {
    /// `<= 160` junctions: 1.0-UV organically crooked hand-forged bars + 6-sided domed
    /// rivets at every intersection (plus authentic mid-bar bolts on `PicketFence5x2`).
    Hero,
    /// `161..=600` junctions: 1-span straight bars per face + 6-sided domed rivets on
    /// signature primary intersections (`(odd, odd)` on `SquareGrid4x4`, all on `PicketFence5x2`).
    Medium,
    /// `> 600` junctions: 1-span straight bars per face + ultra-lean 4-sided domed rivets
    /// on signature primary bolts so massive 60m background walls stay under ~8k tris.
    Mega,
}

/// Generates the full surface-conforming 3D forged rusted-iron railing mesh for
/// an input triangle list `orig_verts` (e.g. a static `DrawData`'s vertices).
///
/// Automatically handles flat catwalk guardrails, floor grates (`Tower_10`),
/// curved spherical cages (`fact_34`), circular vent grates (`Fact_22`), angled
/// catwalk turns, back-to-back stacked double-sided cards (`Fact_40`, `Fact_55`),
/// UV wrap seams, mirrored quads, and degenerate triangles cleanly.
pub fn build_factory_railing_mesh(
    orig_verts: &[Vertex],
    kind: RailingKind,
) -> (Vec<Vertex>, FactoryRailingStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), FactoryRailingStats::default());
    }

    // 1. Parse valid triangles & collapse coincident back-to-back stacked card pairs
    //    (e.g. `Fact_40` & `Fact_55` double-sided catwalk sheets) so 3D bars never double-emit.
    let mut tris: Vec<TriSurf> = Vec::with_capacity(input_triangles);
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
                && (prev.centroid - centroid).length_squared() < 0.0625 // <= 0.25u apart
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

        let keys = [vkey(p[0]), vkey(p[1]), vkey(p[2])];
        tris.push(TriSurf {
            p,
            uv,
            color: [tri[0].color, tri[1].color, tri[2].color],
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

    if tris.is_empty() {
        return (
            Vec::new(),
            FactoryRailingStats { input_triangles, deduped_backfaces, ..Default::default() },
        );
    }

    // 2. Build spatial adjacency tables & weld smooth normals + UV-consistent tangents.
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

    // 3. Merge coplanar triangles into convex quads & choose adaptive lean LOD tier.
    let faces = build_planar_faces(&tris, &edge_counts);
    let estimated_junctions = (total_uv_area * kind.junctions_per_tile()).round() as usize;
    let lod = if estimated_junctions > MEGA_LOD_JUNCTION_THRESHOLD {
        RailingLod::Mega
    } else if estimated_junctions > HERO_LOD_JUNCTION_THRESHOLD {
        RailingLod::Medium
    } else {
        RailingLod::Hero
    };
    let organic_wobble = lod == RailingLod::Hero;
    let rivet_sides = if lod == RailingLod::Mega { 4 } else { 6 };

    // 4. Emit clipped forged iron bars & deduplicated raised domed metallic rivets.
    let cols = kind.cols();
    let rows = kind.rows();
    let mut out: Vec<Vertex> = Vec::with_capacity((estimated_junctions.min(1000) * 60).max(512));
    let mut emitted_rivets: HashSet<[i32; 3]> = HashSet::with_capacity(estimated_junctions.min(2048));
    let mut bar_segments = 0usize;

    for face in &faces {
        let tu_min = face.uv_lo.x.floor() as i32 - 1;
        let tu_max = face.uv_hi.x.ceil() as i32 + 1;
        let tv_min = face.uv_lo.y.floor() as i32 - 1;
        let tv_max = face.uv_hi.y.ceil() as i32 + 1;

        // Guard against corrupt/extreme UV spans.
        if (tu_max - tu_min) > 100 || (tv_max - tv_min) > 100 {
            continue;
        }

        // --- Vertical forged iron bars ---
        for tu in tu_min..=tu_max {
            for (ci, &col) in cols.iter().enumerate() {
                let u_base = tu as f32 + col.coord;
                if u_base < face.uv_lo.x - 0.04 || u_base > face.uv_hi.x + 0.04 {
                    continue;
                }
                let gcol = tu * 4 + ci as i32;
                let phase = grid_hash(gcol, 0, 503);
                if organic_wobble {
                    let kv_lo = face.uv_lo.y.floor() as i32 - 1;
                    let kv_hi = face.uv_hi.y.ceil() as i32 + 1;
                    for kv in kv_lo..kv_hi {
                        let wa = vert_bar_wobble(gcol, kv);
                        let wb = vert_bar_wobble(gcol, kv + 1);
                        let w_prev = vert_bar_wobble(gcol, kv - 1);
                        let w_next = vert_bar_wobble(gcol, kv + 2);
                        let uva = Vec2::new(u_base + wa, kv as f32);
                        let uvb = Vec2::new(u_base + wb, (kv + 1) as f32);
                        let tan_a = Vec2::new(0.5 * (wb - w_prev), 1.0);
                        let tan_b = Vec2::new(0.5 * (w_next - wa), 1.0);
                        if emit_bar_segment(&mut out, face, &tris, uva, uvb, tan_a, tan_b, col, true, phase) {
                            bar_segments += 1;
                        }
                    }
                } else {
                    let uva = Vec2::new(u_base, face.uv_lo.y - 0.05);
                    let uvb = Vec2::new(u_base, face.uv_hi.y + 0.05);
                    let tan = Vec2::Y;
                    if emit_bar_segment(&mut out, face, &tris, uva, uvb, tan, tan, col, true, phase) {
                        bar_segments += 1;
                    }
                }
            }
        }

        // --- Horizontal forged iron rails & hammered strap-iron cross-rails ---
        for tv in tv_min..=tv_max {
            for (ri, &row) in rows.iter().enumerate() {
                let v_base = tv as f32 + row.coord;
                if v_base < face.uv_lo.y - 0.04 || v_base > face.uv_hi.y + 0.04 {
                    continue;
                }
                let grow = tv * 4 + ri as i32;
                let phase = grid_hash(0, grow, 607);
                if organic_wobble {
                    let ku_lo = face.uv_lo.x.floor() as i32 - 1;
                    let ku_hi = face.uv_hi.x.ceil() as i32 + 1;
                    for ku in ku_lo..ku_hi {
                        let wa = horiz_bar_wobble(grow, ku);
                        let wb = horiz_bar_wobble(grow, ku + 1);
                        let w_prev = horiz_bar_wobble(grow, ku - 1);
                        let w_next = horiz_bar_wobble(grow, ku + 2);
                        let uva = Vec2::new(ku as f32, v_base + wa);
                        let uvb = Vec2::new((ku + 1) as f32, v_base + wb);
                        let tan_a = Vec2::new(1.0, 0.5 * (wb - w_prev));
                        let tan_b = Vec2::new(1.0, 0.5 * (w_next - wa));
                        if emit_bar_segment(&mut out, face, &tris, uva, uvb, tan_a, tan_b, row, false, phase) {
                            bar_segments += 1;
                        }
                    }
                } else {
                    let uva = Vec2::new(face.uv_lo.x - 0.05, v_base);
                    let uvb = Vec2::new(face.uv_hi.x + 0.05, v_base);
                    let tan = Vec2::X;
                    if emit_bar_segment(&mut out, face, &tris, uva, uvb, tan, tan, row, false, phase) {
                        bar_segments += 1;
                    }
                }
            }
        }

        // --- Raised domed metallic rivets at bar intersections ---
        for tv in tv_min..=tv_max {
            for (ri, &row) in rows.iter().enumerate() {
                let v_approx = tv as f32 + row.coord;
                if v_approx < face.uv_lo.y - 0.03 || v_approx > face.uv_hi.y + 0.03 {
                    continue;
                }
                for tu in tu_min..=tu_max {
                    for (ci, &col) in cols.iter().enumerate() {
                        let u_approx = tu as f32 + col.coord;
                        if u_approx < face.uv_lo.x - 0.03 || u_approx > face.uv_hi.x + 0.03 {
                            continue;
                        }
                        let is_signature_bolt = match kind {
                            // Exact 4 bright rivets painted in `fac_railings.gf`: cols 1,3 × rows 1,3
                            RailingKind::SquareGrid4x4 => (ci == 1 || ci == 3) && (ri == 1 || ri == 3),
                            // Signature bright bolts on `fac_railings2.gf` strap cross-rail
                            RailingKind::PicketFence5x2 => ci == 1 || ci == 3,
                        };
                        // In Medium/Mega LOD on dense 4×4 grids (or Mega-LOD pickets), keep the
                        // signature bright bolts while dropping secondary pin rivets to stay lean.
                        let skip_for_lod = match (kind, lod) {
                            (RailingKind::SquareGrid4x4, RailingLod::Medium | RailingLod::Mega) => !is_signature_bolt,
                            (RailingKind::PicketFence5x2, RailingLod::Mega) => !is_signature_bolt,
                            _ => false,
                        };
                        if skip_for_lod {
                            continue;
                        }

                        let q = bar_intersection_uv(tu, ci, col.coord, tv, ri, row.coord, organic_wobble);
                        if q.x < face.uv_lo.x - 1e-4
                            || q.x > face.uv_hi.x + 1e-4
                            || q.y < face.uv_lo.y - 1e-4
                            || q.y > face.uv_hi.y + 1e-4
                            || !face.contains_uv(q, 1e-4)
                        {
                            continue;
                        }
                        let sample = face.eval(&tris, q);
                        let rkey = [
                            (sample.pos.x * RIVET_DEDUP_SCALE).round() as i32,
                            (sample.pos.y * RIVET_DEDUP_SCALE).round() as i32,
                            (sample.pos.z * RIVET_DEDUP_SCALE).round() as i32,
                        ];
                        if emitted_rivets.insert(rkey) {
                            let w_col = (0.5 * col.uv_width * sample.du_len).clamp(0.008, 0.235);
                            let w_row = (0.5 * row.uv_width * sample.dv_len).clamp(0.008, 0.235);
                            let primary = match kind {
                                RailingKind::SquareGrid4x4 => is_signature_bolt,
                                RailingKind::PicketFence5x2 => true,
                            };
                            let scale = if primary { 0.80 } else { 0.62 };
                            let r_rivet = w_col.min(w_row) * scale;
                            let proud_depth = (sample.base_depth * col.depth_mult.max(row.depth_mult))
                                .clamp(0.006, 0.145);
                            let rot = grid_hash(tu * 4 + ci as i32, tv * 4 + ri as i32, 811) * TAU;
                            emit_rivet_pair(
                                &mut out,
                                face,
                                &sample,
                                r_rivet,
                                proud_depth,
                                primary,
                                rivet_sides,
                                rot,
                            );
                        }
                    }
                }
            }
        }

        // --- Authentic mid-bar forged bolts on `fac_railings2.gf` vertical pickets ---
        if kind == RailingKind::PicketFence5x2 && lod != RailingLod::Mega {
            for tv in tv_min..=tv_max {
                for tu in tu_min..=tu_max {
                    for &(ci, bv) in &PICKET_MID_BOLTS {
                        let col = cols[ci];
                        let v_bolt = tv as f32 + bv;
                        let u_bolt = eval_vert_u(tu, ci, col.coord, v_bolt, organic_wobble);
                        let q = Vec2::new(u_bolt, v_bolt);
                        if q.x < face.uv_lo.x - 1e-4
                            || q.x > face.uv_hi.x + 1e-4
                            || q.y < face.uv_lo.y - 1e-4
                            || q.y > face.uv_hi.y + 1e-4
                            || !face.contains_uv(q, 1e-4)
                        {
                            continue;
                        }
                        let sample = face.eval(&tris, q);
                        let rkey = [
                            (sample.pos.x * RIVET_DEDUP_SCALE).round() as i32,
                            (sample.pos.y * RIVET_DEDUP_SCALE).round() as i32,
                            (sample.pos.z * RIVET_DEDUP_SCALE).round() as i32,
                        ];
                        if emitted_rivets.insert(rkey) {
                            let w_col = (0.5 * col.uv_width * sample.du_len).clamp(0.008, 0.235);
                            let r_rivet = w_col * 0.72;
                            let proud_depth = (sample.base_depth * col.depth_mult).clamp(0.006, 0.145);
                            let rot = grid_hash(tu * 4 + ci as i32, tv * 2 + 1, 919) * TAU;
                            emit_rivet_pair(
                                &mut out,
                                face,
                                &sample,
                                r_rivet,
                                proud_depth,
                                true,
                                rivet_sides,
                                rot,
                            );
                        }
                    }
                }
            }
        }
    }

    let stats = FactoryRailingStats {
        input_triangles,
        deduped_backfaces,
        merged_faces: faces.len(),
        bar_segments,
        rivets: emitted_rivets.len(),
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 4-Band Procedural PBR Forged Rusted-Iron Atlas
//   Band 0 [y =   0..128]: Region A — Forged Rusted Wrought-Iron Bars (U-seamless)
//   Band 1 [y = 128..256]: Region B — Hammered Strap-Iron Cross-Rails (U-seamless)
//   Band 2 [y = 256..384]: Region C — Domed Hammered Steel/Bronze (L) & Dark Iron (R) Rivets
//   Band 3 [y = 384..512]: Region D — Forged Cut-Iron Boundary End Caps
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
fn fbm_periodic(
    u: f32,
    v: f32,
    freq_x: i32,
    freq_y: i32,
    octaves: u32,
    seed: u32,
) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut fx = freq_x;
    let mut fy = freq_y;
    for oct in 0..octaves {
        sum += vnoise_periodic(u * fx as f32, v * fy as f32, fx, fy, seed + oct * 43) * amp;
        norm += amp;
        amp *= 0.5;
        fx *= 2;
        fy *= 2;
    }
    sum / norm.max(1e-6)
}

/// Cellular blacksmith peen-hammer dimples (`0.0` at blow bowl center, `1.0` on ridges).
#[inline]
fn hammer_cells(u: f32, v: f32, cells_x: i32, cells_y: i32, seed: u32) -> f32 {
    let px = u * cells_x as f32;
    let py = v * cells_y as f32;
    let gx = px.floor() as i32;
    let gy = py.floor() as i32;
    let mut min_d2 = 4.0f32;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let cx = gx + ox;
            let cy = gy + oy;
            let wx = cx.rem_euclid(cells_x);
            let wy = cy.rem_euclid(cells_y);
            let jx = cx as f32 + 0.16 + 0.68 * grid_hash(wx, wy, seed);
            let jy = cy as f32 + 0.16 + 0.68 * grid_hash(wx, wy, seed + 23);
            let dx = px - jx;
            let dy = py - jy;
            let d2 = dx * dx + dy * dy;
            if d2 < min_d2 {
                min_d2 = d2;
            }
        }
    }
    min_d2.sqrt().min(1.0)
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

/// Region A (`Band 0`): Warm rust-flecked dark wrought-iron forged bars with
/// directional hammer-drawn striations, concave peen dimples, oxidized rust pits,
/// and crisp metallic edge-bevel highlights along `lv ≈ 0` & `lv ≈ 1`.
fn eval_forged_iron_bar(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let macro_rust = fbm_periodic(lu, lv, 6, 3, 4, 19);
    // Longitudinal forging draw lines & brushed scale streaks along bar length (`lu`)
    let striation = fbm_periodic(lu, lv, 6, 18, 3, 61);
    let h_raw = hammer_cells(lu, lv, 18, 5, 107);
    let hammer = (h_raw * h_raw).min(1.0);
    let micro = fbm_periodic(lu, lv, 32, 12, 2, 151);

    // Distance from bar's top/bottom physical bevel edge (`0.0` at edge, `0.5` at centerline)
    let edge_dist = lv.min(1.0 - lv);
    let edge_bevel = 1.0 - smoothstep(0.02, 0.14, edge_dist);
    let bevel_slope = smoothstep(0.0, 0.13, edge_dist);

    // Flaky matte rust pits in recessed iron pockets
    let rust_pit = smoothstep(0.54, 0.74, macro_rust * 0.65 + (1.0 - hammer) * 0.35);
    let dark_scale = smoothstep(0.34, 0.16, macro_rust * 0.5 + striation * 0.5);

    let h = 1.05 * bevel_slope + 0.20 * hammer + 0.28 * striation + 0.12 * micro - 0.26 * rust_pit
        - 0.16 * dark_scale;

    // Palette matched 1:1 to measured `fac_railings.gf` / `fac_railings2.gf` RGB!
    let dark_iron = [0.195, 0.105, 0.072];
    let wrought_iron = [0.345, 0.190, 0.135];
    let warm_rust = [0.545, 0.285, 0.195];
    let bright_oxide = [0.640, 0.345, 0.225];
    let worn_edge_steel = [0.555, 0.465, 0.415];
    let soot_crevice = [0.125, 0.062, 0.040];

    let mut col = mix3(dark_iron, wrought_iron, smoothstep(0.20, 0.80, striation * 0.62 + hammer * 0.38));
    col = mix3(col, warm_rust, smoothstep(0.38, 0.78, macro_rust) * 0.82);
    col = mix3(col, bright_oxide, rust_pit * (0.45 + 0.35 * micro));
    col = mix3(col, soot_crevice, dark_scale * 0.70);
    let edge_wear = edge_bevel * (0.52 + 0.48 * striation) * (1.0 - 0.55 * rust_pit);
    col = mix3(col, worn_edge_steel, edge_wear * 0.72);

    // Worn wrought-iron edges gleam metallically (`~0.72–0.84`); matte rust pits drop to `~0.18`.
    let metallic = (0.72 + edge_wear * 0.14 - rust_pit * 0.54 - dark_scale * 0.22).clamp(0.16, 0.86);
    let roughness = (0.46 - edge_wear * 0.12 + rust_pit * 0.32 + dark_scale * 0.18 + (1.0 - micro) * 0.08)
        .clamp(0.34, 0.82);
    (h, col, metallic, roughness)
}

/// Region B (`Band 1`): Hammered dark gunmetal strap-iron horizontal cross-rails
/// with bolder metallic edge chamfers, forged hammer-peen facets, and scale pitting.
fn eval_strap_iron_rail(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let grain = fbm_periodic(lu, lv, 8, 4, 4, 211);
    let rolled = fbm_periodic(lu, lv, 6, 16, 3, 257);
    let h_raw = hammer_cells(lu, lv, 16, 5, 307);
    let hammer = (h_raw * h_raw).min(1.0);
    let micro = fbm_periodic(lu, lv, 36, 14, 2, 353);

    let edge_dist = lv.min(1.0 - lv);
    let bevel_slope = smoothstep(0.0, 0.16, edge_dist);
    let chamfer_band = (1.0 - smoothstep(0.01, 0.16, edge_dist)) * (0.55 + 0.45 * rolled);
    let scale_pit = smoothstep(0.58, 0.78, grain * 0.65 + (1.0 - hammer) * 0.35);

    let h = 1.25 * bevel_slope + 0.20 * hammer + 0.26 * rolled + 0.12 * micro - 0.26 * scale_pit;

    let dark_gunmetal = [0.185, 0.135, 0.115];
    let hammered_iron = [0.325, 0.225, 0.180];
    let rust_patina = [0.495, 0.265, 0.185];
    let chamfer_steel = [0.610, 0.520, 0.460];

    let mut col = mix3(dark_gunmetal, hammered_iron, smoothstep(0.18, 0.82, rolled * 0.62 + hammer * 0.38));
    col = mix3(col, rust_patina, smoothstep(0.46, 0.82, grain) * 0.62);
    col = mix3(col, [0.125, 0.080, 0.060], scale_pit * 0.62);
    col = mix3(col, chamfer_steel, chamfer_band * (1.0 - 0.45 * scale_pit) * 0.78);

    let metallic = (0.78 + chamfer_band * 0.10 - scale_pit * 0.50).clamp(0.20, 0.88);
    let roughness = (0.42 - chamfer_band * 0.11 + scale_pit * 0.32 + (1.0 - micro) * 0.07)
        .clamp(0.30, 0.80);
    (h, col, metallic, roughness)
}

/// Region C (`Band 2`): Isotropic domed metallic rivet heads (left half = bright
/// hammered steel/warm-bronze signature bolt; right half = darker forged wrought-iron
/// secondary pin rivet) with hemispherical curvature + organic forge-peen slot dimple
/// + dark oxidized perimeter grime collar.
fn eval_rivet_dome(x: usize, y: usize, band_h: usize) -> (f32, [f32; 3], f32, f32) {
    let is_primary = x < 256;
    let cx_px = if is_primary { 128.0f32 } else { 384.0f32 };
    let cy_px = band_h as f32 * 0.5;
    let rad_px = 47.0f32; // matches `UV_R = 0.092` (47.1 / 512) 1:1 with zero stretch!

    let dx = (x as f32 + 0.5 - cx_px) / rad_px;
    let dy = (y as f32 + 0.5 - cy_px) / rad_px;
    let r = dx.hypot(dy);

    let lu = ((x % 256) as f32 + 0.5) / 256.0;
    let lv = (y as f32 + 0.5) / band_h as f32;
    let patina = fbm_periodic(lu, lv, 8, 4, 3, if is_primary { 409 } else { 461 });
    let h_raw = hammer_cells(lu, lv, 12, 6, if is_primary { 499 } else { 541 });
    let hammer = (h_raw * h_raw).min(1.0);
    let micro = fbm_periodic(lu, lv, 24, 12, 2, 577);

    // Rich hemispherical dome curvature so 6-sided single-ring domes shade smoothly round!
    let r_clamped = (r * 0.90).min(1.0);
    let dome = (1.0 - r_clamped * r_clamped).max(0.0).sqrt();

    // Authentic subtle diagonal hand-forged screw/peen slot visible on `fac_railings.gf` bolts!
    let slot_warp = (patina - 0.5) * 0.08;
    let slot_d = ((dx * 0.78 - dy * 0.62) + slot_warp).abs();
    let slot_len = (dx * 0.62 + dy * 0.78).abs();
    let peen_slot = if is_primary {
        (1.0 - smoothstep(0.04, 0.16, slot_d)) * (1.0 - smoothstep(0.42, 0.74, slot_len)) * 0.78
    } else {
        // Secondary rivets get a subtle central hammer-peen dimple rather than a bold bolt slot
        (1.0 - smoothstep(0.06, 0.34, r)) * 0.42
    };

    // Dark oxidized perimeter grime collar extending cleanly across the bleed exterior (`r >= 0.94`).
    let collar_grime = smoothstep(0.80, 0.98, r);
    let skirt_ao = 1.0 - 0.66 * smoothstep(0.70, 1.02, r);

    let h = 2.35 * dome + 0.16 * hammer + 0.08 * micro - 0.52 * peen_slot - 0.18 * collar_grime;

    let (crown_col, shoulder_col, crevice_col, met_base, rgh_base) = if is_primary {
        // Bright warm hammered steel / pale bronze matching `fac_railings.gf` bright bolts!
        ([0.855, 0.755, 0.640], [0.545, 0.445, 0.355], [0.165, 0.105, 0.075], 0.86f32, 0.27f32)
    } else {
        // Darker forged wrought-iron pin rivet matching the weathered catwalk iron
        ([0.520, 0.385, 0.290], [0.315, 0.205, 0.145], [0.135, 0.078, 0.052], 0.78f32, 0.36f32)
    };

    let mut col = mix3(crown_col, shoulder_col, smoothstep(0.20, 0.92, r));
    col = mix3(col, [shoulder_col[0] * 0.78, shoulder_col[1] * 0.76, shoulder_col[2] * 0.74], (1.0 - patina) * 0.28);
    col = mix3(col, crevice_col, (peen_slot * 0.74 + collar_grime * 0.58).min(0.92));
    for c in &mut col {
        *c = (*c * skirt_ao).clamp(0.04, 0.95);
    }

    let grime = (peen_slot * 0.65 + collar_grime * 0.72 + (1.0 - skirt_ao) * 0.85).min(1.0);
    let metallic = (met_base - grime * 0.56).clamp(0.22, 0.90);
    let roughness = (rgh_base + r.min(1.0) * 0.16 + grime * 0.40 + (1.0 - micro) * 0.07)
        .clamp(0.24, 0.82);
    (h, col, metallic, roughness)
}

/// Region D (`Band 3`): Hammered cut-iron bar end caps & boundary collar trim.
fn eval_end_cap(lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    let grain = fbm_periodic(lu, lv, 12, 6, 3, 701);
    let h_raw = hammer_cells(lu, lv, 16, 8, 743);
    let hammer = (h_raw * h_raw).min(1.0);
    let micro = fbm_periodic(lu, lv, 32, 16, 2, 787);
    let h = 0.26 * hammer + 0.22 * grain + 0.10 * micro;
    let col = mix3([0.19, 0.11, 0.075], [0.40, 0.23, 0.16], smoothstep(0.20, 0.80, grain * 0.55 + hammer * 0.45));
    let metallic = (0.68 - (1.0 - grain) * 0.28).clamp(0.28, 0.78);
    let roughness = (0.50 + (1.0 - micro) * 0.20).clamp(0.40, 0.78);
    (h, col, metallic, roughness)
}

/// Synthesizes the 512×512 pure-Rust 4-band PBR albedo and DirectX `-Y` Sobel
/// tangent-space normal + metallic + roughness maps for 3D Factory/Tower iron railings.
pub fn build_factory_railing_pbr_textures() -> FactoryRailingPbrTextures {
    let size = FACTORY_RAILING_ATLAS_SIZE as usize;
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
        let wrap_u = band < 2; // Bands 0 & 1 tile seamlessly along U for arbitrary bar lengths!

        // Pass 1: evaluate heightfield, albedo, metallic, and roughness across the band.
        for y in 0..band_h {
            let lv = ((y as f32 + 0.5 - pad) / inner_h).clamp(0.0, 1.0);
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, met, rgh) = match band {
                    0 => eval_forged_iron_bar(lu, lv),
                    1 => eval_strap_iron_rail(lu, lv),
                    2 => eval_rivet_dome(x, y, band_h),
                    _ => eval_end_cap(lu, lv),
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

        // Pass 2: crisp DirectX `-Y` Sobel tangent-space normals (`nx = -dH/du`, `ny = -dH/dv`,
        // matching `level.wgsl::shade_pbr_character`), clamped cleanly so `nx^2 + ny^2 < 0.90`.
        let strength = match band {
            0 => 4.2, // forged rusted iron bars + beveled edge highlights
            1 => 4.5, // hammered strap-iron cross-rails + rolled metallic chamfers
            2 => 4.6, // domed rivet curvature + hand-forged peen slot
            _ => 3.4, // forged cut-iron end caps
        };

        for y in 0..band_h {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(band_h - 1);
            for x in 0..size {
                let (xm, xp) = if wrap_u {
                    (if x == 0 { size - 1 } else { x - 1 }, if x + 1 == size { 0 } else { x + 1 })
                } else if band == 2 {
                    // Isolate left bright rivet half `[0..256)` and right dark rivet half `[256..512)`
                    let lo_x = if x < 256 { 0 } else { 256 };
                    let hi_x = if x < 256 { 255 } else { size - 1 };
                    (if x <= lo_x { lo_x } else { x - 1 }, if x >= hi_x { hi_x } else { x + 1 })
                } else {
                    (x.saturating_sub(1), (x + 1).min(size - 1))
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

    FactoryRailingPbrTextures {
        albedo_emissive: Image {
            width: FACTORY_RAILING_ATLAS_SIZE,
            height: FACTORY_RAILING_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: FACTORY_RAILING_ATLAS_SIZE,
            height: FACTORY_RAILING_ATLAS_SIZE,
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
            color: [0.96, 0.92, 0.86, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize().into(),
        }
    }

    /// Standard catwalk railing panel (`2×2` UV tiles, `6.4 × 6.4` world units, matching `Fact_40`).
    fn build_synthetic_catwalk_panel(u_tiles: f32, v_tiles: f32, w: f32, h: f32) -> Vec<Vertex> {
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

    /// Angled 2-segment catwalk turn (`Fact_50` / `Tower_10` style) for `PicketFence5x2`
    /// with `v ∈ [-0.30, 1.08]` capturing both horizontal strap-iron cross-rails (`-0.119` & `0.881`).
    fn build_synthetic_picket_railing() -> Vec<Vertex> {
        let p00 = Vec3::new(0.0, 0.0, 0.0);
        let p10 = Vec3::new(5.2, 0.0, 0.0);
        let p20 = Vec3::new(8.8, 3.6, 0.0);
        let h = 4.4f32;
        let n0 = Vec3::Y;
        let n1 = Vec3::new(-0.7071, 0.7071, 0.0);
        vec![
            // Segment 1
            mk_vert(p00, [0.0, -0.30], n0),
            mk_vert(p10, [1.0, -0.30], n0),
            mk_vert(p10 + Vec3::Z * h, [1.0, 1.08], n0),
            mk_vert(p00, [0.0, -0.30], n0),
            mk_vert(p10 + Vec3::Z * h, [1.0, 1.08], n0),
            mk_vert(p00 + Vec3::Z * h, [0.0, 1.08], n0),
            // Segment 2 (45° angled catwalk corner)
            mk_vert(p10, [1.0, -0.30], n1),
            mk_vert(p20, [2.0, -0.30], n1),
            mk_vert(p20 + Vec3::Z * h, [2.0, 1.08], n1),
            mk_vert(p10, [1.0, -0.30], n1),
            mk_vert(p20 + Vec3::Z * h, [2.0, 1.08], n1),
            mk_vert(p10 + Vec3::Z * h, [1.0, 1.08], n1),
        ]
    }

    fn assert_valid_railing_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32) {
        assert!(!mesh.is_empty(), "expected non-empty generated 3D railing mesh");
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
    fn texture_matcher_identifies_factory_railings_only_and_rejects_others() {
        assert_eq!(railing_kind("factory/fac_railings.gf"), Some(RailingKind::SquareGrid4x4));
        assert_eq!(railing_kind("FACTORY\\FAC_RAILINGS.TGA"), Some(RailingKind::SquareGrid4x4));
        assert_eq!(railing_kind("textures/factory/fac_railings.gf"), Some(RailingKind::SquareGrid4x4));
        assert_eq!(railing_kind("factory/fac_railings2.gf"), Some(RailingKind::PicketFence5x2));
        assert_eq!(railing_kind("FACTORY\\FAC_RAILINGS2.TGA"), Some(RailingKind::PicketFence5x2));
        assert_eq!(railing_kind("textures/factory/fac_railings2.tga"), Some(RailingKind::PicketFence5x2));
        assert!(is_factory_railing_texture("factory/fac_railings.gf"));
        assert!(is_factory_railing_texture("factory/fac_railings2.gf"));

        // Non-railing factory/tower grates, nets, and look-alikes must NOT match.
        assert!(!is_factory_railing_texture("factory/fac_grid.gf"));
        assert!(!is_factory_railing_texture("factory/fac_grid02.gf"));
        assert!(!is_factory_railing_texture("factory/fac_railings3.gf"));
        assert!(!is_factory_railing_texture("factory/fac_railings_old.gf"));
        assert!(!is_factory_railing_texture("tower/tow_grid.gf"));
        assert!(!is_factory_railing_texture("tower/tow_grid2.gf"));
        assert!(!is_factory_railing_texture("tower/tow_net1.gf"));
        assert!(!is_factory_railing_texture("lumsea/lum_filet.gf"));
        assert!(!is_factory_railing_texture("other/fac_railings.gf"));
    }

    #[test]
    fn square_grid_4x4_mesh_is_valid_outward_wound_and_lean() {
        let src = build_synthetic_catwalk_panel(2.0, 2.0, 6.4, 6.4);
        let (src_lo, src_hi) = (Vec3::ZERO, Vec3::new(6.4, 0.0, 6.4));

        let (mesh, stats) = build_factory_railing_mesh(&src, RailingKind::SquareGrid4x4);
        assert_eq!(stats.input_triangles, 2);
        assert_eq!(stats.merged_faces, 1);
        assert!(
            (55..=85).contains(&stats.rivets),
            "expected ~64-81 intersection rivets on 2x2 4x4 panel, got {}",
            stats.rivets
        );
        assert!(
            (800..=1_800).contains(&stats.output_triangles),
            "expected lean ~1.1k-1.5k tris on 2x2 Hero SquareGrid4x4 panel, got {}",
            stats.output_triangles
        );
        assert_valid_railing_mesh(&mesh, src_lo, src_hi, 0.22);
    }

    #[test]
    fn picket_fence_5x2_mesh_is_valid_across_angled_corner_and_lean() {
        let src = build_synthetic_picket_railing();
        let (src_lo, src_hi) = src.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );

        let (mesh, stats) = build_factory_railing_mesh(&src, RailingKind::PicketFence5x2);
        assert_eq!(stats.input_triangles, 4);
        assert_eq!(stats.merged_faces, 2, "two angled wall quads should merge into 2 faces");
        assert!(
            (14..=28).contains(&stats.rivets),
            "expected rail + mid-bar rivets across 2-tile picket fence, got {}",
            stats.rivets
        );
        assert!(
            (300..=1_100).contains(&stats.output_triangles),
            "expected lean ~450-850 tris for angled 2-tile PicketFence5x2, got {}",
            stats.output_triangles
        );
        assert_valid_railing_mesh(&mesh, src_lo, src_hi, 0.24);
    }

    #[test]
    fn back_to_back_stacked_cards_are_deduplicated_cleanly() {
        // Mirrors `Fact_40` / `Fact_55` back-to-back stacked catwalk sheets.
        let p00 = Vec3::new(0.0, 0.0, 0.0);
        let p10 = Vec3::new(6.0, 0.0, 0.0);
        let p11 = Vec3::new(6.0, 0.0, 6.0);
        let p01 = Vec3::new(0.0, 0.0, 6.0);
        let off = Vec3::new(0.0, 0.04, 0.0);
        let src = vec![
            // Front (+Y)
            mk_vert(p00, [0.0, 0.0], Vec3::Y),
            mk_vert(p10, [2.0, 0.0], Vec3::Y),
            mk_vert(p11, [2.0, 2.0], Vec3::Y),
            mk_vert(p00, [0.0, 0.0], Vec3::Y),
            mk_vert(p11, [2.0, 2.0], Vec3::Y),
            mk_vert(p01, [0.0, 2.0], Vec3::Y),
            // Coincident reversed back-face (-Y, offset 4 cm)
            mk_vert(p00 + off, [0.0, 0.0], -Vec3::Y),
            mk_vert(p11 + off, [2.0, 2.0], -Vec3::Y),
            mk_vert(p10 + off, [2.0, 0.0], -Vec3::Y),
            mk_vert(p00 + off, [0.0, 0.0], -Vec3::Y),
            mk_vert(p01 + off, [0.0, 2.0], -Vec3::Y),
            mk_vert(p11 + off, [2.0, 2.0], -Vec3::Y),
        ];

        let (mesh, stats) = build_factory_railing_mesh(&src, RailingKind::SquareGrid4x4);
        assert_eq!(stats.deduped_backfaces, 2, "must collapse coincident reversed back-faces");
        assert_eq!(stats.merged_faces, 1);
        assert!(stats.output_triangles < 1_800);
        assert_valid_railing_mesh(&mesh, Vec3::ZERO, Vec3::new(6.0, 0.05, 6.0), 0.22);
    }

    #[test]
    fn mega_lod_keeps_massive_fact40_background_wall_ultra_lean() {
        // Mirrors `Fact_40` draw `[07]` (`12 × 11` UV tiles ≈ 2,112 junctions!).
        let src = build_synthetic_catwalk_panel(12.0, 11.0, 56.0, 48.0);
        let (mesh, stats) = build_factory_railing_mesh(&src, RailingKind::SquareGrid4x4);
        assert_eq!(stats.merged_faces, 1);
        assert!(
            stats.output_triangles < 8_000,
            "expected Mega-LOD massive wall to stay <8k tris, got {}",
            stats.output_triangles
        );
        assert_valid_railing_mesh(&mesh, Vec3::ZERO, Vec3::new(56.0, 0.0, 48.0), 0.25);
    }

    #[test]
    fn pbr_atlas_has_10_mips_zero_emissive_metallic_contrast_and_unit_normals() {
        let tex = build_factory_railing_pbr_textures();
        assert_eq!(tex.albedo_emissive.width, FACTORY_RAILING_ATLAS_SIZE);
        assert_eq!(tex.albedo_emissive.height, FACTORY_RAILING_ATLAS_SIZE);
        let px_count = (FACTORY_RAILING_ATLAS_SIZE * FACTORY_RAILING_ATLAS_SIZE) as usize;
        assert_eq!(tex.albedo_emissive.rgba.len(), px_count * 4);
        assert_eq!(tex.normal_metallic_roughness.rgba.len(), px_count * 4);

        let td0 = TextureData::from_images(vec![tex.albedo_emissive.clone()]).expect("albedo mip chain");
        let td1 = TextureData::from_images(vec![tex.normal_metallic_roughness.clone()]).expect("pbr mip chain");
        assert_eq!(td0.mips.len(), 10); // 512 -> 1
        assert_eq!(td1.mips.len(), 10);

        let mut tilted = 0usize;
        let mut high_metal = 0usize;
        let mut low_metal_rust = 0usize;
        let mut min_rough = 255u8;
        let mut max_rough = 0u8;
        let mut max_xy2 = 0.0f32;

        for (a, p) in tex
            .albedo_emissive
            .rgba
            .chunks_exact(4)
            .zip(tex.normal_metallic_roughness.rgba.chunks_exact(4))
        {
            assert_eq!(a[3], 0, "railing albedo alpha (emissive mask) must be 0");
            let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
            let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
            let xy2 = nx * nx + ny * ny;
            if xy2 > max_xy2 {
                max_xy2 = xy2;
            }
            assert!(xy2 < 0.95, "tangent-space normal xy2 must stay < 0.95: xy2={xy2}");
            if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                tilted += 1;
            }
            if p[2] > 165 {
                high_metal += 1;
            }
            if p[2] < 105 {
                low_metal_rust += 1;
            }
            min_rough = min_rough.min(p[3]);
            max_rough = max_rough.max(p[3]);
            assert!(
                p[3] >= 55 && p[3] <= 220,
                "roughness byte out of forged iron/rust physical range: {}",
                p[3]
            );
        }

        assert!(tilted > 40_000, "expected crisp forged normal relief, got {tilted}");
        assert!(high_metal > 60_000, "expected strong worn metallic iron/steel coverage, got {high_metal}");
        assert!(low_metal_rust > 8_000, "expected genuine oxidized matte rust contrast, got {low_metal_rust}");
        assert!(
            max_rough - min_rough >= 85,
            "expected strong metallic/rust roughness contrast, got {min_rough}..{max_rough}"
        );
        assert!(max_xy2 > 0.15, "expected bold bevel & rivet dome slopes, got max_xy2={max_xy2}");
    }
}
