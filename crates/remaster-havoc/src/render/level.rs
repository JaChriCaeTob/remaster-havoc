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
use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{transform_point, Material, StaticGeometry, Wrap, ANIMATION_TIME_UNIT};
use r3_data::level::memory::Ptr;
use r3_data::level::scene::NodeId;
use r3_data::level::{Level, TextureInfo};
use r3_sim::collide::{CollisionWorld, Surface};
use r3_sim::{ActorId, World};

use super::camera::FlyCamera;
use super::characters::{CharacterRuntime, CharacterSceneData};
use super::cloth::{self, Cloth};
use super::environment::{Environment, Fog};
use super::light_pass::SceneLights;
use super::lights::LevelLights;
use crate::modern::{BubbleLook, ClothLook, CrystalLook, FoliageLook, GlassLook, GoldLook, ModernLook, ModernMaterials, WaterLook};
use super::texture::{AlphaUse, TextureData};
use super::shadow::{self, ShadowFit};
use super::wind::WindUniform;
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
    /// Plants in the wind (see `foliage.rs`); zero for everything that stands still.
    pub wind: [f32; 4],
    /// Smooth world-space vertex normal (zero falls back to geometric face normal in shader).
    pub normal: [f32; 3],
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
    /// Layer 0 blend operation from the level file (`2` is opaque even when the
    /// texture carries an alpha mask, e.g. chrome/envmap pipes in `Tower_10`).
    pub layer0_op: u8,
    /// How layer 1 combines with layer 0.
    pub operation: u32,
    /// Additive because of the material's own settings.
    pub additive: bool,
    /// Layer 0 fades by per-vertex weights, so the material needs blending.
    pub weighted: bool,
    pub cull: bool,
    /// Texture animation of layer 0: texture slots with how long each shows
    /// (seconds). Empty when the material doesn't animate.
    pub animation: Vec<(usize, f32)>,
    /// All texture slots in the material's skin/animation list, including when
    /// `animation_locked()` is set or durations are 0 (used by `SkinMaterial` + `SkinIndex`).
    pub skin_textures: Vec<usize>,
    /// A modern look from `materials.toml`, used when modern materials are on.
    pub modern: Option<ModernLook>,
    /// Characters' shadows fall on it (everything but characters).
    pub receives_shadow: bool,
    /// The visual material it was made from, which scripts name.
    pub source: Option<Ptr>,
}

/// Layer operation of a reflection mask: the layer's alpha is how strongly
/// the surface reflects. The levels fake reflections with mirrored copies of
/// the scene built under such surfaces (lamps, windows, whole houses), and
/// the surface lets them show through by that amount.
pub const REFLECTION_MASK: u32 = 9;

impl MaterialData {
    pub fn reflective(&self) -> bool {
        self.layers.len() > 1 && self.operation == REFLECTION_MASK
    }

    pub fn water(&self) -> Option<WaterLook> {
        match self.modern {
            Some(ModernLook::Water(w)) => Some(w),
            _ => None,
        }
    }

    pub fn foliage(&self) -> Option<FoliageLook> {
        match self.modern {
            Some(ModernLook::Foliage(f)) => Some(f),
            _ => None,
        }
    }

    pub fn cloth(&self) -> Option<ClothLook> {
        match self.modern {
            Some(ModernLook::Cloth(c)) => Some(c),
            _ => None,
        }
    }

    pub fn crystal(&self) -> Option<CrystalLook> {
        match self.modern {
            Some(ModernLook::Crystal(c)) => Some(c),
            _ => None,
        }
    }

    pub fn glass(&self) -> Option<GlassLook> {
        match self.modern {
            Some(ModernLook::Glass(g)) => Some(g),
            _ => None,
        }
    }

    pub fn bubble(&self) -> Option<BubbleLook> {
        match self.modern {
            Some(ModernLook::Bubble(b)) => Some(b),
            _ => None,
        }
    }

    pub fn gold(&self) -> Option<GoldLook> {
        match self.modern {
            Some(ModernLook::Gold(g)) => Some(g),
            _ => None,
        }
    }

    /// Whether other things can be fixed to a surface with this material
    /// (cloth, water, crystal, glass, bubble, gold, glows and fading cards can't hold anything).
    fn solid(&self) -> bool {
        self.cloth().is_none()
            && self.water().is_none()
            && self.crystal().is_none()
            && self.glass().is_none()
            && self.bubble().is_none()
            && self.gold().is_none()
            && !self.reflective()
            && !self.additive
            && !self.weighted
    }
}

/// The shadow of this frame's characters: the fitted map and the draws that
/// cast into it.
pub struct ShadowView {
    pub fit: ShadowFit,
    /// Indices into `LevelScene::draws`.
    pub casters: Vec<usize>,
}

/// Characters farther than this (game units) from the eye cast no shadows.
const SHADOW_RANGE: f32 = 90.0;

/// A piece of cloth in the level: which vertices of the scene's vertex
/// buffer it moves.
pub struct ClothPiece {
    pub cloth: Cloth,
    pub vertices: Range<u32>,
}

/// A static circular boiling cauldron liquid mesh (e.g. Bégoniax's potion in
/// `Swamp_60`) whose 3D vertex geometry undulates and bubbles in place while
/// keeping its rim sealed to the cauldron pot.
pub struct BoilingSurfaceData {
    pub vertices: Range<u32>,
    pub node: NodeId,
    pub center_xy: [f32; 2],
    pub radius: f32,
}

pub struct DrawData {
    pub vertices: Range<u32>,
    /// The scene node of the static object it belongs to.
    pub node: NodeId,
    /// Owning `NodeKind::Sector` ancestor for graphic-sector visibility culling.
    pub sector: Option<NodeId>,
    pub material: usize,
    pub center: [f32; 3],
    /// Bounding box.
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    /// For reflective floors and water: their plane (normal pointing up,
    /// distance from the origin).
    pub plane: Option<([f32; 3], f32)>,
    /// True when the IPO (or an ancestor super-object) starts with the
    /// `INVISIBLE` flag (`flags & 0x02 != 0`), such as mirror planes and
    /// cutscene reference triangles.
    pub initially_hidden: bool,
    /// True when the IPO super-object clears backface culling bit 10 (`draw_flags & 0x400 != 0`).
    pub double_sided: bool,
    /// True when this static draw is a torch/brazier flame replaced by 3D volumetric flames in modern mode.
    pub is_flame: bool,
}

/// A static IPO with `mesh.look_at != 0` whose quad must face the camera each frame.
pub struct StaticBillboard {
    pub local_vertices: Vec<Vertex>,
    pub transform: Mat4,
    pub look_at: u32,
    pub material: usize,
    pub sector: Option<NodeId>,
    pub is_flame: bool,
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
    /// Triangles of plants that move in the wind.
    pub plant_triangles: usize,
    /// Flags, banners, tents and curtains that the wind moves.
    pub cloths: Vec<ClothPiece>,
    /// Texture names that couldn't be found or read.
    pub missing: Vec<String>,
    /// Fog and background colour by sector.
    pub environment: Environment,
    /// What the playing camera can't go through.
    pub camera_collision: CollisionWorld,
    /// Texture slots by archive path.
    texture_slots: HashMap<String, usize>,
    /// Characters, posed each frame.
    pub characters: CharacterSceneData,
    /// The point lights of the sectors (see `lights.rs`).
    pub lights: LevelLights,
    /// The characters' minds and what they do (`r3-sim`).
    pub world: Option<World>,
    /// The materials the scripts' effects can draw with, by their visual
    /// material.
    pub effect_materials: HashMap<Ptr, usize>,
    /// Synthetic iridescent refractive bubble material for Hoodsorcerer
    /// protection domes, cast orbs, and conduits (`LaunchAGO(2021)`).
    pub sorcerer_shield_material: usize,
    /// Volumetric 3D torch/brazier flames extracted from level fire IPOs.
    pub flames: Vec<super::flame::FlameInstance>,
    /// Static `look_at != 0` billboard IPOs oriented toward the camera per frame.
    pub static_billboards: Vec<StaticBillboard>,
    /// Static boiling cauldron potion surfaces animated directly in 3D geometry.
    pub boiling_surfaces: Vec<BoilingSurfaceData>,
}

/// At most this many texture layers are drawn per material.
const MAX_LAYERS: usize = 2;

/// Slot of the plain white texture (materials without textures).
const WHITE: usize = 0;

impl LevelSceneData {
    pub fn build(level: &Level, geo: &StaticGeometry, modern: &ModernMaterials, resolve: &mut dyn FnMut(&str) -> TextureLookup) -> LevelSceneData {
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
            plant_triangles: 0,
            cloths: Vec::new(),
            missing: Vec::new(),
            environment: Environment::default(),
            camera_collision: CollisionWorld::default(),
            texture_slots: HashMap::new(),
            characters: CharacterSceneData::default(),
            lights: LevelLights::default(),
            world: None,
            effect_materials: HashMap::new(),
            sorcerer_shield_material: 0,
            flames: Vec::new(),
            static_billboards: Vec::new(),
            boiling_surfaces: Vec::new(),
        };
        let mut texture_slots = std::mem::take(&mut out.texture_slots);
        let mut material_slots: HashMap<Option<Ptr>, usize> = HashMap::new();
        // per draw: a mirrored copy (reflection built into the level)
        let mut mirrored: Vec<bool> = Vec::new();

