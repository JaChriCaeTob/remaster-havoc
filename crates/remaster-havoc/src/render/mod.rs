//! The 3D renderer. It draws a level's static geometry into the window
//! before the menus and overlays are drawn on top.
//!
//! Engine space is right-handed with Z up, as the game stores it. Depth is
//! reversed (near = 1, far = 0) for precision over large levels, with 4×
//! multisampling; cut-out textures (leaves, fences) use alpha to coverage, so
//! they need no sorting and get smooth edges.

pub mod camera;
pub mod environment;
pub mod level;
pub mod texture;

use std::collections::HashMap;

use egui_wgpu::wgpu;
use r3_data::level::geometry::Wrap;

pub use camera::FlyCamera;
pub use level::{LevelScene, LevelSceneData};

pub const SAMPLES: u32 = 4;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// How a draw blends with what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Blend {
    Opaque,
    Cutout,
    /// Premultiplied alpha blending.
    Alpha,
    Additive,
}

impl Blend {
    /// The shader's code for the blending (`Material.params.z`).
    pub fn shader_code(self) -> u32 {
        match self {
            Blend::Opaque | Blend::Cutout => 0,
            Blend::Additive => 1,
            Blend::Alpha => 2,
        }
    }
}

/// Per-frame values for the shader.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub time: [f32; 4],
    /// rgb: fog colour, a: 1 with fog, 0 without
    pub fog_color: [f32; 4],
    /// near, far, amount at near, amount from far on
    pub fog: [f32; 4],
    /// What the screen is cleared to (not used by the shader).
    pub background: [f32; 4],
}

impl CameraUniform {
    pub fn set_fog(&mut self, fog: Option<environment::Fog>) {
        match fog {
            Some(f) => {
                self.fog_color = [f.color[0], f.color[1], f.color[2], 1.0];
                self.fog = [f.near, f.far, f.blend_near, f.blend_far];
                self.background = [f.background[0], f.background[1], f.background[2], 1.0];
            }
            None => {
                self.fog_color = [0.0; 4];
                self.background = [0.0, 0.0, 0.0, 1.0];
            }
        }
    }
}

struct Targets {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct Renderer {
    format: wgpu::TextureFormat,
    pub(crate) material_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<(Blend, bool), wgpu::RenderPipeline>,
    samplers: HashMap<Wrap, wgpu::Sampler>,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    targets: Option<Targets>,
}

impl Renderer {
    /// `format` is the window surface's format.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("level"),
            source: wgpu::ShaderSource::Wgsl(include_str!("level.wgsl").into()),
        });
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT), texture(1), sampler(2), texture(3), sampler(4)],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("level"),
            bind_group_layouts: &[Some(&camera_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let mut pipelines = HashMap::new();
        for blend in [Blend::Opaque, Blend::Cutout, Blend::Alpha, Blend::Additive] {
            for cull in [false, true] {
                pipelines.insert((blend, cull), pipeline(device, &layout, &shader, format, blend, cull));
            }
        }
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() }],
        });
        Self { format, material_layout, pipelines, samplers: HashMap::new(), camera_buffer, camera_group, targets: None }
    }

    /// The sampler for a texture layer's wrapping.
    pub fn sampler(&mut self, device: &wgpu::Device, wrap: Wrap) -> wgpu::Sampler {
        self.samplers
            .entry(wrap)
            .or_insert_with(|| {
                let mode = |repeat: bool, mirror: bool| {
                    if mirror {
                        wgpu::AddressMode::MirrorRepeat
                    } else if repeat {
                        wgpu::AddressMode::Repeat
                    } else {
                        wgpu::AddressMode::ClampToEdge
                    }
                };
                device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("layer"),
                    address_mode_u: mode(wrap.repeat_u, wrap.mirror_u),
                    address_mode_v: mode(wrap.repeat_v, wrap.mirror_v),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    mipmap_filter: wgpu::MipmapFilterMode::Linear,
                    anisotropy_clamp: 16,
                    ..Default::default()
                })
            })
            .clone()
    }

    fn targets(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &Targets {
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            let make = |format, label| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: SAMPLES,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            self.targets = Some(Targets { size, color: make(self.format, "scene color"), depth: make(DEPTH_FORMAT, "scene depth") });
        }
        self.targets.as_ref().unwrap()
    }

    /// Draws a level into `target` (the window's frame).
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        scene: &LevelScene,
        camera: &CameraUniform,
    ) {
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(camera));
        let eye = glam::Vec3::from_slice(&camera.eye[..3]);
        let order = scene.draw_order(eye);
        let [r, g, b, _] = camera.background.map(f64::from);
        let clear = wgpu::Color { r, g, b, a: 1.0 };
        let targets = self.targets(device, size);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("level"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: Some(target),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Discard },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.camera_group, &[]);
        pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
        let mut current = None;
        for i in order {
            let d = &scene.draws[i];
            let key = (d.blend, d.cull);
            if current != Some(key) {
                pass.set_pipeline(&self.pipelines[&key]);
                current = Some(key);
            }
            pass.set_bind_group(1, scene.materials[d.material].bind_group(camera.time[0]), &[]);
            pass.draw(d.vertices.clone(), 0..1);
        }
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Blend,
    cull: bool,
) -> wgpu::RenderPipeline {
    let (color_blend, depth_write) = match blend {
        Blend::Opaque | Blend::Cutout => (None, true),
        Blend::Alpha => (Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), false),
        Blend::Additive => (
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                alpha: wgpu::BlendComponent::OVER,
            }),
            false,
        ),
    };
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2, 3 => Float32x2, 4 => Float32x2];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("level {blend:?}{}", if cull { " culled" } else { "" })),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<level::Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: level::FRONT_FACE,
            cull_mode: cull.then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: blend == Blend::Cutout },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: color_blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
