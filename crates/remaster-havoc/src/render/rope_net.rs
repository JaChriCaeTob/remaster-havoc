//! Surface-conforming 3D knotted braided hemp rope net replacement for
//! climbable & draped cargo nets across Rayman 3:
//! - `tower/tow_net1.gf` (`Tower_40` climbing net) and `knagrott/kna_cord1.gf`
//!   (`Knaar_60` curved circular arena pit nets): 4 columns × 8 rows per UV tile
//!   with weathered dark-brown Knaaren hemp and authentic tattered/frayed
//!   dangling rope tails across the bottom rows (`v_mod ∈ [0.64, 1.0)`).
//! - `lumsea/lum_filet.gf` (`Sea_10` pirate ship climbing shrouds, `Flash_10`,
//!   `Fact_40`, `Swamp_60`, `Ballmap`) and `wood/wood_filet.gf` (`Wood_19`):
//!   1 column × 1 row per UV tile with warm sunlit golden-tan nautical/forest
//!   manila hemp rope.
//!
//! Replaces Ubisoft's flat 2D alpha-cutout net cards with genuine watertight 3D
//! braided ropes and cross-lashed knots in Modern + Updated Models mode while
//! leaving Classic 2003 (`F1`) and Original Models (`M`) geometry 100% untouched:
//! - **Exact UV-to-3D surface conforming**: builds welded smooth normals and
//!   UV-consistent smooth tangents across flat climbing frames, sloped ship
//!   shrouds, horizontal hammocks, and curved cylindrical arena drapes; collapses
//!   coincident back-to-back two-sided card pairs (e.g. `Fact_40`) so 3D ropes
//!   never double-emit or z-fight; merges coplanar quad pairs and clips cleanly
//!   against open archway/frame boundaries with flush miter end caps.
//! - **Lean-poly AAA silhouette**:
//!   - 4-sided rope cross-sections with smooth cylindrical radial normals +
//!     rich 3-strand helical braided hemp normal relief (reads silky round at
//!     close-up climbing range at 33–50% fewer triangles than 6–8 sided tubes).
//!   - Gravity-aligned parabolic catenary droop on horizontal spans + subtle
//!     deterministic hand-tied micro-wobble (UV-periodic so seams weld 100%
//!     crack-free) + tapered frayed dangling rope tails on tattered bottom rows.
//!   - Compact 20-triangle chiral beveled cross-lashed knots at every grid
//!     intersection (automatically switching to continuous per-face spans +
//!     8-triangle octahedral wrapped knots on massive multi-hundred-cell arena
//!     drapes like `Knaar_60` to keep frame budgets razor-lean).
//! - **Pure-Rust 512×512 4-band procedural PBR hemp atlas** (`repeat_u: true,
//!   repeat_v: false`, `OnceLock`-cached): dark Knaaren roasted-umber hemp and
//!   sunlit golden-tan manila hemp, each with seamless 3-strand Z-laid helical
//!   braiding, counter-laid S-twist sub-yarns, deep crevice AO, cross-lashed
//!   knot wraps, splayed frayed rope-end fibers, zero metallic sheen, and true
//!   matte fibrous roughness (`0.84–0.96`).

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

/// Resolution of the shared procedural 4-band PBR hemp rope atlas.
pub const ROPE_NET_ATLAS_SIZE: u32 = 512;

const ROPE_NET_ALBEDO_TEX_PATH: &str = "procedural/rope_net_albedo.gf";
const ROPE_NET_PBR_TEX_PATH: &str = "procedural/rope_net_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units, matching `tower_grate.rs`).
const WELD_SCALE: f32 = 100.0;

/// Quantization scale for knot deduplication across shared internal edges (`0.04` world units).
const KNOT_DEDUP_SCALE: f32 = 25.0;

/// Smooth crease threshold for welding curved cylindrical nets (`cos(70°) ≈ 0.342`).
const SMOOTH_NORMAL_COS: f32 = 0.342;

/// Lean 4-sided cylindrical cross-section with smooth radial normals + helical normal map.
const ROPE_SIDES: usize = 4;

/// Axial texture repeats per world unit (`~1.55` repeats/u = ~9.3 helical braid twists per unit).
const ROPE_UV_PER_WORLD_UNIT: f32 = 1.55;

/// Cell-count threshold above which horizontal sag uses 2 spans instead of 3.
const MEDIUM_LOD_CELL_THRESHOLD: usize = 300;

/// Cell-count threshold above which massive drapes (e.g. `Knaar_60`) switch to
/// continuous per-face tubes + 8-triangle octahedral cross-knots.
const MEGA_LOD_CELL_THRESHOLD: usize = 700;

/// Visual & UV-grid variant of a climbable/draped 3D rope net texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RopeNetKind {
    /// `tower/tow_net1.gf` (`Tower_40`) & `knagrott/kna_cord1.gf` (`Knaar_60`):
    /// 4 vertical columns × 8 horizontal rows per UV tile (`step_u = 0.25`,
    /// `step_v = 0.125`), weathered dark-brown Knaaren hemp with authentic
    /// frayed/tattered dangling rope ends on rows 6–7 (`v_mod ∈ [0.64, 1.0)`).
    KnaarenTattered,
    /// `lumsea/lum_filet.gf` (`Sea_10`, `Flash_10`, `Fact_40`, `Swamp_60`, `Ballmap`)
    /// & `wood/wood_filet.gf` (`Wood_19`):
    /// 1 vertical column × 1 horizontal row per UV tile (`step_u = 1.0`,
    /// `step_v = 1.0`), warm sunlit golden-tan nautical/forest manila hemp.
    NauticalCargo,
}

impl RopeNetKind {
    #[inline]
    fn grid_spec(self) -> GridSpec {
        match self {
            // Exact pixel centers from `tower/tow_net1.gf` & `knagrott/kna_cord1.gf` (128×256):
            // 4 vertical columns at x = 4.5, 36.5, 68.5, 100.5 (`u0 = 0.0352`, `step_u = 0.25`)
            // 8 horizontal rows at y = 3.5 + 32*r (`v0 = 0.0137`, `step_v = 0.125`).
            Self::KnaarenTattered => GridSpec {
                u0: 0.0352,
                v0: 0.0137,
                step_u: 0.25,
                step_v: 0.125,
                radius_ratio: 0.062,
                radius_min: 0.058,
                radius_max: 0.092,
                rope_v_band: [0.024, 0.226],
                knot_v_band: [0.274, 0.476],
                jitter_period_u: 4,
                jitter_period_v: 8,
            },
            // Exact pixel centers from `lumsea/lum_filet.gf` & `wood/wood_filet.gf` (64×64):
            // 1 vertical strand at x = 10 (`u0 = 0.1562`, `step_u = 1.0`)
            // 1 horizontal strand at y = 8 (`v0 = 0.1250`, `step_v = 1.0`).
            Self::NauticalCargo => GridSpec {
                u0: 0.1562,
                v0: 0.1250,
                step_u: 1.0,
                step_v: 1.0,
                radius_ratio: 0.072,
                radius_min: 0.046,
                radius_max: 0.075,
                rope_v_band: [0.524, 0.726],
                knot_v_band: [0.774, 0.976],
                jitter_period_u: 8,
                jitter_period_v: 8,
            },
        }
    }
}

#[derive(Clone, Copy)]
struct GridSpec {
    u0: f32,
    v0: f32,
    step_u: f32,
    step_v: f32,
    radius_ratio: f32,
    radius_min: f32,
    radius_max: f32,
    /// Bleed-safe `[v_lo, v_hi]` inside the 512×512 atlas for seamless braided rope strands.
    rope_v_band: [f32; 2],
    /// Bleed-safe `[v_lo, v_hi]` inside the 512×512 atlas for cross-lashed knots (`u ∈ [0.03..0.47]`)
    /// and frayed rope ends (`u ∈ [0.53..0.97]`).
    knot_v_band: [f32; 2],
    jitter_period_u: i32,
    jitter_period_v: i32,
}

