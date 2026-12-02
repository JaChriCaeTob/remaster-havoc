//! A level's static geometry for drawing: built on the CPU from the level
//! data ([`LevelSceneData::build`], fine on a worker thread), then uploaded
//! ([`LevelScene::upload`]).
//!
//! Every triangle corner becomes its own vertex, because the game indexes
//! positions and texture coordinates separately. Static objects are placed in
//! world space while building, so the whole level is one vertex buffer.

use std::collections::HashMap;
use std::ops::Range;

use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::Vec3;
use r3_data::gf::Image;
use r3_data::level::geometry::{transform_point, Material, StaticGeometry, Wrap};
use r3_data::level::memory::Ptr;
use r3_data::level::{Level, TextureInfo};

use super::texture::{AlphaUse, TextureData};
use super::{Blend, Renderer};

/// Front faces wind counter-clockwise in the engine's right-handed space.
pub const FRONT_FACE: wgpu::FrontFace = wgpu::FrontFace::Ccw;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub uv0: [f32; 2],
    pub uv1: [f32; 2],
    pub weights: [f32; 2],
}

/// A texture of the level, with where it came from so it can be reloaded.
pub struct TextureSlot {
    /// The texture's path in the archives (lower case).
    pub path: String,
    /// Archive and entry index, when the texture exists.
    pub source: Option<(usize, usize)>,
    pub data: TextureData,
    /// The game marks the texture as using its alpha.
    pub transparent: bool,
    /// The game marks the texture as a light (drawn additively).
    pub light: bool,
}

pub struct LayerData {
    pub texture: usize,
    pub wrap: Wrap,
    /// Texture coordinates per second.
    pub scroll: [f32; 2],
}

pub struct MaterialData {
    pub layers: Vec<LayerData>,
    /// How layer 1 combines with layer 0.
    pub operation: u32,
    /// Additive because of the material's own settings.
    pub additive: bool,
    /// Layer 0 fades by per-vertex weights, so the material needs blending.
    pub weighted: bool,
    pub cull: bool,
}

pub struct DrawData {
    pub vertices: Range<u32>,
    pub material: usize,
    pub center: [f32; 3],
}

/// What [`LevelSceneData::build`] needs for a texture: its archive entry and
/// images (all mip levels, or one).
pub struct TextureLookup {
    pub source: Option<(usize, usize)>,
    pub images: Option<Vec<Image>>,
}

pub struct LevelSceneData {
    pub vertices: Vec<Vertex>,
    pub draws: Vec<DrawData>,
    pub materials: Vec<MaterialData>,
    pub textures: Vec<TextureSlot>,
    pub bounds: Option<(Vec3, Vec3)>,
    pub triangles: usize,
    /// Texture names that couldn't be found or read.
    pub missing: Vec<String>,
}

/// At most this many texture layers are drawn per material.
const MAX_LAYERS: usize = 2;

/// Slot of the plain white texture (materials without textures).
const WHITE: usize = 0;

impl LevelSceneData {
    pub fn build(level: &Level, geo: &StaticGeometry, resolve: &mut dyn FnMut(&str) -> TextureLookup) -> LevelSceneData {
        let mut out = LevelSceneData {
            vertices: Vec::new(),
            draws: Vec::new(),
            materials: Vec::new(),
            textures: vec![TextureSlot {
                path: String::new(),
                source: None,
                data: TextureData::solid([255; 4]),
                transparent: false,
                light: false,
            }],
            bounds: geo.bounds().map(|(lo, hi)| (Vec3::from(lo), Vec3::from(hi))),
            triangles: 0,
            missing: Vec::new(),
        };
        let mut texture_slots: HashMap<String, usize> = HashMap::new();
        let mut material_slots: HashMap<Option<Ptr>, usize> = HashMap::new();

        for inst in &geo.instances {
            let mesh = &geo.meshes[&inst.mesh];
            for part in &mesh.parts {
                let material = part.material.and_then(|p| geo.materials.get(&p));
                let index = *material_slots.entry(part.material).or_insert_with(|| {
                    let data = out.material(level, material, mesh, &mut texture_slots, resolve);
                    out.materials.push(data);
                    out.materials.len() - 1
                });
                let diffuse = material.map_or([1.0; 4], |m| m.diffuse);
                let layers: Vec<_> = material.map(|m| m.layers.iter().take(MAX_LAYERS).collect()).unwrap_or_default();
                let start = out.vertices.len() as u32;
                let mut center = Vec3::ZERO;
                for (t, tri) in part.triangles.iter().enumerate() {
                    for (corner, &vi) in tri.iter().enumerate() {
                        let vi = vi as usize;
                        let position = transform_point(&inst.transform, mesh.vertices[vi]);
                        center += Vec3::from(position);
                        let light = inst.colors.as_ref().map_or([1.0; 4], |c| c[vi].map(|x| x.clamp(0.0, 1.0)));
                        let color = std::array::from_fn(|k| light[k] * diffuse[k]);
                        let mut uv = [[0.0; 2]; MAX_LAYERS];
                        let mut weights = [1.0; MAX_LAYERS];
                        for (k, layer) in layers.iter().enumerate() {
                            if !part.uv_maps.is_empty() {
                                let map = &part.uv_maps[layer.uv_map as usize % part.uv_maps.len()];
                                let [u, v] = part.uvs[map[t][corner] as usize];
                                // the texture decoder flips rows to top-down
                                uv[k] = [u, 1.0 - v];
                            }
                            if let Some(w) = mesh.blend_weights.get(layer.blend_index as usize).and_then(|w| w.as_ref()) {
                                weights[k] = w[vi];
                            }
                        }
                        out.vertices.push(Vertex { position, color, uv0: uv[0], uv1: uv[1], weights });
                    }
                }
                let end = out.vertices.len() as u32;
                if end > start {
                    out.triangles += part.triangles.len();
                    out.draws.push(DrawData { vertices: start..end, material: index, center: (center / (end - start) as f32).into() });
                }
            }
        }
        out
    }

