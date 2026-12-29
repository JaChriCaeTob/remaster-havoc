//! 3D Instanced GPU Shell-Fur / Fuzzy Hair render pass (`fur.wgsl`).
//!
//! Renders right inside the existing `level opaque` render pass immediately
//! after opaque characters & turf shells (zero extra render-pass overhead!) by
//! drawing concentric instanced hair shells directly from `scene.dynamic_buffer`
//! (already skinned for all character bones) with smooth hardware alpha blending
//! and read-only depth testing.

use egui_wgpu::wgpu;
use glam::Vec3;

use super::level::GpuVertex;
use super::{LevelScene, DEPTH_FORMAT, SAMPLES};
use crate::modern::FurLook;

const MAX_DRAWS: usize = 128;
const UNIFORM_STRIDE: usize = 256; // WebGPU/Vulkan minUniformBufferOffsetAlignment <= 256

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FurUniform {
    params: [f32; 4],
    tip_droop: [f32; 4],
    sun_info: [f32; 4],
}

struct PreparedFurDraw {
    draw_idx: usize,
    layers: u32,
}

pub struct FurPass {
    pipeline: wgpu::RenderPipeline,
    pipeline_1x: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
    staging: Vec<u8>,
    prepared: Vec<PreparedFurDraw>,
}

impl FurPass {
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        camera_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        shadow_receive_layout: &wgpu::BindGroupLayout,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fur.wgsl").into()),
        });
        let fur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fur uniform"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<FurUniform>() as u64),
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fur"),
            bind_group_layouts: &[
                Some(camera_layout),
                Some(material_layout),
                Some(shadow_receive_layout),
                Some(&fur_layout),
            ],
            immediate_size: 0,
        });
        let make_pipe = |label, samples| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: GpuVertex::ATTRIBUTES,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[
                        Some(wgpu::ColorTargetState {
                            format: hdr_format,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                    ],
                }),
                multiview_mask: None,
                cache,
            })
        };
        let pipeline = make_pipe("fur 4x", SAMPLES);
        let pipeline_1x = make_pipe("fur 1x", 1);

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fur uniforms"),
            size: (MAX_DRAWS * UNIFORM_STRIDE) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fur uniform"),
            layout: &fur_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buf,
                    offset: 0,
                    size: std::num::NonZeroU64::new(std::mem::size_of::<FurUniform>() as u64),
                }),
            }],
        });

        Self {
            pipeline,
            pipeline_1x,
            uniform_buf,
            uniform_group,
            staging: vec![0u8; MAX_DRAWS * UNIFORM_STRIDE],
            prepared: Vec::with_capacity(32),
        }
    }

    /// Scans visible opaque draws in `order` for materials with `FurLook` and
    /// uploads per-draw shell-fur uniforms in a single buffer write.
    pub fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        scene: &LevelScene,
        order: &[usize],
        eye: Vec3,
        sun_to_light: Vec3,
        layer_scale: f32,
    ) {
        self.prepared.clear();
        if !scene.modern() || !scene.updated_models() || layer_scale <= 0.0 {
            return;
        }
        let sun = sun_to_light.normalize_or(Vec3::new(0.28, -0.22, 0.93));
        for &draw_idx in order {
            if self.prepared.len() >= MAX_DRAWS {
                break;
            }
            let d = &scene.draws[draw_idx];
            if d.vertices.is_empty() {
                continue;
            }
            let Some(spec) = scene.materials.get(d.material).and_then(|m| m.fur) else {
                continue;
            };
            let dist = (d.center - eye).length();
            if dist > 44.0 {
                continue;
            }
            let lod_frac = if dist < 12.0 {
                1.0
            } else if dist < 24.0 {
                0.65
            } else {
                0.38
            };
            let layers = ((spec.layers as f32 * layer_scale * lod_frac).round() as u32).clamp(4, 24);
            let slot = self.prepared.len();
            let u = pack_fur_uniform(spec, sun, layers);
            let off = slot * UNIFORM_STRIDE;
            self.staging[off..off + std::mem::size_of::<FurUniform>()].copy_from_slice(bytemuck::bytes_of(&u));
            self.prepared.push(PreparedFurDraw { draw_idx, layers });
        }
        if !self.prepared.is_empty() {
            let bytes = self.prepared.len() * UNIFORM_STRIDE;
            queue.write_buffer(&self.uniform_buf, 0, &self.staging[..bytes]);
        }
    }

    /// Draws all prepared furry characters right inside the opaque render pass.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        shadow: &wgpu::BindGroup,
        scene: &LevelScene,
        samples: u32,
        time: f32,
    ) {
        if self.prepared.is_empty() {
            return;
        }
        pass.set_pipeline(if samples == 1 { &self.pipeline_1x } else { &self.pipeline });
        pass.set_bind_group(2, shadow, &[]);
        let mut bound_dynamic: Option<bool> = None;
        let mut current_mat: Option<usize> = None;
        for (slot, item) in self.prepared.iter().enumerate() {
            let d = &scene.draws[item.draw_idx];
            if bound_dynamic != Some(d.dynamic) {
                let buf = if d.dynamic {
                    scene.dynamic_buffer.as_ref()
                } else {
                    Some(&scene.vertex_buffer)
                };
                let Some(buf) = buf else { continue };
                pass.set_vertex_buffer(0, buf.slice(..));
                bound_dynamic = Some(d.dynamic);
            }
            if current_mat != Some(d.material) {
                pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                current_mat = Some(d.material);
            }
            let dyn_off = (slot * UNIFORM_STRIDE) as u32;
            pass.set_bind_group(3, &self.uniform_group, &[dyn_off]);
            pass.draw(d.vertices.clone(), 0..item.layers);
        }
    }
}

#[inline]
fn pack_fur_uniform(spec: FurLook, sun: Vec3, layers: u32) -> FurUniform {
    FurUniform {
        params: [spec.length.max(0.005), spec.density.max(6.0), spec.taper.clamp(0.7, 3.0), layers as f32],
        tip_droop: [spec.tip_tint[0], spec.tip_tint[1], spec.tip_tint[2], spec.droop.max(0.0)],
        sun_info: [sun.x, sun.y, sun.z, 0.0],
    }
}
