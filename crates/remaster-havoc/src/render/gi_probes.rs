//! World-Space Surfel-Accelerated Ray-Traced 2-Cascade SH-L1 Irradiance Probe Clipmap
//! ("DDGI-Lite") powering Remaster Havoc's Experimental Real-Time Global Illumination.
//!
//! Architecture:
//! - Built once per level load (`SceneGiSurfels::upload`): area-weighted voxel clustering
//!   condenses static opaque level geometry into up to 16,384 oriented surfels indexed by
//!   a compact O(1) GPU 3D spatial hash table (`~900 KB` total VRAM).
//! - Each frame when `experimental_gi` is enabled, `GiProbePass::update` dispatches a
//!   lightweight compute shader (`gi_probes.wgsl`) updating a rotating slice of probes
//!   (256/frame on High, 512 on Ultra, full 4,096-probe burst on level load / teleport)
//!   across 2 camera-centered toroidal cascades (`16×16×8` × 2 = `4,096` probes, `~262 KB`
//!   VRAM in double-buffered `Rgba16Float` 3D textures).
//! - Each updated probe shoots 16 Fibonacci-sphere rays against nearby surfels, bouncing
//!   direct sunlight, live nearby `LightPass` dynamic point lights, baked/emissive surfaces,
//!   and previous-frame 2nd-bounce probe irradiance while rejecting trapped inside-wall
//!   probes and storing Chebychev radial-visibility moments to eliminate light leaks.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{IVec3, Vec3};

use super::level::LevelSceneData;
use super::lights::GpuLight;
use super::texture::AlphaUse;
use crate::settings::GraphicsQuality;

pub const CASCADE_W: u32 = 16;
pub const CASCADE_H: u32 = 16;
pub const CASCADE_D: u32 = 8;
pub const TOTAL_DEPTH: u32 = CASCADE_D * 2; // 16: z 0..8 = Cascade 0, z 8..16 = Cascade 1
pub const TOTAL_PROBES: u32 = CASCADE_W * CASCADE_H * TOTAL_DEPTH; // 4096

