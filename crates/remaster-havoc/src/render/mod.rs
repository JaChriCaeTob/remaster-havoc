//! The 3D renderer. It draws a level's static geometry into the window
//! before the menus and overlays are drawn on top.
//!
//! Engine space is right-handed with Z up, as the game stores it. Depth is
//! reversed (near = 1, far = 0) for precision over large levels, with 4×
//! multisampling; cut-out textures (leaves, fences) use alpha to coverage, so
//! they need no sorting and get smooth edges.
//!
//! A frame: the ripple simulation (when there is modern water), the level
//! mirrored in the nearest water surface (its reflection), the opaque
//! geometry, then the blended geometry and the water, which reads the
//! opaque pass's depth.

pub mod ao;
pub mod camera;
pub mod characters;
pub mod effects;
pub mod environment;
pub mod cloth;
pub mod crystal;
pub mod deform;
pub mod flame;
pub mod foliage;
pub mod godrays;
pub mod light_pass;
pub mod lighting;
pub mod lights;
pub mod particles;
pub mod rain;
pub mod scatter;
pub mod shadow;
pub mod shadow_map;
pub mod shells;
pub mod static_geo;
pub mod level;
pub mod post;
pub mod tessellate;
pub mod texture;
pub mod water;
pub mod wind;

use std::collections::HashMap;

use egui_wgpu::wgpu;
use r3_data::level::geometry::Wrap;

pub use camera::FlyCamera;
pub use level::{LevelScene, LevelSceneData};

pub const SAMPLES: u32 = 4;
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Off-screen HDR scene buffer format (resolved before bloom and tone mapping).
pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// How a draw blends with what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Blend {
    Opaque,
    Cutout,
    /// Premultiplied alpha blending.
    Alpha,
    Additive,
    /// Modern water (its own shader; premultiplied alpha blending).
    Water,
    /// Modern faceted crystal / gem (its own shader; reads resolved opaque scene
    /// for screen-space refraction and writes front-facet depth).
    Crystal,
}

impl Blend {
    /// Drawn after the opaque geometry, sorted, without writing depth.
    pub fn is_blended(self) -> bool {
        matches!(self, Blend::Alpha | Blend::Additive | Blend::Water | Blend::Crystal)
    }

    /// The shader's code for the blending (`Material.params.z`).
    pub fn shader_code(self) -> u32 {
        match self {
            Blend::Opaque | Blend::Cutout | Blend::Crystal => 0,
            Blend::Additive => 1,
            Blend::Alpha | Blend::Water => 2,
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
    /// Points with dot(xyz, p) < w are cut away; zero keeps everything.
    pub clip: [f32; 4],
    /// The wind plants move in.
    pub wind: wind::WindUniform,
    /// Up to 4 nearby visible non-lava/non-acid water XY footprints `[lo.x, lo.y, hi.x, hi.y]`.
    pub water_boxes: [[f32; 4]; 4],
    /// Surface Z of each water volume in `water_boxes` (`< -1e8` = inactive slot).
    pub water_zs: [f32; 4],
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
                // Gentle atmospheric fallback haze for sectors without authored fog
                // so distant level boundaries dissolve softly instead of popping into void.
                self.fog_color = [0.07, 0.10, 0.16, 1.0];
                self.fog = [70.0, 230.0, 0.0, 0.88];
                self.background = [0.05, 0.07, 0.12, 1.0];
            }
        }
    }
}