    fn material(
        &mut self,
        level: &Level,
        material: Option<&Material>,
        mesh: &r3_data::level::geometry::Mesh,
        slots: &mut HashMap<String, usize>,
        resolve: &mut dyn FnMut(&str) -> TextureLookup,
    ) -> MaterialData {
        let Some(m) = material else {
            return MaterialData {
                layers: vec![LayerData { texture: WHITE, wrap: repeat(), scroll: [0.0; 2] }],
                operation: 0,
                additive: false,
                weighted: false,
                cull: false,
            };
        };
        let mut layers = Vec::new();
        for layer in m.layers.iter().take(MAX_LAYERS) {
            let texture = match TextureInfo::read(&level.memory, layer.texture) {
                // unnamed textures are filled by the engine at runtime (reflections)
                Ok(info) if !info.name.is_empty() => self.texture(&info, slots, resolve),
                _ => WHITE,
            };
            let [su, sv] = layer.scroll_speed();
            // per frame at 60 frames a second; V runs the other way after the row flip
            layers.push(LayerData { texture, wrap: layer.wrap(), scroll: [su * 60.0, -sv * 60.0] });
        }
        if layers.is_empty() {
            layers.push(LayerData { texture: WHITE, wrap: repeat(), scroll: [0.0; 2] });
        }
        let first = m.layers.first();
        let additive = first.is_some_and(|l| l.operation == 1)
            || m.layers.iter().any(|l| l.properties & 0x20 != 0 && (l.properties as u32) & 0x8000_0000 == 0);
        let weighted = first.is_some_and(|l| mesh.blend_weights.get(l.blend_index as usize).is_some_and(|w| w.is_some()));
        MaterialData {
            operation: m.layers.get(1).map_or(0, |l| l.operation as u32),
            layers,
            additive,
            weighted,
            cull: m.culls_back_faces(),
        }
    }

    fn texture(&mut self, info: &TextureInfo, slots: &mut HashMap<String, usize>, resolve: &mut dyn FnMut(&str) -> TextureLookup) -> usize {
        let path = info.archive_path().to_ascii_lowercase();
        if let Some(&slot) = slots.get(&path) {
            return slot;
        }
        let resolved = resolve(&path);
        let data = resolved.images.and_then(TextureData::from_images);
        let slot = match data {
            Some(data) => {
                self.textures.push(TextureSlot {
                    path: path.clone(),
                    source: resolved.source,
                    data,
                    transparent: info.flags & (1 << 3) != 0,
                    light: info.flags & (1 << 5) != 0,
                });
                self.textures.len() - 1
            }
            None => {
                self.missing.push(info.name.clone());
                WHITE
            }
        };
        slots.insert(path, slot);
        slot
    }
}

