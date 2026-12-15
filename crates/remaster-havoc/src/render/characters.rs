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
    /// True for Rayman's opaque 3D body/suit/fist parts that receive Curved
    /// PN-Triangle smoothing in modern mode.
    smoothable: bool,
}

/// Precomputed unit geodesic icosphere (`dirs` + outward CCW `tris`) shared by
/// volumetric 3D Lum shells so posing emits zero heap allocations per shell.
#[derive(Debug, Clone)]
struct UnitSphere {
    dirs: Vec<Vec3>,
    tris: Vec<[u16; 3]>,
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
    /// Curved PN-Triangle subdivision factor (`3` = 9× smoother triangles for
    /// Rayman in modern mode; `0` = draw as authored).
    smooth_subdiv: u8,
    /// True for meshes belonging to Rayman (receives dynamic water wetness &
    /// warm skin/fabric SSS hints in `Vertex::wind`).
    is_rayman: bool,
    /// Volumetric 3D Red Lum upgrade `(half_radius, hot_core_uv)` for legacy
    /// cylindrical `look_at == 1` Lum quads (`charact/newredlum.gf`, `lum_red.gf`).
    volumetric_lum: Option<(f32, [f32; 2])>,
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
    lum_sphere_inner: Option<UnitSphere>,
    lum_sphere_outer: Option<UnitSphere>,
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
        // Identify all meshes belonging to Rayman (playable body, cutscene model,
        // Laser-Washing Powder suits, and thrown fists) so modern mode can apply
        // crack-free Curved PN-Triangle smoothing to his low-poly silhouette.
        let mut rayman_meshes: HashSet<Ptr> = HashSet::new();
        for ch in &characters.characters {
            let fam = level
                .scene
                .nodes
                .get(ch.node)
                .and_then(|n| n.character.as_ref())
                .and_then(|c| c.family.as_deref())
                .unwrap_or("");
            if fam.eq_ignore_ascii_case("rayman")
                || fam.eq_ignore_ascii_case("ray_cine")
                || fam.eq_ignore_ascii_case("poing")
            {
                for entry in ch.objects.iter().flatten() {
                    rayman_meshes.insert(entry.mesh);
                }
                for table in ch.object_tables.values() {
                    for entry in table.objects.iter().flatten() {
                        rayman_meshes.insert(entry.mesh);
                    }
                }
            }
        }

        let mut material_slots: HashMap<Option<Ptr>, usize> = HashMap::new();
        let mut meshes = HashMap::new();
        for (at, mesh) in &characters.meshes {
            let is_rayman_mesh = rayman_meshes.contains(at) && mesh.look_at == 0 && mesh.vertices.len() >= 12;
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
                let mat_data = &scene.materials[index];
                let smoothable = is_rayman_mesh && !mat_data.additive && mat_data.layer0_op == 2 && !part.triangles.is_empty();
                parts.push(MeshPart { material: index, diffuse, corners, smoothable });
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
            // Detect legacy cylindrical Red Lum billboard cores (`charact/newredlum.gf`
            // and `charact/lum_red.gf`) which collapse into a flat vertical sliver
            // when viewed from above, so modern mode renders them as true 3D glowing
            // volumetric multi-shell plasma orbs.
            let volumetric_lum = if mesh.look_at == 1 && parts.len() == 1 && parts[0].corners.len() <= 12 {
                let tex_path = scene
                    .materials
                    .get(parts[0].material)
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| t.path.as_str())
                    .unwrap_or("");
                let core_uv = if tex_path == "charact/newredlum.gf" {
                    Some([0.75, 0.25])
                } else if tex_path == "charact/lum_red.gf" {
                    Some([0.50, 0.50])
                } else {
                    None
                };
                core_uv.map(|uv| {
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = Vec3::splat(f32::NEG_INFINITY);
                    for &p in &verts {
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                    let half_r = ((hi.y - lo.y).max(hi.z - lo.z) * 0.5).max(0.25);
                    (half_r, uv)
                })
            } else {
                None
            };
            let smooth_subdiv = if parts.iter().any(|p| p.smoothable) { 3 } else { 0 };
            meshes.insert(
                *at,
                CharacterMesh {
                    vertices: verts,
                    normals,
                    parts,
                    look_at: mesh.look_at,
                    bones,
                    weights,
                    smooth_subdiv,
                    is_rayman: rayman_meshes.contains(at),
                    volumetric_lum,
                },
            );
        }
        let characters_list = characters
            .characters
            .into_iter()
            .filter(|c| c.objects.iter().any(|o| o.is_some()) || c.object_tables.values().any(|t| t.objects.iter().any(|o| o.is_some())))
            .collect();
        let templates = level.always.templates.iter().map(|&(_, node)| node).collect();
        CharacterSceneData {
            banks: characters.banks,
            characters: characters_list,
            meshes,
            templates,
            lighting: Lighting::default(),
            lum_sphere_inner: Some(UnitSphere::icosphere(1)),
            lum_sphere_outer: Some(UnitSphere::icosphere(2)),
        }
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
    pub fn pose(&self, runtime: &[CharacterRuntime], eye: Vec3, cam_up: Vec3, modern: bool, rayman_wetness: f32) -> (Vec<Vertex>, Vec<PosedDraw>) {
        let mut vertices = Vec::new();
        let mut draws = Vec::new();
        self.pose_into(runtime, eye, cam_up, modern, rayman_wetness, &mut vertices, &mut draws);
        (vertices, draws)
    }

