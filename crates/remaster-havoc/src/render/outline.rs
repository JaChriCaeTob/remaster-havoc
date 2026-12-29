//! Secret Finder 3D glowing outline & through-wall X-ray silhouette pass.
//!
//! Renders color-coded luminous outlines around uncollected Matuvus, Tribelles,
//! Teensie Cages, and stage secrets (breakable secret walls/doors, secret gems,
//! and 3D beacons for trigger-only secrets) when `Cheats::secret_finder` is on.

use std::collections::HashMap;
use std::ops::Range;

use egui_wgpu::wgpu;
use glam::Vec3;

use super::level::{GpuVertex, LevelScene};
use super::{DEPTH_FORMAT, SAMPLES};

const MAX_OUTLINE_ITEMS: usize = 256;

/// One 3D mesh draw queued for a Secret Finder glowing outline this frame.
#[derive(Clone)]
pub struct OutlineDraw {
    pub vertices: Range<u32>,
    pub dynamic: bool,
    pub mover_slot: u32,
    /// HDR glow color (`rgb` > 1.0 feeds bloom; `a` = hull thickness scale).
    pub color: [f32; 4],
    pub center: Vec3,
    pub phase: f32,
}

/// One floating 3D crystal beacon rendered for an unfound secret trigger that
/// has no visible character or mover geometry of its own (e.g. a secret room
/// floor trigger or hidden alcove).
#[derive(Clone, Copy)]
pub struct OutlineBeacon {
    pub position: Vec3,
    pub color: [f32; 4],
    pub phase: f32,
}

/// Category of an uncollected Secret Finder target (used for HUD directional
/// compass arrows and high-contrast color coding).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretFinderKind {
    Matuvu,
    Tribelle,
    Cage,
    Secret,
}

impl SecretFinderKind {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Matuvu => "Matuvu",
            Self::Tribelle => "Tribelle",
            Self::Cage => "Teensie Cage",
            Self::Secret => "Secret",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Matuvu => [54, 244, 198],
            Self::Tribelle => [246, 114, 255],
            Self::Cage => [255, 212, 68],
            Self::Secret => [255, 146, 52],
        }
    }
}

/// World-space position and category of one active uncollected Secret Finder
/// target, fed to the HUD compass/arrow overlay.
#[derive(Clone, Copy, Debug)]
pub struct SecretFinderTarget {
    pub position: Vec3,
    pub kind: SecretFinderKind,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct OutlineUniform {
    color: [f32; 4],
    center_phase: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum OutlineMode {
    XrayDark,
    Xray,
    DarkHull,
    Hull,
    Rim,
}

pub struct OutlinePass {
    pipelines: HashMap<(OutlineMode, u32), wgpu::RenderPipeline>,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    stride: u32,
    beacon_buf: Option<wgpu::Buffer>,
    beacon_cap: usize,
    beacon_count: u32,
    beacon_items: Vec<(u32, Range<u32>)>,
    draw_offsets: Vec<u32>,
}

impl OutlinePass {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        camera_layout: &wgpu::BindGroupLayout,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("secret finder outline"),
            source: wgpu::ShaderSource::Wgsl(include_str!("outline.wgsl").into()),
        });
        let align = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let raw_size = std::mem::size_of::<OutlineUniform>() as u32;
        let stride = raw_size.div_ceil(align) * align;

