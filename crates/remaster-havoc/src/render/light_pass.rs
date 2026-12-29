//! The levels' lights on the GPU (see `lights.rs`): the buffers the level
//! shader reads them from, and the shadow maps of the nearest few.
//!
//! A light's shadow map is six depth faces. What stands still (the level) is
//! drawn into a cache once, when the light gets a slot; every frame the cache
//! is copied and the characters near the light are drawn over the copy, so a
//! character's shadow moves while the level costs nothing per frame.

use std::sync::atomic::{AtomicU64, Ordering};

use egui_wgpu::wgpu;
use bytemuck::Zeroable;
use egui_wgpu::wgpu::util::DeviceExt;
use glam::{Mat4, Vec3};

use super::camera::Frustum;
use super::lights::{self, GpuLight, GridUniform, LevelLights, SlotsUniform, BAKED_SHARE, MAP_SIZE, MAX_SLOTS, STRENGTH};
use super::shadow::WorldShadowPassUniform;
use super::shadow_map::Casters;
use super::{Blend, LevelScene, SHADOW_DEPTH_FORMAT};

/// Shadow maps drawn per frame during steady movement (each is six passes).
const MAKE_PER_FRAME: usize = 3;
/// Shadow maps drawn per frame right after a level load or large camera cut.
const MAKE_PER_FRAME_WARM: usize = 6;
/// Maximum active visible dancing fire/candle shadow cubemaps refreshed per frame
/// so fireplace grates & candelabras cast live moving shadows at 150+ FPS.
const FLAME_REBAKES_PER_FRAME: usize = 2;
/// Duration (seconds) over which a point-light shadow slot smoothly fades out/in
/// when swapping lights, completely eliminating 1-frame shadow pop-in.
const FADE_SECONDS: f32 = 0.42;

static NEXT_SCENE: AtomicU64 = AtomicU64::new(1);

struct Slot {
    /// Currently baked/rendered light index in this cubemap slot.
    light: Option<u32>,
    /// Desired light index chosen for this slot (`!= light` while fading out).
    target: Option<u32>,
    /// Current temporal fade weight (`0.0..=1.0`).
    weight: f32,
    /// Effective weight (including distance feather) uploaded on the last frame.
    eff_weight: f32,
    /// The cache holds the level as this light sees it.
    ready: bool,
    /// True when `live` differs from `cache` (characters were drawn or cache just rebuilt).
    live_dirty: bool,
    /// Fingerprint of the dynamic casters last drawn into `live` (`0` = empty/clean).
    last_casters_hash: u64,
    /// World position and timestamp at which this slot's static shadow cache was baked.
    last_baked_pos: Vec3,
    last_baked_time: f32,
    faces: [Mat4; 6],
}