    /// Poses `runtime` into existing vertex and draw buffers, orienting
    /// `look_at` billboard meshes (Red Lums, powerup glows, grapple rings,
    /// projectiles) toward the camera at `eye` with up vector `cam_up`.
    pub fn pose_into(&self, runtime: &[CharacterRuntime], eye: Vec3, cam_up: Vec3, modern: bool, rayman_wetness: f32, vertices: &mut Vec<Vertex>, draws: &mut Vec<PosedDraw>) {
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
                // In modern mode, upgrade cylindrical Red Lum billboards (`look_at = 1`)
                // to full spherical orientation (`2`) AND layer a 3D multi-shell
                // volumetric glowing orb so they never flatten to a thin line from above.
                let effective_look_at = if modern && mesh.volumetric_lum.is_some() { 2 } else { mesh.look_at };
                let object = if effective_look_at != 0 {
                    billboard_matrix(raw_object, effective_look_at, eye, cam_up)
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
                let char_extra = if modern {
                    if mesh.is_rayman {
                        [rayman_wetness.clamp(0.0, 1.0), 0.36, 0.0, 0.0]
                    } else {
                        [0.0, 0.16, 0.0, 0.0]
                    }
                } else {
                    [0.0; 4]
                };
                let welded = (modern && mesh.smooth_subdiv > 1).then(|| welded_smooth_normals(&posed, &mesh.parts, mirrored));
                for part in &mesh.parts {
                    let start = vertices.len() as u32;
                    let mut center = Vec3::ZERO;
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = Vec3::splat(f32::NEG_INFINITY);
                    if let (true, Some(welded)) = (part.smoothable, welded.as_deref()) {
                        emit_pn_subdivided_part(part, &posed, welded, mirrored, &lit, char_extra, vertices, &mut center, &mut lo, &mut hi);
                    } else {
                        let dim = if modern && mesh.volumetric_lum.is_some() { 0.55 } else { 1.0 };
                        for tri in part.corners.chunks_exact(3) {
                            let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
                            for k in order {
                                let (vi, uv0, uv1) = tri[k];
                                let Some(&(p, n)) = posed.get(vi as usize) else { continue };
                                let light = lit.shade(p, n);
                                let d = part.diffuse;
                                vertices.push(Vertex {
                                    position: p.into(),
                                    color: [d[0] * light.x * dim, d[1] * light.y * dim, d[2] * light.z * dim, d[3]],
                                    uv0,
                                    uv1,
                                    weights: [1.0; 2],
                                    wind: char_extra,
                                    normal: n.into(),
                                });
                                center += p;
                                lo = lo.min(p);
                                hi = hi.max(p);
                            }
                        }
                    }
                    if let (true, Some((half_r, core_uv))) = (modern, mesh.volumetric_lum) {
                        let scale = (raw_object.x_axis.truncate().length()
                            + raw_object.y_axis.truncate().length()
                            + raw_object.z_axis.truncate().length())
                            * (1.0 / 3.0);
                        let lum_center = raw_object.w_axis.truncate();
                        let r_base = half_r * scale;
                        if r_base > 0.01 {
                            if let (Some(inner), Some(outer)) = (self.lum_sphere_inner.as_ref(), self.lum_sphere_outer.as_ref()) {
                                emit_volumetric_lum_shells(
                                    lum_center,
                                    r_base,
                                    core_uv,
                                    eye,
                                    inner,
                                    outer,
                                    vertices,
                                    &mut center,
                                    &mut lo,
                                    &mut hi,
                                );
                            }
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

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes position-welded smooth vertex normals and local surface coherence
/// (`|sum(area * n)| / sum(area)`) across all smoothable parts of a posed mesh.
/// Because duplicate vertices along UV seams share the exact quantized 3D key,
/// they receive identical welded normals and coherence, guaranteeing watertight
/// crack-free Curved PN-Triangle boundaries.
fn welded_smooth_normals(posed: &[(Vec3, Vec3)], parts: &[MeshPart], mirrored: bool) -> Vec<(Vec3, f32)> {
    let quant = |p: Vec3| -> [i32; 3] { [(p.x * 1000.0).round() as i32, (p.y * 1000.0).round() as i32, (p.z * 1000.0).round() as i32] };
    let mut accum: HashMap<[i32; 3], (Vec3, f32)> = HashMap::with_capacity(posed.len());
    let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
    for part in parts {
        if !part.smoothable {
            continue;
        }
        for tri in part.corners.chunks_exact(3) {
            let Some(&(p0, _)) = posed.get(tri[order[0]].0 as usize) else { continue };
            let Some(&(p1, _)) = posed.get(tri[order[1]].0 as usize) else { continue };
            let Some(&(p2, _)) = posed.get(tri[order[2]].0 as usize) else { continue };
            let fn_area = (p1 - p0).cross(p2 - p0);
            let area = fn_area.length();
            if area <= 1e-10 {
                continue;
            }
            for p in [p0, p1, p2] {
                let entry = accum.entry(quant(p)).or_insert((Vec3::ZERO, 0.0));
                entry.0 += fn_area;
                entry.1 += area;
            }
        }
    }
    posed
        .iter()
        .map(|&(p, fallback_n)| {
            if let Some(&(sum_n, sum_area)) = accum.get(&quant(p)) {
                let len = sum_n.length();
                if len > 1e-7 && sum_area > 1e-7 {
                    return (sum_n / len, (len / sum_area).clamp(0.0, 1.0));
                }
            }
            (fallback_n, 0.0)
        })
        .collect()
}

/// Evaluates a 3×3 Curved PN-Triangle subdivision (9 sub-triangles per authored
/// triangle) for Rayman's solid body/hands/shoes/suit meshes. Edge Bezier
/// curvature uses welded normals and symmetric coherence damping so shared UV
/// seam edges stay 100% crack-free while flat shoe soles and hard creases stay
/// crisp and rounded domes/nose/fingers become silky smooth.
#[allow(clippy::too_many_arguments)]
fn emit_pn_subdivided_part(
    part: &MeshPart,
    posed: &[(Vec3, Vec3)],
    welded: &[(Vec3, f32)],
    mirrored: bool,
    lit: &super::lighting::Lit,
    char_extra: [f32; 4],
    vertices: &mut Vec<Vertex>,
    center: &mut Vec3,
    lo: &mut Vec3,
    hi: &mut Vec3,
) {
    const T: f32 = 1.0 / 3.0;
    const BARY: [[f32; 3]; 10] = [
        [1.0, 0.0, 0.0],
        [2.0 * T, T, 0.0],
        [T, 2.0 * T, 0.0],
        [0.0, 1.0, 0.0],
        [2.0 * T, 0.0, T],
        [T, T, T],
        [0.0, 2.0 * T, T],
        [T, 0.0, 2.0 * T],
        [0.0, T, 2.0 * T],
        [0.0, 0.0, 1.0],
    ];
    const SUB_TRIS: [[usize; 3]; 9] = [
        [0, 1, 4],
        [1, 5, 4],
        [1, 2, 5],
        [2, 6, 5],
        [2, 3, 6],
        [4, 5, 7],
        [5, 8, 7],
        [5, 6, 8],
        [7, 8, 9],
    ];
    let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
    let d = part.diffuse;
    vertices.reserve(part.corners.len() * 9);
    for tri in part.corners.chunks_exact(3) {
        let (i0, uv0_0, uv1_0) = tri[order[0]];
        let (i1, uv0_1, uv1_1) = tri[order[1]];
        let (i2, uv0_2, uv1_2) = tri[order[2]];
        let (Some(&(p0, an0)), Some(&(p1, an1)), Some(&(p2, an2))) = (posed.get(i0 as usize), posed.get(i1 as usize), posed.get(i2 as usize)) else {
            continue;
        };
        let (wn0, c0) = welded[i0 as usize];
        let (wn1, c1) = welded[i1 as usize];
        let (wn2, c2) = welded[i2 as usize];

        let edge_curve = |na: Vec3, ca: f32, nb: Vec3, cb: f32| -> f32 {
            smoothstep(0.60, 0.86, ca.min(cb)) * smoothstep(0.18, 0.62, na.dot(nb))
        };
        let k01 = edge_curve(wn0, c0, wn1, c1);
        let k12 = edge_curve(wn1, c1, wn2, c2);
        let k20 = edge_curve(wn2, c2, wn0, c0);

        let proj = |pa: Vec3, na: Vec3, pb: Vec3, k: f32| -> Vec3 { (2.0 * pa + pb - k * (pb - pa).dot(na) * na) * T };
        let b210 = proj(p0, wn0, p1, k01);
        let b120 = proj(p1, wn1, p0, k01);
        let b021 = proj(p1, wn1, p2, k12);
        let b012 = proj(p2, wn2, p1, k12);
        let b102 = proj(p2, wn2, p0, k20);
        let b201 = proj(p0, wn0, p2, k20);
        let e = (b210 + b120 + b021 + b012 + b102 + b201) * (1.0 / 6.0);
        let v_mid = (p0 + p1 + p2) * T;
        let b111 = e + (e - v_mid) * 0.5;

        // Blend authored normal toward smooth welded normal except on sharp artistic creases.
        let shade_n = |an: Vec3, wn: Vec3| -> Vec3 {
            let blend = smoothstep(0.45, 0.72, an.dot(wn));
            an.lerp(wn, blend).normalize_or(an)
        };
        let sn0 = shade_n(an0, wn0);
        let sn1 = shade_n(an1, wn1);
        let sn2 = shade_n(an2, wn2);

        let mut grid = [Vertex {
            position: [0.0; 3],
            color: [1.0; 4],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            weights: [1.0; 2],
            wind: [0.0; 4],
            normal: [0.0, 0.0, 1.0],
        }; 10];
        for (idx, &[w, u, v]) in BARY.iter().enumerate() {
            let p = p0 * (w * w * w)
                + p1 * (u * u * u)
                + p2 * (v * v * v)
                + b210 * (3.0 * w * w * u)
                + b120 * (3.0 * w * u * u)
                + b201 * (3.0 * w * w * v)
                + b102 * (3.0 * w * v * v)
                + b021 * (3.0 * u * u * v)
                + b012 * (3.0 * u * v * v)
                + b111 * (6.0 * w * u * v);
            let n = (sn0 * w + sn1 * u + sn2 * v).normalize_or(sn0);
            let light = lit.shade(p, n);
            let uv0 = [uv0_0[0] * w + uv0_1[0] * u + uv0_2[0] * v, uv0_0[1] * w + uv0_1[1] * u + uv0_2[1] * v];
            let uv1 = [uv1_0[0] * w + uv1_1[0] * u + uv1_2[0] * v, uv1_0[1] * w + uv1_1[1] * u + uv1_2[1] * v];
            grid[idx] = Vertex {
                position: p.into(),
                color: [d[0] * light.x, d[1] * light.y, d[2] * light.z, d[3]],
                uv0,
                uv1,
                weights: [1.0; 2],
                wind: char_extra,
                normal: n.into(),
            };
        }
        for [a, b, c] in SUB_TRIS {
            for idx in [a, b, c] {
                let vtx = grid[idx];
                let p = Vec3::from(vtx.position);
                vertices.push(vtx);
                *center += p;
                *lo = lo.min(p);
                *hi = hi.max(p);
            }
        }
    }
}

/// Emits three nested 3D additive plasma shells for a Red Lum (`charact/newredlum.gf`
/// or `charact/lum_red.gf`), with view-angle `pow(max(N·V, 0), p)` falloff so
/// edges feather seamlessly into open air and the Lum reads as a glowing 3D
/// volumetric orb from straight overhead as well as side views.
#[allow(clippy::too_many_arguments)]
fn emit_volumetric_lum_shells(
    lum_center: Vec3,
    r_base: f32,
    core_uv: [f32; 2],
    eye: Vec3,
    inner: &UnitSphere,
    outer: &UnitSphere,
    vertices: &mut Vec<Vertex>,
    center: &mut Vec3,
    lo: &mut Vec3,
    hi: &mut Vec3,
) {
    let shells: [(&UnitSphere, f32, f32, [f32; 3]); 3] = [
        (inner, 0.16 * r_base, 0.65, [1.20, 0.96, 0.72]),
        (outer, 0.30 * r_base, 1.35, [1.10, 0.28, 0.18]),
        (outer, 0.48 * r_base, 2.30, [0.64, 0.08, 0.05]),
    ];
    for (sphere, radius, power, rgb) in shells {
        vertices.reserve(sphere.tris.len() * 3);
        for &[a, b, c] in &sphere.tris {
            for vi in [a, b, c] {
                let n = sphere.dirs[vi as usize];
                let p = lum_center + n * radius;
                let view = (eye - p).normalize_or(Vec3::Z);
                let ndv = n.dot(view).max(0.0);
                let glow = if ndv > 0.0 { ndv.powf(power) } else { 0.0 };
                vertices.push(Vertex {
                    position: p.into(),
                    color: [rgb[0] * glow, rgb[1] * glow, rgb[2] * glow, 1.0],
                    uv0: core_uv,
                    uv1: core_uv,
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: n.into(),
                });
                *center += p;
                *lo = lo.min(p);
                *hi = hi.max(p);
            }
        }
    }
}

impl UnitSphere {
    fn icosphere(subdivisions: u32) -> Self {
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
        for tri in &mut tris {
            let (va, vb, vc) = (dirs[tri[0] as usize], dirs[tri[1] as usize], dirs[tri[2] as usize]);
            if (vb - va).cross(vc - va).dot(va + vb + vc) < 0.0 {
                tri.swap(1, 2);
            }
        }
        Self { dirs, tris }
    }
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

    #[test]
    fn pn_subdivision_curves_smooth_mesh_without_uv_seam_cracks() {
        let posed = vec![
            (Vec3::new(1.0, 0.0, 0.0), Vec3::X),
            (Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
            (Vec3::new(0.0, 0.0, 1.0), Vec3::Z),
            // Duplicate UV-seam vertices sharing the (1,0,0)-(0,0,1) edge:
            (Vec3::new(1.0, 0.0, 0.0), Vec3::X),
            (Vec3::new(0.0, 0.0, 1.0), Vec3::Z),
            (Vec3::new(0.0, -1.0, 0.0), -Vec3::Y),
        ];
        let part = MeshPart {
            material: 0,
            diffuse: [1.0; 4],
            corners: vec![
                (0, [0.0, 0.0], [0.0, 0.0]),
                (1, [1.0, 0.0], [0.0, 0.0]),
                (2, [0.0, 1.0], [0.0, 0.0]),
                (3, [0.0, 0.0], [0.0, 0.0]),
                (4, [0.0, 1.0], [0.0, 0.0]),
                (5, [1.0, 0.0], [0.0, 0.0]),
            ],
            smoothable: true,
        };
        let welded = welded_smooth_normals(&posed, &[part.clone()], false);
        assert!((welded[0].0 - welded[3].0).length() < 1e-6, "seam duplicates must share welded normal");
        assert!((welded[2].0 - welded[4].0).length() < 1e-6, "seam duplicates must share welded normal");

        let lit = Lighting::default().at(Vec3::ZERO);
        let mut verts = Vec::new();
        let mut center = Vec3::ZERO;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        emit_pn_subdivided_part(&part, &posed, &welded, false, &lit, [0.0; 4], &mut verts, &mut center, &mut lo, &mut hi);
        assert_eq!(verts.len(), 2 * 9 * 3, "2 triangles × 9 sub-tris × 3 verts");
        assert!(verts.iter().all(|v| v.position.iter().all(|c| c.is_finite()) && v.normal.iter().all(|c| c.is_finite())));
        let max_sum = verts[..9 * 3].iter().map(|v| v.position[0] + v.position[1] + v.position[2]).fold(0.0f32, f32::max);
        assert!(max_sum > 1.08, "curved PN-triangle should bulge outward smoothly, got max x+y+z={max_sum}");
    }

    #[test]
    fn volumetric_lum_shells_have_full_3d_thickness_from_above() {
        let inner = UnitSphere::icosphere(1);
        let outer = UnitSphere::icosphere(2);
        let center_pt = Vec3::new(5.0, -3.0, 2.0);
        let eye_above = center_pt + Vec3::new(0.0, 0.0, 6.0);
        let mut verts = Vec::new();
        let mut c = Vec3::ZERO;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        emit_volumetric_lum_shells(center_pt, 0.70, [0.75, 0.25], eye_above, &inner, &outer, &mut verts, &mut c, &mut lo, &mut hi);
        assert!(!verts.is_empty());
        let size = hi - lo;
        assert!(size.x > 0.6 && size.y > 0.6 && size.z > 0.6, "Lum shells must span all 3 axes, got {size:?}");
        let top_lit = verts.iter().any(|v| v.position[2] > center_pt.z + 0.1 && v.color[0] > 0.8);
        assert!(top_lit, "top hemisphere facing overhead camera must glow brightly");
    }
}