/// World spacing (units) between adjacent probes in Cascade 0 (local arena) and Cascade 1 (vista).
pub const C0_SPACING: f32 = 3.5;
pub const C1_SPACING: f32 = 10.5;
/// Surfel spatial-hash cell width (world units).
const SURFEL_CELL: f32 = 5.0;
const HASH_BUCKETS: usize = 16_384;
const MAX_SURFELS: usize = 16_384;
const MAX_ACTIVE_LIGHTS: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuGiSurfel {
    pub pos_radius: [f32; 4],
    pub normal_emissive: [f32; 4],
    pub albedo_baked: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuGiPointLight {
    pos_near: [f32; 4],
    color_far: [f32; 4],
    box_lo: [f32; 4],
    box_hi: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GiProbeUniform {
    pub c0_origin: [f32; 4],
    pub c1_origin: [f32; 4],
    pub c0_prev_burst: [f32; 4],
    pub c1_prev_slice: [f32; 4],
    pub sun_dir: [f32; 4],
    pub sun_color_lights: [f32; 4],
    pub sky_zenith_cell: [f32; 4],
    pub sky_horizon_div: [f32; 4],
}

/// Static level surfel cloud & O(1) spatial hash grid stored on the GPU per loaded level.
pub struct SceneGiSurfels {
    pub id: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub surfel_count: usize,
    surfel_buf: wgpu::Buffer,
    bucket_buf: wgpu::Buffer,
    index_buf: wgpu::Buffer,
}

static NEXT_GI_SCENE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn hash_cell(c: IVec3) -> usize {
    let ux = (c.x as u32).wrapping_mul(73_856_093);
    let uy = (c.y as u32).wrapping_mul(19_349_663);
    let uz = (c.z as u32).wrapping_mul(83_492_791);
    ((ux ^ uy ^ uz) as usize) & (HASH_BUCKETS - 1)
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes an average linear RGB base albedo for a loaded texture before CPU mips are freed.
/// Always samples mip 0 (full resolution) rather than the tail mip, because Ubisoft's original
/// 2003 `.gf` encoder frequently left corrupt `[X, 0, 0, 255]` or `[0, 0, 0, 255]` bytes in
/// the 1×1 tail mip level!
fn average_texture_linear_rgb(data: &super::texture::TextureData) -> Vec3 {
    if data.format != wgpu::TextureFormat::Rgba8Unorm && data.format != wgpu::TextureFormat::Rgba8UnormSrgb {
        return Vec3::splat(0.45);
    }
    let Some(rgba) = data.mips.first() else {
        return Vec3::splat(0.45);
    };
    let w = data.width.max(1) as usize;
    let h = data.height.max(1) as usize;
    let px = w.saturating_mul(h);
    if px == 0 || rgba.len() < px * 4 {
        return Vec3::splat(0.45);
    }
    let step = (px / 256).max(1);
    let mut sum = Vec3::ZERO;
    let mut wsum = 0.0f32;
    let mut i = 0;
    while i < px {
        let o = i * 4;
        let a = rgba[o + 3] as f32 * (1.0 / 255.0);
        if a > 0.15 {
            let r = srgb_to_linear(rgba[o] as f32 * (1.0 / 255.0));
            let g = srgb_to_linear(rgba[o + 1] as f32 * (1.0 / 255.0));
            let b = srgb_to_linear(rgba[o + 2] as f32 * (1.0 / 255.0));
            sum += Vec3::new(r, g, b) * a;
            wsum += a;
        }
        i += step;
    }
    if wsum > 1e-4 {
        (sum / wsum).clamp(Vec3::splat(0.03), Vec3::splat(1.0))
    } else {
        Vec3::splat(0.35)
    }
}

#[inline]
fn normal_octant(n: Vec3) -> u8 {
    let a = n.abs();
    if a.x >= a.y && a.x >= a.z {
        if n.x >= 0.0 { 0 } else { 1 }
    } else if a.y >= a.z {
        if n.y >= 0.0 { 2 } else { 3 }
    } else if n.z >= 0.0 {
        4
    } else {
        5
    }
}

struct SurfelAccum {
    pos_w: Vec3,
    norm_w: Vec3,
    albedo_w: Vec3,
    baked_w: f32,
    emissive_w: f32,
    area: f32,
}

/// CPU-prebuilt static world surfels & spatial hash table (computed on the
/// background level-loader thread so `LevelScene::upload` on the main thread
/// only performs 3 fast GPU buffer uploads).
pub struct GiSurfelBuildData {
    pub surfel_count: usize,
    pub surfels: Vec<GpuGiSurfel>,
    pub buckets: Vec<[u32; 2]>,
    pub indices: Vec<u32>,
}

/// Deferred CPU snapshot captured in <1 ms during `LevelScene::upload_with_options(..., false)`
/// so static RT/GI surfels can be built on demand if Experimental RT is enabled mid-level,
/// without blocking initial level load or keeping CPU texture mip chains alive.
pub struct GiSurfelLazySource {
    vertices: Vec<super::level::Vertex>,
    /// Filtered `(start_vertex, end_vertex, mat_albedo_linear, mat_emissive)` static opaque draws.
    draws: Vec<(usize, usize, Vec3, f32)>,
}

impl GiSurfelLazySource {
    /// Captures the static vertex buffer (`std::mem::take`) and filtered opaque draw metadata
    /// before `LevelScene::upload_with_options` frees CPU texture mip chains.
    pub fn capture(data: &mut LevelSceneData) -> Self {
        let mat_avg = compute_material_albedo_emissive(data);
        let draws = collect_surfel_draw_ranges(data, &mat_avg);
        let vertices = if draws.is_empty() {
            Vec::new()
        } else {
            std::mem::take(&mut data.vertices)
        };
        Self { vertices, draws }
    }

    /// Builds the full clustered surfel cloud & O(1) spatial hash grid, consuming and
    /// immediately releasing the retained static vertex buffer.
    #[allow(dead_code)]
    pub fn build(self) -> GiSurfelBuildData {
        build_surfels_from_draws(&self.vertices, &self.draws)
    }
}

fn compute_material_albedo_emissive(data: &LevelSceneData) -> Vec<(Vec3, f32)> {
    let mut tex_avg: Vec<Option<Vec3>> = vec![None; data.textures.len()];
    data.materials
        .iter()
        .map(|m| {
            let Some(l0) = m.layers.first() else {
                return (Vec3::splat(0.45), 0.0);
            };
            let tex = &data.textures[l0.texture];
            let avg = *tex_avg[l0.texture]
                .get_or_insert_with(|| average_texture_linear_rgb(&tex.data));
            let is_lava = m.water().is_some_and(|w| w.lava) && !m.additive;
            let is_stained_glass = tex.path.contains("vitrail") && !m.additive;
            let em = if is_stained_glass {
                0.82
            } else if is_lava {
                0.90
            } else if tex.light && !m.additive {
                0.65
            } else {
                0.0
            };
            (avg, em)
        })
        .collect()
}

fn collect_surfel_draw_ranges(
    data: &LevelSceneData,
    mat_avg: &[(Vec3, f32)],
) -> Vec<(usize, usize, Vec3, f32)> {
    let mut ranges = Vec::new();
    for d in &data.draws {
        if d.initially_hidden || d.modern_only || d.reflection_only || d.is_cauldron_legacy {
            continue;
        }
        let m = &data.materials[d.material];
        let Some(l0) = m.layers.first() else { continue };
        let tex = &data.textures[l0.texture];
        let is_lava = m.water().is_some_and(|w| w.lava) && !m.additive;
        let is_dry_mirror = m.water().is_some_and(|w| !w.lava && w.waves < 0.01) && !m.additive;
        let is_stained_glass = tex.path.contains("vitrail") && !m.additive;
        let skip = m.weighted
            || (m.water().is_some() && !is_lava && !is_dry_mirror)
            || (m.glass().is_some() && !is_stained_glass)
            || m.bubble().is_some()
            || m.shockwave().is_some()
            || m.rune_shield().is_some()
            || m.cobweb().is_some()
            || m.liquid_glass().is_some()
            || m.insect_wing().is_some()
            || m.additive
            || (!is_stained_glass && tex.transparent && tex.data.alpha == AlphaUse::Blend);
        if skip {
            continue;
        }
        let start = d.vertices.start as usize;
        let end = (d.vertices.end as usize).min(data.vertices.len());
        if end <= start {
            continue;
        }
        let (mat_albedo, mat_em) = mat_avg[d.material];
        ranges.push((start, end, mat_albedo, mat_em));
    }
    ranges
}

fn build_surfels_from_draws(
    vertices: &[super::level::Vertex],
    draws: &[(usize, usize, Vec3, f32)],
) -> GiSurfelBuildData {
    // Cluster static opaque triangles into `2.5u` world voxels × 6 cardinal normal buckets.
    const CLUSTER_CELL: f32 = 2.5;
    let inv_cluster = 1.0 / CLUSTER_CELL;
    let mut clusters: HashMap<(i32, i32, i32, u8), SurfelAccum> = HashMap::with_capacity(8192);

    for &(start, end, mat_albedo, mat_em) in draws {
        let clamped_end = end.min(vertices.len());
        if clamped_end <= start {
            continue;
        }
        for tri in vertices[start..clamped_end].chunks_exact(3) {
            let p0 = Vec3::from(tri[0].position);
            let p1 = Vec3::from(tri[1].position);
            let p2 = Vec3::from(tri[2].position);
            let cross = (p1 - p0).cross(p2 - p0);
            let area = cross.length() * 0.5;
            if area < 0.04 || !area.is_finite() {
                continue;
            }
            let n = cross / (area * 2.0);
            let center = (p0 + p1 + p2) * (1.0 / 3.0);
            let vc = (Vec3::from_slice(&tri[0].color[..3])
                + Vec3::from_slice(&tri[1].color[..3])
                + Vec3::from_slice(&tri[2].color[..3]))
                * (1.0 / 3.0);
            let v_lin = Vec3::new(srgb_to_linear(vc.x), srgb_to_linear(vc.y), srgb_to_linear(vc.z));
            // Peak linear channel preserves strongly chromatic baked lights (emerald cave walls,
            // cobalt cliffs, warm lanterns) without crushing blue/red channels via Rec.709 weights.
            let baked_peak = v_lin.max_element().clamp(0.02, 2.0);
            let tint = (v_lin / baked_peak.max(0.08)).clamp(Vec3::splat(0.08), Vec3::ONE);
            let alb = (mat_albedo * tint).clamp(Vec3::splat(0.03), Vec3::ONE);

            let key = (
                (center.x * inv_cluster).floor() as i32,
                (center.y * inv_cluster).floor() as i32,
                (center.z * inv_cluster).floor() as i32,
                normal_octant(n),
            );
            clusters
                .entry(key)
                .and_modify(|e| {
                    e.pos_w += center * area;
                    e.norm_w += n * area;
                    e.albedo_w += alb * area;
                    e.baked_w += baked_peak * area;
                    e.emissive_w += mat_em * area;
                    e.area += area;
                })
                .or_insert(SurfelAccum {
                    pos_w: center * area,
                    norm_w: n * area,
                    albedo_w: alb * area,
                    baked_w: baked_peak * area,
                    emissive_w: mat_em * area,
                    area,
                });
        }
    }

    let mut ranked: Vec<(f32, GpuGiSurfel)> = clusters
        .into_values()
        .filter_map(|c| {
            if c.area <= 0.08 {
                return None;
            }
            let inv_a = 1.0 / c.area;
            let pos = c.pos_w * inv_a;
            let n = (c.norm_w * inv_a).normalize_or_zero();
            if n == Vec3::ZERO {
                return None;
            }
            let alb = (c.albedo_w * inv_a).clamp(Vec3::splat(0.03), Vec3::ONE);
            let baked = (c.baked_w * inv_a).clamp(0.02, 2.0);
            let em = (c.emissive_w * inv_a).clamp(0.0, 1.5);
            let radius = (c.area / std::f32::consts::PI).sqrt().clamp(0.55, 2.05);
            // Rank strictly by surface area so solid wall/floor/ceiling occluders NEVER get
            // evicted from spatial hash buckets by small emissive surfaces behind walls!
            let score = c.area;
            Some((
                score,
                GpuGiSurfel {
                    pos_radius: [pos.x, pos.y, pos.z, radius],
                    normal_emissive: [n.x, n.y, n.z, em],
                    albedo_baked: [alb.x, alb.y, alb.z, baked],
                },
            ))
        })
        .collect();

    if ranked.len() > MAX_SURFELS {
        ranked.select_nth_unstable_by(MAX_SURFELS, |a, b| b.0.total_cmp(&a.0));
        ranked.truncate(MAX_SURFELS);
    }

    let mut surfels: Vec<GpuGiSurfel> = ranked.into_iter().map(|(_, s)| s).collect();
    let surfel_count = surfels.len();
    if surfels.is_empty() {
        surfels.push(GpuGiSurfel::zeroed());
    }

    // Build O(1) spatial hash buckets (`SURFEL_CELL = 5.0u`)
    let mut bucket_lists: Vec<Vec<u32>> = vec![Vec::new(); HASH_BUCKETS];
    let inv_cell = 1.0 / SURFEL_CELL;
    for (i, s) in surfels.iter().enumerate().take(surfel_count) {
        let c = IVec3::new(
            (s.pos_radius[0] * inv_cell).floor() as i32,
            (s.pos_radius[1] * inv_cell).floor() as i32,
            (s.pos_radius[2] * inv_cell).floor() as i32,
        );
        let h = hash_cell(c);
        if bucket_lists[h].len() < 12 {
            bucket_lists[h].push(i as u32);
        }
    }

    let mut buckets: Vec<[u32; 2]> = Vec::with_capacity(HASH_BUCKETS);
    let mut indices: Vec<u32> = Vec::with_capacity(surfel_count.max(1));
    for list in &bucket_lists {
        let start = indices.len() as u32;
        let cnt = list.len() as u32;
        indices.extend_from_slice(list);
        buckets.push([start, cnt]);
    }
    if indices.is_empty() {
        indices.push(0);
    }

    GiSurfelBuildData { surfel_count, surfels, buckets, indices }
}

impl GiSurfelBuildData {
    /// Extracts clustered static surfels + O(1) spatial hash grid on CPU (safe on worker threads).
    pub fn build(data: &LevelSceneData) -> Self {
        let mat_avg = compute_material_albedo_emissive(data);
        let draws = collect_surfel_draw_ranges(data, &mat_avg);
        build_surfels_from_draws(&data.vertices, &draws)
    }
}

impl SceneGiSurfels {
    /// Creates an empty placeholder surfel cloud with tiny 1-element dummy storage buffers
    /// (`surfel_count: 0`, zero logging spam, <0.1 ms) for levels loaded with Experimental RT off.
    pub fn empty(device: &wgpu::Device) -> Self {
        let surfel_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi surfels empty"),
            contents: bytemuck::bytes_of(&GpuGiSurfel::zeroed()),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let bucket_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi surfel buckets empty"),
            contents: bytemuck::cast_slice(&vec![[0u32; 2]; HASH_BUCKETS]),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi surfel indices empty"),
            contents: bytemuck::bytes_of(&0u32),
            usage: wgpu::BufferUsages::STORAGE,
        });
        Self {
            id: NEXT_GI_SCENE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            surfel_count: 0,
            surfel_buf,
            bucket_buf,
            index_buf,
        }
    }

    /// Uploads pre-built CPU surfels + spatial hash grid to GPU storage buffers.
    pub fn upload_prebuilt(device: &wgpu::Device, prebuilt: GiSurfelBuildData) -> Self {
        let surfel_count = prebuilt.surfel_count;
        let surfels = prebuilt.surfels;
        let buckets = prebuilt.buckets;
        let indices = prebuilt.indices;
        let surfel_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi surfels"),
            contents: bytemuck::cast_slice(&surfels),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let bucket_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi surfel buckets"),
            contents: bytemuck::cast_slice(&buckets),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi surfel indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::STORAGE,
        });

        log::info!(
            "gi_probes: clustered {} static surfels ({} hash entries, {:.1} KB GPU)",
            surfel_count,
            indices.len(),
            (surfels.len() * std::mem::size_of::<GpuGiSurfel>()
                + buckets.len() * 8
                + indices.len() * 4) as f32
                / 1024.0
        );

        Self {
            id: NEXT_GI_SCENE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            surfel_count,
            surfel_buf,
            bucket_buf,
            index_buf,
        }
    }

    /// Builds and uploads the level's static surfel cache + O(1) spatial hash grid once at level load.
    pub fn upload(device: &wgpu::Device, data: &LevelSceneData) -> Self {
        Self::upload_prebuilt(device, GiSurfelBuildData::build(data))
    }
}