/// One face of a map: its camera, for the passes that draw into it.
struct Face {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

pub struct LightPass {
    /// What the level shader binds (group 3).
    pub layout: wgpu::BindGroupLayout,
    cache: wgpu::Texture,
    live: wgpu::Texture,
    cache_layers: Vec<wgpu::TextureView>,
    live_layers: Vec<wgpu::TextureView>,
    live_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    slots_buffer: wgpu::Buffer,
    faces: Vec<Face>,
    casters: Casters,
    slots: Vec<Slot>,
    /// The scene the slots belong to.
    scene: u64,
    /// Last camera position (for detecting teleports / camera cuts that should snap instantly).
    last_eye: Vec3,
    /// Per-frame animated point lights (moving fire/candle positions & flicker) uploaded to GPU.
    animated_lights: Vec<GpuLight>,
    /// Round-robin cursor for live visible dancing flame shadow cubemap updates.
    flame_rebake_cursor: usize,
    casters_scratch: Vec<usize>,
    mover_casters_scratch: Vec<usize>,
    visible_scratch: Vec<usize>,
    visible_movers_scratch: Vec<usize>,
    current_scratch: Vec<Option<u32>>,
    near_draws_scratch: Vec<usize>,
}

impl LightPass {
    pub fn new(
        device: &wgpu::Device,
        camera_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        mover_buf: &wgpu::Buffer,
        pipe_cache: Option<&wgpu::PipelineCache>,
    ) -> LightPass {
        let vf_entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let f_entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let storage = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lights"),
            entries: &[
                vf_entry(0, uniform),
                vf_entry(1, storage),
                vf_entry(2, storage),
                vf_entry(3, storage),
                f_entry(4, uniform),
                f_entry(5, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
                f_entry(6, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            ],
        });
        let layers = (MAX_SLOTS * 6) as u32;
        let make = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: MAP_SIZE, height: MAP_SIZE, depth_or_array_layers: layers },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SHADOW_DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let (cache, live) = (make("light shadow cache"), make("light shadows"));
        let layer_views = |texture: &wgpu::Texture| -> Vec<wgpu::TextureView> {
            (0..layers)
                .map(|layer| {
                    texture.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: layer,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect()
        };
        let (cache_layers, live_layers) = (layer_views(&cache), layer_views(&live));
        let live_view = live.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("light shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let slots_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("light shadow slots"),
            contents: bytemuck::bytes_of(&SlotsUniform::NONE),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let faces = (0..MAX_SLOTS * 6)
            .map(|_| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("light face"),
                    size: std::mem::size_of::<WorldShadowPassUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("light face"),
                    layout: camera_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: mover_buf.as_entire_binding() },
                    ],
                });
                Face { buffer, group }
            })
            .collect();
        let slots = (0..MAX_SLOTS)
            .map(|_| Slot {
                light: None,
                target: None,
                weight: 0.0,
                eff_weight: 0.0,
                ready: false,
                live_dirty: true,
                last_casters_hash: u64::MAX,
                last_baked_pos: Vec3::ZERO,
                last_baked_time: -1.0e9,
                faces: [Mat4::IDENTITY; 6],
            })
            .collect();
        LightPass {
            layout,
            cache,
            live,
            cache_layers,
            live_layers,
            live_view,
            sampler,
            slots_buffer,
            faces,
            casters: Casters::new_with_bias(device, camera_layout, material_layout, 1, 1.15, pipe_cache),
            slots,
            scene: 0,
            last_eye: Vec3::ZERO,
            animated_lights: Vec::new(),
            flame_rebake_cursor: 0,
            casters_scratch: Vec::with_capacity(64),
            mover_casters_scratch: Vec::with_capacity(32),
            visible_scratch: Vec::with_capacity(64),
            visible_movers_scratch: Vec::with_capacity(32),
            current_scratch: Vec::with_capacity(MAX_SLOTS),
            near_draws_scratch: Vec::with_capacity(128),
        }
    }

    /// Draws this frame's shadow maps (for `slots` lights at most) and uploads
    /// which light has which, smoothly cross-fading slots over [`FADE_SECONDS`]
    /// so room/hall shadows never pop in or out in a single frame.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &LevelScene,
        eye: Vec3,
        frustum: &Frustum,
        refl_frustum: Option<&Frustum>,
        time: f32,
        dt: f32,
        rt: crate::settings::RayTracingConfig,
    ) {
        let wanted = if scene.lights.on { scene.lights.shadow_slots.min(MAX_SLOTS) } else { 0 };
        let scene_changed = self.scene != scene.lights.id;
        let teleported = scene_changed || self.last_eye.distance_squared(eye) > 20.0 * 20.0;
        self.last_eye = eye;
        let has_flames = scene.lights.cpu.has_animated_flames();
        let has_attached = !scene.lights.cpu.attached_lamps.is_empty();
        if (has_flames || has_attached) && scene.lights.on {
            scene.lights.cpu.eval_animated_into(time, &mut self.animated_lights);
            for att in &scene.lights.cpu.attached_lamps {
                if let Some(al) = self.animated_lights.get_mut(att.light_idx) {
                    if let Some((delta, visible)) = scene.spo_delta_for_node(att.node) {
                        if !visible {
                            al.lo_intensity[3] = 0.0;
                        } else {
                            let jitter = al.position() - att.base_pos;
                            let moved = delta.transform_point3(att.base_pos) + jitter;
                            let lo = Vec3::from_slice(&al.lo_intensity[..3]) + Vec3::splat(0.15);
                            let hi = Vec3::from_slice(&al.hi[..3]) - Vec3::splat(0.15);
                            let clamped = moved.clamp(lo.min(hi), hi.max(lo));
                            al.position_near[0] = clamped.x;
                            al.position_near[1] = clamped.y;
                            al.position_near[2] = clamped.z;
                        }
                    }
                }
            }
            if !self.animated_lights.is_empty() {
                queue.write_buffer(&scene.lights.lights_buffer, 0, bytemuck::cast_slice(&self.animated_lights));
            }
        } else if scene_changed || !self.animated_lights.is_empty() {
            self.animated_lights.clear();
        }
        if scene_changed {
            self.scene = scene.lights.id;
            for s in &mut self.slots {
                s.light = None;
                s.target = None;
                s.weight = 0.0;
                s.eff_weight = 0.0;
                s.ready = false;
                s.live_dirty = true;
                s.last_casters_hash = u64::MAX;
                s.last_baked_pos = Vec3::ZERO;
                s.last_baked_time = -1.0e9;
            }
        }
        // Choose desired lights using frustum + impact weighting; slots beyond `wanted` fade out.
        self.current_scratch.clear();
        self.current_scratch.extend(self.slots[..wanted].iter().map(|s| s.target.or(s.light)));
        let mut chosen = if wanted > 0 {
            scene.lights.cpu.choose_shadowed_with_frustum(eye, Some(frustum), &self.current_scratch)
        } else {
            Vec::new()
        };
        chosen.resize(self.slots.len(), None);

        // If a newly chosen light `x` is still fading out in another slot `j`, keep it in slot `j`
        // so it smoothly cancels its fade-out with zero cubemap rebake and zero pop!
        for i in 0..self.slots.len() {
            let Some(want) = chosen[i] else { continue };
            if self.slots[i].light == Some(want) {
                continue;
            }
            if let Some(j) = self.slots.iter().position(|s| s.light == Some(want) && s.weight > 0.01) {
                if chosen[j] != Some(want) {
                    chosen.swap(i, j);
                }
            }
        }

        let dt_eff = if dt > 1e-4 { dt.min(0.1) } else { 1.0 / 60.0 };
        let fade_step = dt_eff / FADE_SECONDS;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let desired = chosen[i];
            slot.target = desired;
            if teleported {
                if slot.light != desired {
                    *slot = Slot {
                        light: desired,
                        target: desired,
                        weight: if desired.is_some() { 1.0 } else { 0.0 },
                        eff_weight: 0.0,
                        ready: false,
                        live_dirty: true,
                        last_casters_hash: u64::MAX,
                        last_baked_pos: Vec3::ZERO,
                        last_baked_time: -1.0e9,
                        faces: [Mat4::IDENTITY; 6],
                    };
                } else if desired.is_some() {
                    slot.weight = 1.0;
                }
            } else if slot.light == desired {
                if desired.is_some() && slot.ready {
                    slot.weight = (slot.weight + fade_step).min(1.0);
                } else if desired.is_none() {
                    slot.weight = 0.0;
                }
            } else if slot.light.is_none() || slot.weight <= 0.001 {
                *slot = Slot {
                    light: desired,
                    target: desired,
                    weight: 0.0,
                    eff_weight: 0.0,
                    ready: false,
                    live_dirty: true,
                    last_casters_hash: u64::MAX,
                    last_baked_pos: Vec3::ZERO,
                    last_baked_time: -1.0e9,
                    faces: [Mat4::IDENTITY; 6],
                };
            } else {
                slot.weight = (slot.weight - fade_step).max(0.0);
                if slot.weight <= 0.001 {
                    *slot = Slot {
                        light: desired,
                        target: desired,
                        weight: 0.0,
                        eff_weight: 0.0,
                        ready: false,
                        live_dirty: true,
                        last_casters_hash: u64::MAX,
                        last_baked_pos: Vec3::ZERO,
                        last_baked_time: -1.0e9,
                        faces: [Mat4::IDENTITY; 6],
                    };
                }
            }
        }

        // level into the caches of the slots that have none yet
        let budget = if teleported || self.slots.iter().filter(|s| s.light.is_some() && !s.ready).count() > MAKE_PER_FRAME {
            MAKE_PER_FRAME_WARM
        } else {
            MAKE_PER_FRAME
        };
        let mut made = 0;
        for i in 0..self.slots.len() {
            if made >= budget {
                break;
            }
            let Some(light) = self.slots[i].light.filter(|_| !self.slots[i].ready) else { continue };
            self.draw_level(queue, encoder, scene, i, light, time);
            if teleported {
                self.slots[i].weight = 1.0;
            } else {
                self.slots[i].weight = (self.slots[i].weight + fade_step).min(1.0);
            }
            made += 1;
        }

        // Refresh active visible dancing fire, swinging lantern, & candle shadow cubemaps
        // smoothly (up to `FLAME_REBAKES_PER_FRAME` per frame, prioritizing roaring fires and
        // swinging hanging lamps over slower candles).
        if (has_flames || has_attached) && !self.animated_lights.is_empty() && made < budget {
            let mut flame_rebakes = 0usize;
            let n_slots = self.slots.len();
            // Pass 0: roaring fires (`< 1.5`) & swinging hanging lamps (`> 2.5`),
            // Pass 1: gentler candles (`1.5..2.5`).
            for pass_kind in 0..2u8 {
                for step in 0..n_slots {
                    if flame_rebakes >= FLAME_REBAKES_PER_FRAME || made >= budget {
                        break;
                    }
                    let i = (self.flame_rebake_cursor + step) % n_slots;
                    let slot = &self.slots[i];
                    let (Some(light), true) = (slot.light, slot.ready) else { continue };
                    let Some(&al) = self.animated_lights.get(light as usize) else { continue };
                    let mode = al.hi[3];
                    if mode < 0.5 {
                        continue;
                    }
                    let is_fast = mode < 1.5 || mode > 2.5;
                    if (pass_kind == 0) != is_fast {
                        continue;
                    }
                    let (pos, far) = (al.position(), al.far());
                    let in_view = frustum.intersects_sphere(pos, far)
                        || refl_frustum.is_some_and(|rf| rf.intersects_sphere(pos, far));
                    if !in_view {
                        continue;
                    }
                    let (min_move, min_dt) = if mode > 2.5 {
                        (0.032f32, 0.030f32)
                    } else if mode < 1.5 {
                        (0.025f32, 0.042f32)
                    } else {
                        (0.016f32, 0.095f32)
                    };
                    let moved = pos.distance_squared(slot.last_baked_pos) >= min_move * min_move;
                    let aged = (time - slot.last_baked_time).abs() >= min_dt;
                    if moved && aged {
                        self.draw_level(queue, encoder, scene, i, light, time);
                        flame_rebakes += 1;
                        made += 1;
                        self.flame_rebake_cursor = (i + 1) % n_slots;
                    }
                }
            }
        }

        // caches to the maps, and the characters over them
        let mut uniform = SlotsUniform::NONE;
        let static_draws = scene.static_draw_count();
        for (i, slot) in self.slots.iter_mut().enumerate() {
            slot.eff_weight = 0.0;
            let (Some(light), true) = (slot.light, slot.ready) else { continue };
            let l = self.animated_lights.get(light as usize).unwrap_or(&scene.lights.cpu.lights[light as usize]);
            let (position, far) = (l.position(), l.far());
            // Smoothly feather shadow weight over the last 8 units before `far + SHADOW_REACH`
            // so distant shadows glide out imperceptibly instead of snapping off at the boundary.
            let dist = eye.distance(position);
            let reach_end = far + lights::SHADOW_REACH;
            let t_dist = ((reach_end - dist) / 8.0).clamp(0.0, 1.0);
            let dist_fade = t_dist * t_dist * (3.0 - 2.0 * t_dist);
            let eff_w = (slot.weight * dist_fade).clamp(0.0, 1.0);
            slot.eff_weight = eff_w;
            if eff_w <= 0.001 {
                continue;
            }
            uniform.slots[i] = [light as f32, eff_w, 0.0, 0.0];
            for (f, m) in slot.faces.iter().enumerate() {
                uniform.faces[i * 6 + f] = m.to_cols_array_2d();
            }
            // Skip per-frame 6 MB dynamic depth copies + character passes for point lights
            // whose entire sphere of influence sits outside both main and reflection frustums.
            let in_view = frustum.intersects_sphere(position, far)
                || refl_frustum.is_some_and(|rf| rf.intersects_sphere(position, far));
            if !in_view && !slot.live_dirty {
                continue;
            }
            // Exclude this light's own hanging lantern mover slot so its opaque frosted globe
            // never self-occludes the point light sitting dead-center inside it.
            let skip_mover_slot = scene
                .lights
                .cpu
                .attached_lamps
                .iter()
                .find(|att| att.light_idx == light as usize)
                .and_then(|att| scene.mover_slot_for_node(att.node))
                .filter(|&slot| slot != 0);
            self.casters_scratch.clear();
            self.mover_casters_scratch.clear();
            let mut casters_hash = 0xcbf29ce484222325u64;
            let mover_mats = scene.mover_transforms();
            // 1. Live moving SPO casters (e.g. `Swamp_51` Razoff's swinging wrecking ball + chain,
            //    moving doors/gates/platforms/lanterns) tested with exact AABB-vs-sphere overlap.
            for &d in scene.mover_shadow_draws() {
                let draw = &scene.draws[d];
                if draw.vertices.is_empty() || Some(draw.mover_slot) == skip_mover_slot {
                    continue;
                }
                if lights::box_touches_sphere(draw.lo, draw.hi, position, far) {
                    self.mover_casters_scratch.push(d);
                    let mut mix = |v: u64| {
                        casters_hash ^= v;
                        casters_hash = casters_hash.wrapping_mul(0x100000001b3);
                    };
                    mix((d as u64) ^ 0x9e3779b97f4a7c15);
                    mix(((draw.vertices.start as u64) << 32) | (draw.vertices.end as u64));
                    mix(((draw.material as u64) << 32) | (draw.mover_slot as u64));
                    mix(((draw.lo.x.to_bits() as u64) << 32) | (draw.lo.y.to_bits() as u64));
                    mix(((draw.lo.z.to_bits() as u64) << 32) | (draw.hi.x.to_bits() as u64));
                    mix(((draw.hi.y.to_bits() as u64) << 32) | (draw.hi.z.to_bits() as u64));
                    if let Some(mt) = mover_mats.get(draw.mover_slot as usize) {
                        for col in &mt.model {
                            mix(((col[0].to_bits() as u64) << 32) | (col[1].to_bits() as u64));
                            mix(((col[2].to_bits() as u64) << 32) | (col[3].to_bits() as u64));
                        }
                    }
                }
            }
            // 2. Live dynamic character casters tested with exact AABB-vs-sphere overlap so tall
            //    or wide boss meshes (e.g. Razoff ball+23m chain, Reflux, Céloche) never cull out.
            for d in static_draws..scene.draws.len() {
                let draw = &scene.draws[d];
                if !draw.vertices.is_empty()
                    && matches!(draw.blend, Blend::Opaque | Blend::Cutout)
                    && lights::box_touches_sphere(draw.lo, draw.hi, position, far)
                {
                    self.casters_scratch.push(d);
                    let mut mix = |v: u64| {
                        casters_hash ^= v;
                        casters_hash = casters_hash.wrapping_mul(0x100000001b3);
                    };
                    mix(((draw.vertices.start as u64) << 32) | (draw.vertices.end as u64));
                    mix(draw.material as u64);
                    mix(((draw.center.x.to_bits() as u64) << 32) | (draw.center.y.to_bits() as u64));
                    mix(((draw.center.z.to_bits() as u64) << 32) | (draw.lo.x.to_bits() as u64));
                    mix(((draw.lo.y.to_bits() as u64) << 32) | (draw.lo.z.to_bits() as u64));
                    mix(((draw.hi.x.to_bits() as u64) << 32) | (draw.hi.y.to_bits() as u64));
                    mix(draw.hi.z.to_bits() as u64);
                }
            }
            let has_dyn_chars = !self.casters_scratch.is_empty() && scene.dynamic_buffer.is_some();
            let has_movers = !self.mover_casters_scratch.is_empty();
            let has_casters = has_dyn_chars || has_movers;
            let fingerprint = if has_casters { casters_hash.max(1) } else { 0 };
            // Skip copying all 6 faces (6 MB/slot) when `live` already matches `cache` +
            // every live moving SPO and character inside this light's sphere has bit-identical
            // posed bounds and transforms since the previous frame.
            if !slot.live_dirty && slot.last_casters_hash == fingerprint {
                continue;
            }
            let copy = |texture| wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: 0, z: (i * 6) as u32 }, aspect: wgpu::TextureAspect::DepthOnly };
            encoder.copy_texture_to_texture(copy(&self.cache), copy(&self.live), wgpu::Extent3d { width: MAP_SIZE, height: MAP_SIZE, depth_or_array_layers: 6 });
            slot.live_dirty = false;
            slot.last_casters_hash = fingerprint;
            if !has_casters {
                continue;
            }
            let dyn_buf = scene.dynamic_buffer.as_ref().filter(|_| has_dyn_chars);
            for (f, m) in slot.faces.iter().enumerate() {
                self.visible_movers_scratch.clear();
                for &d in &self.mover_casters_scratch {
                    let draw = &scene.draws[d];
                    let ext = draw.hi - draw.lo;
                    if ext.max_element() < 0.08 {
                        continue;
                    }
                    if lights::box_in_view(m, draw.lo, draw.hi) {
                        self.visible_movers_scratch.push(d);
                    }
                }
                self.visible_scratch.clear();
                if dyn_buf.is_some() {
                    for &d in &self.casters_scratch {
                        let draw = &scene.draws[d];
                        let ext = draw.hi - draw.lo;
                        if ext.max_element() < 0.08 {
                            continue;
                        }
                        if lights::box_in_view(m, draw.lo, draw.hi) {
                            self.visible_scratch.push(d);
                        }
                    }
                }
                if self.visible_movers_scratch.is_empty() && self.visible_scratch.is_empty() {
                    continue;
                }
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("light shadow dynamic"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.live_layers[i * 6 + f],
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.faces[i * 6 + f].group, &[]);
                let mut current = None;
                let mut current_mat = None;
                if !self.visible_movers_scratch.is_empty() {
                    pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
                    for &d in &self.visible_movers_scratch {
                        let draw = &scene.draws[d];
                        let cutout = draw.blend == Blend::Cutout;
                        if current != Some(cutout) {
                            pass.set_pipeline(self.casters.pipeline(cutout));
                            current = Some(cutout);
                        }
                        if current_mat != Some(draw.material) {
                            pass.set_bind_group(1, scene.materials[draw.material].bind_group(time), &[]);
                            current_mat = Some(draw.material);
                        }
                        pass.draw(draw.vertices.clone(), draw.mover_slot..(draw.mover_slot + 1));
                    }
                }
                if let Some(buffer) = dyn_buf.filter(|_| !self.visible_scratch.is_empty()) {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    for &d in &self.visible_scratch {
                        let draw = &scene.draws[d];
                        let cutout = draw.blend == Blend::Cutout;
                        if current != Some(cutout) {
                            pass.set_pipeline(self.casters.pipeline(cutout));
                            current = Some(cutout);
                        }
                        if current_mat != Some(draw.material) {
                            pass.set_bind_group(1, scene.materials[draw.material].bind_group(time), &[]);
                            current_mat = Some(draw.material);
                        }
                        pass.draw(draw.vertices.clone(), 0..1);
                    }
                }
            }
        }
        scene.fill_dynamic_lights(&mut uniform.dyn_pos_radius, &mut uniform.dyn_color_intensity);
        // Pack live experimental Ray Tracing mode flags into unused `slots[0].zw` so `level.wgsl`
        // can replace flat 2003 baked ambient with direct-only lighting when RT-GI is enabled.
        uniform.slots[0][2] = if rt.gi { 1.0 } else { 0.0 };
        uniform.slots[0][3] = if rt.shadows { 1.0 } else { 0.0 };
        queue.write_buffer(&self.slots_buffer, 0, bytemuck::bytes_of(&uniform));
    }

    /// Draws the level as `light` sees it into the cache of slot `i`.
    fn draw_level(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, scene: &LevelScene, i: usize, light: u32, time: f32) {
        let l = self.animated_lights.get(light as usize).unwrap_or(&scene.lights.cpu.lights[light as usize]);
        let (position, far) = (l.position(), l.far());
        let faces = lights::face_matrices(position, far);
        let static_draws = &scene.draws[..scene.static_draw_count()];
        // Exclude the light's own hanging lantern mover slot so the opaque frosted glass globe
        // doesn't self-occlude the point light sitting dead-center inside it!
        let skip_mover_slot = scene
            .lights
            .cpu
            .attached_lamps
            .iter()
            .find(|att| att.light_idx == light as usize)
            .and_then(|att| scene.mover_slot_for_node(att.node))
            .filter(|&slot| slot != 0);
        // what can cast: truly stationary opaque and cut-out parts inside the light's reach
        // (script-controlled moving SPOs are composited live into `self.live` each frame so
        // swinging balls, opening doors, and moving platforms never leave frozen ghost shadows!).
        self.near_draws_scratch.clear();
        for (di, d) in static_draws.iter().enumerate() {
            if d.vertices.is_empty() || Some(d.mover_slot) == skip_mover_slot || scene.is_mover_shadow_draw(di) {
                continue;
            }
            if matches!(d.blend, Blend::Opaque | Blend::Cutout) && lights::box_touches_sphere(d.lo, d.hi, position, far) {
                self.near_draws_scratch.push(di);
            }
        }
        for (f, m) in faces.iter().enumerate() {
            let face = &self.faces[i * 6 + f];
            queue.write_buffer(&face.buffer, 0, bytemuck::bytes_of(&WorldShadowPassUniform { view_proj: m.to_cols_array_2d(), params: [0.0; 4] }));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("light shadow level"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.cache_layers[i * 6 + f],
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &face.group, &[]);
            pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
            let mut current = None;
            let mut current_mat = None;
            for &di in &self.near_draws_scratch {
                let d = &static_draws[di];
                if !lights::box_in_view(m, d.lo, d.hi) {
                    continue;
                }
                let cutout = d.blend == Blend::Cutout;
                if current != Some(cutout) {
                    pass.set_pipeline(self.casters.pipeline(cutout));
                    current = Some(cutout);
                }
                if current_mat != Some(d.material) {
                    pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                    current_mat = Some(d.material);
                }
                pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
            }
        }
        self.slots[i].faces = faces;
        self.slots[i].ready = true;
        self.slots[i].live_dirty = true;
        self.slots[i].last_casters_hash = u64::MAX;
        self.slots[i].last_baked_pos = position;
        self.slots[i].last_baked_time = time;
    }

    /// Returns this frame's live animated point lights (or static base lights when
    /// no animated flame lights exist) so `GiProbePass` bounces dance in sync with fire.
    pub fn current_lights<'a>(&'a self, scene: &'a LevelScene) -> &'a [GpuLight] {
        if !self.animated_lights.is_empty() && self.animated_lights.len() == scene.lights.cpu.lights.len() {
            &self.animated_lights
        } else {
            &scene.lights.cpu.lights
        }
    }

    pub fn vram_bytes(&self) -> u64 {
        let layers = (MAX_SLOTS * 6) as u64;
        // cache + live Depth16Unorm shadow textures (2 bytes/texel)
        2 * MAP_SIZE as u64 * MAP_SIZE as u64 * layers * 2
    }

    /// Returns `(light_index, effective_shadow_weight)` for each active 360° cubemap slot
    /// so `AoPass` RT Shadows smoothly hands off to cubemap shadows without binary popping.
    pub fn active_shadowed_lights(&self) -> [(Option<u32>, f32); MAX_SLOTS] {
        let mut out = [(None, 0.0); MAX_SLOTS];
        for (i, slot) in self.slots.iter().take(MAX_SLOTS).enumerate() {
            if slot.ready && slot.eff_weight > 0.001 {
                out[i] = (slot.light, slot.eff_weight);
            }
        }
        out
    }
}

