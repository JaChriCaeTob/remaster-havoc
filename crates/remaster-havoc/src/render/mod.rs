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

pub mod action_props;
pub mod action_setpieces_wave5;
pub mod ao;
pub mod gi_probes;
pub mod pipeline_cache;
pub mod black_lum;
pub mod boss_machines;
pub mod boss_ordnance;
pub mod boss_props;
pub mod bouncy_mushroom;
pub mod camera;
pub mod char_pbr;
pub mod char_pbr_allies;
pub mod char_pbr_bosses;
pub mod char_pbr_hoodlums;
pub mod characters;
pub mod critter_props;
pub mod effects;
pub mod enemy_gear;
pub mod enemy_gear_pack2;
pub mod environment;
pub mod cloth;
pub mod crystal;
pub mod deform;
pub mod dev_playground;
pub mod dlss;
pub mod factory_crate;
pub mod factory_oil_lamp;
pub mod factory_railing;
pub mod hanging_chain;
pub mod hero_props_wave2;
pub mod knaaren_garland;
pub mod razoff_ball;
pub mod flame;
pub mod foliage;
pub mod fur;
pub mod gems;
pub mod godrays;
pub mod heat_haze;
pub mod gunships;
pub mod hero_pbr;
pub mod hero_rayman;
pub mod breakable_door;
pub mod celoche_boss;
pub mod climbable_walls_wave4;
pub mod enemy_gear_pack3;
pub mod enemy_gear_pack4;
pub mod factory_props_wave5;
pub mod fairy_temple_wave5;
pub mod giant_veined_mushroom;
pub mod world_props_wave5;
pub mod hero_subdiv;
pub mod hero_teensie;
pub mod hero_props_wave3;
pub mod hoodlum_balloon;
pub mod hoodlum_dirigible;
pub mod hoodlum_warship;
pub mod hoodlum_weapons;
pub mod industrial_props;
pub mod knaaren_eggbox;
pub mod knaaren_setpieces;
pub mod knaaren_teeth_wall;
pub mod light_pass;
pub mod lighting;
pub mod outline;
pub mod lights;
pub mod lockjaw_chain;
pub mod mansion_props_wave4;
pub mod matuvu;
pub mod particles;
pub mod piggy_bank;
pub mod plum;
pub mod plum_barrel;
pub mod plum_machine;
pub mod powerup_can;
pub mod powerup_gear;
pub mod rain;
pub mod rocket;
pub mod rope_cable;
pub mod rope_net;
pub mod scatter;
pub mod shadow;
pub mod shadow_map;
pub mod shells;
pub mod sk8_plank;
pub mod sk8_track;
pub mod skin;
pub mod static_geo;
pub mod suit_costumes;
pub mod switchball;
pub mod teensie_cage;
pub mod teensie_crown;
pub mod temple_filigree;
pub mod tower_grate;
pub mod tribelle;
pub mod vfx_props;
pub mod vortex_fx;
pub mod vortex_screw;
pub mod wicker_trellis;
pub mod level;
pub mod post;
pub mod tessellate;
pub mod texture;
pub mod water;
pub mod wind;
pub mod wooden_stake;
pub mod world_gear;

use std::collections::HashMap;

use egui_wgpu::wgpu;
use r3_data::level::geometry::Wrap;

use crate::settings::{DlssMode, GraphicsQuality};

pub use camera::FlyCamera;
pub use level::{LevelScene, LevelSceneData, UpdateProfile};

#[derive(Debug, Clone, Copy, Default)]
pub struct VramBreakdown {
    pub scene_targets: u64,
    pub shadow_sun: u64,
    pub shadow_point: u64,
    pub ao_ssgi_ssr: u64,
    pub water: u64,
    pub flame_godrays: u64,
    pub post: u64,
    pub deform_rain: u64,
    pub level_geo: u64,
    pub level_tex: u64,
    pub dynamic_geo: u64,
}

impl VramBreakdown {
    pub fn total_bytes(&self) -> u64 {
        self.scene_targets
            + self.shadow_sun
            + self.shadow_point
            + self.ao_ssgi_ssr
            + self.water
            + self.flame_godrays
            + self.post
            + self.deform_rain
            + self.level_geo
            + self.level_tex
            + self.dynamic_geo
    }
}

pub const SAMPLES: u32 = 4;
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Shadow-map depth format (`Depth16Unorm` halves shadow VRAM & copy/PCF bandwidth across all GPUs).
pub(crate) const SHADOW_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;
/// Selects `Rg11b10Ufloat` (4 B/px — halves HDR color target VRAM & MSAA bandwidth) when the
/// device supports `RG11B10UFLOAT_RENDERABLE`, falling back cleanly to `Rgba16Float` (8 B/px).
pub(crate) fn hdr_format_for(device: &wgpu::Device) -> wgpu::TextureFormat {
    if device.features().contains(wgpu::Features::RG11B10UFLOAT_RENDERABLE) {
        wgpu::TextureFormat::Rg11b10Ufloat
    } else {
        wgpu::TextureFormat::Rgba16Float
    }
}

pub(crate) fn hdr_format_bpp(fmt: wgpu::TextureFormat) -> u64 {
    match fmt {
        wgpu::TextureFormat::Rg11b10Ufloat => 4,
        _ => 8,
    }
}

/// Maximum simultaneous GPU-transformed moving SPO slots (slot 0 = identity).
pub(crate) const MAX_GPU_MOVERS: usize = 512;

/// Per-mover world delta & normal matrix uploaded once per changed SPO instead of
/// transforming tens of thousands of mover vertices on the CPU every frame.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuMoverTransform {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 4],
}

impl GpuMoverTransform {
    pub const IDENTITY: Self = Self {
        model: glam::Mat4::IDENTITY.to_cols_array_2d(),
        normal: glam::Mat4::IDENTITY.to_cols_array_2d(),
    };

    pub fn from_delta(delta: glam::Mat4) -> Self {
        let nm = glam::Mat3::from_mat4(delta).inverse().transpose();
        let normal = glam::Mat4::from_cols(
            nm.x_axis.extend(0.0),
            nm.y_axis.extend(0.0),
            nm.z_axis.extend(0.0),
            glam::Vec4::W,
        );
        Self {
            model: delta.to_cols_array_2d(),
            normal: normal.to_cols_array_2d(),
        }
    }
}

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
            Blend::Opaque | Blend::Cutout => 0,
            Blend::Additive => 1,
            Blend::Alpha | Blend::Water => 2,
            Blend::Crystal => 3,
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
    /// `[min_x, min_y, inv_span_x, inv_span_y]` mapping world XY -> `[0..1]` in `water_mask`
    /// (`z <= 0` disables the exact triangle-SDF mask, e.g. collision-WATER fallback arenas).
    pub water_mask_rect: [f32; 4],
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
    samples: u32,
    gen: u64,
    color_tex: wgpu::Texture,
    color: wgpu::TextureView,
    /// Opaque + AO scene resolved before crystals/blended passes, sampled by
    /// `crystal.wgsl` for screen-space refraction.
    opaque_resolved_tex: wgpu::Texture,
    opaque_resolved: wgpu::TextureView,
    /// Per-pixel opaque material G-buffer (`r = reflectivity, g = metallic, b = roughness, a = 1`),
    /// driving physically accurate RT Reflections on bronze/metal/wet/ice surfaces while keeping
    /// rough aged wood, plaster walls, carpets, and skin completely matte.
    mat_tex: wgpu::Texture,
    mat: wgpu::TextureView,
    mat_resolved_tex: wgpu::Texture,
    mat_resolved: wgpu::TextureView,
    resolved_tex: Option<wgpu::Texture>,
    resolved: wgpu::TextureView,
    depth_tex: wgpu::Texture,
    depth: wgpu::TextureView,
}

/// A camera's uniform buffer and its bind group.
struct CameraSlot {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl CameraSlot {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, mover_buf: &wgpu::Buffer, label: &str) -> CameraSlot {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: mover_buf.as_entire_binding() },
            ],
        });
        CameraSlot { buffer, group }
    }
}

/// Pipeline key: blending, back-face culling, mirrored (the reflection pass
/// sees geometry mirrored, so its front faces wind the other way), and MSAA sample count
/// (`SAMPLES` for main & full-res solid mirrors, `1` for half-res rippled water reflections).
type PipelineKey = (Blend, bool, bool, u32);

/// Optional Vulkan hardware timestamp profiler (active only during `--bench`).
pub struct GpuProfiler {
    pub query_set: wgpu::QuerySet,
    pub resolve_buf: wgpu::Buffer,
    pub readback_buf: wgpu::Buffer,
    pub period_ns: f32,
}

pub const GPU_STAGES: &[&str] = &[
    "tess+deform",
    "particles+rain_sim",
    "sun_shadows",
    "point_shadows",
    "water_sim",
    "reflection",
    "opaque+shells+scatter",
    "ao+ssgi+ssr",
    "mirrors+crystal",
    "blended+water+fx",
    "godrays",
    "dlss",
    "post+bloom+fxaa",
];

impl GpuProfiler {
    pub const QUERY_COUNT: u32 = 14;

    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("gpu profiler"),
            ty: wgpu::QueryType::Timestamp,
            count: Self::QUERY_COUNT,
        });
        let byte_size = (Self::QUERY_COUNT as u64) * 8;
        let resolve_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu profiler resolve"),
            size: byte_size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu profiler readback"),
            size: byte_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            query_set,
            resolve_buf,
            readback_buf,
            period_ns: queue.get_timestamp_period(),
        }
    }

    pub fn mark(&self, encoder: &mut wgpu::CommandEncoder, idx: u32) {
        encoder.write_timestamp(&self.query_set, idx);
    }

    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.query_set, 0..Self::QUERY_COUNT, &self.resolve_buf, 0);
        encoder.copy_buffer_to_buffer(&self.resolve_buf, 0, &self.readback_buf, 0, (Self::QUERY_COUNT as u64) * 8);
    }

    /// Reads the resolved stage durations in microseconds after `device.poll(Wait)`.
    pub fn read_us(&self, device: &wgpu::Device) -> [f64; 13] {
        let slice = self.readback_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let _ = rx.recv();
        let Ok(data) = slice.get_mapped_range() else {
            return [0.0; 13];
        };
        let ticks: &[u64] = bytemuck::cast_slice(&data);
        let scale = self.period_ns as f64 / 1000.0;
        let mut out = [0.0; 13];
        if ticks.len() >= Self::QUERY_COUNT as usize {
            for i in 0..13 {
                out[i] = ticks[i + 1].saturating_sub(ticks[i]) as f64 * scale;
            }
        }
        drop(data);
        self.readback_buf.unmap();
        out
    }
}