        for inst in &geo.instances {
            let mesh = &geo.meshes[&inst.mesh];
            let initially_hidden = node_or_ancestor_hidden(&level.scene, inst.node);
            let sector = owning_sector(&level.scene, inst.node);
            let double_sided = node_disables_cull(&level.scene, inst.node);
            for part in &mesh.parts {
                let material = part.material.and_then(|p| geo.materials.get(&p));
                let index = *material_slots.entry(part.material).or_insert_with(|| {
                    let mut data = out.material(level, material, Some(mesh), &mut texture_slots, resolve);
                    data.modern = out.resolve_modern_look(&data, modern);
                    out.materials.push(data);
                    out.materials.len() - 1
                });
                let diffuse = material.map_or([1.0; 4], |m| m.diffuse);
                let layers: Vec<_> = material.map(|m| m.layers.iter().take(MAX_LAYERS).collect()).unwrap_or_default();
                let start = out.vertices.len() as u32;
                let mut center = Vec3::ZERO;
                // plants move in the wind; mirrored copies (reflections built into
                // the level, flipped in Z) stay still, as they'd bend the wrong way
                let flipped = mirrors_z(&inst.transform);
                let moves = out.materials[index].foliage().is_some() && !flipped;
                let inst_mat = Mat4::from_cols_array_2d(&inst.transform);
                let mirror_winding = inst_mat.determinant() < 0.0;
                let corner_order = if mirror_winding { [0usize, 2, 1] } else { [0, 1, 2] };
                let normal_mat = glam::Mat3::from_mat4(inst_mat).inverse().transpose();
                for (t, tri) in part.triangles.iter().enumerate() {
                    for corner in corner_order {
                        let vi = tri[corner] as usize;
                        let position = transform_point(&inst.transform, mesh.vertices[vi]);
                        center += Vec3::from(position);
                        let normal = mesh
                            .normals
                            .get(vi)
                            .map(|&n| {
                                let wn = normal_mat * Vec3::from(n);
                                if wn.length_squared() > 1e-8 { wn.normalize().into() } else { [0.0; 3] }
                            })
                            .unwrap_or([0.0; 3]);
                        // Preserve Rayman 3's baked overbright vertex lighting (values > 1.0)
                        // with a gentle shoulder so lit pools retain their depth and contrast.
                        let light = inst.colors.as_ref().map_or([1.0; 4], |c| {
                            let soft = |x: f32| {
                                if x <= 0.0 {
                                    0.0
                                } else if x <= 1.0 {
                                    x
                                } else {
                                    let over = x - 1.0;
                                    1.0 + (over / (1.0 + over)) * 0.45
                                }
                            };
                            let c = c[vi];
                            [soft(c[0]), soft(c[1]), soft(c[2]), c[3].clamp(0.0, 1.0)]
                        });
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
                        out.vertices.push(Vertex { position, color, uv0: uv[0], uv1: uv[1], weights, wind: [0.0; 4], normal });
                    }
                }
                if moves {
                    out.plant_triangles += part.triangles.len();
                    let corners: Vec<(u16, Vec3)> =
                        part.triangles.iter().flatten().zip(&out.vertices[start as usize..]).map(|(&vi, v)| (vi, Vec3::from(v.position))).collect();
                    let hanging = out.materials[index].foliage().is_some_and(|f| f.hanging);
                    for (v, w) in out.vertices[start as usize..].iter_mut().zip(super::foliage::wind_data(&corners, hanging)) {
                        v.wind = w;
                    }
                }
                let end = out.vertices.len() as u32;
                if end > start {
                    let positions: Vec<Vec3> = out.vertices[start as usize..].iter().map(|v| Vec3::from(v.position)).collect();
                    let (lo, hi) = positions.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
                    let box_w = (hi.x - lo.x).max(hi.y - lo.y);
                    let box_h = hi.z - lo.z;
                    let layer0_path = out.textures[out.materials[index].layers[0].texture].path.as_str();
                    let flame_pal = super::flame::flame_palette(layer0_path);
                    let is_torch_flame = !initially_hidden && !flipped && flame_pal.is_some() && box_w < 6.0 && box_h > 0.12 && box_h < 8.0;
                    if let (true, Some(palette)) = (is_torch_flame, flame_pal) {
                        let c = (lo + hi) * 0.5;
                        let half_height = (box_h * 0.56).max(0.45);
                        let radius = (box_w * 0.48).clamp(half_height * 0.44, half_height * 0.85);
                        let seed = (c.x * 1.37 + c.y * 2.13 + c.z * 0.79).sin() * 100.0;
                        out.flames.push(super::flame::FlameInstance {
                            center: c,
                            radius,
                            half_height,
                            palette,
                            seed,
                            sector,
                        });
                    }
                    if mesh.look_at != 0 && !initially_hidden && !flipped {
                        // Keep local-space vertices so we can billboard around the IPO origin each frame.
                        let inv = inst_mat.inverse();
                        let local_vertices: Vec<Vertex> = out.vertices[start as usize..]
                            .iter()
                            .map(|v| {
                                let lp = inv.transform_point3(Vec3::from(v.position));
                                Vertex { position: lp.into(), normal: [0.0; 3], ..*v }
                            })
                            .collect();
                        out.vertices.truncate(start as usize);
                        out.static_billboards.push(StaticBillboard {
                            local_vertices,
                            transform: inst_mat,
                            look_at: mesh.look_at,
                            material: index,
                            sector,
                            is_flame: is_torch_flame,
                        });
                        continue;
                    }
                    out.triangles += part.triangles.len();
                    let m = &out.materials[index];
                    let plane = if m.reflective() || m.water().is_some() {
                        horizontal_plane(&positions).or_else(|| {
                            m.water().filter(|w| w.portal).and_then(|_| {
                                let normals: Vec<Vec3> = out.vertices[start as usize..end as usize]
                                    .iter()
                                    .map(|v| Vec3::from(v.normal))
                                    .collect();
                                vertical_plane(&positions, &normals)
                            })
                        })
                    } else {
                        None
                    };
                    let is_cauldron_potion = !initially_hidden
                        && !flipped
                        && (end - start) >= 60
                        && layer0_path.starts_with("sfx/smoke00")
                        && layer0_path.ends_with("txy.gf")
                        && {
                            let dx = hi.x - lo.x;
                            let dy = hi.y - lo.y;
                            let dz = hi.z - lo.z;
                            dx > 3.0 && dy > 3.0 && dx < 16.0 && dy < 16.0 && dz < 3.0 && (dx / dy) > 0.75 && (dx / dy) < 1.35
                        };
                    if is_cauldron_potion {
                        let center_xy = [(lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5];
                        let radius = ((hi.x - lo.x).max(hi.y - lo.y) * 0.5).max(1.0);
                        out.boiling_surfaces.push(BoilingSurfaceData {
                            vertices: start..end,
                            node: inst.node,
                            center_xy,
                            radius,
                        });
                    }
                    mirrored.push(flipped);
                    out.draws.push(DrawData {
                        vertices: start..end,
                        node: inst.node,
                        sector,
                        material: index,
                        center: (center / (end - start) as f32).into(),
                        lo: lo.into(),
                        hi: hi.into(),
                        plane: plane.map(|(n, d)| (n.into(), d)),
                        initially_hidden,
                        double_sided,
                        is_flame: is_torch_flame,
                    });
                }
            }
        }
        out.texture_slots = texture_slots;
        out.sorcerer_shield_material = out.materials.len();
        out.materials.push(MaterialData {
            layers: vec![LayerData { texture: WHITE, wrap: repeat(), scroll: [0.0; 2] }],
            layer0_op: 2,
            operation: 0,
            additive: false,
            weighted: false,
            cull: true,
            animation: Vec::new(),
            skin_textures: Vec::new(),
            modern: Some(ModernLook::Bubble(crate::modern::BubbleLook {
                ior: 1.36,
                iridescence: 1.65,
                dispersion: 0.88,
                specular: 1.85,
                arcane: true,
            })),
            receives_shadow: false,
            source: None,
        });
        out.recess_coplanar_riverbeds();
        out.build_cloth(&mirrored);
        out.camera_collision = out.solid_surfaces();
        out
    }

    /// Some levels (such as `intro_10`'s twilight pond) author an opaque
    /// riverbed and a water shimmer layer on identical coplanar triangles.
    /// With modern water the shimmer becomes a translucent depth-reading
    /// surface, which would Z-fight with the riverbed at zero depth; recessing
    /// the coplanar riverbed below the water plane removes the Z-fighting and
    /// gives real shallow-to-deep water depth inside the basin.
    fn recess_coplanar_riverbeds(&mut self) {
        const RECESS: f32 = 1.4;
        let water_boxes: Vec<(usize, [f32; 3], [f32; 3])> = self
            .draws
            .iter()
            .filter(|d| self.materials[d.material].water().is_some())
            .map(|d| (d.vertices.len(), d.lo, d.hi))
            .collect();
        if water_boxes.is_empty() {
            return;
        }
        for d in &mut self.draws {
            let m = &self.materials[d.material];
            if m.water().is_some() || m.additive || m.weighted {
                continue;
            }
            let len = d.vertices.len();
            let coplanar = water_boxes.iter().any(|&(wlen, wlo, whi)| {
                wlen == len
                    && (0..3).all(|k| (d.lo[k] - wlo[k]).abs() < 0.05 && (d.hi[k] - whi[k]).abs() < 0.05)
            });
            if coplanar {
                for v in &mut self.vertices[d.vertices.start as usize..d.vertices.end as usize] {
                    v.position[2] -= RECESS;
                }
                d.center[2] -= RECESS;
                d.lo[2] -= RECESS;
                d.hi[2] -= RECESS;
            }
        }
    }

    /// Rebuilds the playing camera's collision world once `self.world` is
    /// attached so script-moved SPOs (e.g. moving carts, lifts, doors, and
    /// rotating switches like `flash_10`'s curved-punch gondola) are excluded
    /// instead of leaving stale ghost walls at their rest positions.
    pub fn rebuild_camera_collision(&mut self) {
        self.camera_collision = self.solid_surfaces();
    }