struct Targets {
    size: (u32, u32),
    gen: u64,
    color: wgpu::TextureView,
    /// Opaque + AO scene resolved before crystals/blended passes, sampled by
    /// `crystal.wgsl` for screen-space refraction.
    opaque_resolved: wgpu::TextureView,
    resolved: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// A camera's uniform buffer and its bind group.
struct CameraSlot {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl CameraSlot {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, label: &str) -> CameraSlot {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        CameraSlot { buffer, group }
    }
}

/// Pipeline key: blending, back-face culling, mirrored (the reflection pass
/// sees geometry mirrored, so its front faces wind the other way).
type PipelineKey = (Blend, bool, bool);

pub struct Renderer {
    pub(crate) material_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// Deferred shader + layout for lazily building the 8 `mirrored = true`
    /// reflection pipelines on the first level that actually renders a reflection.
    mirrored_init: Option<(wgpu::ShaderModule, wgpu::PipelineLayout)>,
    samplers: HashMap<Wrap, wgpu::Sampler>,
    camera: CameraSlot,
    reflection_camera: CameraSlot,
    shadow: shadow_map::ShadowMap,
    deform: deform::DeformField,
    shells: shells::ShellPass,
    scatter: scatter::ScatterPass,
    pub(crate) lights: light_pass::LightPass,
    water: water::Water,
    crystal: crystal::Crystal,
    flame: flame::FlamePass,
    ao: ao::AoPass,
    godrays: godrays::GodRayPass,
    particles: particles::AtmosphericParticles,
    rain: rain::RainSystem,
    tessellator: tessellate::Tessellator,
    post: post::PostPass,
    targets: Option<Targets>,
    targets_gen: u64,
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
        let deform = deform::DeformField::new(device);
        let rain = rain::RainSystem::new(device);
        let shadow = shadow_map::ShadowMap::new(device, &camera_layout, &material_layout, &deform, &rain);
        let shells = shells::ShellPass::new(device, &camera_layout, &material_layout, &shadow.receive_layout);
        let lights = light_pass::LightPass::new(device, &camera_layout, &material_layout);
        let scatter = scatter::ScatterPass::new(device, &camera_layout, &shadow.receive_layout, &lights.layout);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("level"),
            bind_group_layouts: &[Some(&camera_layout), Some(&material_layout), Some(&shadow.receive_layout), Some(&lights.layout)],
            immediate_size: 0,
        });
        let mut pipelines = HashMap::new();
        for blend in [Blend::Opaque, Blend::Cutout, Blend::Alpha, Blend::Additive] {
            for cull in [false, true] {
                pipelines.insert((blend, cull, false), pipeline(device, &layout, &shader, HDR_FORMAT, blend, cull, false));
            }
        }
        let camera = CameraSlot::new(device, &camera_layout, "camera");
        let reflection_camera = CameraSlot::new(device, &camera_layout, "reflection camera");
        let water = water::Water::new(device, HDR_FORMAT, &camera_layout, &material_layout);
        let crystal = crystal::Crystal::new(device, HDR_FORMAT, &camera_layout, &material_layout);
        let flame = flame::FlamePass::new(device, HDR_FORMAT, &camera_layout);
        let ao = ao::AoPass::new(device, HDR_FORMAT);
        let godrays = godrays::GodRayPass::new(device);
        let particles = particles::AtmosphericParticles::new(device);
        let tessellator = tessellate::Tessellator::new(device);
        let post = post::PostPass::new(device, format);
        Self {
            material_layout,
            pipelines,
            mirrored_init: Some((shader, layout)),
            samplers: HashMap::new(),
            camera,
            reflection_camera,
            shadow,
            deform,
            shells,
            scatter,
            lights,
            water,
            crystal,
            flame,
            ao,
            godrays,
            particles,
            rain,
            tessellator,
            post,
            targets: None,
            targets_gen: 0,
        }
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

    fn targets(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            let make = |format, samples, usage, label| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: samples,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
            self.targets_gen = self.targets_gen.wrapping_add(1);
            self.targets = Some(Targets {
                size,
                gen: self.targets_gen,
                color: make(HDR_FORMAT, SAMPLES, attachment, "scene hdr color"),
                opaque_resolved: make(HDR_FORMAT, 1, attachment | wgpu::TextureUsages::TEXTURE_BINDING, "scene hdr opaque resolved"),
                resolved: make(HDR_FORMAT, 1, attachment | wgpu::TextureUsages::TEXTURE_BINDING, "scene hdr resolved"),
                // the water and SSAO read it to see scene depth
                depth: make(DEPTH_FORMAT, SAMPLES, attachment | wgpu::TextureUsages::TEXTURE_BINDING, "scene depth"),
            });
        }
    }

    /// Draws a level into `target` (the window's frame).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        scene: &LevelScene,
        camera: &CameraUniform,
        water_input: &water::WaterInput,
        post_overrides: post::PostOverrides,
    ) {
        let mut cam = *camera;
        let eye = glam::Vec3::from_slice(&cam.eye[..3]);
        cam.time[1] = if scene.modern() { 1.0 } else { 0.0 };
        let mut underwater = false;
        cam.water_boxes = [[0.0; 4]; 4];
        cam.water_zs = [-1.0e9; 4];
        if scene.modern() {
            let volumes = scene.nearby_water_volumes(eye);
            if !volumes.is_empty() {
                cam.time[2] = volumes[0].1;
                cam.time[3] = 1.0;
                for (i, &(bounds, wz)) in volumes.iter().take(4).enumerate() {
                    cam.water_boxes[i] = bounds;
                    cam.water_zs[i] = wz;
                    if eye.x >= bounds[0]
                        && eye.x <= bounds[2]
                        && eye.y >= bounds[1]
                        && eye.y <= bounds[3]
                        && eye.z < wz - 0.15
                    {
                        underwater = true;
                    }
                }
            } else {
                cam.time[2] = 0.0;
                cam.time[3] = 0.0;
            }
        }
        queue.write_buffer(&self.camera.buffer, 0, bytemuck::bytes_of(&cam));
        let particle_preset = scene.particle_preset(underwater);
        let godray_preset = scene.godray_preset(underwater);
        let time = cam.time[0];
        let [r, g, b, _] = cam.background.map(f64::from);
        let clear = wgpu::Color { r, g, b, a: 1.0 };
        self.targets(device, size);

        // GPU adaptive character PN-Triangle tessellation runs first so shadow,
        // point-light shadow, reflection, and main passes all read smooth vertices.
        if let Some((tess_in, tess_out, tri_count, buf_gens)) = scene.tess_buffers() {
            self.tessellator.dispatch(device, queue, encoder, tess_in, tess_out, tri_count, buf_gens);
        }

        // Interactive snow / sand / mud deformation heightfield (zero GPU cost in other levels)
        if scene.has_deform() {
            let (center, stamps) = scene.deform_stamps(eye);
            self.deform.step(queue, encoder, center, scene.last_dt(), &stamps);
        } else {
            self.deform.set_inactive(queue);
        }
        let shadow_receive_idx = self.deform.current_index();

        // GPU compute atmospheric particles + sky-occluded rain streaks & ground splashes
        self.particles.step(queue, encoder, &cam, scene.last_dt(), particle_preset);
        self.rain.prepare(queue, encoder, scene, &cam, scene.last_dt(), underwater);

        // characters' + static world/foliage sun shadows first: every pass below reads the maps
        self.shadow.render(queue, encoder, scene, &cam, eye, time);
        self.lights.render(queue, encoder, scene, eye, time);

        let has_water = scene.draws.iter().any(|d| d.blend == Blend::Water);
        let plane = if has_water { scene.reflection_plane(eye) } else { None };
        let any_solid_mirror = has_water && (0..scene.draws.len()).any(|i| scene.is_solid_mirror_draw(i));
        if scene.has_real_water() {
            self.water.simulate(device, queue, encoder, water_input);
        }

        // what the water reflects: the level mirrored in its plane (half-res for rippled
        // water, full-res for crisp planar solid mirrors such as `Flash_30`)
        match plane {
            Some(plane) => {
                if let Some((shader, layout)) = self.mirrored_init.take() {
                    for blend in [Blend::Opaque, Blend::Cutout, Blend::Alpha, Blend::Additive] {
                        for cull in [false, true] {
                            self.pipelines.insert((blend, cull, true), pipeline(device, &layout, &shader, HDR_FORMAT, blend, cull, true));
                        }
                    }
                }
                let mirrored = water::mirrored_camera(&cam, plane);
                queue.write_buffer(&self.reflection_camera.buffer, 0, bytemuck::bytes_of(&mirrored));
                let order: Vec<usize> = scene
                    .draw_order_for_reflection(glam::Vec3::from_slice(&mirrored.eye[..3]), eye)
                    .into_iter()
                    .filter(|&i| scene.draws[i].blend != Blend::Water)
                    .collect();
                let (color, resolved, depth) = self.water.reflection_target(device, size, any_solid_mirror);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("reflection"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color,
                        depth_slice: None,
                        resolve_target: Some(resolved),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Discard },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.reflection_camera.group, &[]);
                draw_list(&mut pass, &self.pipelines, self.shadow.receive_group(shadow_receive_idx), scene, &order, true, time);
            }
            None => self.water.no_reflection(),
        }

        let order = scene.draw_order(eye);
        let split = order.iter().position(|&i| scene.draws[i].blend.is_blended()).unwrap_or(order.len());
        let mut has_non_glass_crystal = false;
        let mut has_glass = false;
        let mut has_solid_mirror = false;
        for &i in &order[split..] {
            let d = &scene.draws[i];
            if d.vertices.is_empty() {
                continue;
            }
            if d.blend == Blend::Crystal {
                if scene.is_glass_draw(i) {
                    has_glass = true;
                } else {
                    has_non_glass_crystal = true;
                }
            } else if scene.is_solid_mirror_draw(i) {
                has_solid_mirror = true;
            }
        }
        let has_crystal = has_non_glass_crystal || has_glass;
        let sun_to_light = post_overrides.sun_override.unwrap_or_else(|| scene.sun_to_light(eye));
        let prepared_shells = self.shells.prepare(queue, scene, eye, sun_to_light);
        self.scatter.prepare(queue, scene, eye);
        let targets = self.targets.as_ref().unwrap();

        // opaque and cut-out geometry (+ 3D instanced shell grass/moss/velvet in the same pass);
        // the depth is kept for SSAO, SSGI, SSR, water, and depth-based effects.
        // In modern mode, resolve `targets.color` into `targets.opaque_resolved` right on the
        // opaque pass end (hardware tile resolve) so half-res SSGI & SSR read it with zero extra copy.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level opaque"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color,
                    depth_slice: None,
                    resolve_target: scene.modern().then_some(&targets.opaque_resolved),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.camera.group, &[]);
            draw_list(&mut pass, &self.pipelines, self.shadow.receive_group(shadow_receive_idx), scene, &order[..split], false, time);
            self.shells.draw(&mut pass, self.shadow.receive_group(shadow_receive_idx), scene, &prepared_shells, time);
            self.scatter.draw(&mut pass, self.shadow.receive_group(shadow_receive_idx), scene, eye);
        }

        // screen-space ambient occlusion, contact shadows, and glossy floor SSR
        // over the opaque scene before crystals/blended/water/glows; also resolves
        // `targets.color` into `targets.opaque_resolved` when crystals need refraction.
        if scene.modern() {
            let ssr_strength = scene.ssr_strength();
            self.ao.render(
                device,
                queue,
                encoder,
                size,
                &cam,
                sun_to_light,
                ssr_strength,
                &targets.depth,
                &targets.color,
                &targets.opaque_resolved,
                &self.rain,
                targets.gen,
                has_crystal,
            );
        }

        // Prepare cached water bind group once for both solid planar mirrors and regular water draws.
        if has_water {
            self.water.prepare_bind_group(device, queue, &cam, plane, size, &targets.depth, targets.gen);
        }
        if has_solid_mirror {
            if let Some(group) = self.water.active_bind_group() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level planar mirrors"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.color,
                        depth_slice: None,
                        resolve_target: has_crystal.then_some(&targets.opaque_resolved),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &targets.depth,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.camera.group, &[]);
                pass.set_bind_group(2, group, &[]);
                let mut current_cull = None;
                let mut buffer = None;
                for &i in &order[split..] {
                    if !scene.is_solid_mirror_draw(i) {
                        continue;
                    }
                    let d = &scene.draws[i];
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    if current_cull != Some(d.cull) {
                        pass.set_pipeline(self.water.pipeline(d.cull));
                        current_cull = Some(d.cull);
                    }
                    pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                    pass.draw(d.vertices.clone(), 0..1);
                }
            }
        }

        // Prepare 3D volumetric flames once; when crystals/bubbles are visible,
        // also composite flames into `targets.opaque_resolved` BEFORE `crystal_pass`
        // (while `targets.depth` still holds only opaque scene depth) so flames
        // behind bubbles/glass are refracted with chromatic dispersion. After
        // `crystal_pass` writes bubble front depth, the main flame draw in
        // `level blended` automatically depth-clips behind bubbles and renders
        // normally outside or in front of them.
        let visible_flames = scene.visible_flames(eye);
        let flame_count = self.flame.prepare(device, queue, &cam, size, &targets.depth, targets.gen, &visible_flames);
        if has_crystal {
            if let Some(count) = flame_count {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level flame refraction backdrop"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.opaque_resolved,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                self.flame.draw_bg(&mut pass, &self.camera.group, count);
            }
        }

        // Two-stage crystal/glass refraction:
        // 1. Gems, gold crowns, bubbles, and liquid bottles draw first; when glass
        //    windows/tubes are also visible, hardware tile-resolve updates
        //    `targets.opaque_resolved` in-place so Pass 2 refracts gems behind glass
        //    instead of overwriting them (e.g. yellow gems inside `Fact_22` tubes).
        // 2. Refractive glass windows & factory tubes draw second reading the updated backdrop.
        if has_non_glass_crystal {
            self.crystal.prepare(device, queue, &cam, size, &targets.opaque_resolved, targets.gen);
            if let Some(crystal_group) = self.crystal.active_bind_group() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level crystal"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &targets.depth,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.camera.group, &[]);
                pass.set_bind_group(2, crystal_group, &[]);
                let mut current_cull = None;
                let mut buffer = None;
                for &i in &order[split..] {
                    let d = &scene.draws[i];
                    if d.blend != Blend::Crystal || scene.is_glass_draw(i) {
                        continue;
                    }
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    if current_cull != Some(d.cull) {
                        pass.set_pipeline(self.crystal.pipeline(d.cull));
                        current_cull = Some(d.cull);
                    }
                    pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                    pass.draw(d.vertices.clone(), 0..1);
                }
            }
        }
        if has_glass {
            if has_non_glass_crystal {
                // Separate hardware MSAA resolve pass so `targets.opaque_resolved` is
                // never simultaneously sampled (RESOURCE) and resolved into (COLOR_TARGET).
                {
                    let _resolve = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("level crystal->glass resolve"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &targets.color,
                            depth_slice: None,
                            resolve_target: Some(&targets.opaque_resolved),
                            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                }
                if let Some(count) = flame_count {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("level glass flame backdrop"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &targets.opaque_resolved,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    self.flame.draw_bg(&mut pass, &self.camera.group, count);
                }
            }
            self.crystal.prepare(device, queue, &cam, size, &targets.opaque_resolved, targets.gen);
            if let Some(glass_group) = self.crystal.active_bind_group() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level glass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &targets.depth,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.camera.group, &[]);
                pass.set_bind_group(2, glass_group, &[]);
                let mut current_cull = None;
                let mut buffer = None;
                for &i in &order[split..] {
                    let d = &scene.draws[i];
                    if d.blend != Blend::Crystal || !scene.is_glass_draw(i) {
                        continue;
                    }
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    if current_cull != Some(d.cull) {
                        pass.set_pipeline(self.crystal.pipeline(d.cull));
                        current_cull = Some(d.cull);
                    }
                    pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                    pass.draw(d.vertices.clone(), 0..1);
                }
            }
        }

        // blended geometry, water, and 3D volumetric flames over opaque; depth is read-only; resolves into HDR buffer
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level blended"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color,
                    depth_slice: None,
                    resolve_target: Some(&targets.resolved),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &targets.depth, depth_ops: None, stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.camera.group, &[]);
            let mut current = None;
            let mut buffer = None;
            for &i in &order[split..] {
                let d = &scene.draws[i];
                if d.blend == Blend::Crystal || (has_solid_mirror && scene.is_solid_mirror_draw(i)) {
                    continue;
                }
                if !set_buffer(&mut pass, scene, d, &mut buffer) {
                    continue;
                }
                if d.blend == Blend::Water {
                    let Some(group) = self.water.active_bind_group() else { continue };
                    pass.set_pipeline(self.water.pipeline(d.cull));
                    pass.set_bind_group(2, group, &[]);
                    current = None;
                } else {
                    let key = (d.blend, d.cull, false);
                    if current != Some(key) {
                        pass.set_pipeline(&self.pipelines[&key]);
                        // group 2 is the water's after a water draw: the shadow map again
                        pass.set_bind_group(2, self.shadow.receive_group(shadow_receive_idx), &[]);
                        pass.set_bind_group(3, &scene.lights.bind_group, &[]);
                        current = Some(key);
                    }
                }
                pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                pass.draw(d.vertices.clone(), 0..1);
            }
            if let Some(count) = flame_count {
                self.flame.draw(&mut pass, &self.camera.group, count);
            }
            self.particles.draw(&mut pass, particle_preset);
            self.rain.draw(&mut pass);
        }

        // Half-resolution volumetric god rays & biome light shafts bilaterally composited onto HDR resolved
        let targets = self.targets.as_ref().unwrap();
        if scene.modern() {
            self.godrays.render(
                device,
                queue,
                encoder,
                size,
                &cam,
                sun_to_light,
                godray_preset,
                &targets.depth,
                &targets.resolved,
                targets.gen,
            );
        }

        // HDR heat haze + optional bokeh DoF + bloom + ACES filmic tone mapping into the window target
        let vp = glam::Mat4::from_cols_array_2d(&cam.view_proj);
        let heat_emitters = scene.heat_emitters(eye, vp);
        self.post.render(
            device,
            queue,
            encoder,
            size,
            &cam,
            &targets.depth,
            &targets.resolved,
            targets.gen,
            target,
            scene.modern(),
            post_overrides,
            &heat_emitters,
        );
    }
}