pub struct Renderer {
    hdr_format: wgpu::TextureFormat,
    pub(crate) material_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// Shader + layout + persistent pipeline cache retained for lazily building
    /// alternate sample-count (`1×` / `SAMPLES`) and mirrored reflection pipelines
    /// on demand (or via [`Renderer::warm_alternate_pipelines`]) while keeping the
    /// on-disk GPU shader cache up to date.
    level_shader: wgpu::ShaderModule,
    level_layout: wgpu::PipelineLayout,
    pipe_cache: pipeline_cache::ShaderPipelineCache,
    mover_buf: wgpu::Buffer,
    last_mover_scene: u64,
    last_mover_ver: u64,
    samplers: HashMap<Wrap, wgpu::Sampler>,
    camera: CameraSlot,
    reflection_camera: CameraSlot,
    shadow: shadow_map::ShadowMap,
    deform: deform::DeformField,
    shells: shells::ShellPass,
    fur: fur::FurPass,
    scatter: scatter::ScatterPass,
    pub(crate) lights: light_pass::LightPass,
    water: water::Water,
    crystal: crystal::Crystal,
    flame: flame::FlamePass,
    gi_probes: gi_probes::GiProbePass,
    ao: ao::AoPass,
    godrays: godrays::GodRayPass,
    particles: particles::AtmosphericParticles,
    rain: rain::RainSystem,
    outline: outline::OutlinePass,
    skinner: skin::CharacterSkinner,
    tessellator: tessellate::Tessellator,
    dlss: dlss::DlssPass,
    dlss_mode: DlssMode,
    quality: GraphicsQuality,
    render_scale: f32,
    ray_tracing: crate::settings::RayTracingConfig,
    post: post::PostPass,
    targets: Option<Targets>,
    targets_gen: u64,
    pub profiler: Option<GpuProfiler>,
    vis_sectors: environment::VisibleSectors,
    order: Vec<usize>,
    refl_order: Vec<usize>,
    order_surfaces: Vec<usize>,
    order_others: Vec<usize>,
    order_under: Vec<usize>,
    order_rest: Vec<usize>,
    flames_buf: Vec<flame::FlameInstance>,
    godray_beams_buf: Vec<flame::GodrayBeamInstance>,
    lens_flares_buf: Vec<flame::LensFlareInstance>,
    heat_buf: Vec<[f32; 4]>,
    gi_dyn_buf: Vec<(glam::Vec3, glam::Vec3, f32)>,
    gi_flame_buf: Vec<(glam::Vec3, glam::Vec3, f32)>,
    /// Temporally smoothed sun direction/strength so crossing sector boundaries
    /// glides world/character/RT shadows smoothly instead of snapping in 1 frame.
    smoothed_sun: Option<shadow::Sun>,
    last_sun_scene: u64,
    last_sun_focus: glam::Vec3,
}

/// High-level phase reported to the startup loading screen while `Renderer`
/// compiles or loads cached GPU pipelines on the background worker thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitStage {
    OpeningCache,
    WorldShaders,
    ShadowsAndLighting,
    FoliageAndCloth,
    WaterAndGlass,
    VolumetricVfx,
    RayTracingGi,
    CharacterSkinning,
    InitializingDlss,
    PostProcessing,
    SavingCache,
    Ready,
}

impl InitStage {
    pub fn label(self, lang: crate::settings::Language) -> &'static str {
        use crate::i18n::t;
        match self {
            Self::OpeningCache => t(
                lang,
                "Opening GPU shader cache…",
                "Ouverture du cache de shaders GPU…",
                "Abriendo caché de shaders GPU…",
                "Apertura cache shader GPU…",
                "Öffne GPU-Shader-Cache…",
            ),
            Self::WorldShaders => t(
                lang,
                "Compiling world & PBR shaders…",
                "Compilation des shaders du monde et PBR…",
                "Compilando shaders del mundo y PBR…",
                "Compilazione shader mondo e PBR…",
                "Kompiliere Welt- & PBR-Shader…",
            ),
            Self::ShadowsAndLighting => t(
                lang,
                "Compiling shadows & dynamic lighting…",
                "Compilation des ombres et de l'éclairage…",
                "Compilando sombras e iluminación dinámica…",
                "Compilazione ombre e illuminazione…",
                "Kompiliere Schatten & dynamisches Licht…",
            ),
            Self::FoliageAndCloth => t(
                lang,
                "Compiling foliage, fur & cloth shaders…",
                "Compilation du feuillage, fourrure et tissu…",
                "Compilando follaje, pelaje y tela…",
                "Compilazione fogliame, pelo e tessuti…",
                "Kompiliere Vegetation, Fell & Stoff…",
            ),
            Self::WaterAndGlass => t(
                lang,
                "Compiling water, glass & crystal shaders…",
                "Compilation de l'eau, du verre et des cristaux…",
                "Compilando agua, vidrio y cristales…",
                "Compilazione acqua, vetro e cristalli…",
                "Kompiliere Wasser-, Glas- & Kristall-Shader…",
            ),
            Self::VolumetricVfx => t(
                lang,
                "Compiling volumetric fire, rays & VFX…",
                "Compilation des flammes, rayons et VFX…",
                "Compilando fuego volumétrico, rayos y VFX…",
                "Compilazione fiamme, raggi e VFX…",
                "Kompiliere volumetrisches Feuer, Strahlen & VFX…",
            ),
            Self::RayTracingGi => t(
                lang,
                "Compiling ambient occlusion & GI shaders…",
                "Compilation de l'occlusion ambiante et GI…",
                "Compilando oclusión ambiental e IG…",
                "Compilazione occlusione ambientale e GI…",
                "Kompiliere Umgebungsverdeckung & GI…",
            ),
            Self::CharacterSkinning => t(
                lang,
                "Compiling character skinning & tessellation…",
                "Compilation du skinning et de la tessellation…",
                "Compilando skinning y teselación…",
                "Compilazione skinning e tassellazione…",
                "Kompiliere Charakter-Skinning & Tessellation…",
            ),
            Self::InitializingDlss => t(
                lang,
                "Initializing upscaling & NVIDIA DLSS…",
                "Initialisation de l'upscaling et NVIDIA DLSS…",
                "Inicializando reescalado y NVIDIA DLSS…",
                "Inizializzazione upscaling e NVIDIA DLSS…",
                "Initialisiere Upscaling & NVIDIA DLSS…",
            ),
            Self::PostProcessing => t(
                lang,
                "Compiling HDR bloom & post-processing…",
                "Compilation du bloom HDR et post-traitement…",
                "Compilando bloom HDR y posprocesado…",
                "Compilazione bloom HDR e post-processing…",
                "Kompiliere HDR-Bloom & Nachbearbeitung…",
            ),
            Self::SavingCache => t(
                lang,
                "Saving compiled shader cache…",
                "Enregistrement du cache de shaders…",
                "Guardando caché de shaders compilados…",
                "Salvataggio cache shader compilati…",
                "Speichere kompilierten Shader-Cache…",
            ),
            Self::Ready => t(
                lang,
                "Ready!",
                "Prêt !",
                "¡Listo!",
                "Pronto!",
                "Fertig!",
            ),
        }
    }
}

/// Snapshot of background renderer initialization progress for the UI loading screen.
#[derive(Debug, Clone, Copy)]
pub struct InitProgressSnapshot {
    pub done: u32,
    pub total: u32,
    pub stage: InitStage,
    pub cache_warm: bool,
}

impl InitProgressSnapshot {
    pub fn fraction(self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
}

/// Thread-safe progress tracker shared between `renderer-init` and the UI thread.
pub struct InitProgress {
    done: std::sync::atomic::AtomicU32,
    total: std::sync::atomic::AtomicU32,
    stage: std::sync::Mutex<InitStage>,
    cache_warm: std::sync::atomic::AtomicBool,
}

impl InitProgress {
    pub const TOTAL_STEPS: u32 = 52;
    pub const TWO_PHASE_TOTAL_STEPS: u32 = 36;

    pub fn new() -> Self {
        Self::new_with_total(Self::TOTAL_STEPS)
    }

