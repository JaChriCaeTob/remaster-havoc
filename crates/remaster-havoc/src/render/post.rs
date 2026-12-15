//! HDR post-processing: 5-mip progressive bloom + ACES filmic tone mapping and
//! subtle colour grading (`post.wgsl`).
//!
//! When *Modern materials* is switched off, the final pass becomes a pure
//! passthrough blit so the classic renderer output stays unchanged.

use egui_wgpu::wgpu;
use glam::{Mat4, Vec3};

use super::{CameraUniform, HDR_FORMAT};

/// Number of bloom mip levels (half-res down to 1/32-res).
const MIPS: usize = 5;
/// Tent-filter upsample spread in texels.
const FILTER_RADIUS: f32 = 1.15;
/// Bloom intensity added into the HDR scene before tone mapping.
const BLOOM_STRENGTH: f32 = 0.24;
/// Maximum simultaneous screen-space heat-haze emitters (lava/cauldron/flames/rocket).
pub const MAX_HEAT_EMITTERS: usize = 12;

/// Optional per-frame cinematic overrides (Photo Mode, Matuvu look zoom, cutscenes).
#[derive(Debug, Clone, Copy, Default)]
pub struct PostOverrides {
    /// Bokeh DoF focus distance in world units (`<= 0` auto-focuses center pixel).
    pub dof_focus: f32,
    /// Bokeh DoF aperture blur radius (`0` = disabled, zero GPU cost during normal gameplay).
    pub dof_aperture: f32,
    /// Optional custom sun direction override from Photo Mode (normalized vector TOWARD sun).
    pub sun_override: Option<Vec3>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PostUniform {
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TonemapExtras {
    inv_view_proj: [[f32; 4]; 4],
    eye_time: [f32; 4],
    dof_heat: [f32; 4],
    screen: [f32; 4],
    heat_emitters: [[f32; 4]; MAX_HEAT_EMITTERS],
}

struct Mip {
    size: (u32, u32),
    view: wgpu::TextureView,
}

struct Chain {
    full_size: (u32, u32),
    mips: Vec<Mip>,
}

pub struct PostPass {
    src_layout: wgpu::BindGroupLayout,
    bloom_layout: wgpu::BindGroupLayout,
    bright_pipeline: wgpu::RenderPipeline,
    down_pipeline: wgpu::RenderPipeline,
    up_pipeline: wgpu::RenderPipeline,
    tonemap_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// Per-pass uniform buffers so queued draws within one command buffer do
    /// not overwrite each other's parameters before execution.
    bright_u: wgpu::Buffer,
    down_u: Vec<wgpu::Buffer>,
    up_u: Vec<wgpu::Buffer>,
    tonemap_u: wgpu::Buffer,
    extras_u: wgpu::Buffer,
    chain: Option<Chain>,
}

impl PostPass {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> PostPass {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });

        let src_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post src"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post bloom"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: true },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });

        let single_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post single"),
            bind_group_layouts: &[Some(&src_layout)],
            immediate_size: 0,
        });
        let composite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post tonemap"),
            bind_group_layouts: &[Some(&src_layout), Some(&bloom_layout)],
            immediate_size: 0,
        });

        let make_pipe = |label, layout: &wgpu::PipelineLayout, entry, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let additive = Some(wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::OVER,
        });

        let bright_pipeline = make_pipe("post bright", &single_layout, "fs_bright", HDR_FORMAT, None);
        let down_pipeline = make_pipe("post down", &single_layout, "fs_down", HDR_FORMAT, None);
        let up_pipeline = make_pipe("post up", &single_layout, "fs_up", HDR_FORMAT, additive);
        let tonemap_pipeline = make_pipe("post tonemap", &composite_layout, "fs_tonemap", surface_format, None);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let make_u = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<PostUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };

        let extras_u = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post extras u"),
            size: std::mem::size_of::<TonemapExtras>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        PostPass {
            src_layout,
            bloom_layout,
            bright_pipeline,
            down_pipeline,
            up_pipeline,
            tonemap_pipeline,
            sampler,
            bright_u: make_u("post bright u"),
            down_u: (0..MIPS - 1).map(|_| make_u("post down u")).collect(),
            up_u: (0..MIPS - 1).map(|_| make_u("post up u")).collect(),
            tonemap_u: make_u("post tonemap u"),
            extras_u,
            chain: None,
        }
    }

    fn ensure_chain(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.chain.as_ref().is_some_and(|c| c.full_size == size) {
            return;
        }
        let mut mips = Vec::with_capacity(MIPS);
        let (mut w, mut h) = (size.0, size.1);
        for i in 0..MIPS {
            w = (w / 2).max(1);
            h = (h / 2).max(1);
            let view = device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(&format!("bloom mip {i}")),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HDR_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            mips.push(Mip { size: (w, h), view });
        }
        self.chain = Some(Chain { full_size: size, mips });
    }

    fn src_group(&self, device: &wgpu::Device, uniform: &wgpu::Buffer, tex: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post src"),
            layout: &self.src_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(tex) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        size: (u32, u32),
        camera: &CameraUniform,
        scene_depth: &wgpu::TextureView,
        hdr_scene: &wgpu::TextureView,
        target: &wgpu::TextureView,
        modern: bool,
        overrides: PostOverrides,
        heat_emitters: &[[f32; 4]],
    ) {
        self.ensure_chain(device, size);
        let mips = &self.chain.as_ref().unwrap().mips;

        if modern {
            // 1. Bright-pass extraction into mip 0
            let u = PostUniform { params: [1.0 / size.0 as f32, 1.0 / size.1 as f32, 0.0, 1.0] };
            queue.write_buffer(&self.bright_u, 0, bytemuck::bytes_of(&u));
            let group = self.src_group(device, &self.bright_u, hdr_scene);
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom bright"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &mips[0].view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.bright_pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }

            // 2. Progressive downsample chain (mip[i] -> mip[i+1])
            for i in 0..MIPS - 1 {
                let (sw, sh) = mips[i].size;
                let u = PostUniform { params: [1.0 / sw as f32, 1.0 / sh as f32, 0.0, 1.0] };
                queue.write_buffer(&self.down_u[i], 0, bytemuck::bytes_of(&u));
                let group = self.src_group(device, &self.down_u[i], &mips[i].view);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom down"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &mips[i + 1].view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.down_pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }

            // 3. Progressive tent-filter additive upsample (mip[i+1] -> mip[i])
            for i in (0..MIPS - 1).rev() {
                let (sw, sh) = mips[i + 1].size;
                let u = PostUniform { params: [1.0 / sw as f32, 1.0 / sh as f32, FILTER_RADIUS, 1.0] };
                queue.write_buffer(&self.up_u[i], 0, bytemuck::bytes_of(&u));
                let group = self.src_group(device, &self.up_u[i], &mips[i + 1].view);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom up"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &mips[i].view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.up_pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
            }
        }

        // 4. Tonemap + heat haze + optional bokeh DoF + bloom composite (or passthrough when modern is off)
        let u = PostUniform {
            params: [1.0 / size.0 as f32, 1.0 / size.1 as f32, BLOOM_STRENGTH, if modern { 1.0 } else { 0.0 }],
        };
        queue.write_buffer(&self.tonemap_u, 0, bytemuck::bytes_of(&u));

        let mut emitters = [[0.0f32; 4]; MAX_HEAT_EMITTERS];
        let heat_count = if modern { heat_emitters.len().min(MAX_HEAT_EMITTERS) } else { 0 };
        for (i, &e) in heat_emitters.iter().take(heat_count).enumerate() {
            emitters[i] = e;
        }
        let vp = Mat4::from_cols_array_2d(&camera.view_proj);
        let dof_active = modern && overrides.dof_aperture > 0.001;
        let extras = TonemapExtras {
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            eye_time: [camera.eye[0], camera.eye[1], camera.eye[2], camera.time[0]],
            dof_heat: [
                overrides.dof_focus,
                overrides.dof_aperture.clamp(0.0, 2.0),
                if dof_active { 1.0 } else { 0.0 },
                heat_count as f32,
            ],
            screen: [size.0 as f32, size.1 as f32, size.0 as f32 / size.1.max(1) as f32, 0.0],
            heat_emitters: emitters,
        };
        queue.write_buffer(&self.extras_u, 0, bytemuck::bytes_of(&extras));

        let src_group = self.src_group(device, &self.tonemap_u, hdr_scene);
        let bloom_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post bloom"),
            layout: &self.bloom_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&mips[0].view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(scene_depth) },
                wgpu::BindGroupEntry { binding: 2, resource: self.extras_u.as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.tonemap_pipeline);
        pass.set_bind_group(0, &src_group, &[]);
        pass.set_bind_group(1, &bloom_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_uniform_matches_shader_size() {
        assert_eq!(std::mem::size_of::<PostUniform>(), 16);
        assert_eq!(std::mem::size_of::<TonemapExtras>(), 64 + 16 * 3 + 16 * MAX_HEAT_EMITTERS);
    }
}