        let param_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("outline params"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(raw_size as u64),
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("outline"),
            bind_group_layouts: &[Some(camera_layout), Some(&param_layout)],
            immediate_size: 0,
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("outline uniforms"),
            size: (stride as u64) * (MAX_OUTLINE_ITEMS as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("outline params"),
            layout: &param_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(raw_size as u64),
                }),
            }],
        });

        let mut pipelines = HashMap::new();
        for samples in [1, SAMPLES] {
            for mode in [
                OutlineMode::XrayDark,
                OutlineMode::Xray,
                OutlineMode::DarkHull,
                OutlineMode::Hull,
                OutlineMode::Rim,
            ] {
                let (vs, fs, cull, depth_cmp, blend, bias) = match mode {
                    OutlineMode::XrayDark => (
                        "vs_surface",
                        "fs_xray_dark",
                        Some(wgpu::Face::Back),
                        wgpu::CompareFunction::Less,
                        wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                        wgpu::DepthBiasState::default(),
                    ),
                    OutlineMode::Xray => (
                        "vs_surface",
                        "fs_xray",
                        Some(wgpu::Face::Back),
                        // Reverse-Z: Less passes ONLY when occluded behind closer walls/floors.
                        wgpu::CompareFunction::Less,
                        wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent::OVER,
                        },
                        wgpu::DepthBiasState::default(),
                    ),
                    OutlineMode::DarkHull => (
                        "vs_dark_hull",
                        "fs_dark_hull",
                        Some(wgpu::Face::Front),
                        wgpu::CompareFunction::GreaterEqual,
                        wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                        wgpu::DepthBiasState::default(),
                    ),
                    OutlineMode::Hull => (
                        "vs_hull",
                        "fs_hull",
                        // Inverted-hull back-faces frame the outer silhouette cleanly.
                        Some(wgpu::Face::Front),
                        wgpu::CompareFunction::GreaterEqual,
                        wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                        wgpu::DepthBiasState::default(),
                    ),
                    OutlineMode::Rim => (
                        "vs_surface",
                        "fs_rim",
                        Some(wgpu::Face::Back),
                        wgpu::CompareFunction::GreaterEqual,
                        wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent::OVER,
                        },
                        // Tiny positive reverse-Z bias lets the visible Fresnel rim hug the surface cleanly.
                        wgpu::DepthBiasState { constant: 2, slope_scale: 0.5, clamp: 0.0 },
                    ),
                };
                let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(match mode {
                        OutlineMode::XrayDark => "outline xray dark",
                        OutlineMode::Xray => "outline xray",
                        OutlineMode::DarkHull => "outline dark hull",
                        OutlineMode::Hull => "outline hull",
                        OutlineMode::Rim => "outline rim",
                    }),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<GpuVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: GpuVertex::ATTRIBUTES,
                        })],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        front_face: super::level::FRONT_FACE,
                        cull_mode: cull,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(depth_cmp),
                        stencil: Default::default(),
                        bias,
                    }),
                    multisample: wgpu::MultisampleState {
                        count: samples,
                        mask: !0,
                        alpha_to_coverage_enabled: false,
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(blend),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache,
                });
                pipelines.insert((mode, samples), pipe);
            }
        }

        Self {
            pipelines,
            uniform_buf,
            bind_group,
            stride,
            beacon_buf: None,
            beacon_cap: 0,
            beacon_count: 0,
            beacon_items: Vec::new(),
            draw_offsets: Vec::new(),
        }
    }

    /// Uploads per-item uniforms and any 3D trigger-only secret beacons for this frame.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &LevelScene,
        time: f32,
    ) {
        self.draw_offsets.clear();
        self.beacon_items.clear();
        self.beacon_count = 0;

        let draws = scene.outline_draws();
        let beacons = scene.outline_beacons();
        if draws.is_empty() && beacons.is_empty() {
            return;
        }

        let total = (draws.len() + beacons.len()).min(MAX_OUTLINE_ITEMS);
        let mut raw = vec![0u8; total * self.stride as usize];
        let mut slot = 0usize;

        for d in draws {
            if slot >= MAX_OUTLINE_ITEMS {
                break;
            }
            let u = OutlineUniform {
                color: d.color,
                center_phase: [d.center.x, d.center.y, d.center.z, d.phase],
            };
            let off = slot * self.stride as usize;
            raw[off..off + std::mem::size_of::<OutlineUniform>()].copy_from_slice(bytemuck::bytes_of(&u));
            self.draw_offsets.push(off as u32);
            slot += 1;
        }

        if !beacons.is_empty() && slot < MAX_OUTLINE_ITEMS {
            let mut bverts: Vec<GpuVertex> = Vec::with_capacity(beacons.len() * 192);
            for b in beacons {
                if slot >= MAX_OUTLINE_ITEMS {
                    break;
                }
                let bob = (time * 2.2 + b.phase).sin() * 0.16;
                let spin = time * 1.4 + b.phase;
                let center = b.position + Vec3::Z * (0.95 + bob);
                let start = bverts.len() as u32;
                append_beacon_rings(center, 0.62, 0.085, spin, &mut bverts);
                let end = bverts.len() as u32;
                let u = OutlineUniform {
                    color: b.color,
                    center_phase: [center.x, center.y, center.z, b.phase],
                };
                let off = slot * self.stride as usize;
                raw[off..off + std::mem::size_of::<OutlineUniform>()].copy_from_slice(bytemuck::bytes_of(&u));
                self.beacon_items.push((off as u32, start..end));
                slot += 1;
            }
            self.beacon_count = bverts.len() as u32;
            if !bverts.is_empty() {
                if self.beacon_cap < bverts.len() {
                    let cap = bverts.len().next_power_of_two().max(96);
                    self.beacon_buf = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("secret finder beacons"),
                        size: (cap * std::mem::size_of::<GpuVertex>()) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    self.beacon_cap = cap;
                }
                queue.write_buffer(self.beacon_buf.as_ref().unwrap(), 0, bytemuck::cast_slice(&bverts));
            }
        }

        if slot > 0 {
            queue.write_buffer(&self.uniform_buf, 0, &raw[..slot * self.stride as usize]);
        }
    }

    /// Renders all glowing outlines and through-wall silhouettes inside the active HDR pass.
    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        scene: &'a LevelScene,
        samples: u32,
    ) {
        let draws = scene.outline_draws();
        if self.draw_offsets.is_empty() && self.beacon_items.is_empty() {
            return;
        }
        let n_draws = self.draw_offsets.len().min(draws.len());

        for mode in [
            OutlineMode::XrayDark,
            OutlineMode::Xray,
            OutlineMode::DarkHull,
            OutlineMode::Hull,
            OutlineMode::Rim,
        ] {
            pass.set_pipeline(&self.pipelines[&(mode, samples)]);
            let mut cur_buf: Option<bool> = None;
            for i in 0..n_draws {
                let d = &draws[i];
                if d.vertices.is_empty() {
                    continue;
                }
                if cur_buf != Some(d.dynamic) {
                    let buf = if d.dynamic {
                        let Some(b) = scene.dynamic_buffer.as_ref() else { continue };
                        b
                    } else {
                        &scene.vertex_buffer
                    };
                    pass.set_vertex_buffer(0, buf.slice(..));
                    cur_buf = Some(d.dynamic);
                }
                pass.set_bind_group(1, &self.bind_group, &[self.draw_offsets[i]]);
                pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
            }
            if let Some(bbuf) = self.beacon_buf.as_ref().filter(|_| !self.beacon_items.is_empty()) {
                pass.set_vertex_buffer(0, bbuf.slice(..));
                for (off, range) in &self.beacon_items {
                    pass.set_bind_group(1, &self.bind_group, &[*off]);
                    pass.draw(range.clone(), 0..1);
                }
            }
        }
    }
}