    /// The level's solid surfaces as they are drawn, for keeping the playing
    /// camera out of walls: the game's collision meshes are coarser than
    /// what you see. Plants, glass, glows, water, and script-moved SPOs let
    /// the camera through; cut-out rock and fences don't.
    fn solid_surfaces(&self) -> CollisionWorld {
        let mut world = CollisionWorld::default();
        for d in &self.draws {
            if d.initially_hidden {
                continue;
            }
            if self.world.as_ref().is_some_and(|w| w.spo_for_node(d.node).is_some()) {
                continue;
            }
            let m = &self.materials[d.material];
            let texture = &self.textures[m.layers[0].texture];
            let see_through = m.additive
                || m.weighted
                || m.reflective()
                || m.water().is_some()
                || m.foliage().is_some()
                || m.glass().is_some()
                || m.crystal().is_some()
                || m.bubble().is_some()
                || m.gold().is_some()
                || m.modern.is_some_and(|l| matches!(l, ModernLook::Cloth(_)))
                || texture.light
                || (texture.transparent && texture.data.alpha == AlphaUse::Blend);
            if see_through {
                continue;
            }
            let corners = &self.vertices[d.vertices.start as usize..d.vertices.end as usize];
            for t in corners.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|v| Vec3::from(v.position));
                let normal = (b - a).cross(c - a).normalize_or_zero();
                if normal != Vec3::ZERO {
                    world.add(Surface { a, b, c, normal, flags: 0, ai_type: 0, spo: None });
                }
            }
        }
        world
    }

    /// Makes cloth of the parts that are cloth (`kind = "cloth"`): they are
    /// fixed where they touch the rest of the level, see `cloth.rs`.
    fn build_cloth(&mut self, mirrored: &[bool]) {
        let mut made = 0;
        let mut still = 0;
        for draw in 0..self.draws.len() {
            let Some(look) = self.materials[self.draws[draw].material].cloth() else { continue };
            if mirrored[draw] {
                continue;
            }
            let range = self.draws[draw].vertices.clone();
            let corners: Vec<Vec3> = self.vertices[range.start as usize..range.end as usize].iter().map(|v| Vec3::from(v.position)).collect();
            // what it can be fixed to: the solid triangles around it
            let (lo, hi) = (Vec3::from(self.draws[draw].lo) - Vec3::splat(look.reach + 0.1), Vec3::from(self.draws[draw].hi) + Vec3::splat(look.reach + 0.1));
            let mut obstacles: Vec<[Vec3; 3]> = Vec::new();
            for (i, d) in self.draws.iter().enumerate() {
                if i == draw || !self.materials[d.material].solid() || Vec3::from(d.lo).cmpgt(hi).any() || Vec3::from(d.hi).cmplt(lo).any() {
                    continue;
                }
                for tri in self.vertices[d.vertices.start as usize..d.vertices.end as usize].chunks_exact(3) {
                    obstacles.push([tri[0], tri[1], tri[2]].map(|v| Vec3::from(v.position)));
                }
            }
            match Cloth::new(&corners, look, &obstacles) {
                Ok(cloth) => {
                    let (lo, hi) = cloth.reach_bounds();
                    let d = &mut self.draws[draw];
                    d.lo = lo.into();
                    d.hi = hi.into();
                    let c = cloth.centre();
                    log::debug!("cloth at {:.1}, {:.1}, {:.1}: {} points, {} held", c.x, c.y, c.z, cloth.particles(), cloth.pins());
                    self.cloths.push(ClothPiece { cloth, vertices: range });
                    made += 1;
                }
                Err(_) => still += 1,
            }
        }
        if made + still > 0 {
            log::info!("cloth: {made} pieces move, {still} stay still (nothing holds them)");
        }
    }

    /// Looks up the modern surface material for `data`, tagging vertical magic
    /// mirrors (`mar_eau2.gf` paired with `mar_eau3_reflect1.gf`) as `portal`.
    fn resolve_modern_look(&self, data: &MaterialData, modern: &ModernMaterials) -> Option<ModernLook> {
        let mut look = data.layers.iter().find_map(|l| modern.get(&self.textures[l.texture].path))?;
        if let ModernLook::Water(ref mut w) = look {
            if data.layers.iter().any(|l| self.textures[l.texture].path.contains("mar_eau3_reflect")) {
                w.portal = true;
            }
        }
        Some(look)
    }

    /// Adds a material of a character mesh, or of an effect (no mesh);
    /// returns its index.
    pub fn add_material(
        &mut self,
        level: &Level,
        material: Option<&Material>,
        mesh: Option<&r3_data::level::geometry::Mesh>,
        modern: &ModernMaterials,
        resolve: &mut dyn FnMut(&str) -> TextureLookup,
    ) -> usize {
        let mut slots = std::mem::take(&mut self.texture_slots);
        let mut data = self.material(level, material, mesh, &mut slots, resolve);
        self.texture_slots = slots;
        data.modern = self.resolve_modern_look(&data, modern);
        // characters don't shadow themselves (the map has no normals to bias by)
        data.receives_shadow = false;
        self.materials.push(data);
        self.materials.len() - 1
    }

    fn material(
        &mut self,
        level: &Level,
        material: Option<&Material>,
        mesh: Option<&r3_data::level::geometry::Mesh>,
        slots: &mut HashMap<String, usize>,
        resolve: &mut dyn FnMut(&str) -> TextureLookup,
    ) -> MaterialData {
        let Some(m) = material else {
            return MaterialData {
                layers: vec![LayerData { texture: WHITE, wrap: repeat(), scroll: [0.0; 2] }],
                layer0_op: 2,
                operation: 0,
                additive: false,
                weighted: false,
                cull: false,
                animation: Vec::new(),
                skin_textures: Vec::new(),
                modern: None,
                receives_shadow: true,
                source: None,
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
        let layer0_op = first.map_or(2, |l| l.operation);
        let additive = first.is_some_and(|l| l.operation == 1)
            || m.layers.iter().any(|l| l.properties & 0x20 != 0 && (l.properties as u32) & 0x8000_0000 == 0);
        // Only treat per-vertex layer-0 weights as alpha-blended when they
        // contain actual fractional fade values; binary `{0.0, 1.0}` weight
        // arrays (e.g. `Knaar_10`'s `dead_background.gf` cactus ring) must stay
        // in their opaque/cutout depth pass so closer mist draws in front.
        let weighted = first.zip(mesh).is_some_and(|(l, mesh)| {
            mesh.blend_weights
                .get(l.blend_index as usize)
                .and_then(|w| w.as_ref())
                .is_some_and(|ws| ws.iter().any(|&w| w > 0.01 && w < 0.99))
        });
        let mut skin_textures = Vec::with_capacity(m.animation.len());
        let mut animation = Vec::new();
        for &(texture, duration) in &m.animation {
            let slot = match texture.map(|t| TextureInfo::read(&level.memory, t)) {
                Some(Ok(info)) if !info.name.is_empty() => self.texture(&info, slots, resolve),
                _ => WHITE,
            };
            skin_textures.push(slot);
            if !m.animation_locked() {
                animation.push((slot, duration * ANIMATION_TIME_UNIT));
            }
        }
        // a frame shown for no time would never end the cycle
        if animation.iter().map(|a| a.1).sum::<f32>() <= 0.0 {
            animation.clear();
        }
        // `Rayman3.exe` (`0x47fe48` / `0x47eb24`): blended operations `{0, 1, 3, 5}`
        // unconditionally disable backface culling (`D3DCULL_NONE`). Also keep
        // single-sided portal frame meshes (`knagrott/kna_door*`) double-sided so
        // walking through archways doesn't expose missing back faces.
        let blended_op = first.is_some_and(|l| matches!(l.operation, 0 | 1 | 3 | 5));
        let double_sided_portal = layers.iter().any(|l| self.textures[l.texture].path.contains("kna_door"));
        MaterialData {
            modern: None,
            receives_shadow: true,
            source: Some(m.at),
            animation,
            skin_textures,
            layer0_op,
            operation: m.layers.get(1).map_or(0, |l| l.operation as u32),
            layers,
            additive,
            weighted,
            cull: m.culls_back_faces() && !blended_op && !additive && !double_sided_portal,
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

/// Whether a placement flips the Z axis (reflections built into levels).
fn mirrors_z(m: &r3_data::level::geometry::Mat4) -> bool {
    let c = |i: usize| Vec3::new(m[i][0], m[i][1], m[i][2]);
    c(0).cross(c(1)).dot(c(2)) < 0.0
}

fn node_or_ancestor_hidden(scene: &r3_data::level::scene::Scene, mut id: NodeId) -> bool {
    for _ in 0..64 {
        if scene.nodes[id].is_hidden() {
            return true;
        }
        match scene.nodes[id].parent {
            Some(p) => id = p,
            None => break,
        }
    }
    false
}

/// Nearest `NodeKind::Sector` ancestor of `id` (used for `Sector::graphic_sectors` visibility culling).
fn owning_sector(scene: &r3_data::level::scene::Scene, mut id: NodeId) -> Option<NodeId> {
    for _ in 0..64 {
        if scene.nodes[id].kind == r3_data::level::scene::NodeKind::Sector {
            return Some(id);
        }
        match scene.nodes[id].parent {
            Some(p) => id = p,
            None => break,
        }
    }
    None
}

/// Matches `Rayman3.exe` (`0x494fe3`): `effective_flags = material.flags & raw_draw_flags`.
/// `Node::draw_flags` stores `!raw_draw_flags` (sentinel `!0` on synthetic roots), so
/// bit 10 (`0x400`) set in `node.draw_flags` means the super-object disabled backface culling.
fn node_disables_cull(scene: &r3_data::level::scene::Scene, mut id: NodeId) -> bool {
    for _ in 0..64 {
        let n = &scene.nodes[id];
        if n.draw_flags != !0 && (n.draw_flags & (1 << 10)) != 0 {
            return true;
        }
        match n.parent {
            Some(p) => id = p,
            None => break,
        }
    }
    false
}

fn repeat() -> Wrap {
    Wrap { repeat_u: true, repeat_v: true, mirror_u: false, mirror_v: false }
}

/// The plane of a triangle list (three vertices per triangle) when it is flat
/// and faces up or down, as reflective floors and water do. The normal points
/// up.
fn horizontal_plane(positions: &[Vec3]) -> Option<(Vec3, f32)> {
    let area: Vec3 = positions.chunks_exact(3).map(|t| (t[1] - t[0]).cross(t[2] - t[0])).sum();
    let mut n = area.try_normalize()?;
    if n.z < 0.0 {
        n = -n;
    }
    if n.z < 0.7 {
        return None;
    }
    let (lo, hi) = positions.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let d = positions.iter().map(|&p| n.dot(p)).sum::<f32>() / positions.len() as f32;
    // flat: no vertex further from the plane than 2% of the surface's size
    let flat = positions.iter().all(|&p| (n.dot(p) - d).abs() <= 0.02 * (hi - lo).length());
    flat.then_some((n, d))
}

/// The plane of a flat vertical mirror/portal mesh (`Swamp_60` Bégoniax's magic
/// mirror), aligned with its authored vertex normals so `n` faces into the room.
fn vertical_plane(positions: &[Vec3], normals: &[Vec3]) -> Option<(Vec3, f32)> {
    let area: Vec3 = positions.chunks_exact(3).map(|t| (t[1] - t[0]).cross(t[2] - t[0])).sum();
    let mut n = area.try_normalize()?;
    if n.z.abs() >= 0.35 {
        return None;
    }
    let avg_vn: Vec3 = normals.iter().copied().sum();
    if avg_vn.length_squared() > 1e-6 && n.dot(avg_vn) < 0.0 {
        n = -n;
    }
    let (lo, hi) = positions.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let d = positions.iter().map(|&p| n.dot(p)).sum::<f32>() / positions.len() as f32;
    let flat = positions.iter().all(|&p| (n.dot(p) - d).abs() <= 0.02 * (hi - lo).length());
    flat.then_some((n, d))
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MaterialUniform {
    scroll: [f32; 4],
    params: [u32; 4],
    /// Modern water: rgb colour, a clarity (units)
    water: [f32; 4],
    /// Modern water: x wave strength
    water2: [f32; 4],
    /// Plants: x how far they bend, y how much the leaves shake; zero when
    /// the material doesn't move
    wind: [f32; 4],
    /// xy: where a script put layer 0's texture (`FixeDecalageTexture`), in
    /// texture widths, V already turned the way the rows are
    offset: [f32; 4],
}

pub struct GpuMaterial {
    /// One per texture animation frame (just one without animation).
    bind_groups: Vec<wgpu::BindGroup>,
    /// When each animation frame ends, in seconds into the cycle.
    frame_ends: Vec<f32>,
    /// One per skin texture entry (`SkinMaterial` + `SkinIndex`).
    skin_groups: Vec<wgpu::BindGroup>,
    /// Active 0-based skin index when selected by script, overriding `animation`.
    active_skin: Option<usize>,
    blend: Blend,
}

impl GpuMaterial {
    /// The bind group for the active skin or animation frame shown `time` seconds in.
    pub fn bind_group(&self, time: f32) -> &wgpu::BindGroup {
        if let Some(idx) = self.active_skin {
            if let Some(g) = self.skin_groups.get(idx).or_else(|| self.skin_groups.last()) {
                return g;
            }
        }
        &self.bind_groups[animation_frame(&self.frame_ends, time)]
    }
}

/// Which animation frame shows `time` seconds in, given when each frame ends
/// in the looping cycle.
fn animation_frame(frame_ends: &[f32], time: f32) -> usize {
    let cycle = frame_ends.last().copied().unwrap_or(0.0);
    if frame_ends.len() < 2 || cycle <= 0.0 {
        return 0;
    }
    let t = time.rem_euclid(cycle);
    frame_ends.partition_point(|&end| end <= t).min(frame_ends.len() - 1)
}

pub struct GpuDraw {
    pub vertices: Range<u32>,
    pub material: usize,
    pub blend: Blend,
    pub cull: bool,
    /// In the per-frame buffer (posed characters) instead of the level's.
    pub dynamic: bool,
    /// Owning static sector (for `Sector::graphic_sectors` visibility culling).
    pub sector: Option<NodeId>,
    pub center: Vec3,
    /// Bounding box (characters: just their centre).
    pub lo: Vec3,
    pub hi: Vec3,
    plane: Option<(Vec3, f32)>,
}

impl GpuDraw {
    /// Whether this draw lies under a reflective surface, seen from `eye`:
    /// within its footprint and wholly on the far side of its plane.
    /// When `eye` is below the surface (`eye_side < 0`), only treat objects above
    /// it as behind the water if `eye` is actually inside the surface's XY
    /// footprint (underwater), never when viewing an upper terrace from a lower area.
    fn behind(&self, surface: &GpuDraw, eye: Vec3) -> bool {
        let Some((n, d)) = surface.plane else { return false };
        // the plane faces up or down, so the footprint is the XY extent
        let overlaps = self.lo.x < surface.hi.x && self.hi.x > surface.lo.x && self.lo.y < surface.hi.y && self.hi.y > surface.lo.y;
        if !overlaps {
            return false;
        }
        let eye_side = n.dot(eye) - d;
        if eye_side < 0.0 {
            let eye_under_surface = eye.x >= surface.lo.x && eye.x <= surface.hi.x && eye.y >= surface.lo.y && eye.y <= surface.hi.y;
            if !eye_under_surface {
                return false;
            }
        }
        let mut corners = (0..8).map(|k| Vec3::select(glam::BVec3::new(k & 1 != 0, k & 2 != 0, k & 4 != 0), self.hi, self.lo));
        corners.all(|c| (n.dot(c) - d) * eye_side < 0.0)
    }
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
    /// Where scripts put each material's texture (`FixeDecalageTexture`).
    offsets: Vec<[f32; 2]>,
    /// Active 0-based skin index per material (`SkinMaterial` + `SkinIndex`).
    skins: Vec<Option<usize>>,
    /// Whether scrolling is enabled per material (`ScrollingOnOff`).
    scroll_on: Vec<bool>,
    /// The materials made from each visual material.
    by_source: HashMap<Ptr, Vec<usize>>,
    /// Modern looks from `materials.toml` are drawn.
    modern: bool,
    /// Cloth in the wind, with the vertices it moves.
    cloths: Vec<ClothRuntime>,
    /// Boiling cauldron liquid meshes whose 3D geometry animates each frame.
    boiling: Vec<BoilingRuntime>,
    /// Objects of the level that scripts move.
    movers: Vec<Mover>,
    /// Posed characters, rebuilt every frame.
    pub dynamic_buffer: Option<wgpu::Buffer>,
    /// What the characters near the eye shadow this frame.
    pub shadow: Option<ShadowView>,
    /// Characters cast shadows (a setting).
    shadows_on: bool,
    characters: Vec<CharacterRuntime>,
    /// The simulation of the characters, if the level's scripts could be read.
    world: Option<World>,
    /// The actor of each character in `characters`.
    actor_of: Vec<Option<ActorId>>,
    /// The characters the level places: after them come the copies the
    /// simulation makes during play, one for each actor it adds.
    level_characters: usize,
    /// How many actors the simulation starts with.
    level_actors: usize,
    /// Time not yet simulated, seconds.
    sim_time: f32,
    /// Visual clock for procedural mover animations (e.g. flapping ambient birds).
    elapsed: f32,
    /// The characters follow their scripts (a setting).
    ai_on: bool,
    /// `draws` holds the level's draws first, then this frame's characters.
    static_draws: usize,
    /// The level's point lights.
    pub lights: SceneLights,
}

/// An object of the level that scripts move: its vertices as the level has
/// them, from which they are placed again whenever it changes.
struct Mover {
    spo: usize,
    /// Which version of the object was last drawn.
    seen: u32,
    /// True when any part is an ambient V-shaped bird flock that flaps its wings.
    has_birds: bool,
    parts: Vec<MoverPart>,
}

struct MoverPart {
    /// Index in the level's draws.
    draw: usize,
    vertices: Range<u32>,
    rest: Vec<Vertex>,
    lo: Vec3,
    hi: Vec3,
    /// True when textured with ambient birds (`mar_birds*.gf`) for procedural wing flapping.
    is_bird: bool,
}

impl Mover {
    /// Places the object's vertices (and its draws' bounds) where its place
    /// and visibility say, and writes them to the buffer. Hidden objects are
    /// squeezed to a point, which nothing draws.
    fn place(&mut self, queue: &wgpu::Queue, buffer: &wgpu::Buffer, draws: &mut [GpuDraw], delta: Mat4, visible: bool, bird_time: Option<f32>) {
        for part in &self.parts {
            let mut moved = moved_vertices(&part.rest, delta, visible);
            if visible && part.is_bird {
                if let Some(time) = bird_time {
                    flap_bird_vertices(&mut moved, self.spo, time);
                }
            }
            queue.write_buffer(buffer, part.vertices.start as u64 * std::mem::size_of::<Vertex>() as u64, bytemuck::cast_slice(&moved));
            // the box that holds the moved box
            let corners = (0..8).map(|k| delta.transform_point3(Vec3::select(glam::BVec3::new(k & 1 != 0, k & 2 != 0, k & 4 != 0), part.hi, part.lo)));
            let (lo, hi) = corners.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), c| (lo.min(c), hi.max(c)));
            let d = &mut draws[part.draw];
            d.lo = lo;
            d.hi = hi;
            d.center = (lo + hi) * 0.5;
        }
    }
}

/// Animates 2-triangle (6-vertex) V-shaped ambient sky birds (`mar_birds*.gf`)
/// by rotating each bird's two unshared wingtip vertices symmetrically around
/// its shared head-to-tail spine, with per-bird phase, varied beat tempo,
/// brief soaring glides, and subtle body counter-bob.
fn flap_bird_vertices(verts: &mut [Vertex], flock_seed: usize, time: f32) {
    for (bird_idx, bird) in verts.chunks_exact_mut(6).enumerate() {
        let p: [Vec3; 6] = std::array::from_fn(|k| Vec3::from(bird[k].position));
        // Find the two vertices shared between triangle 0 (0..3) and triangle 1 (3..6):
        // those form the head-to-tail spine, and the remaining two are left/right wingtips.
        let mut shared0 = [false; 3];
        let mut shared1 = [false; 3];
        let mut spine_pts = [Vec3::ZERO; 2];
        let mut n_shared = 0usize;
        for i in 0..3 {
            for j in 0..3 {
                if !shared1[j] && p[i].distance_squared(p[3 + j]) < 1e-4 {
                    shared0[i] = true;
                    shared1[j] = true;
                    if n_shared < 2 {
                        spine_pts[n_shared] = (p[i] + p[3 + j]) * 0.5;
                    }
                    n_shared += 1;
                    break;
                }
            }
        }
        if n_shared != 2 {
            continue;
        }
        let Some(wing_a) = shared0.iter().position(|&s| !s) else { continue };
        let Some(wing_b_rel) = shared1.iter().position(|&s| !s) else { continue };
        let wing_b = 3 + wing_b_rel;
        let spine_vec = spine_pts[0] - spine_pts[1];
        let Some(spine) = spine_vec.try_normalize() else { continue };
        let wa_proj = spine_pts[1] + spine * (p[wing_a] - spine_pts[1]).dot(spine);
        let wb_proj = spine_pts[1] + spine * (p[wing_b] - spine_pts[1]).dot(spine);
        let arm_a = p[wing_a] - wa_proj;
        let arm_b = p[wing_b] - wb_proj;
        let arm_len = (arm_a.length() + arm_b.length()) * 0.5;
        if arm_len < 1e-4 {
            continue;
        }
        let mut bird_up = spine.cross((arm_a - arm_b).normalize_or_zero()).normalize_or_zero();
        if bird_up.length_squared() < 1e-4 {
            bird_up = Vec3::Z;
        } else if bird_up.z < 0.0 {
            bird_up = -bird_up;
        }
        // Per-bird deterministic hash for organic flock desynchronization & gliding pauses.
        let h = ((bird_idx as u32).wrapping_add(1).wrapping_mul(2654435761))
            ^ ((flock_seed as u32).wrapping_mul(2246822519));
        let f0 = ((h & 0xffff) as f32) / 65535.0;
        let f1 = (((h >> 16) & 0xffff) as f32) / 65535.0;
        let phase0 = f0 * std::f32::consts::TAU;
        let freq = 3.2 + f1 * 1.4;
        let glide_phase = (time * (0.72 + f0 * 0.36) + f1 * std::f32::consts::TAU).sin();
        // Smoothly pause flapping ~22% of each ~7s cycle into a gentle soaring glide.
        let glide_amp = (glide_phase * 2.2 + 0.90).clamp(0.22, 1.0);
        let theta = time * freq * std::f32::consts::TAU + phase0;
        let beat = theta.sin() + 0.18 * (2.0 * theta).sin();
        let flap_angle = glide_amp * beat * 0.72 + (1.0 - glide_amp) * 0.16;
        let bob = bird_up * (-beat * glide_amp * arm_len * 0.12);

        let sign_a = if spine.cross(arm_a).dot(bird_up) >= 0.0 { 1.0 } else { -1.0 };
        let sign_b = if spine.cross(arm_b).dot(bird_up) >= 0.0 { 1.0 } else { -1.0 };
        let new_a = wa_proj + glam::Quat::from_axis_angle(spine, sign_a * flap_angle) * arm_a;
        let new_b = wb_proj + glam::Quat::from_axis_angle(spine, sign_b * flap_angle) * arm_b;

        for (k, v) in bird.iter_mut().enumerate() {
            let pos = if k == wing_a {
                new_a + bob
            } else if k == wing_b {
                new_b + bob
            } else {
                p[k] + bob
            };
            v.position = pos.into();
        }
        // Recompute crisp wing face normals so sunlight glints across flapping wings.
        for tri in bird.chunks_exact_mut(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let n = (b - a).cross(c - a).normalize_or_zero();
            if n.length_squared() > 1e-6 {
                for v in tri {
                    v.normal = n.into();
                }
            }
        }
    }
}

/// The vertices of an object after it moved by `delta`; hidden, all of them are one point.
fn moved_vertices(rest: &[Vertex], delta: Mat4, visible: bool) -> Vec<Vertex> {
    let centre = rest.first().map_or([0.0; 3], |v| v.position);
    let nmat = glam::Mat3::from_mat4(delta).inverse().transpose();
    rest.iter()
        .map(|v| {
            let mut v = *v;
            if visible {
                v.position = delta.transform_point3(Vec3::from(v.position)).into();
                let n = Vec3::from(v.normal);
                if n.length_squared() > 1e-8 {
                    let wn = nmat * n;
                    v.normal = if wn.length_squared() > 1e-8 { wn.normalize().into() } else { [0.0; 3] };
                }
            } else {
                v.position = centre;
            }
            v
        })
        .collect()
}

struct ClothRuntime {
    piece: ClothPiece,
    /// The vertices as built; the cloth only changes their positions.
    vertices: Vec<Vertex>,
    /// Waiting at its authored pose (modern materials off, or never moved).
    at_rest: bool,
}

struct BoilingRuntime {
    vertices: Range<u32>,
    rest: Vec<Vertex>,
    live: Vec<Vertex>,
    center_xy: [f32; 2],
    radius: f32,
    /// Shared-vertex group index for each vertex in `rest`/`live` so area-weighted
    /// triangle normals average seamlessly across shared corners.
    group_of: Vec<usize>,
    group_count: usize,
    at_rest: bool,
}

fn build_boiling_runtime(surface: &BoilingSurfaceData, all_vertices: &[Vertex]) -> BoilingRuntime {
    let rest = all_vertices[surface.vertices.start as usize..surface.vertices.end as usize].to_vec();
    let live = rest.clone();
    let mut by_pos: HashMap<[i32; 3], usize> = HashMap::new();
    let mut group_of = Vec::with_capacity(rest.len());
    for v in &rest {
        let key = [
            (v.position[0] * 1000.0).round() as i32,
            (v.position[1] * 1000.0).round() as i32,
            (v.position[2] * 1000.0).round() as i32,
        ];
        let next = by_pos.len();
        let g = *by_pos.entry(key).or_insert(next);
        group_of.push(g);
    }
    let group_count = by_pos.len();
    BoilingRuntime {
        vertices: surface.vertices.clone(),
        rest,
        live,
        center_xy: surface.center_xy,
        radius: surface.radius,
        group_of,
        group_count,
        at_rest: true,
    }
}

fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Animates a circular cauldron potion mesh directly in 3D vertex space:
/// pins the outer rim smoothly to the pot walls while the interior churns with
/// heavy rolling swells, radial simmer waves, localized rising-and-popping 3D
/// boil domes, and recomputed smooth shared-vertex normals.
fn animate_boiling_surface(
    rest: &[Vertex],
    live: &mut [Vertex],
    center_xy: [f32; 2],
    radius: f32,
    group_of: &[usize],
    group_count: usize,
    time: f32,
) {
    // 5 asynchronous localized 3D boil domes that swell up and collapse across the cauldron.
    const DOMES: [(f32, f32, f32, f32); 5] = [
        (0.42, 0.00, 0.20, 0.64),
        (0.35, 0.23, 0.44, 0.58),
        (0.49, 0.51, 0.34, 0.62),
        (0.31, 0.74, 0.54, 0.52),
        (0.46, 0.89, 0.16, 0.68),
    ];
    let inv_r = 1.0 / radius.max(1e-4);
    let mut dome_states = [(0.0f32, 0.0f32, 0.0f32, 1.0f32); 5];
    for (k, &(speed, phase, base_rad, amp)) in DOMES.iter().enumerate() {
        let cyc = time * speed + phase;
        let id = cyc.floor() as i32;
        let u = cyc.fract();
        // Deterministic per-cycle dome placement inside the cauldron interior.
        let h1 = ((id.wrapping_mul(73856093) ^ ((k as i32 + 1).wrapping_mul(19349663))) as u32)
            .wrapping_mul(2654435761);
        let h2 = h1.rotate_left(13).wrapping_mul(2246822519);
        let angle = (h1 & 0xffff) as f32 * (std::f32::consts::TAU / 65535.0);
        let frac_r = (base_rad * 0.65 + ((h2 & 0xffff) as f32 / 65535.0) * 0.34).clamp(0.08, 0.62);
        let dx = angle.cos() * frac_r * radius;
        let dy = angle.sin() * frac_r * radius;
        // Swell slowly (0..0.66), peak briefly, then pop and rebound slightly (0.66..0.96).
        let rise = smoothstep_f32(0.0, 0.64, u).powf(1.35);
        let pop = 1.0 - smoothstep_f32(0.66, 0.84, u);
        let dimple = -0.22 * smoothstep_f32(0.76, 0.85, u) * (1.0 - smoothstep_f32(0.85, 0.98, u));
        let h = amp * (rise * pop + dimple);
        let sigma = radius * (0.14 + 0.06 * (rise * pop));
        dome_states[k] = (dx, dy, h, 1.0 / (2.0 * sigma * sigma).max(1e-4));
    }

    for (dst, src) in live.iter_mut().zip(rest.iter()) {
        *dst = *src;
        let rx = src.position[0] - center_xy[0];
        let ry = src.position[1] - center_xy[1];
        let r_norm = (rx.hypot(ry) * inv_r).clamp(0.0, 1.0);
        // Pin the outer circular rim firmly to the cauldron walls so no gap ever opens.
        let rim_pin = 1.0 - smoothstep_f32(0.76, 0.99, r_norm);
        if rim_pin <= 1e-4 {
            continue;
        }
        let radial = rx.hypot(ry);
        let swell = 0.24 * (rx * 0.62 + ry * 0.44 - time * 2.15).sin()
            + 0.18 * (rx * -0.52 + ry * 0.78 + time * 1.72).sin()
            + 0.14 * (radial * 1.45 - time * 3.10).sin();

        let mut domes = 0.0f32;
        for &(bx, by, bh, inv_2s2) in &dome_states {
            let ddx = rx - bx;
            let ddy = ry - by;
            let d2 = ddx * ddx + ddy * ddy;
            domes += bh * (-d2 * inv_2s2).exp();
        }

        let dz = (swell + domes) * rim_pin;
        let slosh_x = 0.18 * rim_pin * (ry * 0.55 + time * 1.45).sin();
        let slosh_y = 0.18 * rim_pin * (rx * 0.55 - time * 1.30).cos();
        dst.position = [src.position[0] + slosh_x, src.position[1] + slosh_y, src.position[2] + dz];

        // Gentle crest glow / trough depth accentuating the 3D boiling domes while keeping the authored texture.
        let shade = (1.0 + dz * 0.24).clamp(0.84, 1.24);
        dst.color = [src.color[0] * shade, src.color[1] * shade, src.color[2] * shade, src.color[3]];
    }

    // Recompute smooth area-weighted shared-vertex normals so lighting and sheen roll across the waves.
    let mut accum = vec![Vec3::ZERO; group_count];
    for tri in (0..live.len()).step_by(3) {
        if tri + 2 >= live.len() {
            break;
        }
        let a = Vec3::from(live[tri].position);
        let b = Vec3::from(live[tri + 1].position);
        let c = Vec3::from(live[tri + 2].position);
        let n = (b - a).cross(c - a);
        if n.length_squared() > 1e-10 {
            accum[group_of[tri]] += n;
            accum[group_of[tri + 1]] += n;
            accum[group_of[tri + 2]] += n;
        }
    }
    for (v, &g) in live.iter_mut().zip(group_of.iter()) {
        let n = accum[g];
        if n.length_squared() > 1e-10 {
            v.normal = n.normalize().into();
        }
    }
}

/// The scripts run at this rate, whatever the frame rate is.
const SIM_STEP: f32 = 1.0 / 60.0;
/// Steps taken at most in one frame.
const MAX_SIM_STEPS: usize = 6;
/// Fixed simulation steps taken per frame while fast-forwarding a cutscene.
const FAST_FORWARD_STEPS: usize = 48;

/// Cloth farther from the eye than this (game units) isn't simulated.
const CLOTH_RANGE: f32 = 350.0;

impl LevelScene {
    pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, mut data: LevelSceneData) -> LevelScene {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("level vertices"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        // cloth rewrites its own vertices; the rest of them live on the GPU only
        let cloths = std::mem::take(&mut data.cloths)
            .into_iter()
            .map(|piece| ClothRuntime { vertices: data.vertices[piece.vertices.start as usize..piece.vertices.end as usize].to_vec(), piece, at_rest: true })
            .collect();
        let movers = Self::build_movers(&data);
        let boiling = data
            .boiling_surfaces
            .iter()
            .filter(|s| data.world.as_ref().is_none_or(|w| w.spo_for_node(s.node).is_none()))
            .map(|s| build_boiling_runtime(s, &data.vertices))
            .collect();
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
        let offsets = vec![[0.0; 2]; data.materials.len()];
        let skins = vec![None; data.materials.len()];
        let scroll_on = vec![true; data.materials.len()];
        let mut by_source: HashMap<Ptr, Vec<usize>> = HashMap::new();
        for (i, m) in data.materials.iter().enumerate() {
            if let Some(at) = m.source {
                by_source.entry(at).or_default().push(i);
            }
        }
        let characters = data.characters.start();
        let world = data.world.take();
        let actor_of = data.characters.nodes().iter().map(|n| world.as_ref().and_then(|w| w.actor_for_node(*n))).collect();
        let (level_characters, level_actors) = (characters.len(), world.as_ref().map_or(0, |w| w.actors.len()));
        let lights = SceneLights::new(device, queue, &renderer.lights, std::mem::take(&mut data.lights));
        let mut scene = LevelScene {
            vertex_buffer,
            draws: Vec::new(),
            materials: Vec::new(),
            data,
            textures,
            uniforms,
            offsets,
            skins,
            scroll_on,
            by_source,
            modern: true,
            cloths,
            boiling,
            movers,
            dynamic_buffer: None,
            shadow: None,
            shadows_on: true,
            characters,
            world,
            actor_of,
            level_characters,
            level_actors,
            sim_time: 0.0,
            elapsed: 0.0,
            ai_on: true,
            static_draws: 0,
            lights,
        };
        scene.rebuild_materials(device, queue, renderer);
        scene.update_movers(queue);
        scene
    }

    /// The objects scripts move, with the vertices they have as the level made them.
    fn build_movers(data: &LevelSceneData) -> Vec<Mover> {
        let Some(world) = data.world.as_ref() else { return Vec::new() };
        let mut by_spo: HashMap<usize, Vec<MoverPart>> = HashMap::new();
        for (i, d) in data.draws.iter().enumerate() {
            let Some(spo) = world.spo_for_node(d.node) else { continue };
            let rest = data.vertices[d.vertices.start as usize..d.vertices.end as usize].to_vec();
            let is_bird = data.materials[d.material]
                .layers
                .iter()
                .any(|l| data.textures[l.texture].path.contains("birds"));
            by_spo.entry(spo).or_default().push(MoverPart { draw: i, vertices: d.vertices.clone(), rest, lo: Vec3::from(d.lo), hi: Vec3::from(d.hi), is_bird });
        }
        let mut movers: Vec<Mover> = by_spo
            .into_iter()
            .map(|(spo, parts)| {
                let has_birds = parts.iter().any(|p| p.is_bird);
                Mover { spo, seen: 0, has_birds, parts }
            })
            .collect();
        movers.sort_by_key(|m| m.spo);
        movers
    }

    /// How many objects of the level scripts move.
    pub fn mover_count(&self) -> usize {
        self.movers.len()
    }

    /// Puts the objects scripts moved where they are now.
    fn update_movers(&mut self, queue: &wgpu::Queue) {
        let Some(world) = self.world.as_ref() else { return };
        let bird_time = self.modern.then_some(self.elapsed);
        for m in &mut self.movers {
            let spo = &world.spos[m.spo];
            if spo.version != m.seen || (self.modern && m.has_birds && spo.visible()) {
                m.seen = spo.version;
                m.place(queue, &self.vertex_buffer, &mut self.draws, spo.delta(), spo.visible(), bird_time);
            }
        }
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
            .enumerate()
            .map(|(i, m)| {
                let uniform = &self.uniforms[i];
                let offset = self.offsets[i];
                let scroll_mul = if self.scroll_on[i] { 1.0 } else { 0.0 };
                let blend = blend_of(m, &self.data.textures, self.modern);
                let scroll1 = m.layers.get(1).map_or([0.0; 2], |l| l.scroll);
                let (water, water2) = match (m.water(), m.crystal(), m.glass(), m.bubble(), m.gold()) {
                    (Some(w), _, _, _, _) => {
                        let texture = &self.data.textures[m.layers[0].texture].data;
                        let c = w.color.or_else(|| texture.average_color()).unwrap_or([0.2, 0.3, 0.3]);
                        (
                            [c[0], c[1], c[2], w.clarity],
                            [w.waves, if w.acid { 1.0 } else { 0.0 }, if w.portal { 1.0 } else { 0.0 }, if w.lava { 1.0 } else { 0.0 }],
                        )
                    }
                    (None, Some(c), _, _, _) => ([c.ior, c.transparency, c.dispersion, c.specular], [0.0; 4]),
                    (None, None, Some(g), _, _) => ([g.ior, g.transparency, g.bump, g.specular], [1.0, g.scale, 0.0, 0.0]),
                    (None, None, None, Some(b), _) => ([b.ior, b.iridescence, b.dispersion, b.specular], [2.0, if b.arcane { 1.0 } else { 0.0 }, 0.0, 0.0]),
                    (None, None, None, None, Some(g)) => ([g.color[0], g.color[1], g.color[2], g.specular], [3.0, g.polish, 0.0, 0.0]),
                    (None, None, None, None, None) => ([0.0; 4], [0.0; 4]),
                };
                let wind = match m.foliage() {
                    Some(f) if self.modern => [f.sway, f.flutter, 0.0, 0.0],
                    _ => [0.0; 4],
                };
                let u = MaterialUniform {
                    scroll: [m.layers[0].scroll[0] * scroll_mul, m.layers[0].scroll[1] * scroll_mul, scroll1[0] * scroll_mul, scroll1[1] * scroll_mul],
                    params: [m.layers.len() as u32, m.operation, blend.shader_code(), !m.receives_shadow as u32],
                    water,
                    water2,
                    wind,
                    offset: [offset[0], -offset[1], 0.0, 0.0],
                };
                queue.write_buffer(uniform, 0, bytemuck::bytes_of(&u));
                let layer1 = m.layers.get(1).unwrap_or(&m.layers[0]);
                let (sampler0, sampler1) = (renderer.sampler(device, m.layers[0].wrap), renderer.sampler(device, layer1.wrap));
                let group = |texture0: usize| {
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("material"),
                        layout: &renderer.material_layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.textures[texture0]) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler0) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.textures[layer1.texture]) },
                            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sampler1) },
                        ],
                    })
                };
                let (bind_groups, frame_ends) = if m.animation.is_empty() {
                    (vec![group(m.layers[0].texture)], vec![0.0])
                } else {
                    let ends = m.animation.iter().scan(0.0, |end, a| {
                        *end += a.1;
                        Some(*end)
                    });
                    (m.animation.iter().map(|a| group(a.0)).collect(), ends.collect())
                };
                let skin_groups = m.skin_textures.iter().map(|&slot| group(slot)).collect();
                GpuMaterial { bind_groups, frame_ends, skin_groups, active_skin: self.skins[i], blend }
            })
            .collect();
        let mover_draws: std::collections::HashSet<usize> = self.movers.iter().flat_map(|m| m.parts.iter().map(|p| p.draw)).collect();
        self.draws = self
            .data
            .draws
            .iter()
            .enumerate()
            .map(|(idx, d)| {
                let hidden_static = (d.initially_hidden && !mover_draws.contains(&idx)) || (d.is_flame && self.modern);
                GpuDraw {
                    vertices: if hidden_static { 0..0 } else { d.vertices.clone() },
                    material: d.material,
                    blend: self.materials[d.material].blend,
                    cull: self.data.materials[d.material].cull && !d.double_sided,
                    dynamic: false,
                    sector: d.sector,
                    center: Vec3::from(d.center),
                    lo: Vec3::from(d.lo),
                    hi: Vec3::from(d.hi),
                    plane: if hidden_static { None } else { d.plane.map(|(n, dist)| (Vec3::from(n), dist)) },
                }
            })
            .collect();
        if self.modern {
            // Suppress redundant stacked horizontal water planes while keeping
            // draw indices intact for movers:
            // 1. A coarse sub-surface water quad 0.02–1.5 units beneath a
            //    higher water surface (`wood_water04` under `wood_water05_night`
            //    in `intro_10`, duplicate slab in `swamp_60`).
            // 2. A small legacy ripple-FX patch (e.g. `cartoonwater_waterfx`)
            //    floating 0.02–1.6 units directly above a much larger pond
            //    plane whose ripples are already simulated by the GPU field.
            let planes: Vec<(usize, f32, Vec3, Vec3)> = self
                .draws
                .iter()
                .enumerate()
                .filter(|(_, d)| d.blend == Blend::Water && d.plane.is_some_and(|(n, _)| n.z > 0.7))
                .map(|(i, d)| (i, d.center.z, d.lo, d.hi))
                .collect();
            for &(i, z_i, lo_i, hi_i) in &planes {
                let area_i = ((hi_i.x - lo_i.x).max(0.0) * (hi_i.y - lo_i.y).max(0.0)).max(1e-4);
                let mat_i = &self.data.materials[self.draws[i].material];
                let is_lava_i = mat_i.water().is_some_and(|w| w.lava);
                let is_fx_overlay = mat_i.layers.iter().any(|l| {
                    let p = &self.data.textures[l.texture].path;
                    p.contains("cartoonwater_waterfx") || p.contains("fac_waterfx") || p.contains("redblood_waterfx")
                });
                let redundant = planes.iter().any(|&(j, z_j, lo_j, hi_j)| {
                    if i == j {
                        return false;
                    }
                    let ox = (hi_i.x.min(hi_j.x) - lo_i.x.max(lo_j.x)).max(0.0);
                    let oy = (hi_i.y.min(hi_j.y) - lo_i.y.max(lo_j.y)).max(0.0);
                    if (ox * oy) / area_i < 0.75 {
                        return false;
                    }
                    let dz = z_j - z_i;
                    let sub_surface = (0.02..=1.5).contains(&dz);
                    let area_j = ((hi_j.x - lo_j.x).max(0.0) * (hi_j.y - lo_j.y).max(0.0)).max(1e-4);
                    // Only suppress legacy ripple/lava FX decals (`cartoonwater_waterfx`,
                    // `fac_waterfx`, `redblood_waterfx`) floating directly above a larger
                    // pool — never suppress genuine elevated pools (e.g. `moor_00`'s
                    // waterfall basin) or standalone factory lava pools (`fact_50`).
                    let max_ratio = if is_lava_i { 0.75 } else { 0.25 };
                    let small_floating_overlay = is_fx_overlay && (-2.0..=-0.02).contains(&dz) && area_i < area_j * max_ratio;
                    // Suppress coplanar overlapping duplicate lava layers (e.g. `fact_55`
                    // `fac_blob02` coplanar with a larger `fac_red` pool at `z = -75.9`).
                    let is_lava_j = self.data.materials[self.draws[j].material].water().is_some_and(|w| w.lava);
                    let coplanar_dup_lava = is_lava_i
                        && is_lava_j
                        && dz.abs() < 0.02
                        && (area_i < area_j * 0.98 || ((area_i - area_j).abs() <= area_j * 0.02 && i > j));
                    sub_surface || small_floating_overlay || coplanar_dup_lava
                });
                if redundant {
                    self.draws[i].vertices = 0..0;
                    self.draws[i].plane = None;
                }
            }
        }
        self.static_draws = self.draws.len();
        // the bounds of what moved are the level's again: place it once more
        for m in &mut self.movers {
            m.seen = u32::MAX;
        }
    }

    /// How many of `draws` are the level's own (the rest are this frame's characters).
    pub fn static_draw_count(&self) -> usize {
        self.static_draws
    }

    /// Switches the level's point lights on or off, and sets how many cast shadows.
    pub fn set_lights(&mut self, queue: &wgpu::Queue, on: bool, shadows: usize) {
        self.lights.set(queue, on, shadows);
    }

    /// Switches the characters' shadows on or off.
    pub fn set_shadows(&mut self, on: bool) {
        self.shadows_on = on;
    }

    /// How many pieces of cloth move in this level.
    pub fn cloth_count(&self) -> usize {
        self.cloths.len()
    }

    /// Lets the cloth near the eye move in the wind and uploads where it is.
    pub fn update_cloth(&mut self, queue: &wgpu::Queue, dt: f32, time: f32, wind: &WindUniform, eye: Vec3) {
        for c in &mut self.cloths {
            let active = self.modern && wind.steady[3] != 0.0 && c.piece.cloth.centre().distance(eye) < CLOTH_RANGE;
            if !active {
                // modern off: back to the authored pose, once
                if !self.modern && !c.at_rest {
                    c.piece.cloth.reset();
                    c.at_rest = true;
                    Self::write_cloth(queue, &self.vertex_buffer, c);
                }
                continue;
            }
            c.piece.cloth.advance(dt, time, &|p, t| cloth::air_velocity(wind, p, t));
            c.at_rest = false;
            Self::write_cloth(queue, &self.vertex_buffer, c);
        }
    }

    fn write_cloth(queue: &wgpu::Queue, buffer: &wgpu::Buffer, c: &mut ClothRuntime) {
        for (i, v) in c.vertices.iter_mut().enumerate() {
            v.position = c.piece.cloth.corner_position(i).into();
        }
        queue.write_buffer(buffer, c.piece.vertices.start as u64 * std::mem::size_of::<Vertex>() as u64, bytemuck::cast_slice(&c.vertices));
    }

    /// Animates boiling cauldron liquid meshes directly in the static vertex buffer.
    fn update_boiling(&mut self, queue: &wgpu::Queue) {
        let time = self.elapsed;
        for b in &mut self.boiling {
            let offset = b.vertices.start as u64 * std::mem::size_of::<Vertex>() as u64;
            if !self.modern {
                if !b.at_rest {
                    b.at_rest = true;
                    queue.write_buffer(&self.vertex_buffer, offset, bytemuck::cast_slice(&b.rest));
                }
                continue;
            }
            animate_boiling_surface(&b.rest, &mut b.live, b.center_xy, b.radius, &b.group_of, b.group_count, time);
            b.at_rest = false;
            queue.write_buffer(&self.vertex_buffer, offset, bytemuck::cast_slice(&b.live));
        }
    }

    /// Steps the simulation (scripts and animation clocks) in fixed ticks and
    /// hands what it says to the characters.
    fn simulate(&mut self, queue: &wgpu::Queue, dt: f32, fast_forward: bool) {
        let Some(world) = self.world.as_mut().filter(|_| self.ai_on) else {
            self.data.characters.advance(&mut self.characters, dt);
            return;
        };
        if fast_forward {
            for _ in 0..FAST_FORWARD_STEPS {
                if !world.is_cutscene_skippable()
                    || world.game_flow.pending_map.is_some()
                    || world.game_flow.reload_requested
                    || world.game_flow.menu_request.is_some()
                {
                    break;
                }
                // Clear voice status before each step so voice-gated cutscenes
                // advance immediately while fast-forwarding.
                world.set_sound_playback_status(false, false);
                world.step(SIM_STEP);
            }
            self.sim_time = 0.0;
        } else {
            self.sim_time += dt;
            let mut steps = 0;
            while self.sim_time >= SIM_STEP && steps < MAX_SIM_STEPS {
                world.step(SIM_STEP);
                self.sim_time -= SIM_STEP;
                steps += 1;
            }
            if steps == MAX_SIM_STEPS {
                // too slow to catch up: drop the backlog
                self.sim_time = 0.0;
            }
        }
        // characters made during play (copies of the always templates)
        for a in self.level_actors + self.characters.len() - self.level_characters..world.actors.len() {
            self.characters.push(self.data.characters.copy_of(world.actors[a].node));
            self.actor_of.push(Some(a));
        }
        for (rt, actor) in self.characters.iter_mut().zip(&self.actor_of) {
            if let Some(a) = *actor {
                let actor = &world.actors[a];
                if rt.node() != actor.node {
                    // its slot went to a copy of another template
                    *rt = self.data.characters.copy_of(actor.node);
                }
                let light = &actor.internal_light;
                // `ActivateInternalLight(4)` is Rayman's 3-second damage
                // invincibility blink (`YLT_RaymanModel` `macro@fix:0x1113bc`).
                let invuln_blink = light.mode == 4;
                let blink_visible = !invuln_blink || (world.clock.time_ms / 65) % 2 == 0;
                let internal = if invuln_blink && light.ambient == Vec3::ZERO && light.color == Vec3::ZERO {
                    Some((Vec3::splat(0.45), Vec3::ZERO, Vec3::ZERO))
                } else {
                    (light.mode != 0).then_some((light.ambient, light.direction, light.color))
                };
                let subs = world.display_sub_animations(a, self.sim_time);
                let hidden = (!actor.hidden_channels.is_empty()).then(|| std::sync::Arc::new(actor.hidden_channels.clone()));
                let overrides = (!actor.channel_overrides.is_empty()).then(|| std::sync::Arc::new(actor.channel_overrides.clone()));
                let swaps = (!actor.object_swaps.is_empty()).then(|| std::sync::Arc::new(actor.object_swaps.clone()));
                let hide_in_fp = world.camera.mode == 1 && world.main_actor == Some(a);
                rt.set(
                    actor.state,
                    world.display_frame(a, self.sim_time),
                    world.display_transform(a, self.sim_time, SIM_STEP),
                    actor.visible() && !hide_in_fp && blink_visible,
                    internal,
                    &subs,
                    world.display_blend(a, self.sim_time),
                    hidden,
                    overrides,
                    actor.object_table,
                    swaps,
                    world.display_cine_anim(a, self.sim_time),
                );
            }
        }
        self.update_movers(queue);
    }

    /// Whether the characters follow their scripts or just play their animations.
    pub fn set_character_ai(&mut self, on: bool) {
        self.ai_on = on;
        if !on {
            // the copies made during play wait for the scripts to come back
            self.characters.truncate(self.level_characters);
            self.actor_of.truncate(self.level_characters);
        }
    }

    /// The simulation, for looking at what the characters think.
    pub fn world(&self) -> Option<&World> {
        self.world.as_ref()
    }

    /// What the playing camera can't go through.
    pub fn camera_collision(&self) -> &CollisionWorld {
        &self.data.camera_collision
    }

    /// The simulation, while the characters follow their scripts.
    pub fn world_mut(&mut self) -> Option<&mut World> {
        self.world.as_mut().filter(|_| self.ai_on)
    }

    /// Where the player's character is drawn this frame (between ticks),
    /// which way it faces and how fast it goes.
    pub fn player(&self) -> Option<(Vec3, Vec3, Vec3)> {
        let world = self.world.as_ref().filter(|_| self.ai_on)?;
        let a = world.main_actor?;
        let m = world.display_transform(a, self.sim_time, SIM_STEP);
        let actor = &world.actors[a];
        Some((m.w_axis.truncate(), actor.sighting(), actor.speed))
    }

    pub fn character_count(&self) -> usize {
        self.data.characters.count()
    }

    /// Advances and poses the characters, and uploads them for this frame
    /// with the effects' squares, which face `camera`.
    /// Puts the textures where the scripts put them (`FixeDecalageTexture`,
    /// `SkinMaterial`/`SkinIndex`, `ScrollingOnOff`).
    fn move_textures(&mut self, queue: &wgpu::Queue) {
        let Some(world) = self.world.as_ref() else { return };
        for (at, &[u, v]) in &world.texture_offsets {
            for &i in self.by_source.get(at).into_iter().flatten() {
                if self.offsets[i] != [u, v] {
                    self.offsets[i] = [u, v];
                    // V runs the other way after the row flip
                    queue.write_buffer(&self.uniforms[i], std::mem::offset_of!(MaterialUniform, offset) as u64, bytemuck::bytes_of(&[u, -v, 0.0f32, 0.0]));
                }
            }
        }
        for (at, &skin) in &world.material_skins {
            for &i in self.by_source.get(at).into_iter().flatten() {
                if self.skins[i] != Some(skin) {
                    self.skins[i] = Some(skin);
                    self.materials[i].active_skin = Some(skin);
                }
            }
        }
        for (at, &on) in &world.material_scrolling {
            for &i in self.by_source.get(at).into_iter().flatten() {
                if self.scroll_on[i] != on {
                    self.scroll_on[i] = on;
                    let m = &self.data.materials[i];
                    let scroll1 = m.layers.get(1).map_or([0.0; 2], |l| l.scroll);
                    let mul = if on { 1.0 } else { 0.0 };
                    let s = [m.layers[0].scroll[0] * mul, m.layers[0].scroll[1] * mul, scroll1[0] * mul, scroll1[1] * mul];
                    queue.write_buffer(&self.uniforms[i], std::mem::offset_of!(MaterialUniform, scroll) as u64, bytemuck::bytes_of(&s));
                }
            }
        }
    }

    pub fn update_characters(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, dt: f32, camera: &FlyCamera, fast_forward: bool) {
        self.elapsed += dt;
        self.simulate(queue, dt, fast_forward);
        if !self.ai_on {
            self.update_movers(queue);
        }
        self.move_textures(queue);
        self.update_boiling(queue);
        let eye = camera.position;
        let right = camera.right();
        let up = right.cross(camera.forward());
        let (mut vertices, mut posed) = self.data.characters.pose(&self.characters, eye, up);
        if let Some(world) = self.world.as_ref().filter(|_| self.ai_on) {
            let mut cheap_rts = Vec::new();
            let mut sprites = world.effects.sprites_with_options(self.modern);
            for list in &world.cheap_lists {
                if let Some(rt_idx) = self.actor_of.iter().position(|&o| o == Some(list.owner)) {
                    let owner_rt = &self.characters[rt_idx];
                    let owner_m = world.display_transform(list.owner, self.sim_time, SIM_STEP);
                    for (idx, item) in list.items.iter().enumerate() {
                        if !item.active {
                            continue;
                        }
                        cheap_rts.push(owner_rt.at(list.item_transform(item, owner_m)));
                        if let Some(aura) = list.aura {
                            let phase = world.clock.time_ms as f32 * 0.0045 + idx as f32 * 0.9;
                            let pulse = phase.sin();
                            let base_size = aura.size.x.max(aura.size.y) * 0.48;
                            let size = (base_size + aura.size.z * pulse).max(0.15);
                            // `SetCheapCharacterListAura` passes alpha & wobble in 0..255 byte units
                            // (e.g. `32f, 32f` on `NIK_mPickup`). Normalize to 0..1 with a visible glow floor.
                            let norm = |v: f32| if aura.alpha > 1.0 || aura.alpha_wobble > 1.0 { v / 255.0 } else { v };
                            let alpha = (norm(aura.alpha) + norm(aura.alpha_wobble) * 0.6 * pulse).clamp(0.22, 0.95);
                            sprites.push(r3_sim::effects::Sprite {
                                material: aura.material,
                                look: r3_sim::effects::TrailLook::Facing,
                                position: item.position + Vec3::Z * (aura.size.y * 0.35),
                                size,
                                axes: [Vec3::X, Vec3::Z],
                                color: [1.0, 0.98, 0.9, alpha],
                                uv: [0.0, 0.0, 1.0, 1.0],
                            });
                        }
                    }
                }
            }
            if !cheap_rts.is_empty() {
                self.data.characters.pose_into(&cheap_rts, eye, up, &mut vertices, &mut posed);
            }
            super::effects::squares(&sprites, &self.data.effect_materials, eye, right, up, &mut vertices, &mut posed);
            if self.modern && !world.effects.beams.is_empty() {
                super::effects::sorcerer_bubbles(
                    &world.effects.beams,
                    world.effects.elapsed,
                    self.data.sorcerer_shield_material,
                    &mut vertices,
                    &mut posed,
                );
            }
        }
        // Orient static `look_at != 0` billboard IPOs toward the camera every frame
        // (skipping torch flames in modern mode where 3D volumetric flames replace them).
        let sb_vis = (!self.data.static_billboards.is_empty()).then(|| {
            let player_pos = self.player().map(|(p, _, _)| p);
            self.data.environment.visible_sectors(eye, player_pos)
        });
        for sb in &self.data.static_billboards {
            if sb.is_flame && self.modern {
                continue;
            }
            if let (Some(Some(vis)), Some(sec)) = (&sb_vis, sb.sector) {
                if !vis.contains(&sec) {
                    continue;
                }
            }
            let m = super::characters::billboard_matrix(sb.transform, sb.look_at, eye, up);
            let start = vertices.len() as u32;
            let mut center = Vec3::ZERO;
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for v in &sb.local_vertices {
                let p = m.transform_point3(Vec3::from(v.position));
                center += p;
                lo = lo.min(p);
                hi = hi.max(p);
                vertices.push(Vertex { position: p.into(), ..*v });
            }
            let end = vertices.len() as u32;
            if end > start {
                posed.push(super::characters::PosedDraw {
                    material: sb.material,
                    vertices: start..end,
                    center: center / (end - start) as f32,
                    lo,
                    hi,
                    force_double_sided: false,
                });
            }
        }
        self.draws.truncate(self.static_draws);
        self.shadow = None;
        if vertices.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(&vertices);
        if self.dynamic_buffer.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
            self.dynamic_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("characters"),
                size: (bytes.len() as u64 * 3 / 2).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.dynamic_buffer.as_ref().unwrap(), 0, bytes);
        // the characters near the eye cast shadows (opaque and cut-out parts)
        let mut casters = Vec::new();
        let mut points = Vec::new();
        for d in posed {
            let blend = self.materials[d.material].blend;
            if (matches!(blend, Blend::Opaque | Blend::Cutout) || self.data.materials[d.material].gold().is_some())
                && d.center.distance(eye) < SHADOW_RANGE
            {
                casters.push(self.draws.len());
                points.extend(vertices[d.vertices.start as usize..d.vertices.end as usize].iter().map(|v| Vec3::from(v.position)));
            }
            self.draws.push(GpuDraw {
                vertices: d.vertices,
                material: d.material,
                blend: self.materials[d.material].blend,
                cull: !d.force_double_sided && (self.data.materials[d.material].cull || (self.modern && self.data.materials[d.material].bubble().is_some())),
                dynamic: true,
                sector: None,
                center: d.center,
                lo: d.lo,
                hi: d.hi,
                plane: None,
            });
        }
        if self.shadows_on && !points.is_empty() {
            let centre = points.iter().copied().sum::<Vec3>() / points.len() as f32;
            let sun = self.data.characters.sun_at(centre);
            self.shadow = shadow::fit(&points, sun).map(|fit| ShadowView { fit, casters });
        }
    }

    /// Draw order: opaque and cut-out geometry by material, then blended
    /// geometry from far to near, filtered by `Sector::graphic_sectors`
    /// visibility from `vis_eye` (so overlapping outdoor/indoor sectors such as
    /// `Swamp_60` Sector 164 never slice through interior cellars like Sector 117).
    pub fn draw_order(&self, eye: Vec3) -> Vec<usize> {
        self.draw_order_with_vis(eye, eye)
    }

    pub fn draw_order_with_vis(&self, eye: Vec3, vis_eye: Vec3) -> Vec<usize> {
        let player_pos = self.player().map(|(p, _, _)| p);
        let vis = self.data.environment.visible_sectors(vis_eye, player_pos);
        let visible = |i: usize| {
            let d = &self.draws[i];
            if d.vertices.is_empty() {
                return false;
            }
            match (&vis, d.sector) {
                (Some(set), Some(sec)) => set.contains(&sec),
                _ => true,
            }
        };
        let blended = |i: &usize| self.draws[*i].blend.is_blended();
        let (blend, mut solid): (Vec<usize>, Vec<usize>) = (0..self.draws.len()).filter(|&i| visible(i)).partition(blended);
        solid.sort_by_key(|&i| {
            let d = &self.draws[i];
            (d.blend, d.cull, d.material)
        });
        let (mut surfaces, others): (Vec<usize>, Vec<usize>) = blend.into_iter().partition(|&i| self.draws[i].plane.is_some());
        let under_a_surface = |i: &usize| {
            surfaces
                .iter()
                .any(|&s| self.draws[s].plane.is_some_and(|(n, _)| n.z > 0.7) && self.draws[*i].behind(&self.draws[s], eye))
        };
        let (mut under, mut rest): (Vec<usize>, Vec<usize>) = others.into_iter().partition(under_a_surface);
        let distance = |i: usize| self.draws[i].center.distance_squared(eye);
        for group in [&mut under, &mut surfaces, &mut rest] {
            group.sort_by(|&a, &b| distance(b).total_cmp(&distance(a)));
            solid.extend_from_slice(group);
        }
        solid
    }

    pub fn plant_triangles(&self) -> usize {
        self.data.plant_triangles
    }

    pub fn triangles(&self) -> usize {
        self.data.triangles
    }

    pub fn reflective_surfaces(&self) -> usize {
        self.draws.iter().filter(|d| d.plane.is_some()).count()
    }

    pub fn fog_at(&self, eye: Vec3) -> Option<Fog> {
        self.data.environment.fog_at(eye)
    }

    pub fn modern(&self) -> bool {
        self.modern
    }

    /// Switches modern materials on or off.
    pub fn set_modern(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, on: bool) {
        if self.modern != on {
            self.modern = on;
            self.rebuild_materials(device, queue, renderer);
        }
    }

    /// Flat horizontal modern water surfaces: plane (normal up, distance) and
    /// the XY extent (min, max). Vertical magic mirrors are excluded so footstep
    /// and helicopter ripples never project onto vertical walls.
    pub fn water_surfaces(&self) -> impl Iterator<Item = ((Vec3, f32), Vec3, Vec3)> + '_ {
        self.draws
            .iter()
            .filter(|d| d.blend == Blend::Water)
            .filter_map(|d| d.plane.filter(|(n, _)| n.z > 0.7).map(|p| (p, d.lo, d.hi)))
    }

    /// The reflective surface whose plane to render reflections for: the nearest
    /// currently visible non-acid water (or vertical magic mirror portal) surface
    /// facing the camera, ignoring culled sectors and overhead terraces above
    /// the eye (which otherwise steal reflections when the camera rises slightly,
    /// e.g. `Swamp_81` Sector 199 at `z = -27.6` vs Sector 176 at `z = -35.4`).
    pub fn reflection_plane(&self, eye: Vec3) -> Option<(Vec3, f32)> {
        let player_pos = self.player().map(|(p, _, _)| p);
        let vis = self.data.environment.visible_sectors(eye, player_pos);
        let distance = |lo: Vec3, hi: Vec3| eye.clamp(lo, hi).distance(eye);
        let candidates = self
            .draws
            .iter()
            .filter(|d| {
                !d.vertices.is_empty()
                    && d.blend == Blend::Water
                    && !self.data.materials[d.material].water().is_some_and(|w| w.acid || w.lava)
                    && match (&vis, d.sector) {
                        (Some(set), Some(sec)) => set.contains(&sec),
                        _ => true,
                    }
            })
            .filter_map(|d| d.plane.map(|p| (p, d.lo, d.hi)));
        // Prefer surfaces whose front side faces the camera (`n · eye >= d - 0.5`),
        // falling back to any visible surface only if the camera is underwater.
        let mut best_front: Option<((Vec3, f32), f32)> = None;
        let mut best_any: Option<((Vec3, f32), f32)> = None;
        for (plane, lo, hi) in candidates {
            let (n, d) = plane;
            let dist = distance(lo, hi);
            if n.dot(eye) >= d - 0.5 {
                if best_front.is_none_or(|(_, bd)| dist < bd) {
                    best_front = Some((plane, dist));
                }
            }
            if best_any.is_none_or(|(_, bd)| dist < bd) {
                best_any = Some((plane, dist));
            }
        }
        best_front.or(best_any).map(|(p, _)| p)
    }

    pub fn missing(&self) -> &[String] {
        &self.data.missing
    }

    /// Visible 3D volumetric torch flames for the current camera (empty when
    /// modern materials are disabled).
    pub fn visible_flames(&self, eye: Vec3) -> Vec<super::flame::FlameInstance> {
        if !self.modern || self.data.flames.is_empty() {
            return Vec::new();
        }
        let player_pos = self.player().map(|(p, _, _)| p);
        let vis = self.data.environment.visible_sectors(eye, player_pos);
        self.data
            .flames
            .iter()
            .copied()
            .filter(|f| {
                f.center.distance_squared(eye) < 180.0 * 180.0
                    && match (&vis, f.sector) {
                        (Some(set), Some(sec)) => set.contains(&sec),
                        _ => true,
                    }
            })
            .collect()
    }
}