fn repeat() -> Wrap {
    Wrap { repeat_u: true, repeat_v: true, mirror_u: false, mirror_v: false }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MaterialUniform {
    scroll: [f32; 4],
    params: [u32; 4],
}

pub struct GpuMaterial {
    pub bind_group: wgpu::BindGroup,
    blend: Blend,
}

pub struct GpuDraw {
    pub vertices: Range<u32>,
    pub material: usize,
    pub blend: Blend,
    pub cull: bool,
    center: Vec3,
}

/// A level's static geometry on the GPU.
pub struct LevelScene {
    pub vertex_buffer: wgpu::Buffer,
    pub draws: Vec<GpuDraw>,
    pub materials: Vec<GpuMaterial>,
    /// Everything needed to rebuild materials when a texture changes.
    data: LevelSceneData,
    textures: Vec<wgpu::TextureView>,
    uniforms: Vec<wgpu::Buffer>,
}

impl LevelScene {
    pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, mut data: LevelSceneData) -> LevelScene {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("level vertices"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        // the vertices live on the GPU now
        data.vertices = Vec::new();
        let textures = data
            .textures
            .iter()
            .map(|t| t.data.upload(device, queue, if t.path.is_empty() { "white" } else { &t.path }).create_view(&Default::default()))
            .collect();
        // filled in by rebuild_materials
        let uniforms = data
            .materials
            .iter()
            .map(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("material"),
                    size: std::mem::size_of::<MaterialUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let mut scene = LevelScene { vertex_buffer, draws: Vec::new(), materials: Vec::new(), data, textures, uniforms };
        scene.rebuild_materials(device, queue, renderer);
        scene
    }

    /// The archive entries of the level's textures, by slot.
    pub fn texture_sources(&self) -> impl Iterator<Item = (usize, &str, (usize, usize))> {
        self.data.textures.iter().enumerate().filter_map(|(i, t)| t.source.map(|s| (i, t.path.as_str(), s)))
    }

    /// Replaces a texture (its rework PNG changed) and updates what uses it.
    pub fn replace_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, slot: usize, images: Vec<Image>) {
        let Some(data) = TextureData::from_images(images) else { return };
        self.textures[slot] = data.upload(device, queue, &self.data.textures[slot].path).create_view(&Default::default());
        self.data.textures[slot].data = data;
        self.rebuild_materials(device, queue, renderer);
    }

    fn rebuild_materials(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer) {
        self.materials = self
            .data
            .materials
            .iter()
            .zip(&self.uniforms)
            .map(|(m, uniform)| {
                let blend = blend_of(m, &self.data.textures);
                let scroll1 = m.layers.get(1).map_or([0.0; 2], |l| l.scroll);
                let u = MaterialUniform {
                    scroll: [m.layers[0].scroll[0], m.layers[0].scroll[1], scroll1[0], scroll1[1]],
                    params: [m.layers.len() as u32, m.operation, (blend == Blend::Additive) as u32, 0],
                };
                queue.write_buffer(uniform, 0, bytemuck::bytes_of(&u));
                let layer1 = m.layers.get(1).unwrap_or(&m.layers[0]);
                let (sampler0, sampler1) = (renderer.sampler(device, m.layers[0].wrap), renderer.sampler(device, layer1.wrap));
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("material"),
                    layout: &renderer.material_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.textures[m.layers[0].texture]) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler0) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.textures[layer1.texture]) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sampler1) },
                    ],
                });
                GpuMaterial { bind_group, blend }
            })
            .collect();
        self.draws = self
            .data
            .draws
            .iter()
            .map(|d| GpuDraw {
                vertices: d.vertices.clone(),
                material: d.material,
                blend: self.materials[d.material].blend,
                cull: self.data.materials[d.material].cull,
                center: Vec3::from(d.center),
            })
            .collect();
    }

    /// Draw order: opaque and cut-out geometry by material, then blended
    /// geometry from far to near.
    pub fn draw_order(&self, eye: Vec3) -> Vec<usize> {
        let blended = |i: &usize| matches!(self.draws[*i].blend, Blend::Alpha | Blend::Additive);
        let (mut blend, mut solid): (Vec<usize>, Vec<usize>) = (0..self.draws.len()).partition(blended);
        solid.sort_by_key(|&i| {
            let d = &self.draws[i];
            (d.blend, d.cull, d.material)
        });
        let distance = |i: usize| self.draws[i].center.distance_squared(eye);
        blend.sort_by(|&a, &b| distance(b).total_cmp(&distance(a)));
        solid.extend(blend);
        solid
    }

    pub fn triangles(&self) -> usize {
        self.data.triangles
    }

    pub fn missing(&self) -> &[String] {
        &self.data.missing
    }
}

fn blend_of(m: &MaterialData, textures: &[TextureSlot]) -> Blend {
    let first = &textures[m.layers[0].texture];
    if m.additive || first.light {
        return Blend::Additive;
    }
    if m.weighted {
        return Blend::Alpha;
    }
    match (first.transparent, first.data.alpha) {
        (false, _) | (true, AlphaUse::None) => Blend::Opaque,
        (true, AlphaUse::Cutout) => Blend::Cutout,
        (true, AlphaUse::Blend) => Blend::Alpha,
    }
}