    pub fn new_with_total(total: u32) -> Self {
        Self {
            done: std::sync::atomic::AtomicU32::new(0),
            total: std::sync::atomic::AtomicU32::new(total.max(1)),
            stage: std::sync::Mutex::new(InitStage::OpeningCache),
            cache_warm: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn total_steps_for_samples(preferred_samples: Option<u32>) -> u32 {
        if preferred_samples.is_some() {
            Self::TWO_PHASE_TOTAL_STEPS
        } else {
            Self::TOTAL_STEPS
        }
    }

    pub fn set_total(&self, total: u32) {
        self.total.store(total.max(1), std::sync::atomic::Ordering::Relaxed);
    }

    pub fn set_stage(&self, stage: InitStage) {
        if let Ok(mut g) = self.stage.lock() {
            *g = stage;
        }
    }

    pub fn advance(&self, stage: InitStage) {
        self.set_stage(stage);
        let prev = self.done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        if prev + 1 > total {
            self.done.store(total, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn set_cache_warm(&self, warm: bool) {
        self.cache_warm.store(warm, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn finish(&self) {
        self.set_stage(InitStage::Ready);
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        self.done.store(total, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> InitProgressSnapshot {
        let stage = self.stage.lock().map(|g| *g).unwrap_or(InitStage::OpeningCache);
        InitProgressSnapshot {
            done: self.done.load(std::sync::atomic::Ordering::Relaxed),
            total: self.total.load(std::sync::atomic::Ordering::Relaxed),
            stage,
            cache_warm: self.cache_warm.load(std::sync::atomic::Ordering::Relaxed),
        }
    }
}

impl Default for InitProgress {
    fn default() -> Self {
        Self::new()
    }
}

/// High-level phase reported to the level loading overlay while a level loads
/// on the background worker thread and uploads to the GPU.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum LevelLoadStage {
    ReadingLevel = 0,
    GeometryAndTextures = 1,
    CharactersAndAi = 2,
    LoadingAudio = 3,
    BuildingLighting = 4,
    UploadingGpu = 5,
    Ready = 6,
}

#[allow(dead_code)]
impl LevelLoadStage {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::ReadingLevel,
            1 => Self::GeometryAndTextures,
            2 => Self::CharactersAndAi,
            3 => Self::LoadingAudio,
            4 => Self::BuildingLighting,
            5 => Self::UploadingGpu,
            _ => Self::Ready,
        }
    }

    pub fn label(self, lang: crate::settings::Language) -> &'static str {
        use crate::i18n::t;
        match self {
            Self::ReadingLevel => t(
                lang,
                "Reading level data…",
                "Lecture des données du niveau…",
                "Leyendo datos del nivel…",
                "Lettura dati del livello…",
                "Lese Leveldaten…",
            ),
            Self::GeometryAndTextures => t(
                lang,
                "Building geometry & textures…",
                "Construction de la géométrie et des textures…",
                "Construyendo geometría y texturas…",
                "Costruzione geometria e texture…",
                "Erstelle Geometrie & Texturen…",
            ),
            Self::CharactersAndAi => t(
                lang,
                "Loading characters & scripts…",
                "Chargement des personnages et scripts…",
                "Cargando personajes y scripts…",
                "Caricamento personaggi e script…",
                "Lade Charaktere & Skripte…",
            ),
            Self::LoadingAudio => t(
                lang,
                "Loading audio & music…",
                "Chargement de l'audio et de la musique…",
                "Cargando audio y música…",
                "Caricamento audio e musica…",
                "Lade Audio & Musik…",
            ),
            Self::BuildingLighting => t(
                lang,
                "Building lighting & atmosphere…",
                "Calcul de l'éclairage et de l'atmosphère…",
                "Construyendo iluminación y atmósfera…",
                "Calcolo illuminazione e atmosfera…",
                "Berechne Beleuchtung & Atmosphäre…",
            ),
            Self::UploadingGpu => t(
                lang,
                "Uploading scene to GPU…",
                "Transfert de la scène vers le GPU…",
                "Subiendo escena a la GPU…",
                "Caricamento scena sulla GPU…",
                "Übertrage Szene auf GPU…",
            ),
            Self::Ready => t(
                lang,
                "Ready!",
                "Prêt !",
                "¡Listo!",
                "Pronto!",
                "Fertig!",
            ),
        }
    }
}

/// Snapshot of asynchronous level-loading progress for the loading overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct LevelLoadSnapshot {
    pub done: u32,
    pub total: u32,
    pub stage: LevelLoadStage,
}

#[allow(dead_code)]
impl LevelLoadSnapshot {
    pub fn fraction(self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
}

/// Lock-free atomic progress tracker shared between the level-loader worker
/// thread and the UI loading overlay.
#[allow(dead_code)]
pub struct LevelLoadProgress {
    done: std::sync::atomic::AtomicU32,
    total: std::sync::atomic::AtomicU32,
    stage: std::sync::atomic::AtomicU8,
}

#[allow(dead_code)]
impl LevelLoadProgress {
    pub const TOTAL_STEPS: u32 = 6;

    pub fn new() -> Self {
        Self::new_with_total(Self::TOTAL_STEPS)
    }

    pub fn new_with_total(total: u32) -> Self {
        Self {
            done: std::sync::atomic::AtomicU32::new(0),
            total: std::sync::atomic::AtomicU32::new(total.max(1)),
            stage: std::sync::atomic::AtomicU8::new(LevelLoadStage::ReadingLevel as u8),
        }
    }

    pub fn set_stage(&self, stage: LevelLoadStage) {
        self.stage.store(stage as u8, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn set(&self, done: u32, stage: LevelLoadStage) {
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        self.stage.store(stage as u8, std::sync::atomic::Ordering::Relaxed);
        self.done.store(done.min(total), std::sync::atomic::Ordering::Relaxed);
    }

    pub fn advance(&self, stage: LevelLoadStage) {
        self.set_stage(stage);
        let prev = self.done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        if prev + 1 > total {
            self.done.store(total, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn finish(&self) {
        self.set_stage(LevelLoadStage::Ready);
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        self.done.store(total, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> LevelLoadSnapshot {
        LevelLoadSnapshot {
            done: self.done.load(std::sync::atomic::Ordering::Relaxed),
            total: self.total.load(std::sync::atomic::Ordering::Relaxed),
            stage: LevelLoadStage::from_u8(self.stage.load(std::sync::atomic::Ordering::Relaxed)),
        }
    }
}

impl Default for LevelLoadProgress {
    fn default() -> Self {
        Self::new()
    }
}

fn advance_progress(progress: Option<&InitProgress>, stage: InitStage) {
    if let Some(p) = progress {
        p.advance(stage);
    }
}

fn set_progress_stage(progress: Option<&InitProgress>, stage: InitStage) {
    if let Some(p) = progress {
        p.set_stage(stage);
    }
}

#[allow(dead_code)]
fn compile_level_pipelines_parallel(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    hdr_format: wgpu::TextureFormat,
    keys: &[PipelineKey],
    cache: Option<&wgpu::PipelineCache>,
    progress: Option<&InitProgress>,
) -> Vec<(PipelineKey, wgpu::RenderPipeline)> {
    if keys.is_empty() {
        return Vec::new();
    }
    if keys.len() <= 2 {
        return keys
            .iter()
            .map(|&key| {
                let (blend, cull, mirrored, samples) = key;
                let p = pipeline(device, layout, shader, hdr_format, blend, cull, mirrored, samples, cache);
                advance_progress(progress, InitStage::WorldShaders);
                (key, p)
            })
            .collect();
    }
    let worker_count = keys.len().min(4);
    let chunk_size = keys.len().div_ceil(worker_count);
    std::thread::scope(|s| {
        let handles: Vec<_> = keys
            .chunks(chunk_size)
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .map(|&key| {
                            let (blend, cull, mirrored, samples) = key;
                            let p = pipeline(device, layout, shader, hdr_format, blend, cull, mirrored, samples, cache);
                            advance_progress(progress, InitStage::WorldShaders);
                            (key, p)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut out = Vec::with_capacity(keys.len());
        for h in handles {
            out.extend(h.join().expect("level pipeline worker panicked"));
        }
        out
    })
}

impl Renderer {
    /// `format` is the window surface's format.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self::new_with_cache(device, format, None)
    }

    /// Creates the renderer using an optional persistent on-disk GPU pipeline
    /// cache (`wgpu::PipelineCache`) keyed by `adapter_info` + WGSL shader hash,
    /// pre-compiling all main, mirrored-reflection, and 1×/MSAA pipeline variants
    /// upfront so entering water/mirror rooms or toggling DLSS never stalls.
    pub fn new_with_cache(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        adapter_info: Option<&wgpu::AdapterInfo>,
    ) -> Self {
        Self::new_with_cache_progress(device, format, adapter_info, None)
    }

    /// Like [`Self::new_with_cache`], additionally reporting fine-grained progress
    /// into `progress` so the UI thread can display a responsive startup progress bar.
    pub fn new_with_cache_progress(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        adapter_info: Option<&wgpu::AdapterInfo>,
        progress: Option<&InitProgress>,
    ) -> Self {
        Self::new_with_cache_progress_for_samples(device, format, adapter_info, progress, None)
    }

    /// Two-phase parallel startup constructor:
    /// - When `preferred_samples` is `None`, pre-compiles all 32 `level.wgsl` variants
    ///   (`1×` and `SAMPLES`, main + mirrored) upfront across parallel worker threads.
    /// - When `preferred_samples` is `Some(s)`, pre-compiles only the active 16 `samples == s`
    ///   variants upfront so cold first-launch startup finishes significantly faster, deferring
    ///   the alternate sample-count variants to [`Self::warm_alternate_pipelines`] or lazy
    ///   on-demand compilation (still backed by the persistent GPU shader cache).
    pub fn new_with_cache_progress_for_samples(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        adapter_info: Option<&wgpu::AdapterInfo>,
        progress: Option<&InitProgress>,
        preferred_samples: Option<u32>,
    ) -> Self {
        if let Some(p) = progress {
            p.set_total(InitProgress::total_steps_for_samples(preferred_samples));
        }

        let init_t0 = std::time::Instant::now();
        let hdr_format = hdr_format_for(device);
        set_progress_stage(progress, InitStage::OpeningCache);
        let pipe_cache = match adapter_info {
            Some(info) => pipeline_cache::ShaderPipelineCache::open(device, info, format, hdr_format),
            None => pipeline_cache::ShaderPipelineCache::disabled(),
        };
        if let Some(p) = progress {
            p.set_cache_warm(pipe_cache.loaded_bytes() > 0);
        }
        advance_progress(progress, InitStage::OpeningCache);
        let cache = pipe_cache.as_ref();

        set_progress_stage(progress, InitStage::WorldShaders);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("level"),
            source: wgpu::ShaderSource::Wgsl(include_str!("level.wgsl").into()),
        });
        advance_progress(progress, InitStage::WorldShaders);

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
            entries: &[
                uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(3),
                sampler(4),
            ],
        });
        let initial_movers = vec![GpuMoverTransform::IDENTITY; MAX_GPU_MOVERS];
        let mover_buf = wgpu::util::DeviceExt::create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("gpu movers"),
                contents: bytemuck::cast_slice(&initial_movers),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            },
        );
        let camera = CameraSlot::new(device, &camera_layout, &mover_buf, "camera");
        let reflection_camera = CameraSlot::new(device, &camera_layout, &mover_buf, "reflection camera");

        // Wave 1: compile independent render & compute pass subsystems in parallel across 4 worker threads.
        let camera_layout_ref = &camera_layout;
        let material_layout_ref = &material_layout;
        let mover_buf_ref = &mover_buf;
        let (
            (deform, rain, shadow),
            (lights, crystal, flame),
            (gi_probes, ao, godrays),
            (particles, outline, skinner, tessellator, post),
        ) = std::thread::scope(|s| {
            let h1 = s.spawn(move || {
                set_progress_stage(progress, InitStage::ShadowsAndLighting);
                let deform = deform::DeformField::new(device, cache);
                let rain = rain::RainSystem::new(device, hdr_format, cache);
                advance_progress(progress, InitStage::ShadowsAndLighting);
                let shadow = shadow_map::ShadowMap::new(
                    device,
                    camera_layout_ref,
                    material_layout_ref,
                    mover_buf_ref,
                    &deform,
                    &rain,
                    cache,
                );
                advance_progress(progress, InitStage::ShadowsAndLighting);
                (deform, rain, shadow)
            });
            let h2 = s.spawn(move || {
                let lights = light_pass::LightPass::new(device, camera_layout_ref, material_layout_ref, mover_buf_ref, cache);
                advance_progress(progress, InitStage::ShadowsAndLighting);
                let crystal = crystal::Crystal::new(device, hdr_format, camera_layout_ref, material_layout_ref, cache);
                advance_progress(progress, InitStage::WaterAndGlass);
                let flame = flame::FlamePass::new(device, hdr_format, camera_layout_ref, cache);
                advance_progress(progress, InitStage::VolumetricVfx);
                (lights, crystal, flame)
            });
            let h3 = s.spawn(move || {
                let gi_probes = gi_probes::GiProbePass::new(device, cache);
                advance_progress(progress, InitStage::RayTracingGi);
                let ao = ao::AoPass::new(device, hdr_format, &gi_probes.sample_layout, cache);
                advance_progress(progress, InitStage::RayTracingGi);
                let godrays = godrays::GodRayPass::new(device, hdr_format, cache);
                advance_progress(progress, InitStage::VolumetricVfx);
                (gi_probes, ao, godrays)
            });
            let h4 = s.spawn(move || {
                let particles = particles::AtmosphericParticles::new(device, hdr_format, cache);
                let outline = outline::OutlinePass::new(device, hdr_format, camera_layout_ref, cache);
                advance_progress(progress, InitStage::VolumetricVfx);
                let skinner = skin::CharacterSkinner::new(device, cache);
                advance_progress(progress, InitStage::CharacterSkinning);
                let tessellator = tessellate::Tessellator::new(device, cache);
                advance_progress(progress, InitStage::CharacterSkinning);
                let post = post::PostPass::new(device, format, hdr_format, cache);
                advance_progress(progress, InitStage::PostProcessing);
                (particles, outline, skinner, tessellator, post)
            });
            (
                h1.join().expect("shadow/deform/rain init worker panicked"),
                h2.join().expect("lights/crystal/flame init worker panicked"),
                h3.join().expect("gi/ao/godrays init worker panicked"),
                h4.join().expect("particles/skin/tess/post init worker panicked"),
            )
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("level"),
            bind_group_layouts: &[
                Some(&camera_layout),
                Some(&material_layout),
                Some(&shadow.receive_layout),
                Some(&lights.layout),
            ],
            immediate_size: 0,
        });

        let sample_counts: &[u32] = match preferred_samples {
            Some(1) => &[1],
            Some(_) => &[SAMPLES],
            None => &[1, SAMPLES],
        };
        let mut level_keys = Vec::with_capacity(sample_counts.len() * 16);
        for mirrored in [false, true] {
            for &samples in sample_counts {
                for blend in [Blend::Opaque, Blend::Cutout, Blend::Alpha, Blend::Additive] {
                    for cull in [false, true] {
                        level_keys.push((blend, cull, mirrored, samples));
                    }
                }
            }
        }

        // Wave 2: compile shadow/lights-dependent passes alongside parallel `level.wgsl` pipeline chunks.
        let shadow_receive_layout_ref = &shadow.receive_layout;
        let lights_layout_ref = &lights.layout;
        let level_layout_ref = &layout;
        let level_shader_ref = &shader;
        let (shells, fur, scatter, water, compiled_level) = std::thread::scope(|s| {
            let h_passes = s.spawn(move || {
                let shells = shells::ShellPass::new(
                    device,
                    hdr_format,
                    camera_layout_ref,
                    material_layout_ref,
                    shadow_receive_layout_ref,
                    cache,
                );
                advance_progress(progress, InitStage::FoliageAndCloth);
                let fur = fur::FurPass::new(
                    device,
                    hdr_format,
                    camera_layout_ref,
                    material_layout_ref,
                    shadow_receive_layout_ref,
                    cache,
                );
                advance_progress(progress, InitStage::FoliageAndCloth);
                let scatter = scatter::ScatterPass::new(
                    device,
                    hdr_format,
                    camera_layout_ref,
                    shadow_receive_layout_ref,
                    lights_layout_ref,
                    cache,
                );
                advance_progress(progress, InitStage::ShadowsAndLighting);
                let water = water::Water::new(
                    device,
                    hdr_format,
                    camera_layout_ref,
                    material_layout_ref,
                    lights_layout_ref,
                    cache,
                );
                advance_progress(progress, InitStage::WaterAndGlass);
                (shells, fur, scatter, water)
            });

            let pipe_workers = level_keys.len().clamp(1, 3);
            let chunk_size = level_keys.len().div_ceil(pipe_workers);
            let pipe_handles: Vec<_> = level_keys
                .chunks(chunk_size)
                .map(|chunk| {
                    s.spawn(move || {
                        chunk
                            .iter()
                            .map(|&key| {
                                let (blend, cull, mirrored, samples) = key;
                                let p = pipeline(
                                    device,
                                    level_layout_ref,
                                    level_shader_ref,
                                    hdr_format,
                                    blend,
                                    cull,
                                    mirrored,
                                    samples,
                                    cache,
                                );
                                advance_progress(progress, InitStage::WorldShaders);
                                (key, p)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();

            let (shells, fur, scatter, water) = h_passes.join().expect("shells/fur/scatter/water init worker panicked");
            let mut compiled = Vec::with_capacity(level_keys.len());
            for h in pipe_handles {
                compiled.extend(h.join().expect("level pipeline worker panicked"));
            }
            (shells, fur, scatter, water, compiled)
        });

        let mut pipelines = HashMap::with_capacity(32);
        for (key, p) in compiled_level {
            pipelines.insert(key, p);
        }

        // Keep NVIDIA NGX DLSS initialization isolated on its own step so Vulkan NGX
        // capability queries never race with concurrent pipeline creation.
        set_progress_stage(progress, InitStage::InitializingDlss);
        let dlss = dlss::DlssPass::new(device, cache);
        advance_progress(progress, InitStage::InitializingDlss);

        set_progress_stage(progress, InitStage::SavingCache);
        pipe_cache.save();
        advance_progress(progress, InitStage::SavingCache);
        if let Some(p) = progress {
            p.finish();
        }
        log::info!(
            "Renderer: {} pipelines ready in {} ms (shader cache: {})",
            pipelines.len(),
            init_t0.elapsed().as_millis(),
            if pipe_cache.loaded_bytes() > 0 { "warm" } else if cache.is_some() { "cold -> saved" } else { "driver-managed" }
        );
        Self {
            hdr_format,
            material_layout,
            pipelines,
            level_shader: shader,
            level_layout: layout,
            pipe_cache,
            mover_buf,
            last_mover_scene: 0,
            last_mover_ver: u64::MAX,
            samplers: HashMap::new(),
            camera,
            reflection_camera,
            shadow,
            deform,
            shells,
            fur,
            scatter,
            lights,
            water,
            crystal,
            flame,
            gi_probes,
            ao,
            godrays,
            particles,
            rain,
            outline,
            skinner,
            tessellator,
            dlss,
            dlss_mode: DlssMode::Off,
            quality: GraphicsQuality::High,
            render_scale: 1.0,
            ray_tracing: crate::settings::RayTracingConfig::OFF,
            post,
            targets: None,
            targets_gen: 0,
            profiler: None,
            vis_sectors: environment::VisibleSectors::default(),
            order: Vec::with_capacity(512),
            refl_order: Vec::with_capacity(512),
            order_surfaces: Vec::with_capacity(16),
            order_others: Vec::with_capacity(128),
            order_under: Vec::with_capacity(64),
            order_rest: Vec::with_capacity(128),
            flames_buf: Vec::with_capacity(64),
            godray_beams_buf: Vec::with_capacity(32),
            lens_flares_buf: Vec::with_capacity(32),
            heat_buf: Vec::with_capacity(post::MAX_HEAT_EMITTERS),
            gi_dyn_buf: Vec::with_capacity(lights::MAX_DYNAMIC_LIGHTS),
            gi_flame_buf: Vec::with_capacity(16),
            smoothed_sun: None,
            last_sun_scene: 0,
            last_sun_focus: glam::Vec3::ZERO,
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

    /// True if hardware NVIDIA DLSS (Vulkan NGX) initialized cleanly on this GPU.
    pub fn dlss_available(&self) -> bool {
        self.dlss.available()
    }

    pub fn set_dlss_mode(&mut self, mode: DlssMode) {
        if self.dlss_mode != mode {
            self.dlss_mode = mode;
            self.dlss.request_reset();
        }
    }

    pub fn set_quality(&mut self, quality: GraphicsQuality) {
        self.quality = quality;
    }

    pub fn set_render_scale(&mut self, scale: f32) {
        self.render_scale = if scale.is_finite() { scale.clamp(0.50, 1.0) } else { 1.0 };
    }

    pub fn ray_tracing(&self) -> crate::settings::RayTracingConfig {
        self.ray_tracing
    }

    pub fn set_ray_tracing(&mut self, rt: crate::settings::RayTracingConfig) {
        if self.ray_tracing != rt {
            self.ray_tracing = rt;
            self.gi_probes.invalidate();
            self.ao.reset_temporal();
        }
    }

    /// Returns the currently active DLSS mode (or `None` when off, unavailable, or in Classic 2003 mode).
    pub fn active_dlss_mode(&self, modern: bool) -> Option<DlssMode> {
        if modern && self.dlss_mode.is_enabled() && self.dlss.available() {
            Some(self.dlss_mode)
        } else {
            None
        }
    }

    /// Internal 3D render target resolution from the most recent rendered frame.
    pub fn last_render_size(&self) -> Option<(u32, u32)> {
        self.targets.as_ref().map(|t| t.size)
    }

    pub fn reset_dlss(&mut self) {
        self.dlss.request_reset();
    }

    pub fn era_transition_active(&self) -> bool {
        self.post.era_transition_active()
    }

    pub fn cancel_era_transition(&mut self) {
        self.post.cancel_era_transition();
    }

    /// Detailed GPU VRAM footprint across renderer targets, shadow maps, and scene assets.
    pub fn vram_breakdown(&self, scene: &LevelScene) -> VramBreakdown {
        let hdr_bpp = hdr_format_bpp(self.hdr_format);
        let scene_targets = match self.targets.as_ref() {
            Some(t) => {
                let px = t.size.0 as u64 * t.size.1 as u64;
                if t.samples == 1 {
                    px * (hdr_bpp + hdr_bpp + 4)
                } else {
                    px * (hdr_bpp * t.samples as u64 + hdr_bpp + hdr_bpp + 4 * t.samples as u64)
                }
            }
            None => 0,
        };
        let (level_geo, level_tex, dynamic_geo) = scene.vram_bytes();
        VramBreakdown {
            scene_targets,
            shadow_sun: self.shadow.vram_bytes(),
            shadow_point: self.lights.vram_bytes(),
            ao_ssgi_ssr: self.ao.vram_bytes(),
            water: self.water.vram_bytes(),
            flame_godrays: self.flame.vram_bytes() + self.godrays.vram_bytes(),
            post: self.post.vram_bytes(),
            deform_rain: self.deform.vram_bytes() + self.rain.vram_bytes() + (particles::PARTICLE_COUNT as u64 * 32),
            level_geo,
            level_tex,
            dynamic_geo,
        }
    }

    /// Snapshots the outgoing graphics era off-screen before `scene.set_modern(to_modern)`
    /// mutates meshes/materials, arming the smooth 0.85s cinematic transition shader.
    #[allow(clippy::too_many_arguments)]
    pub fn capture_era_snapshot(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        scene: &LevelScene,
        camera: &CameraUniform,
        water_input: &water::WaterInput,
        post_overrides: post::PostOverrides,
        to_modern: bool,
        fixed_t: Option<f32>,
    ) {
        let (snap_view, copy_blend_to_prev) = self.post.prepare_era_snapshot(device, size);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("era transition snapshot"),
        });
        let pre_cmds = self.draw(device, queue, &mut encoder, &snap_view, size, scene, camera, water_input, post_overrides);
        self.post.commit_era_snapshot(&mut encoder, copy_blend_to_prev, to_modern, fixed_t);
        self.dlss.request_reset();
        queue.submit(pre_cmds.into_iter().chain(std::iter::once(encoder.finish())));
    }

    fn ensure_level_pipeline(&mut self, device: &wgpu::Device, key: PipelineKey) -> bool {
        if self.pipelines.contains_key(&key) {
            return false;
        }
        let (blend, cull, mirrored, samples) = key;
        let p = pipeline(
            device,
            &self.level_layout,
            &self.level_shader,
            self.hdr_format,
            blend,
            cull,
            mirrored,
            samples,
            self.pipe_cache.as_ref(),
        );
        self.pipelines.insert(key, p);
        true
    }

    fn ensure_samples_pipelines(&mut self, device: &wgpu::Device, mirrored: bool, samples: u32) {
        let mut compiled_any = false;
        for blend in [Blend::Opaque, Blend::Cutout, Blend::Alpha, Blend::Additive] {
            for cull in [false, true] {
                if self.ensure_level_pipeline(device, (blend, cull, mirrored, samples)) {
                    compiled_any = true;
                }
            }
        }
        if compiled_any {
            self.pipe_cache.save();
        }
    }

    /// Compiles any deferred alternate-sample-count (`1×` / `SAMPLES`) `level.wgsl`
    /// pipelines across worker threads (e.g. while idle on the Main Menu or right
    /// after toggling DLSS) and persists the updated GPU shader cache to disk.
    #[allow(dead_code)]
    pub fn warm_alternate_pipelines(&mut self, device: &wgpu::Device) {
        let mut missing = Vec::new();
        for mirrored in [false, true] {
            for samples in [1, SAMPLES] {
                for blend in [Blend::Opaque, Blend::Cutout, Blend::Alpha, Blend::Additive] {
                    for cull in [false, true] {
                        let key = (blend, cull, mirrored, samples);
                        if !self.pipelines.contains_key(&key) {
                            missing.push(key);
                        }
                    }
                }
            }
        }
        if missing.is_empty() {
            return;
        }
        let t0 = std::time::Instant::now();
        let compiled = compile_level_pipelines_parallel(
            device,
            &self.level_layout,
            &self.level_shader,
            self.hdr_format,
            &missing,
            self.pipe_cache.as_ref(),
            None,
        );
        let count = compiled.len();
        for (key, p) in compiled {
            self.pipelines.insert(key, p);
        }
        self.pipe_cache.save();
        log::info!(
            "Renderer: warmed {} alternate level pipelines in {} ms",
            count,
            t0.elapsed().as_millis()
        );
    }

    fn targets(&mut self, device: &wgpu::Device, size: (u32, u32), samples: u32) {
        if self.targets.as_ref().is_none_or(|t| t.size != size || t.samples != samples) {
            let make_tex = |format, sample_count, usage, label| {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                });
                let view = tex.create_view(&Default::default());
                (tex, view)
            };
            let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
            self.targets_gen = self.targets_gen.wrapping_add(1);
            if samples == 1 {
                // Single-sample (DLSS/DLAA) path: `color_tex` doubles directly as `resolved`
                // with zero extra MSAA resolve target and 4× lower color/depth VRAM.
                let (color_tex, color) = make_tex(
                    self.hdr_format,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                    "scene hdr color 1x",
                );
                let resolved = color_tex.create_view(&Default::default());
                let (opaque_resolved_tex, opaque_resolved) = make_tex(
                    self.hdr_format,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    "scene hdr opaque 1x",
                );
                let (mat_tex, mat) = make_tex(
                    wgpu::TextureFormat::Rgba8Unorm,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                    "scene mat gbuf 1x",
                );
                let (mat_resolved_tex, mat_resolved) = make_tex(
                    wgpu::TextureFormat::Rgba8Unorm,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    "scene mat resolved 1x",
                );
                let (depth_tex, depth) = make_tex(
                    DEPTH_FORMAT,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING,
                    "scene depth 1x",
                );
                self.targets = Some(Targets {
                    size,
                    samples,
                    gen: self.targets_gen,
                    color_tex,
                    color,
                    opaque_resolved_tex,
                    opaque_resolved,
                    mat_tex,
                    mat,
                    mat_resolved_tex,
                    mat_resolved,
                    resolved_tex: None,
                    resolved,
                    depth_tex,
                    depth,
                });
            } else {
                let (color_tex, color) = make_tex(self.hdr_format, samples, attachment, "scene hdr color");
                let (opaque_resolved_tex, opaque_resolved) = make_tex(
                    self.hdr_format,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    "scene hdr opaque resolved",
                );
                let (mat_tex, mat) = make_tex(
                    wgpu::TextureFormat::Rgba8Unorm,
                    samples,
                    attachment,
                    "scene mat gbuf",
                );
                let (mat_resolved_tex, mat_resolved) = make_tex(
                    wgpu::TextureFormat::Rgba8Unorm,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING,
                    "scene mat resolved",
                );
                let (resolved_tex, resolved) = make_tex(
                    self.hdr_format,
                    1,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                    "scene hdr resolved",
                );
                // the water and SSAO read it to see scene depth
                let (depth_tex, depth) = make_tex(
                    DEPTH_FORMAT,
                    samples,
                    attachment | wgpu::TextureUsages::TEXTURE_BINDING,
                    "scene depth",
                );
                self.targets = Some(Targets {
                    size,
                    samples,
                    gen: self.targets_gen,
                    color_tex,
                    color,
                    opaque_resolved_tex,
                    opaque_resolved,
                    mat_tex,
                    mat,
                    mat_resolved_tex,
                    mat_resolved,
                    resolved_tex: Some(resolved_tex),
                    resolved,
                    depth_tex,
                    depth,
                });
            }
        }
    }

    /// Draws a level into `target` (the window's frame).
    /// Returns any preceding command buffers that must be submitted immediately
    /// before `encoder.finish()` in the same `queue.submit` call (non-empty when
    /// hardware Vulkan NGX DLSS executes on a dedicated raw command buffer).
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
    ) -> Vec<wgpu::CommandBuffer> {
        let mut extra_cmds = Vec::new();
        let feat = scene.features();
        let rt_cfg = self.ray_tracing;
        let use_hdr_pipeline = feat.any() || rt_cfg.any();
        let run_ao_pass = feat.updated_textures
            || feat.modern_water_glass
            || feat.modern_foliage_cloth
            || feat.modern_vfx
            || rt_cfg.any();
        let dlss_active_mode = self.active_dlss_mode(use_hdr_pipeline);
        let (render_size, samples, jitter_px, mip_bias) = if let Some(mode) = dlss_active_mode {
            let rsz = self.dlss.optimal_render_size(size, mode);
            let (j, bias) = self.dlss.next_jitter(rsz, size);
            (rsz, 1u32, j, bias)
        } else {
            let scale = if use_hdr_pipeline { self.render_scale.clamp(0.50, 1.0) } else { 1.0 };
            let rsz = if (scale - 1.0).abs() < 0.005 {
                size
            } else {
                let rw = (((size.0 as f32 * scale).round() as u32) & !1).clamp(64, size.0.max(64));
                let rh = (((size.1 as f32 * scale).round() as u32) & !1).clamp(64, size.1.max(64));
                (rw, rh)
            };
            (rsz, SAMPLES, [0.0, 0.0], 0.0)
        };
        self.ensure_samples_pipelines(device, false, samples);
        if scene.has_water_draws() {
            let refl_samples = if scene.any_solid_mirror_draws() { SAMPLES } else { 1 };
            self.ensure_samples_pipelines(device, true, refl_samples);
        }
        self.targets(device, render_size, samples);

        let mut cam = *camera;
        let eye = glam::Vec3::from_slice(&cam.eye[..3]);
        let unjittered_vp = glam::Mat4::from_cols_array_2d(&cam.view_proj);
        let jittered_vp = if dlss_active_mode.is_some() {
            dlss::apply_projection_jitter(unjittered_vp, render_size, jitter_px)
        } else {
            unjittered_vp
        };
        let main_frustum = camera::Frustum::from_view_proj(unjittered_vp);
        let has_vis = scene.visible_sectors_into(eye, &mut self.vis_sectors);
        let vis_opt = has_vis.then_some(&self.vis_sectors);
        // Bitmask encoded in `cam.time[1]`:
        //   bit 0 (1): modern HDR lighting / RT pipeline active
        //   bit 1 (2): planar reflection / monitor pass (OR'd in `water.rs`)
        //   bit 2 (4): updated textures & surface detail (POM, bump, micro-grain, wetness, sparkle)
        //   bit 3 (8): modern foliage/cloth interactive snow/sand footprint deformation
        let mut mode_bits = 0u32;
        if use_hdr_pipeline {
            mode_bits |= 1;
        }
        if feat.updated_textures {
            mode_bits |= 4;
        }
        if feat.modern_foliage_cloth {
            mode_bits |= 8;
        }
        cam.time[1] = mode_bits as f32;
        cam.eye[3] = mip_bias;
        let mut underwater = false;
        cam.water_boxes = [[0.0; 4]; 4];
        cam.water_zs = [-1.0e9; 4];
        cam.water_mask_rect = [0.0; 4];
        if feat.modern_water_glass {
            let (volumes, vol_count, used_collision_fallback) = scene.nearby_water_volumes_with_mask(eye, vis_opt);
            if !used_collision_fallback {
                cam.water_mask_rect = scene.water_mask_rect();
            }
            if vol_count > 0 {
                let eye_in_water_mask = used_collision_fallback || scene.water_coverage_sdf(eye.truncate()) > 0.0;
                cam.time[2] = volumes[0].1;
                cam.time[3] = 1.0;
                for (i, &(bounds, wz)) in volumes[..vol_count].iter().enumerate() {
                    cam.water_boxes[i] = bounds;
                    cam.water_zs[i] = wz;
                    if eye_in_water_mask
                        && eye.x >= bounds[0]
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
        let unjittered_cam = CameraUniform { view_proj: unjittered_vp.to_cols_array_2d(), eye: [cam.eye[0], cam.eye[1], cam.eye[2], 0.0], ..cam };
        cam.view_proj = jittered_vp.to_cols_array_2d();
        queue.write_buffer(&self.camera.buffer, 0, bytemuck::bytes_of(&cam));
        let particle_preset = scene.particle_preset(underwater);
        let godray_preset = scene.godray_preset(underwater);
        let time = cam.time[0];
        let [r, g, b, _] = cam.background.map(f64::from);
        let clear = wgpu::Color { r, g, b, a: 1.0 };
        macro_rules! ts {
            ($idx:expr) => {
                if let Some(p) = self.profiler.as_ref() {
                    p.mark(encoder, $idx);
                }
            };
        }
        ts!(0);

        // GPU compute character skinning + adaptive PN-Triangle tessellation run first
        // so shadow, point-light shadow, reflection, and main passes all read live vertices.
        if let Some((rv, rc, bones, draws, out, tri_count, draw_count, gens)) = scene.skin_buffers() {
            self.skinner.dispatch(device, queue, encoder, rv, rc, bones, draws, out, tri_count, draw_count, gens);
        }
        if let Some((tess_in, tess_out, tri_count, buf_gens)) = scene.tess_buffers() {
            self.tessellator.dispatch(device, queue, encoder, tess_in, tess_out, tri_count, buf_gens);
        }

        // Upload compact GPU mover transforms (128 B/mover) only when any SPO moved or scene changed.
        if (scene.scene_id(), scene.mover_version()) != (self.last_mover_scene, self.last_mover_ver) {
            self.last_mover_scene = scene.scene_id();
            self.last_mover_ver = scene.mover_version();
            let mats = scene.mover_transforms();
            if !mats.is_empty() {
                let n = mats.len().min(MAX_GPU_MOVERS);
                queue.write_buffer(&self.mover_buf, 0, bytemuck::cast_slice(&mats[..n]));
            }
        }

        // Interactive snow / sand / mud deformation heightfield, non-permanent cobweb tears,
        // and bouncy spider-web trampoline radial waves
        let (web_tear_pos, web_tear_dir) = scene.web_tear_uniforms();
        let (web_wave_pos, web_wave_amp) = scene.web_wave_uniforms();
        if scene.has_deform() {
            let (center, stamps) = scene.deform_stamps(eye);
            self.deform.step(device, queue, encoder, center, scene.last_dt(), &stamps, web_tear_pos, web_tear_dir, web_wave_pos, web_wave_amp);
        } else {
            self.deform.set_inactive(queue, web_tear_pos, web_tear_dir, web_wave_pos, web_wave_amp);
        }
        let shadow_receive_idx = self.deform.current_index();
        ts!(1);

        // GPU compute atmospheric particles + sky-occluded rain streaks & ground splashes
        self.particles.step(queue, encoder, &cam, scene.last_dt(), scene.scene_id(), particle_preset);
        self.rain.prepare(device, queue, encoder, scene, &cam, scene.last_dt(), underwater);
        self.shadow.sync_receive_groups(device, &self.deform, &self.rain, scene.water_mask_view(), scene.water_mask_generation());
        ts!(2);

        let has_water = scene.has_water_draws();
        if !has_water {
            self.water.release_reflection();
        }
        if !run_ao_pass {
            self.ao.release_targets();
        }
        if !feat.modern_vfx {
            self.godrays.release_targets();
            self.flame.release_targets();
        }
        let crt_cam = if has_water { scene.active_crt_monitor_camera(eye, vis_opt) } else { None };
        let plane = if has_water { scene.reflection_plane_fast(eye, vis_opt) } else { None };
        let any_solid_mirror = has_water && scene.any_solid_mirror_draws();
        let mirrored_cam = if let Some((sec_eye, sec_target, sec_fov, sec_aspect)) = crt_cam {
            Some(water::security_monitor_camera(&unjittered_cam, sec_eye, sec_target, sec_fov, sec_aspect))
        } else {
            plane.map(|p| water::mirrored_camera(&unjittered_cam, p))
        };
        let refl_frustum = mirrored_cam.map(|mc| camera::Frustum::from_view_proj(glam::Mat4::from_cols_array_2d(&mc.view_proj)));

        // characters' + static world/foliage sun shadows first: every pass below reads the maps
        let world_focus = scene.shadow_focus(eye);
        let target_sun = scene.sun_at(world_focus);
        let dt = scene.last_dt();
        let sun_cut = self.last_sun_scene != scene.scene_id()
            || self.last_sun_focus.distance_squared(world_focus) > 18.0 * 18.0
            || dt <= 1e-5;
        self.last_sun_scene = scene.scene_id();
        self.last_sun_focus = world_focus;
        let world_sun = if sun_cut {
            self.smoothed_sun = Some(target_sun);
            target_sun
        } else {
            let cur = self.smoothed_sun.unwrap_or(target_sun);
            let d_dir = (target_sun.travel - cur.travel).length_squared();
            let d_str = (target_sun.strength - cur.strength).abs();
            if d_dir < 1e-6 && d_str < 1e-4 {
                self.smoothed_sun = Some(target_sun);
                target_sun
            } else {
                let alpha = (1.0 - (-dt.min(0.1) / 0.38).exp()).clamp(0.0, 1.0);
                let travel = cur.travel.lerp(target_sun.travel, alpha).normalize_or(target_sun.travel);
                let strength = cur.strength + (target_sun.strength - cur.strength) * alpha;
                let next = shadow::Sun { travel, strength };
                self.smoothed_sun = Some(next);
                next
            }
        };
        self.shadow.render(queue, encoder, scene, &cam, eye, world_sun, use_hdr_pipeline, vis_opt, time);
        ts!(3);
        self.lights.render(queue, encoder, scene, eye, &main_frustum, refl_frustum.as_ref(), time, dt, rt_cfg);
        ts!(4);

        if scene.has_real_water() {
            self.water.simulate(device, queue, encoder, water_input);
        }
        ts!(5);

        // what the water reflects: the level mirrored in its plane (half-res 1× non-MSAA
        // for rippled water, full-res 4× MSAA for crisp planar solid mirrors like `Flash_30`)
        match mirrored_cam {
            Some(mirrored) => {
                let refl_samples = if any_solid_mirror { SAMPLES } else { 1 };
                queue.write_buffer(&self.reflection_camera.buffer, 0, bytemuck::bytes_of(&mirrored));
                let mut crt_vis = environment::VisibleSectors::default();
                let refl_vis_opt = if let Some((sec_eye, _, _, _)) = crt_cam {
                    scene.visible_sectors_into(sec_eye, &mut crt_vis).then_some(&crt_vis)
                } else {
                    vis_opt
                };
                scene.draw_order_into(
                    glam::Vec3::from_slice(&mirrored.eye[..3]),
                    refl_vis_opt,
                    refl_frustum.as_ref(),
                    Some(mirrored.clip),
                    true,
                    true,
                    &mut self.refl_order,
                    &mut self.order_surfaces,
                    &mut self.order_others,
                    &mut self.order_under,
                    &mut self.order_rest,
                );
                let (color, resolved, depth) = self.water.reflection_target(device, render_size, any_solid_mirror);
                let store_op = if resolved.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store };
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("reflection"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color,
                        depth_slice: None,
                        resolve_target: resolved,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: store_op },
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
                draw_list(&mut pass, &self.pipelines, self.shadow.receive_group(shadow_receive_idx), scene, &self.refl_order, true, refl_samples, time);
            }
            None => self.water.no_reflection(),
        }
        ts!(6);

        scene.draw_order_into(
            eye,
            vis_opt,
            Some(&main_frustum),
            None,
            false,
            false,
            &mut self.order,
            &mut self.order_surfaces,
            &mut self.order_others,
            &mut self.order_under,
            &mut self.order_rest,
        );
        let split = self.order.iter().position(|&i| scene.draws[i].blend.is_blended()).unwrap_or(self.order.len());
        let mut has_non_glass_crystal = false;
        let mut has_glass = false;
        let mut has_post_blend_emissive = false;
        let mut has_post_blend_refract = false;
        let mut has_solid_mirror = false;
        for &i in &self.order[split..] {
            let d = &scene.draws[i];
            if d.vertices.is_empty() {
                continue;
            }
            if d.blend == Blend::Crystal {
                if scene.is_post_blend_refract_draw(i) {
                    has_post_blend_refract = true;
                } else if scene.is_post_blend_emissive_vfx_draw(i) {
                    has_post_blend_emissive = true;
                } else if scene.is_glass_draw(i) {
                    has_glass = true;
                } else {
                    has_non_glass_crystal = true;
                }
            } else if scene.is_solid_mirror_draw(i) {
                has_solid_mirror = true;
            }
        }
        let has_crystal = has_non_glass_crystal || has_glass;
        let need_scene_refract = has_crystal || has_water;
        let sun_to_light = post_overrides.sun_override.unwrap_or_else(|| {
            let dir = -world_sun.travel;
            if dir.length_squared() > 1e-4 && dir.z > 0.08 {
                dir.normalize()
            } else {
                glam::Vec3::new(0.26, 0.22, 0.94).normalize()
            }
        });
        self.shells.prepare(queue, scene, eye, sun_to_light, vis_opt, &main_frustum, self.quality.shell_layer_fraction(), rt_cfg.gi);
        self.fur.prepare(queue, scene, &self.order[..split], eye, sun_to_light, self.quality.shell_layer_fraction());
        self.scatter.prepare(queue, scene, eye, rt_cfg.gi);
        let targets = self.targets.as_ref().unwrap();
        let render_extent = wgpu::Extent3d { width: render_size.0.max(1), height: render_size.1.max(1), depth_or_array_layers: 1 };

        // opaque and cut-out geometry (+ 3D instanced shell grass/moss/velvet in the same pass);
        // the depth is kept for SSAO, SSGI, SSR, water, and depth-based effects.
        // In modern 4× MSAA mode, resolve `targets.color` into `targets.opaque_resolved` right on the
        // opaque pass end; in 1× DLSS mode, copy `color_tex -> opaque_resolved_tex` once for half-res SSGI/SSR.
        let need_opaque_resolve = run_ao_pass || need_scene_refract;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level opaque"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &targets.color,
                        depth_slice: None,
                        resolve_target: (need_opaque_resolve && samples > 1).then_some(&targets.opaque_resolved),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &targets.mat,
                        depth_slice: None,
                        resolve_target: (run_ao_pass && samples > 1).then_some(&targets.mat_resolved),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    }),
                ],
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
            draw_list(&mut pass, &self.pipelines, self.shadow.receive_group(shadow_receive_idx), scene, &self.order[..split], false, samples, time);
            self.shells.draw(&mut pass, self.shadow.receive_group(shadow_receive_idx), scene, samples, time);
            self.fur.draw(&mut pass, self.shadow.receive_group(shadow_receive_idx), scene, samples, time);
            self.scatter.draw(&mut pass, self.shadow.receive_group(shadow_receive_idx), scene, eye, vis_opt, &main_frustum, samples, self.quality.scatter_distance_scale());
        }
        if samples == 1 {
            if need_opaque_resolve {
                encoder.copy_texture_to_texture(
                    targets.color_tex.as_image_copy(),
                    targets.opaque_resolved_tex.as_image_copy(),
                    render_extent,
                );
            }
            if run_ao_pass {
                encoder.copy_texture_to_texture(
                    targets.mat_tex.as_image_copy(),
                    targets.mat_resolved_tex.as_image_copy(),
                    render_extent,
                );
            }
        }
        ts!(7);

        // screen-space ambient occlusion, contact shadows, Hybrid RT-GI, RT Shadows, and
        // glossy floor SSR / Hybrid RT Reflections over the opaque scene before crystals/blended/water.
        if run_ao_pass {
            if rt_cfg.any() {
                let mut dyn_pr = [[0.0f32; 4]; lights::MAX_DYNAMIC_LIGHTS];
                let mut dyn_ci = [[0.0f32; 4]; lights::MAX_DYNAMIC_LIGHTS];
                scene.fill_dynamic_lights(&mut dyn_pr, &mut dyn_ci);
                self.gi_dyn_buf.clear();
                for k in 0..lights::MAX_DYNAMIC_LIGHTS {
                    let rad = dyn_pr[k][3];
                    let inten = dyn_ci[k][3];
                    if rad > 0.1 && inten > 0.01 {
                        self.gi_dyn_buf.push((
                            glam::Vec3::from_slice(&dyn_pr[k][..3]),
                            glam::Vec3::from_slice(&dyn_ci[k][..3]) * inten,
                            rad,
                        ));
                    }
                }
                self.gi_flame_buf.clear();
                scene.collect_gi_flame_lights(eye, cam.time[0], &mut self.gi_flame_buf);
                let sky_zenith = [cam.background[0], cam.background[1], cam.background[2]];
                let sky_horizon = [cam.fog_color[0], cam.fog_color[1], cam.fog_color[2]];
                let shadowed_lights = self.lights.active_shadowed_lights();
                self.gi_probes.update(
                    device,
                    queue,
                    encoder,
                    &scene.gi_surfels,
                    self.lights.current_lights(scene),
                    &shadowed_lights,
                    &self.gi_dyn_buf,
                    &self.gi_flame_buf,
                    eye,
                    sun_to_light,
                    sky_zenith,
                    sky_horizon,
                    self.quality,
                    rt_cfg.gi || rt_cfg.reflections,
                );
            }
            let ssr_strength = scene.ssr_strength() * self.quality.ssr_multiplier();
            self.ao.render(
                device,
                queue,
                encoder,
                render_size,
                &cam,
                sun_to_light,
                ssr_strength,
                rt_cfg,
                self.gi_probes.sample_bind_group(),
                &targets.depth,
                &targets.color,
                &targets.opaque_resolved,
                &targets.mat_resolved,
                &self.rain,
                targets.gen,
                samples,
                need_scene_refract,
            );
            if need_scene_refract && samples == 1 {
                encoder.copy_texture_to_texture(
                    targets.color_tex.as_image_copy(),
                    targets.opaque_resolved_tex.as_image_copy(),
                    render_extent,
                );
            }
        }
        ts!(8);

        // Prepare cached water bind group once for both solid planar mirrors and regular water draws.
        if has_water {
            self.water.prepare_bind_group(device, queue, &cam, plane, render_size, &targets.depth, &targets.opaque_resolved, targets.gen, samples);
        }
        if has_solid_mirror {
            if let Some(group) = self.water.active_mirror_bind_group() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level planar mirrors"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.color,
                        depth_slice: None,
                        resolve_target: (need_scene_refract && samples > 1).then_some(&targets.opaque_resolved),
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
                pass.set_bind_group(2, group, &[]);
                pass.set_bind_group(3, &scene.lights.bind_group, &[]);
                let mut current_cull = None;
                let mut current_mat = None;
                let mut buffer = None;
                for &i in &self.order[split..] {
                    if !scene.is_solid_mirror_draw(i) {
                        continue;
                    }
                    let d = &scene.draws[i];
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    if current_cull != Some(d.cull) {
                        pass.set_pipeline(self.water.mirror_pipeline(d.cull, samples));
                        current_cull = Some(d.cull);
                    }
                    if current_mat != Some(d.material) {
                        pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                        current_mat = Some(d.material);
                    }
                    pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
                }
            }
            if need_scene_refract && samples == 1 {
                encoder.copy_texture_to_texture(
                    targets.color_tex.as_image_copy(),
                    targets.opaque_resolved_tex.as_image_copy(),
                    render_extent,
                );
            }
        }

        // Raymarch all visible 3D volumetric flames & portals ONCE into a half-resolution
        // buffer (`rgb` = additive HDR radiance, `a` = nearest front reverse-Z depth).
        // When crystals/bubbles are visible, cheaply composite the pre-rendered buffer
        // into `targets.opaque_resolved` BEFORE `crystal_pass` so crystals/bubbles refract
        // flames with chromatic dispersion; then depth-aware composite into `targets.color`
        // in `level blended` skips double-adding flames occluded behind crystals/bubbles.
        scene.visible_flames_into(eye, vis_opt, Some(&main_frustum), &mut self.flames_buf);
        scene.visible_godray_beams_into(eye, vis_opt, Some(&main_frustum), &mut self.godray_beams_buf);
        scene.visible_lens_flares_into(eye, vis_opt, Some(&main_frustum), &mut self.lens_flares_buf);
        let has_flames = if let Some((half_depth, half_depth_gen)) = self.ao.half_depth_view() {
            self.flame.render_half(
                device,
                queue,
                encoder,
                &self.camera.group,
                &cam,
                render_size,
                &targets.depth,
                half_depth,
                targets.gen,
                half_depth_gen,
                samples,
                scene.scene_id(),
                &self.flames_buf,
                &self.godray_beams_buf,
                &self.lens_flares_buf,
            )
        } else {
            self.flame.clear_active();
            false
        };
        if has_crystal && has_flames {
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
            self.flame.composite_bg(&mut pass, false, samples);
        }

        // Two-stage crystal/glass refraction:
        // 1. Gems, gold crowns, bubbles, and liquid bottles draw first; when glass
        //    windows/tubes are also visible, hardware tile-resolve updates
        //    `targets.opaque_resolved` in-place so Pass 2 refracts gems behind glass
        //    instead of overwriting them (e.g. yellow gems inside `Fact_22` tubes).
        // 2. Refractive glass windows & factory tubes draw second reading the updated backdrop.
        if has_non_glass_crystal {
            self.crystal.prepare(device, queue, &cam, render_size, &targets.opaque_resolved, targets.gen);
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
                let mut current_key = None;
                let mut current_mat = None;
                let mut buffer = None;
                for &i in &self.order[split..] {
                    let d = &scene.draws[i];
                    if d.blend != Blend::Crystal
                        || scene.is_glass_draw(i)
                        || scene.is_post_blend_emissive_vfx_draw(i)
                        || scene.is_post_blend_refract_draw(i)
                    {
                        continue;
                    }
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    let dw = scene.crystal_depth_write(i);
                    let key = (d.cull, dw);
                    if current_key != Some(key) {
                        pass.set_pipeline(self.crystal.pipeline(d.cull, dw, samples));
                        current_key = Some(key);
                    }
                    if current_mat != Some(d.material) {
                        pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                        current_mat = Some(d.material);
                    }
                    pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
                }
            }
        }
        if has_glass {
            if has_non_glass_crystal {
                // Separate resolve/copy so `targets.opaque_resolved` is never simultaneously
                // sampled (RESOURCE) and resolved into (COLOR_TARGET).
                if samples > 1 {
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
                } else {
                    encoder.copy_texture_to_texture(
                        targets.color_tex.as_image_copy(),
                        targets.opaque_resolved_tex.as_image_copy(),
                        render_extent,
                    );
                }
                if has_flames {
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
                    self.flame.composite_bg(&mut pass, true, samples);
                }
            }
            self.crystal.prepare(device, queue, &cam, render_size, &targets.opaque_resolved, targets.gen);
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
                let mut current_key = None;
                let mut current_mat = None;
                let mut buffer = None;
                for &i in &self.order[split..] {
                    let d = &scene.draws[i];
                    if d.blend != Blend::Crystal
                        || !scene.is_glass_draw(i)
                        || scene.is_post_blend_emissive_vfx_draw(i)
                        || scene.is_post_blend_refract_draw(i)
                    {
                        continue;
                    }
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    let dw = scene.crystal_depth_write(i);
                    let key = (d.cull, dw);
                    if current_key != Some(key) {
                        pass.set_pipeline(self.crystal.pipeline(d.cull, dw, samples));
                        current_key = Some(key);
                    }
                    if current_mat != Some(d.material) {
                        pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                        current_mat = Some(d.material);
                    }
                    pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
                }
            }
        }
        ts!(9);

        self.outline.prepare(device, queue, scene, time);
        if has_post_blend_emissive {
            self.crystal.prepare(device, queue, &cam, render_size, &targets.opaque_resolved, targets.gen);
        }

        // blended geometry, water, 3D volumetric flames, and post-glass emissive VFX cores over opaque;
        // depth is read-only; resolves into HDR buffer
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level blended"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color,
                    depth_slice: None,
                    resolve_target: (samples > 1).then_some(&targets.resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: if samples > 1 && !has_post_blend_refract { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &targets.depth, depth_ops: None, stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.camera.group, &[]);
            let mut current = None;
            let mut current_mat = None;
            let mut buffer = None;
            for &i in &self.order[split..] {
                let d = &scene.draws[i];
                if d.blend == Blend::Crystal || (has_solid_mirror && scene.is_solid_mirror_draw(i)) {
                    continue;
                }
                if !set_buffer(&mut pass, scene, d, &mut buffer) {
                    continue;
                }
                if d.blend == Blend::Water {
                    let Some(group) = self.water.active_bind_group() else { continue };
                    pass.set_pipeline(self.water.pipeline(d.cull, samples));
                    pass.set_bind_group(2, group, &[]);
                    current = None;
                } else {
                    let key = (d.blend, d.cull, false, samples);
                    if current != Some(key) {
                        pass.set_pipeline(&self.pipelines[&key]);
                        // group 2 is the water's after a water draw: the shadow map again
                        pass.set_bind_group(2, self.shadow.receive_group(shadow_receive_idx), &[]);
                        pass.set_bind_group(3, &scene.lights.bind_group, &[]);
                        current = Some(key);
                    }
                }
                if current_mat != Some(d.material) {
                    pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                    current_mat = Some(d.material);
                }
                pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
            }
            if has_flames {
                self.flame.composite_scene(&mut pass, has_crystal, samples);
            }
            self.flame.draw_flares(&mut pass, &self.camera.group, samples);
            self.particles.draw(&mut pass, particle_preset, samples);
            self.rain.draw(&mut pass, samples);
            if has_post_blend_emissive {
                if let Some(emissive_group) = self.crystal.active_bind_group() {
                    pass.set_bind_group(0, &self.camera.group, &[]);
                    pass.set_bind_group(2, emissive_group, &[]);
                    let mut em_cull = None;
                    let mut em_mat = None;
                    let mut em_buf = None;
                    for &i in &self.order[split..] {
                        let d = &scene.draws[i];
                        if d.blend != Blend::Crystal || !scene.is_post_blend_emissive_vfx_draw(i) {
                            continue;
                        }
                        if !set_buffer(&mut pass, scene, d, &mut em_buf) {
                            continue;
                        }
                        if em_cull != Some(d.cull) {
                            pass.set_pipeline(self.crystal.heat_haze_pipeline(d.cull, samples));
                            em_cull = Some(d.cull);
                        }
                        if em_mat != Some(d.material) {
                            pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                            em_mat = Some(d.material);
                        }
                        pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
                    }
                }
            }
            pass.set_bind_group(0, &self.camera.group, &[]);
            self.outline.draw(&mut pass, scene, samples);
        }
        // Stage 3: Post-blend depth-tested refractive VFX (shockwaves, sniper Doppler cones,
        // volumetric ghost trails, optical heat haze, 3D vortex cyclones, and soap/arcane bubbles)
        // refracting the complete Stage-2-glass + blended HDR scene (glass floors, water, fireballs,
        // smoke, and glowing plasma cores) cleanly with zero dark backdrop patches.
        if has_post_blend_refract {
            let src_tex = if samples == 1 {
                &targets.color_tex
            } else {
                targets.resolved_tex.as_ref().expect("MSAA resolved texture")
            };
            encoder.copy_texture_to_texture(
                src_tex.as_image_copy(),
                targets.opaque_resolved_tex.as_image_copy(),
                render_extent,
            );
            self.crystal.prepare(device, queue, &cam, render_size, &targets.opaque_resolved, targets.gen);
            if let Some(refract_group) = self.crystal.active_bind_group() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level post-blend refract"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.color,
                        depth_slice: None,
                        resolve_target: (samples > 1).then_some(&targets.resolved),
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: if samples > 1 { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                        },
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
                pass.set_bind_group(2, refract_group, &[]);
                let mut current_cull = None;
                let mut current_mat = None;
                let mut buffer = None;
                for &i in &self.order[split..] {
                    let d = &scene.draws[i];
                    if d.blend != Blend::Crystal || !scene.is_post_blend_refract_draw(i) {
                        continue;
                    }
                    if !set_buffer(&mut pass, scene, d, &mut buffer) {
                        continue;
                    }
                    if current_cull != Some(d.cull) {
                        pass.set_pipeline(self.crystal.heat_haze_pipeline(d.cull, samples));
                        current_cull = Some(d.cull);
                    }
                    if current_mat != Some(d.material) {
                        pass.set_bind_group(1, scene.materials[d.material].bind_group(time), &[]);
                        current_mat = Some(d.material);
                    }
                    pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
                }
            }
        }
        ts!(10);

        // Quarter-resolution volumetric god rays & biome light shafts bilaterally composited onto HDR resolved
        let targets = self.targets.as_ref().unwrap();
        if feat.modern_vfx && self.quality.godrays_enabled() {
            if let Some((half_depth, half_depth_gen)) = self.ao.half_depth_view() {
                self.godrays.render(
                    device,
                    queue,
                    encoder,
                    render_size,
                    &cam,
                    sun_to_light,
                    godray_preset,
                    &targets.depth,
                    half_depth,
                    &targets.resolved,
                    targets.gen,
                    half_depth_gen,
                    samples,
                );
            }
        } else if !self.quality.godrays_enabled() {
            self.godrays.release_targets();
        }
        ts!(11);

        // Optional NVIDIA DLSS Super Resolution / DLAA (linear HDR + jitter-free MVs -> display-res linear HDR)
        let dlss_out = if let Some(mode) = dlss_active_mode {
            self.dlss.evaluate(
                device,
                queue,
                encoder,
                &mut extra_cmds,
                mode,
                render_size,
                size,
                &targets.resolved,
                &targets.depth_tex,
                &targets.depth,
                targets.gen,
                unjittered_vp,
                jittered_vp,
                eye,
                jitter_px,
                scene.last_dt(),
            )
        } else {
            None
        };
        ts!(12);

        // HDR heat haze + optional bokeh DoF + bloom + ACES filmic tone mapping into the window target
        let (post_hdr, post_linear, post_skip_fxaa, post_gen) = match dlss_out {
            Some(view) => (view, true, true, targets.gen.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 1),
            None => (&targets.resolved, false, false, targets.gen),
        };
        scene.heat_emitters_into(eye, unjittered_vp, vis_opt, &mut self.heat_buf);
        self.post.render(
            device,
            queue,
            encoder,
            size,
            render_size,
            samples > 1,
            post_linear,
            post_skip_fxaa,
            &cam,
            &targets.depth,
            post_hdr,
            post_gen,
            target,
            use_hdr_pipeline,
            feat.modern_vfx,
            post_overrides,
            &self.heat_buf,
        );
        ts!(13);
        if let Some(p) = self.profiler.as_ref() {
            p.resolve(encoder);
        }
        extra_cmds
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
#[allow(clippy::too_many_arguments)]
fn draw_list(
    pass: &mut wgpu::RenderPass<'_>,
    pipelines: &HashMap<PipelineKey, wgpu::RenderPipeline>,
    shadow: &wgpu::BindGroup,
    scene: &LevelScene,
    order: &[usize],
    mirrored: bool,
    samples: u32,
    time: f32,
) {
    pass.set_bind_group(2, shadow, &[]);
    pass.set_bind_group(3, &scene.lights.bind_group, &[]);
    let mut current = None;
    let mut current_mat = None;
    let mut buffer = None;
    for &i in order {
        let d = &scene.draws[i];
        let mat_idx = if mirrored { d.reflection_material.unwrap_or(d.material) } else { d.material };
        if scene.is_heat_haze_material(mat_idx)
            || scene.is_vortex_tornado_material(mat_idx)
            || scene.is_shockwave_material(mat_idx)
        {
            continue;
        }
        if !set_buffer(pass, scene, d, &mut buffer) {
            continue;
        }
        let mat_blend = if mirrored && d.reflection_material.is_some() {
            scene.materials[mat_idx].blend
        } else {
            d.blend
        };
        let blend = if mat_blend == Blend::Crystal {
            if scene.is_translucent_crystal_material(mat_idx) {
                Blend::Alpha
            } else {
                Blend::Opaque
            }
        } else {
            mat_blend
        };
        let key = (blend, d.cull, mirrored, samples);
        if current != Some(key) {
            pass.set_pipeline(&pipelines[&key]);
            current = Some(key);
        }
        if current_mat != Some(mat_idx) {
            pass.set_bind_group(1, scene.materials[mat_idx].bind_group(time), &[]);
            current_mat = Some(mat_idx);
        }
        pass.draw(d.vertices.clone(), d.mover_slot..(d.mover_slot + 1));
    }
}

#[allow(clippy::too_many_arguments)]
fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Blend,
    cull: bool,
    mirrored: bool,
    samples: u32,
    cache: Option<&wgpu::PipelineCache>,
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
    let is_opaque_mrt = !mirrored && matches!(blend, Blend::Opaque | Blend::Cutout);
    let target_single = [Some(wgpu::ColorTargetState { format, blend: color_blend, write_mask: wgpu::ColorWrites::ALL })];
    let target_mrt = [
        Some(wgpu::ColorTargetState { format, blend: color_blend, write_mask: wgpu::ColorWrites::ALL }),
        Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL }),
    ];
    let entry_point = if is_opaque_mrt {
        if blend == Blend::Cutout && samples == 1 {
            "fs_opaque_cutout_1x"
        } else {
            "fs_opaque"
        }
    } else if blend == Blend::Cutout && samples == 1 {
        "fs_cutout_1x"
    } else if mirrored {
        "fs_clipped"
    } else {
        "fs_main"
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("level {blend:?}{}{}", if cull { " culled" } else { "" }, if mirrored { " mirrored" } else { "" })),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<level::GpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: level::GpuVertex::ATTRIBUTES,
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
        multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: blend == Blend::Cutout && samples > 1 },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry_point),
            compilation_options: Default::default(),
            targets: if is_opaque_mrt { &target_mrt } else { &target_single },
        }),
        multiview_mask: None,
        cache,
    })
}

