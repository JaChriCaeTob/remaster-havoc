//! Half-resolution single-pass 3D volumetric raymarched torch/brazier flames
//! and Teensie portal vortexes (`flame.wgsl`).
//!
//! Renders all visible flames ONCE per frame into a half-resolution single-sample
//! `Rgba16Float` buffer (`rgb` = additive HDR radiance, `a` = nearest front reverse-Z
//! depth via `BlendOperation::Max`) reading the shared L2-hot half-res `R32Float`
//! opaque depth buffer. Then composites cheaply into `opaque_resolved` (for
//! crystal/bubble refraction when crystals are visible) and into `targets.color`
//! (depth-aware against crystal front depth via hardware `textureGather`).

use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3};
use r3_data::level::scene::NodeId;

use super::ao::compute_world_ray_basis;
use super::{CameraUniform, DEPTH_FORMAT, SAMPLES};

/// One volumetric torch flame extracted from a level's static fire billboards.
#[derive(Debug, Clone, Copy)]
pub struct FlameInstance {
    pub center: Vec3,
    pub radius: f32,
    pub half_height: f32,
    /// `0` = fiery orange, `1` = mystic blue, `2` = toxic green,
    /// `3` = Teensie level-entry portal vortex (swirling aurora + 3D helical energy + 3D stardust orbs),
    /// `4` = standalone 3D volumetric stardust orb cluster (e.g. `ship_map`),
    /// `5` = Teensie cage conjuration orb,
    /// `6` = premultiplied-alpha 3D volumetric industrial furnace smoke plume (e.g. `Fact_55`),
    /// `6` = volumetric furnace/chimney billowing smoke (`Fact_55` `fac_smoke2.gf`),
    /// `7` = turquoise-cyan / electric-blue hearth fire (e.g. `Tower_10` `tow_fire_spritegen`),
    /// `8` = warm golden volumetric lamp light core,
    /// `9` = crimson volumetric furnace lantern light core,
    /// `10` = wispy translucent rising volumetric steam plume (`Swamp_50` `mar_smoke2_spritegen.gf`).
    /// `8` = warm amber-white glowing factory lamp bulb (e.g. `Fact_40` hanging lamps),
    /// `9` = crimson-red glowing factory furnace lantern bulb (e.g. `Fact_40` red cage lanterns).
    pub palette: u32,
    pub seed: f32,
    pub sector: Option<NodeId>,
    /// Scene node this flame originated from so moving SPO lanterns (e.g.
    /// `Swamp_83` `FRG_Barque_C` child `node=280`) track their parent boat's
    /// live `spo.delta()` and visibility instead of floating over empty water.
    pub node: Option<NodeId>,
}

/// One oriented 3D volumetric ray-marched godray shaft extracted from flat 2D
/// window/skylight/forest light-beam cards (`raz_light_adnzw`, `ptz_lucarn_light*`,
/// `lan_light`, `wood_ray*`, etc.).
#[derive(Debug, Clone, Copy)]
pub struct GodrayBeamInstance {
    pub center: Vec3,
    pub axis_u: Vec3,
    pub axis_v: Vec3,
    /// Points FROM bright window/skylight origin (`-1`) DOWN toward floor/room (`+1`).
    pub axis_w: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub taper: f32,
    pub striation: f32,
    pub dust: f32,
    pub seed: f32,
    pub sector: Option<NodeId>,
    pub node: Option<NodeId>,
}