struct ProbeVolumePair {
    _sh_r: [wgpu::Texture; 2],
    _sh_g: [wgpu::Texture; 2],
    _sh_b: [wgpu::Texture; 2],
    _meta: [wgpu::Texture; 2],
    sh_r_views: [wgpu::TextureView; 2],
    sh_g_views: [wgpu::TextureView; 2],
    sh_b_views: [wgpu::TextureView; 2],
    meta_views: [wgpu::TextureView; 2],
    sampler: wgpu::Sampler,
    /// Compute bind groups for group 1: `[0]` reads ping=0 / writes ping=1, `[1]` reads ping=1 / writes ping=0.
    compute_groups: [wgpu::BindGroup; 2],
    /// Read-only sampling bind groups (bound by `AoPass` at group 2) for the active ping index `[0]` / `[1]`.
    sample_groups: [wgpu::BindGroup; 2],
}

pub struct GiProbePass {
    /// Read-only sampling layout (group 2 in `ao.wgsl`): uniform + 4 × `texture_3d<f32>` + sampler
    /// + 4 read-only storage buffers (`surfels`, `hash_buckets`, `surfel_indices`, `point_lights`).
    pub sample_layout: wgpu::BindGroupLayout,
    scene_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    uniform_buf: wgpu::Buffer,
    lights_buf: wgpu::Buffer,
    volumes: ProbeVolumePair,
    /// Current active readable ping index (`0` or `1`).
    ping: usize,
    /// Cached scene surfel compute bind group (`scene.gi_surfels.id`).
    scene_group: Option<(u64, wgpu::BindGroup)>,
    c0_origin: IVec3,
    c1_origin: IVec3,
    last_eye: Vec3,
    initialized: bool,
    slice_idx: u32,
    scratch_lights: Vec<(f32, Option<u32>, GpuGiPointLight)>,
    /// Static `LevelLights` indices active on the previous frame (hysteresis prevents 1-frame light-list flicker).
    prev_light_ids: Vec<u32>,
}