fn blend_of(m: &MaterialData, textures: &[TextureSlot], modern: bool) -> Blend {
    if modern && m.water().is_some() {
        return Blend::Water;
    }
    if modern && (m.crystal().is_some() || m.glass().is_some() || m.bubble().is_some() || m.gold().is_some()) {
        return Blend::Crystal;
    }
    let first = &textures[m.layers[0].texture];
    if m.additive || first.light {
        return Blend::Additive;
    }
    if m.weighted || m.reflective() {
        return Blend::Alpha;
    }
    // In `Rayman3.exe` (`0x47eb24`), layer 0 `operation == 2` is an opaque
    // base pass — textures with an alpha channel (such as `Tower_10`'s
    // `tower/tow_machine_chrome.gf`) use alpha as a chrome/envmap mask rather
    // than screen transparency.
    if m.layer0_op == 2 {
        return if first.transparent && first.data.alpha == AlphaUse::Cutout {
            Blend::Cutout
        } else {
            Blend::Opaque
        };
    }
    match (first.transparent, first.data.alpha) {
        (false, _) | (true, AlphaUse::None) => Blend::Opaque,
        (true, AlphaUse::Cutout) => Blend::Cutout,
        (true, AlphaUse::Blend) => Blend::Alpha,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(z: [f32; 4]) -> Vec<Vec3> {
        let p = [Vec3::new(0.0, 0.0, z[0]), Vec3::new(10.0, 0.0, z[1]), Vec3::new(10.0, 10.0, z[2]), Vec3::new(0.0, 10.0, z[3])];
        vec![p[0], p[1], p[2], p[0], p[2], p[3]]
    }

    #[test]
    fn flat_surfaces_have_an_upward_plane() {
        let (n, d) = horizontal_plane(&quad([2.0; 4])).unwrap();
        assert!((n - Vec3::Z).length() < 1e-5 && (d - 2.0).abs() < 1e-5);
        // wound the other way (seen from below): the normal still points up
        let mut down = quad([2.0; 4]);
        down.reverse();
        assert!(horizontal_plane(&down).unwrap().0.z > 0.99);
    }

    fn vertex(p: [f32; 3]) -> Vertex {
        Vertex { position: p, color: [1.0; 4], uv0: [0.0; 2], uv1: [0.0; 2], weights: [1.0; 2], wind: [0.0; 4], normal: [0.0, 0.0, 1.0] }
    }

    #[test]
    fn a_moved_object_is_its_rest_vertices_moved_and_a_hidden_one_is_a_point() {
        let rest = [vertex([1.0, 0.0, 0.0]), vertex([0.0, 1.0, 0.0]), vertex([0.0, 0.0, 1.0])];
        let delta = Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let moved = moved_vertices(&rest, delta, true);
        // (1,0,0) turns to (0,1,0), then 10 along X
        assert!((Vec3::from(moved[0].position) - Vec3::new(10.0, 1.0, 0.0)).length() < 1e-5);
        assert!((Vec3::from(moved[2].position) - Vec3::new(10.0, 0.0, 1.0)).length() < 1e-5);
        // everything but the position stays as it was
        assert_eq!(moved[1].color, rest[1].color);
        let hidden = moved_vertices(&rest, delta, false);
        assert!(hidden.iter().all(|v| v.position == rest[0].position));
    }

    #[test]
    fn animation_frames_loop() {
        // eyes: open 2 s, closed 0.2 s
        let ends = [2.0, 2.2];
        assert_eq!(animation_frame(&ends, 0.0), 0);
        assert_eq!(animation_frame(&ends, 1.99), 0);
        assert_eq!(animation_frame(&ends, 2.1), 1);
        assert_eq!(animation_frame(&ends, 2.3), 0);
        assert_eq!(animation_frame(&[0.0], 5.0), 0);
    }

    #[test]
    fn walls_and_bumpy_surfaces_have_none() {
        let wall = vec![Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 10.0)];
        assert!(horizontal_plane(&wall).is_none());
        assert!(horizontal_plane(&quad([0.0, 0.0, 3.0, 0.0])).is_none());
    }

    #[test]
    fn layer0_op2_with_alpha_mask_stays_opaque() {
        let mut data = TextureData::solid([200, 100, 50, 140]);
        data.alpha = AlphaUse::Blend;
        let tex = TextureSlot {
            path: "tower/tow_machine_chrome.gf".to_owned(),
            source: None,
            data,
            transparent: true,
            light: false,
        };
        let mat = MaterialData {
            layers: vec![LayerData { texture: 0, wrap: repeat(), scroll: [0.0; 2] }],
            layer0_op: 2,
            operation: 1,
            additive: false,
            weighted: false,
            cull: true,
            animation: Vec::new(),
            skin_textures: Vec::new(),
            modern: None,
            receives_shadow: true,
            source: None,
        };
        assert_eq!(blend_of(&mat, &[tex], true), Blend::Opaque);
    }

    #[test]
    fn intro_and_wood_have_water_and_shadows() {
        let Some(dir) = r3_data::install::guess() else { return };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        for name in ["intro_10", "intro_15", "wood_10"] {
            let level = Level::load(&dir, name).unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
            let lighting = super::super::lighting::Lighting::new(&sectors);
            let mut n_water = 0;
            for inst in &geo.instances {
                let mesh = &geo.meshes[&inst.mesh];
                for part in &mesh.parts {
                    if let Some(m) = part.material.and_then(|p| geo.materials.get(&p)) {
                        let names: Vec<String> = m.layers.iter().filter_map(|l| r3_data::level::TextureInfo::read(&level.memory, l.texture).ok().map(|t| t.archive_path().to_ascii_lowercase())).collect();
                        if names.iter().any(|n| matches!(modern.get(n), Some(crate::modern::ModernLook::Water(_)))) {
                            n_water += 1;
                        }
                    }
                }
            }
            let spawn = level.header.fix_character_placements.first().map(|(_, m)| Vec3::from(m.position())).unwrap_or(Vec3::ZERO);
            let sun = super::super::lighting::sun_of(&lighting.at(spawn));
            assert!(n_water > 0, "{name} should have modern water draws");
            assert!(sun.strength >= 0.4, "{name} should cast readable character shadows (got {})", sun.strength);
        }
    }

    #[test]
    fn intro_10_coplanar_riverbed_is_recessed_below_water() {
        let Some(dir) = r3_data::install::guess() else { return };
        let level = Level::load(&dir, "intro_10").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        let water_pond2 = data
            .draws
            .iter()
            .find(|d| {
                data.materials[d.material].water().is_some()
                    && d.vertices.len() == 45 * 3
                    && d.lo[0] > 350.0
            })
            .expect("intro_10 pond 2 water surface");
        let riverbed_pond2 = data
            .draws
            .iter()
            .find(|d| {
                data.materials[d.material].water().is_none()
                    && !data.materials[d.material].additive
                    && d.vertices.len() == 45 * 3
                    && d.lo[0] > 350.0
            })
            .expect("intro_10 pond 2 riverbed");
        assert!(
            water_pond2.lo[2] - riverbed_pond2.lo[2] > 1.0,
            "coplanar riverbed should be recessed below water surface (water z={}, bed z={})",
            water_pond2.lo[2],
            riverbed_pond2.lo[2],
        );
    }

    #[test]
    fn intro_15_excludes_reflection_proxy_and_hides_mirror_plane() {
        let Some(dir) = r3_data::install::guess() else { return };
        let level = Level::load(&dir, "intro_15").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("assets/materials.toml"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());

        // Reflection-only virtual Sector 269 (draw_flags bit 23) must not leak
        // low-poly duplicate geometry into the main static scene.
        assert!(
            data.draws.iter().all(|d| level.scene.nodes[d.node].parent != Some(269)),
            "reflection-only Sector 269 should be excluded from static draws"
        );
        // Mirror plane node 192 (flags = 0x16 -> INVISIBLE) must be flagged hidden.
        let mirror_draw = data.draws.iter().find(|d| d.node == 192);
        assert!(
            mirror_draw.is_some_and(|d| d.initially_hidden),
            "invisible mirror-plane IPO node 192 must start hidden"
        );
        // Lake surface node 191 (`wood/wood_floor02_night.gf`) must stay visible and use modern water.
        let lake = data.draws.iter().find(|d| d.node == 191).expect("island lake draw");
        assert!(!lake.initially_hidden, "island lake surface should be visible");
        assert!(data.materials[lake.material].water().is_some(), "island lake should use modern water");
    }

    #[test]
    fn moor_00_waterfall_pool_uses_modern_water() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else { return };
        let level = Level::load(&dir, "moor_00").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        let has_pool = data.draws.iter().any(|d| {
            data.materials[d.material].water().is_some()
                && d.lo[0] <= -70.0
                && d.hi[0] >= -50.0
                && d.lo[1] <= -160.0
                && d.hi[1] >= -140.0
                && (d.hi[2] - d.lo[2]).abs() < 0.05
        });
        assert!(has_pool, "moor_00 waterfall base pool (`lande/lan_waterfx.gf`) must render as modern water");
    }

    #[test]
    fn moor_00_globox_bubble_renders_with_bubble_shader_and_nonzero_color() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else { return };
        let level = Level::load(&dir, "moor_00").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let chars = r3_data::level::character::Characters::read(&level).unwrap();
        let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).unwrap());
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        let char_data = super::super::characters::CharacterSceneData::build(&level, chars.clone(), &mut data, &modern, &mut |_| dummy());
        let mut world = r3_sim::World::new(&level, ai, &chars);
        for _ in 0..10 {
            world.step(1.0 / 60.0);
        }
        let bulles = world.find("XAP_GlobAccessoire_Bulles").expect("XAP_GlobAccessoire_Bulles");
        let mut rt = char_data.copy_of(world.actors[bulles].node);
        let state57 = r3_data::level::memory::Ptr::new(r3_data::level::memory::FileId::Lvl, 0x290dc4);
        rt.set(Some(state57), 10.0, Mat4::from_translation(Vec3::new(35.0, -54.0, -6.3)), true, None, &[], None, None, None, None, None, None);
        let mut verts = Vec::new();
        let mut draws = Vec::new();
        char_data.pose_into(&[rt], Vec3::new(46.0, -50.6, -3.7), Vec3::Z, &mut verts, &mut draws);
        assert!(verts.len() >= 1280 * 3 && !draws.is_empty(), "Globox bouncy bubble must be subdivided into a smooth round sphere (got {} tris)", verts.len() / 3);
        let c0 = verts[0].color;
        assert!(c0[0] > 0.1 && c0[3] > 0.5, "bubble vertex color must not multiply to zero (got {c0:?})");
        let mat = &data.materials[draws[0].material];
        assert!(mat.bubble().is_some(), "sfx/pink_txy_reflect.gf must use ModernLook::Bubble");
        assert_eq!(blend_of(mat, &data.textures, true), Blend::Crystal);
    }

    #[test]
    fn flap_bird_vertices_moves_both_wings_symmetrically_around_spine() {
        let rest = vec![
            vertex([0.0, 1.0, 0.0]),  // head
            vertex([-1.0, 0.0, 0.0]), // left wingtip
            vertex([0.0, -1.0, 0.0]), // tail
            vertex([0.0, -1.0, 0.0]), // tail
            vertex([1.0, 0.0, 0.0]),  // right wingtip
            vertex([0.0, 1.0, 0.0]),  // head
        ];
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for step in 0..80 {
            let mut v = rest.clone();
            flap_bird_vertices(&mut v, 0, step as f32 * 0.05);
            let lw = Vec3::from(v[1].position);
            let rw = Vec3::from(v[4].position);
            let head = Vec3::from(v[0].position);
            let tail = Vec3::from(v[2].position);
            // Both wings flap symmetrically at identical height and preserve wing span length.
            assert!((lw.z - rw.z).abs() < 1e-4, "left/right wings must flap symmetrically ({lw:?} vs {rw:?})");
            let mid = (head + tail) * 0.5;
            assert!(((lw - mid).length() - 1.0).abs() < 1e-4, "left wing length must stay constant");
            assert!(((rw - mid).length() - 1.0).abs() < 1e-4, "right wing length must stay constant");
            min_z = min_z.min(lw.z - mid.z);
            max_z = max_z.max(lw.z - mid.z);
        }
        assert!(max_z - min_z > 0.5, "wings must visibly flap above and below spine (range {min_z}..{max_z})");
    }

    #[test]
    fn swamp_60_mirror_portal_acid_potion_and_flapping_birds() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else { return };
        let level = Level::load(&dir, "Swamp_60").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let chars = r3_data::level::character::Characters::read(&level).unwrap();
        let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).unwrap());
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        // Mirror portal (`node 158`) must be tagged as a vertical magic mirror portal
        // with a vertical plane whose normal points into the room toward Rayman.
        let mirror = data.draws.iter().find(|d| d.node == 158).expect("Swamp_60 mirror node 158");
        let mirror_water = data.materials[mirror.material].water().expect("mirror must use water pipeline");
        assert!(mirror_water.portal, "Swamp_60 mirror portal must set portal=true");
        let (n, d) = mirror.plane.expect("Swamp_60 mirror must have a vertical reflection plane");
        assert!(n[2].abs() < 0.15, "mirror plane must be vertical (got n={n:?})");
        let room_pt = Vec3::new(-92.7, -19.6, -21.8);
        assert!(Vec3::from(n).dot(room_pt) > d, "mirror plane normal must face into room toward Rayman");

        // Ambient sky birds (`mar_birds2.gf`) must register as flapping bird movers.
        data.world = Some(r3_sim::World::new(&level, ai, &chars));
        let movers = LevelScene::build_movers(&data);
        assert!(movers.iter().any(|m| m.has_birds), "Swamp_60 ambient birds must be flagged for wing flapping");

        // Cauldron potion & thrown globs (`sfx/bouillasse.gf`) must resolve to acid water.
        let _char_data = super::super::characters::CharacterSceneData::build(&level, chars, &mut data, &modern, &mut |_| dummy());
        let has_bouillasse_acid = data.materials.iter().any(|m| {
            m.water().is_some_and(|w| w.acid)
                && m.layers.iter().any(|l| data.textures[l.texture].path == "sfx/bouillasse.gf")
        });
        assert!(has_bouillasse_acid, "Swamp_60 cauldron/potion `sfx/bouillasse.gf` must use modern acid shader");
    }

    #[test]
    fn swamp_81_water_reflection_plane_stays_locked_when_rising() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else { return };
        let level = Level::load(&dir, "Swamp_81").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).unwrap();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        data.environment = Environment::new(&sectors);
        for eye in [Vec3::new(-178.7, 140.9, -31.6), Vec3::new(-177.8, 140.2, -31.2)] {
            let vis = data.environment.visible_sectors(eye, Some(eye));
            let best = data
                .draws
                .iter()
                .filter(|d| {
                    !d.initially_hidden
                        && data.materials[d.material].water().is_some_and(|w| !w.acid)
                        && match (&vis, d.sector) {
                            (Some(set), Some(sec)) => set.contains(&sec),
                            _ => true,
                        }
                })
                .filter_map(|d| d.plane.map(|(n, dist)| ((Vec3::from(n), dist), Vec3::from(d.lo), Vec3::from(d.hi))))
                .filter(|((n, dist), _, _)| n.dot(eye) >= *dist - 0.5)
                .min_by(|(_, lo1, hi1), (_, lo2, hi2)| {
                    eye.clamp(*lo1, *hi1).distance(eye).total_cmp(&eye.clamp(*lo2, *hi2).distance(eye))
                })
                .map(|((_n, dist), _, _)| dist)
                .expect("visible front-facing water plane in Swamp_81");
            assert!(
                (best - -35.4).abs() < 1.0,
                "reflection plane at {eye:?} must stay on lower pond z≈-35.4, not overhead terrace (got z={best:.2})"
            );
        }
    }

    #[test]
    fn animate_boiling_surface_displaces_interior_pins_rim_and_updates_normals() {
        // Simple 4-triangle fan centered at (0, 0, 3) with outer rim at r = 5.0
        let center = vertex([0.0, 0.0, 3.0]);
        let r0 = vertex([5.0, 0.0, 3.0]);
        let r1 = vertex([0.0, 5.0, 3.0]);
        let r2 = vertex([-5.0, 0.0, 3.0]);
        let r3 = vertex([0.0, -5.0, 3.0]);
        let rest = vec![center, r0, r1, center, r1, r2, center, r2, r3, center, r3, r0];
        let surface = BoilingSurfaceData { vertices: 0..rest.len() as u32, node: 0, center_xy: [0.0, 0.0], radius: 5.0 };
        let mut rt = build_boiling_runtime(&surface, &rest);
        let mut min_cz = f32::INFINITY;
        let mut max_cz = f32::NEG_INFINITY;
        for step in 0..80 {
            animate_boiling_surface(&rt.rest, &mut rt.live, rt.center_xy, rt.radius, &rt.group_of, rt.group_count, step as f32 * 0.06);
            // Rim vertices stay strictly pinned to rest positions.
            for &rim_idx in &[1usize, 2, 4, 5, 7, 8, 10, 11] {
                assert_eq!(rt.live[rim_idx].position, rt.rest[rim_idx].position, "rim vertex {rim_idx} must stay sealed");
            }
            // All shared center corners move identically (zero cracks) and share identical smooth normals.
            for &c_idx in &[3usize, 6, 9] {
                assert_eq!(rt.live[c_idx].position, rt.live[0].position, "shared center corners must never tear");
                assert_eq!(rt.live[c_idx].normal, rt.live[0].normal, "shared center corners must share smooth normal");
            }
            min_cz = min_cz.min(rt.live[0].position[2]);
            max_cz = max_cz.max(rt.live[0].position[2]);
        }
        assert!(max_cz - min_cz > 0.4, "cauldron center must visibly heave in 3D (z range {min_cz:.2}..{max_cz:.2})");
    }

    #[test]
    fn swamp_60_cauldron_potion_registers_for_geometry_animation() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else { return };
        let level = Level::load(&dir, "Swamp_60").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };
        let data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        assert_eq!(data.boiling_surfaces.len(), 1, "Swamp_60 should register exactly Bégoniax's cauldron liquid mesh");
        let cauldron = &data.boiling_surfaces[0];
        assert_eq!(cauldron.node, 213, "Swamp_60 cauldron potion should be static node 213");
        assert_eq!(cauldron.vertices.len(), 810, "Swamp_60 cauldron potion has 270 triangles (810 vertices)");
        assert!((cauldron.radius - 5.05).abs() < 0.3, "cauldron radius should be ~5.05u (got {})", cauldron.radius);
    }

    #[test]
    fn factory_lava_flash_10_gold_crowns_and_cart_collision() {
        let Some(dir) = std::env::var_os("R3_DATA").map(std::path::PathBuf::from).or_else(r3_data::install::guess).and_then(|d| r3_data::install::data_dir(&d)) else { return };
        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let dummy = || TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
        };

        // 1. All 5 factory levels must resolve their molten surfaces to modern lava
        //    (static visible pools OR script-controlled rising lava SPOs like `fact_22`).
        for name in ["fact_22", "fact_34", "fact_40", "fact_50", "fact_55"] {
            let level = Level::load(&dir, name).unwrap();
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
            let chars = r3_data::level::character::Characters::read(&level).unwrap();
            let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).unwrap());
            let world = r3_sim::World::new(&level, ai, &chars);
            let data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
            let lava_draws = data
                .draws
                .iter()
                .filter(|d| {
                    (!d.initially_hidden || world.spo_for_node(d.node).is_some())
                        && data.materials[d.material].water().is_some_and(|w| w.lava)
                })
                .count();
            assert!(lava_draws > 0, "{name} should have glowing modern lava draws (visible or SPO-driven)");
        }

        // 2. flash_10 crown material (`sfx/gold02_txy_reflect.gf`) must resolve to Gold + Blend::Crystal,
        //    and rebuilding camera collision with `world` attached must exclude moving SPOs (cart & switch).
        let level = Level::load(&dir, "flash_10").unwrap();
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).unwrap();
        let chars = r3_data::level::character::Characters::read(&level).unwrap();
        let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).unwrap());
        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());
        let _char_data = super::super::characters::CharacterSceneData::build(&level, chars.clone(), &mut data, &modern, &mut |_| dummy());
        let crown_mat = data
            .materials
            .iter()
            .find(|m| m.layers.iter().any(|l| data.textures[l.texture].path == "sfx/gold02_txy_reflect.gf"))
            .expect("flash_10 crown material");
        assert!(crown_mat.gold().is_some(), "flash_10 crown must use ModernLook::Gold");
        assert_eq!(blend_of(crown_mat, &data.textures, true), Blend::Crystal, "modern gold crowns must route to crystal/metallic pass");

        data.world = Some(r3_sim::World::new(&level, ai, &chars));
        data.rebuild_camera_collision();
        let focus = Vec3::new(282.0, -250.0, -96.5);
        let cam = Vec3::new(282.0, -255.4, -95.0);
        assert!(
            data.camera_collision.ray(focus, cam, false).is_none(),
            "script-moved gondola cart and rotating switch must not block the camera ray in flash_10"
        );
    }
}