/// Spawns a quiet one-time background thread at startup to pre-parse and decode
/// embedded remastered prop OBJs and MaterialCraft PBR atlases across CPU cores
/// while the user is on the Main Menu, eliminating the first-level `OnceLock`
/// loading stall when entering areas for the first time.
pub fn spawn_asset_prewarm() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("asset-prewarm".into())
        .spawn(|| {
            let t0 = std::time::Instant::now();
            std::thread::scope(|s| {
                s.spawn(|| {
                    powerup_can::prewarm();
                    rocket::prewarm();
                    factory_oil_lamp::prewarm();
                    factory_railing::prewarm();
                    temple_filigree::prewarm();
                    wicker_trellis::prewarm();
                    lockjaw_chain::prewarm();
                    teensie_cage::prewarm();
                    vfx_props::prewarm();
                });
                s.spawn(|| {
                    hoodlum_weapons::prewarm();
                    enemy_gear::prewarm();
                    enemy_gear_pack2::prewarm();
                    enemy_gear_pack3::prewarm();
                    enemy_gear_pack4::prewarm();
                    boss_props::prewarm();
                    boss_machines::prewarm();
                    boss_ordnance::prewarm();
                    industrial_props::prewarm();
                    razoff_ball::prewarm();
                    hanging_chain::prewarm();
                    knaaren_garland::prewarm();
                    knaaren_teeth_wall::prewarm();
                    knaaren_setpieces::prewarm();
                    climbable_walls_wave4::prewarm();
                    rope_cable::prewarm();
                    breakable_door::prewarm();
                    mansion_props_wave4::prewarm();
                    knaaren_eggbox::prewarm();
                    factory_props_wave5::prewarm();
                    fairy_temple_wave5::prewarm();
                    giant_veined_mushroom::prewarm();
                    world_props_wave5::prewarm();
                    action_setpieces_wave5::prewarm();
                });
                s.spawn(|| {
                    matuvu::prewarm();
                    tribelle::prewarm();
                    black_lum::prewarm();
                    bouncy_mushroom::prewarm();
                    critter_props::prewarm();
                    hero_props_wave2::prewarm();
                    hero_props_wave3::prewarm();
                });
                s.spawn(|| {
                    plum::prewarm();
                    plum_barrel::prewarm();
                    plum_machine::prewarm();
                    wooden_stake::prewarm();
                    world_gear::prewarm();
                    vortex_screw::prewarm();
                    sk8_plank::prewarm();
                    action_props::prewarm();
                    piggy_bank::prewarm();
                    gunships::prewarm();
                    hoodlum_warship::prewarm();
                    celoche_boss::prewarm();
                });
            });
            log::info!(
                "Asset pre-warm: 52 remastered prop caches ready in {} ms",
                t0.elapsed().as_millis()
            );
        });
}

