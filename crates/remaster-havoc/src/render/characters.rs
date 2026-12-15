//! Characters in the level viewer: their meshes, posed by their current
//! state's animation every frame and skinned on the CPU (a level has a few
//! dozen characters of a thousand vertices or so).
//!
//! Characters are lit by the lights of the sector they stand in
//! (`lighting.rs`), vertex by vertex.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use r3_data::level::anim::AnimBank;
use r3_data::level::character::{CharacterModel, Characters, MorphTarget};
use r3_data::level::memory::Ptr;
use r3_data::level::scene::NodeId;
use r3_data::level::Level;
use r3_sim::ChannelOverride;

use super::level::{LevelSceneData, TextureLookup, Vertex};
use super::lighting::{sun_of, Lighting};
use super::shadow::Sun;
use crate::modern::ModernMaterials;

/// A triangle list of a character mesh with one material.
#[derive(Debug, Clone)]
struct MeshPart {
    material: usize,
    diffuse: [f32; 4],
    /// Per triangle corner: vertex index, texture coordinates of both layers.
    corners: Vec<(u16, [f32; 2], [f32; 2])>,
}

#[derive(Debug, Clone)]
struct CharacterMesh {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    parts: Vec<MeshPart>,
    /// Billboard mode from the level's `GeometricObject` (`0` = normal 3D,
    /// `1` = cylindrical around world +Z, `2` = full spherical toward camera).
    look_at: u32,
    /// Skinned meshes: bone matrices (mesh to bone space) and per-vertex weights.
    bones: Vec<Mat4>,
    weights: Vec<Vec<(u8, f32)>>,
}

#[derive(Debug, Clone, Default)]
pub struct CharacterSceneData {
    banks: Vec<AnimBank>,
    characters: Vec<CharacterModel>,
    meshes: HashMap<Ptr, CharacterMesh>,
    /// The always pool's templates: never drawn themselves, only their
    /// copies made during play.
    templates: HashSet<NodeId>,
    lighting: Lighting,
}

/// What a character is doing: its state and how far into its animation, and
/// where it stands once the simulation moves it.
#[derive(Debug, Clone)]
pub struct CharacterRuntime {
    /// The scene node it stands for: copies of a template share its node.
    node: NodeId,
    /// Index into the models (none: nothing to draw).
    model: Option<usize>,
    state: Option<Ptr>,
    frame: f32,
    /// Instead of where the level put it.
    transform: Option<Mat4>,
    visible: bool,
    /// A light the character carries: ambient, the direction it shines along, colour.
    internal_light: Option<(Vec3, Vec3, Vec3)>,
    /// Sub-animations played over the state's: (animation in the bank,
    /// frame, how far blended in), the later over the earlier.
    sub_animations: [Option<(u16, f32, f32)>; MAX_SUB_ANIMATIONS],
    /// The animation a smooth change of state blends from: (animation,
    /// frame, how far the state's has taken over).
    blend_from: Option<(u16, f32, f32)>,
    /// Channels hidden via `DeactivateChannel(id)` (e.g. Rayman's hands on
    /// channel `0x6f` = 111 during `intro_10` / `intro_15`).
    hidden_channels: Option<Arc<HashSet<i16>>>,
    /// Per-channel transform overrides (`SetModuleAbsolutePosition`, `RotateModule*`, `ZoomModule`).
    channel_overrides: Option<Arc<HashMap<i16, ChannelOverride>>>,
    /// Alternate object table (`ChangeCurrentObjectTable`), or `None` for initial.
    object_table: Option<Ptr>,
    /// Active object-table slot swaps (`SwapLinkTableObjects`).
    object_swaps: Option<Arc<Vec<(u16, u16)>>>,
    /// Active cutscene animation override `(bank, a3d, frame)` when driven by `StartCine`.
    cine_anim: Option<(usize, u16, f32)>,
}

/// The most sub-animations drawn over a character's animation at once (the
/// latest ones); Rayman plays at most two, one for each fist.
const MAX_SUB_ANIMATIONS: usize = 4;