/// Appends a sleek pair of tilted glowing 3D orbital rings (gyroscope halo) for
/// trigger-only secrets that have no character or mover mesh of their own, clearly
/// distinct from Rayman 3's vertical faceted gems.
fn append_beacon_rings(center: Vec3, radius: f32, tube_r: f32, yaw: f32, out: &mut Vec<GpuVertex>) {
    const SEG: usize = 16;
    const RING_SIDES: usize = 6;
    let push_v = |p: Vec3, n: Vec3, out: &mut Vec<GpuVertex>| {
        out.push(GpuVertex::from_vertex(&super::level::Vertex {
            position: p.into(),
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0, 0.0],
            wind: [0.0; 4],
            normal: n.into(),
        }));
    };
    let tilts = [
        glam::Quat::from_rotation_z(yaw) * glam::Quat::from_rotation_x(0.55),
        glam::Quat::from_rotation_z(-yaw * 0.75 + 1.57) * glam::Quat::from_rotation_y(0.65),
    ];
    for q in tilts {
        for i in 0..SEG {
            let a0 = (i as f32 / SEG as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / SEG as f32) * std::f32::consts::TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let r0 = Vec3::new(c0, s0, 0.0);
            let r1 = Vec3::new(c1, s1, 0.0);
            for j in 0..RING_SIDES {
                let b0 = (j as f32 / RING_SIDES as f32) * std::f32::consts::TAU;
                let b1 = ((j + 1) as f32 / RING_SIDES as f32) * std::f32::consts::TAU;
                let (sb0, cb0) = b0.sin_cos();
                let (sb1, cb1) = b1.sin_cos();
                let pt = |r: Vec3, cb: f32, sb: f32| {
                    let n_loc = r * cb + Vec3::Z * sb;
                    let p_loc = r * radius + n_loc * tube_r;
                    (center + q * p_loc, (q * n_loc).normalize_or(Vec3::Z))
                };
                let (p00, n00) = pt(r0, cb0, sb0);
                let (p10, n10) = pt(r1, cb0, sb0);
                let (p11, n11) = pt(r1, cb1, sb1);
                let (p01, n01) = pt(r0, cb1, sb1);
                push_v(p00, n00, out);
                push_v(p10, n10, out);
                push_v(p11, n11, out);
                push_v(p00, n00, out);
                push_v(p11, n11, out);
                push_v(p01, n01, out);
            }
        }
    }
}