#[cfg(test)]
mod tests {
    use super::{Blend, InitProgress, InitStage, LevelLoadProgress, LevelLoadStage, SAMPLES};

    #[test]
    fn init_progress_tracks_full_and_two_phase_totals() {
        assert_eq!(InitProgress::total_steps_for_samples(None), InitProgress::TOTAL_STEPS);
        assert_eq!(InitProgress::total_steps_for_samples(Some(1)), InitProgress::TWO_PHASE_TOTAL_STEPS);
        assert_eq!(InitProgress::total_steps_for_samples(Some(SAMPLES)), InitProgress::TWO_PHASE_TOTAL_STEPS);

        let p = InitProgress::new_with_total(InitProgress::TWO_PHASE_TOTAL_STEPS);
        assert_eq!(p.snapshot().done, 0);
        assert_eq!(p.snapshot().total, InitProgress::TWO_PHASE_TOTAL_STEPS);
        for _ in 0..InitProgress::TWO_PHASE_TOTAL_STEPS {
            p.advance(InitStage::WorldShaders);
        }
        assert_eq!(p.snapshot().done, InitProgress::TWO_PHASE_TOTAL_STEPS);
        assert!((p.snapshot().fraction() - 1.0).abs() < 1e-6);
        p.finish();
        assert_eq!(p.snapshot().stage, InitStage::Ready);
    }