impl CharacterRuntime {
    /// Takes over what the simulation says the character does.
    pub fn set(
        &mut self,
        state: Option<Ptr>,
        frame: f32,
        transform: Mat4,
        visible: bool,
        internal_light: Option<(Vec3, Vec3, Vec3)>,
        sub_animations: &[(u16, f32, f32)],
        blend_from: Option<(u16, f32, f32)>,
        hidden_channels: Option<Arc<HashSet<i16>>>,
        channel_overrides: Option<Arc<HashMap<i16, ChannelOverride>>>,
        object_table: Option<Ptr>,
        object_swaps: Option<Arc<Vec<(u16, u16)>>>,
        cine_anim: Option<(usize, u16, f32)>,
    ) {
        let mut subs = [None; MAX_SUB_ANIMATIONS];
        let latest = &sub_animations[sub_animations.len().saturating_sub(MAX_SUB_ANIMATIONS)..];
        for (slot, s) in subs.iter_mut().zip(latest) {
            *slot = Some(*s);
        }
        *self = CharacterRuntime {
            node: self.node,
            model: self.model,
            state,
            frame,
            transform: Some(transform),
            visible,
            internal_light,
            sub_animations: subs,
            blend_from,
            hidden_channels,
            channel_overrides,
            object_table,
            object_swaps,
            cine_anim,
        };
    }

    /// The scene node it stands for.
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// A copy of this character placed at `transform` and made visible, for
    /// cheap character lists (`CreateCheapCharacterList`).
    pub fn at(&self, transform: Mat4) -> CharacterRuntime {
        CharacterRuntime { transform: Some(transform), visible: true, ..self.clone() }
    }
}

/// A posed character draw: material, vertex range, centre, world AABB, and
/// whether backface culling must be suppressed (e.g. camera-facing effect quads).
pub struct PosedDraw {
    pub material: usize,
    pub vertices: Range<u32>,
    pub center: Vec3,
    pub lo: Vec3,
    pub hi: Vec3,
    pub force_double_sided: bool,
}