impl GiProbePass {
    pub fn new(device: &wgpu::Device, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gi probes compute"),
            source: wgpu::ShaderSource::Wgsl(include_str!("gi_probes.wgsl").into()),
        });

        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gi probes scene"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });

        let ro_tex3d = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        };
        let wo_tex3d = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format: wgpu::TextureFormat::Rgba16Float,
                view_dimension: wgpu::TextureViewDimension::D3,
            },
            count: None,
        };
        let vol_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gi probes volumes"),
            entries: &[
                ro_tex3d(0),
                ro_tex3d(1),
                ro_tex3d(2),
                ro_tex3d(3),
                wo_tex3d(4),
                wo_tex3d(5),
                wo_tex3d(6),
                wo_tex3d(7),
            ],
        });

        let frag_tex3d = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        };
        let frag_storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let sample_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gi probes sample"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                frag_tex3d(1),
                frag_tex3d(2),
                frag_tex3d(3),
                frag_tex3d(4),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                frag_storage(6),
                frag_storage(7),
                frag_storage(8),
                frag_storage(9),
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gi probes pipeline layout"),
            bind_group_layouts: &[Some(&scene_layout), Some(&vol_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("gi probes update"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_update_probes"),
            compilation_options: Default::default(),
            cache,
        });

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi probes uniform"),
            contents: bytemuck::bytes_of(&GiProbeUniform::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let init_lights = vec![GpuGiPointLight::zeroed(); MAX_ACTIVE_LIGHTS];
        let lights_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gi probes dynamic lights"),
            contents: bytemuck::cast_slice(&init_lights),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let make_vol = |label| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: CASCADE_W, height: CASCADE_H, depth_or_array_layers: TOTAL_DEPTH },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D3),
                ..Default::default()
            });
            (tex, view)
        };
        let (r0, rv0) = make_vol("gi sh_r 0");
        let (r1, rv1) = make_vol("gi sh_r 1");
        let (g0, gv0) = make_vol("gi sh_g 0");
        let (g1, gv1) = make_vol("gi sh_g 1");
        let (b0, bv0) = make_vol("gi sh_b 0");
        let (b1, bv1) = make_vol("gi sh_b 1");
        let (m0, mv0) = make_vol("gi meta 0");
        let (m1, mv1) = make_vol("gi meta 1");

        let sh_r_views = [rv0, rv1];
        let sh_g_views = [gv0, gv1];
        let sh_b_views = [bv0, bv1];
        let meta_views = [mv0, mv1];

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gi probes sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let make_cg = |src: usize, dst: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gi probes compute vol"),
                layout: &vol_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&sh_r_views[src]) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sh_g_views[src]) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&sh_b_views[src]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&meta_views[src]) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&sh_r_views[dst]) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&sh_g_views[dst]) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&sh_b_views[dst]) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&meta_views[dst]) },
                ],
            })
        };
        // Tiny fallback storage buffers so `sample_groups` are always valid before the first level uploads.
        let dummy_surfel = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt dummy surfel"),
            contents: bytemuck::bytes_of(&GpuGiSurfel::zeroed()),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let dummy_buckets = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt dummy buckets"),
            contents: bytemuck::cast_slice(&vec![[0u32; 2]; HASH_BUCKETS]),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let dummy_index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt dummy index"),
            contents: bytemuck::bytes_of(&0u32),
            usage: wgpu::BufferUsages::STORAGE,
        });

        let make_sg = |idx: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gi probes sample"),
                layout: &sample_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sh_r_views[idx]) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&sh_g_views[idx]) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&sh_b_views[idx]) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&meta_views[idx]) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: dummy_surfel.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 7, resource: dummy_buckets.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 8, resource: dummy_index.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 9, resource: lights_buf.as_entire_binding() },
                ],
            })
        };

        let compute_groups = [make_cg(0, 1), make_cg(1, 0)];
        let sample_groups = [make_sg(0), make_sg(1)];

        Self {
            sample_layout,
            scene_layout,
            pipeline,
            uniform_buf,
            lights_buf,
            volumes: ProbeVolumePair {
                _sh_r: [r0, r1],
                _sh_g: [g0, g1],
                _sh_b: [b0, b1],
                _meta: [m0, m1],
                sh_r_views,
                sh_g_views,
                sh_b_views,
                meta_views,
                sampler,
                compute_groups,
                sample_groups,
            },
            ping: 0,
            scene_group: None,
            c0_origin: IVec3::ZERO,
            c1_origin: IVec3::ZERO,
            last_eye: Vec3::ZERO,
            initialized: false,
            slice_idx: 0,
            scratch_lights: Vec::with_capacity(128),
            prev_light_ids: Vec::with_capacity(MAX_ACTIVE_LIGHTS),
        }
    }

    /// Returns the read-only sampling bind group for `AoPass` (group 2).
    pub fn sample_bind_group(&self) -> &wgpu::BindGroup {
        &self.volumes.sample_groups[self.ping]
    }

    /// Forces a full-probe convergence burst on the next frame (e.g. when toggling GI on).
    pub fn invalidate(&mut self) {
        self.initialized = false;
    }

    /// Updates the RT scene uniform, active light list (torches + sector lights), and
    /// optionally dispatches the 2-cascade world-space SH-L1 irradiance probe clipmap.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        surfels: &SceneGiSurfels,
        level_lights: &[GpuLight],
        shadowed_lights: &[(Option<u32>, f32)],
        dynamic_lights: &[(Vec3, Vec3, f32)],
        flame_lights: &[(Vec3, Vec3, f32)],
        eye: Vec3,
        sun_to_light: Vec3,
        sky_zenith: [f32; 3],
        sky_horizon: [f32; 3],
        quality: GraphicsQuality,
        run_probes: bool,
    ) {
        let scene_changed = self.scene_group.as_ref().is_none_or(|(id, _)| *id != surfels.id);
        if scene_changed {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gi probes scene bg"),
                layout: &self.scene_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: surfels.surfel_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: surfels.bucket_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: surfels.index_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: self.lights_buf.as_entire_binding() },
                ],
            });
            self.scene_group = Some((surfels.id, bg));
            // Rebuild read-only sample bind groups bound directly to the active scene's surfels + lights
            // so `ao.wgsl` can trace world-space RT shadow & RT reflection rays at zero extra overhead!
            let make_sg = |idx: usize| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("gi probes sample scene"),
                    layout: &self.sample_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.volumes.sh_r_views[idx]) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.volumes.sh_g_views[idx]) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.volumes.sh_b_views[idx]) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.volumes.meta_views[idx]) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.volumes.sampler) },
                        wgpu::BindGroupEntry { binding: 6, resource: surfels.surfel_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 7, resource: surfels.bucket_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 8, resource: surfels.index_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 9, resource: self.lights_buf.as_entire_binding() },
                    ],
                })
            };
            self.volumes.sample_groups = [make_sg(0), make_sg(1)];
            self.initialized = false;
        }

        let new_c0 = IVec3::new(
            (eye.x / C0_SPACING).floor() as i32 - (CASCADE_W as i32 / 2),
            (eye.y / C0_SPACING).floor() as i32 - (CASCADE_H as i32 / 2),
            (eye.z / C0_SPACING).floor() as i32 - (CASCADE_D as i32 / 2),
        );
        let new_c1 = IVec3::new(
            (eye.x / C1_SPACING).floor() as i32 - (CASCADE_W as i32 / 2),
            (eye.y / C1_SPACING).floor() as i32 - (CASCADE_H as i32 / 2),
            (eye.z / C1_SPACING).floor() as i32 - (CASCADE_D as i32 / 2),
        );
        let teleported = !self.initialized || self.last_eye.distance_squared(eye) > 22.0 * 22.0;
        let prev_c0 = if teleported { new_c0 } else { self.c0_origin };
        let prev_c1 = if teleported { new_c1 } else { self.c1_origin };

        if scene_changed {
            self.prev_light_ids.clear();
        }
        // Gather up to MAX_ACTIVE_LIGHTS brightest nearby point lights:
        // - `flame_lights` (`box_lo.w = 1.0`): volumetric torches/flames/bulbs/portals NOT in `level.wgsl`'s
        //   point-light grid, so `ao.wgsl` supplies their direct illumination + shadows + probe bounce.
        // - `dynamic_lights` & `level_lights` (`box_lo.w = 0.0`): ALREADY shaded directly by `level.wgsl`,
        //   so they drive indirect probe bounce, reflections, and local RT shadows without double-lighting!
        self.scratch_lights.clear();
        for &(pos, col, rad) in flame_lights {
            let safe_col = col.max(Vec3::ZERO);
            let b = safe_col.max_element();
            if b > 0.02 && rad > 0.5 {
                let d = eye.distance(pos);
                let score = (b * rad) / (d + 4.0) + 4.0;
                self.scratch_lights.push((
                    score,
                    None,
                    GpuGiPointLight {
                        pos_near: [pos.x, pos.y, pos.z, rad * 0.12],
                        color_far: [safe_col.x.min(2.4), safe_col.y.min(2.4), safe_col.z.min(2.4), rad],
                        box_lo: [-1.0e6, -1.0e6, -1.0e6, 1.0],
                        box_hi: [1.0e6, 1.0e6, 1.0e6, 0.0],
                    },
                ));
            }
        }
        for &(pos, col, rad) in dynamic_lights {
            let safe_col = col.max(Vec3::ZERO);
            let b = safe_col.max_element();
            if b > 0.02 && rad > 0.5 {
                let d = eye.distance(pos);
                let score = (b * rad) / (d + 4.0) + 3.0;
                let clamped = safe_col / (Vec3::ONE + safe_col * 0.45);
                self.scratch_lights.push((
                    score,
                    None,
                    GpuGiPointLight {
                        pos_near: [pos.x, pos.y, pos.z, rad * 0.12],
                        color_far: [clamped.x, clamped.y, clamped.z, rad],
                        box_lo: [-1.0e6, -1.0e6, -1.0e6, 0.0],
                        box_hi: [1.0e6, 1.0e6, 1.0e6, 0.0],
                    },
                ));
            }
        }
        for (idx, l) in level_lights.iter().enumerate() {
            if l.lo_intensity[3] <= 0.02 {
                continue;
            }
            let pos = l.position();
            let far = l.far();
            let d = eye.distance(pos);
            if d > far + 75.0 {
                continue;
            }
            // Match `level.wgsl`'s `STRENGTH` scaling & soft Reinhard shoulder so overlapping
            // static sector lights (e.g. `intro_15` glowing mushrooms) never blow out probe bounce!
            let col = l.color().max(Vec3::ZERO) * (l.lo_intensity[3] * super::lights::STRENGTH);
            let b = col.max_element();
            if b <= 0.02 {
                continue;
            }
            let id_u32 = idx as u32;
            let cubemap_w = shadowed_lights
                .iter()
                .find_map(|&(o, w)| (o == Some(id_u32)).then_some(w))
                .unwrap_or(0.0);
            let mut score = (b.min(2.0) * far.min(40.0)) / (d + 6.0) + cubemap_w * 1.5;
            if self.prev_light_ids.contains(&id_u32) {
                score *= 1.35;
            }
            let clamped = col / (Vec3::ONE + col * 0.60);
            self.scratch_lights.push((
                score,
                Some(id_u32),
                GpuGiPointLight {
                    pos_near: l.position_near,
                    color_far: [clamped.x, clamped.y, clamped.z, far],
                    box_lo: [l.lo_intensity[0] - 1.5, l.lo_intensity[1] - 1.5, l.lo_intensity[2] - 1.5, 0.0],
                    box_hi: [
                        l.hi[0] + 1.5,
                        l.hi[1] + 1.5,
                        l.hi[2] + 1.5,
                        cubemap_w,
                    ],
                },
            ));
        }
        if self.scratch_lights.len() > MAX_ACTIVE_LIGHTS {
            self.scratch_lights.select_nth_unstable_by(MAX_ACTIVE_LIGHTS, |a, b| b.0.total_cmp(&a.0));
            self.scratch_lights.truncate(MAX_ACTIVE_LIGHTS);
        }
        self.prev_light_ids.clear();
        let light_count = self.scratch_lights.len();
        let mut gpu_lights = [GpuGiPointLight::zeroed(); MAX_ACTIVE_LIGHTS];
        for (i, (_, id_opt, l)) in self.scratch_lights.iter().enumerate() {
            gpu_lights[i] = *l;
            if let Some(id) = id_opt {
                self.prev_light_ids.push(*id);
            }
        }
        queue.write_buffer(&self.lights_buf, 0, bytemuck::cast_slice(&gpu_lights));

        let slice_div: u32 = match quality {
            GraphicsQuality::Low => 32,    // 128 probes/frame
            GraphicsQuality::Medium => 20, // ~205 probes/frame
            GraphicsQuality::High => 16,   // 256 probes/frame
            GraphicsQuality::Ultra => 8,   // 512 probes/frame
        };
        let sun = sun_to_light.normalize_or(Vec3::new(0.26, 0.22, 0.94));
        // Gate outdoor sun bounce by actual scene sky brightness so underground dark caves
        // (e.g. Tower_10) are driven purely by real torches/emissives without inventing daylight!
        let sky_luma = (0.2126 * sky_zenith[0] + 0.7152 * sky_zenith[1] + 0.0722 * sky_zenith[2]).clamp(0.0, 1.0);
        let t_sky = ((sky_luma - 0.06) / 0.24).clamp(0.0, 1.0);
        let sun_bounce = t_sky * t_sky * (3.0 - 2.0 * t_sky) * 0.56;
        // Convert gamma-space level background/fog colors into linear physical sky radiance
        // so bright outdoor 2003 skies (e.g. Wood_10's cyan `(0.5, 1.0, 1.0)`) illuminate
        // open-sky probes naturally without washing out sunlit meadows!
        let sky_z_lin = [
            srgb_to_linear(sky_zenith[0].clamp(0.0, 1.0)) * 0.28,
            srgb_to_linear(sky_zenith[1].clamp(0.0, 1.0)) * 0.28,
            srgb_to_linear(sky_zenith[2].clamp(0.0, 1.0)) * 0.28,
        ];
        let sky_h_lin = [
            srgb_to_linear(sky_horizon[0].clamp(0.0, 1.0)) * 0.24,
            srgb_to_linear(sky_horizon[1].clamp(0.0, 1.0)) * 0.24,
            srgb_to_linear(sky_horizon[2].clamp(0.0, 1.0)) * 0.24,
        ];

        let u = GiProbeUniform {
            c0_origin: [new_c0.x as f32, new_c0.y as f32, new_c0.z as f32, C0_SPACING],
            c1_origin: [new_c1.x as f32, new_c1.y as f32, new_c1.z as f32, C1_SPACING],
            c0_prev_burst: [prev_c0.x as f32, prev_c0.y as f32, prev_c0.z as f32, if teleported { 1.0 } else { 0.0 }],
            c1_prev_slice: [prev_c1.x as f32, prev_c1.y as f32, prev_c1.z as f32, self.slice_idx as f32],
            sun_dir: [sun.x, sun.y, sun.z, sun_bounce],
            sun_color_lights: [1.05, 0.96, 0.84, light_count as f32],
            sky_zenith_cell: [sky_z_lin[0], sky_z_lin[1], sky_z_lin[2], SURFEL_CELL],
            sky_horizon_div: [sky_h_lin[0], sky_h_lin[1], sky_h_lin[2], slice_div as f32],
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));

        if run_probes {
            // On teleport/level load, run 2 quick burst bounces (bounce 1 direct -> bounce 2 indirect!)
            let passes = if teleported { 2 } else { 1 };
            let (_, scene_bg) = self.scene_group.as_ref().unwrap();
            for _ in 0..passes {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("gi probes update"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, scene_bg, &[]);
                pass.set_bind_group(1, &self.volumes.compute_groups[self.ping], &[]);
                pass.dispatch_workgroups(TOTAL_PROBES / 64, 1, 1);
                self.ping = 1 - self.ping;
            }

            self.c0_origin = new_c0;
            self.c1_origin = new_c1;
            self.last_eye = eye;
            self.initialized = true;
            self.slice_idx = self.slice_idx.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gi_probe_structs_match_wgsl_alignment() {
        assert_eq!(std::mem::size_of::<GpuGiSurfel>(), 48);
        assert_eq!(std::mem::size_of::<GpuGiPointLight>(), 64);
        assert_eq!(std::mem::size_of::<GiProbeUniform>(), 128);
    }

    #[test]
    fn lazy_surfel_builder_produces_valid_surfels_and_handles_empty() {
        let empty = build_surfels_from_draws(&[], &[]);
        assert_eq!(empty.surfel_count, 0);
        assert_eq!(empty.surfels.len(), 1);
        assert_eq!(empty.buckets.len(), HASH_BUCKETS);
        assert_eq!(empty.indices.len(), 1);

        let v = |pos: [f32; 3]| super::super::level::Vertex {
            position: pos,
            color: [0.8, 0.9, 0.7, 1.0],
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
            weights: [1.0, 0.0],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        };
        let verts = vec![v([0.0, 0.0, 0.0]), v([4.0, 0.0, 0.0]), v([0.0, 4.0, 0.0])];
        let built = build_surfels_from_draws(&verts, &[(0, 3, Vec3::new(0.4, 0.6, 0.3), 0.0)]);
        assert_eq!(built.surfel_count, 1);
        assert!(built.surfels[0].normal_emissive[2] > 0.99);
        assert!(built.surfels[0].pos_radius[3] >= 0.55);
        assert!(!built.indices.is_empty());
    }

    #[test]
    fn average_texture_uses_mip0_ignoring_corrupt_tail_mip() {
        // Ubisoft's original 2003 `.gf` files often store `[X, 0, 0, 255]` garbage in the 1×1 tail mip;
        // surfel extraction must read mip 0 so green moss/walls never turn neon red!
        let mip0 = vec![60u8, 180, 70, 255].repeat(16);
        let corrupt_tail = vec![200u8, 0, 0, 255];
        let td = super::super::texture::TextureData {
            format: wgpu::TextureFormat::Rgba8Unorm,
            width: 4,
            height: 4,
            mips: vec![mip0, vec![0; 16], corrupt_tail],
            alpha: AlphaUse::None,
            max_alpha: 255,
        };
        let avg = average_texture_linear_rgb(&td);
        assert!(avg.y > avg.x * 4.0 && avg.y > avg.z * 3.0, "expected green mip0 linear albedo, got {avg:?}");
    }

    #[test]
    fn gpu_render_hybrid_rt_gi_ab_validation() {
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .ok() else {
            return;
        };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("rt_gi test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::Performance,
            experimental_features: Default::default(),
            trace: Default::default(),
        })) else {
            return;
        };

        let out_dir = std::env::var("RT_GI_PREVIEW_DIR").ok().map(std::path::PathBuf::from);
        let (w, h) = if out_dir.is_some() { (1280u32, 720u32) } else { (480u32, 270u32) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rt_gi offscreen"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());

        let mut renderer = super::super::Renderer::new(&device, fmt);
        renderer.set_dlss_mode(crate::settings::DlssMode::Off);
        renderer.set_quality(GraphicsQuality::High);

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            super::super::level::TextureLookup {
                source: None,
                images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let levels = [
            ("intro_15", "intro_15", Vec3::new(-73.5, 25.0, -2.0), 19.0f32.to_radians(), -15.0f32.to_radians(), [0.05f32, 0.04, 0.12]),
            ("Wood_10", "Wood_10", Vec3::new(29.1, -10.5, -6.7), 171.0f32.to_radians(), -7.0f32.to_radians(), [0.42f32, 0.64, 0.88]),
            ("Tower_10", "Tower_10", Vec3::new(20.0, -49.8, 2.6), 190.0f32.to_radians(), -10.0f32.to_radians(), [0.04f32, 0.08, 0.06]),
            ("Tower_10", "Tower_10_torch", Vec3::new(6.0, -52.3, 2.6), 192.0f32.to_radians(), -8.0f32.to_radians(), [0.04f32, 0.08, 0.06]),
            ("Swamp_50", "Swamp_50", Vec3::new(-10.3, -42.1, -17.1), 76.0f32.to_radians(), -7.0f32.to_radians(), [0.16f32, 0.14, 0.18]),
        ];

        for (lvl_name, shot_name, eye, yaw, pitch, bg) in levels {
            let level = r3_data::level::Level::load(&dir, lvl_name).expect("load level");
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("read geo");
            let mut data = super::super::level::LevelSceneData::build(&level, &geo, &modern, &mut lookup);
            if let Ok(sectors) = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene) {
                data.environment = super::super::environment::Environment::new(&sectors);
                data.lights = super::super::lights::LevelLights::new_with_flames(&sectors, &data.flames);
            }
            let flame_cnt = data.flames.len();
            let mut scene = super::super::level::LevelScene::upload(&device, &queue, &mut renderer, data);
            scene.set_character_ai(false);
            scene.set_modern(&device, &queue, &mut renderer, true);
            scene.set_lights(&queue, true, 6);
            renderer.cancel_era_transition();
            assert!(scene.gi_surfels.surfel_count > 50, "{shot_name} must produce static GI surfels");

            let cam_ctrl = super::super::camera::FlyCamera::new(eye, yaw, pitch);
            scene.update_characters(&device, &queue, 0.0, &cam_ctrl, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam_ctrl.view_proj(w as f32 / h as f32).to_cols_array_2d(),
                eye: [cam_ctrl.position.x, cam_ctrl.position.y, cam_ctrl.position.z, 1.0],
                time: [1.0, 1.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [bg[0], bg[1], bg[2], 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam_ctrl.position));
            println!(
                "  {shot_name} env: bg=({:.2},{:.2},{:.2}) fog_a={:.1} lights={} flames={}",
                u.background[0], u.background[1], u.background[2], u.fog_color[3],
                scene.lights.cpu.lights.len(), flame_cnt,
            );
            let wi = super::super::water::WaterInput { focus: cam_ctrl.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };

            let mut render_mode = |rt: crate::settings::RayTracingConfig, tag: &str| -> (f64, Vec<u8>) {
                renderer.set_ray_tracing(rt);
                let frames = if rt.any() { 10 } else { 6 };
                // 2 warm-up submits before timing steady-state frame cost (burst settles on frame 0)
                for wf in 0..2 {
                    u.time[0] = 1.0 + wf as f32 * (1.0 / 60.0);
                    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(tag) });
                    let pre = renderer.draw(&device, &queue, &mut enc, &color_view, (w, h), &mut scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                }
                let _ = device.poll(wgpu::PollType::wait_indefinitely());

                let t0 = std::time::Instant::now();
                for f in 0..frames {
                    u.time[0] = 1.0 + (f + 2) as f32 * (1.0 / 60.0);
                    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(tag) });
                    let pre = renderer.draw(&device, &queue, &mut enc, &color_view, (w, h), &mut scene, &u, &wi, super::super::post::PostOverrides::default());
                    queue.submit(pre.into_iter().chain([enc.finish()]));
                }
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
                let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;

                if let Some(dir) = &out_dir {
                    let _ = std::fs::create_dir_all(dir);
                    crate::capture::save_png(&device, &queue, &color_tex, &dir.join(format!("{shot_name}_{tag}.png"))).expect("save rt preview");
                }

                let bpr = (w * 4 + 255) & !255;
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("rt readback"),
                    size: (bpr * h) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("readback") });
                enc.copy_texture_to_buffer(
                    color_tex.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) },
                    },
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                queue.submit(Some(enc.finish()));
                let slice = buf.slice(..);
                let (tx, rx) = std::sync::mpsc::channel();
                slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
                rx.recv().unwrap().unwrap();
                let mapped = slice.get_mapped_range().unwrap();
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for y in 0..h as usize {
                    let row = &mapped[y * bpr as usize..y * bpr as usize + (w * 4) as usize];
                    rgba.extend_from_slice(row);
                }
                drop(mapped);
                buf.unmap();
                (avg_ms, rgba)
            };

            let diff_count = |a: &[u8], b: &[u8]| -> usize {
                a.chunks_exact(4)
                    .zip(b.chunks_exact(4))
                    .filter(|(p, q)| {
                        (p[0] as i32 - q[0] as i32).abs()
                            + (p[1] as i32 - q[1] as i32).abs()
                            + (p[2] as i32 - q[2] as i32).abs()
                            >= 6
                    })
                    .count()
            };

            use crate::settings::RayTracingConfig;
            let (ms_off, px_off) = render_mode(RayTracingConfig::OFF, "off");
            let (ms_gi, px_gi) = render_mode(RayTracingConfig { gi: true, shadows: false, reflections: false }, "rt_gi");
            let (ms_sh, px_sh) = render_mode(RayTracingConfig { gi: false, shadows: true, reflections: false }, "rt_shadows");
            let (ms_rf, px_rf) = render_mode(RayTracingConfig { gi: false, shadows: false, reflections: true }, "rt_refl");
            let (ms_all, px_all) = render_mode(RayTracingConfig { gi: true, shadows: true, reflections: true }, "rt_all");

            let d_gi = diff_count(&px_off, &px_gi);
            let d_sh = diff_count(&px_off, &px_sh);
            let d_rf = diff_count(&px_off, &px_rf);
            let d_all = diff_count(&px_off, &px_all);
            let stats = |rgba: &[u8]| -> (f32, f32) {
                let n = (rgba.len() / 4).max(1) as f32;
                let mut luma_sum = 0.0f32;
                let mut blown = 0usize;
                for p in rgba.chunks_exact(4) {
                    let r = p[0] as f32 / 255.0;
                    let g = p[1] as f32 / 255.0;
                    let b = p[2] as f32 / 255.0;
                    luma_sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    if r > 0.94 && g > 0.88 && b > 0.88 {
                        blown += 1;
                    }
                }
                (luma_sum / n, blown as f32 / n)
            };
            let (luma_off, blown_off) = stats(&px_off);
            let (luma_all, blown_all) = stats(&px_all);
            println!(
                "RT {shot_name}: surfels={} lights={}  off={ms_off:.2}ms(luma={luma_off:.3},blown={:.1}%)  gi={ms_gi:.2}ms({d_gi}px)  sh={ms_sh:.2}ms({d_sh}px)  refl={ms_rf:.2}ms({d_rf}px)  all={ms_all:.2}ms({d_all}px,luma={luma_all:.3},blown={:.1}%)",
                scene.gi_surfels.surfel_count,
                scene.lights.cpu.lights.len(),
                blown_off * 100.0,
                blown_all * 100.0,
            );
            assert!(d_gi > 500, "{shot_name}: RT-GI should visibly replace ambient lighting (only {d_gi} px differed)");
            assert!(d_rf > 500, "{shot_name}: RT Reflections should visibly enrich reflective surfaces (only {d_rf} px differed)");
            assert!(d_all > 500, "{shot_name}: Combined RT should visibly transform the scene (only {d_all} px differed)");
            // Guard against multi-light or sky-dome washout and extreme underexposure!
            assert!(
                blown_all <= blown_off + 0.06,
                "{shot_name}: combined RT washed out image (blown white pixels jumped from {:.1}% to {:.1}%)",
                blown_off * 100.0,
                blown_all * 100.0,
            );
            assert!(
                luma_all <= luma_off * 1.45 + 0.05,
                "{shot_name}: combined RT overexposed scene (luma jumped from {luma_off:.3} to {luma_all:.3})",
            );
            assert!(
                luma_all >= luma_off * 0.45,
                "{shot_name}: combined RT underexposed scene (luma dropped from {luma_off:.3} to {luma_all:.3})",
            );
        }
    }
}