/// Identifies whether `path` is one of Rayman 3's climbable/draped square-grid
/// rope net textures and returns its corresponding [`RopeNetKind`].
///
/// Matches:
/// - `tower/tow_net1.gf` / `.tga` (`Tower_40`)
/// - `knagrott/kna_cord1.gf` / `.tga` (`Knaar_60`)
/// - `lumsea/lum_filet.gf` / `.tga` (`Sea_10`, `Flash_10`, `Fact_40`, `Swamp_60`, `Ballmap`)
/// - `wood/wood_filet.gf` / `.tga` (`Wood_19`)
///
/// Deliberately excludes forged metal grates (`tower/tow_grid*.gf`), single-strand
/// structural wrap textures (`wood_rope01.gf`, `fac_rope.gf`, `mo_rope01.gf`),
/// wicker/metal lattices (`mar_grid1.gf`, `ptz_grid*.gf`), cobwebs, and opaque
/// walls whose French names contain `"net"` (`lan_stone30net.gf`, `lan_pannaux30net.gf`).
pub fn rope_net_kind(path: &str) -> Option<RopeNetKind> {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |dir: &str, file: &str| -> bool {
        let needle = format!("{dir}/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    if has_tail("tower", "tow_net1.gf")
        || has_tail("tower", "tow_net1.tga")
        || has_tail("knagrott", "kna_cord1.gf")
        || has_tail("knagrott", "kna_cord1.tga")
    {
        return Some(RopeNetKind::KnaarenTattered);
    }
    if has_tail("lumsea", "lum_filet.gf")
        || has_tail("lumsea", "lum_filet.tga")
        || has_tail("wood", "wood_filet.gf")
        || has_tail("wood", "wood_filet.tga")
    {
        return Some(RopeNetKind::NauticalCargo);
    }
    None
}

/// Returns `true` when `path` is any supported climbable/draped 3D rope net texture.
#[cfg(test)]
pub fn is_rope_net_texture(path: &str) -> bool {
    rope_net_kind(path).is_some()
}

/// Diagnostics & triangle-budget metrics produced by [`build_rope_net_mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RopeNetStats {
    pub input_triangles: usize,
    pub deduped_backfaces: usize,
    pub merged_faces: usize,
    pub knots: usize,
    pub rope_segments: usize,
    pub frayed_tips: usize,
    pub output_triangles: usize,
}

/// Pure-Rust synthesized PBR atlas for 3D climbable braided hemp rope nets:
/// - `albedo_emissive`: `RGB = natural hemp albedo`, `A = 0` (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`
///   matching `level.wgsl::shade_pbr_character`), `B = metallic (0)`, `A = roughness (0.84–0.96)`
#[derive(Clone)]
pub struct RopeNetPbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedRopeNetTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_rope_net_textures() -> &'static BakedRopeNetTextures {
    static CACHE: OnceLock<BakedRopeNetTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_rope_net_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("rope net procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("rope net procedural normal/metallic/roughness atlas");
        BakedRopeNetTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the shared 512×512 PBR material slot for 3D braided
/// hemp rope nets in `scene`, sharing the two GPU textures across all sectors
/// and both hemp color palettes while preserving each draw's `sector_fog`.
pub(super) fn get_or_register_rope_net_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == ROPE_NET_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == ROPE_NET_ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_rope_net_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: ROPE_NET_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: ROPE_NET_ATLAS_SIZE,
                height: ROPE_NET_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == ROPE_NET_PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_rope_net_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: ROPE_NET_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: ROPE_NET_ATLAS_SIZE,
                height: ROPE_NET_ATLAS_SIZE,
                mips: baked.normal_pbr_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    // Seamless repeat along U (helical rope length), clamped along V (isolated 4 horizontal bands).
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
        // `emissive_boost > 0.001` activates baked `PbrCharacter` mode on static geometry
        // (full 100% normal map strength with `albedo.a == 0` = zero emissive).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.25,
            normal_strength: 1.32,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates a surface-conforming 3D braided hemp rope net mesh for the static
/// draw `orig_range`, appends its vertices to `scene.vertices`, registers (or
/// reuses) the shared 512×512 PBR hemp material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Leaves `scene.vertices[orig_range]` 100% untouched so Classic 2003 (`F1`)
/// and Original Models (`M`) render the original 2D rope net cleanly.
pub(super) fn append_rope_net_modern_geometry(
    scene: &mut LevelSceneData,
    orig_range: Range<u32>,
    kind: RopeNetKind,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = orig_range.start as usize;
    let end = orig_range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_rope_net_mesh(&scene.vertices[start..end], kind);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_rope_net_material(scene, sector_fog);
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
    fn eval(&self, q: Vec2, spec: GridSpec) -> SurfSample {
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

        // Physical rope radius derived from local world-units-per-cell Jacobian and clamped
        // cleanly to realistic climbing rope thickness (~4.5–7.5 cm radius) even on sliver UVs.
        let cell_u = (tu.length() * spec.step_u).clamp(0.35, 2.50);
        let cell_v = (tv.length() * spec.step_v).clamp(0.35, 2.50);
        let cell_ref = (cell_u * cell_v).sqrt();
        let r_rope = (cell_ref * spec.radius_ratio).clamp(spec.radius_min, spec.radius_max);
        SurfSample { pos, n, tu, tv, color, r_rope, cell_ref }
    }
}

#[derive(Clone, Copy)]
struct SurfSample {
    pos: Vec3,
    n: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
    r_rope: f32,
    cell_ref: f32,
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
    fn eval(&self, tris: &[TriSurf], q: Vec2, spec: GridSpec) -> SurfSample {
        if self.tri_count == 1 {
            return tris[self.tris[0]].eval(q, spec);
        }
        let t0 = &tris[self.tris[0]];
        let b0 = t0.bary(q);
        let min0 = b0[0].min(b0[1]).min(b0[2]);
        let t1 = &tris[self.tris[1]];
        let b1 = t1.bary(q);
        let min1 = b1[0].min(b1[1]).min(b1[2]);
        if min0 >= min1 { t0.eval(q, spec) } else { t1.eval(q, spec) }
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

    /// Softly clamps a world-space point inside open boundary half-planes so knots and
    /// frayed rope ends sit cleanly inside stone frames/pillars without poking out.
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
// Deterministic Grid Coordinates & Tattered Bottom Topology (`tow_net1.gf`)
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

/// UV position of grid node `(i, j)` with optional periodic hand-tied organic wobble.
#[inline]
fn node_uv(spec: GridSpec, i: i32, j: i32, organic_jitter: bool) -> Vec2 {
    let base_u = spec.u0 + i as f32 * spec.step_u;
    let base_v = spec.v0 + j as f32 * spec.step_v;
    if !organic_jitter {
        return Vec2::new(base_u, base_v);
    }
    let iu = i.rem_euclid(spec.jitter_period_u);
    let iv = j.rem_euclid(spec.jitter_period_v);
    let ju = (grid_hash(iu, iv, 17) - 0.5) * 0.044 * spec.step_u;
    let jv = (grid_hash(iu, iv, 73) - 0.5) * 0.044 * spec.step_v;
    Vec2::new(base_u + ju, base_v + jv)
}

/// Segment pattern for one grid span `(a -> b)`: full intact span, single frayed
/// dangling stub, or a mid-broken span split into two frayed stubs.
#[derive(Clone, Copy)]
enum SpanPattern {
    Empty,
    Full { extra_sag: f32 },
    /// Stub starting at knot `a` (`t = 0.0`) and terminating frayed at `end_t`.
    StubFromA { end_t: f32 },
    /// Stub starting frayed at `start_t` and anchored at knot `b` (`t = 1.0`).
    StubToB { start_t: f32 },
    /// Broken in the middle: stub `0.0..left_end` + stub `right_start..1.0`.
    BrokenPair { left_end: f32, right_start: f32 },
}

/// Returns whether a cross-lashed knot exists at `(i, j)` for `kind`.
#[inline]
fn has_knot_at(kind: RopeNetKind, i: i32, j: i32) -> bool {
    match kind {
        RopeNetKind::NauticalCargo => true,
        RopeNetKind::KnaarenTattered => {
            let row = j.rem_euclid(8);
            if row <= 6 {
                true
            } else {
                // Row 7 in `tow_net1.gf` retains dangling knotted intersections on cols 1 & 2.
                matches!(i.rem_euclid(4), 1 | 2)
            }
        }
    }
}

/// Exact horizontal span pattern `(i, j) -> (i + 1, j)` matching `tow_net1.gf`
/// (6 intact rows + worn/torn row 6 & frayed stubs on row 7) or full `lum_filet.gf`.
#[inline]
fn horiz_span_pattern(kind: RopeNetKind, i: i32, j: i32) -> SpanPattern {
    match kind {
        RopeNetKind::NauticalCargo => SpanPattern::Full { extra_sag: 0.0 },
        RopeNetKind::KnaarenTattered => {
            let row = j.rem_euclid(8);
            let col = i.rem_euclid(4);
            match row {
                0..=5 => SpanPattern::Full { extra_sag: 0.0 },
                6 => match col {
                    0 => SpanPattern::BrokenPair { left_end: 0.36, right_start: 0.68 },
                    _ => SpanPattern::Full { extra_sag: 0.45 },
                },
                _ => match col {
                    0 => SpanPattern::StubToB { start_t: 0.68 },
                    1 => SpanPattern::BrokenPair { left_end: 0.34, right_start: 0.68 },
                    2 => SpanPattern::StubFromA { end_t: 0.28 },
                    _ => SpanPattern::Empty,
                },
            }
        }
    }
}

/// Exact vertical span pattern `(i, j) -> (i, j + 1)` matching `tow_net1.gf`'s
/// tattered dangling bottom rope tails (`y = 190..250`) or full `lum_filet.gf`.
#[inline]
fn vert_span_pattern(kind: RopeNetKind, i: i32, j: i32) -> SpanPattern {
    match kind {
        RopeNetKind::NauticalCargo => SpanPattern::Full { extra_sag: 0.0 },
        RopeNetKind::KnaarenTattered => {
            let row = j.rem_euclid(8);
            let col = i.rem_euclid(4);
            match row {
                0..=4 => SpanPattern::Full { extra_sag: 0.0 },
                5 => match col {
                    1 => SpanPattern::StubFromA { end_t: 0.58 },
                    _ => SpanPattern::Full { extra_sag: 0.0 },
                },
                6 => match col {
                    0 => SpanPattern::StubFromA { end_t: 0.66 },
                    1 | 2 => SpanPattern::Full { extra_sag: 0.0 },
                    _ => SpanPattern::StubFromA { end_t: 0.34 },
                },
                _ => match col {
                    1 => SpanPattern::StubFromA { end_t: 0.65 },
                    2 => SpanPattern::StubFromA { end_t: 0.26 },
                    _ => SpanPattern::Empty,
                },
            }
        }
    }
}

// =============================================================================
// 4-Sided Smooth-Normal Braided Hemp Rope Tube Builder (with Catenary & Fray)
// =============================================================================

struct RopeRing {
    verts: [Vec3; ROPE_SIDES],
    norms: [Vec3; ROPE_SIDES],
    color: [f32; 4],
    dir: Vec3,
    u_tex: f32,
}

#[derive(Clone, Copy)]
struct TubeOptions {
    /// Gravity catenary droop multiplier (`0.0` for taut vertical, `1.0` for standard horizontal).
    sag_weight: f32,
    /// Number of axial spans along the segment (`1`, `2`, or `3`).
    spans: usize,
    /// True when knot-anchored endpoints strictly inside the face should trim `[0.03, 0.97]`
    /// inside flanking cross-lashed knots (false for continuous multi-cell mega-LOD spans).
    trim_ends: bool,
    /// True if endpoint `a` is an unanchored broken frayed rope tip (tapered + drooped + capped).
    frayed_a: bool,
    /// True if endpoint `b` is an unanchored broken frayed rope tip (tapered + drooped + capped).
    frayed_b: bool,
    /// Deterministic UV phase offset so adjacent ropes don't show identical twist phase.
    u_phase: f32,
}

fn build_rope_ring(
    face: &PlanarFace,
    tris: &[TriSurf],
    spec: GridSpec,
    uv_a: Vec2,
    duv: Vec2,
    t: f32,
    sag_vec: Vec3,
    sag_amp: f32,
    radius_scale: f32,
    boundary_edge: Option<usize>,
    u_tex: f32,
) -> RopeRing {
    let q = uv_a + duv * t;
    let s = face.eval(tris, q, spec);
    let raw_dir = s.tu * duv.x + s.tv * duv.y;
    let dir = raw_dir.normalize_or(s.tu.normalize_or(Vec3::X));
    let ref_a = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
    let side = s.n.cross(dir).normalize_or(ref_a.cross(dir).normalize_or(Vec3::Y));

    // Apply smooth gravity sag offset and clamp softly against open architectural boundaries.
    let center = face.clamp_to_open_boundaries(s.pos + sag_vec * sag_amp);

    // Subtle organic rope diameter undulation along the strand (+4%/-4% hand-spun hemp feel).
    let hand_spun = 1.0 + 0.045 * ((q.x * 19.7 + q.y * 23.3).sin());
    let r = (s.r_rope * radius_scale * hand_spun).max(0.014);

    let mut verts = [Vec3::ZERO; ROPE_SIDES];
    let mut norms = [Vec3::Z; ROPE_SIDES];
    for k in 0..ROPE_SIDES {
        let ang = (k as f32 / ROPE_SIDES as f32) * TAU;
        let (sa, ca) = ang.sin_cos();
        let radial = (side * ca + s.n * sa).normalize_or(s.n);
        let mut p = center + radial * r;

        // Flush architectural miter clamp at open stone-frame/pillar boundary edges.
        if let Some(ei) = boundary_edge {
            let edge = &face.edges[ei];
            if edge.is_boundary {
                let signed = (p - edge.world_p).dot(edge.world_inward);
                if signed < 0.0 {
                    let denom = dir.dot(edge.world_inward);
                    if denom.abs() > 0.22 {
                        let shift = (-signed / denom).clamp(-r * 1.8, r * 1.8);
                        p += dir * shift;
                    }
                    let rem = (p - edge.world_p).dot(edge.world_inward);
                    if rem < 0.0 {
                        p -= edge.world_inward * rem;
                    }
                }
            }
        }
        verts[k] = p;
        norms[k] = radial;
    }

    RopeRing { verts, norms, color: s.color, dir, u_tex }
}

/// Emits a lean 2-triangle quad cap closing a 4-sided rope tube end.
fn emit_rope_cap(
    out: &mut Vec<Vertex>,
    ring: &RopeRing,
    outward_dir: Vec3,
    uv_cap: [f32; 2],
    shade: f32,
) {
    let n = outward_dir.normalize_or(ring.dir);
    let col = [
        ring.color[0] * shade,
        ring.color[1] * shade,
        ring.color[2] * shade,
        1.0,
    ];
    let v0 = make_vertex(ring.verts[0], n, [uv_cap[0] - 0.02, uv_cap[1] - 0.02], col);
    let v1 = make_vertex(ring.verts[1], n, [uv_cap[0] + 0.02, uv_cap[1] - 0.02], col);
    let v2 = make_vertex(ring.verts[2], n, [uv_cap[0] + 0.02, uv_cap[1] + 0.02], col);
    let v3 = make_vertex(ring.verts[3], n, [uv_cap[0] - 0.02, uv_cap[1] + 0.02], col);
    push_quad_oriented(out, v0, v1, v2, v3, n);
}

fn emit_rope_segment(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    spec: GridSpec,
    uv_a: Vec2,
    uv_b: Vec2,
    t_enter: f32,
    t_exit: f32,
    enter_edge: Option<usize>,
    exit_edge: Option<usize>,
    opts: TubeOptions,
) -> bool {
    // Trim knot-anchored endpoints strictly inside the face (`enter_edge.is_none()`) slightly
    // inside the flanking cross-lashed knots (`[0.03, 0.97]`) while keeping polygon boundary
    // clips, shared internal seams, continuous mega-LOD runs, and frayed tips 100% exact.
    let at_knot_a = enter_edge.is_none() && !opts.frayed_a && opts.trim_ends;
    let at_knot_b = exit_edge.is_none() && !opts.frayed_b && opts.trim_ends;
    let ta = if at_knot_a { 0.03 } else { t_enter };
    let tb = if at_knot_b { 0.97 } else { t_exit };
    if tb - ta < 0.025 {
        return false;
    }

    let enter_bnd = (!at_knot_a)
        .then_some(enter_edge)
        .flatten()
        .filter(|&ei| face.edges[ei].is_boundary);
    let exit_bnd = (!at_knot_b)
        .then_some(exit_edge)
        .flatten()
        .filter(|&ei| face.edges[ei].is_boundary);
    let open_fray_a = opts.frayed_a && enter_edge.is_none();
    let open_fray_b = opts.frayed_b && exit_edge.is_none();

    let duv = uv_b - uv_a;
    let mid_s = face.eval(tris, uv_a + duv * ((ta + tb) * 0.5), spec);
    let p_a = face.eval(tris, uv_a + duv * ta, spec).pos;
    let p_b = face.eval(tris, uv_a + duv * tb, spec).pos;
    let world_len = (p_b - p_a).length();
    if world_len < 0.02 {
        return false;
    }

    // Gravity-aligned sag direction perpendicular to the rope axis:
    // - On vertical walls, lies strictly inside the wall plane (zero normal clip/float).
    // - On horizontal canopies/hammocks, droops gently along world `-Z`.
    let rope_dir = (p_b - p_a) / world_len;
    let g_world = -Vec3::Z;
    let g_perp = g_world - rope_dir * g_world.dot(rope_dir);
    let g_mag = g_perp.length();
    let sag_dir = if g_mag > 0.15 { g_perp / g_mag } else { Vec3::ZERO };

    // Keep sag subtler on horizontal canopies (`|n.z| > 0.7`) so bounds stay tight.
    let horiz_surface_damp = if mid_s.n.z.abs() > 0.70 { 0.62 } else { 1.0 };
    let base_sag_max = (mid_s.cell_ref * 0.048 * horiz_surface_damp).min(0.088)
        * opts.sag_weight
        * g_mag.clamp(0.0, 1.0);

    // Choose 2, 3, or 4 rings (`1`, `2`, or `3` spans) cleanly.
    // Mega-LOD (`opts.spans == 1`) keeps frayed stubs to a single ultra-lean tapered span.
    let spans = if open_fray_a || open_fray_b {
        opts.spans.clamp(1, 2)
    } else if base_sag_max < 0.008 || (tb - ta) < 0.45 {
        1
    } else {
        opts.spans.clamp(1, 3)
    };
    let ring_count = spans + 1;

    let mut ts = [0.0f32; 4];
    let mut bnds = [None; 4];
    for idx in 0..ring_count {
        let f = idx as f32 / spans as f32;
        ts[idx] = ta + (tb - ta) * f;
        bnds[idx] = if idx == 0 {
            enter_bnd
        } else if idx + 1 == ring_count {
            exit_bnd
        } else {
            None
        };
    }

    // Build cross-section rings with cumulative world-length UV coordinates (`u_tex`) so the
    // 3-strand helical braid pitch stays 100% uniform on short stubs and long spans alike.
    let mut rings: [Option<RopeRing>; 4] = [None, None, None, None];
    let mut accum_len = 0.0f32;
    let mut prev_pos = p_a;

    for idx in 0..ring_count {
        let t = ts[idx];
        let f_seg = idx as f32 / spans as f32;
        let q = uv_a + duv * t;
        let raw_p = face.eval(tris, q, spec).pos;
        if idx > 0 {
            accum_len += (raw_p - prev_pos).length();
        }
        prev_pos = raw_p;

        // Catenary parabola `4*t*(1-t)` for intact horizontal spans; quadratic tip droop for frayed ends.
        let sag_amp = if open_fray_b {
            let droop_t = f_seg * f_seg;
            droop_t * (mid_s.cell_ref * 0.09).min(0.11) * g_mag
        } else if open_fray_a {
            let droop_t = (1.0 - f_seg) * (1.0 - f_seg);
            droop_t * (mid_s.cell_ref * 0.09).min(0.11) * g_mag
        } else {
            let cat = (4.0 * t * (1.0 - t)).clamp(0.0, 1.0);
            cat * base_sag_max
        };

        // Keep broken frayed dangling ends stubby and fibrous (`0.68×`) rather than needle-sharp spikes.
        let radius_scale = if open_fray_b && idx + 1 == ring_count {
            0.68
        } else if open_fray_b && idx > 0 {
            0.92
        } else if open_fray_a && idx == 0 {
            0.68
        } else if open_fray_a && idx + 1 < ring_count {
            0.92
        } else {
            1.0
        };

        let u_tex = opts.u_phase + accum_len * ROPE_UV_PER_WORLD_UNIT;
        rings[idx] = Some(build_rope_ring(
            face,
            tris,
            spec,
            uv_a,
            duv,
            t,
            sag_dir,
            sag_amp,
            radius_scale,
            bnds[idx],
            u_tex,
        ));
    }

    let [v_rope_lo, v_rope_hi] = spec.rope_v_band;
    let [v_knot_lo, v_knot_hi] = spec.knot_v_band;

    for r in 0..spans {
        let r0 = rings[r].as_ref().unwrap();
        let r1 = rings[r + 1].as_ref().unwrap();

        // Map the final tapered span of a frayed dangling tail into the Splayed Frayed Tip
        // texture zone (`u ∈ [0.54, 0.96]`, `v ∈ knot_v_band`) for authentic split hemp fibers!
        let is_fray_span_b = open_fray_b && r + 1 == spans;
        let is_fray_span_a = open_fray_a && r == 0;
        let (u0, u1, v_lo, v_hi) = if is_fray_span_b {
            (0.54, 0.96, v_knot_lo, v_knot_hi)
        } else if is_fray_span_a {
            (0.96, 0.54, v_knot_lo, v_knot_hi)
        } else {
            (r0.u_tex, r1.u_tex, v_rope_lo, v_rope_hi)
        };

        for k in 0..ROPE_SIDES {
            let kn = (k + 1) % ROPE_SIDES;
            let v_a = v_lo + (k as f32 / ROPE_SIDES as f32) * (v_hi - v_lo);
            let v_b = v_lo + ((k + 1) as f32 / ROPE_SIDES as f32) * (v_hi - v_lo);
            // Subtle knot-entry shadow darkening near t = 0 and t = 1 where rope enters the lashing.
            let ao0 = if r == 0 && at_knot_a { 0.86 } else { 1.0 };
            let ao1 = if r + 1 == spans && at_knot_b { 0.86 } else { 1.0 };
            let c0 = [r0.color[0] * ao0, r0.color[1] * ao0, r0.color[2] * ao0, 1.0];
            let c1 = [r1.color[0] * ao1, r1.color[1] * ao1, r1.color[2] * ao1, 1.0];

            let p00 = make_vertex(r0.verts[k], r0.norms[k], [u0, v_a], c0);
            let p10 = make_vertex(r1.verts[k], r1.norms[k], [u1, v_a], c1);
            let p11 = make_vertex(r1.verts[kn], r1.norms[kn], [u1, v_b], c1);
            let p01 = make_vertex(r0.verts[kn], r0.norms[kn], [u0, v_b], c0);
            let hint = (r0.norms[k] + r0.norms[kn] + r1.norms[k] + r1.norms[kn]).normalize_or(r0.norms[k]);
            push_quad_oriented(out, p00, p10, p11, p01, hint);
        }
    }

    // Close open boundary terminations and dangling frayed tips so every rope is watertight.
    let cap_v = 0.5 * (v_knot_lo + v_knot_hi);
    if enter_bnd.is_some() || open_fray_a {
        let first = rings[0].as_ref().unwrap();
        let cap_u = if open_fray_a { 0.90 } else { 0.25 };
        emit_rope_cap(out, first, -first.dir, [cap_u, cap_v], 0.82);
    }
    if exit_bnd.is_some() || open_fray_b {
        let last = rings[ring_count - 1].as_ref().unwrap();
        let cap_u = if open_fray_b { 0.90 } else { 0.25 };
        emit_rope_cap(out, last, last.dir, [cap_u, cap_v], 0.82);
    }
    true
}

// =============================================================================
// Lean Chunky 3D Cross-Lashed Knot Builders
//   - Hero / Medium LOD: 20-tri chiral beveled square-lashing cushion
//   - Mega-Ring LOD (`Knaar_60`): 8-tri octahedral wrapped cross-knot
// =============================================================================

/// Builds an isotropic tangent frame `(d_maj, d_min)` rotated diagonally (`±38°`)
/// around `s.n` so every knot wraps diagonally across the vertical/horizontal ropes.
#[inline]
fn knot_diagonal_axes(s: &SurfSample, i: i32, j: i32) -> (Vec3, Vec3) {
    let ax_u = s.tu.normalize_or(Vec3::X);
    let mut ax_v = s.n.cross(ax_u).normalize_or(Vec3::Y);
    if ax_v.dot(s.tv) < 0.0 {
        ax_v = -ax_v;
    }
    let parity = if (i + j).rem_euclid(2) == 0 { 1.0f32 } else { -1.0f32 };
    let wobble = (grid_hash(i.rem_euclid(8), j.rem_euclid(8), 311) - 0.5) * 0.22;
    let theta = parity * 0.66 + wobble;
    let (st, ct) = theta.sin_cos();
    let d_maj = (ax_u * ct + ax_v * st).normalize_or(ax_u);
    let d_min = (-ax_u * st + ax_v * ct).normalize_or(ax_v);
    (d_maj, d_min)
}

/// Emits a chunky 20-triangle double-sided chiral cross-lashed knot cushion
/// (`10 tris` front + `10 tris` back, 100% watertight manifold).
fn emit_knot_hero(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    s: &SurfSample,
    spec: GridSpec,
    i: i32,
    j: i32,
) {
    let (d_maj, d_min) = knot_diagonal_axes(s, i, j);
    let n = s.n;

    // Slight per-knot hand-tied bulk variation (0.94..1.08×)
    let size_jit = 0.94 + 0.14 * grid_hash(i.rem_euclid(8), j.rem_euclid(8), 521);
    let r_maj = s.r_rope * 1.82 * size_jit;
    let r_min = s.r_rope * 1.56 * size_jit;
    let h_knot = s.r_rope * 1.56 * size_jit;

    let dirs = [d_maj, d_min, -d_maj, -d_min];
    let rads = [r_maj, r_min, r_maj, r_min];

    let mut eq_pos = [Vec3::ZERO; 4];
    for k in 0..4 {
        eq_pos[k] = face.clamp_to_open_boundaries(s.pos + dirs[k] * rads[k]);
    }

    // Map into Knot Lashing Zone (`u ∈ [0.03, 0.47]`, `v ∈ spec.knot_v_band`)
    let [v_lo, v_hi] = spec.knot_v_band;
    let v_span = v_hi - v_lo;
    let outer_uv = [
        [0.04, v_lo + 0.04 * v_span],
        [0.46, v_lo + 0.04 * v_span],
        [0.46, v_lo + 0.96 * v_span],
        [0.04, v_lo + 0.96 * v_span],
    ];
    let inner_uv = [
        [0.14, v_lo + 0.26 * v_span],
        [0.36, v_lo + 0.26 * v_span],
        [0.36, v_lo + 0.74 * v_span],
        [0.14, v_lo + 0.74 * v_span],
    ];

    // Deep recessed crevice AO around the cinched equatorial waist; proud warm crown on top.
    let c_waist = [s.color[0] * 0.80, s.color[1] * 0.79, s.color[2] * 0.77, 1.0];
    let c_crown = [
        (s.color[0] * 1.04).min(1.25),
        (s.color[1] * 1.03).min(1.25),
        (s.color[2] * 1.01).min(1.25),
        1.0,
    ];

    for side_sign in [1.0f32, -1.0f32] {
        let n_side = n * side_sign;
        // Chiral over-under lashing shift between front and back crowns
        let chiral = d_maj * (side_sign * s.r_rope * 0.14);
        let mut cr_pos = [Vec3::ZERO; 4];
        let mut cr_norm = [Vec3::Z; 4];
        for k in 0..4 {
            let p = s.pos + dirs[k] * (rads[k] * 0.56) + chiral + n_side * h_knot;
            cr_pos[k] = face.clamp_to_open_boundaries(p);
            cr_norm[k] = (dirs[k] * 0.44 + n_side * 0.90).normalize_or(n_side);
        }

        // 4 plump beveled lashing-wrap quads (8 tris)
        for k in 0..4 {
            let kn = (k + 1) % 4;
            let eq_nk = (dirs[k] * 0.92 + n_side * 0.39).normalize_or(dirs[k]);
            let eq_nkn = (dirs[kn] * 0.92 + n_side * 0.39).normalize_or(dirs[kn]);
            let v0 = make_vertex(eq_pos[k], eq_nk, outer_uv[k], c_waist);
            let v1 = make_vertex(eq_pos[kn], eq_nkn, outer_uv[kn], c_waist);
            let v2 = make_vertex(cr_pos[kn], cr_norm[kn], inner_uv[kn], c_crown);
            let v3 = make_vertex(cr_pos[k], cr_norm[k], inner_uv[k], c_crown);
            let hint = (eq_nk + eq_nkn + cr_norm[k] + cr_norm[kn]).normalize_or(n_side);
            push_quad_oriented(out, v0, v1, v2, v3, hint);
        }

        // Raised cross-tuck crown quad (2 tris)
        let f0 = make_vertex(cr_pos[0], cr_norm[0], inner_uv[0], c_crown);
        let f1 = make_vertex(cr_pos[1], cr_norm[1], inner_uv[1], c_crown);
        let f2 = make_vertex(cr_pos[2], cr_norm[2], inner_uv[2], c_crown);
        let f3 = make_vertex(cr_pos[3], cr_norm[3], inner_uv[3], c_crown);
        push_quad_oriented(out, f0, f1, f2, f3, n_side);
    }
}

/// Emits an ultra-lean 8-triangle octahedral cross-lashed knot (`4 tris` front +
/// `4 tris` back) for massive background arena drapes (`> 700` grid cells).
fn emit_knot_mega(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    s: &SurfSample,
    spec: GridSpec,
    i: i32,
    j: i32,
) {
    let (d_maj, d_min) = knot_diagonal_axes(s, i, j);
    let n = s.n;
    let r_maj = s.r_rope * 1.56;
    let r_min = s.r_rope * 1.38;
    let h_knot = s.r_rope * 1.44;

    let dirs = [d_maj, d_min, -d_maj, -d_min];
    let rads = [r_maj, r_min, r_maj, r_min];
    let eq_pos = [0, 1, 2, 3].map(|k| face.clamp_to_open_boundaries(s.pos + dirs[k] * rads[k]));

    let [v_lo, v_hi] = spec.knot_v_band;
    let v_mid = 0.5 * (v_lo + v_hi);
    let outer_uv = [[0.05, v_lo + 0.01], [0.45, v_lo + 0.01], [0.45, v_hi - 0.01], [0.05, v_hi - 0.01]];
    let c_waist = [s.color[0] * 0.82, s.color[1] * 0.81, s.color[2] * 0.79, 1.0];
    let c_apex = [
        (s.color[0] * 1.04).min(1.25),
        (s.color[1] * 1.03).min(1.25),
        (s.color[2] * 1.01).min(1.25),
        1.0,
    ];

    for side_sign in [1.0f32, -1.0f32] {
        let n_side = n * side_sign;
        let apex_p = face.clamp_to_open_boundaries(s.pos + n_side * h_knot);
        let apex_v = make_vertex(apex_p, n_side, [0.25, v_mid], c_apex);
        for k in 0..4 {
            let kn = (k + 1) % 4;
            let nk = (dirs[k] * 0.84 + n_side * 0.54).normalize_or(dirs[k]);
            let nkn = (dirs[kn] * 0.84 + n_side * 0.54).normalize_or(dirs[kn]);
            let va = make_vertex(eq_pos[k], nk, outer_uv[k], c_waist);
            let vb = make_vertex(eq_pos[kn], nkn, outer_uv[kn], c_waist);
            let hint = (nk + nkn + n_side).normalize_or(n_side);
            push_tri_oriented(out, va, vb, apex_v, hint);
        }
    }
}

// =============================================================================
// Top-Level Surface-Conforming 3D Rope Net Mesh Builder
// =============================================================================

/// Generates the full surface-conforming 3D knotted braided hemp rope net mesh
/// for an input triangle list `orig_verts` (e.g. a static `DrawData`'s vertices).
///
/// Automatically handles flat vertical climbing panels (`Tower_40`), curved
/// cylindrical pit drapes (`Knaar_60`), sloped ship shrouds (`Sea_10`),
/// horizontal hammocks (`Wood_19`), stacked back-to-back double-sided cards
/// (`Fact_40`), UV wrap seams, mirrored UVs, and degenerate triangles cleanly.
pub fn build_rope_net_mesh(orig_verts: &[Vertex], kind: RopeNetKind) -> (Vec<Vertex>, RopeNetStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), RopeNetStats::default());
    }
    let spec = kind.grid_spec();

    // 1. Parse valid triangles and collapse coincident back-to-back opposite-facing cards
    //    (e.g. `Fact_40`'s double-sided stacked net sheets) so 3D ropes never double-emit.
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
            RopeNetStats { input_triangles, deduped_backfaces, ..Default::default() },
        );
    }

    // 2. Build spatial edge/vertex tables and compute smooth welded normals & UV tangents.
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

    // 3. Merge adjacent coplanar triangles into convex quads & select lean adaptive LOD tier.
    let faces = build_planar_faces(&tris, &edge_counts);
    let cells_per_uv_tile = (1.0 / (spec.step_u * spec.step_v)).max(1.0);
    let estimated_cells = (total_uv_area * cells_per_uv_tile).round() as usize;
    let mega_lod = estimated_cells > MEGA_LOD_CELL_THRESHOLD;
    let horiz_spans = if mega_lod {
        1
    } else if estimated_cells > MEDIUM_LOD_CELL_THRESHOLD {
        2
    } else {
        3
    };
    let organic_jitter = !mega_lod;

    // 4. Emit surface-conforming 3D braided ropes, frayed dangling ends, and cross-lashed knots.
    let mut out: Vec<Vertex> = Vec::with_capacity((estimated_cells.min(2000) * 140).max(512));
    let mut emitted_knots: HashSet<[i32; 3]> = HashSet::with_capacity(estimated_cells.min(4096));
    let mut rope_segments = 0usize;
    let mut frayed_tips = 0usize;

    let mut emit_pattern = |out: &mut Vec<Vertex>,
                            face: &PlanarFace,
                            uva: Vec2,
                            uvb: Vec2,
                            pat: SpanPattern,
                            base_sag: f32,
                            spans: usize,
                            trim_ends: bool,
                            u_phase: f32| {
        let fray_spans = if mega_lod { 1 } else { 2 };
        let mut emit_sub = |sub_a: Vec2, sub_b: Vec2, sag_w: f32, sp: usize, fa: bool, fb: bool| {
            let lo = sub_a.min(sub_b);
            let hi = sub_a.max(sub_b);
            if hi.x < face.uv_lo.x - 1e-4
                || lo.x > face.uv_hi.x + 1e-4
                || hi.y < face.uv_lo.y - 1e-4
                || lo.y > face.uv_hi.y + 1e-4
            {
                return;
            }
            if let Some((te, tx, ee, ex)) = face.clip_segment(sub_a, sub_b) {
                let opts = TubeOptions {
                    sag_weight: sag_w,
                    spans: sp,
                    trim_ends,
                    frayed_a: fa,
                    frayed_b: fb,
                    u_phase,
                };
                if emit_rope_segment(out, face, &tris, spec, sub_a, sub_b, te, tx, ee, ex, opts) {
                    rope_segments += 1;
                    if fa || fb {
                        frayed_tips += 1;
                    }
                }
            }
        };

        match pat {
            SpanPattern::Empty => {}
            SpanPattern::Full { extra_sag } => {
                emit_sub(uva, uvb, base_sag * (1.0 + extra_sag), spans, false, false);
            }
            SpanPattern::StubFromA { end_t } => {
                let tip = uva.lerp(uvb, end_t);
                emit_sub(uva, tip, 0.0, fray_spans, false, true);
            }
            SpanPattern::StubToB { start_t } => {
                let tip = uva.lerp(uvb, start_t);
                emit_sub(tip, uvb, 0.0, fray_spans, true, false);
            }
            SpanPattern::BrokenPair { left_end, right_start } => {
                emit_sub(uva, uva.lerp(uvb, left_end), 0.0, fray_spans, false, true);
                emit_sub(uva.lerp(uvb, right_start), uvb, 0.0, fray_spans, true, false);
            }
        }
    };

    for face in &faces {
        let i_min = ((face.uv_lo.x - spec.u0) / spec.step_u).floor() as i32 - 1;
        let i_max = ((face.uv_hi.x - spec.u0) / spec.step_u).ceil() as i32 + 1;
        let j_min = ((face.uv_lo.y - spec.v0) / spec.step_v).floor() as i32 - 1;
        let j_max = ((face.uv_hi.y - spec.v0) / spec.step_v).ceil() as i32 + 1;

        // Guard against corrupt/degenerate huge UV coordinates.
        if (i_max - i_min) > 180 || (j_max - j_min) > 180 {
            continue;
        }

        if mega_lod {
            // Mega-Ring LOD (`Knaar_60` 3,020 m² arena pit drape): emit 1 continuous straight
            // 8-tri tube per intact row/column across each face (zero inter-quad gaps!),
            // preserving 100% of tattered bottom tails + compact 8-tri octahedral cross-knots.
            let u_span_lo = face.uv_lo.x - spec.step_u * 0.25;
            let u_span_hi = face.uv_hi.x + spec.step_u * 0.25;
            let v_span_lo = face.uv_lo.y - spec.step_v * 0.25;
            let v_span_hi = face.uv_hi.y + spec.step_v * 0.25;

            for j in j_min..=j_max {
                let row_mod = j.rem_euclid(8);
                if matches!(kind, RopeNetKind::NauticalCargo) || row_mod <= 5 {
                    let v_line = spec.v0 + j as f32 * spec.step_v;
                    if v_line >= face.uv_lo.y - 1e-4 && v_line <= face.uv_hi.y + 1e-4 {
                        let uva = Vec2::new(u_span_lo, v_line);
                        let uvb = Vec2::new(u_span_hi, v_line);
                        let phase = grid_hash(0, j.rem_euclid(16), 901);
                        emit_pattern(&mut out, face, uva, uvb, SpanPattern::Full { extra_sag: 0.0 }, 0.0, 1, false, phase);
                    }
                } else {
                    for i in i_min..i_max {
                        let uva = node_uv(spec, i, j, false);
                        let uvb = node_uv(spec, i + 1, j, false);
                        let pat = horiz_span_pattern(kind, i, j);
                        let phase = grid_hash(i.rem_euclid(8), j.rem_euclid(8), 907);
                        emit_pattern(&mut out, face, uva, uvb, pat, 0.0, 1, true, phase);
                    }
                }
            }

            for i in i_min..=i_max {
                let u_line = spec.u0 + i as f32 * spec.step_u;
                if u_line < face.uv_lo.x - 1e-4 || u_line > face.uv_hi.x + 1e-4 {
                    continue;
                }
                match kind {
                    RopeNetKind::NauticalCargo => {
                        let uva = Vec2::new(u_line, v_span_lo);
                        let uvb = Vec2::new(u_line, v_span_hi);
                        let phase = grid_hash(i.rem_euclid(16), 0, 919);
                        emit_pattern(&mut out, face, uva, uvb, SpanPattern::Full { extra_sag: 0.0 }, 0.0, 1, false, phase);
                    }
                    RopeNetKind::KnaarenTattered => {
                        // Continuous straight tube down to each column's intact bottom row
                        // (`col 1 -> row 5`, `col 0/3 -> row 6`, `col 2 -> row 7`), plus the
                        // remaining broken/dangling frayed tails below.
                        let col = i.rem_euclid(4);
                        let intact_end = match col {
                            1 => 5,
                            2 => 7,
                            _ => 6,
                        };
                        let tile_min = j_min.div_euclid(8);
                        let tile_max = j_max.div_euclid(8);
                        for tile in tile_min..=tile_max {
                            let j_top = tile * 8;
                            let j_bot = tile * 8 + intact_end;
                            let uva = Vec2::new(u_line, spec.v0 + j_top as f32 * spec.step_v);
                            let uvb = Vec2::new(u_line, spec.v0 + j_bot as f32 * spec.step_v);
                            let phase = grid_hash(col, tile, 929);
                            emit_pattern(&mut out, face, uva, uvb, SpanPattern::Full { extra_sag: 0.0 }, 0.0, 1, false, phase);
                            for j in j_bot..=(tile * 8 + 7) {
                                if j < j_min || j >= j_max {
                                    continue;
                                }
                                let va = node_uv(spec, i, j, false);
                                let vb = node_uv(spec, i, j + 1, false);
                                let pat = vert_span_pattern(kind, i, j);
                                let ph = grid_hash(col, j.rem_euclid(8), 937);
                                emit_pattern(&mut out, face, va, vb, pat, 0.0, 1, true, ph);
                            }
                        }
                    }
                }
            }
        } else {
            // Hero & Medium LOD (`Tower_40`, `Sea_10`, `Wood_19`, `Flash_10`, `Swamp_60`, `Fact_40`):
            // per-cell organic braided strands with parabolic gravity sag + frayed bottom tails.
            for j in j_min..=j_max {
                for i in i_min..=i_max {
                    let uva = node_uv(spec, i, j, organic_jitter);

                    // Horizontal strand `(i, j) -> (i + 1, j)`
                    if i < i_max {
                        let uvb = node_uv(spec, i + 1, j, organic_jitter);
                        let pat = horiz_span_pattern(kind, i, j);
                        let phase = grid_hash(i.rem_euclid(8), j.rem_euclid(8), 101);
                        emit_pattern(&mut out, face, uva, uvb, pat, 1.0, horiz_spans, true, phase);
                    }

                    // Vertical strand `(i, j) -> (i, j + 1)`
                    if j < j_max {
                        let uvb = node_uv(spec, i, j + 1, organic_jitter);
                        let pat = vert_span_pattern(kind, i, j);
                        let phase = grid_hash(i.rem_euclid(8), j.rem_euclid(8), 211);
                        emit_pattern(&mut out, face, uva, uvb, pat, 0.0, 1, true, phase);
                    }
                }
            }
        }

        // Emit deduplicated chunky 3D cross-lashed knots at every valid grid intersection.
        for j in j_min..=j_max {
            for i in i_min..=i_max {
                if !has_knot_at(kind, i, j) {
                    continue;
                }
                let q = node_uv(spec, i, j, organic_jitter);
                if q.x < face.uv_lo.x - 1e-4
                    || q.x > face.uv_hi.x + 1e-4
                    || q.y < face.uv_lo.y - 1e-4
                    || q.y > face.uv_hi.y + 1e-4
                    || !face.contains_uv(q, 1e-4)
                {
                    continue;
                }
                let sample = face.eval(&tris, q, spec);
                let kkey = [
                    (sample.pos.x * KNOT_DEDUP_SCALE).round() as i32,
                    (sample.pos.y * KNOT_DEDUP_SCALE).round() as i32,
                    (sample.pos.z * KNOT_DEDUP_SCALE).round() as i32,
                ];
                if emitted_knots.insert(kkey) {
                    if mega_lod {
                        emit_knot_mega(&mut out, face, &sample, spec, i, j);
                    } else {
                        emit_knot_hero(&mut out, face, &sample, spec, i, j);
                    }
                }
            }
        }
    }

    let stats = RopeNetStats {
        input_triangles,
        deduped_backfaces,
        merged_faces: faces.len(),
        knots: emitted_knots.len(),
        rope_segments,
        frayed_tips,
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 4-Band Procedural PBR Braided Hemp Rope Atlas
//   Band 0 [y =   0..128]: Knaaren Dark Hemp — 3-Strand Helical Braided Rope
//   Band 1 [y = 128..256]: Knaaren Dark Hemp — Cross-Lashed Knot (L) + Frayed Tip (R)
//   Band 2 [y = 256..384]: Nautical/Forest Manila Hemp — 3-Strand Helical Braided Rope
//   Band 3 [y = 384..512]: Nautical/Forest Manila Hemp — Cross-Lashed Knot (L) + Frayed Tip (R)
// =============================================================================

#[inline]
fn hash2i(ix: i32, iy: i32, seed: u32) -> f32 {
    grid_hash(ix, iy, seed)
}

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
    let c00 = hash2i(x0, y0, seed);
    let c10 = hash2i(x1, y0, seed);
    let c01 = hash2i(x0, y1, seed);
    let c11 = hash2i(x1, y1, seed);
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
        sum += vnoise_periodic(u * fx as f32, v * fy as f32, fx, fy, seed + oct * 41) * amp;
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

#[derive(Clone, Copy)]
struct HempPalette {
    crevice: [f32; 3],
    dark: [f32; 3],
    mid: [f32; 3],
    ridge: [f32; 3],
    straw_fleck: [f32; 3],
    fray_tip: [f32; 3],
}

const KNAAREN_PALETTE: HempPalette = HempPalette {
    // Rich weathered warm chestnut-umber hemp matching `tower/tow_net1.gf` & `Tower_40`
    crevice: [0.175, 0.115, 0.052],
    dark: [0.340, 0.238, 0.118],
    mid: [0.495, 0.362, 0.192],
    ridge: [0.685, 0.525, 0.295],
    straw_fleck: [0.810, 0.648, 0.388],
    fray_tip: [0.735, 0.568, 0.330],
};

const NAUTICAL_PALETTE: HempPalette = HempPalette {
    // Warm sunlit golden-tan nautical/forest manila hemp matching `lumsea/lum_filet.gf` & `wood_filet.gf`
    crevice: [0.275, 0.195, 0.110],
    dark: [0.510, 0.405, 0.275],
    mid: [0.695, 0.575, 0.415],
    ridge: [0.865, 0.770, 0.610],
    straw_fleck: [0.935, 0.860, 0.720],
    fray_tip: [0.900, 0.820, 0.675],
};

/// Evaluates seamless 3-strand helical braided hemp rope height, albedo, and matte roughness.
fn eval_braided_rope(lu: f32, lv: f32, pal: HempPalette, seed_off: u32) -> (f32, [f32; 3], f32) {
    let macro_var = fbm_periodic(lu, lv, 6, 3, 3, 13 + seed_off);
    let med_var = fbm_periodic(lu, lv, 12, 6, 2, 37 + seed_off);
    // Seamless Z-laid 3-strand helical braid (`6` turns along U, `3` plies around V) with organic wobble.
    let warp = (macro_var - 0.5) * 0.13 + (med_var - 0.5) * 0.045;
    let helix = (6.0 * lu + 3.0 * lv + warp).rem_euclid(1.0);
    let s = (helix - 0.5) * 2.0; // [-1, 1] across each ply
    let dome = (1.0 - s * s).max(0.0).powf(0.72);

    // Coarse individual spun hemp fibers running along each twisted ply (periodically aligned!)
    let along_u = (lu - 2.0 * lv).rem_euclid(1.0);
    let across_v = (2.0 * lu + lv).rem_euclid(1.0);
    let fiber_long = fbm_periodic(along_u, across_v, 6, 36, 3, 67 + seed_off);
    let fiber_micro = fbm_periodic(along_u, across_v, 12, 72, 2, 131 + seed_off);
    let sub_yarn = 0.5 + 0.5 * (TAU * (12.0 * lu - 6.0 * lv + (macro_var - 0.5) * 0.5)).sin();

    let h = 0.54 * dome
        + 0.13 * sub_yarn * (0.30 + 0.70 * dome)
        + 0.21 * fiber_long
        + 0.12 * fiber_micro;

    // Rich fibrous multi-tone hemp albedo + deep shadow-occluded twist grooves
    let groove_ao = 0.36 + 0.64 * smoothstep(0.02, 0.48, dome);
    let fiber_tone = fiber_long * 0.65 + fiber_micro * 0.35;
    let mut col = mix3(pal.dark, pal.mid, smoothstep(0.16, 0.74, fiber_tone));
    col = mix3(col, pal.ridge, smoothstep(0.32, 0.92, dome * 0.65 + fiber_tone * 0.35) * 0.78);
    let fleck = smoothstep(0.68, 0.90, fiber_micro * 0.60 + fiber_long * 0.40) * dome;
    col = mix3(col, pal.straw_fleck, fleck * 0.55);
    col = mix3(pal.crevice, col, smoothstep(0.0, 0.30, dome));
    let weather = 0.86 + 0.24 * macro_var;
    for c in &mut col {
        *c = (*c * groove_ao * weather).clamp(0.03, 0.96);
    }

    // Pure matte natural plant-fiber hemp roughness (`0.84–0.96`), ZERO plastic sheen!
    let roughness = (0.948 - 0.082 * dome - 0.018 * fiber_tone + 0.020 * (1.0 - fiber_micro))
        .clamp(0.84, 0.96);
    (h, col, roughness)
}

/// Evaluates 3-turn cross-lashed knot binding (left half `lu < 0.5`) and splayed
/// frayed hemp rope-end fibers (right half `lu >= 0.5`).
fn eval_knot_and_fray(lu: f32, lv: f32, pal: HempPalette, seed_off: u32) -> (f32, [f32; 3], f32) {
    if lu < 0.5 {
        // Left zone: 3 plump parallel braided rope turns crossing OVER 3 perpendicular turns.
        let ku = lu * 2.0; // [0, 1]
        let cx = ku - 0.5;
        let cy = lv - 0.5;
        let r = cx.hypot(cy);
        let macro_var = fbm_periodic(ku, lv, 6, 6, 3, 211 + seed_off);

        let uo = (cx + cy) * 0.7071;
        let vo = (cx - cy) * 0.7071;
        let wob = (macro_var - 0.5) * 0.035;
        let over_mask = 1.0 - smoothstep(0.21, 0.27, (vo + wob).abs());

        let turn_over = ((vo * 6.0 + 0.5 + wob * 4.0).rem_euclid(1.0) - 0.5) * 2.0;
        let dome_over = (1.0 - turn_over * turn_over).max(0.0).powf(0.70);
        let twist_over = 0.5 + 0.5 * (TAU * (uo * 7.5 + vo * 5.0 + wob * 6.0)).sin();
        let fib_over = fbm_periodic(
            (uo + 1.0).rem_euclid(1.0),
            (vo * 4.0 + 4.0).rem_euclid(1.0),
            8,
            32,
            2,
            263 + seed_off,
        );

        let turn_under = ((uo * 6.0 + 0.5 - wob * 4.0).rem_euclid(1.0) - 0.5) * 2.0;
        let dome_under = (1.0 - turn_under * turn_under).max(0.0).powf(0.70);
        let twist_under = 0.5 + 0.5 * (TAU * (vo * 7.5 - uo * 5.0 - wob * 6.0)).sin();
        let fib_under = fbm_periodic(
            (vo + 1.0).rem_euclid(1.0),
            (uo * 4.0 + 4.0).rem_euclid(1.0),
            8,
            32,
            2,
            293 + seed_off,
        );

        let h_over = 0.16 + 0.52 * dome_over + 0.16 * twist_over * (0.30 + 0.70 * dome_over) + 0.16 * fib_over;
        let h_under = 0.48 * dome_under + 0.14 * twist_under * (0.30 + 0.70 * dome_under) + 0.16 * fib_under;
        let band_dome = dome_under * (1.0 - over_mask) + dome_over * over_mask;
        let fib = fib_under * (1.0 - over_mask) + fib_over * over_mask;

        // Deep cinched fold shadow where the over-lashing crosses over the under-lashing
        let tuck = (1.0 - smoothstep(0.015, 0.065, ((vo + wob).abs() - 0.245).abs())) * 0.36;
        let skirt_ao = 1.0 - 0.42 * smoothstep(0.34, 0.58, r);
        let h = h_under * (1.0 - over_mask) + h_over * over_mask - tuck;

        let mut col = mix3(pal.dark, pal.mid, smoothstep(0.14, 0.72, fib * 0.50 + band_dome * 0.50));
        col = mix3(col, pal.ridge, smoothstep(0.40, 0.94, band_dome * 0.65 + fib * 0.35) * (0.62 + 0.38 * over_mask));
        col = mix3(col, pal.straw_fleck, smoothstep(0.70, 0.92, fib) * band_dome * 0.42);
        col = mix3(pal.crevice, col, smoothstep(0.02, 0.32, band_dome));
        let ao = (1.0 - tuck * 0.85) * skirt_ao * (0.48 + 0.52 * smoothstep(0.02, 0.45, band_dome));
        for c in &mut col {
            *c = (*c * ao).clamp(0.025, 0.95);
        }

        let roughness = (0.955 - 0.072 * band_dome + 0.020 * tuck).clamp(0.85, 0.96);
        (h, col, roughness)
    } else {
        // Right zone: Unravelling splayed longitudinal hemp fibers toward frayed tip (`fu -> 1`)
        let fu = (lu - 0.5) * 2.0; // [0, 1]
        let coarse = fbm_periodic(fu, lv, 4, 24, 3, 331 + seed_off);
        let fine = fbm_periodic(fu, lv, 8, 64, 2, 373 + seed_off);
        let splay = ((lv * 14.0 + (coarse - 0.5) * (0.4 + 1.6 * fu)).rem_euclid(1.0) - 0.5) * 2.0;
        let fiber_rib = (1.0 - splay * splay).max(0.0).powf(0.72);
        let twist_fade = (1.0 - smoothstep(0.0, 0.75, fu)) * (0.5 + 0.5 * (TAU * (4.0 * fu + 3.0 * lv)).sin());

        let h = 0.42 * fiber_rib + 0.20 * twist_fade + 0.24 * coarse + 0.14 * fine;

        let mut col = mix3(pal.dark, pal.mid, smoothstep(0.15, 0.75, fiber_rib * 0.55 + fine * 0.45));
        col = mix3(col, pal.fray_tip, smoothstep(0.18, 0.95, fu) * (0.48 + 0.52 * fiber_rib));
        col = mix3(pal.crevice, col, smoothstep(0.0, 0.28, fiber_rib));
        let tip_ao = 0.62 + 0.38 * smoothstep(0.05, 0.65, fiber_rib);
        for c in &mut col {
            *c = (*c * tip_ao).clamp(0.03, 0.96);
        }

        let roughness = (0.96 - 0.04 * fiber_rib).clamp(0.88, 0.96);
        (h, col, roughness)
    }
}

/// Synthesizes the 512×512 pure-Rust 4-band PBR albedo and tangent-space
/// normal + metallic + roughness maps for 3D braided hemp rope nets.
pub fn build_rope_net_pbr_textures() -> RopeNetPbrTextures {
    let size = ROPE_NET_ATLAS_SIZE as usize;
    let band_h = size / 4; // 128 px per band

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * band_h];
    let mut roughs = vec![0.0f32; size * band_h];

    for band in 0..4usize {
        let y0 = band * band_h;
        let is_rope_band = (band & 1) == 0;
        let pal = if band < 2 { KNAAREN_PALETTE } else { NAUTICAL_PALETTE };
        let seed_off = (band as u32) * 97;

        // Pass 1: evaluate height, albedo, and matte fibrous roughness across the band.
        // For seamless rope bands (0 & 2), map `y_band ∈ [6..band_h-6]` periodically across
        // `[0, 1)` with wrapped 6px bleed margins so bilinear & mipmap sampling never leak!
        let pad = 6.0f32;
        let inner_h = band_h as f32 - 2.0 * pad;
        for y in 0..band_h {
            let lv = if is_rope_band {
                ((y as f32 + 0.5 - pad) / inner_h).rem_euclid(1.0)
            } else {
                ((y as f32 + 0.5 - pad) / inner_h).clamp(0.0, 1.0)
            };
            for x in 0..size {
                let lu = (x as f32 + 0.5) / size as f32;
                let (h, col, rgh) = if is_rope_band {
                    eval_braided_rope(lu, lv, pal, seed_off)
                } else {
                    eval_knot_and_fray(lu, lv, pal, seed_off)
                };
                let li = y * size + x;
                heights[li] = h;
                roughs[li] = rgh;

                let gi = ((y0 + y) * size + x) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive (`PbrCharacter` baked mode)
            }
        }

        // Pass 2: crisp Sobel tangent-space normals (`nx = -dH/du`, `ny = -dH/dv`,
        // DirectX `-Y` matching `level.wgsl::shade_pbr_character`).
        let strength = if is_rope_band { 6.2 } else { 5.4 };
        for y in 0..band_h {
            let ym = if y == 0 { 0 } else { y - 1 };
            let yp = if y + 1 == band_h { band_h - 1 } else { y + 1 };
            for x in 0..size {
                let xm = if x == 0 { if is_rope_band { size - 1 } else { 0 } } else { x - 1 };
                let xp = if x + 1 == size { if is_rope_band { 0 } else { size - 1 } } else { x + 1 };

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
                pbr[gi + 2] = 0; // metallic = 0.0 (natural organic hemp fiber)
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    RopeNetPbrTextures {
        albedo_emissive: Image {
            width: ROPE_NET_ATLAS_SIZE,
            height: ROPE_NET_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: ROPE_NET_ATLAS_SIZE,
            height: ROPE_NET_ATLAS_SIZE,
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
            color: [1.04, 1.04, 0.94, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize().into(),
        }
    }

    /// Exact single vertical climbing panel matching `Tower_40` `tower/tow_net1.tga`
    /// (`5.24 × 12.53` world units, `u ∈ [0.001, 1.0]`, `v ∈ [0.0, 0.999]`).
    fn build_synthetic_tower40_net() -> Vec<Vertex> {
        let p00 = Vec3::new(1570.67, -86.98, 0.23);
        let p01 = Vec3::new(1570.67, -86.98, -12.30);
        let p11 = Vec3::new(1565.43, -86.99, -12.30);
        let p10 = Vec3::new(1565.43, -86.99, 0.23);
        let n = Vec3::Y;
        vec![
            mk_vert(p00, [0.001, 0.0], n),
            mk_vert(p01, [0.001, 0.999], n),
            mk_vert(p11, [0.999, 0.999], n),
            mk_vert(p11, [0.999, 0.999], n),
            mk_vert(p10, [1.0, 0.001], n),
            mk_vert(p00, [0.001, 0.0], n),
        ]
    }

    /// Curved multi-quad cylindrical pit drape similar to `Knaar_60` (`knagrott/kna_cord1.gf`).
    fn build_synthetic_curved_pit_net(segs: usize) -> Vec<Vertex> {
        let radius = 24.0f32;
        let height = 7.6f32;
        let mut verts = Vec::with_capacity(segs * 6);
        for s in 0..segs {
            let a0 = (s as f32 / segs as f32) * TAU;
            let a1 = ((s + 1) as f32 / segs as f32) * TAU;
            let n0 = Vec3::new(-a0.cos(), -a0.sin(), 0.0);
            let n1 = Vec3::new(-a1.cos(), -a1.sin(), 0.0);
            let p00 = Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.0);
            let p10 = Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.0);
            let p11 = Vec3::new(a1.cos() * radius, a1.sin() * radius, -height);
            let p01 = Vec3::new(a0.cos() * radius, a0.sin() * radius, -height);
            verts.push(mk_vert(p00, [0.0, 0.0], n0));
            verts.push(mk_vert(p01, [0.0, 1.0], n0));
            verts.push(mk_vert(p11, [3.0, 1.0], n1));
            verts.push(mk_vert(p00, [0.0, 0.0], n0));
            verts.push(mk_vert(p11, [3.0, 1.0], n1));
            verts.push(mk_vert(p10, [3.0, 0.0], n1));
        }
        verts
    }

    fn assert_valid_rope_mesh(mesh: &[Vertex], src_lo: Vec3, src_hi: Vec3, pad: f32) {
        assert!(!mesh.is_empty());
        assert_eq!(mesh.len() % 3, 0);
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
    fn texture_matcher_identifies_all_climbable_rope_nets_and_rejects_others() {
        assert_eq!(rope_net_kind("tower/tow_net1.gf"), Some(RopeNetKind::KnaarenTattered));
        assert_eq!(rope_net_kind("TOWER\\TOW_NET1.TGA"), Some(RopeNetKind::KnaarenTattered));
        assert_eq!(rope_net_kind("knagrott/kna_cord1.gf"), Some(RopeNetKind::KnaarenTattered));
        assert_eq!(rope_net_kind("textures/knagrott/kna_cord1.tga"), Some(RopeNetKind::KnaarenTattered));
        assert_eq!(rope_net_kind("lumsea/lum_filet.gf"), Some(RopeNetKind::NauticalCargo));
        assert_eq!(rope_net_kind("LUMSEA\\LUM_FILET.TGA"), Some(RopeNetKind::NauticalCargo));
        assert_eq!(rope_net_kind("wood/wood_filet.gf"), Some(RopeNetKind::NauticalCargo));
        assert!(is_rope_net_texture("tower/tow_net1.gf"));
        assert!(is_rope_net_texture("wood/wood_filet.gf"));

        // Non-rope grates, walls, cobwebs, and opaque "net" French wall names must NOT match.
        assert!(!is_rope_net_texture("tower/tow_grid2.gf"));
        assert!(!is_rope_net_texture("tower/tow_grid.gf"));
        assert!(!is_rope_net_texture("tower/tow_wall01_40.gf"));
        assert!(!is_rope_net_texture("lande/lan_stone30net.gf"));
        assert!(!is_rope_net_texture("lande/lan_pannaux30net.gf"));
        assert!(!is_rope_net_texture("templeptz/ptz_grid.gf"));
        assert!(!is_rope_net_texture("maraisbego/mar_grid1.gf"));
        assert!(!is_rope_net_texture("wood/wood_rope01.gf"));
        assert!(!is_rope_net_texture("factory/fac_rope.gf"));
        assert!(!is_rope_net_texture("maraisbego/raz_web1.gf"));
    }

    #[test]
    fn tower40_climbing_net_is_valid_lean_and_includes_tattered_bottom() {
        let src = build_synthetic_tower40_net();
        let (src_lo, src_hi) = src.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );

        let (mesh, stats) = build_rope_net_mesh(&src, RopeNetKind::KnaarenTattered);
        assert_eq!(stats.input_triangles, 2);
        assert_eq!(stats.merged_faces, 1);
        assert!(
            (26..=34).contains(&stats.knots),
            "expected ~30 knots (4x7 + 2 dangling row-7 knots), got {}",
            stats.knots
        );
        assert!(stats.frayed_tips >= 5, "expected authentic frayed bottom tails, got {}", stats.frayed_tips);
        assert!(
            (1_000..=3_000).contains(&stats.output_triangles),
            "expected ultra-lean ~1.4k-2.2k tris for Tower_40 climbing net, got {}",
            stats.output_triangles
        );
        assert_valid_rope_mesh(&mesh, src_lo, src_hi, 0.22);
    }

    #[test]
    fn back_to_back_stacked_cards_are_deduplicated_and_stay_lean() {
        // Mirrors `Fact_40`'s double-sided stacked cargo-net canopy (`16 × 8` UV cells).
        let p00 = Vec3::new(0.0, 0.0, 20.0);
        let p10 = Vec3::new(12.0, 0.0, 20.0);
        let p11 = Vec3::new(12.0, 6.0, 20.0);
        let p01 = Vec3::new(0.0, 6.0, 20.0);
        let off = Vec3::new(0.0, 0.0, -0.05);
        let src = vec![
            // Front (+Z)
            mk_vert(p00, [0.0, 0.0], Vec3::Z),
            mk_vert(p10, [16.0, 0.0], Vec3::Z),
            mk_vert(p11, [16.0, 8.0], Vec3::Z),
            mk_vert(p00, [0.0, 0.0], Vec3::Z),
            mk_vert(p11, [16.0, 8.0], Vec3::Z),
            mk_vert(p01, [0.0, 8.0], Vec3::Z),
            // Coincident reversed back-face (-Z, offset 5cm)
            mk_vert(p00 + off, [0.0, 0.0], -Vec3::Z),
            mk_vert(p11 + off, [16.0, 8.0], -Vec3::Z),
            mk_vert(p10 + off, [16.0, 0.0], -Vec3::Z),
            mk_vert(p00 + off, [0.0, 0.0], -Vec3::Z),
            mk_vert(p01 + off, [0.0, 8.0], -Vec3::Z),
            mk_vert(p11 + off, [16.0, 8.0], -Vec3::Z),
        ];

        let (mesh, stats) = build_rope_net_mesh(&src, RopeNetKind::NauticalCargo);
        assert_eq!(stats.deduped_backfaces, 2, "must collapse coincident reversed back-faces");
        assert_eq!(stats.merged_faces, 1);
        assert!(
            (110..=150).contains(&stats.knots),
            "expected ~128 knots on 16x8 grid, got {}",
            stats.knots
        );
        assert!(
            stats.output_triangles < 9_000,
            "expected lean triangle count on deduplicated canopy, got {}",
            stats.output_triangles
        );
        assert_valid_rope_mesh(&mesh, Vec3::new(0.0, 0.0, 19.9), Vec3::new(12.0, 6.0, 20.1), 0.25);
    }

    #[test]
    fn curved_mega_arena_drape_switches_to_lean_continuous_lod() {
        let src = build_synthetic_curved_pit_net(16);
        let (src_lo, src_hi) = src.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(Vec3::from(v.position)), hi.max(Vec3::from(v.position))),
        );

        let (mesh, stats) = build_rope_net_mesh(&src, RopeNetKind::KnaarenTattered);
        assert_eq!(stats.merged_faces, 16);
        assert!(stats.knots > 1_000);
        assert!(
            stats.output_triangles < 24_000,
            "expected mega-LOD curved pit drape to stay ultra-lean, got {}",
            stats.output_triangles
        );
        assert_valid_rope_mesh(&mesh, src_lo, src_hi, 0.25);
    }

    #[test]
    fn pbr_atlas_is_matte_natural_hemp_with_valid_unit_normals_and_full_mips() {
        let tex = build_rope_net_pbr_textures();
        assert_eq!(tex.albedo_emissive.width, ROPE_NET_ATLAS_SIZE);
        assert_eq!(tex.albedo_emissive.height, ROPE_NET_ATLAS_SIZE);
        let px_count = (ROPE_NET_ATLAS_SIZE * ROPE_NET_ATLAS_SIZE) as usize;
        assert_eq!(tex.albedo_emissive.rgba.len(), px_count * 4);
        assert_eq!(tex.normal_metallic_roughness.rgba.len(), px_count * 4);

        let td0 = TextureData::from_images(vec![tex.albedo_emissive.clone()]).expect("albedo mip chain");
        let td1 = TextureData::from_images(vec![tex.normal_metallic_roughness.clone()]).expect("pbr mip chain");
        assert_eq!(td0.mips.len(), 10); // 512 -> 1
        assert_eq!(td1.mips.len(), 10);

        let mut tilted = 0usize;
        let mut max_xy2 = 0.0f32;
        for (a, p) in tex
            .albedo_emissive
            .rgba
            .chunks_exact(4)
            .zip(tex.normal_metallic_roughness.rgba.chunks_exact(4))
        {
            assert_eq!(a[3], 0, "rope albedo alpha (emissive mask) must be 0");
            assert_eq!(p[2], 0, "natural hemp rope must have zero metallic sheen");
            assert!(
                p[3] >= 212 && p[3] <= 246,
                "hemp roughness byte must stay strictly matte (0.83–0.96), got {}",
                p[3]
            );
            let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
            let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
            let xy2 = nx * nx + ny * ny;
            if xy2 > max_xy2 {
                max_xy2 = xy2;
            }
            assert!(xy2 < 0.995, "tangent-space normal xy must leave positive nz: xy2={xy2}");
            if (p[0] as i32 - 128).abs() > 12 || (p[1] as i32 - 128).abs() > 12 {
                tilted += 1;
            }
        }
        assert!(tilted > 70_000, "expected crisp braided-strand normal relief, got {tilted}");
        assert!(max_xy2 > 0.22, "expected bold helical groove slopes, got max_xy2={max_xy2}");
    }
}