impl CharacterSceneData {
    /// Prepares the characters' meshes, adding their materials to `scene`.
    pub fn build(level: &Level, characters: Characters, scene: &mut LevelSceneData, modern: &ModernMaterials, resolve: &mut dyn FnMut(&str) -> TextureLookup) -> CharacterSceneData {
        let mut material_slots: HashMap<Option<Ptr>, usize> = HashMap::new();
        let mut meshes = HashMap::new();
        for (at, mesh) in &characters.meshes {
            let mut parts = Vec::new();
            for part in &mesh.parts {
                let material = part.material.and_then(|p| characters.materials.get(&p));
                let index = *material_slots.entry(part.material).or_insert_with(|| scene.add_material(level, material, Some(mesh), modern, resolve));
                let layers: Vec<_> = material.map(|m| m.layers.iter().take(2).collect()).unwrap_or_default();
                let mut corners = Vec::with_capacity(part.triangles.len() * 3);
                for (t, tri) in part.triangles.iter().enumerate() {
                    for (corner, &vi) in tri.iter().enumerate() {
                        let mut uv = [[0.0; 2]; 2];
                        for (k, layer) in layers.iter().enumerate() {
                            if !part.uv_maps.is_empty() {
                                let map = &part.uv_maps[layer.uv_map as usize % part.uv_maps.len()];
                                let [u, v] = part.uvs[map[t][corner] as usize];
                                uv[k] = [u, 1.0 - v];
                            }
                        }
                        corners.push((vi, uv[0], uv[1]));
                    }
                }
                let diffuse = material.map_or([1.0; 4], |m| {
                    let d = m.diffuse;
                    // Environment-mapped / chrome spheres (e.g. Globox's plum-juice
                    // bubble `sfx/pink_txy_reflect.gf`) author diffuse = [0,0,0,0]
                    // in CPA so only their reflection layer drew; keep them visible.
                    if d[0] + d[1] + d[2] < 1e-4 { [1.0; 4] } else { d }
                });
                parts.push(MeshPart { material: index, diffuse, corners });
            }
            let (bones, weights) = match &mesh.deform {
                Some(d) => (d.bones.iter().map(Mat4::from_cols_array_2d).collect(), d.weights.clone()),
                None => (Vec::new(), Vec::new()),
            };
            let (mut verts, mut normals) = {
                let v: Vec<Vec3> = mesh.vertices.iter().map(|v| Vec3::from(*v)).collect();
                let n: Vec<Vec3> = if mesh.normals.len() == v.len() {
                    mesh.normals.iter().map(|v| Vec3::from(*v)).collect()
                } else {
                    // Fallback: smooth area-weighted vertex normals from triangle faces.
                    let mut acc = vec![Vec3::ZERO; v.len()];
                    for p in &mesh.parts {
                        for &[a, b, c] in &p.triangles {
                            let (ia, ib, ic) = (a as usize, b as usize, c as usize);
                            if let (Some(&va), Some(&vb), Some(&vc)) = (v.get(ia), v.get(ib), v.get(ic)) {
                                let fn_area = (vb - va).cross(vc - va);
                                acc[ia] += fn_area;
                                acc[ib] += fn_area;
                                acc[ic] += fn_area;
                            }
                        }
                    }
                    acc.into_iter().map(|n| n.normalize_or(Vec3::Z)).collect()
                };
                (v, n)
            };
            // Replace low-poly rigid bubble spheres (e.g. Globox's 168-triangle
            // plum-juice bubble `sfx/pink_txy_reflect.gf`) with a smooth 1280-tri
            // subdivided ellipsoid matched to the exact authored center & radii
            // so its silhouette is genuinely round instead of polygonal.
            if bones.is_empty()
                && parts.len() == 1
                && scene.materials[parts[0].material].bubble().is_some()
                && verts.len() >= 12
                && parts[0].corners.len() / 3 < 600
            {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for &p in &verts {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                let center = (lo + hi) * 0.5;
                let radii = (hi - lo) * 0.5;
                let min_r = radii.min_element();
                let max_r = radii.max_element();
                if min_r > 0.05 && max_r / min_r < 3.0 {
                    let (sv, sn, sc) = smooth_ellipsoid(center, radii, 3);
                    verts = sv;
                    normals = sn;
                    parts[0].corners = sc;
                }
            }
            meshes.insert(
                *at,
                CharacterMesh {
                    vertices: verts,
                    normals,
                    parts,
                    look_at: mesh.look_at,
                    bones,
                    weights,
                },
            );
        }
        let characters_list = characters
            .characters
            .into_iter()
            .filter(|c| c.objects.iter().any(|o| o.is_some()) || c.object_tables.values().any(|t| t.objects.iter().any(|o| o.is_some())))
            .collect();
        let templates = level.always.templates.iter().map(|&(_, node)| node).collect();
        CharacterSceneData { banks: characters.banks, characters: characters_list, meshes, templates, lighting: Lighting::default() }
    }

    pub fn count(&self) -> usize {
        self.characters.len()
    }

    /// The sun at a place (the strongest parallel light of the sector there).
    pub fn sun_at(&self, position: Vec3) -> Sun {
        sun_of(&self.lighting.at(position))
    }

    /// The level's lights, which light the characters.
    pub fn set_lighting(&mut self, lighting: Lighting) {
        self.lighting = lighting;
    }

    /// Every character in its current state, at the start of its
    /// animation (the templates hidden).
    pub fn start(&self) -> Vec<CharacterRuntime> {
        (0..self.characters.len()).map(|i| self.runtime(Some(i), self.characters[i].node, !self.templates.contains(&self.characters[i].node))).collect()
    }

    fn runtime(&self, model: Option<usize>, node: NodeId, visible: bool) -> CharacterRuntime {
        let state = model.map(|m| &self.characters[m]).and_then(|c| c.state.or_else(|| c.states.keys().next().copied()));
        CharacterRuntime {
            node,
            model,
            state,
            frame: 0.0,
            transform: None,
            visible,
            internal_light: None,
            sub_animations: [None; MAX_SUB_ANIMATIONS],
            blend_from: None,
            hidden_channels: None,
            channel_overrides: None,
            object_table: None,
            object_swaps: None,
            cine_anim: None,
        }
    }

    /// A character for a copy of the template at `node`, hidden until the
    /// simulation places it (templates without a mesh draw nothing).
    pub fn copy_of(&self, node: NodeId) -> CharacterRuntime {
        self.runtime(self.characters.iter().position(|c| c.node == node), node, false)
    }

    /// The scene nodes the characters stand for, in the order of the runtimes.
    pub fn nodes(&self) -> Vec<NodeId> {
        self.characters.iter().map(|c| c.node).collect()
    }

    /// Advances the animations by `dt` seconds, for when no simulation does.
    pub fn advance(&self, runtime: &mut [CharacterRuntime], dt: f32) {
        for rt in runtime.iter_mut() {
            let Some(model) = rt.model.map(|m| &self.characters[m]) else { continue };
            let bank = &self.banks[model.bank];
            let Some(state) = rt.state.and_then(|s| model.states.get(&s)) else { continue };
            let Some(animation) = state.animation.map(|a| a as usize) else { continue };
            let Some(frames) = bank.frames(animation) else { continue };
            rt.frame += dt * state.speed as f32;
            if rt.frame >= frames as f32 {
                // the animation ended: on to the next state, or round again
                match state.next.filter(|n| *n != state.at && model.states.contains_key(n)) {
                    Some(next) => {
                        rt.state = Some(next);
                        rt.frame = 0.0;
                    }
                    None => rt.frame %= frames as f32,
                }
            }
        }
    }

    /// Poses every character: world-space vertices and their draws.
    pub fn pose(&self, runtime: &[CharacterRuntime], eye: Vec3, cam_up: Vec3) -> (Vec<Vertex>, Vec<PosedDraw>) {
        let mut vertices = Vec::new();
        let mut draws = Vec::new();
        self.pose_into(runtime, eye, cam_up, &mut vertices, &mut draws);
        (vertices, draws)
    }

    /// Poses `runtime` into existing vertex and draw buffers, orienting
    /// `look_at` billboard meshes (Red Lums, powerup glows, grapple rings,
    /// projectiles) toward the camera at `eye` with up vector `cam_up`.
    pub fn pose_into(&self, runtime: &[CharacterRuntime], eye: Vec3, cam_up: Vec3, vertices: &mut Vec<Vertex>, draws: &mut Vec<PosedDraw>) {
        for rt in runtime {
            if !rt.visible {
                continue;
            }
            let Some(model) = rt.model.map(|m| &self.characters[m]) else { continue };
            let pose = if let Some((bank_idx, a3d, frame)) = rt.cine_anim {
                let Some(bank) = self.banks.get(bank_idx) else { continue };
                let Ok(pose) = bank.pose(a3d as usize, frame) else { continue };
                pose
            } else {
                let bank = &self.banks[model.bank];
                let Some(state) = rt.state.and_then(|s| model.states.get(&s)) else { continue };
                let Some(animation) = state.animation.map(|a| a as usize) else { continue };
                let overlays: Vec<(usize, f32, f32)> = rt.sub_animations.iter().flatten().map(|&(a, f, w)| (a as usize, f, w)).collect();
                let from = rt.blend_from.map(|(a, f, w)| (a as usize, f, w));
                let Ok(pose) = bank.pose_with(animation, rt.frame, &overlays, from) else { continue };
                pose
            };
            let character = rt.transform.unwrap_or_else(|| Mat4::from_cols_array_2d(&model.transform));
            let mut lit = self.lighting.at(character.w_axis.truncate());
            if let Some((ambient, direction, color)) = rt.internal_light {
                lit.add_own_light(ambient, direction, color);
            }
            let channel_worlds = r3_sim::apply_channel_overrides(character, &pose, rt.channel_overrides.as_deref());
            let (objects, morph_targets) = rt
                .object_table
                .and_then(|p| model.object_tables.get(&p))
                .map(|t| (&t.objects, &t.morph_targets))
                .unwrap_or((&model.objects, &model.morph_targets));
            for (ci, channel) in pose.channels.iter().enumerate() {
                if rt.hidden_channels.as_deref().is_some_and(|h| h.contains(&channel.id)) {
                    continue;
                }
                let slot = channel.object.map(|mut o| {
                    if let Some(swaps) = rt.object_swaps.as_deref() {
                        for &(a, b) in swaps {
                            if o == a {
                                o = b;
                            } else if o == b {
                                o = a;
                            }
                        }
                    }
                    o
                });
                let Some(entry) = slot.and_then(|o| objects.get(o as usize).copied().flatten()) else { continue };
                let Some(mesh) = self.meshes.get(&entry.mesh) else { continue };
                let raw_object = channel_worlds[ci] * Mat4::from_scale(Vec3::from(entry.scale));
                let object = if mesh.look_at != 0 {
                    billboard_matrix(raw_object, mesh.look_at, eye, cam_up)
                } else {
                    raw_object
                };
                // per bone: mesh space to world
                let skin: Vec<Mat4> = if mesh.bones.is_empty() {
                    vec![object]
                } else {
                    let mut skin = vec![object; mesh.bones.len()];
                    for &(mesh_channel, bone, link) in &pose.bone_links {
                        if mesh_channel == ci && bone < mesh.bones.len() {
                            skin[bone] = channel_worlds[link] * mesh.bones[bone];
                        }
                    }
                    skin
                };
                // morphing (faces, mouths): only apply targets authored for this
                // exact base mesh so swapped suit/helmet meshes never receive
                // bare-head facial vertex offsets (which caused idle spikes).
                let morphed = (!channel.morphs.is_empty()).then(|| morph(entry.mesh, &mesh.vertices, &channel.morphs, morph_targets));
                let source = morphed.as_deref().unwrap_or(&mesh.vertices);
                let posed: Vec<(Vec3, Vec3)> = (0..mesh.vertices.len())
                    .map(|i| {
                        let v = source[i];
                        let n = mesh.normals.get(i).copied().unwrap_or(Vec3::Z);
                        match mesh.weights.get(i) {
                            Some(ws) if !mesh.bones.is_empty() => {
                                let (mut p, mut nn) = (Vec3::ZERO, Vec3::ZERO);
                                for &(b, w) in ws {
                                    let m = skin[(b as usize).min(skin.len() - 1)];
                                    p += m.transform_point3(v) * w;
                                    nn += m.transform_vector3(n) * w;
                                }
                                (p, nn.normalize_or(Vec3::Z))
                            }
                            _ => (object.transform_point3(v), object.transform_vector3(n).normalize_or(Vec3::Z)),
                        }
                    })
                    .collect();
                // a mirrored object (negative scale) winds the other way
                let mirrored = object.determinant() < 0.0;
                for part in &mesh.parts {
                    let start = vertices.len() as u32;
                    let mut center = Vec3::ZERO;
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = Vec3::splat(f32::NEG_INFINITY);
                    for tri in part.corners.chunks_exact(3) {
                        let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
                        for k in order {
                            let (vi, uv0, uv1) = tri[k];
                            let Some(&(p, n)) = posed.get(vi as usize) else { continue };
                            let light = lit.shade(p, n);
                            let d = part.diffuse;
                            vertices.push(Vertex {
                                position: p.into(),
                                color: [d[0] * light.x, d[1] * light.y, d[2] * light.z, d[3]],
                                uv0,
                                uv1,
                                weights: [1.0; 2],
                                wind: [0.0; 4],
                                normal: n.into(),
                            });
                            center += p;
                            lo = lo.min(p);
                            hi = hi.max(p);
                        }
                    }
                    let end = vertices.len() as u32;
                    if end > start {
                        draws.push(PosedDraw {
                            material: part.material,
                            vertices: start..end,
                            center: center / (end - start) as f32,
                            lo,
                            hi,
                            force_double_sided: false,
                        });
                    }
                }
            }
        }
    }
}

/// Orients a `look_at` billboard mesh (whose local YZ plane has front normal
/// `+X`) to face `eye` while preserving its world translation and scale.
pub(crate) fn billboard_matrix(object: Mat4, look_at: u32, eye: Vec3, cam_up: Vec3) -> Mat4 {
    let pos = object.w_axis.truncate();
    let sx = object.x_axis.truncate().length();
    let sy = object.y_axis.truncate().length();
    let sz = object.z_axis.truncate().length();
    let (x, y, z) = match look_at {
        // Cylindrical billboard around world +Z: local +X faces camera horizontally.
        1 => {
            let x = Vec3::new(eye.x - pos.x, eye.y - pos.y, 0.0).normalize_or(Vec3::X);
            let z = Vec3::Z;
            let y = z.cross(x);
            (x, y, z)
        }
        // Full spherical billboard: local +X faces camera directly, +Z aligns with cam_up.
        _ => {
            let x = (eye - pos).normalize_or(Vec3::X);
            let mut y = cam_up.cross(x);
            if y.length_squared() < 1e-6 {
                y = Vec3::Z.cross(x);
            }
            let y = y.normalize_or(Vec3::Y);
            let z = x.cross(y);
            (x, y, z)
        }
    };
    Mat4::from_cols((x * sx).extend(0.0), (y * sy).extend(0.0), (z * sz).extend(0.0), pos.extend(1.0))
}

/// A mesh's vertices with morph targets applied: each target's offsets, times
/// how far it is morphed, are added — ONLY when `target.mesh == mesh` so
/// swapped suit/helmet meshes never inherit facial morphs authored for Rayman's
/// bare head mesh.
fn morph(mesh: Ptr, vertices: &[Vec3], morphs: &[(u16, f32)], targets: &HashMap<u16, MorphTarget>) -> Vec<Vec3> {
    let mut out = vertices.to_vec();
    for &(object, progress) in morphs {
        let Some(target) = targets.get(&object) else { continue };
        if target.mesh != mesh {
            continue;
        }
        for &(i, offset) in &target.vertices {
            if let Some(v) = out.get_mut(i as usize) {
                *v += Vec3::from(offset) * progress;
            }
        }
    }
    out
}

/// Builds an outward-wound, uniformly subdivided icosphere fitted to
/// `(center, radii)` with analytical smooth ellipsoid normals. Used to upgrade
/// low-poly bubble spheres (168 triangles) into silky-round bubbles (1280 tris).
pub(crate) fn smooth_ellipsoid(center: Vec3, radii: Vec3, subdivisions: u32) -> (Vec<Vec3>, Vec<Vec3>, Vec<(u16, [f32; 2], [f32; 2])>) {
    let phi = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let mut dirs: Vec<Vec3> = vec![
        Vec3::new(-1.0, phi, 0.0),
        Vec3::new(1.0, phi, 0.0),
        Vec3::new(-1.0, -phi, 0.0),
        Vec3::new(1.0, -phi, 0.0),
        Vec3::new(0.0, -1.0, phi),
        Vec3::new(0.0, 1.0, phi),
        Vec3::new(0.0, -1.0, -phi),
        Vec3::new(0.0, 1.0, -phi),
        Vec3::new(phi, 0.0, -1.0),
        Vec3::new(phi, 0.0, 1.0),
        Vec3::new(-phi, 0.0, -1.0),
        Vec3::new(-phi, 0.0, 1.0),
    ]
    .into_iter()
    .map(Vec3::normalize)
    .collect();
    let mut tris: Vec<[u16; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..subdivisions {
        let mut mid_cache: HashMap<(u16, u16), u16> = HashMap::new();
        let mut next = Vec::with_capacity(tris.len() * 4);
        let mut midpoint = |a: u16, b: u16, dirs: &mut Vec<Vec3>| -> u16 {
            let key = if a < b { (a, b) } else { (b, a) };
            *mid_cache.entry(key).or_insert_with(|| {
                let idx = dirs.len() as u16;
                dirs.push((dirs[a as usize] + dirs[b as usize]).normalize());
                idx
            })
        };
        for [a, b, c] in tris {
            let ab = midpoint(a, b, &mut dirs);
            let bc = midpoint(b, c, &mut dirs);
            let ca = midpoint(c, a, &mut dirs);
            next.push([a, ab, ca]);
            next.push([b, bc, ab]);
            next.push([c, ca, bc]);
            next.push([ab, bc, ca]);
        }
        tris = next;
    }
    let inv_r = Vec3::new(1.0 / radii.x.max(1e-4), 1.0 / radii.y.max(1e-4), 1.0 / radii.z.max(1e-4));
    let verts: Vec<Vec3> = dirs.iter().map(|&d| center + d * radii).collect();
    let normals: Vec<Vec3> = dirs.iter().map(|&d| (d * inv_r).normalize_or(Vec3::Z)).collect();
    let uvs: Vec<[f32; 2]> = dirs
        .iter()
        .map(|&d| {
            let u = d.y.atan2(d.x) / std::f32::consts::TAU + 0.5;
            let v = d.z.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
            [u, v]
        })
        .collect();
    let mut corners = Vec::with_capacity(tris.len() * 3);
    for [a, mut b, mut c] in tris {
        let (va, vb, vc) = (verts[a as usize], verts[b as usize], verts[c as usize]);
        if (vb - va).cross(vc - va).dot((va + vb + vc) / 3.0 - center) < 0.0 {
            std::mem::swap(&mut b, &mut c);
        }
        for vi in [a, b, c] {
            let uv = uvs[vi as usize];
            corners.push((vi, uv, uv));
        }
    }
    (verts, normals, corners)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets() -> HashMap<u16, MorphTarget> {
        let at = Ptr::new(r3_data::level::memory::FileId::Lvl, 0);
        HashMap::from([
            (5, MorphTarget { mesh: at, vertices: vec![(0, [1.0, 0.0, 0.0]), (2, [0.0, 2.0, 0.0])] }),
            (6, MorphTarget { mesh: at, vertices: vec![(0, [0.0, 0.0, 4.0]), (99, [9.0, 9.0, 9.0])] }),
        ])
    }

    #[test]
    fn a_morph_adds_its_offsets_by_how_far_it_goes() {
        let at = Ptr::new(r3_data::level::memory::FileId::Lvl, 0);
        let base = vec![Vec3::ZERO, Vec3::ONE, Vec3::ONE];
        let half = morph(at, &base, &[(5, 0.5)], &targets());
        assert_eq!(half, vec![Vec3::new(0.5, 0.0, 0.0), Vec3::ONE, Vec3::new(1.0, 2.0, 1.0)]);
        // not at all: the mesh as it is
        assert_eq!(morph(at, &base, &[(5, 0.0)], &targets()), base);
    }

    #[test]
    fn morphs_add_up_and_ignore_what_does_not_exist() {
        let at = Ptr::new(r3_data::level::memory::FileId::Lvl, 0);
        let base = vec![Vec3::ZERO, Vec3::ONE, Vec3::ONE];
        let both = morph(at, &base, &[(5, 1.0), (6, 0.25), (7, 1.0)], &targets());
        // vertex 99 isn't in the mesh, target 7 isn't known: neither does harm
        assert_eq!(both[0], Vec3::new(1.0, 0.0, 1.0));
        assert_eq!(both.len(), 3);
    }

    #[test]
    fn morph_skips_targets_for_swapped_suit_mesh() {
        let helmet = Ptr::new(r3_data::level::memory::FileId::Lvl, 0x1234);
        let base = vec![Vec3::ZERO, Vec3::ONE, Vec3::ONE];
        // Targets in `targets()` belong to mesh `lvl:0`, NOT `helmet`: no vertex spikes!
        assert_eq!(morph(helmet, &base, &[(5, 1.0), (6, 1.0)], &targets()), base);
    }

    #[test]
    fn billboard_matrix_faces_camera_from_any_angle() {
        let pos = Vec3::new(10.0, 20.0, 5.0);
        let obj = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::new(1.0, 2.0, 3.0));
        for eye in [pos + Vec3::new(6.0, 0.0, 4.0), pos + Vec3::new(0.0, 6.0, -3.0)] {
            let m = billboard_matrix(obj, 1, eye, Vec3::Z);
            assert!((m.w_axis.truncate() - pos).length() < 1e-5);
            assert!(m.determinant() > 0.0);
            let want_x = Vec3::new(eye.x - pos.x, eye.y - pos.y, 0.0).normalize();
            assert!(m.x_axis.truncate().normalize().dot(want_x) > 0.999);
            assert!(m.z_axis.truncate().normalize().dot(Vec3::Z) > 0.999);
            assert!((m.y_axis.truncate().length() - 2.0).abs() < 1e-5);
            assert!((m.z_axis.truncate().length() - 3.0).abs() < 1e-5);
        }
        let eye = pos + Vec3::new(4.0, -4.0, 5.0);
        let m = billboard_matrix(obj, 2, eye, Vec3::Z);
        let want_x = (eye - pos).normalize();
        assert!(m.x_axis.truncate().normalize().dot(want_x) > 0.999);
        assert!(m.determinant() > 0.0);
    }
}
