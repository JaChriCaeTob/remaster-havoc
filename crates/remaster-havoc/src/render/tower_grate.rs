//! Surface-conforming 3D forged Knaaren Tower lattice grate replacement for
//! `tower/tow_grid2.gf` (`Tower_40` spiral climb barriers & arena archway screens)
//! and `tower/tow_grid.gf` (`Tower_10` perimeter walls & `Tower_20` curved bridge
//! railings / horizontal floor grates).
//!
//! Replaces Ubisoft's flat 2D alpha-cutout PNG grate with genuine watertight 3D
//! metalwork in Modern + Updated Models mode while keeping Classic 2003 (`F1`)
//! and Original Models (`M`) geometry 100% untouched:
//! - **Exact UV-to-3D surface conforming**: builds welded smooth normals and
//!   UV-consistent smooth surface tangents across curved cylindrical shafts,
//!   sheared helical spiral ramps, UV wrap seams (`u = 0 <-> 2`), and mirrored
//!   quads, merging coplanar quad pairs to avoid redundant diagonal bar splits
//!   and clipping cleanly to open pillar/curb boundaries with flush miter caps.
//! - **Authentic Rayman 3 Knaaren Tower silhouette (8 staggered junctions per UV tile)**:
//!   - Lean 6-sided hexagonal forged wrought-iron/bronze diagonal bars with
//!     hand-hammered pinched waists and flared gusset shoulders entering every collar.
//!   - Double-sided sharply beveled asymmetric bronze diamond/trapezoid collar plates
//!     with crisp 40° chamfers catching golden highlights from both sides.
//!   - Raised 6-sided smooth hemispherical hammered brass/bone central rivet studs
//!     on both faces with the signature cross-peened dimple baked in PBR normals.
//!   - Signature Knaaren curled forged-iron scroll-hook barbs jutting off each
//!     junction (deterministic per tile slot so seams wrap 100% seamlessly).
//! - **Pure-Rust 512×512 4-quadrant MaterialCraft-style PBR atlas**:
//!   weathered hammered iron-bronze bars, beveled dark bronze collar plates with
//!   recessed rivet socket AO, warm pale gilded-brass/ivory cross-peened rivet domes,
//!   and blackened wrought-iron scroll hooks with worn bronze edge highlights.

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

/// Resolution of the shared procedural 4-quadrant PBR atlas (albedo + normal/M/R).
pub const TOWER_GRATE_ATLAS_SIZE: u32 = 512;

const GRATE_ALBEDO_TEX_PATH: &str = "procedural/tower_grate_albedo.gf";
const GRATE_PBR_TEX_PATH: &str = "procedural/tower_grate_pbr.gf";

/// Spatial vertex welding scale (`0.01` world units, matching `static_geo.rs`).
const WELD_SCALE: f32 = 100.0;

/// Quantization scale for junction deduplication across internal shared edges (`0.05` world units).
const JUNCTION_DEDUP_SCALE: f32 = 20.0;

/// Smooth crease threshold for welding curved cylindrical barriers (`cos(70°) ≈ 0.342`).
const SMOOTH_NORMAL_COS: f32 = 0.342;

/// Hexagonal forged diagonal bar profile sides.
const BAR_SIDES: usize = 6;

/// Smooth hemispherical central rivet dome radial segments (silky round even at macro range).
const RIVET_SIDES: usize = 8;

/// Returns `true` when `path` is one of the Knaaren Tower forged diamond-lattice
/// grate textures (`tower/tow_grid2.gf` in `Tower_40` or `tower/tow_grid.gf` in
/// `Tower_10` / `Tower_20`). Deliberately excludes `tower/tow_net1.gf` (rope cargo
/// net) and `templeptz/ptz_grid*.gf` (Teensie temple square grids).
pub fn is_tower_grate_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let stripped = norm.rsplit_once("/tower/").map(|(_, tail)| tail).or_else(|| norm.strip_prefix("tower/"));
    matches!(
        stripped,
        Some("tow_grid2.gf" | "tow_grid2.tga" | "tow_grid.gf" | "tow_grid.tga")
    )
}

/// Statistics produced by [`build_tower_grate_mesh`] for diagnostics and testing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TowerGrateStats {
    pub input_triangles: usize,
    pub merged_faces: usize,
    pub junctions: usize,
    pub bar_segments: usize,
    pub output_triangles: usize,
}