    #[test]
    fn level_load_progress_tracks_all_stages_and_localizations() {
        let p = LevelLoadProgress::new();
        assert_eq!(p.snapshot().done, 0);
        assert_eq!(p.snapshot().total, LevelLoadProgress::TOTAL_STEPS);
        assert_eq!(p.snapshot().stage, LevelLoadStage::ReadingLevel);
        assert_eq!(p.snapshot().fraction(), 0.0);

        let stages = [
            LevelLoadStage::ReadingLevel,
            LevelLoadStage::GeometryAndTextures,
            LevelLoadStage::CharactersAndAi,
            LevelLoadStage::LoadingAudio,
            LevelLoadStage::BuildingLighting,
            LevelLoadStage::UploadingGpu,
            LevelLoadStage::Ready,
        ];
        for stage in stages {
            for lang in crate::settings::Language::ALL {
                assert!(!stage.label(lang).is_empty());
            }
        }

        p.set(3, LevelLoadStage::LoadingAudio);
        let snap = p.snapshot();
        assert_eq!(snap.done, 3);
        assert_eq!(snap.stage, LevelLoadStage::LoadingAudio);
        assert!((snap.fraction() - 0.5).abs() < 1e-6);

        p.advance(LevelLoadStage::BuildingLighting);
        assert_eq!(p.snapshot().done, 4);

        p.finish();
        let done = p.snapshot();
        assert_eq!(done.done, done.total);
        assert_eq!(done.stage, LevelLoadStage::Ready);
        assert_eq!(done.fraction(), 1.0);
    }