/// One subtle, light-source-colored, depth-occluded optical lens flare replacing
/// legacy flat glare/halo billboards (`wood_eclat`, `sfx/lens_ad`, `lep_glow`,
/// `eclat*_spritegen`), snapped cleanly onto the true light source.
#[derive(Debug, Clone, Copy)]
pub struct LensFlareInstance {
    pub position: Vec3,
    pub color: [f32; 3],
    pub radius: f32,
    pub intensity: f32,
    /// Multi-element soft cinema bokeh ghost strength (`0.0` for small candles/chandeliers).
    pub ghost_strength: f32,
    /// Horizontal anamorphic optical sheen (`0.08` candles, `0.30..0.55` lanterns/hero lights).
    pub anamorphic: f32,
    pub sector: Option<NodeId>,
    pub node: Option<NodeId>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuFlareInstance {
    pos_radius: [f32; 4],
    color_intensity: [f32; 4],
    optical_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuFlameInstance {
    center_radius: [f32; 4],
    height_seed_palette: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuBeamInstance {
    center_seed: [f32; 4],
    axis_u: [f32; 4],
    axis_v: [f32; 4],
    axis_w: [f32; 4],
    color_dust: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FlameSceneUniform {
    ray_tl: [f32; 4],
    ray_dx: [f32; 4],
    ray_dy: [f32; 4],
    /// xy: full-res viewport (px), zw: half-res flame target (px)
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

/// Half-resolution flame/smoke scratch buffers need an alpha channel (nearest reverse-Z
/// depth for additive flames; premultiplied transmittance for smoke plumes), so they stay
/// `Rgba16Float` even when the main HDR scene buffer uses `Rg11b10Ufloat`.
const FLAME_HALF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

struct FlameTarget {
    size: (u32, u32),
    samples: u32,
    targets_gen: u64,
    half_depth_gen: u64,
    scene_bg: wgpu::BindGroup,
    flame: Option<(wgpu::TextureView, wgpu::BindGroup, wgpu::BindGroup)>,
    smoke: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

pub struct FlamePass {
    half_pipeline: wgpu::RenderPipeline,
    beam_half_pipeline: wgpu::RenderPipeline,
    flare_msaa_pipeline: wgpu::RenderPipeline,
    flare_1x_pipeline: wgpu::RenderPipeline,
    smoke_half_pipeline: wgpu::RenderPipeline,
    comp_bg_plain_pipeline: wgpu::RenderPipeline,
    comp_bg_depth_pipeline: wgpu::RenderPipeline,
    comp_bg_depth_pipeline_1x: wgpu::RenderPipeline,
    comp_msaa_plain_pipeline: wgpu::RenderPipeline,
    comp_msaa_depth_pipeline: wgpu::RenderPipeline,
    comp_1x_plain_pipeline: wgpu::RenderPipeline,
    comp_1x_depth_pipeline: wgpu::RenderPipeline,
    smoke_comp_bg_pipeline: wgpu::RenderPipeline,
    smoke_comp_msaa_pipeline: wgpu::RenderPipeline,
    smoke_comp_1x_pipeline: wgpu::RenderPipeline,
    scene_layout: wgpu::BindGroupLayout,
    comp_plain_layout: wgpu::BindGroupLayout,
    comp_depth_layout: wgpu::BindGroupLayout,
    comp_depth_layout_1x: wgpu::BindGroupLayout,
    scene_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
    cube_buffer: wgpu::Buffer,
    instance_buffer: Option<wgpu::Buffer>,
    instance_capacity: usize,
    staging: Vec<GpuFlameInstance>,
    beam_instance_buffer: Option<wgpu::Buffer>,
    beam_instance_capacity: usize,
    beam_staging: Vec<GpuBeamInstance>,
    flare_instance_buffer: Option<wgpu::Buffer>,
    flare_instance_capacity: usize,
    flare_staging: Vec<GpuFlareInstance>,
    smoke_instance_buffer: Option<wgpu::Buffer>,
    smoke_instance_capacity: usize,
    smoke_staging: Vec<GpuFlameInstance>,
    has_flames: bool,
    has_beams: bool,
    has_flares: bool,
    has_smoke: bool,
    last_scene_id: u64,
    target: Option<FlameTarget>,
}

impl FlamePass {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, camera_layout: &wgpu::BindGroupLayout, cache: Option<&wgpu::PipelineCache>) -> Self {
        let src_wgsl = include_str!("flame.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flame"),
            source: wgpu::ShaderSource::Wgsl(src_wgsl.into()),
        });
        let shader_1x = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flame 1x"),
            source: wgpu::ShaderSource::Wgsl(src_wgsl.replace("texture_depth_multisampled_2d", "texture_depth_2d").into()),
        });
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flame scene"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let comp_plain_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flame comp plain"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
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
        let make_comp_depth_layout = |label, multisampled| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled,
                        },
                        count: None,
                    },
                ],
            })
        };
        let comp_depth_layout = make_comp_depth_layout("flame comp depth", true);
        let comp_depth_layout_1x = make_comp_depth_layout("flame comp depth 1x", false);

        let half_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flame half"),
            bind_group_layouts: &[Some(camera_layout), Some(&scene_layout)],
            immediate_size: 0,
        });
        let cube_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4];
        let beam_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
        let flare_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let half_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flame volumetric half"),
            layout: Some(&half_layout),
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
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_flame"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FLAME_HALF_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        // Store nearest flame front reverse-Z depth across overlapping boxes.
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Max,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache,
        });
        let beam_half_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("godray beam volumetric half"),
            layout: Some(&half_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_beam"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<[f32; 3]>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &cube_attrs,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuBeamInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &beam_attrs,
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_beam"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FLAME_HALF_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Max,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache,
        });
        let make_flare_full = |label: &str, samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&half_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_flare"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuFlareInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &flare_attrs,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_flare"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::Zero,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache,
            })
        };
        let flare_msaa_pipeline = make_flare_full("lens flare full msaa", SAMPLES);
        let flare_1x_pipeline = make_flare_full("lens flare full 1x", 1);
        let smoke_half_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("smoke volumetric half"),
            layout: Some(&half_layout),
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
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_smoke"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FLAME_HALF_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache,
        });

        let comp_plain_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flame comp plain"),
            bind_group_layouts: &[Some(&comp_plain_layout)],
            immediate_size: 0,
        });
        let comp_depth_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flame comp depth"),
            bind_group_layouts: &[Some(&comp_depth_layout)],
            immediate_size: 0,
        });
        let comp_depth_pipe_layout_1x = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flame comp depth 1x"),
            bind_group_layouts: &[Some(&comp_depth_layout_1x)],
            immediate_size: 0,
        });
        let make_comp = |label: &str, module: &wgpu::ShaderModule, pipe_layout: &wgpu::PipelineLayout, entry: &str, samples: u32, with_depth: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(pipe_layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: with_depth.then_some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::Zero,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache,
            })
        };
        let comp_bg_plain_pipeline = make_comp("flame comp bg plain", &shader, &comp_plain_pipe_layout, "fs_flame_comp_plain", 1, false);
        let comp_bg_depth_pipeline = make_comp("flame comp bg depth", &shader, &comp_depth_pipe_layout, "fs_flame_comp_depth", 1, false);
        let comp_bg_depth_pipeline_1x = make_comp("flame comp bg depth 1x", &shader_1x, &comp_depth_pipe_layout_1x, "fs_flame_comp_depth", 1, false);
        let comp_msaa_plain_pipeline = make_comp("flame comp msaa plain", &shader, &comp_plain_pipe_layout, "fs_flame_comp_plain", SAMPLES, true);
        let comp_msaa_depth_pipeline = make_comp("flame comp msaa depth", &shader, &comp_depth_pipe_layout, "fs_flame_comp_depth", SAMPLES, true);
        let comp_1x_plain_pipeline = make_comp("flame comp 1x plain", &shader_1x, &comp_plain_pipe_layout, "fs_flame_comp_plain", 1, true);
        let comp_1x_depth_pipeline = make_comp("flame comp 1x depth", &shader_1x, &comp_depth_pipe_layout_1x, "fs_flame_comp_depth", 1, true);
        let make_smoke_comp = |label: &str, samples: u32, with_depth: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&comp_plain_pipe_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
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
                    entry_point: Some("fs_smoke_comp"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache,
            })
        };
        let smoke_comp_bg_pipeline = make_smoke_comp("smoke comp bg", 1, false);
        let smoke_comp_msaa_pipeline = make_smoke_comp("smoke comp msaa", SAMPLES, true);
        let smoke_comp_1x_pipeline = make_smoke_comp("smoke comp 1x", 1, true);

        let scene_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flame scene uniform"),
            size: std::mem::size_of::<FlameSceneUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flame linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let cube_verts = unit_cube_vertices();
        let cube_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flame unit cube"),
            contents: bytemuck::cast_slice(&cube_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self {
            half_pipeline,
            beam_half_pipeline,
            flare_msaa_pipeline,
            flare_1x_pipeline,
            smoke_half_pipeline,
            comp_bg_plain_pipeline,
            comp_bg_depth_pipeline,
            comp_bg_depth_pipeline_1x,
            comp_msaa_plain_pipeline,
            comp_msaa_depth_pipeline,
            comp_1x_plain_pipeline,
            comp_1x_depth_pipeline,
            smoke_comp_bg_pipeline,
            smoke_comp_msaa_pipeline,
            smoke_comp_1x_pipeline,
            scene_layout,
            comp_plain_layout,
            comp_depth_layout,
            comp_depth_layout_1x,
            scene_buffer,
            sampler,
            cube_buffer,
            instance_buffer: None,
            instance_capacity: 0,
            staging: Vec::with_capacity(64),
            beam_instance_buffer: None,
            beam_instance_capacity: 0,
            beam_staging: Vec::with_capacity(32),
            flare_instance_buffer: None,
            flare_instance_capacity: 0,
            flare_staging: Vec::with_capacity(32),
            smoke_instance_buffer: None,
            smoke_instance_capacity: 0,
            smoke_staging: Vec::with_capacity(16),
            has_flames: false,
            has_beams: false,
            has_flares: false,
            has_smoke: false,
            last_scene_id: 0,
            target: None,
        }
    }

    pub fn release_targets(&mut self) {
        self.clear_active();
        self.target = None;
    }

    pub fn clear_active(&mut self) {
        self.has_flames = false;
        self.has_beams = false;
        self.has_flares = false;
        self.has_smoke = false;
    }

    /// Uploads visible flames, smoke/steam plumes, and oriented 3D volumetric godray
    /// beams and raymarches ALL of them ONCE into the half-resolution `Rgba16Float`
    /// buffers (`rgb` = radiance, `a` = nearest front reverse-Z depth / smoke alpha).
    /// Returns `true` when any volumetric primitive was rendered and needs compositing.
    #[allow(clippy::too_many_arguments)]
    pub fn render_half(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        camera_group: &wgpu::BindGroup,
        camera: &CameraUniform,
        size: (u32, u32),
        scene_depth: &wgpu::TextureView,
        half_depth: &wgpu::TextureView,
        targets_gen: u64,
        half_depth_gen: u64,
        samples: u32,
        scene_id: u64,
        flames: &[FlameInstance],
        beams: &[GodrayBeamInstance],
        flares: &[LensFlareInstance],
    ) -> bool {
        if scene_id != self.last_scene_id {
            self.last_scene_id = scene_id;
            // Free half-res flame/smoke targets from the previous level if unused here.
            self.target = None;
        }
        if flames.is_empty() && beams.is_empty() && flares.is_empty() {
            self.has_flames = false;
            self.has_beams = false;
            self.has_flares = false;
            self.has_smoke = false;
            return false;
        }
        let half = ((size.0 / 2).max(1), (size.1 / 2).max(1));
        let vp = Mat4::from_cols_array_2d(&camera.view_proj);
        let eye = Vec3::from_slice(&camera.eye[..3]);
        let (ray_tl, ray_dx, ray_dy) = compute_world_ray_basis(vp, eye);
        let uniform = FlameSceneUniform {
            ray_tl: [ray_tl.x, ray_tl.y, ray_tl.z, 0.0],
            ray_dx: [ray_dx.x, ray_dx.y, ray_dx.z, 0.0],
            ray_dy: [ray_dy.x, ray_dy.y, ray_dy.z, 0.0],
            screen: [size.0 as f32, size.1 as f32, half.0 as f32, half.1 as f32],
        };
        queue.write_buffer(&self.scene_buffer, 0, bytemuck::bytes_of(&uniform));

        self.staging.clear();
        self.beam_staging.clear();
        self.flare_staging.clear();
        self.smoke_staging.clear();
        let mut smoke_sorted: Vec<(f32, GpuFlameInstance)> = Vec::new();
        for f in flames {
            let gpu = GpuFlameInstance {
                center_radius: [f.center.x, f.center.y, f.center.z, f.radius],
                height_seed_palette: [f.half_height, f.seed, f.palette as f32, 0.0],
            };
            if f.palette == 6 || f.palette == 10 {
                smoke_sorted.push((f.center.distance_squared(eye), gpu));
            } else {
                self.staging.push(gpu);
            }
        }
        for b in beams {
            self.beam_staging.push(GpuBeamInstance {
                center_seed: [b.center.x, b.center.y, b.center.z, b.seed],
                axis_u: [b.axis_u.x, b.axis_u.y, b.axis_u.z, b.intensity],
                axis_v: [b.axis_v.x, b.axis_v.y, b.axis_v.z, b.taper],
                axis_w: [b.axis_w.x, b.axis_w.y, b.axis_w.z, b.striation],
                color_dust: [b.color[0], b.color[1], b.color[2], b.dust],
            });
        }
        for fl in flares {
            let seed = (fl.position.x * 0.37 + fl.position.y * 0.73 + fl.position.z * 0.19).fract().abs();
            self.flare_staging.push(GpuFlareInstance {
                pos_radius: [fl.position.x, fl.position.y, fl.position.z, fl.radius],
                color_intensity: [fl.color[0], fl.color[1], fl.color[2], fl.intensity],
                optical_params: [fl.ghost_strength, fl.anamorphic, seed, 0.0],
            });
        }
        // Sort premultiplied-alpha volumetric smoke plumes back-to-front for clean overlap.
        smoke_sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.smoke_staging.extend(smoke_sorted.into_iter().map(|(_, g)| g));
        self.has_flames = !self.staging.is_empty();
        self.has_beams = !self.beam_staging.is_empty();
        self.has_flares = !self.flare_staging.is_empty();
        self.has_smoke = !self.smoke_staging.is_empty();

        if self.has_flames {
            if self.instance_capacity < self.staging.len() {
                let cap = self.staging.len().next_power_of_two().max(16);
                self.instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("flame instances"),
                    size: (cap * std::mem::size_of::<GpuFlameInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.instance_capacity = cap;
            }
            queue.write_buffer(self.instance_buffer.as_ref().unwrap(), 0, bytemuck::cast_slice(&self.staging));
        }
        if self.has_beams {
            if self.beam_instance_capacity < self.beam_staging.len() {
                let cap = self.beam_staging.len().next_power_of_two().max(16);
                self.beam_instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("godray beam instances"),
                    size: (cap * std::mem::size_of::<GpuBeamInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.beam_instance_capacity = cap;
            }
            queue.write_buffer(self.beam_instance_buffer.as_ref().unwrap(), 0, bytemuck::cast_slice(&self.beam_staging));
        }
        if self.has_flares {
            if self.flare_instance_capacity < self.flare_staging.len() {
                let cap = self.flare_staging.len().next_power_of_two().max(16);
                self.flare_instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("lens flare instances"),
                    size: (cap * std::mem::size_of::<GpuFlareInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.flare_instance_capacity = cap;
            }
            queue.write_buffer(self.flare_instance_buffer.as_ref().unwrap(), 0, bytemuck::cast_slice(&self.flare_staging));
        }
        if self.has_smoke {
            if self.smoke_instance_capacity < self.smoke_staging.len() {
                let cap = self.smoke_staging.len().next_power_of_two().max(16);
                self.smoke_instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("smoke instances"),
                    size: (cap * std::mem::size_of::<GpuFlameInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.smoke_instance_capacity = cap;
            }
            queue.write_buffer(self.smoke_instance_buffer.as_ref().unwrap(), 0, bytemuck::cast_slice(&self.smoke_staging));
        }

        if self
            .target
            .as_ref()
            .is_none_or(|t| t.size != half || t.samples != samples || t.targets_gen != targets_gen || t.half_depth_gen != half_depth_gen)
        {
            let scene_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flame scene"),
                layout: &self.scene_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.scene_buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(half_depth) },
                ],
            });
            self.target = Some(FlameTarget {
                size: half,
                samples,
                targets_gen,
                half_depth_gen,
                scene_bg,
                flame: None,
                smoke: None,
            });
        }
        let make_half = |label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: half.0, height: half.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FLAME_HALF_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let target = self.target.as_mut().unwrap();
        let has_additive = self.has_flames || self.has_beams;
        if has_additive && target.flame.is_none() {
            let half_view = make_half("flame half");
            let comp_plain_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flame comp plain"),
                layout: &self.comp_plain_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&half_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            let comp_depth_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flame comp depth"),
                layout: if samples == 1 { &self.comp_depth_layout_1x } else { &self.comp_depth_layout },
                entries: &[
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&half_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(scene_depth) },
                ],
            });
            target.flame = Some((half_view, comp_plain_bg, comp_depth_bg));
        }
        if self.has_smoke && target.smoke.is_none() {
            let smoke_half_view = make_half("smoke half");
            let smoke_comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke comp"),
                layout: &self.comp_plain_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&smoke_half_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            target.smoke = Some((smoke_half_view, smoke_comp_bg));
        }

        let target = self.target.as_ref().unwrap();
        if has_additive {
            let (half_view, _, _) = target.flame.as_ref().unwrap();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flame & godray volumetric half"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: half_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, camera_group, &[]);
            pass.set_bind_group(1, &target.scene_bg, &[]);
            pass.set_vertex_buffer(0, self.cube_buffer.slice(..));
            if self.has_flames {
                let instances = self.instance_buffer.as_ref().unwrap();
                pass.set_pipeline(&self.half_pipeline);
                pass.set_vertex_buffer(1, instances.slice(..));
                pass.draw(0..36, 0..self.staging.len() as u32);
            }
            if self.has_beams {
                let instances = self.beam_instance_buffer.as_ref().unwrap();
                pass.set_pipeline(&self.beam_half_pipeline);
                pass.set_vertex_buffer(1, instances.slice(..));
                pass.draw(0..36, 0..self.beam_staging.len() as u32);
            }
        }
        if self.has_smoke {
            let (smoke_half_view, _) = target.smoke.as_ref().unwrap();
            let instances = self.smoke_instance_buffer.as_ref().unwrap();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("smoke volumetric half"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: smoke_half_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.smoke_half_pipeline);
            pass.set_bind_group(0, camera_group, &[]);
            pass.set_bind_group(1, &target.scene_bg, &[]);
            pass.set_vertex_buffer(0, self.cube_buffer.slice(..));
            pass.set_vertex_buffer(1, instances.slice(..));
            pass.draw(0..36, 0..self.smoke_staging.len() as u32);
        }
        has_additive || self.has_smoke
    }

    /// Cheaply composites the pre-rendered half-res smoke & flame/godray buffers into
    /// a 1× single-sample HDR backdrop (`targets.opaque_resolved` for crystal/glass refraction).
    pub fn composite_bg<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, depth_clip: bool, samples: u32) {
        let Some(t) = self.target.as_ref() else { return };
        if self.has_smoke {
            if let Some((_, smoke_comp_bg)) = t.smoke.as_ref() {
                pass.set_pipeline(&self.smoke_comp_bg_pipeline);
                pass.set_bind_group(0, smoke_comp_bg, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        if self.has_flames || self.has_beams {
            if let Some((_, comp_plain_bg, comp_depth_bg)) = t.flame.as_ref() {
                if depth_clip {
                    pass.set_pipeline(if samples == 1 { &self.comp_bg_depth_pipeline_1x } else { &self.comp_bg_depth_pipeline });
                    pass.set_bind_group(0, comp_depth_bg, &[]);
                } else {
                    pass.set_pipeline(&self.comp_bg_plain_pipeline);
                    pass.set_bind_group(0, comp_plain_bg, &[]);
                }
                pass.draw(0..3, 0..1);
            }
        }
    }

    /// Cheaply composites the pre-rendered half-res smoke & flame/godray buffers into
    /// the `level blended` color target (`samples == 1` or `SAMPLES`, depth-clipped
    /// against crystal front depth when `depth_clip == true`).
    pub fn composite_scene<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, depth_clip: bool, samples: u32) {
        let Some(t) = self.target.as_ref() else { return };
        if self.has_smoke {
            if let Some((_, smoke_comp_bg)) = t.smoke.as_ref() {
                pass.set_pipeline(if samples == 1 { &self.smoke_comp_1x_pipeline } else { &self.smoke_comp_msaa_pipeline });
                pass.set_bind_group(0, smoke_comp_bg, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        if self.has_flames || self.has_beams {
            if let Some((_, comp_plain_bg, comp_depth_bg)) = t.flame.as_ref() {
                if depth_clip {
                    pass.set_pipeline(if samples == 1 { &self.comp_1x_depth_pipeline } else { &self.comp_msaa_depth_pipeline });
                    pass.set_bind_group(0, comp_depth_bg, &[]);
                } else {
                    pass.set_pipeline(if samples == 1 { &self.comp_1x_plain_pipeline } else { &self.comp_msaa_plain_pipeline });
                    pass.set_bind_group(0, comp_plain_bg, &[]);
                }
                pass.draw(0..3, 0..1);
            }
        }
    }

    /// Draws native full-resolution depth-occluded optical lens flares directly into
    /// the `level blended` HDR render pass (zero extra pass, crisp optical glints &
    /// soft cinema bokeh unaffected by half-res upsampling or crystal depth clipping).
    pub fn draw_flares<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, camera_group: &'a wgpu::BindGroup, samples: u32) {
        if !self.has_flares {
            return;
        }
        let Some(t) = self.target.as_ref() else { return };
        let Some(instances) = self.flare_instance_buffer.as_ref() else { return };
        pass.set_pipeline(if samples == 1 { &self.flare_1x_pipeline } else { &self.flare_msaa_pipeline });
        pass.set_bind_group(0, camera_group, &[]);
        pass.set_bind_group(1, &t.scene_bg, &[]);
        pass.set_vertex_buffer(0, instances.slice(..));
        pass.draw(0..24, 0..self.flare_staging.len() as u32);
    }

    pub fn vram_bytes(&self) -> u64 {
        let tgt = match self.target.as_ref() {
            Some(t) => {
                let count = u64::from(t.flame.is_some()) + u64::from(t.smoke.is_some());
                t.size.0 as u64 * t.size.1 as u64 * 8 * count
            }
            None => 0,
        };
        let bufs = self.instance_buffer.as_ref().map_or(0, |b| b.size())
            + self.beam_instance_buffer.as_ref().map_or(0, |b| b.size())
            + self.flare_instance_buffer.as_ref().map_or(0, |b| b.size())
            + self.smoke_instance_buffer.as_ref().map_or(0, |b| b.size());
        tgt + bufs
    }
}

/// Identifies legacy flat shimmering glare/halo cards (`wood_eclat`, `sfx/lens_ad`,
/// `lep_glow`, `eclat*_spritegen`, `lan_light00/01`, `mar_lucarn_light`) that should
/// be replaced by subtle, light-source-colored, depth-occluded optical lens flares
/// snapped directly onto their real light source.
pub fn is_lens_flare_card_texture(tex_path: &str) -> bool {
    tex_path.contains("wood_eclat")
        || tex_path.eq_ignore_ascii_case("sfx/lens_ad.gf")
        || tex_path.contains("lep_glow")
        || tex_path.contains("eclat2_spritegen")
        || tex_path.contains("eclat3_spritegen")
        || tex_path.ends_with("/lan_light00.gf")
        || tex_path.ends_with("/lan_light01.gf")
        || tex_path.contains("mar_lucarn_light")
}

/// Identifies flat 2D window/skylight/forest/tower/factory light-beam cards
/// across all levels that should be upgraded to true 3D volumetric ray-marched
/// godray shafts in Modern mode.
///
/// NOTE: Radial starburst lamp-halo cards (`lande/lan_light00.gf`,
/// `lande/lan_light01.gf`, `maraisbego/mar_lucarn_light.gf`) are intentionally
/// excluded here and routed through [`is_lens_flare_card_texture`] instead so
/// hanging lanterns and torches never spawn giant hazy volumetric godray boxes.
pub fn is_godray_beam_texture(tex_path: &str) -> bool {
    tex_path.contains("raz_light_adnzw")
        || tex_path.contains("mar_cocon_light2")
        || tex_path.contains("mar_cocon_light02")
        || tex_path.contains("mar_lightwoogla")
        || tex_path.contains("ptz_lucarn_light")
        || tex_path.contains("ptz_light2_ad")
        || tex_path.contains("ptz_light3_ad")
        || tex_path.contains("con_doorlight")
        || tex_path.contains("wood_ray")
        || tex_path.contains("wood_light_boss_01")
        || tex_path.contains("wood_light_boss_02")
        || tex_path.contains("mo_light1_adnzw")
        || tex_path.contains("lum_raylight")
        || tex_path.contains("kna_light")
        || tex_path.ends_with("/lan_light.gf")
        || tex_path.contains("tow_beam")
        || tex_path.contains("tow_light2")
        || tex_path.contains("tow_lighting")
        || tex_path.contains("fac_beam")
        || tex_path.contains("factory/beam2")
        || tex_path.contains("factory/beam3")
        || tex_path.contains("sk8_light")
        || tex_path.contains("ball_light_ad")
        || tex_path.contains("astro_light1")
}

/// Identifies torch/brazier flame textures and returns their volumetric color
/// palette (`0` = orange/gold, `1` = Knaaren blue, `2` = toxic green,
/// `7` = Tower turquoise-cyan hearth fire).
pub fn flame_palette(tex_path: &str) -> Option<u32> {
    if tex_path.contains("fire_spritegen") {
        Some(7)
    } else if tex_path.contains("ago_firefx_blue") {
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

/// True for flat 2D Teensie/cosmic sparkle sprite-sheet meshes whose blurry
/// oval cards should be replaced by true 3D volumetric stardust orb clusters.
pub fn is_sparkle_spritegen(tex_path: &str) -> bool {
    tex_path.contains("ptz_sparkle_spritegen")
        || tex_path.contains("ptz_sparkle2_spritegen")
        || tex_path.contains("astro_sparkle_spritegen")
}

/// Identifies flat 2D Teensie portal vortex & stardust sprite textures that
/// should be upgraded to true 3D volumetric raymarched portal vortexes (`3`)
/// or volumetric stardust orb clusters (`4`) in Modern mode.
///
/// Excludes Teensie Highway track tunnel walls (`sk8_*`), tall lightning
/// columns (`box_h > 45.0`, e.g. `moor_60`), giant skyboxes (`box_w > 36.0`),
/// and small `look_at != 0` billboards. Large room-spanning sparkle rings and
/// tall sparkle columns (`box_w > 24.0 || box_h > 30.0`, e.g. `menu_00` node 93
/// and node 74) are handled separately via [`is_large_sparkle_volume`] so they
/// preserve their true world ring/shaft footprint instead of collapsing into
/// the central portal vortex.
pub fn portal_palette(level_name: &str, tex_path: &str, box_w: f32, box_h: f32, look_at: u32) -> Option<u32> {
    if level_name.to_ascii_lowercase().starts_with("sk8") || look_at != 0 || box_w > 36.0 || box_h > 45.0 || box_w < 2.0 {
        return None;
    }
    if tex_path.contains("game_shootingstar1") || tex_path.contains("game_shootingstar2") {
        Some(3)
    } else if is_sparkle_spritegen(tex_path) && box_w <= 24.0 && box_h <= 30.0 {
        Some(4)
    } else {
        None
    }
}

/// Identifies wide room-spanning sparkle canopies/rings and tall vertical
/// sparkle shafts (`menu_00` node 93 sanctuary ring, `menu_00` node 74 secret
/// spiral column, `ship_map` stardust fields) that are replaced by multi-cluster
/// 3D volumetric Palette 4 stardust orbs in Modern mode.
pub fn is_large_sparkle_volume(level_name: &str, tex_path: &str, box_w: f32, box_h: f32, look_at: u32) -> bool {
    if level_name.to_ascii_lowercase().starts_with("sk8") || look_at != 0 {
        return false;
    }
    is_sparkle_spritegen(tex_path)
        && (box_w > 24.0 || box_h > 30.0)
        && box_w <= 90.0
        && box_h <= 90.0
}
