//! GPU Distance-Adaptive Static Geometry Normal Displacement (`displace.wgsl`).
//!
//! Subdivides nearby high-relief opaque static level triangles (`< 21u` from the
//! camera) in compute up to `12×12` (`~0.22u` vertex spacing), sampling `tex0`
//! directly on the GPU to physically sculpt bricks, stone blocks, mortar seams,
//! cobblestones, carved reliefs, bark ridges, and wooden planks along welded
//! smooth normals.
//!
//! Crack-free guarantees:
//! - Unlocked shared edges snap canonically in `(p_lo -> p_hi)` order to their
//!   own length-determined split count `s = clamp(ceil(len / 0.22), 1, 12)`.
//! - Locked edges (creases, UV/material seams, boundaries, decal-pinned faces)
//!   keep `s = 1` (zero displacement along the whole edge = straight segment),
//!   eliminating wasted subdivision on thin architectural bevel rims while still
//!   subdividing interior wall panels cleanly when `min_alt > 0.20u`.
//! - Displacement tapers smoothly to `0` across `13.0u..20.0u` from the eye while
//!   chunks activate out to `21.0u`, guaranteeing zero gaps where displaced
//!   chunks meet un-subdivided distant geometry.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Vec2, Vec3};
use r3_data::level::scene::NodeId;