    #[test]
    fn blend_shader_codes_distinguish_crystal_for_planar_reflections() {
        assert_eq!(Blend::Opaque.shader_code(), 0);
        assert_eq!(Blend::Cutout.shader_code(), 0);
        assert_eq!(Blend::Additive.shader_code(), 1);
        assert_eq!(Blend::Alpha.shader_code(), 2);
        assert_eq!(Blend::Water.shader_code(), 2);
        assert_eq!(Blend::Crystal.shader_code(), 3);
        assert!(Blend::Crystal.is_blended());
    }

    #[test]
    fn all_wgsl_shaders_compile_for_vulkan_dx12_and_metal() {
        let water_1x = include_str!("water.wgsl")
            .replace("\r\n", "\n")
            .replace("texture_depth_multisampled_2d", "texture_depth_2d")
            .replace("for (var i = 1; i < 4; i++) {\n        d = min(d, textureLoad(scene_depth, cpx, i));\n    }", "");
        let ao_1x = include_str!("ao.wgsl").replace("texture_depth_multisampled_2d", "texture_depth_2d");
        let post_1x = include_str!("post.wgsl").replace("texture_depth_multisampled_2d", "texture_depth_2d");
        let flame_1x = include_str!("flame.wgsl").replace("texture_depth_multisampled_2d", "texture_depth_2d");
        let godrays_1x = include_str!("godrays.wgsl").replace("texture_depth_multisampled_2d", "texture_depth_2d");

        let shaders: [(&str, &str); 22] = [
            ("ao.wgsl", include_str!("ao.wgsl")),
            ("ao.wgsl (1x)", &ao_1x),
            ("crystal.wgsl", include_str!("crystal.wgsl")),
            ("deform.wgsl", include_str!("deform.wgsl")),
            ("flame.wgsl", include_str!("flame.wgsl")),
            ("flame.wgsl (1x)", &flame_1x),
            ("fur.wgsl", include_str!("fur.wgsl")),
            ("godrays.wgsl", include_str!("godrays.wgsl")),
            ("godrays.wgsl (1x)", &godrays_1x),
            ("level.wgsl", include_str!("level.wgsl")),
            ("motion.wgsl", include_str!("motion.wgsl")),
            ("particles.wgsl", include_str!("particles.wgsl")),
            ("post.wgsl", include_str!("post.wgsl")),
            ("post.wgsl (1x)", &post_1x),
            ("rain.wgsl", include_str!("rain.wgsl")),
            ("ripples.wgsl", include_str!("ripples.wgsl")),
            ("scatter.wgsl", include_str!("scatter.wgsl")),
            ("shadow.wgsl", include_str!("shadow.wgsl")),
            ("shells.wgsl", include_str!("shells.wgsl")),
            ("tessellate.wgsl", include_str!("tessellate.wgsl")),
            ("water.wgsl", include_str!("water.wgsl")),
            ("water.wgsl (1x)", &water_1x),
        ];

        // WebGPU 1.0 core capability set (`pack2x16float`/`unpack2x16float` are core WGSL built-ins,
        // represented in naga as `SHADER_FLOAT16_IN_FLOAT32`, requiring zero optional GPU features).
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
        );
        let spv_opts = naga::back::spv::Options::default();
        let hlsl_opts = naga::back::hlsl::Options {
            shader_model: naga::back::hlsl::ShaderModel::V5_1,
            ..Default::default()
        };
        let msl_opts = naga::back::msl::Options {
            lang_version: (2, 4),
            ..Default::default()
        };