/// Binds the vertex buffer a draw's vertices are in, if not bound yet;
/// false when it has none.
fn set_buffer(pass: &mut wgpu::RenderPass<'_>, scene: &LevelScene, d: &level::GpuDraw, bound: &mut Option<bool>) -> bool {
    if *bound == Some(d.dynamic) {
        return true;
    }
    let buffer = if d.dynamic { scene.dynamic_buffer.as_ref() } else { Some(&scene.vertex_buffer) };
    let Some(buffer) = buffer else { return false };
    pass.set_vertex_buffer(0, buffer.slice(..));
    *bound = Some(d.dynamic);
    true
}

/// Draws the given draws (no water) with the level pipelines.
fn draw_list(
    pass: &mut wgpu::RenderPass<'_>,
    pipelines: &HashMap<PipelineKey, wgpu::RenderPipeline>,
    shadow: &wgpu::BindGroup,
    scene: &LevelScene,
    order: &[usize],
    mirrored: bool,
    time: f32,
) {
    pass.set_bind_group(2, shadow, &[]);
    pass.set_bind_group(3, &scene.lights.bind_group, &[]);
    let mut current = None;
    let mut buffer = None;
    for &i in order {
        let d = &scene.draws[i];
        if !set_buffer(pass, scene, d, &mut buffer) {
            continue;
        }
        let mat_idx = if mirrored { d.reflection_material.unwrap_or(d.material) } else { d.material };
        let mat_blend = if mirrored && d.reflection_material.is_some() {
            scene.materials[mat_idx].blend
        } else {
            d.blend
        };
        let blend = if mat_blend == Blend::Crystal { Blend::Opaque } else { mat_blend };
        let key = (blend, d.cull, mirrored);
        if current != Some(key) {
            pass.set_pipeline(&pipelines[&key]);
            current = Some(key);
        }
        pass.set_bind_group(1, scene.materials[mat_idx].bind_group(time), &[]);
        pass.draw(d.vertices.clone(), 0..1);
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Blend,
    cull: bool,
    mirrored: bool,
) -> wgpu::RenderPipeline {
    let (color_blend, depth_write) = match blend {
        Blend::Opaque | Blend::Cutout | Blend::Crystal => (None, true),
        Blend::Alpha | Blend::Water => (Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), false),
        Blend::Additive => (
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                alpha: wgpu::BlendComponent::OVER,
            }),
            false,
        ),
    };
    let front_face = match (mirrored, level::FRONT_FACE) {
        (false, f) => f,
        (true, wgpu::FrontFace::Ccw) => wgpu::FrontFace::Cw,
        (true, wgpu::FrontFace::Cw) => wgpu::FrontFace::Ccw,
    };
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2, 3 => Float32x2, 4 => Float32x2, 5 => Float32x4, 6 => Float32x3];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("level {blend:?}{}{}", if cull { " culled" } else { "" }, if mirrored { " mirrored" } else { "" })),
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
            front_face,
            cull_mode: cull.then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            // Positive reverse-Z bias prevents coplanar additive glow overlays
            // (e.g. `moor_60` `lan_balconad.gf` runes) from z-fighting their host stone.
            bias: if blend == Blend::Additive {
                wgpu::DepthBiasState { constant: 4, slope_scale: 1.5, clamp: 0.0 }
            } else {
                Default::default()
            },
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
