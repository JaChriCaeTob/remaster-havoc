//! GPU Compute Character Skinning (`skin.wgsl`).
//!
//! Static rest-pose character geometry (`SkinRestVert` + `SkinRestCorner`) is
//! uploaded ONCE per level load. Each frame, `characters.rs` uploads only the
//! tiny bone matrices (`GpuSkinBone`, 96 B/bone) and per-draw lighting/material
//! descriptors (`GpuSkinDraw`, 448 B/draw), and this compute pass skins, lights,
//! and packs all eligible characters directly into `LevelScene::dynamic_buffer`
//! before shadow, reflection, and main rendering run.

use egui_wgpu::wgpu;
use glam::{Affine3A, Vec3};

pub const SKIN_FLAG_MIRRORED: u32 = 1 << 0;
pub const SKIN_FLAG_UNLIT_ADDITIVE: u32 = 1 << 1;
pub const SKIN_FLAG_USE_DQS: u32 = 1 << 2;
pub const SKIN_FLAG_IS_SKINNED: u32 = 1 << 3;
pub const SKIN_FLAG_IS_LIQUID_GLASS: u32 = 1 << 4;
pub const SKIN_FLAG_USE_VERTEX_DETAIL: u32 = 1 << 5;

/// Static rest-pose vertex stored once in VRAM (`48 bytes`, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinRestVert {
    pub pos: [f32; 3],
    pub bones_packed: u32,
    pub normal: [f32; 3],
    pub detail: f32,
    pub weights: [f32; 4],
}

impl SkinRestVert {
    pub fn from_rest(pos: Vec3, normal: Vec3, detail: f32, weights: &[(u8, f32)]) -> Self {
        let mut b = [0u8; 4];
        let mut w = [0.0f32; 4];
        for (k, &(bone, wt)) in weights.iter().take(4).enumerate() {
            b[k] = bone;
            w[k] = wt;
        }
        let bones_packed = (b[0] as u32) | ((b[1] as u32) << 8) | ((b[2] as u32) << 16) | ((b[3] as u32) << 24);
        Self {
            pos: pos.into(),
            bones_packed,
            normal: normal.into(),
            detail,
            weights: w,
        }
    }
}

/// Static triangle corner referencing a `SkinRestVert` (`24 bytes`, 8-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinRestCorner {
    pub vert_idx: u32,
    pub _pad: u32,
    pub uv0: [f32; 2],
    pub uv1: [f32; 2],
}

/// Per-frame animated bone transform (`96 bytes`, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuSkinBone {
    pub row0: [f32; 4],
    pub row1: [f32; 4],
    pub row2: [f32; 4],
    pub qr: [f32; 4],
    pub qd: [f32; 4],
    pub meta: [f32; 4],
}

impl GpuSkinBone {
    #[inline]
    pub fn from_affine(aff: Affine3A, dq: Option<(glam::Quat, glam::Quat, f32)>) -> Self {
        let x = aff.matrix3.x_axis;
        let y = aff.matrix3.y_axis;
        let z = aff.matrix3.z_axis;
        let t = aff.translation;
        let (qr, qd, meta) = match dq {
            Some((r, d, s)) => ([r.x, r.y, r.z, r.w], [d.x, d.y, d.z, d.w], [s, 1.0, 0.0, 0.0]),
            None => ([0.0, 0.0, 0.0, 1.0], [0.0; 4], [1.0, 0.0, 0.0, 0.0]),
        };
        Self {
            row0: [x.x, y.x, z.x, t.x],
            row1: [x.y, y.y, z.y, t.y],
            row2: [x.z, y.z, z.z, t.z],
            qr,
            qd,
            meta,
        }
    }
}

/// Per-frame character draw job (`448 bytes`, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuSkinDraw {
    pub range: [u32; 4],
    pub counts: [u32; 4],
    pub diffuse: [f32; 4],
    pub ambient: [f32; 4],
    pub char_extra: [f32; 4],
    pub liquid_center_inv_h: [f32; 4],
    pub liquid_slosh: [f32; 4],
    pub lit_ambient: [f32; 4],
    pub lit_par_dir: [[f32; 4]; 6],
    pub lit_par_col: [[f32; 4]; 6],
    pub lit_pt_pos_reach: [[f32; 4]; 4],
    pub lit_pt_col: [[f32; 4]; 4],
}

/// Per-frame CPU batch collected during `pose_into_gpu` for GPU compute skinning.
#[derive(Default)]
pub struct GpuSkinBatch {
    pub bones: Vec<GpuSkinBone>,
    pub draws: Vec<GpuSkinDraw>,
    pub posed_draws: Vec<super::characters::PosedDraw>,
    pub total_tris: u32,
    pub total_out_verts: u32,
}

