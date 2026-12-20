//! Screen-space ambient occlusion (SSAO), screen-space contact shadows,
//! 1-bounce screen-space global illumination (SSGI), and glossy floor
//! screen-space reflections (SSR) over the opaque scene depth buffer.
//!
//! Runs right after the opaque pass and before blended/crystal/water passes:
//! 1. Half-resolution 12-tap hemisphere SSAO + 6-step contact shadow march (`R8Unorm`).
//! 2. Full-resolution 3×3 bilateral AO+contact composite onto `scene_color`,
//!    resolving into `opaque_resolved` (zero extra copy) for SSGI, SSR, and crystals.
//! 3. Half-resolution 8-tap 1-bounce diffuse SSGI (`Rgba16Float`, reusing the shared
//!    half-res HDR target for zero extra VRAM) + 3×3 bilateral additive composite.
//! 4. Optional half-resolution upward-floor-gated SSR (`Rgba16Float`) + 3×3 bilateral
//!    composite onto `scene_color` (zero raymarch cost on walls/ceilings/characters/sky).

use egui_wgpu::wgpu;
use glam::{Mat4, Vec3};

use super::{CameraUniform, HDR_FORMAT, SAMPLES};

/// World-space AO sample radius (units; Rayman is ~2 units tall).
const RADIUS: f32 = 1.65;
/// Self-occlusion depth bias (world units).
const BIAS: f32 = 0.09;
/// Maximum darkening strength (0..1).
const STRENGTH: f32 = 0.68;
/// Distance where AO fades completely out (world units).
const FADE_END: f32 = 140.0;
/// Contact shadow darkening strength (0..1).
const CONTACT_SHADOW_STRENGTH: f32 = 0.72;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct AoUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    screen: [f32; 4],
    params: [f32; 4],
    sun_dir: [f32; 4],
    ssr: [f32; 4],
}

struct Target {
    size: (u32, u32),
    targets_gen: u64,
    ao_view: wgpu::TextureView,
    gi_view: wgpu::TextureView,
    ssr_view: wgpu::TextureView,
    depth_group: wgpu::BindGroup,
    bg_group: wgpu::BindGroup,
    composite_group: wgpu::BindGroup,
}

pub struct AoPass {
    depth_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    composite_tex_layout: wgpu::BindGroupLayout,
    ao_pipeline: wgpu::RenderPipeline,
    ssgi_pipeline: wgpu::RenderPipeline,
    ssr_pipeline: wgpu::RenderPipeline,
    combined_composite_pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    target: Option<Target>,
}

impl AoPass {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> AoPass {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssao"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ao.wgsl").into()),
        });

        let depth_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssao depth"),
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
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: true },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssao tex"),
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let composite_tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssao+ssgi+ssr composite tex"),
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });

        let ao_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssao"),
            bind_group_layouts: &[Some(&depth_layout)],
            immediate_size: 0,
        });
        let ao_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssao"),
            layout: Some(&ao_pipe_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_ao"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R8Unorm, blend: None, write_mask: wgpu::ColorWrites::RED })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let dual_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssgi/ssr half"),
            bind_group_layouts: &[Some(&depth_layout), Some(&tex_layout)],
            immediate_size: 0,
        });

        let ssgi_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssgi half"),
            layout: Some(&dual_pipe_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_ssgi"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: HDR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let ssr_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssr half"),
            layout: Some(&dual_pipe_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_ssr"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: HDR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let combined_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssao+ssgi+ssr composite"),
            bind_group_layouts: &[Some(&depth_layout), Some(&composite_tex_layout)],
            immediate_size: 0,
        });
        let combined_composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssao+ssgi+ssr composite"),
            layout: Some(&combined_pipe_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_combined_composite"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssao"),
            size: std::mem::size_of::<AoUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ssao"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        AoPass {
            depth_layout,
            tex_layout,
            composite_tex_layout,
            ao_pipeline,
            ssgi_pipeline,
            ssr_pipeline,
            combined_composite_pipeline,
            uniform,
            sampler,
            target: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        size: (u32, u32),
        camera: &CameraUniform,
        sun_to_light: Vec3,
        ssr_strength: f32,
        scene_depth: &wgpu::TextureView,
        scene_color: &wgpu::TextureView,
        opaque_resolved: &wgpu::TextureView,
        rain: &super::rain::RainSystem,
        targets_gen: u64,
        need_opaque_resolve: bool,
    ) {
        let half = ((size.0 / 2).max(1), (size.1 / 2).max(1));
        if self.target.as_ref().is_none_or(|t| t.size != half || t.targets_gen != targets_gen) {
            let make_half = |label, format| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: half.0, height: half.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let ao_view = make_half("ssao half", wgpu::TextureFormat::R8Unorm);
            let gi_view = make_half("ssgi half", HDR_FORMAT);
            let ssr_view = make_half("ssr half", HDR_FORMAT);
            let depth_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssao depth"),
                layout: &self.depth_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(scene_depth) },
                    wgpu::BindGroupEntry { binding: 2, resource: rain.info_buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&rain.rain_map_view) },
                ],
            });
            let bg_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssgi/ssr scene bg"),
                layout: &self.tex_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(opaque_resolved) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            let composite_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssao+ssgi+ssr composite"),
                layout: &self.composite_tex_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&ao_view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&gi_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&ssr_view) },
                ],
            });
            self.target = Some(Target { size: half, targets_gen, ao_view, gi_view, ssr_view, depth_group, bg_group, composite_group });
        }

        let run_ssr = ssr_strength > 0.01;
        let vp = Mat4::from_cols_array_2d(&camera.view_proj);
        let sun = sun_to_light.normalize_or(Vec3::new(0.26, 0.22, 0.94));
        let u = AoUniform {
            view_proj: camera.view_proj,
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            eye: camera.eye,
            screen: [size.0 as f32, size.1 as f32, half.0 as f32, half.1 as f32],
            params: [RADIUS, BIAS, STRENGTH, FADE_END],
            sun_dir: [sun.x, sun.y, sun.z, CONTACT_SHADOW_STRENGTH],
            ssr: [ssr_strength, camera.time[2], camera.time[3], camera.time[0]],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));

        let target = self.target.as_ref().unwrap();
        // 1. Half-res SSAO + Screen-Space Contact Shadows
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssao+contact"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.ao_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.ao_pipeline);
            pass.set_bind_group(0, &target.depth_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // 2. Half-res 1-bounce diffuse SSGI (reads opaque_resolved directly from the opaque pass)
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssgi half"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.gi_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.ssgi_pipeline);
            pass.set_bind_group(0, &target.depth_group, &[]);
            pass.set_bind_group(1, &target.bg_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // 3. Optional half-res Glossy Floor SSR
        if run_ssr {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssr half"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.ssr_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.ssr_pipeline);
            pass.set_bind_group(0, &target.depth_group, &[]);
            pass.set_bind_group(1, &target.bg_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // 4. Single unified full-res bilateral composite (AO + SSGI + SSR in one 4× MSAA pass)
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssao+ssgi+ssr composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scene_color,
                    depth_slice: None,
                    resolve_target: need_opaque_resolve.then_some(opaque_resolved),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.combined_composite_pipeline);
            pass.set_bind_group(0, &target.depth_group, &[]);
            pass.set_bind_group(1, &target.composite_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ao_uniform_matches_shader_size() {
        assert_eq!(std::mem::size_of::<AoUniform>(), 208);
    }
}