/// Pure-Rust generated PBR textures for the 3D Knaaren Tower forged grate:
/// - `albedo_emissive`: `RGB = albedo`, `A = 0` (non-emissive opaque `PbrCharacter`)
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y`
///   matching `level.wgsl::shade_pbr_character`), `B = metallic`, `A = roughness`
#[derive(Clone)]
pub struct TowerGratePbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

struct BakedGrateTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_grate_textures() -> &'static BakedGrateTextures {
    static CACHE: OnceLock<BakedGrateTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = build_tower_grate_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("tower grate procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("tower grate procedural normal/metallic/roughness atlas");
        BakedGrateTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the shared 512×512 PBR material slot for the 3D Tower
/// forged grate in `scene`, sharing the two GPU texture slots across all sectors
/// while respecting each draw's `sector_fog` override.
pub(super) fn get_or_register_tower_grate_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == GRATE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == GRATE_ALBEDO_TEX_PATH) {
        slot
    } else {
        let baked = baked_grate_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: GRATE_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: TOWER_GRATE_ATLAS_SIZE,
                height: TOWER_GRATE_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene.textures.iter().position(|t| t.path == GRATE_PBR_TEX_PATH) {
        slot
    } else {
        let baked = baked_grate_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: GRATE_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: TOWER_GRATE_ATLAS_SIZE,
                height: TOWER_GRATE_ATLAS_SIZE,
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
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.25,
            normal_strength: 1.25,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    mat_slot
}

/// Generates a surface-conforming 3D forged Knaaren Tower lattice mesh for the
/// static draw `orig_range`, appends its vertices to `scene.vertices`, registers
/// (or reuses) the shared 512×512 PBR material, and returns
/// `Some((modern_vertex_range, modern_material_slot))`.
///
/// Leaves `scene.vertices[orig_range]` 100% untouched so Classic 2003 (`F1`) and
/// Original Models (`M`) render the original 2D grate cleanly.
pub(super) fn append_tower_grate_modern_geometry(
    scene: &mut LevelSceneData,
    orig_range: Range<u32>,
    sector_fog: SectorFogOverride,
) -> Option<(Range<u32>, usize)> {
    let start = orig_range.start as usize;
    let end = orig_range.end as usize;
    if end <= start + 2 || end > scene.vertices.len() {
        return None;
    }
    let (generated, _stats) = build_tower_grate_mesh(&scene.vertices[start..end]);
    if generated.is_empty() {
        return None;
    }
    let mat_slot = get_or_register_tower_grate_material(scene, sector_fog);
    let mod_start = scene.vertices.len() as u32;
    scene.vertices.extend_from_slice(&generated);
    let mod_end = scene.vertices.len() as u32;
    Some((mod_start..mod_end, mat_slot))
}

// =============================================================================
// Exact 8-Node Periodic Knaaren Lattice Spec (Matched 1:1 to `tow_grid2.gf`)
// =============================================================================

/// Per-tile-slot organic hand-forged variation matching the 8 junctions in
/// `tower/tow_grid2.gf` and `tower/tow_grid.gf` (periodic on `(i % 4, j % 4)` so
/// integer UV wrap seams align 100% seamlessly!).
#[derive(Clone, Copy)]
struct JunctionSpec {
    /// Subtle organic UV offset `(du, dv)` from the ideal 0.25 staggered grid.
    jitter: [f32; 2],
    /// Hand-cut diamond plate rotation angle in UV space (radians).
    plate_tilt: f32,
    /// Asymmetric trapezoid corner scale multipliers `[NW, NE, SE, SW]`.
    corner_scale: [f32; 4],
    /// Direction of the signature curled Knaaren scroll-hook barb in UV space.
    hook_dir: [f32; 2],
    /// Curl direction (`+1.0` or `-1.0`) for the scroll-hook claw tip.
    hook_curl: f32,
}

/// Maps integer checkerboard lattice coordinate `(i, j)` (`(i + j) % 2 == 0`) to
/// its deterministic tile-local slot `0..8`.
#[inline]
fn junction_slot(i: i32, j: i32) -> usize {
    let im = i.rem_euclid(4) as usize;
    let jm = j.rem_euclid(4) as usize;
    // Valid checkerboard pairs: (0,0),(2,0),(1,1),(3,1),(0,2),(2,2),(1,3),(3,3)
    jm * 2 + (im / 2)
}

const JUNCTION_SPECS: [JunctionSpec; 8] = [
    // (0, 0) ~ (0.19, 0.035)
    JunctionSpec {
        jitter: [-0.015, 0.005],
        plate_tilt: -0.11,
        corner_scale: [1.04, 0.96, 1.02, 0.98],
        hook_dir: [-0.95, 0.28],
        hook_curl: 1.0,
    },
    // (2, 0) ~ (0.69, 0.027)
    JunctionSpec {
        jitter: [-0.012, -0.003],
        plate_tilt: 0.14,
        corner_scale: [0.97, 1.05, 0.96, 1.03],
        hook_dir: [0.92, -0.32],
        hook_curl: -1.0,
    },
    // (1, 1) ~ (0.457, 0.273)
    JunctionSpec {
        jitter: [0.003, -0.006],
        plate_tilt: 0.09,
        corner_scale: [1.02, 1.04, 0.97, 0.98],
        hook_dir: [0.96, 0.22],
        hook_curl: 1.0,
    },
    // (3, 1) ~ (0.973, 0.293)
    JunctionSpec {
        jitter: [0.014, 0.011],
        plate_tilt: -0.14,
        corner_scale: [0.98, 1.03, 1.04, 0.96],
        hook_dir: [-0.93, 0.30],
        hook_curl: -1.0,
    },
    // (0, 2) ~ (0.223, 0.496)
    JunctionSpec {
        jitter: [0.013, -0.016],
        plate_tilt: 0.17,
        corner_scale: [1.05, 0.95, 1.02, 0.99],
        hook_dir: [0.18, -0.96],
        hook_curl: 1.0,
    },
    // (2, 2) ~ (0.684, 0.547)
    JunctionSpec {
        jitter: [-0.015, 0.013],
        plate_tilt: -0.18,
        corner_scale: [0.96, 1.04, 0.98, 1.04],
        hook_dir: [-0.82, 0.54],
        hook_curl: -1.0,
    },
    // (1, 3) ~ (0.469, 0.777)
    JunctionSpec {
        jitter: [0.011, -0.003],
        plate_tilt: -0.09,
        corner_scale: [0.99, 0.97, 1.05, 1.01],
        hook_dir: [0.91, 0.36],
        hook_curl: 1.0,
    },
    // (3, 3) ~ (0.965, 0.775)
    JunctionSpec {
        jitter: [0.009, -0.005],
        plate_tilt: 0.13,
        corner_scale: [1.03, 1.01, 0.96, 1.02],
        hook_dir: [-0.88, -0.44],
        hook_curl: -1.0,
    },
];

/// Exact UV position of checkerboard lattice junction `(i, j)` (`(i + j) % 2 == 0`).
#[inline]
fn node_uv(i: i32, j: i32) -> Vec2 {
    let spec = JUNCTION_SPECS[junction_slot(i, j)];
    Vec2::new(
        0.205 + 0.25 * i as f32 + spec.jitter[0],
        0.030 + 0.25 * j as f32 + spec.jitter[1],
    )
}

// =============================================================================
// Surface Parameterization, Smooth Welding & Coplanar Quad Merging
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
        // Project interpolated smooth tangents into the smooth tangent plane perpendicular to `n`.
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
            color[c] = v.clamp(0.40, 1.25);
        }
        color[3] = 1.0;
        let uv_scale = tu.cross(tv).length().sqrt().clamp(1.2, 18.0);
        // Cap physical out-of-plane relief thickness on huge stretched perimeter walls (`Tower_10`)
        // so bars & plates remain realistic forged iron (~15-35 cm thick) and stay tightly bounded.
        let depth_scale = uv_scale.min(7.2);
        SurfSample { pos, n, tu, tv, color, uv_scale, depth_scale }
    }
}

#[derive(Clone, Copy)]
struct SurfSample {
    pos: Vec3,
    n: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
    uv_scale: f32,
    depth_scale: f32,
}

#[derive(Clone, Copy)]
struct ClipEdge {
    uv_a: Vec2,
    /// Unit inward normal in 2D UV space (`(q - uv_a).dot(uv_inward) >= 0` is inside).
    uv_inward: Vec2,
    /// True if this polygon edge is an open mesh boundary (pillar / curb / wall edge).
    is_boundary: bool,
    /// World-space point & inward half-plane normal for flush boundary miter clamping.
    world_p: Vec3,
    world_inward: Vec3,
}

/// A planar convex 3-gon or merged coplanar 4-gon in UV space backed by 1 or 2
/// underlying `TriSurf` triangles for exact smooth-normal interpolation.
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
    /// Returns `(t_enter, t_exit, enter_edge_idx, exit_edge_idx)`.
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
                // Entering half-space as t increases
                if t > t0 {
                    t0 = t;
                    enter_edge = Some(ei);
                }
            } else {
                // Leaving half-space as t increases
                if t < t1 {
                    t1 = t;
                    exit_edge = Some(ei);
                }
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

    /// Clamps a world-space point softly against all open boundary half-planes of this face
    /// so forged junction plates & scroll-hooks never poke outside stone pillars or curbs.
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

fn build_planar_faces(tris: &[TriSurf], edge_counts: &HashMap<([i32; 3], [i32; 3]), u16>) -> Vec<PlanarFace> {
    // Map undirected world edge -> list of (tri_idx, local_edge_idx)
    let mut edge_to_tris: HashMap<([i32; 3], [i32; 3]), Vec<(usize, usize)>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        for ei in 0..3 {
            let k = ekey(t.keys[ei], t.keys[(ei + 1) % 3]);
            edge_to_tris.entry(k).or_default().push((ti, ei));
        }
    }

    let mut paired = vec![false; tris.len()];
    let mut faces = Vec::with_capacity(tris.len());

    // Pass 1: greedily merge adjacent coplanar triangles with matching UV Jacobian into convex quads.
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
            // Must be strictly coplanar and share the same affine UV->3D mapping (no UV seam or mirror flip)
            if ta.fn_unit.dot(tb.fn_unit) < 0.996 {
                continue;
            }
            if ta.det_uv.signum() != tb.det_uv.signum() {
                continue;
            }
            let du_ref = ta.dp_du.length().max(1e-4);
            let dv_ref = ta.dp_dv.length().max(1e-4);
            if (ta.dp_du - tb.dp_du).length() > du_ref * 0.08 || (ta.dp_dv - tb.dp_dv).length() > dv_ref * 0.08 {
                continue;
            }
            // Verify shared edge UVs match (not an integer wrap seam!)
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

            // Build 4-vertex quad perimeter in consistent cyclic order: a_opp -> a0 -> b_opp -> a1
            let qp = [ta.p[a_opp], ta.p[a0], tb.p[b_opp], ta.p[a1]];
            let quv = [ta.uv[a_opp], ta.uv[a0], tb.uv[b_opp], ta.uv[a1]];
            let qk = [ta.keys[a_opp], ta.keys[a0], tb.keys[b_opp], ta.keys[a1]];

            // Verify strict convexity in 2D UV space!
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

    // Pass 2: emit all remaining unpaired triangles as 3-edge convex faces.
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
// Low-Level Winding-Safe 3D Mesh Emission Helpers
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

/// Emits one triangle guaranteed to wind outward along its own vertex normals
/// (falling back to `out_hint`), skipping degenerate zero-area triangles cleanly.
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

/// Emits a quad `(v0, v1, v2, v3)` split cleanly into two outward-facing triangles.
#[inline]
fn push_quad_oriented(out: &mut Vec<Vertex>, v0: Vertex, v1: Vertex, v2: Vertex, v3: Vertex, out_hint: Vec3) {
    push_tri_oriented(out, v0, v1, v2, out_hint);
    push_tri_oriented(out, v0, v2, v3, out_hint);
}

// =============================================================================
// 3D Forged Diagonal Bar Tube Builder (6-Sided Hexagonal + Pinched Waist)
// =============================================================================

struct BarRing {
    verts: [Vec3; BAR_SIDES],
    norms: [Vec3; BAR_SIDES],
    color: [f32; 4],
    u_tex: f32,
    center: Vec3,
    dir: Vec3,
}

fn build_bar_ring(
    face: &PlanarFace,
    tris: &[TriSurf],
    uv_a: Vec2,
    duv: Vec2,
    t: f32,
    boundary_edge: Option<usize>,
) -> BarRing {
    let q = uv_a + duv * t;
    let s = face.eval(tris, q);
    let raw_dir = s.tu * duv.x + s.tv * duv.y;
    let dir = raw_dir.normalize_or(s.tu.normalize_or(Vec3::X));
    let ref_a = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
    let side = s.n.cross(dir).normalize_or(ref_a.cross(dir).normalize_or(Vec3::Y));

    // Authentic Rayman 3 hand-forged pinched waist + flared junction shoulders:
    // slender forged rod at t=0.5 (`0.0175` UV), flaring smoothly to `0.039` UV into the collar!
    let dist_mid = (2.0 * (t - 0.5)).abs().clamp(0.0, 1.0);
    let flare = dist_mid.powf(2.0);
    let r_uv = 0.0175 + (0.0390 - 0.0175) * flare;

    // Perpendicular world-space scale of `r_uv` in the bar's local UV cross-direction.
    let duv_len = duv.length().max(1e-5);
    let uv_perp = Vec2::new(-duv.y, duv.x) / duv_len;
    let perp_world = (s.tu * uv_perp.x + s.tv * uv_perp.y).length();
    let r_side = (r_uv * perp_world).clamp(0.012 * s.uv_scale, 0.044 * s.depth_scale);
    // Keep bar depth strictly thinner than the beveled diamond plate (`0.020 * depth_scale`)
    // so every diagonal bar embeds cleanly inside the collar without poking out the faces!
    let max_depth = (0.0130 + 0.0030 * flare) * s.depth_scale;
    let r_depth = (r_side * 0.66).min(max_depth);

    let mut verts = [Vec3::ZERO; BAR_SIDES];
    let mut norms = [Vec3::Z; BAR_SIDES];
    for k in 0..BAR_SIDES {
        let ang = (k as f32 / BAR_SIDES as f32) * TAU;
        let (sa, ca) = ang.sin_cos();
        let mut p = s.pos + side * (ca * r_side) + s.n * (sa * r_depth);
        // Smooth elliptical forged-bar normal
        let n_local = (side * (ca / r_side.max(1e-5)) + s.n * (sa / r_depth.max(1e-5))).normalize_or(s.n);

        // Flush architectural miter clamp at open pillar/curb boundary edges!
        if let Some(ei) = boundary_edge {
            let edge = &face.edges[ei];
            if edge.is_boundary {
                let signed = (p - edge.world_p).dot(edge.world_inward);
                if signed < 0.0 {
                    let denom = dir.dot(edge.world_inward);
                    if denom.abs() > 0.22 {
                        let shift = (-signed / denom).clamp(-r_side * 1.6, r_side * 1.6);
                        p += dir * shift;
                    }
                    // Final safety clamp to the half-plane
                    let rem = (p - edge.world_p).dot(edge.world_inward);
                    if rem < 0.0 {
                        p -= edge.world_inward * rem;
                    }
                }
            }
        }
        verts[k] = p;
        norms[k] = n_local;
    }

    // Map bar length cleanly into Atlas Region A (`u ∈ [0.03, 0.47]`)
    let u_tex = 0.03 + t.clamp(0.0, 1.0) * 0.44;
    BarRing { verts, norms, color: s.color, u_tex, center: s.pos, dir }
}

fn emit_bar_cap(out: &mut Vec<Vertex>, ring: &BarRing, outward_dir: Vec3) {
    let n = outward_dir.normalize_or(ring.dir);
    let c_uv = [0.25, 0.25];
    let center_v = make_vertex(ring.center, n, c_uv, ring.color);
    for k in 0..BAR_SIDES {
        let kn = (k + 1) % BAR_SIDES;
        let va = make_vertex(ring.verts[k], n, [0.22, 0.22], ring.color);
        let vb = make_vertex(ring.verts[kn], n, [0.28, 0.25], ring.color);
        push_tri_oriented(out, center_v, va, vb, n);
    }
}

fn emit_bar_segment(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    tris: &[TriSurf],
    uv_a: Vec2,
    uv_b: Vec2,
    t_enter: f32,
    t_exit: f32,
    enter_edge: Option<usize>,
    exit_edge: Option<usize>,
) -> bool {
    // Trim bar endpoints slightly inside the beveled diamond collar plates (`[0.10, 0.90]`)
    let start_clamped = t_enter < 0.10;
    let end_clamped = t_exit > 0.90;
    let ta = t_enter.max(0.10);
    let tb = t_exit.min(0.90);
    if tb - ta < 0.03 {
        return false;
    }

    let enter_bnd = (!start_clamped)
        .then_some(enter_edge)
        .flatten()
        .filter(|&ei| face.edges[ei].is_boundary);
    let exit_bnd = (!end_clamped)
        .then_some(exit_edge)
        .flatten()
        .filter(|&ei| face.edges[ei].is_boundary);

    let duv = uv_b - uv_a;
    // Insert a single forged pinched-waist midpoint ring when the bar spans cleanly across `t = 0.5`
    let has_waist = ta < 0.32 && tb > 0.68;
    let mut ts = [0.0f32; 3];
    let mut bnds = [None; 3];
    let count = if has_waist {
        ts[0] = ta;
        ts[1] = 0.5;
        ts[2] = tb;
        bnds[0] = enter_bnd;
        bnds[1] = None;
        bnds[2] = exit_bnd;
        3
    } else {
        ts[0] = ta;
        ts[1] = tb;
        bnds[0] = enter_bnd;
        bnds[1] = exit_bnd;
        2
    };

    let rings: Vec<BarRing> = (0..count)
        .map(|idx| build_bar_ring(face, tris, uv_a, duv, ts[idx], bnds[idx]))
        .collect();

    // Emit 6-sided hexagonal tube quads between consecutive rings (Atlas Region A: v ∈ [0.03, 0.47])
    for r in 0..count - 1 {
        let r0 = &rings[r];
        let r1 = &rings[r + 1];
        for k in 0..BAR_SIDES {
            let kn = (k + 1) % BAR_SIDES;
            let v_a = 0.03 + (k as f32 / BAR_SIDES as f32) * 0.44;
            let v_b = 0.03 + ((k + 1) as f32 / BAR_SIDES as f32) * 0.44;
            // Subtle cavity AO darkening on the side seams of the forged bar
            let ao0 = 0.88 + 0.12 * (r0.norms[k].dot(r0.norms[k])).min(1.0);
            let c0 = [r0.color[0] * ao0, r0.color[1] * ao0, r0.color[2] * ao0, 1.0];
            let c1 = [r1.color[0] * ao0, r1.color[1] * ao0, r1.color[2] * ao0, 1.0];
            let p00 = make_vertex(r0.verts[k], r0.norms[k], [r0.u_tex, v_a], c0);
            let p10 = make_vertex(r1.verts[k], r1.norms[k], [r1.u_tex, v_a], c1);
            let p11 = make_vertex(r1.verts[kn], r1.norms[kn], [r1.u_tex, v_b], c1);
            let p01 = make_vertex(r0.verts[kn], r0.norms[kn], [r0.u_tex, v_b], c0);
            let hint = (r0.norms[k] + r0.norms[kn] + r1.norms[k] + r1.norms[kn]).normalize_or(r0.norms[k]);
            push_quad_oriented(out, p00, p10, p11, p01, hint);
        }
    }

    // Cap open boundary terminations so bars sit solid & flush against stone pillars/curbs
    if enter_bnd.is_some() {
        emit_bar_cap(out, &rings[0], -rings[0].dir);
    }
    if exit_bnd.is_some() {
        let last = &rings[count - 1];
        emit_bar_cap(out, last, last.dir);
    }
    true
}

// =============================================================================
// Ornate Knaaren Junction Builder:
//   1. Double-Sided 40° Beveled Forged Bronze Diamond/Trapezoid Collar Plate (20 tris)
//   2. Front & Back Raised 6-Sided Domed Hammered Brass/Bone Rivet Studs (36 tris)
//   3. Signature Curled Forged-Iron Knaaren Scroll-Hook Barb (12 tris)
// =============================================================================

fn emit_junction(
    out: &mut Vec<Vertex>,
    face: &PlanarFace,
    s: &SurfSample,
    spec: JunctionSpec,
) {
    let n = s.n;
    let h_plate = 0.019 * s.depth_scale;
    let h_dome = 0.022 * s.depth_scale;
    let (st, ct) = spec.plate_tilt.sin_cos();

    let uv_to_world = |du: f32, dv: f32, h: f32| -> Vec3 {
        let p = s.pos + s.tu * du + s.tv * dv + n * h;
        face.clamp_to_open_boundaries(p)
    };

    // --- 1. Double-Sided Beveled Diamond/Trapezoid Forged Bronze Collar Plate (20 tris) ---
    // Compact hand-cut forged trapezoid/lozenge whose 4 corners grip the 4 incoming diagonal bars
    // (`inner_scale = 0.77` gives a crisp, authentic forged bronze chamfer matching `tow_grid2.png`).
    const BASE_CORNERS: [[f32; 2]; 4] = [
        [-0.072, -0.068], // NW
        [0.075, -0.070],  // NE
        [0.070, 0.074],   // SE
        [-0.074, 0.069],  // SW
    ];
    let mut outer = [Vec3::ZERO; 4];
    let mut inner_f = [Vec3::ZERO; 4];
    let mut inner_b = [Vec3::ZERO; 4];
    for k in 0..4 {
        let bx = BASE_CORNERS[k][0] * spec.corner_scale[k];
        let by = BASE_CORNERS[k][1] * spec.corner_scale[k];
        let rx = bx * ct - by * st;
        let ry = bx * st + by * ct;
        outer[k] = uv_to_world(rx, ry, 0.0);
        inner_f[k] = uv_to_world(rx * 0.76, ry * 0.76, h_plate);
        inner_b[k] = uv_to_world(rx * 0.76, ry * 0.76, -h_plate);
    }

    // Atlas Region B (`u ∈ [0.53, 0.97], v ∈ [0.03, 0.47]`): beveled bronze diamond plate
    const B_OUTER_UV: [[f32; 2]; 4] = [[0.53, 0.03], [0.97, 0.03], [0.97, 0.47], [0.53, 0.47]];
    const B_INNER_UV: [[f32; 2]; 4] = [[0.59, 0.09], [0.91, 0.09], [0.91, 0.41], [0.59, 0.41]];

    let c_face = s.color;
    let c_bevel = [
        (s.color[0] * 1.03).min(1.25),
        (s.color[1] * 1.02).min(1.25),
        (s.color[2] * 1.00).min(1.25),
        1.0,
    ];

    for side_sign in [1.0f32, -1.0f32] {
        let n_face = n * side_sign;
        let inner = if side_sign > 0.0 { &inner_f } else { &inner_b };

        // 4 crisp beveled edge quads catching gleaming antique bronze highlights
        for k in 0..4 {
            let kn = (k + 1) % 4;
            let mid_out = ((outer[k] + outer[kn]) * 0.5 - s.pos).normalize_or_zero();
            let bn = (n_face * 0.68 + mid_out * 0.73).normalize_or(n_face);
            let v0 = make_vertex(outer[k], bn, B_OUTER_UV[k], c_bevel);
            let v1 = make_vertex(outer[kn], bn, B_OUTER_UV[kn], c_bevel);
            let v2 = make_vertex(inner[kn], bn, B_INNER_UV[kn], c_bevel);
            let v3 = make_vertex(inner[k], bn, B_INNER_UV[k], c_bevel);
            push_quad_oriented(out, v0, v1, v2, v3, bn);
        }

        // Flat hammered center face (2 tris)
        let f0 = make_vertex(inner[0], n_face, B_INNER_UV[0], c_face);
        let f1 = make_vertex(inner[1], n_face, B_INNER_UV[1], c_face);
        let f2 = make_vertex(inner[2], n_face, B_INNER_UV[2], c_face);
        let f3 = make_vertex(inner[3], n_face, B_INNER_UV[3], c_face);
        push_quad_oriented(out, f0, f1, f2, f3, n_face);
    }

    // --- 2. Front & Back Raised 6-Sided Domed Hammered Brass/Bone Rivet Studs (36 tris) ---
    // Align `t_iso_y` with `s.tv`'s sign so UV-tangent + isotropic tangent ALWAYS reinforce
    // (never cancel!) producing a plump, proud hammered oval-circular dome matching `tow_grid2.png`!
    let t_iso_x = s.tu.normalize_or(Vec3::X);
    let mut t_iso_y = n.cross(t_iso_x).normalize_or(Vec3::Y);
    if t_iso_y.dot(s.tv) < 0.0 {
        t_iso_y = -t_iso_y;
    }
    let r_rivet_uv = 0.0435f32;
    let r_iso = r_rivet_uv * s.uv_scale;
    // Slightly elongated along the plate's natural UV shear (45% UV + 55% isotropic)
    let rivet_ax = (s.tu * r_rivet_uv) * 0.45 + (t_iso_x * r_iso) * 0.55;
    let rivet_ay = (s.tv * r_rivet_uv) * 0.45 + (t_iso_y * r_iso) * 0.55;

    // Atlas Region C (`center = (0.25, 0.75), radius = 0.21`): hammered gilded/bone domed stud
    const C_CX: f32 = 0.25;
    const C_CY: f32 = 0.75;
    const C_R: f32 = 0.21;

    let c_rivet_base = [s.color[0] * 0.86, s.color[1] * 0.84, s.color[2] * 0.80, 1.0];
    let c_rivet_top = [
        (s.color[0] * 1.12).min(1.25),
        (s.color[1] * 1.10).min(1.25),
        (s.color[2] * 1.06).min(1.25),
        1.0,
    ];

    for side_sign in [1.0f32, -1.0f32] {
        let n_side = n * side_sign;
        let base_h = (h_plate - 0.002 * s.depth_scale) * side_sign;
        let sh_h = (h_plate + h_dome * 0.66) * side_sign;
        let peak_h = (h_plate + h_dome) * side_sign;

        let apex_p = face.clamp_to_open_boundaries(s.pos + n * peak_h);
        let apex_v = make_vertex(apex_p, n_side, [C_CX, C_CY], c_rivet_top);

        let mut base_ring = [Vertex {
            position: [0.0; 3],
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }; RIVET_SIDES];
        let mut sh_ring = base_ring;

        for k in 0..RIVET_SIDES {
            let ang = (k as f32 / RIVET_SIDES as f32) * TAU + spec.plate_tilt;
            let (sa, ca) = ang.sin_cos();
            let rad_vec = rivet_ax * ca + rivet_ay * sa;
            let rad_dir = rad_vec.normalize_or(t_iso_x);

            let bp = face.clamp_to_open_boundaries(s.pos + rad_vec + n * base_h);
            let sp = face.clamp_to_open_boundaries(s.pos + rad_vec * 0.64 + n * sh_h);
            let bn = (rad_dir * 0.84 + n_side * 0.54).normalize_or(n_side);
            let sn = (rad_dir * 0.40 + n_side * 0.92).normalize_or(n_side);

            let buv = [C_CX + ca * C_R, C_CY + sa * C_R];
            let suv = [C_CX + ca * (C_R * 0.62), C_CY + sa * (C_R * 0.62)];

            base_ring[k] = make_vertex(bp, bn, buv, c_rivet_base);
            sh_ring[k] = make_vertex(sp, sn, suv, c_rivet_top);
        }

        for k in 0..RIVET_SIDES {
            let kn = (k + 1) % RIVET_SIDES;
            let hint_side = (Vec3::from(base_ring[k].normal) + Vec3::from(sh_ring[kn].normal)).normalize_or(n_side);
            push_quad_oriented(out, base_ring[k], base_ring[kn], sh_ring[kn], sh_ring[k], hint_side);
            push_tri_oriented(out, sh_ring[k], sh_ring[kn], apex_v, n_side);
        }
    }

    // --- 3. Signature Curled Forged-Iron Knaaren Scroll-Hook Lug (20 tris) ---
    // Authentic rounded-curl forged iron ear/scroll barb matching `tow_grid2.png`:
    // sweeps out from the diamond collar and curls ~115° into a blunt forged scroll hook!
    let hd_uv = Vec2::from(spec.hook_dir).normalize_or(Vec2::X);
    let hp_uv = Vec2::new(-hd_uv.y, hd_uv.x) * spec.hook_curl;

    let sp0 = hd_uv * 0.048;
    let sp1 = hd_uv * 0.090 + hp_uv * 0.015;
    let sp2 = hd_uv * 0.112 + hp_uv * 0.048;
    let sp3 = hd_uv * 0.098 + hp_uv * 0.070; // smooth blunt Knaaren scroll curl matching `tow_grid2.png`!

    let w0 = uv_to_world(sp0.x, sp0.y, 0.0);
    let w1 = uv_to_world(sp1.x, sp1.y, 0.0);
    let w2 = uv_to_world(sp2.x, sp2.y, 0.0);
    let w3 = uv_to_world(sp3.x, sp3.y, 0.0);

    let t0 = (w1 - w0).normalize_or(t_iso_x);
    let t1 = (w2 - w0).normalize_or(t0);
    let t2 = (w3 - w1).normalize_or(t1);
    let side0 = n.cross(t0).normalize_or(t_iso_y);
    let side1 = n.cross(t1).normalize_or(side0);
    let side2 = n.cross(t2).normalize_or(side1);

    let rw0 = 0.022 * s.depth_scale;
    let rd0 = 0.0125 * s.depth_scale;
    let rw1 = 0.017 * s.depth_scale;
    let rd1 = 0.0105 * s.depth_scale;
    let rw2 = 0.0115 * s.depth_scale;
    let rd2 = 0.0080 * s.depth_scale;

    let c_hook = [s.color[0] * 0.90, s.color[1] * 0.88, s.color[2] * 0.84, 1.0];
    let make_diamond_ring = |center: Vec3, side_v: Vec3, rw: f32, rd: f32, u_t: f32| -> [Vertex; 4] {
        let offsets = [
            (side_v * rw, side_v, 0.56),
            (n * rd, n, 0.68),
            (-side_v * rw, -side_v, 0.80),
            (-n * rd, -n, 0.92),
        ];
        [0, 1, 2, 3].map(|k| {
            let (off, nm, v_t) = offsets[k];
            let p = face.clamp_to_open_boundaries(center + off);
            make_vertex(p, nm, [u_t, v_t], c_hook)
        })
    };

    let hr0 = make_diamond_ring(w0, side0, rw0, rd0, 0.54);
    let hr1 = make_diamond_ring(w1, side1, rw1, rd1, 0.70);
    let hr2 = make_diamond_ring(w2, side2, rw2, rd2, 0.85);
    let tip_dir = (w3 - w2).normalize_or(t2);
    let tip_v = make_vertex(w3, tip_dir, [0.95, 0.74], c_hook);

    for k in 0..4 {
        let kn = (k + 1) % 4;
        let hint0 = (Vec3::from(hr0[k].normal) + Vec3::from(hr0[kn].normal)).normalize_or(n);
        push_quad_oriented(out, hr0[k], hr1[k], hr1[kn], hr0[kn], hint0);
        let hint1 = (Vec3::from(hr1[k].normal) + Vec3::from(hr1[kn].normal)).normalize_or(n);
        push_quad_oriented(out, hr1[k], hr2[k], hr2[kn], hr1[kn], hint1);
        let hint2 = (Vec3::from(hr2[k].normal) + Vec3::from(hr2[kn].normal) + tip_dir * 0.4).normalize_or(n);
        push_tri_oriented(out, hr2[k], tip_v, hr2[kn], hint2);
    }
}

// =============================================================================
// Top-Level Surface-Conforming 3D Lattice Generator
// =============================================================================

/// Generates the full surface-conforming 3D forged Knaaren Tower lattice mesh for
/// an input triangle list `orig_verts` (e.g. a static `DrawData`'s vertices).
///
/// Handles arbitrary curved cylindrical arches, sheared spiral ramps, flat walls,
/// horizontal floor grates, UV wrap seams (`u = 0 <-> 2`), mirrored quads, and
/// degenerate UV triangles cleanly.
pub fn build_tower_grate_mesh(orig_verts: &[Vertex]) -> (Vec<Vertex>, TowerGrateStats) {
    let input_triangles = orig_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), TowerGrateStats::default());
    }

    // 1. Parse valid triangles & accumulate world edge adjacency + spatial vertex table.
    let mut tris: Vec<TriSurf> = Vec::with_capacity(input_triangles);
    let mut edge_counts: HashMap<([i32; 3], [i32; 3]), u16> = HashMap::with_capacity(input_triangles * 2);
    let mut vert_tris: HashMap<[i32; 3], Vec<usize>> = HashMap::with_capacity(input_triangles);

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

        let keys = [vkey(p[0]), vkey(p[1]), vkey(p[2])];
        let ti = tris.len();
        for k in 0..3 {
            let kn = (k + 1) % 3;
            if keys[k] != keys[kn] {
                *edge_counts.entry(ekey(keys[k], keys[kn])).or_insert(0) += 1;
            }
            vert_tris.entry(keys[k]).or_default().push(ti);
        }

        tris.push(TriSurf {
            p,
            uv,
            color: [tri[0].color, tri[1].color, tri[2].color],
            n_smooth: [fn_unit; 3],
            tu_smooth: [dp_du; 3],
            tv_smooth: [dp_dv; 3],
            fn_unit,
            area: area2 * 0.5,
            dp_du,
            dp_dv,
            du1,
            du2,
            det_uv,
            keys,
        });
    }

    if tris.is_empty() {
        return (Vec::new(), TowerGrateStats { input_triangles, ..Default::default() });
    }

    // 2. Compute smooth welded vertex normals & UV-compatible smooth surface tangents.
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
                        // Only average tangents across neighbors with compatible UV direction
                        // (prevents cancellation across mirrored quads like `Tower_20` bridges!).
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

    // 3. Merge adjacent coplanar quad pairs to cut redundant diagonal bar splits cleanly.
    let faces = build_planar_faces(&tris, &edge_counts);

    // 4. Emit clipped 3D hexagonal diagonal bars & deduplicated ornate diamond junctions.
    let mut out: Vec<Vertex> = Vec::with_capacity(faces.len() * 180);
    let mut emitted_junctions: HashSet<[i32; 3]> = HashSet::with_capacity(faces.len() * 4);
    let mut bar_segments = 0usize;

    for face in &faces {
        // Checkerboard lattice index bounds generously covering `[uv_lo - 0.5, uv_hi + 0.5]`
        let i_min = ((face.uv_lo.x - 0.205) / 0.25).floor() as i32 - 2;
        let i_max = ((face.uv_hi.x - 0.205) / 0.25).ceil() as i32 + 2;
        let j_min = ((face.uv_lo.y - 0.030) / 0.25).floor() as i32 - 2;
        let j_max = ((face.uv_hi.y - 0.030) / 0.25).ceil() as i32 + 2;

        // Guard against pathological extreme UV coordinates on corrupt/unusual meshes
        if (i_max - i_min) > 160 || (j_max - j_min) > 160 {
            continue;
        }

        for j in j_min..=j_max {
            let i_start = if (i_min + j).rem_euclid(2) == 0 { i_min } else { i_min + 1 };
            let mut i = i_start;
            while i <= i_max {
                let uva = node_uv(i, j);

                // Emit the 2 outgoing diagonal bars `(i,j) -> (i+1,j+1)` and `(i,j) -> (i-1,j+1)`
                for di in [-1i32, 1i32] {
                    let uvb = node_uv(i + di, j + 1);
                    let seg_lo = uva.min(uvb);
                    let seg_hi = uva.max(uvb);
                    if seg_hi.x < face.uv_lo.x - 1e-4
                        || seg_lo.x > face.uv_hi.x + 1e-4
                        || seg_hi.y < face.uv_lo.y - 1e-4
                        || seg_lo.y > face.uv_hi.y + 1e-4
                    {
                        continue;
                    }
                    if let Some((te, tx, ee, ex)) = face.clip_segment(uva, uvb) {
                        if emit_bar_segment(&mut out, face, &tris, uva, uvb, te, tx, ee, ex) {
                            bar_segments += 1;
                        }
                    }
                }

                // Emit the beveled diamond junction plate + domed rivets + curled hook once per node
                if uva.x >= face.uv_lo.x - 1e-4
                    && uva.x <= face.uv_hi.x + 1e-4
                    && uva.y >= face.uv_lo.y - 1e-4
                    && uva.y <= face.uv_hi.y + 1e-4
                    && face.contains_uv(uva, 1e-4)
                {
                    let sample = face.eval(&tris, uva);
                    let jkey = [
                        (sample.pos.x * JUNCTION_DEDUP_SCALE).round() as i32,
                        (sample.pos.y * JUNCTION_DEDUP_SCALE).round() as i32,
                        (sample.pos.z * JUNCTION_DEDUP_SCALE).round() as i32,
                    ];
                    if emitted_junctions.insert(jkey) {
                        let spec = JUNCTION_SPECS[junction_slot(i, j)];
                        emit_junction(&mut out, face, &sample, spec);
                    }
                }

                i += 2;
            }
        }
    }

    let stats = TowerGrateStats {
        input_triangles,
        merged_faces: faces.len(),
        junctions: emitted_junctions.len(),
        bar_segments,
        output_triangles: out.len() / 3,
    };
    (out, stats)
}

// =============================================================================
// Pure-Rust 512×512 4-Quadrant MaterialCraft-Style Forged Bronze/Iron PBR Atlas
//   Region A [0.0..0.5, 0.0..0.5]: Hammered Forged Iron-Bronze Diagonal Bars
//   Region B [0.5..1.0, 0.0..0.5]: Beveled Diamond Bronze Collar Plate + Socket AO
//   Region C [0.0..0.5, 0.5..1.0]: Raised Hammered Brass/Bone Cross-Peened Rivet Dome
//   Region D [0.5..1.0, 0.5..1.0]: Blackened Forged Wrought-Iron Scroll-Hook Barbs
// =============================================================================

#[inline]
fn hash2i(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

/// Periodic value noise in `[0.0, 1.0]` with integer tile period `period`.
#[inline]
fn vnoise_periodic(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let tx = x - fx;
    let ty = y - fy;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let x0 = ix.rem_euclid(period);
    let x1 = (ix + 1).rem_euclid(period);
    let y0 = iy.rem_euclid(period);
    let y1 = (iy + 1).rem_euclid(period);
    let c00 = hash2i(x0, y0, seed);
    let c10 = hash2i(x1, y0, seed);
    let c01 = hash2i(x0, y1, seed);
    let c11 = hash2i(x1, y1, seed);
    let a = c00 + (c10 - c00) * sx;
    let b = c01 + (c11 - c01) * sx;
    a + (b - a) * sy
}

#[inline]
fn fbm_periodic(u: f32, v: f32, base_freq: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut freq = base_freq;
    for oct in 0..octaves {
        sum += vnoise_periodic(u * freq as f32, v * freq as f32, freq, seed + oct * 37) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2;
    }
    sum / norm.max(1e-6)
}

/// Cellular hammered-dimple Worley height (`0.0` at hammer-blow bowl center, `1.0` on ridges).
#[inline]
fn hammer_cells(u: f32, v: f32, cells: i32, seed: u32) -> f32 {
    let px = u * cells as f32;
    let py = v * cells as f32;
    let gx = px.floor() as i32;
    let gy = py.floor() as i32;
    let mut min_d2 = 4.0f32;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let cx = gx + ox;
            let cy = gy + oy;
            let wx = cx.rem_euclid(cells);
            let wy = cy.rem_euclid(cells);
            let jx = cx as f32 + 0.18 + 0.64 * hash2i(wx, wy, seed);
            let jy = cy as f32 + 0.18 + 0.64 * hash2i(wx, wy, seed + 19);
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
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Evaluates height, albedo RGB, metallic, and roughness at normalized quadrant-local
/// coordinates `(lu, lv) ∈ [0, 1]^2` for quadrant `q ∈ 0..4`.
fn eval_quadrant_material(q: usize, lu: f32, lv: f32) -> (f32, [f32; 3], f32, f32) {
    match q {
        // Region A: Forged Weathered Iron-Bronze Diagonal Bars
        0 => {
            let grain = fbm_periodic(lu, lv, 6, 4, 11);
            // Drawn forging striations along bar length (`lu`)
            let striation = fbm_periodic(lu * 0.5, lv * 2.5, 8, 3, 53);
            // Smooth concave blacksmith peen-hammer dimples (`d^2` eliminates sharp Voronoi lines)
            let h_raw = hammer_cells(lu, lv, 10, 97);
            let hammer = (h_raw * h_raw).min(1.0);
            let fine = fbm_periodic(lu, lv, 24, 2, 149);

            // Subtle dark oxidized iron-scale pits
            let pit = smoothstep(0.35, 0.18, grain);
            let h = 0.38 * hammer + 0.30 * striation + 0.16 * fine - 0.34 * pit;

            let dark_iron = [0.20, 0.145, 0.085];
            let aged_bronze = [0.42, 0.31, 0.175];
            let warm_wear = [0.58, 0.44, 0.25];
            let oxide_grime = [0.13, 0.10, 0.06];

            let mut col = mix3(dark_iron, aged_bronze, smoothstep(0.22, 0.80, grain * 0.55 + striation * 0.45));
            let ridge_wear = smoothstep(0.45, 0.92, hammer) * (1.0 - pit);
            col = mix3(col, warm_wear, ridge_wear * 0.34);
            col = mix3(col, oxide_grime, pit * 0.72);

            let metallic = (0.84 - pit * 0.40 + ridge_wear * 0.08).clamp(0.34, 0.92);
            let roughness = (0.46 + pit * 0.30 - ridge_wear * 0.12 + (1.0 - fine) * 0.08).clamp(0.26, 0.86);
            (h, col, metallic, roughness)
        }
        // Region B: Beveled Ornate Bronze Diamond Collar Plate + Snug Rivet Socket AO
        1 => {
            let cx = lu - 0.5;
            let cy = lv - 0.5;
            let r_radial = cx.hypot(cy);
            let edge_d = cx.abs().max(cy.abs()); // 0 at center, 0.5 at outer diamond rim

            let h_raw = hammer_cells(lu, lv, 12, 211);
            let hammer = (h_raw * h_raw).min(1.0);
            let grain = fbm_periodic(lu, lv, 8, 4, 257);
            let micro = fbm_periodic(lu, lv, 28, 2, 307);

            // Outer chamfer bevel band (`edge_d ∈ [0.36..0.50]` matches `B_INNER_UV..B_OUTER_UV`)
            let bevel_band = smoothstep(0.35, 0.41, edge_d);
            // Subtle hand-chased inner border line just inside the flat plate face
            let groove_dist = (edge_d - 0.320).abs();
            let groove = 1.0 - smoothstep(0.006, 0.020, groove_dist);
            // Snug warm-dark forged crevice AO embracing the plump central rivet dome (no bright outer halo!)
            let socket_ao = 1.0 - 0.56 * smoothstep(0.34, 0.20, r_radial);
            let socket_rim = (1.0 - smoothstep(0.010, 0.036, (r_radial - 0.285).abs())) * 0.55;

            let h = 0.28 * hammer + 0.18 * grain + 0.10 * micro - 0.30 * groove - 0.26 * socket_rim
                + 0.16 * bevel_band;

            // Rich weathered dark Knaaren cast bronze with tasteful burnished chamfer edges
            let dark_bronze = [0.24, 0.17, 0.095];
            let mid_bronze = [0.46, 0.33, 0.175];
            let burnished_rim = [0.64, 0.48, 0.26];
            let crevice = [0.11, 0.08, 0.045];

            let mut col = mix3(dark_bronze, mid_bronze, smoothstep(0.20, 0.82, grain * 0.60 + hammer * 0.40));
            col = mix3(col, burnished_rim, bevel_band * (0.46 + 0.24 * grain));
            let cavity = (groove * 0.50 + socket_rim * 0.72).min(1.0);
            col = mix3(col, crevice, cavity);
            for c in &mut col {
                *c *= socket_ao;
            }

            let metallic = (0.82 + bevel_band * 0.08 - cavity * 0.44 - (1.0 - socket_ao) * 0.35).clamp(0.28, 0.92);
            let roughness = (0.46 - bevel_band * 0.13 + cavity * 0.36 + (1.0 - socket_ao) * 0.32 + (1.0 - micro) * 0.08).clamp(0.26, 0.90);
            (h, col, metallic, roughness)
        }
        // Region C: Raised Hammered Pale Gilded-Brass / Aged Bone Central Rivet Dome
        2 => {
            let cx = (lu - 0.5) / 0.42; // normalized radius: 0 at crown apex, 1 at rivet skirt
            let cy = (lv - 0.5) / 0.42;
            let r = cx.hypot(cy).min(1.3);

            let h_raw = hammer_cells(lu, lv, 11, 401);
            let hammer = (h_raw * h_raw).min(1.0);
            let patina = fbm_periodic(lu, lv, 8, 4, 449);
            let micro = fbm_periodic(lu, lv, 26, 2, 491);

            // Organic hand-forged shallow cross-peen dimple (uneven blacksmith strike matching
            // `tow_grid2.png`, NOT a sharp modern screw slot!)
            let warp = (patina - 0.5) * 0.14;
            let d1 = (cx + cy + warp).abs() * 0.7071;
            let d2 = (cx - cy - warp * 0.8).abs() * 0.7071;
            let cross_arm = (1.0 - smoothstep(0.03, 0.18, d1.min(d2)))
                * (1.0 - smoothstep(0.18, 0.46, r))
                * (0.55 + 0.45 * patina);
            let center_dimple = (1.0 - smoothstep(0.04, 0.24, r)) * 0.45;
            let forge_dimple = (cross_arm * 0.65 + center_dimple).min(0.85);

            // Darkened forged skirt collar where the rivet seats into the diamond plate
            let skirt_ao = 1.0 - 0.56 * smoothstep(0.66, 1.04, r);
            let dome_profile = (1.0 - (r * 0.85).min(1.0).powi(2)).max(0.0).sqrt();

            let h = 0.62 * dome_profile + 0.24 * hammer + 0.12 * micro - 0.34 * forge_dimple;

            // Warm luminous pale antique ivory-brass / gilded bronze dome that pops cleanly
            // against the darker forged bronze plates (matching Screenshot 2 & `tow_grid2.png`)!
            let crown_ivory_gold = [0.82, 0.71, 0.48];
            let shoulder_brass = [0.58, 0.45, 0.26];
            let dimple_dark = [0.28, 0.21, 0.12];

            let mut col = mix3(crown_ivory_gold, shoulder_brass, smoothstep(0.22, 0.94, r));
            let shoulder_dark = [shoulder_brass[0] * 0.82, shoulder_brass[1] * 0.82, shoulder_brass[2] * 0.82];
            col = mix3(col, shoulder_dark, (1.0 - patina) * 0.30);
            col = mix3(col, dimple_dark, forge_dimple * 0.58);
            for c in &mut col {
                *c *= skirt_ao;
            }

            let metallic = (0.72 - forge_dimple * 0.26 - (1.0 - skirt_ao) * 0.28).clamp(0.30, 0.84);
            let roughness = (0.28 + r * 0.16 + forge_dimple * 0.32 + (1.0 - micro) * 0.08).clamp(0.22, 0.84);
            (h, col, metallic, roughness)
        }
        // Region D: Blackened Wrought-Iron Knaaren Scroll-Hook Barbs & Collar Welds
        _ => {
            let grain = fbm_periodic(lu, lv, 7, 4, 601);
            let h_raw = hammer_cells(lu, lv, 12, 643);
            let hammer = (h_raw * h_raw).min(1.0);
            let fine = fbm_periodic(lu, lv, 24, 2, 701);

            let tip_wear = smoothstep(0.25, 0.88, lu);
            let pit = smoothstep(0.36, 0.18, grain);
            let h = 0.34 * hammer + 0.24 * grain + 0.14 * fine - 0.32 * pit;

            let charred_iron = [0.18, 0.135, 0.085];
            let bronze_edge = [0.48, 0.36, 0.20];
            let mut col = mix3(charred_iron, bronze_edge, tip_wear * (0.40 + 0.38 * grain));
            col = mix3(col, [0.11, 0.085, 0.055], pit * 0.65);

            let metallic = (0.80 + tip_wear * 0.08 - pit * 0.36).clamp(0.32, 0.90);
            let roughness = (0.50 - tip_wear * 0.12 + pit * 0.26 + (1.0 - fine) * 0.08).clamp(0.28, 0.86);
            (h, col, metallic, roughness)
        }
    }
}

/// Synthesizes the 512×512 pure-Rust 4-quadrant PBR albedo and tangent-space
/// normal + metallic + roughness maps for the 3D forged Knaaren Tower grate.
pub fn build_tower_grate_pbr_textures() -> TowerGratePbrTextures {
    let size = TOWER_GRATE_ATLAS_SIZE as usize;
    let half = size / 2;

    let mut albedo = vec![0u8; size * size * 4];
    let mut pbr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; half * half];
    let mut metals = vec![0.0f32; half * half];
    let mut roughs = vec![0.0f32; half * half];

    for q in 0..4usize {
        let qx = (q & 1) * half;
        let qy = (q >> 1) * half;

        // Pass 1: evaluate heightfield, albedo, metallic, and roughness across the quadrant.
        for y in 0..half {
            let lv = (y as f32 + 0.5) / half as f32;
            for x in 0..half {
                let lu = (x as f32 + 0.5) / half as f32;
                let (h, col, met, rgh) = eval_quadrant_material(q, lu, lv);
                let li = y * half + x;
                heights[li] = h;
                metals[li] = met;
                roughs[li] = rgh;

                let gi = ((qy + y) * size + (qx + x)) * 4;
                albedo[gi] = to_u8(col[0]);
                albedo[gi + 1] = to_u8(col[1]);
                albedo[gi + 2] = to_u8(col[2]);
                albedo[gi + 3] = 0; // non-emissive (`PbrCharacter` baked mode)
            }
        }

        // Pass 2: compute crisp Sobel tangent-space normals (`nx = -dH/du`, `ny = -dH/dv`,
        // matching `level.wgsl::shade_pbr_character`'s exact DirectX `-Y` convention).
        let strength = match q {
            0 => 4.2, // hammered forged bars
            1 => 5.0, // beveled diamond plate + chased border groove + socket AO
            2 => 5.4, // domed rivet + hammered cross-peen dimple
            _ => 4.4, // wrought-iron scroll hooks
        };
        let wrap_q = q == 0; // Region A tiles seamlessly across bars; B/C/D clamp inside quadrant.

        for y in 0..half {
            let ym = if y == 0 { if wrap_q { half - 1 } else { 0 } } else { y - 1 };
            let yp = if y + 1 == half { if wrap_q { 0 } else { half - 1 } } else { y + 1 };
            for x in 0..half {
                let xm = if x == 0 { if wrap_q { half - 1 } else { 0 } } else { x - 1 };
                let xp = if x + 1 == half { if wrap_q { 0 } else { half - 1 } } else { x + 1 };

                let tl = heights[ym * half + xm];
                let t = heights[ym * half + x];
                let tr = heights[ym * half + xp];
                let l = heights[y * half + xm];
                let r = heights[y * half + xp];
                let bl = heights[yp * half + xm];
                let b = heights[yp * half + x];
                let br = heights[yp * half + xp];

                let dh_dx = ((tr + 2.0 * r + br) - (tl + 2.0 * l + bl)) * 0.125;
                let dh_dy = ((bl + 2.0 * b + br) - (tl + 2.0 * t + tr)) * 0.125;

                let n = Vec3::new(-dh_dx * strength, -dh_dy * strength, 1.0).normalize();
                let li = y * half + x;
                let gi = ((qy + y) * size + (qx + x)) * 4;
                pbr[gi] = to_u8(n.x * 0.5 + 0.5);
                pbr[gi + 1] = to_u8(n.y * 0.5 + 0.5);
                pbr[gi + 2] = to_u8(metals[li]);
                pbr[gi + 3] = to_u8(roughs[li]);
            }
        }
    }

    TowerGratePbrTextures {
        albedo_emissive: Image {
            width: TOWER_GRATE_ATLAS_SIZE,
            height: TOWER_GRATE_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: TOWER_GRATE_ATLAS_SIZE,
            height: TOWER_GRATE_ATLAS_SIZE,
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
            color: [0.90, 0.88, 0.78, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: n.normalize().into(),
        }
    }

    /// Builds a curved helical cylindrical archway barrier matching `Tower_40` `part=6`
    /// (`radius = 4.2u`, 8 curved quads spanning `u ∈ [0, 2]`, `v ∈ [0, 3.5]`, sheared ramp).
    fn build_synthetic_curved_tower40_barrier() -> Vec<Vertex> {
        let segs = 8usize;
        let radius = 4.2f32;
        let height = 14.0f32;
        let arc = std::f32::consts::PI * 0.75;
        let mut verts = Vec::with_capacity(segs * 6);
        for s in 0..segs {
            let f0 = s as f32 / segs as f32;
            let f1 = (s + 1) as f32 / segs as f32;
            let a0 = -arc * 0.5 + f0 * arc;
            let a1 = -arc * 0.5 + f1 * arc;
            let z_ramp0 = f0 * 5.2;
            let z_ramp1 = f1 * 5.2;

            let n0 = Vec3::new(a0.cos(), a0.sin(), 0.0);
            let n1 = Vec3::new(a1.cos(), a1.sin(), 0.0);
            let p00 = Vec3::new(a0.cos() * radius, a0.sin() * radius, z_ramp0);
            let p10 = Vec3::new(a1.cos() * radius, a1.sin() * radius, z_ramp1);
            let p11 = Vec3::new(a1.cos() * radius, a1.sin() * radius, z_ramp1 + height);
            let p01 = Vec3::new(a0.cos() * radius, a0.sin() * radius, z_ramp0 + height);

            let u0 = f0 * 2.0;
            let u1 = f1 * 2.0;
            let v0 = 0.0;
            let v1 = 3.5;

            verts.push(mk_vert(p00, [u0, v0], n0));
            verts.push(mk_vert(p10, [u1, v0], n1));
            verts.push(mk_vert(p11, [u1, v1], n1));

            verts.push(mk_vert(p00, [u0, v0], n0));
            verts.push(mk_vert(p11, [u1, v1], n1));
            verts.push(mk_vert(p01, [u0, v1], n0));
        }
        verts
    }

    #[test]
    fn texture_matcher_identifies_exact_tower_grates_only() {
        assert!(is_tower_grate_texture("tower/tow_grid2.gf"));
        assert!(is_tower_grate_texture("TOWER\\TOW_GRID2.TGA"));
        assert!(is_tower_grate_texture("tower/tow_grid.gf"));
        assert!(is_tower_grate_texture("textures/tower/tow_grid.tga"));

        assert!(!is_tower_grate_texture("tower/tow_net1.gf"));
        assert!(!is_tower_grate_texture("templeptz/ptz_grid.gf"));
        assert!(!is_tower_grate_texture("templeptz/ptzblue_grid.gf"));
        assert!(!is_tower_grate_texture("tower/tow_wall01_40.gf"));
    }

    #[test]
    fn curved_barrier_3d_lattice_is_valid_bounded_and_lean() {
        let src = build_synthetic_curved_tower40_barrier();
        let (mut src_lo, mut src_hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for v in &src {
            let p = Vec3::from(v.position);
            src_lo = src_lo.min(p);
            src_hi = src_hi.max(p);
        }

        let (mesh, stats) = build_tower_grate_mesh(&src);
        assert_eq!(stats.input_triangles, 16);
        assert_eq!(stats.merged_faces, 8, "8 coplanar curved quads should merge cleanly");
        assert!(stats.junctions >= 45 && stats.junctions <= 65, "expected ~56 junctions on 2x3.5 UV tiles, got {}", stats.junctions);
        assert!(stats.bar_segments >= 80, "expected forged diagonal bars, got {}", stats.bar_segments);
        assert_eq!(mesh.len(), stats.output_triangles * 3);
        assert!(
            (3_000..=10_000).contains(&stats.output_triangles),
            "expected lean ~4k-8k tris for a full curved barrier bay, got {}",
            stats.output_triangles
        );

        let thickness_pad = Vec3::splat(0.32);
        for v in &mesh {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(p.is_finite(), "non-finite vertex position: {p:?}");
            assert!(n.is_finite(), "non-finite vertex normal: {n:?}");
            assert!((n.length() - 1.0).abs() < 1e-3, "non-unit vertex normal len={}", n.length());
            assert!(v.uv0[0].is_finite() && v.uv0[1].is_finite());
            assert!((0.0..=1.0).contains(&v.uv0[0]) && (0.0..=1.0).contains(&v.uv0[1]), "atlas UV out of [0,1]: {:?}", v.uv0);
            assert!(
                p.cmpge(src_lo - thickness_pad).all() && p.cmple(src_hi + thickness_pad).all(),
                "vertex {p:?} escaped surface bounds ({src_lo:?}..{src_hi:?}) + {thickness_pad:?}"
            );
        }

        // Verify zero NaN/zero-area triangles and consistent outward winding
        let mut flipped_tris = 0usize;
        for tri in mesh.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "degenerate output triangle");
            let avg_n = (Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal)).normalize_or_zero();
            if gn.dot(avg_n) < -1e-4 {
                flipped_tris += 1;
            }
        }
        assert_eq!(flipped_tris, 0, "expected 100% outward-facing CCW winding");
    }

    #[test]
    fn degenerate_and_mirrored_uv_triangles_are_handled_cleanly() {
        let mut verts = Vec::new();
        // Valid mirrored-UV quad (det_uv < 0, like `Tower_20` bridges)
        verts.push(mk_vert(Vec3::new(0.0, 0.0, 0.0), [1.0, 0.0], Vec3::Y));
        verts.push(mk_vert(Vec3::new(5.0, 0.0, 0.0), [0.0, 0.0], Vec3::Y));
        verts.push(mk_vert(Vec3::new(5.0, 0.0, 5.0), [0.0, 1.0], Vec3::Y));
        verts.push(mk_vert(Vec3::new(0.0, 0.0, 0.0), [1.0, 0.0], Vec3::Y));
        verts.push(mk_vert(Vec3::new(5.0, 0.0, 5.0), [0.0, 1.0], Vec3::Y));
        verts.push(mk_vert(Vec3::new(0.0, 0.0, 5.0), [1.0, 1.0], Vec3::Y));
        // Degenerate zero-UV-area triangle (like `Tower_10 inst#106`)
        verts.push(mk_vert(Vec3::new(10.0, 0.0, 0.0), [0.5, 0.5], Vec3::Y));
        verts.push(mk_vert(Vec3::new(12.0, 0.0, 0.0), [0.5, 0.5], Vec3::Y));
        verts.push(mk_vert(Vec3::new(11.0, 0.0, 2.0), [0.5, 0.5], Vec3::Y));

        let (mesh, stats) = build_tower_grate_mesh(&verts);
        assert_eq!(stats.merged_faces, 1);
        assert!(stats.junctions >= 6 && stats.junctions <= 10);
        assert!(stats.output_triangles > 400);
        for v in &mesh {
            assert!(Vec3::from(v.position).is_finite());
            assert!((Vec3::from(v.normal).length() - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn pbr_textures_decode_cleanly_with_valid_normals_and_material_contrast() {
        let tex = build_tower_grate_pbr_textures();
        assert_eq!(tex.albedo_emissive.width, TOWER_GRATE_ATLAS_SIZE);
        assert_eq!(tex.albedo_emissive.height, TOWER_GRATE_ATLAS_SIZE);
        let px_count = (TOWER_GRATE_ATLAS_SIZE * TOWER_GRATE_ATLAS_SIZE) as usize;
        assert_eq!(tex.albedo_emissive.rgba.len(), px_count * 4);
        assert_eq!(tex.normal_metallic_roughness.rgba.len(), px_count * 4);

        let td0 = TextureData::from_images(vec![tex.albedo_emissive.clone()]).expect("albedo mip chain");
        let td1 = TextureData::from_images(vec![tex.normal_metallic_roughness.clone()]).expect("pbr mip chain");
        assert_eq!(td0.mips.len(), 10); // 512 -> 1
        assert_eq!(td1.mips.len(), 10);

        let mut tilted = 0usize;
        let mut metallic_px = 0usize;
        let mut max_xy2 = 0.0f32;
        for (a, p) in tex
            .albedo_emissive
            .rgba
            .chunks_exact(4)
            .zip(tex.normal_metallic_roughness.rgba.chunks_exact(4))
        {
            assert_eq!(a[3], 0, "grate albedo alpha (emissive mask) must be 0");
            let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
            let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
            let xy2 = nx * nx + ny * ny;
            if xy2 > max_xy2 {
                max_xy2 = xy2;
            }
            assert!(xy2 < 0.995, "tangent-space normal xy magnitude must leave positive nz: xy2={xy2}");
            if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                tilted += 1;
            }
            if p[2] > 160 {
                metallic_px += 1;
            }
            assert!(p[3] >= 45 && p[3] <= 235, "roughness byte out of physical forged metal range: {}", p[3]);
        }
        assert!(tilted > 40_000, "expected rich hammered/beveled normal relief, got {tilted}");
        assert!(metallic_px > 120_000, "expected strong forged bronze/iron metallic coverage, got {metallic_px}");
        assert!(max_xy2 > 0.15, "expected crisp normal slopes across bevels/grooves, got max_xy2={max_xy2}");
    }
}