impl GpuSkinBatch {
    pub fn clear(&mut self) {
        self.bones.clear();
        self.draws.clear();
        self.posed_draws.clear();
        self.total_tris = 0;
        self.total_out_verts = 0;
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkinUniform {
    counts: [u32; 4],
}

/// Static GPU storage buffers holding all character rest-pose geometry for one level.
pub struct GpuSkinPool {
    pub rest_verts: wgpu::Buffer,
    pub rest_corners: wgpu::Buffer,
    pub gen: u64,
}

impl GpuSkinPool {
    pub fn vram_bytes(&self) -> u64 {
        self.rest_verts.size() + self.rest_corners.size()
    }
}

pub struct CharacterSkinner {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    uniform: wgpu::Buffer,
    cached: Option<((u64, u64, u64, u64), wgpu::BindGroup)>,
}

impl CharacterSkinner {
    pub fn new(device: &wgpu::Device, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("character skin"),
            source: wgpu::ShaderSource::Wgsl(include_str!("skin.wgsl").into()),
        });
        let storage_ro = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("character skin layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage_ro(1),
                storage_ro(2),
                storage_ro(3),
                storage_ro(4),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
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
            label: Some("character skin pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("character skin pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("character skin uniform"),
            size: std::mem::size_of::<SkinUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { layout, pipeline, uniform, cached: None }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dispatch(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rest_verts: &wgpu::Buffer,
        rest_corners: &wgpu::Buffer,
        bones: &wgpu::Buffer,
        draws: &wgpu::Buffer,
        output: &wgpu::Buffer,
        tri_count: u32,
        draw_count: u32,
        buf_gens: (u64, u64, u64, u64),
    ) {
        if tri_count == 0 || draw_count == 0 {
            return;
        }
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&SkinUniform { counts: [tri_count, draw_count, 0, 0] }));
        if self.cached.as_ref().is_none_or(|(g, _)| *g != buf_gens) {
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("character skin group"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: rest_verts.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: rest_corners.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: bones.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: draws.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: output.as_entire_binding() },
                ],
            });
            self.cached = Some((buf_gens, bind_group));
        }
        let bind_group = &self.cached.as_ref().unwrap().1;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("character skin"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.dispatch_workgroups(tri_count.div_ceil(64), 1, 1);
    }
}

/// Computes a conservative tight world AABB `(lo, hi)` from precomputed per-bone
/// local bounds (`u8::MAX` = unskinned object space `aff`).
#[inline]
pub fn eval_bone_bounds_world(
    bone_bounds: &[(u8, Vec3, Vec3)],
    aff: Affine3A,
    skin: &[Affine3A],
) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let skin_max = skin.len().saturating_sub(1);
    for &(bone, blo, bhi) in bone_bounds {
        let m = if bone == u8::MAX || skin.is_empty() {
            aff
        } else {
            skin[(bone as usize).min(skin_max)]
        };
        // Exact transformed AABB in 12 FMA ops (no 8-corner loop needed!).
        let c = (blo + bhi) * 0.5;
        let e = (bhi - blo) * 0.5;
        let wc = m.transform_point3(c);
        let ax = Vec3::from(m.matrix3.x_axis).abs();
        let ay = Vec3::from(m.matrix3.y_axis).abs();
        let az = Vec3::from(m.matrix3.z_axis).abs();
        let we = ax * e.x + ay * e.y + az * e.z;
        lo = lo.min(wc - we);
        hi = hi.max(wc + we);
    }
    if !lo.x.is_finite() {
        let p = Vec3::from(aff.translation);
        (p, p)
    } else {
        (lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_struct_layouts_and_wgsl_validate() {
        assert_eq!(std::mem::size_of::<SkinRestVert>(), 48);
        assert_eq!(std::mem::size_of::<SkinRestCorner>(), 24);
        assert_eq!(std::mem::size_of::<GpuSkinBone>(), 96);
        assert_eq!(std::mem::size_of::<GpuSkinDraw>(), 448);
        assert_eq!(std::mem::size_of::<SkinUniform>(), 16);

        let src = include_str!("skin.wgsl");
        let module = naga::front::wgsl::parse_str(src).expect("skin.wgsl must parse");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator.validate(&module).expect("skin.wgsl must validate cleanly");
    }

    #[test]
    fn gpu_dqs_math_matches_glam_dual_quat() {
        let r0 = glam::Quat::from_axis_angle(Vec3::Z, 0.7).normalize();
        let t0 = Vec3::new(1.5, -2.0, 0.8);
        let qd0 = (glam::Quat::from_xyzw(t0.x, t0.y, t0.z, 0.0) * r0) * 0.5;
        let r1 = glam::Quat::from_axis_angle(Vec3::Y, -0.5).normalize();
        let t1 = Vec3::new(-0.3, 1.2, 2.4);
        let qd1 = (glam::Quat::from_xyzw(t1.x, t1.y, t1.z, 0.0) * r1) * 0.5;

        let w0 = 0.6f32;
        let w1 = 0.4f32;
        let sign = if r0.dot(r1) < 0.0 { -w1 } else { w1 };
        let qr = (r0 * w0 + r1 * sign).normalize();
        let qd = (qd0 * w0 + qd1 * sign) / (r0 * w0 + r1 * sign).length();

        let ref_t = ((qd * qr.conjugate()) * 2.0).xyz();
        let wgsl_t = 2.0 * (qr.w * qd.xyz() - qd.w * qr.xyz() + qr.xyz().cross(qd.xyz()));
        assert!((ref_t - wgsl_t).length() < 1e-5, "ref={ref_t:?} wgsl={wgsl_t:?}");

        let v = Vec3::new(0.4, -0.7, 1.1);
        let ref_rot = qr * v;
        let tmp = 2.0 * qr.xyz().cross(v);
        let wgsl_rot = v + qr.w * tmp + qr.xyz().cross(tmp);
        assert!((ref_rot - wgsl_rot).length() < 1e-5, "ref={ref_rot:?} wgsl={wgsl_rot:?}");
    }
}
