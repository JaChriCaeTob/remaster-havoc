//! 3D volumetric raymarched torch/brazier flames and Teensie portal vortexes (`flame.wgsl`).

use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3};
use r3_data::level::scene::NodeId;

use super::{CameraUniform, DEPTH_FORMAT, SAMPLES};

/// One volumetric torch flame extracted from a level's static fire billboards.
#[derive(Debug, Clone, Copy)]
pub struct FlameInstance {
    pub center: Vec3,
    pub radius: f32,
    pub half_height: f32,
    /// `0` = fiery orange, `1` = mystic blue, `2` = toxic green,
    /// `3` = Teensie level-entry portal vortex (swirling aurora + 3D helical energy + 3D stardust orbs),
    /// `4` = standalone 3D volumetric stardust orb cluster (e.g. `ship_map`).
    pub palette: u32,
    pub seed: f32,
    pub sector: Option<NodeId>,
    /// Scene node this flame originated from so moving SPO lanterns (e.g.
    /// `Swamp_83` `FRG_Barque_C` child `node=280`) track their parent boat's
    /// live `spo.delta()` and visibility instead of floating over empty water.
    pub node: Option<NodeId>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuFlameInstance {
    center_radius: [f32; 4],
    height_seed_palette: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FlameSceneUniform {
    inv_view_proj: [[f32; 4]; 4],
    screen: [f32; 4],
}

/// Unit cube `[-1, 1]^3` (36 vertices, CCW outward winding).
fn unit_cube_vertices() -> [[f32; 3]; 36] {
    let p = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];
    let idx = [
        // -Z
        0, 2, 1, 0, 3, 2,
        // +Z
        4, 5, 6, 4, 6, 7,
        // -Y
        0, 1, 5, 0, 5, 4,
        // +Y
        3, 7, 6, 3, 6, 2,
        // -X
        0, 4, 7, 0, 7, 3,
        // +X
        1, 2, 6, 1, 6, 5,
    ];
    std::array::from_fn(|i| p[idx[i]])
}

pub struct FlamePass {
    pipeline: wgpu::RenderPipeline,
    /// Single-sample companion pipeline for compositing volumetric flames into
    /// `targets.opaque_resolved` before `crystal_pass`, so bubbles/glass/crystals
    /// genuinely refract flames sitting behind them.
    pipeline_bg: wgpu::RenderPipeline,
    scene_layout: wgpu::BindGroupLayout,
    scene_buffer: wgpu::Buffer,
    cube_buffer: wgpu::Buffer,
    instance_buffer: Option<wgpu::Buffer>,
    instance_capacity: usize,
    cached_scene_bg: Option<(u64, wgpu::BindGroup)>,
}

impl FlamePass {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, camera_layout: &wgpu::BindGroupLayout) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flame"),
            source: wgpu::ShaderSource::Wgsl(include_str!("flame.wgsl").into()),
        });
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flame scene"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: true,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flame"),
            bind_group_layouts: &[Some(camera_layout), Some(&scene_layout)],
            immediate_size: 0,
        });
        let cube_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4];
        let make_pipeline = |label: &str, samples: u32, with_depth: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_flame"),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<[f32; 3]>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &cube_attrs,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<GpuFlameInstance>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &inst_attrs,
                        }),
                    ],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    // Render back faces so the raymarcher works even when the camera
                    // flies inside a flame's bounding box.
                    cull_mode: Some(wgpu::Face::Front),
                    ..Default::default()
                },
                depth_stencil: with_depth.then_some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_flame"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent::OVER,
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline("flame volumetric", SAMPLES, true);
        let pipeline_bg = make_pipeline("flame volumetric refraction backdrop", 1, false);
        let scene_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flame scene uniform"),
            size: std::mem::size_of::<FlameSceneUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cube_verts = unit_cube_vertices();
        let cube_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flame unit cube"),
            contents: bytemuck::cast_slice(&cube_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self {
            pipeline,
            pipeline_bg,
            scene_layout,
            scene_buffer,
            cube_buffer,
            instance_buffer: None,
            instance_capacity: 0,
            cached_scene_bg: None,
        }
    }

    /// Uploads visible flames and ensures the cached scene bind group is current.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &CameraUniform,
        size: (u32, u32),
        depth: &wgpu::TextureView,
        targets_gen: u64,
        flames: &[FlameInstance],
    ) -> Option<u32> {
        if flames.is_empty() {
            return None;
        }
        let inv_vp = Mat4::from_cols_array_2d(&camera.view_proj).inverse();
        let uniform = FlameSceneUniform {
            inv_view_proj: inv_vp.to_cols_array_2d(),
            screen: [size.0 as f32, size.1 as f32, 0.0, 0.0],
        };
        queue.write_buffer(&self.scene_buffer, 0, bytemuck::bytes_of(&uniform));

        let gpu: Vec<GpuFlameInstance> = flames
            .iter()
            .map(|f| GpuFlameInstance {
                center_radius: [f.center.x, f.center.y, f.center.z, f.radius],
                height_seed_palette: [f.half_height, f.seed, f.palette as f32, 0.0],
            })
            .collect();
        if self.instance_capacity < gpu.len() {
            let cap = gpu.len().next_power_of_two().max(16);
            self.instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("flame instances"),
                size: (cap * std::mem::size_of::<GpuFlameInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.instance_capacity = cap;
        }
        queue.write_buffer(self.instance_buffer.as_ref().unwrap(), 0, bytemuck::cast_slice(&gpu));

        if self.cached_scene_bg.as_ref().is_none_or(|(g, _)| *g != targets_gen) {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flame scene"),
                layout: &self.scene_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.scene_buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                ],
            });
            self.cached_scene_bg = Some((targets_gen, group));
        }
        Some(gpu.len() as u32)
    }

    pub fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, camera_group: &'a wgpu::BindGroup, count: u32) {
        self.draw_with(&self.pipeline, pass, camera_group, count);
    }

    pub fn draw_bg<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, camera_group: &'a wgpu::BindGroup, count: u32) {
        self.draw_with(&self.pipeline_bg, pass, camera_group, count);
    }

    fn draw_with<'a>(
        &'a self,
        pipeline: &'a wgpu::RenderPipeline,
        pass: &mut wgpu::RenderPass<'a>,
        camera_group: &'a wgpu::BindGroup,
        count: u32,
    ) {
        let Some(instances) = self.instance_buffer.as_ref() else { return };
        let Some((_, scene_group)) = self.cached_scene_bg.as_ref() else { return };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, camera_group, &[]);
        pass.set_bind_group(1, scene_group, &[]);
        pass.set_vertex_buffer(0, self.cube_buffer.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        pass.draw(0..36, 0..count);
    }
}

