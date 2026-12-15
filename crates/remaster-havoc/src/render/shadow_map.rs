//! The shadow map on the GPU: the depth texture characters are drawn into
//! from the sun (see `shadow.rs`), and the group the level shader reads it by.

use egui_wgpu::wgpu;

use super::deform::DeformField;
use super::shadow::{ShadowUniform, MAP_SIZE};
use super::{level, Blend, LevelScene, DEPTH_FORMAT};

pub struct ShadowMap {
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    /// The sun's camera, for the pass that draws into the map.
    pass_group: wgpu::BindGroup,
    /// What the level shader binds (group 2: shadow map + terrain deformation heightfield).
    pub receive_layout: wgpu::BindGroupLayout,
    receive_groups: [wgpu::BindGroup; 2],
    casters: Casters,
}

/// The pipelines that draw casters into a depth map (the sun's and the
/// point lights'): opaque parts, and cut-out parts that test their alpha.
pub struct Casters {
    opaque: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
}

impl Casters {
    pub fn new(device: &wgpu::Device, camera_layout: &wgpu::BindGroupLayout, material_layout: &wgpu::BindGroupLayout) -> Casters {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shadow"), source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()) });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("shadow"), bind_group_layouts: &[Some(camera_layout), Some(material_layout)], immediate_size: 0 });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2];
        let make = |cutout: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if cutout { "shadow cutout" } else { "shadow opaque" }),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<level::Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attributes })],
                },
                // no culling: both sides of a thin part block the light
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: cutout.then_some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_cutout"), compilation_options: Default::default(), targets: &[] }),
                multiview_mask: None,
                cache: None,
            })
        };
        Casters { opaque: make(false), cutout: make(true) }
    }

    pub fn pipeline(&self, cutout: bool) -> &wgpu::RenderPipeline {
        if cutout {
            &self.cutout
        } else {
            &self.opaque
        }
    }
}

impl ShadowMap {
    pub fn new(
        device: &wgpu::Device,
        camera_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        deform: &DeformField,
    ) -> ShadowMap {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d { width: MAP_SIZE, height: MAP_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow uniform"),
            size: std::mem::size_of::<ShadowUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pass_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow camera"),
            layout: camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        let receive_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow receive"),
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
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let make_receive = |idx: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow receive"),
                layout: &receive_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: deform.info_buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&deform.views[idx]) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&deform.sampler) },
                ],
            })
        };
        let receive_groups = [make_receive(0), make_receive(1)];

        let casters = Casters::new(device, camera_layout, material_layout);
        ShadowMap { view, buffer, pass_group, receive_layout, receive_groups, casters }
    }

    pub fn receive_group(&self, deform_idx: usize) -> &wgpu::BindGroup {
        &self.receive_groups[deform_idx & 1]
    }

    /// Uploads this frame's shadow (or none) and draws the characters into the map.
    pub fn render(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, scene: &LevelScene, time: f32) {
        let Some(shadow) = &scene.shadow else {
            queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&ShadowUniform::OFF));
            return;
        };
        let Some(vertices) = scene.dynamic_buffer.as_ref() else {
            queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&ShadowUniform::OFF));
            return;
        };
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&shadow.fit.uniform));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow map"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.pass_group, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        let mut current = None;
        for &i in &shadow.casters {
            let d = &scene.draws[i];
            let cutout = d.blend == Blend::Cutout;
            if current != Some(cutout) {
                pass.set_pipeline(self.casters.pipeline(cutout));
                current = Some(cutout);
            }
            pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
            pass.draw(d.vertices.clone(), 0..1);
        }
    }
}