        let mut failures = Vec::new();
        for (name, src) in shaders {
            let module = match naga::front::wgsl::parse_str(src) {
                Ok(m) => m,
                Err(e) => {
                    failures.push(format!("{name} [WGSL parse]: {}", e.emit_to_string(src)));
                    continue;
                }
            };
            let info = match validator.validate(&module) {
                Ok(i) => i,
                Err(e) => {
                    failures.push(format!("{name} [WebGPU validate]: {e:?}"));
                    continue;
                }
            };

            // 1. Vulkan SPIR-V (NVIDIA, AMD RADV/AMDVLK, Intel ANV, Mesa llvmpipe)
            match naga::back::spv::write_vec(&module, &info, &spv_opts, None) {
                Ok(words) if !words.is_empty() => {}
                Ok(_) => failures.push(format!("{name} [SPIR-V]: empty output")),
                Err(e) => failures.push(format!("{name} [SPIR-V]: {e:?}")),
            }

            // 2. DirectX 12 HLSL SM 5.1 (Windows NVIDIA, AMD, Intel, WARP)
            let mut hlsl = String::new();
            let hlsl_pipe = naga::back::hlsl::PipelineOptions::default();
            let mut hlsl_writer = naga::back::hlsl::Writer::new(&mut hlsl, &hlsl_opts, &hlsl_pipe);
            match hlsl_writer.write(&module, &info, None) {
                Ok(_) if !hlsl.is_empty() => {}
                Ok(_) => failures.push(format!("{name} [DX12 HLSL]: empty output")),
                Err(e) => failures.push(format!("{name} [DX12 HLSL]: {e:?}")),
            }

            // 3. Apple Metal MSL 2.4 (macOS Apple Silicon M1-M4 & Intel Mac)
            let mut msl = String::new();
            let mut msl_writer = naga::back::msl::Writer::new(&mut msl);
            let msl_pipe = naga::back::msl::PipelineOptions::default();
            match msl_writer.write(&module, &info, &msl_opts, &msl_pipe) {
                Ok(_) if !msl.is_empty() => {}
                Ok(_) => failures.push(format!("{name} [Metal MSL]: empty output")),
                Err(e) => failures.push(format!("{name} [Metal MSL]: {e:?}")),
            }
        }
        assert!(
            failures.is_empty(),
            "Shader portability failures across Vulkan/DX12/Metal:\n{}",
            failures.join("\n")
        );
    }
}