/// A level's lights on the GPU.
pub struct SceneLights {
    /// Tells scenes apart: the slots' maps belong to one scene.
    pub id: u64,
    /// The lights (the grid itself lives on the GPU only).
    pub cpu: LevelLights,
    lights_buffer: wgpu::Buffer,
    grid_buffer: wgpu::Buffer,
    origin_cell: [f32; 4],
    dims: [u32; 4],
    /// The lights shine on the level (a setting).
    pub on: bool,
    /// How many lights get shadows (a setting), up to [`MAX_SLOTS`].
    pub shadow_slots: usize,
    /// What the shader reads (group 3).
    pub bind_group: wgpu::BindGroup,
}

impl SceneLights {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, pass: &LightPass, mut cpu: LevelLights) -> SceneLights {
        let grid = std::mem::take(&mut cpu.grid);
        // a buffer can't be empty: a dummy entry the grid never points to
        let lights: Vec<GpuLight> = if cpu.lights.is_empty() { vec![GpuLight::zeroed()] } else { cpu.lights.clone() };
        let cells: Vec<[u32; 2]> = if grid.cells.is_empty() { vec![[0, 0]] } else { grid.cells.clone() };
        let indices: Vec<u32> = if grid.indices.is_empty() { vec![0] } else { grid.indices.clone() };
        let storage = |label, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage: wgpu::BufferUsages::STORAGE })
        };
        let lights_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("point lights"),
            contents: bytemuck::cast_slice(&lights),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let cells_buffer = storage("light cells", bytemuck::cast_slice(&cells));
        let indices_buffer = storage("light indices", bytemuck::cast_slice(&indices));
        let origin_cell = if grid.cells.is_empty() { [0.0, 0.0, 0.0, 1.0] } else { [grid.origin.x, grid.origin.y, grid.origin.z, grid.cell] };
        let dims = [grid.dims[0], grid.dims[1], grid.dims[2], 0];
        let grid_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light grid"),
            size: std::mem::size_of::<GridUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lights"),
            layout: &pass.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: grid_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: lights_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: cells_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: indices_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: pass.slots_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&pass.live_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&pass.sampler) },
            ],
        });
        let s = &cpu.stats;
        log::info!(
            "lights: {} point lights ({} left out for reaching very far), grid of {} cells with {} entries (fullest cell {}, {} cut)",
            s.lights,
            s.too_far,
            s.cells,
            s.entries,
            s.fullest_cell,
            s.cut
        );
        let scene = SceneLights { id: NEXT_SCENE.fetch_add(1, Ordering::Relaxed), cpu, lights_buffer, grid_buffer, origin_cell, dims, on: true, shadow_slots: MAX_SLOTS, bind_group };
        scene.write(queue);
        scene
    }

    /// Switches the lights on or off, and sets how many cast shadows.
    pub fn set(&mut self, queue: &wgpu::Queue, on: bool, shadow_slots: usize) {
        if (self.on, self.shadow_slots) != (on, shadow_slots) {
            self.on = on;
            self.shadow_slots = shadow_slots;
            self.write(queue);
        }
    }

    fn write(&self, queue: &wgpu::Queue) {
        let look = if self.on && !self.cpu.lights.is_empty() { [STRENGTH, BAKED_SHARE, 0.0, 0.0] } else { [0.0, 1.0, 0.0, 0.0] };
        queue.write_buffer(&self.grid_buffer, 0, bytemuck::bytes_of(&GridUniform { origin_cell: self.origin_cell, dims: self.dims, look }));
    }
}