/// Identifies torch/brazier flame textures and returns their volumetric color
/// palette (`0` = orange/gold, `1` = Knaaren blue, `2` = toxic green).
pub fn flame_palette(tex_path: &str) -> Option<u32> {
    if tex_path.contains("ago_firefx_blue") {
        Some(1)
    } else if tex_path.contains("ago_firefx_green") {
        Some(2)
    } else if tex_path.contains("ago_firefx_red")
        || tex_path.contains("flamp_")
        || tex_path.ends_with("/flammes.gf")
        || tex_path.contains("fac_flame")
    {
        Some(0)
    } else {
        None
    }
}

/// Identifies flat 2D Teensie portal vortex & stardust sprite textures that
/// should be upgraded to true 3D volumetric raymarched portal vortexes (`3`)
/// or volumetric stardust orb clusters (`4`) in Modern mode.
///
/// Excludes Teensie Highway track tunnel walls (`sk8_*`), tall lightning
/// columns (`box_h > 45.0`, e.g. `moor_60`), giant skyboxes (`box_w > 36.0`),
/// and small `look_at != 0` billboards.
pub fn portal_palette(level_name: &str, tex_path: &str, box_w: f32, box_h: f32, look_at: u32) -> Option<u32> {
    if level_name.to_ascii_lowercase().starts_with("sk8") || look_at != 0 || box_w > 36.0 || box_h > 45.0 || box_w < 2.0 {
        return None;
    }
    if tex_path.contains("game_shootingstar1") || tex_path.contains("game_shootingstar2") {
        Some(3)
    } else if tex_path.contains("ptz_sparkle_spritegen")
        || tex_path.contains("ptz_sparkle2_spritegen")
        || tex_path.contains("astro_sparkle_spritegen")
    {
        Some(4)
    } else {
        None
    }
}