use super::camera::Frustum;
use super::environment::VisibleSectors;
use super::level::{
    blend_of, f32_to_f16, DrawData, GpuVertex, LevelScene, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::static_geo::CREASE_COS;
use super::{Blend, PipelineKey};

/// Spatial welding scale matching `static_geo.rs` (`0.01` game units).
const WELD_SCALE: f32 = 100.0;
/// Compact spatial chunk cell size in game units for tight frustum & distance culling.
const CHUNK_CELL: f32 = 8.0;
/// Hard per-chunk output vertex cap so no dense room chunk can ever exceed `MAX_OUTPUT_VERTS`.
const MAX_CHUNK_OUT_VERTS: u32 = 24_000;
/// Target sub-edge spacing in game units (~11 cm, fine enough for individual bricks & stone blocks).
const TARGET_EDGE: f32 = 0.22;
/// Maximum subdivision factor per edge (`m <= 12` -> up to 144 sub-triangles per base triangle).
const MAX_SUBDIV: u32 = 12;
/// Distance (world units) from camera eye where displacement starts tapering down.
const DISP_FADE_START: f32 = 13.0;
/// Distance (world units) where physical displacement reaches exactly `0.0`.
const DISP_FADE_END: f32 = 20.0;
/// Chunk activation radius (strictly > `DISP_FADE_END` so every point with `dist_fade > 0`
/// is guaranteed to have all incident chunks active in `DisplacePass`).
const CHUNK_ACTIVE_DIST: f32 = 21.0;
/// World-space taper distance from locked creases, UV/material seams, and boundaries.
const SEAM_TAPER_WORLD: f32 = 0.24;
/// Fixed GPU output vertex budget per frame (`96,000` displaced sub-tris = `288,000` × 56 B ≈ 16.1 MB).
const MAX_OUTPUT_TRIS: u32 = 96_000;
const MAX_OUTPUT_VERTS: u32 = MAX_OUTPUT_TRIS * 3;
/// Maximum chunk dispatches per frame (uniform ring slots aligned to 256 bytes).
const MAX_DISPATCHES: usize = 256;
const PARAMS_STRIDE: u64 = 256;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DispInputTri {
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub p2: [f32; 4],
    pub wn01: [u32; 4],
    pub wn2_sn0: [u32; 4],
    pub sn12: [u32; 4],
    pub alts_amp: [f32; 4],
    pub uv0: [f32; 4],
    pub uv1: [f32; 4],
    pub uv2: [f32; 4],
    pub col01: [u32; 4],
    pub col2_w01: [u32; 4],
    pub w2_info: [u32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DispParams {
    eye_fade: [f32; 4],
    taper: [f32; 4],
    counts: [u32; 4],
}

/// One spatial chunk of a qualifying static high-relief opaque draw.
#[derive(Debug, Clone)]
pub struct DispChunk {
    /// Index into `LevelSceneData::draws` / `LevelScene::draws`.
    pub draw_idx: usize,
    /// Contiguous vertex range inside `LevelScene::vertex_buffer` drawn when this chunk is NOT displaced.
    pub static_verts: Range<u32>,
    /// Range of base triangles inside `SceneDisplace::input_buffer`.
    pub tri_start: u32,
    pub tri_count: u32,
    /// Total output vertices emitted when this chunk is dispatched (`sum(m*m*3)`).
    pub out_verts: u32,
    pub lo: Vec3,
    pub hi: Vec3,
    pub sector: Option<NodeId>,
}

/// Per-level GPU input buffer and spatial chunk index for adaptive normal displacement.
pub struct SceneDisplace {
    pub input_buffer: Option<wgpu::Buffer>,
    pub input_bytes: u64,
    pub chunks: Vec<DispChunk>,
    /// Maps `draw_idx` -> slice range into `chunks` (empty range for non-qualifying draws).
    pub draw_chunks: Vec<Range<usize>>,
}

impl SceneDisplace {
    pub fn empty(draw_count: usize) -> Self {
        Self { input_buffer: None, input_bytes: 0, chunks: Vec::new(), draw_chunks: vec![0..0; draw_count] }
    }
}

/// One active displaced chunk prepared for the current frame.
#[derive(Clone, Copy)]
pub struct ActiveDispChunk {
    pub material: usize,
    pub cull: bool,
    pub tri_start: u32,
    pub tri_count: u32,
    pub out_start: u32,
    pub out_count: u32,
}

#[inline]
fn pack2_f16(a: f32, b: f32) -> u32 {
    (f32_to_f16(a) as u32) | ((f32_to_f16(b) as u32) << 16)
}

#[inline]
fn f32_to_snorm16(v: f32) -> u16 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16
}

#[inline]
fn pack2_snorm16(a: f32, b: f32) -> u32 {
    (f32_to_snorm16(a) as u32) | ((f32_to_snorm16(b) as u32) << 16)
}

#[inline]
fn weld_key(p: Vec3) -> [i32; 3] {
    [(p.x * WELD_SCALE).round() as i32, (p.y * WELD_SCALE).round() as i32, (p.z * WELD_SCALE).round() as i32]
}

#[inline]
fn edge_subdiv_for_len(len: f32) -> u32 {
    if len <= TARGET_EDGE {
        1
    } else {
        (len / TARGET_EDGE).ceil().clamp(2.0, MAX_SUBDIV as f32) as u32
    }
}

/// Physical GPU displacement peak amplitude (in game units) for a qualifying opaque material.
fn gpu_disp_amplitude(mat: &MaterialData, tex_path: &str) -> f32 {
    let Some(sf) = mat.surface() else { return 0.0 };
    if sf.pom < 0.018 {
        return 0.0;
    }
    let p = tex_path.to_ascii_lowercase();
    let file = p.rsplit('/').next().unwrap_or(&p);
    if p.is_empty()
        || file.contains("glace")
        || file.contains("ice")
        || file.contains("mirror")
        || file.contains("vitrail")
        || file.contains("glass")
        || file.contains("sign")
        || file.contains("poster")
        || file.contains("wanted")
        || file.contains("tableau")
        || file.contains("paint")
        || file.contains("carpet")
        || file.contains("tapis")
        || file.contains("cloth")
        || file.contains("door")
        || file.contains("porte")
        || file.contains("window")
        || file.contains("fenetre")
        || file.contains("target")
        || file.contains("cible")
        || file.contains("sky")
        || file.contains("ciel")
        || file.contains("fond")
    {
        return 0.0;
    }
    if sf.pom >= 0.025 {
        // Bricks, carved masonry, stone walls, bark, planks, temple tiles
        0.28
    } else {
        // Rocks, cliffs, dirt, cobblestones, snow, general terrain
        0.20
    }
}

fn is_qualifying_draw(
    d: &DrawData,
    draw_idx: usize,
    mover_draws: &HashSet<usize>,
    cloth_draws: &HashSet<usize>,
    materials: &[MaterialData],
    textures: &[TextureSlot],
) -> f32 {
    if d.initially_hidden || d.is_flame || d.is_cauldron_legacy || d.modern_only || d.reflection_only {
        return 0.0;
    }
    if mover_draws.contains(&draw_idx) || cloth_draws.contains(&draw_idx) {
        return 0.0;
    }
    let mat_idx = d.diamond_material.unwrap_or(d.material);
    let Some(mat) = materials.get(mat_idx) else { return 0.0 };
    if mat.sector_fog == SectorFogOverride::None
        || mat.glitch_wall
        || mat.foliage().is_some()
        || mat.cloth().is_some()
        || mat.water().is_some()
        || mat.crystal().is_some()
        || mat.glass().is_some()
        || mat.bubble().is_some()
        || mat.gold().is_some()
        || mat.cobweb().is_some()
        || mat.liquid_glass().is_some()
        || mat.reflective()
        || mat.additive
        || mat.weighted
    {
        return 0.0;
    }
    if blend_of(mat, textures, true) != Blend::Opaque {
        return 0.0;
    }
    let tex_path = mat
        .layers
        .first()
        .and_then(|l| textures.get(l.texture))
        .map(|t| t.path.as_str())
        .unwrap_or("");
    gpu_disp_amplitude(mat, tex_path)
}

/// Builds per-level GPU displacement chunks and spatially reorders qualifying
/// draws' modern vertices inside `gpu_static_verts` (in-place, preserving every
/// `DrawData` vertex range 1-to-1) so inactive chunks draw directly from the
/// static vertex buffer with zero double-draws.
pub fn build_scene_displace(
    device: &wgpu::Device,
    data: &LevelSceneData,
    gpu_static_verts: &mut [GpuVertex],
    mover_draws: &HashSet<usize>,
    cloth_draws: &HashSet<usize>,
) -> SceneDisplace {
    let draw_count = data.draws.len();
    let amps: Vec<f32> = data
        .draws
        .iter()
        .enumerate()
        .map(|(i, d)| is_qualifying_draw(d, i, mover_draws, cloth_draws, &data.materials, &data.textures))
        .collect();
    if amps.iter().all(|&a| a <= 0.0) {
        return SceneDisplace::empty(draw_count);
    }

    // Collect coplanar additive/alpha decals (e.g. glowing stone runes) so host stone
    // beneath them stays pinned flush without z-fighting.
    struct DecalTri {
        lo: Vec3,
        hi: Vec3,
        normal: Vec3,
        plane_d: f32,
    }
    const DECAL_CELL: f32 = 4.0;
    let mut decal_tris: Vec<DecalTri> = Vec::new();
    let mut decal_grid: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for d in &data.draws {
        if d.initially_hidden || d.is_flame || d.is_cauldron_legacy || d.modern_only || d.reflection_only {
            continue;
        }
        let Some(mat) = data.materials.get(d.material) else { continue };
        if mat.sector_fog == SectorFogOverride::None || mat.water().is_some() || mat.reflective() || mat.foliage().is_some() {
            continue;
        }
        if !matches!(blend_of(mat, &data.textures, true), Blend::Additive | Blend::Alpha) {
            continue;
        }
        if (Vec3::from(d.hi) - Vec3::from(d.lo)).max_element() > 65.0 {
            continue;
        }
        let range = d.vertices.start as usize..(d.vertices.end as usize).min(data.vertices.len());
        for tri in data.vertices[range].chunks_exact(3) {
            let p0 = Vec3::from(tri[0].position);
            let p1 = Vec3::from(tri[1].position);
            let p2 = Vec3::from(tri[2].position);
            let n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
            if n.length_squared() < 0.5 {
                continue;
            }
            let lo = p0.min(p1).min(p2) - Vec3::splat(0.16);
            let hi = p0.max(p1).max(p2) + Vec3::splat(0.16);
            let idx = decal_tris.len();
            decal_tris.push(DecalTri { lo, hi, normal: n, plane_d: n.dot(p0) });
            let c0 = (lo / DECAL_CELL).floor().as_ivec3();
            let c1 = (hi / DECAL_CELL).floor().as_ivec3();
            if (c1.x - c0.x) <= 6 && (c1.y - c0.y) <= 6 && (c1.z - c0.z) <= 6 {
                for gz in c0.z..=c1.z {
                    for gy in c0.y..=c1.y {
                        for gx in c0.x..=c1.x {
                            decal_grid.entry([gx, gy, gz]).or_default().push(idx);
                        }
                    }
                }
            }
        }
    }

    // Pass 1: Weld positions & edges across ALL qualifying draws so shared seams/creases/boundaries
    // lock consistently everywhere.
    struct WeldInfo {
        normal_sum: Vec3,
        first_mat: usize,
        locked: bool,
    }
    struct EdgeInfo {
        count: u16,
        first_n: Vec3,
        min_dot: f32,
        first_mat: usize,
        uv_lo: Vec2,
        uv_hi: Vec2,
        seam: bool,
    }

    let mut weld_map: HashMap<[i32; 3], u32> = HashMap::new();
    let mut welds: Vec<WeldInfo> = Vec::new();
    let mut edges: HashMap<(u32, u32), EdgeInfo> = HashMap::new();

    for (di, d) in data.draws.iter().enumerate() {
        if amps[di] <= 0.0 {
            continue;
        }
        let range = d.modern_vertices.clone().unwrap_or_else(|| d.vertices.clone());
        let start = range.start as usize;
        let end = (range.end as usize).min(data.vertices.len());
        if end <= start + 2 {
            continue;
        }
        let mat_idx = d.diamond_material.unwrap_or(d.material);
        for tri in data.vertices[start..end].chunks_exact(3) {
            let ps = [Vec3::from(tri[0].position), Vec3::from(tri[1].position), Vec3::from(tri[2].position)];
            let uvs = [Vec2::from(tri[0].uv0), Vec2::from(tri[1].uv0), Vec2::from(tri[2].uv0)];
            let fn_area = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
            let area2 = fn_area.length();
            if area2 <= 1e-7 {
                continue;
            }
            let fn_unit = fn_area / area2;

            let mut decal_pinned = false;
            if !decal_grid.is_empty() {
                let tlo = ps[0].min(ps[1]).min(ps[2]);
                let thi = ps[0].max(ps[1]).max(ps[2]);
                let c0 = (tlo / DECAL_CELL).floor().as_ivec3();
                let c1 = (thi / DECAL_CELL).floor().as_ivec3();
                'ds: for gz in c0.z..=c1.z {
                    for gy in c0.y..=c1.y {
                        for gx in c0.x..=c1.x {
                            if let Some(list) = decal_grid.get(&[gx, gy, gz]) {
                                for &didx in list {
                                    let dt = &decal_tris[didx];
                                    if thi.x < dt.lo.x || tlo.x > dt.hi.x || thi.y < dt.lo.y || tlo.y > dt.hi.y || thi.z < dt.lo.z || tlo.z > dt.hi.z {
                                        continue;
                                    }
                                    let cen = (ps[0] + ps[1] + ps[2]) * (1.0 / 3.0);
                                    if fn_unit.dot(dt.normal).abs() > 0.88 && (dt.normal.dot(cen) - dt.plane_d).abs() < 0.20 {
                                        decal_pinned = true;
                                        break 'ds;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let mut g = [0u32; 3];
            for k in 0..3 {
                let id = *weld_map.entry(weld_key(ps[k])).or_insert_with(|| {
                    let next = welds.len() as u32;
                    welds.push(WeldInfo { normal_sum: Vec3::ZERO, first_mat: mat_idx, locked: false });
                    next
                });
                g[k] = id;
                let w = &mut welds[id as usize];
                w.normal_sum += fn_area;
                if w.first_mat != mat_idx || decal_pinned {
                    w.locked = true;
                }
            }
            for &(a, b) in &[(0usize, 1usize), (1, 2), (2, 0)] {
                let (ga, gb) = (g[a], g[b]);
                if ga == gb {
                    continue;
                }
                let (key, uva, uvb) = if ga < gb { ((ga, gb), uvs[a], uvs[b]) } else { ((gb, ga), uvs[b], uvs[a]) };
                edges
                    .entry(key)
                    .and_modify(|e| {
                        e.count = e.count.saturating_add(1);
                        e.min_dot = e.min_dot.min(e.first_n.dot(fn_unit).clamp(-1.0, 1.0));
                        if e.first_mat != mat_idx
                            || (e.uv_lo - uva).length_squared() > 1e-4
                            || (e.uv_hi - uvb).length_squared() > 1e-4
                            || decal_pinned
                        {
                            e.seam = true;
                        }
                    })
                    .or_insert(EdgeInfo {
                        count: 1,
                        first_n: fn_unit,
                        min_dot: 1.0,
                        first_mat: mat_idx,
                        uv_lo: uva,
                        uv_hi: uvb,
                        seam: decal_pinned,
                    });
            }
        }
    }

    // Propagate locked edge endpoints to weld vertex locks.
    let mut locked_edges: HashSet<(u32, u32)> = HashSet::new();
    for (&(ga, gb), e) in &edges {
        if e.count != 2 || e.min_dot <= CREASE_COS || e.seam {
            locked_edges.insert((ga, gb));
            welds[ga as usize].locked = true;
            welds[gb as usize].locked = true;
        }
    }
    let weld_wn: Vec<Vec3> = welds.iter().map(|w| w.normal_sum.normalize_or(Vec3::Z)).collect();

    // Pass 2: Partition each qualifying draw into compact `<= 8u` spatial chunks
    // (capped at `MAX_CHUNK_OUT_VERTS` each so dense rooms never skip chunks),
    // reorder its slice in `gpu_static_verts` by chunk, and build `DispInputTri` entries.
    let mut all_tris: Vec<DispInputTri> = Vec::new();
    let mut chunks: Vec<DispChunk> = Vec::new();
    let mut draw_chunks: Vec<Range<usize>> = vec![0..0; draw_count];

    for (di, d) in data.draws.iter().enumerate() {
        let amp = amps[di];
        if amp <= 0.0 {
            continue;
        }
        let range = d.modern_vertices.clone().unwrap_or_else(|| d.vertices.clone());
        let start = range.start as usize;
        let end = (range.end as usize).min(data.vertices.len()).min(gpu_static_verts.len());
        let tri_len = (end.saturating_sub(start)) / 3;
        if tri_len == 0 {
            continue;
        }
        let src_verts = &data.vertices[start..start + tri_len * 3];

        let ext = Vec3::from(d.hi) - Vec3::from(d.lo);
        let split_cells = ext.max_element() > CHUNK_CELL * 1.15 && tri_len > 16;
        let mut cell_buckets: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
        for ti in 0..tri_len {
            let key = if split_cells {
                let p0 = Vec3::from(src_verts[ti * 3].position);
                let p1 = Vec3::from(src_verts[ti * 3 + 1].position);
                let p2 = Vec3::from(src_verts[ti * 3 + 2].position);
                let cen = (p0 + p1 + p2) * (1.0 / 3.0);
                (cen / CHUNK_CELL).floor().as_ivec3().to_array()
            } else {
                [0, 0, 0]
            };
            cell_buckets.entry(key).or_default().push(ti);
        }

        let mut ordered_keys: Vec<[i32; 3]> = cell_buckets.keys().copied().collect();
        ordered_keys.sort_unstable();

        let mut reordered_gpu: Vec<GpuVertex> = Vec::with_capacity(tri_len * 3);
        let chunk_range_start = chunks.len();
        let mut cursor_v = start as u32;

        for key in ordered_keys {
            let tri_indices = &cell_buckets[&key];
            let mut static_start = cursor_v;
            let mut tri_start = all_tris.len() as u32;
            let mut out_offset_in_chunk = 0u32;
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);

            let flush_chunk = |chunks: &mut Vec<DispChunk>,
                               static_start: u32,
                               cursor_v: u32,
                               tri_start: u32,
                               all_tris_len: usize,
                               out_verts: u32,
                               lo: Vec3,
                               hi: Vec3| {
                let tri_count = all_tris_len as u32 - tri_start;
                if tri_count > 0 && out_verts > 0 {
                    chunks.push(DispChunk {
                        draw_idx: di,
                        static_verts: static_start..cursor_v,
                        tri_start,
                        tri_count,
                        out_verts,
                        lo,
                        hi,
                        sector: d.sector,
                    });
                }
            };

            for &ti in tri_indices {
                let v = [src_verts[ti * 3], src_verts[ti * 3 + 1], src_verts[ti * 3 + 2]];
                let ps = [Vec3::from(v[0].position), Vec3::from(v[1].position), Vec3::from(v[2].position)];
                let area2 = (ps[1] - ps[0]).cross(ps[2] - ps[0]).length();
                if area2 <= 1e-7 {
                    for vk in &v {
                        reordered_gpu.push(GpuVertex::from_vertex(vk));
                    }
                    cursor_v += 3;
                    continue;
                }

                let l01 = (ps[1] - ps[0]).length();
                let l12 = (ps[2] - ps[1]).length();
                let l20 = (ps[0] - ps[2]).length();
                let alt0 = if l12 > 1e-5 { area2 / l12 } else { 0.0 };
                let alt1 = if l20 > 1e-5 { area2 / l20 } else { 0.0 };
                let alt2 = if l01 > 1e-5 { area2 / l01 } else { 0.0 };
                let min_alt = alt0.min(alt1).min(alt2);

                let g: [u32; 3] = std::array::from_fn(|k| weld_map.get(&weld_key(ps[k])).copied().unwrap_or(0));
                let is_el = |a: u32, b: u32| -> bool {
                    let k = if a < b { (a, b) } else { (b, a) };
                    a == b || locked_edges.contains(&k)
                };
                let el01 = is_el(g[0], g[1]);
                let el12 = is_el(g[1], g[2]);
                let el20 = is_el(g[2], g[0]);
                let vl: [f32; 3] = std::array::from_fn(|k| if welds.get(g[k] as usize).is_none_or(|w| w.locked) { 1.0 } else { 0.0 });

                // Locked edges have 0 displacement everywhere, so `s = 1` along them stays 100% crack-free
                // and eliminates wasted 12×12 subdivision on thin architectural bevel strips!
                let s01 = if el01 { 1 } else { edge_subdiv_for_len(l01) };
                let s12 = if el12 { 1 } else { edge_subdiv_for_len(l12) };
                let s20 = if el20 { 1 } else { edge_subdiv_for_len(l20) };
                // Even if all 3 edges are locked creases, still subdivide the interior of large wall panels.
                let interior_m = if min_alt > 0.16 {
                    edge_subdiv_for_len(l01.max(l12).max(l20))
                } else {
                    1
                };
                let m = s01.max(s12).max(s20).max(interior_m);
                let tri_out_verts = m * m * 3;

                // Split dense cells into sub-chunks cleanly before adding this triangle.
                if out_offset_in_chunk > 0 && out_offset_in_chunk + tri_out_verts > MAX_CHUNK_OUT_VERTS {
                    flush_chunk(&mut chunks, static_start, cursor_v, tri_start, all_tris.len(), out_offset_in_chunk, lo, hi);
                    static_start = cursor_v;
                    tri_start = all_tris.len() as u32;
                    out_offset_in_chunk = 0;
                    lo = Vec3::splat(f32::INFINITY);
                    hi = Vec3::splat(f32::NEG_INFINITY);
                }

                for vk in &v {
                    reordered_gpu.push(GpuVertex::from_vertex(vk));
                }
                cursor_v += 3;
                for p in ps {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }

                let wn: [Vec3; 3] = std::array::from_fn(|k| weld_wn.get(g[k] as usize).copied().unwrap_or(Vec3::Z));
                let fn_unit = (ps[1] - ps[0]).cross(ps[2] - ps[0]) / area2;
                let sn: [Vec3; 3] = std::array::from_fn(|k| {
                    let n = Vec3::from(v[k].normal);
                    if n.length_squared() > 0.25 { n.normalize() } else { fn_unit }
                });
                let pack_v = |vk: &Vertex| [pack2_f16(vk.color[0], vk.color[1]), pack2_f16(vk.color[2], vk.color[3])];
                let c0 = pack_v(&v[0]);
                let c1 = pack_v(&v[1]);
                let c2 = pack_v(&v[2]);
                let packed_s = s01 | (s12 << 8) | (s20 << 16) | (m << 24);

                all_tris.push(DispInputTri {
                    p0: [ps[0].x, ps[0].y, ps[0].z, vl[0]],
                    p1: [ps[1].x, ps[1].y, ps[1].z, vl[1]],
                    p2: [ps[2].x, ps[2].y, ps[2].z, vl[2]],
                    wn01: [
                        pack2_snorm16(wn[0].x, wn[0].y),
                        pack2_snorm16(wn[0].z, if el01 { 1.0 } else { 0.0 }),
                        pack2_snorm16(wn[1].x, wn[1].y),
                        pack2_snorm16(wn[1].z, if el12 { 1.0 } else { 0.0 }),
                    ],
                    wn2_sn0: [
                        pack2_snorm16(wn[2].x, wn[2].y),
                        pack2_snorm16(wn[2].z, if el20 { 1.0 } else { 0.0 }),
                        pack2_snorm16(sn[0].x, sn[0].y),
                        pack2_snorm16(sn[0].z, 0.0),
                    ],
                    sn12: [
                        pack2_snorm16(sn[1].x, sn[1].y),
                        pack2_snorm16(sn[1].z, 0.0),
                        pack2_snorm16(sn[2].x, sn[2].y),
                        pack2_snorm16(sn[2].z, 0.0),
                    ],
                    alts_amp: [alt0, alt1, alt2, amp],
                    uv0: [v[0].uv0[0], v[0].uv0[1], v[0].uv1[0], v[0].uv1[1]],
                    uv1: [v[1].uv0[0], v[1].uv0[1], v[1].uv1[0], v[1].uv1[1]],
                    uv2: [v[2].uv0[0], v[2].uv0[1], v[2].uv1[0], v[2].uv1[1]],
                    col01: [c0[0], c0[1], c1[0], c1[1]],
                    col2_w01: [
                        c2[0],
                        c2[1],
                        pack2_f16(v[0].weights[0], v[0].weights[1]),
                        pack2_f16(v[1].weights[0], v[1].weights[1]),
                    ],
                    w2_info: [pack2_f16(v[2].weights[0], v[2].weights[1]), out_offset_in_chunk, packed_s, 0],
                });
                out_offset_in_chunk += tri_out_verts;
            }

            flush_chunk(&mut chunks, static_start, cursor_v, tri_start, all_tris.len(), out_offset_in_chunk, lo, hi);
        }

        if reordered_gpu.len() == tri_len * 3 {
            gpu_static_verts[start..start + tri_len * 3].copy_from_slice(&reordered_gpu);
            draw_chunks[di] = chunk_range_start..chunks.len();
        }
    }

    if all_tris.is_empty() {
        return SceneDisplace::empty(draw_count);
    }

    let input_bytes = (all_tris.len() * std::mem::size_of::<DispInputTri>()) as u64;
    let input_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("gpu displace input tris"),
        contents: bytemuck::cast_slice(&all_tris),
        usage: wgpu::BufferUsages::STORAGE,
    });
    SceneDisplace { input_buffer: Some(input_buffer), input_bytes, chunks, draw_chunks }
}

pub struct DisplacePass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    params_buf: wgpu::Buffer,
    output_buf: Option<wgpu::Buffer>,
    cached_bg: Option<(u64, wgpu::BindGroup)>,
    active: Vec<ActiveDispChunk>,
    chunk_active_mask: Vec<bool>,
}

impl DisplacePass {
    pub fn new(device: &wgpu::Device, material_layout: &wgpu::BindGroupLayout) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gpu displace"),
            source: wgpu::ShaderSource::Wgsl(include_str!("displace.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gpu displace layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<DispParams>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gpu displace pipeline layout"),
            bind_group_layouts: &[Some(&layout), Some(material_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("gpu displace pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu displace params"),
            size: PARAMS_STRIDE * MAX_DISPATCHES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipeline,
            params_buf,
            output_buf: None,
            cached_bg: None,
            active: Vec::with_capacity(64),
            chunk_active_mask: Vec::new(),
        }
    }

    pub fn release_targets(&mut self) {
        self.output_buf = None;
        self.cached_bg = None;
        self.active.clear();
        self.chunk_active_mask.clear();
    }

    pub fn vram_bytes(&self) -> u64 {
        let out_bytes = self
            .output_buf
            .as_ref()
            .map_or(0, |_| MAX_OUTPUT_VERTS as u64 * std::mem::size_of::<GpuVertex>() as u64);
        out_bytes + PARAMS_STRIDE * MAX_DISPATCHES as u64
    }

    pub fn is_chunk_active(&self, chunk_idx: usize) -> bool {
        self.chunk_active_mask.get(chunk_idx).copied().unwrap_or(false)
    }

    pub fn has_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Selects nearby visible high-relief chunks (`< 21u` from `eye`) and runs the GPU
    /// normal-displacement compute shader to populate `output_buf` before the opaque pass.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_and_dispatch(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &LevelScene,
        eye: Vec3,
        frustum: &Frustum,
        vis: Option<&VisibleSectors>,
        time: f32,
        enabled: bool,
    ) {
        self.active.clear();
        let disp = scene.displace_data();
        if self.chunk_active_mask.len() != disp.chunks.len() {
            self.chunk_active_mask.resize(disp.chunks.len(), false);
        } else {
            self.chunk_active_mask.fill(false);
        }

        if !enabled || !scene.modern() || disp.input_buffer.is_none() || disp.chunks.is_empty() {
            if !enabled {
                self.release_targets();
            }
            return;
        }

        let mut candidates: Vec<(f32, usize)> = Vec::new();
        let r2 = CHUNK_ACTIVE_DIST * CHUNK_ACTIVE_DIST;
        for (ci, ch) in disp.chunks.iter().enumerate() {
            let draw = &scene.draws[ch.draw_idx];
            if draw.vertices.is_empty() {
                continue;
            }
            if let (Some(set), Some(sec)) = (vis, ch.sector) {
                if !set.contains(sec) {
                    continue;
                }
            }
            let closest = eye.clamp(ch.lo, ch.hi);
            let d2 = closest.distance_squared(eye);
            if d2 > r2 {
                continue;
            }
            if !frustum.intersects_aabb(ch.lo - Vec3::splat(0.35), ch.hi + Vec3::splat(0.35)) {
                continue;
            }
            candidates.push((d2, ci));
        }
        if candidates.is_empty() {
            return;
        }
        candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

        let mut out_cursor = 0u32;
        for (_, ci) in candidates {
            if self.active.len() >= MAX_DISPATCHES {
                break;
            }
            let ch = &disp.chunks[ci];
            if out_cursor + ch.out_verts > MAX_OUTPUT_VERTS {
                continue;
            }
            let draw = &scene.draws[ch.draw_idx];
            self.chunk_active_mask[ci] = true;
            self.active.push(ActiveDispChunk {
                material: draw.material,
                cull: draw.cull,
                tri_start: ch.tri_start,
                tri_count: ch.tri_count,
                out_start: out_cursor,
                out_count: ch.out_verts,
            });
            out_cursor += ch.out_verts;
        }

        if self.active.is_empty() {
            return;
        }

        if self.output_buf.is_none() {
            self.output_buf = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gpu displace output verts"),
                size: MAX_OUTPUT_VERTS as u64 * std::mem::size_of::<GpuVertex>() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            }));
            self.cached_bg = None;
        }

        let scene_id = scene.scene_id();
        let need_bg = self.cached_bg.as_ref().is_none_or(|(id, _)| *id != scene_id);
        if need_bg {
            let input_buf = disp.input_buffer.as_ref().unwrap();
            let output_buf = self.output_buf.as_ref().unwrap();
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gpu displace bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.params_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(std::mem::size_of::<DispParams>() as u64),
                        }),
                    },
                    wgpu::BindGroupEntry { binding: 1, resource: input_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: output_buf.as_entire_binding() },
                ],
            });
            self.cached_bg = Some((scene_id, bg));
        }

        let mut param_bytes = vec![0u8; self.active.len() * PARAMS_STRIDE as usize];
        for (slot, a) in self.active.iter().enumerate() {
            let p = DispParams {
                eye_fade: [eye.x, eye.y, eye.z, DISP_FADE_END],
                taper: [DISP_FADE_START, SEAM_TAPER_WORLD, 0.58, 0.0],
                counts: [a.tri_start, a.tri_count, a.out_start, MAX_OUTPUT_VERTS],
            };
            let off = slot * PARAMS_STRIDE as usize;
            let raw = bytemuck::bytes_of(&p);
            param_bytes[off..off + raw.len()].copy_from_slice(raw);
        }
        queue.write_buffer(&self.params_buf, 0, &param_bytes);

        let bg = &self.cached_bg.as_ref().unwrap().1;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("gpu displace"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        for (slot, a) in self.active.iter().enumerate() {
            let dyn_off = (slot as u32) * (PARAMS_STRIDE as u32);
            pass.set_bind_group(0, bg, &[dyn_off]);
            pass.set_bind_group(1, scene.materials[a.material].bind_group(time), &[]);
            pass.dispatch_workgroups(a.tri_count, 1, 1);
        }
    }

    /// Draws all GPU-displaced chunks inside the active opaque render pass.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &HashMap<PipelineKey, wgpu::RenderPipeline>,
        shadow: &wgpu::BindGroup,
        scene: &LevelScene,
        samples: u32,
        time: f32,
    ) {
        let Some(out_buf) = self.output_buf.as_ref() else { return };
        if self.active.is_empty() {
            return;
        }
        pass.set_bind_group(2, shadow, &[]);
        pass.set_bind_group(3, &scene.lights.bind_group, &[]);
        pass.set_vertex_buffer(0, out_buf.slice(..));
        let mut cur_cull: Option<bool> = None;
        let mut cur_mat: Option<usize> = None;
        for a in &self.active {
            if cur_cull != Some(a.cull) {
                pass.set_pipeline(&pipelines[&(Blend::Opaque, a.cull, false, samples)]);
                cur_cull = Some(a.cull);
            }
            if cur_mat != Some(a.material) {
                pass.set_bind_group(1, scene.materials[a.material].bind_group(time), &[]);
                cur_mat = Some(a.material);
            }
            pass.draw(a.out_start..(a.out_start + a.out_count), 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disp_input_tri_and_params_layouts_match_wgsl() {
        assert_eq!(std::mem::size_of::<DispInputTri>(), 13 * 16);
        assert_eq!(std::mem::size_of::<DispParams>(), 48);
        assert!(PARAMS_STRIDE >= std::mem::size_of::<DispParams>() as u64);
    }

    /// Mirrors `displace.wgsl`'s canonical edge-snapped `m × m` grid math in Rust
    /// (including `m > max(s01, s12, s20)` for interior-subdivided locked wall panels)
    /// and verifies across `(s0, s1, s2, m)` that:
    /// 1. Every non-degenerate emitted sub-triangle preserves positive CCW area
    /// 2. Total emitted area equals the parent triangle area (zero holes/overlaps)
    /// 3. Shared edges produce bit-identical canonical vertices `0/s..s/s` regardless of `m`.
    #[test]
    fn canonical_edge_snapped_grid_is_watertight_and_positive_winding() {
        let p0 = Vec2::new(0.0, 0.0);
        let p1 = Vec2::new(2.7, 0.15);
        let p2 = Vec2::new(0.65, 2.3);
        let orig_area2 = (p1 - p0).perp_dot(p2 - p0);
        let row_start = |j: u32, m: u32| (j * (2 * m + 3 - j)) >> 1;
        let p_lt = |a: Vec2, b: Vec2| if a.x != b.x { a.x < b.x } else { a.y < b.y };

        let eval_grid = |s01: u32, s12: u32, s20: u32, m_req: u32| -> (u32, Vec<Vec2>) {
            let m = s01.max(s12).max(s20).max(m_req);
            let n = ((m + 1) * (m + 2)) >> 1;
            let mut g = vec![Vec2::ZERO; n as usize];
            for j in 0..=m {
                for i in 0..=(m - j) {
                    let k = m - i - j;
                    let pt = if i == 0 && j == 0 {
                        p0
                    } else if i == m && j == 0 {
                        p1
                    } else if i == 0 && j == m {
                        p2
                    } else if j == 0 {
                        let fwd = p_lt(p0, p1);
                        let idx = if fwd { i } else { m - i };
                        let q = (idx * s01 + (m >> 1)) / m;
                        let t = q as f32 / s01 as f32;
                        let (a, b) = if fwd { (p0, p1) } else { (p1, p0) };
                        a.lerp(b, t)
                    } else if k == 0 {
                        let fwd = p_lt(p1, p2);
                        let idx = if fwd { j } else { m - j };
                        let q = (idx * s12 + (m >> 1)) / m;
                        let t = q as f32 / s12 as f32;
                        let (a, b) = if fwd { (p1, p2) } else { (p2, p1) };
                        a.lerp(b, t)
                    } else if i == 0 {
                        let fwd = p_lt(p2, p0);
                        let idx = if fwd { k } else { m - k };
                        let q = (idx * s20 + (m >> 1)) / m;
                        let t = q as f32 / s20 as f32;
                        let (a, b) = if fwd { (p2, p0) } else { (p0, p2) };
                        a.lerp(b, t)
                    } else {
                        let inv = 1.0 / m as f32;
                        p0 * (k as f32 * inv) + p1 * (i as f32 * inv) + p2 * (j as f32 * inv)
                    };
                    g[(row_start(j, m) + i) as usize] = pt;
                }
            }
            (m, g)
        };

        for s01 in [1u32, 2, 3, 5, 8, 12] {
            for s12 in [1u32, 2, 4, 7, 12] {
                for s20 in [1u32, 3, 6, 12] {
                    for m_req in [1u32, 6, 12] {
                        let (m, g) = eval_grid(s01, s12, s20, m_req);
                        let sub_tris = m * m;
                        let mut sum_area2 = 0.0f32;
                        for st in 0..sub_tris {
                            let rem = sub_tris - 1 - st;
                            let mut r = ((rem as f32 + 0.001).sqrt().floor()) as u32;
                            if (r + 1) * (r + 1) <= rem {
                                r += 1;
                            }
                            if r * r > rem {
                                r -= 1;
                            }
                            let j = m - 1 - r;
                            let local = rem - r * r;
                            let i = local >> 1;
                            let is_down = (local & 1) == 1;
                            let r0 = row_start(j, m);
                            let r1 = row_start(j + 1, m);
                            let (a, b, c) = if !is_down {
                                (g[(r0 + i) as usize], g[(r0 + i + 1) as usize], g[(r1 + i) as usize])
                            } else {
                                (g[(r0 + i + 1) as usize], g[(r1 + i + 1) as usize], g[(r1 + i) as usize])
                            };
                            let area2 = (b - a).perp_dot(c - a);
                            assert!(area2 >= -1e-6, "flipped sub-tri for ({s01},{s12},{s20},m={m}): area2={area2}");
                            sum_area2 += area2;
                        }
                        assert!(
                            (sum_area2 - orig_area2).abs() < 1e-3,
                            "area mismatch for ({s01},{s12},{s20},m={m}): got {sum_area2}, expected {orig_area2}"
                        );

                        let mut uniq: Vec<[u32; 2]> = (0..=m)
                            .map(|i| {
                                let pt = g[i as usize];
                                [pt.x.to_bits(), pt.y.to_bits()]
                            })
                            .collect();
                        uniq.dedup();
                        assert_eq!(uniq.len(), (s01 + 1) as usize, "edge 01 must hit every canonical step 0..={s01}");
                    }
                }
            }
        }
    }
}
