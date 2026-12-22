//! Characters in the level viewer: their meshes, posed by their current
//! state's animation every frame and skinned on the CPU (a level has a few
//! dozen characters of a thousand vertices or so).
//!
//! Characters are lit by the lights of the sector they stand in
//! (`lighting.rs`), vertex by vertex.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use glam::{Affine3A, Mat4, Vec3};
use r3_data::level::anim::{AnimBank, Pose, PoseScratch};
use r3_data::level::character::{CharacterModel, Characters, MorphTarget};
use r3_data::level::memory::Ptr;
use r3_data::level::scene::NodeId;
use r3_data::level::Level;
use r3_sim::ChannelOverride;

use super::level::{LevelSceneData, TextureLookup, Vertex};
use super::lighting::{sun_of, Lighting};
use super::shadow::Sun;
use super::tessellate::TessInputTri;
use crate::modern::ModernMaterials;

/// A triangle list of a character mesh with one material.
#[derive(Debug, Clone)]
struct MeshPart {
    material: usize,
    diffuse: [f32; 4],
    /// Self-illumination (`Material.ambient`, mapped to `D3DMATERIAL8.Emissive`
    /// in `Rayman3.exe` `0x4950ca..0x4950fd`).
    ambient: [f32; 4],
    /// True when CPA layer 0 uses `operation == 1` (additive `D3DTOP_SELECTARG1`
    /// of `D3DTA_TEXTURE` in `Rayman3.exe` `0x47f2ef`, unmodulated by lighting).
    unlit_additive: bool,
    /// Per triangle corner: vertex index, texture coordinates of both layers.
    corners: Vec<(u16, [f32; 2], [f32; 2])>,
    /// True for opaque organic parts eligible for GPU adaptive PN-Triangle smoothing.
    smoothable: bool,
    /// True for *Half-Life: Alyx* sloshing liquid-in-glass parts
    /// (`cagbomb_bottle.gf`, `cagoufiole.gf`), which pack per-vessel slosh plane
    /// height & agitation into `Vertex::wind` and render double-sided.
    is_liquid_glass: bool,
    /// True for Reflux's concentric arcane rune shield (`charact/shield.gf`,
    /// `charact/shield_l15.gf`, `sfx/shlid.gf`), rendered double-sided through
    /// `crystal.wgsl` with per-ring bone IDs packed in `uv1`.
    is_rune_shield: bool,
}

/// Precomputed unit geodesic icosphere (`dirs` + outward CCW `tris`) shared by
/// volumetric 3D Lum shells so posing emits zero heap allocations per shell.
#[derive(Debug, Clone)]
struct UnitSphere {
    dirs: Vec<Vec3>,
    tris: Vec<[u16; 3]>,
}

#[derive(Debug, Clone)]
struct ProceduralModernMesh {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    corners: Vec<(u16, [f32; 2], [f32; 2])>,
}

#[derive(Debug, Clone)]
struct ReworkedCharPart {
    material: usize,
    diffuse: [f32; 4],
    ambient: [f32; 4],
    unlit_additive: bool,
    corners: Vec<(u32, [f32; 2])>,
    is_liquid_glass: bool,
}

#[derive(Debug, Clone)]
struct ReworkedCharacterMesh {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    weights: Vec<Vec<(u8, f32)>>,
    parts: Vec<ReworkedCharPart>,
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
    /// True when this mesh has opaque 3D organic parts eligible for GPU
    /// adaptive Curved PN-Triangle tessellation (`subdiv = 2` or `3`).
    can_tessellate: bool,
    /// Precomputed rest-pose vertex-weld group index per vertex (eliminates
    /// per-frame HashMaps while guaranteeing bit-identical normals across UV seams).
    weld_of: Vec<u16>,
    weld_count: usize,
    /// True for meshes belonging to Rayman (receives dynamic water wetness,
    /// warm skin/fabric SSS hints, and extended high-LOD tessellation range).
    is_rayman: bool,
    /// Volumetric 3D Red Lum upgrade `(half_radius, hot_core_uv)` for legacy
    /// cylindrical `look_at == 1` Lum quads (`charact/newredlum.gf`, `lum_red.gf`).
    volumetric_lum: Option<(f32, [f32; 2])>,
    /// High-poly procedural replacement for rigid bubbles (1,280-tri geodesic
    /// ellipsoid) and collectible gemstones (bespoke emerald step-cut, royal
    /// cushion-brilliant ruby, and celestial sunburst marquise cuts) in Modern
    /// mode, keeping the exact original 2003 polygon mesh intact for Classic mode.
    modern_mesh: Option<ProceduralModernMesh>,
    /// Optional external reworked `.obj` mesh loaded from `rework/meshes/`
    /// (with automatic K-NN skin-weight transfer onto the CPA skeleton).
    rework: Option<ReworkedCharacterMesh>,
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

    /// Like [`Self::set`], but reuses existing `Arc` snapshots for
    /// `hidden_channels`, `channel_overrides`, and `object_swaps` when
    /// unchanged so steady-state simulation performs zero heap allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn set_reusing(
        &mut self,
        state: Option<Ptr>,
        frame: f32,
        transform: Mat4,
        visible: bool,
        internal_light: Option<(Vec3, Vec3, Vec3)>,
        sub_animations: &[(u16, f32, f32)],
        blend_from: Option<(u16, f32, f32)>,
        hidden_channels: &HashSet<i16>,
        channel_overrides: &HashMap<i16, ChannelOverride>,
        object_table: Option<Ptr>,
        object_swaps: &[(u16, u16)],
        cine_anim: Option<(usize, u16, f32)>,
    ) {
        let hidden = if hidden_channels.is_empty() {
            None
        } else if self.hidden_channels.as_deref() == Some(hidden_channels) {
            self.hidden_channels.take()
        } else {
            Some(Arc::new(hidden_channels.clone()))
        };
        let overrides = if channel_overrides.is_empty() {
            None
        } else if self.channel_overrides.as_deref() == Some(channel_overrides) {
            self.channel_overrides.take()
        } else {
            Some(Arc::new(channel_overrides.clone()))
        };
        let swaps = if object_swaps.is_empty() {
            None
        } else if self.object_swaps.as_deref().map(Vec::as_slice) == Some(object_swaps) {
            self.object_swaps.take()
        } else {
            Some(Arc::new(object_swaps.to_vec()))
        };
        self.set(
            state,
            frame,
            transform,
            visible,
            internal_light,
            sub_animations,
            blend_from,
            hidden,
            overrides,
            object_table,
            swaps,
            cine_anim,
        );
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

/// Reusable per-frame scratch buffers for [`CharacterSceneData::pose_into_gpu`]
/// so posing hundreds of characters incurs zero per-frame heap allocations.
#[derive(Default)]
pub struct CharacterPoseScratch {
    pose: Pose,
    anim_scratch: PoseScratch,
    channel_worlds: Vec<Mat4>,
    weld_scratch: Vec<(Vec3, f32)>,
    skin: Vec<Affine3A>,
    posed: Vec<(Vec3, Vec3)>,
    posed_lit: Vec<Vec3>,
    tess_sn_lit: Vec<(Vec3, Vec3)>,
    morphed: Vec<Vec3>,
    overlays: Vec<(usize, f32, f32)>,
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
    #[cfg(test)]
    pub fn build(level: &Level, characters: Characters, scene: &mut LevelSceneData, modern: &ModernMaterials, resolve: &mut dyn FnMut(&str) -> TextureLookup) -> CharacterSceneData {
        Self::build_with_rework(level, characters, scene, modern, &crate::rework_mesh::MeshReworkIndex::default(), resolve)
    }

    /// Prepares the characters' meshes with optional external `.obj` overrides from `rework/meshes/`.
    pub fn build_with_rework(
        level: &Level,
        characters: Characters,
        scene: &mut LevelSceneData,
        modern: &ModernMaterials,
        mesh_rework: &crate::rework_mesh::MeshReworkIndex,
        resolve: &mut dyn FnMut(&str) -> TextureLookup,
    ) -> CharacterSceneData {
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
            let is_rayman_mesh = rayman_meshes.contains(at);
            let total_tris: usize = mesh.parts.iter().map(|p| p.triangles.len()).sum();
            let eligible_tess = mesh.look_at == 0
                && mesh.vertices.len() >= 8
                && (is_rayman_mesh || (12..=4500).contains(&total_tris));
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
                let ambient = material.map_or([0.0; 4], |m| m.ambient);
                let mat_data = &scene.materials[index];
                let is_rune_shield = mat_data.rune_shield().is_some();
                let diffuse = if is_rune_shield {
                    [1.0, 1.0, 1.0, if diffuse[3] < 0.05 { 1.0 } else { diffuse[3] }]
                } else {
                    diffuse
                };
                if is_rune_shield {
                    if let Some(deform) = &mesh.deform {
                        // Tag each concentric ring bone of Reflux's shield (`Tower_40`
                        // `charact/shield.gf` & `lept_15` `charact/shield_l15.gf`) into
                        // `uv1 = [ring_id, r_norm]` sorted by radial distance in XZ so
                        // `shade_rune_shield` renders distinct vibrant HDR colors per ring.
                        let mut bone_bounds: HashMap<u8, (f32, f32, f32, usize)> = HashMap::new();
                        for tri in &part.triangles {
                            for &vi in tri {
                                if let Some(&(b, _)) = deform.weights.get(vi as usize).and_then(|w| w.first()) {
                                    let p = mesh.vertices[vi as usize];
                                    let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
                                    let e = bone_bounds.entry(b).or_insert((f32::INFINITY, f32::NEG_INFINITY, 0.0, 0));
                                    e.0 = e.0.min(r);
                                    e.1 = e.1.max(r);
                                    e.2 += r;
                                    e.3 += 1;
                                }
                            }
                        }
                        let mut sorted_bones: Vec<(u8, f32, f32, f32)> = bone_bounds
                            .into_iter()
                            .map(|(b, (rmin, rmax, rsum, cnt))| (b, rmin, rmax, rsum / cnt.max(1) as f32))
                            .collect();
                        sorted_bones.sort_by(|a, b| a.3.total_cmp(&b.3));
                        let bone_info: HashMap<u8, (f32, f32, f32)> = sorted_bones
                            .into_iter()
                            .enumerate()
                            .map(|(rank, (b, rmin, rmax, _))| (b, (rank.min(3) as f32, rmin, rmax)))
                            .collect();
                        for tri_chunk in corners.chunks_exact_mut(3) {
                            let dom_bone = tri_chunk
                                .iter()
                                .find_map(|(vi, _, _)| deform.weights.get(*vi as usize).and_then(|w| w.first()).map(|&(b, _)| b));
                            if let Some((ring_id, rmin, rmax)) = dom_bone.and_then(|b| bone_info.get(&b).copied()) {
                                let span = (rmax - rmin).max(0.05);
                                for (vi, _, uv1) in tri_chunk.iter_mut() {
                                    let p = mesh.vertices[*vi as usize];
                                    let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
                                    let r_norm = ((r - rmin) / span).clamp(0.0, 1.0);
                                    *uv1 = [ring_id, r_norm];
                                }
                            } else {
                                for (_, _, uv1) in tri_chunk.iter_mut() {
                                    *uv1 = [0.0, -1.0];
                                }
                            }
                        }
                    } else {
                        for (_, _, uv1) in &mut corners {
                            *uv1 = [0.0, -1.0];
                        }
                    }
                }
                let unlit_additive = mat_data.layer0_op == 1 && mat_data.bubble().is_none() && !is_rune_shield;
                let is_liquid_glass = mat_data.liquid_glass().is_some();
                let smoothable = eligible_tess
                    && !mat_data.additive
                    && !mat_data.weighted
                    && !mat_data.reflective()
                    && mat_data.bubble().is_none()
                    && !is_rune_shield
                    && !is_liquid_glass
                    && super::level::blend_of(mat_data, &scene.textures, true) == super::Blend::Opaque
                    && !part.triangles.is_empty();
                parts.push(MeshPart { material: index, diffuse, ambient, unlit_additive, corners, smoothable, is_liquid_glass, is_rune_shield });
            }
            let (bones, weights) = match &mesh.deform {
                Some(d) => (d.bones.iter().map(Mat4::from_cols_array_2d).collect(), d.weights.clone()),
                None => (Vec::new(), Vec::new()),
            };
            let (verts, normals) = {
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
            // Build high-poly procedural replacements alongside low-poly rigid
            // collectible gems and bubble spheres so Modern mode renders genuine
            // faceted jewelry cuts and silky-round bubbles while Classic 2003 mode
            // preserves the exact original 2003 meshes.
            let modern_mesh = if bones.is_empty() && parts.len() == 1 && verts.len() >= 4 {
                let mat0 = &scene.materials[parts[0].material];
                let tex0_path = mat0
                    .layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| t.path.as_str())
                    .unwrap_or("");
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for &p in &verts {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                if mat0.crystal().is_some() {
                    super::gems::GemCut::for_texture(tex0_path).map(|cut| {
                        let (gv, gn, gc) = super::gems::build_gem_mesh(cut, lo, hi);
                        ProceduralModernMesh { vertices: gv, normals: gn, corners: gc }
                    })
                } else if mat0.bubble().is_some() && verts.len() >= 12 && parts[0].corners.len() / 3 < 600 {
                    let center = (lo + hi) * 0.5;
                    let radii = (hi - lo) * 0.5;
                    let min_r = radii.min_element();
                    let max_r = radii.max_element();
                    if min_r > 0.05 && max_r / min_r < 3.0 {
                        let (sv, sn, sc) = smooth_ellipsoid(center, radii, 3);
                        Some(ProceduralModernMesh { vertices: sv, normals: sn, corners: sc })
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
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
            let can_tessellate = parts.iter().any(|p| p.smoothable);
            let (weld_of, weld_count) = if can_tessellate {
                precompute_weld_groups(&verts)
            } else {
                (Vec::new(), 0)
            };
            let rework = if !mesh_rework.is_empty() && !parts.is_empty() {
                let hash = crate::rework_mesh::mesh_content_hash(level, mesh, &characters.materials);
                match mesh_rework.load(hash) {
                    Some(Ok(rw)) => {
                        let rw_weights = if bones.is_empty() {
                            Vec::new()
                        } else {
                            crate::rework_mesh::transfer_skin_weights(&verts, &weights, &rw.vertices)
                        };
                        let rw_parts: Vec<ReworkedCharPart> = rw
                            .parts
                            .into_iter()
                            .map(|rp| {
                                let base = &parts[rp.part_index.min(parts.len() - 1)];
                                ReworkedCharPart {
                                    material: base.material,
                                    diffuse: base.diffuse,
                                    ambient: base.ambient,
                                    unlit_additive: base.unlit_additive,
                                    corners: rp.corners,
                                    is_liquid_glass: base.is_liquid_glass,
                                }
                            })
                            .collect();
                        (!rw_parts.is_empty()).then_some(ReworkedCharacterMesh {
                            vertices: rw.vertices,
                            normals: rw.normals,
                            weights: rw_weights,
                            parts: rw_parts,
                        })
                    }
                    Some(Err(err)) => {
                        log::warn!("rework character mesh {:08x}: {err}", hash);
                        None
                    }
                    None => None,
                }
            } else {
                None
            };
            meshes.insert(
                *at,
                CharacterMesh {
                    vertices: verts,
                    normals,
                    parts,
                    look_at: mesh.look_at,
                    bones,
                    weights,
                    can_tessellate,
                    weld_of,
                    weld_count,
                    is_rayman: is_rayman_mesh,
                    volumetric_lum,
                    modern_mesh,
                    rework,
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

    /// Poses every character on CPU (expanding any tessellated draws on CPU for
    /// tests and offline callers that don't run the GPU compute pass).
    #[cfg(test)]
    pub fn pose(&self, runtime: &[CharacterRuntime], eye: Vec3, cam_up: Vec3, modern: bool, rayman_wetness: f32) -> (Vec<Vertex>, Vec<PosedDraw>) {
        let mut vertices = Vec::new();
        let mut draws = Vec::new();
        self.pose_into(runtime, eye, cam_up, modern, rayman_wetness, &mut vertices, &mut draws);
        (vertices, draws)
    }

    /// Poses `runtime` into existing vertex and draw buffers, expanding
    /// tessellated draws on CPU when no GPU compute pass is attached.
    #[cfg(test)]
    pub fn pose_into(&self, runtime: &[CharacterRuntime], eye: Vec3, cam_up: Vec3, modern: bool, rayman_wetness: f32, vertices: &mut Vec<Vertex>, draws: &mut Vec<PosedDraw>) {
        let mut tess_tris = Vec::new();
        let mut tess_draws = Vec::new();
        let mut tess_out_verts = 0u32;
        let mut scratch = CharacterPoseScratch::default();
        self.pose_into_gpu(runtime, eye, cam_up, modern, rayman_wetness, None, None, None, &mut scratch, vertices, draws, &mut tess_tris, &mut tess_draws, &mut tess_out_verts);
        if tess_out_verts > 0 {
            let base = vertices.len() as u32;
            vertices.resize(
                (base + tess_out_verts) as usize,
                Vertex {
                    position: [0.0; 3],
                    color: [1.0; 4],
                    uv0: [0.0; 2],
                    uv1: [0.0; 2],
                    weights: [1.0; 2],
                    wind: [0.0; 4],
                    normal: [0.0, 0.0, 1.0],
                },
            );
            for tri in &tess_tris {
                expand_tess_tri_cpu(tri, base, vertices);
            }
            for mut d in tess_draws {
                d.vertices = (d.vertices.start + base)..(d.vertices.end + base);
                draws.push(d);
            }
        }
    }

    /// Poses `runtime` for the live GPU renderer: plain/billboard/distant draws
    /// emit straight into `(vertices, draws)`, while smoothable characters within
    /// LOD range (`< 42u`) emit compact base triangles into `(tess_tris, tess_draws)`
    /// for parallel Curved PN-Triangle expansion in `tessellate.wgsl`.
    #[allow(clippy::too_many_arguments)]
    pub fn pose_into_gpu(
        &self,
        runtime: &[CharacterRuntime],
        eye: Vec3,
        cam_up: Vec3,
        modern: bool,
        rayman_wetness: f32,
        slosh_by_rt: Option<&HashMap<usize, ([f32; 2], f32)>>,
        visibility: Option<(&super::environment::Environment, &super::environment::VisibleSectors)>,
        cull_frustums: Option<(&super::camera::Frustum, Option<&super::camera::Frustum>)>,
        scratch: &mut CharacterPoseScratch,
        vertices: &mut Vec<Vertex>,
        draws: &mut Vec<PosedDraw>,
        tess_tris: &mut Vec<TessInputTri>,
        tess_draws: &mut Vec<PosedDraw>,
        tess_out_verts: &mut u32,
    ) {
        for (rt_idx, rt) in runtime.iter().enumerate() {
            if !rt.visible {
                continue;
            }
            let Some(model) = rt.model.map(|m| &self.characters[m]) else { continue };
            let character = rt.transform.unwrap_or_else(|| Mat4::from_cols_array_2d(&model.transform));
            let char_pos = character.w_axis.truncate();
            let char_dist_sq = char_pos.distance_squared(eye);
            // Skip skeletal posing, CPU skinning, and GPU uploads for distant characters
            // sitting inside culled sectors or completely behind both main and reflection frustums
            // (keeps all nearby actors within 24u for close point-light & sun shadows).
            if char_dist_sq > 24.0 * 24.0 {
                if let Some((main_f, refl_f)) = cull_frustums {
                    if !main_f.intersects_sphere(char_pos, 28.0) && !refl_f.is_some_and(|rf| rf.intersects_sphere(char_pos, 28.0)) {
                        continue;
                    }
                }
            }
            if char_dist_sq > 45.0 * 45.0 {
                if let Some((env, vis)) = visibility {
                    if !env.is_point_visible_fast(vis, char_pos) {
                        continue;
                    }
                }
            }
            let char_dist = char_dist_sq.sqrt();
            if let Some((bank_idx, a3d, frame)) = rt.cine_anim {
                let Some(bank) = self.banks.get(bank_idx) else { continue };
                if bank.pose_with_into(a3d as usize, frame, &[], None, &mut scratch.pose, &mut scratch.anim_scratch).is_err() {
                    continue;
                }
            } else {
                let bank = &self.banks[model.bank];
                let Some(state) = rt.state.and_then(|s| model.states.get(&s)) else { continue };
                let Some(animation) = state.animation.map(|a| a as usize) else { continue };
                scratch.overlays.clear();
                scratch.overlays.extend(rt.sub_animations.iter().flatten().map(|&(a, f, w)| (a as usize, f, w)));
                let from = rt.blend_from.map(|(a, f, w)| (a as usize, f, w));
                if bank
                    .pose_with_into(animation, rt.frame, &scratch.overlays, from, &mut scratch.pose, &mut scratch.anim_scratch)
                    .is_err()
                {
                    continue;
                }
            }
            let mut lit = self.lighting.at(char_pos);
            if let Some((ambient, direction, color)) = rt.internal_light {
                lit.add_own_light(ambient, direction, color);
            }
            r3_sim::apply_channel_overrides_into(character, &scratch.pose, rt.channel_overrides.as_deref(), &mut scratch.channel_worlds);
            let (objects, morph_targets) = rt
                .object_table
                .and_then(|p| model.object_tables.get(&p))
                .map(|t| (&t.objects, &t.morph_targets))
                .unwrap_or((&model.objects, &model.morph_targets));
            for (ci, channel) in scratch.pose.channels.iter().enumerate() {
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
                let raw_object = scratch.channel_worlds[ci] * Mat4::from_scale(Vec3::from(entry.scale));
                let effective_look_at = if modern && mesh.volumetric_lum.is_some() { 2 } else { mesh.look_at };
                let object = if effective_look_at != 0 {
                    billboard_matrix(raw_object, effective_look_at, eye, cam_up)
                } else {
                    raw_object
                };
                // per bone: mesh space to world (reusing scratch buffer of compact Affine3A)
                scratch.skin.clear();
                let aff = Affine3A::from_mat4(object);
                let is_skinned = !mesh.bones.is_empty();
                if is_skinned {
                    scratch.skin.resize(mesh.bones.len(), aff);
                    for &(mesh_channel, bone, link) in &scratch.pose.bone_links {
                        if mesh_channel == ci && bone < mesh.bones.len() {
                            scratch.skin[bone] = Affine3A::from_mat4(scratch.channel_worlds[link] * mesh.bones[bone]);
                        }
                    }
                }
                let use_rework = modern.then_some(()).and_then(|()| mesh.rework.as_ref());
                let use_modern_mesh = (use_rework.is_none() && modern).then_some(()).and_then(|()| mesh.modern_mesh.as_ref());
                let has_morphs = use_rework.is_none() && use_modern_mesh.is_none() && !channel.morphs.is_empty();
                if has_morphs {
                    morph_into(entry.mesh, &mesh.vertices, &channel.morphs, morph_targets, &mut scratch.morphed);
                }
                let (source, source_normals, active_weights): (&[Vec3], &[Vec3], &[Vec<(u8, f32)>]) = match (use_rework, use_modern_mesh) {
                    (Some(rw), _) => (&rw.vertices, &rw.normals, &rw.weights),
                    (None, Some(pm)) => (&pm.vertices, &pm.normals, &[]),
                    (None, None) => (if has_morphs { &scratch.morphed } else { &mesh.vertices }, &mesh.normals, &mesh.weights),
                };
                scratch.posed.clear();
                scratch.posed.reserve(source.len());
                if !is_skinned || active_weights.is_empty() {
                    for i in 0..source.len() {
                        let v = source[i];
                        let n = source_normals.get(i).copied().unwrap_or(Vec3::Z);
                        scratch.posed.push((aff.transform_point3(v), aff.transform_vector3(n).normalize_or(Vec3::Z)));
                    }
                } else {
                    let skin_max = scratch.skin.len() - 1;
                    for i in 0..source.len() {
                        let v = source[i];
                        let n = source_normals.get(i).copied().unwrap_or(Vec3::Z);
                        let pair = match active_weights.get(i) {
                            Some(ws) if !ws.is_empty() => {
                                let (mut p, mut nn) = (Vec3::ZERO, Vec3::ZERO);
                                for &(b, w) in ws {
                                    let m = scratch.skin[(b as usize).min(skin_max)];
                                    p += m.transform_point3(v) * w;
                                    nn += m.transform_vector3(n) * w;
                                }
                                (p, nn.normalize_or(Vec3::Z))
                            }
                            _ => (aff.transform_point3(v), aff.transform_vector3(n).normalize_or(Vec3::Z)),
                        };
                        scratch.posed.push(pair);
                    }
                }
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
                if let Some(rw) = use_rework {
                    // Precompute vertex lighting ONCE per unique vertex instead of 4-6× per triangle corner.
                    scratch.posed_lit.clear();
                    scratch.posed_lit.extend(scratch.posed.iter().map(|&(p, n)| lit.shade(p, n)));
                    for part in &rw.parts {
                        let start = vertices.len() as u32;
                        let mut center = Vec3::ZERO;
                        let mut lo = Vec3::splat(f32::INFINITY);
                        let mut hi = Vec3::splat(f32::NEG_INFINITY);
                        let liquid_frame = part.is_liquid_glass.then(|| {
                            let mut p_lo = Vec3::splat(f32::INFINITY);
                            let mut p_hi = Vec3::splat(f32::NEG_INFINITY);
                            for &(vi, _) in &part.corners {
                                if let Some(&(p, _)) = scratch.posed.get(vi as usize) {
                                    p_lo = p_lo.min(p);
                                    p_hi = p_hi.max(p);
                                }
                            }
                            let c = (p_lo + p_hi) * 0.5;
                            let half_h = ((p_hi.z - p_lo.z) * 0.5).max(0.08);
                            let (wob, agi) = slosh_by_rt.and_then(|m| m.get(&rt_idx).copied()).unwrap_or(([0.0, 0.0], 0.12));
                            (c, half_h, wob, agi)
                        });
                        vertices.reserve(part.corners.len());
                        let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
                        let d = part.diffuse;
                        let a = part.ambient;
                        for tri in part.corners.chunks_exact(3) {
                            for k in order {
                                let (vi, uv0) = tri[k];
                                let Some(&(p, n)) = scratch.posed.get(vi as usize) else { continue };
                                let color = if part.unlit_additive {
                                    [1.0, 1.0, 1.0, d[3]]
                                } else {
                                    let light = scratch.posed_lit[vi as usize];
                                    [
                                        (d[0] * light.x + a[0]).min(1.45),
                                        (d[1] * light.y + a[1]).min(1.45),
                                        (d[2] * light.z + a[2]).min(1.45),
                                        d[3],
                                    ]
                                };
                                let v_wind = if let Some((vc, half_h, wob, agi)) = liquid_frame {
                                    let h_norm = ((p.z - vc.z) / half_h).clamp(-1.0, 1.0);
                                    let slosh_dz = ((p.x - vc.x) * wob[0] + (p.y - vc.y) * wob[1]) / half_h;
                                    [h_norm, slosh_dz, agi, 1.0]
                                } else {
                                    char_extra
                                };
                                vertices.push(Vertex {
                                    position: p.into(),
                                    color,
                                    uv0,
                                    uv1: uv0,
                                    weights: [1.0; 2],
                                    wind: v_wind,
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
                    continue;
                }
                // Distance-adaptive tessellation LOD:
                //   - subdiv 3 (9× tris): Rayman within 26u, any character within 18u
                //   - subdiv 2 (4× tris): mid-range 18..42u
                //   - subdiv 1 (pass-through): far characters >= 42u (zero GPU tessellation cost)
                let subdiv = tessellation_lod(modern && mesh.can_tessellate, mesh.is_rayman, char_dist);
                let mut plain_lit_ready = false;
                if subdiv > 1 {
                    compute_welded_normals_fast(&scratch.posed, &mesh.parts, &mesh.weld_of, mesh.weld_count, mirrored, &mut scratch.weld_scratch);
                    // Precompute crease-aware shading normal & lighting ONCE per unique vertex.
                    scratch.tess_sn_lit.clear();
                    scratch.tess_sn_lit.reserve(scratch.posed.len());
                    for (vi, &(p, an)) in scratch.posed.iter().enumerate() {
                        let wn = mesh
                            .weld_of
                            .get(vi)
                            .and_then(|&g| scratch.weld_scratch.get(g as usize))
                            .copied()
                            .filter(|&(_, c)| c > 0.0)
                            .map_or(an, |(w, _)| w);
                        let blend = smoothstep(0.45, 0.72, an.dot(wn));
                        let sn = an.lerp(wn, blend).normalize_or(an);
                        scratch.tess_sn_lit.push((sn, lit.shade(p, sn)));
                    }
                }
                for part in &mesh.parts {
                    if subdiv > 1 && part.smoothable {
                        let start = *tess_out_verts;
                        let mut center = Vec3::ZERO;
                        let mut count = 0u32;
                        let mut lo = Vec3::splat(f32::INFINITY);
                        let mut hi = Vec3::splat(f32::NEG_INFINITY);
                        queue_tess_part(
                            part,
                            &scratch.posed,
                            &mesh.weld_of,
                            &scratch.weld_scratch,
                            &scratch.tess_sn_lit,
                            mirrored,
                            subdiv,
                            char_extra,
                            tess_tris,
                            tess_out_verts,
                            &mut center,
                            &mut count,
                            &mut lo,
                            &mut hi,
                        );
                        let end = *tess_out_verts;
                        if end > start && count > 0 {
                            tess_draws.push(PosedDraw {
                                material: part.material,
                                vertices: start..end,
                                center: center / count as f32,
                                lo,
                                hi,
                                force_double_sided: false,
                            });
                        }
                        continue;
                    }
                    if !plain_lit_ready && !part.unlit_additive {
                        scratch.posed_lit.clear();
                        scratch.posed_lit.extend(scratch.posed.iter().map(|&(p, n)| lit.shade(p, n)));
                        plain_lit_ready = true;
                    }
                    let start = vertices.len() as u32;
                    let mut center = Vec3::ZERO;
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = Vec3::splat(f32::NEG_INFINITY);
                    let dim = if modern && mesh.volumetric_lum.is_some() { 0.55 } else { 1.0 };
                    let liquid_frame = (modern && part.is_liquid_glass).then(|| {
                        let mut p_lo = Vec3::splat(f32::INFINITY);
                        let mut p_hi = Vec3::splat(f32::NEG_INFINITY);
                        for &(vi, _, _) in &part.corners {
                            if let Some(&(p, _)) = scratch.posed.get(vi as usize) {
                                p_lo = p_lo.min(p);
                                p_hi = p_hi.max(p);
                            }
                        }
                        let c = (p_lo + p_hi) * 0.5;
                        let half_h = ((p_hi.z - p_lo.z) * 0.5).max(0.08);
                        let (wob, agi) = slosh_by_rt.and_then(|m| m.get(&rt_idx).copied()).unwrap_or(([0.0, 0.0], 0.12));
                        (c, half_h, wob, agi)
                    });
                    let corners = use_modern_mesh.map_or(part.corners.as_slice(), |pm| pm.corners.as_slice());
                    vertices.reserve(corners.len());
                    let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
                    let d = part.diffuse;
                    let a = part.ambient;
                    for tri in corners.chunks_exact(3) {
                        for k in order {
                            let (vi, uv0, uv1) = tri[k];
                            let Some(&(p, n)) = scratch.posed.get(vi as usize) else { continue };
                            let color = if part.unlit_additive {
                                [dim, dim, dim, d[3]]
                            } else {
                                let light = scratch.posed_lit[vi as usize];
                                [
                                    (d[0] * light.x + a[0]).min(1.45) * dim,
                                    (d[1] * light.y + a[1]).min(1.45) * dim,
                                    (d[2] * light.z + a[2]).min(1.45) * dim,
                                    d[3],
                                ]
                            };
                            let v_wind = if let Some((vc, half_h, wob, agi)) = liquid_frame {
                                let h_norm = ((p.z - vc.z) / half_h).clamp(-1.0, 1.0);
                                let slosh_dz = ((p.x - vc.x) * wob[0] + (p.y - vc.y) * wob[1]) / half_h;
                                [h_norm, slosh_dz, agi, 1.0]
                            } else {
                                char_extra
                            };
                            vertices.push(Vertex {
                                position: p.into(),
                                color,
                                uv0,
                                uv1,
                                weights: [1.0; 2],
                                wind: v_wind,
                                normal: n.into(),
                            });
                            center += p;
                            lo = lo.min(p);
                            hi = hi.max(p);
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
                            force_double_sided: liquid_frame.is_some() || part.is_rune_shield,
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
fn morph_into(mesh: Ptr, vertices: &[Vec3], morphs: &[(u16, f32)], targets: &HashMap<u16, MorphTarget>, out: &mut Vec<Vec3>) {
    out.clear();
    out.extend_from_slice(vertices);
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
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance-adaptive PN-Triangle subdivision factor:
/// `3` (9×) up close, `2` (4×) at mid-range, `1` (pass-through) beyond 42 units.
pub(crate) fn tessellation_lod(eligible: bool, is_rayman: bool, distance: f32) -> u32 {
    if !eligible {
        return 1;
    }
    if (is_rayman && distance < 28.0) || distance < 22.0 {
        3
    } else if distance < 42.0 {
        2
    } else {
        1
    }
}

/// Groups vertices that share the exact quantized 3D rest-pose position so UV
/// seam duplicates always receive bit-identical welded normals without any
/// per-frame HashMap allocations.
fn precompute_weld_groups(verts: &[Vec3]) -> (Vec<u16>, usize) {
    let mut map: HashMap<[i32; 3], u16> = HashMap::with_capacity(verts.len());
    let mut weld_of = Vec::with_capacity(verts.len());
    for &p in verts {
        let key = [(p.x * 1000.0).round() as i32, (p.y * 1000.0).round() as i32, (p.z * 1000.0).round() as i32];
        let next = map.len() as u16;
        let g = *map.entry(key).or_insert(next);
        weld_of.push(g);
    }
    (weld_of, map.len())
}

/// Fast zero-HashMap per-frame welded normal + coherence accumulator using the
/// precomputed `weld_of` map.
fn compute_welded_normals_fast(
    posed: &[(Vec3, Vec3)],
    parts: &[MeshPart],
    weld_of: &[u16],
    weld_count: usize,
    mirrored: bool,
    out: &mut Vec<(Vec3, f32)>,
) {
    out.clear();
    out.resize(weld_count, (Vec3::ZERO, 0.0));
    let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
    for part in parts {
        if !part.smoothable {
            continue;
        }
        for tri in part.corners.chunks_exact(3) {
            let (i0, i1, i2) = (tri[order[0]].0 as usize, tri[order[1]].0 as usize, tri[order[2]].0 as usize);
            let (Some(&(p0, _)), Some(&(p1, _)), Some(&(p2, _))) = (posed.get(i0), posed.get(i1), posed.get(i2)) else { continue };
            let fn_area = (p1 - p0).cross(p2 - p0);
            let area = fn_area.length();
            if area <= 1e-10 {
                continue;
            }
            for vi in [i0, i1, i2] {
                if let Some(&g) = weld_of.get(vi) {
                    let e = &mut out[g as usize];
                    e.0 += fn_area;
                    e.1 += area;
                }
            }
        }
    }
    for e in out.iter_mut() {
        let len = e.0.length();
        if len > 1e-7 && e.1 > 1e-7 {
            e.0 /= len;
            e.1 = (len / e.1).clamp(0.0, 1.0);
        } else {
            *e = (Vec3::Z, 0.0);
        }
    }
}

/// Queues compact base triangles (`TessInputTri`) for parallel Curved PN-Triangle
/// expansion on the GPU in `tessellate.wgsl`.
#[allow(clippy::too_many_arguments)]
fn queue_tess_part(
    part: &MeshPart,
    posed: &[(Vec3, Vec3)],
    weld_of: &[u16],
    welded_groups: &[(Vec3, f32)],
    tess_sn_lit: &[(Vec3, Vec3)],
    mirrored: bool,
    subdiv: u32,
    char_extra: [f32; 4],
    tess_tris: &mut Vec<TessInputTri>,
    tess_out_verts: &mut u32,
    center: &mut Vec3,
    count: &mut u32,
    lo: &mut Vec3,
    hi: &mut Vec3,
) {
    let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
    let d = part.diffuse;
    let a = part.ambient;
    let out_per_tri = subdiv * subdiv * 3;
    tess_tris.reserve(part.corners.len() / 3);
    for tri in part.corners.chunks_exact(3) {
        let (i0, uv0_0, uv1_0) = tri[order[0]];
        let (i1, uv0_1, uv1_1) = tri[order[1]];
        let (i2, uv0_2, uv1_2) = tri[order[2]];
        let (Some(&(p0, an0)), Some(&(p1, an1)), Some(&(p2, an2))) = (posed.get(i0 as usize), posed.get(i1 as usize), posed.get(i2 as usize)) else {
            continue;
        };
        let welded_at = |vi: u16, fallback: Vec3| -> (Vec3, f32) {
            weld_of
                .get(vi as usize)
                .and_then(|&g| welded_groups.get(g as usize))
                .copied()
                .filter(|&(_, c)| c > 0.0)
                .unwrap_or((fallback, 0.0))
        };
        let (wn0, c0) = welded_at(i0, an0);
        let (wn1, c1) = welded_at(i1, an1);
        let (wn2, c2) = welded_at(i2, an2);
        let (sn0, l0) = tess_sn_lit[i0 as usize];
        let (sn1, l1) = tess_sn_lit[i1 as usize];
        let (sn2, l2) = tess_sn_lit[i2 as usize];
        let out_base = *tess_out_verts;
        *tess_out_verts += out_per_tri;
        tess_tris.push(TessInputTri {
            p0_c0: [p0.x, p0.y, p0.z, c0],
            p1_c1: [p1.x, p1.y, p1.z, c1],
            p2_c2: [p2.x, p2.y, p2.z, c2],
            wn0: [wn0.x, wn0.y, wn0.z, 0.0],
            wn1: [wn1.x, wn1.y, wn1.z, 0.0],
            wn2: [wn2.x, wn2.y, wn2.z, 0.0],
            sn0: [sn0.x, sn0.y, sn0.z, 0.0],
            sn1: [sn1.x, sn1.y, sn1.z, 0.0],
            sn2: [sn2.x, sn2.y, sn2.z, 0.0],
            col0: [(d[0] * l0.x + a[0]).min(1.45), (d[1] * l0.y + a[1]).min(1.45), (d[2] * l0.z + a[2]).min(1.45), d[3]],
            col1: [(d[0] * l1.x + a[0]).min(1.45), (d[1] * l1.y + a[1]).min(1.45), (d[2] * l1.z + a[2]).min(1.45), d[3]],
            col2: [(d[0] * l2.x + a[0]).min(1.45), (d[1] * l2.y + a[1]).min(1.45), (d[2] * l2.z + a[2]).min(1.45), d[3]],
            uv01_0: [uv0_0[0], uv0_0[1], uv1_0[0], uv1_0[1]],
            uv01_1: [uv0_1[0], uv0_1[1], uv1_1[0], uv1_1[1]],
            uv01_2: [uv0_2[0], uv0_2[1], uv1_2[0], uv1_2[1]],
            extra: char_extra,
            meta: [out_base, subdiv, 0, 0],
        });
        for p in [p0, p1, p2] {
            *center += p;
            *lo = lo.min(p);
            *hi = hi.max(p);
            *count += 1;
        }
    }
}

/// CPU mirror of `tessellate.wgsl` used only by offline CPU unit tests that
/// invoke `CharacterSceneData::pose()` without a Vulkan device.
#[cfg(test)]
fn expand_tess_tri_cpu(tri: &TessInputTri, base_offset: u32, out: &mut [Vertex]) {
    let p0 = Vec3::new(tri.p0_c0[0], tri.p0_c0[1], tri.p0_c0[2]);
    let p1 = Vec3::new(tri.p1_c1[0], tri.p1_c1[1], tri.p1_c1[2]);
    let p2 = Vec3::new(tri.p2_c2[0], tri.p2_c2[1], tri.p2_c2[2]);
    let wn0 = Vec3::new(tri.wn0[0], tri.wn0[1], tri.wn0[2]);
    let wn1 = Vec3::new(tri.wn1[0], tri.wn1[1], tri.wn1[2]);
    let wn2 = Vec3::new(tri.wn2[0], tri.wn2[1], tri.wn2[2]);
    let sn0 = Vec3::new(tri.sn0[0], tri.sn0[1], tri.sn0[2]);
    let sn1 = Vec3::new(tri.sn1[0], tri.sn1[1], tri.sn1[2]);
    let sn2 = Vec3::new(tri.sn2[0], tri.sn2[1], tri.sn2[2]);
    let edge_curve = |na: Vec3, ca: f32, nb: Vec3, cb: f32| smoothstep(0.60, 0.86, ca.min(cb)) * smoothstep(0.18, 0.62, na.dot(nb));
    let k01 = edge_curve(wn0, tri.p0_c0[3], wn1, tri.p1_c1[3]);
    let k12 = edge_curve(wn1, tri.p1_c1[3], wn2, tri.p2_c2[3]);
    let k20 = edge_curve(wn2, tri.p2_c2[3], wn0, tri.p0_c0[3]);
    let proj = |pa: Vec3, na: Vec3, pb: Vec3, k: f32| (2.0 * pa + pb - k * (pb - pa).dot(na) * na) * (1.0 / 3.0);
    let b210 = proj(p0, wn0, p1, k01);
    let b120 = proj(p1, wn1, p0, k01);
    let b021 = proj(p1, wn1, p2, k12);
    let b012 = proj(p2, wn2, p1, k12);
    let b102 = proj(p2, wn2, p0, k20);
    let b201 = proj(p0, wn0, p2, k20);
    let e = (b210 + b120 + b021 + b012 + b102 + b201) * (1.0 / 6.0);
    let v_mid = (p0 + p1 + p2) * (1.0 / 3.0);
    let b111 = e + (e - v_mid) * 0.5;

    let sample = |w: f32, u: f32, v: f32| -> Vertex {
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
        let lerp4 = |a: [f32; 4], b: [f32; 4], c: [f32; 4]| [a[0] * w + b[0] * u + c[0] * v, a[1] * w + b[1] * u + c[1] * v, a[2] * w + b[2] * u + c[2] * v, a[3] * w + b[3] * u + c[3] * v];
        let uv01 = lerp4(tri.uv01_0, tri.uv01_1, tri.uv01_2);
        Vertex {
            position: p.into(),
            color: lerp4(tri.col0, tri.col1, tri.col2),
            uv0: [uv01[0], uv01[1]],
            uv1: [uv01[2], uv01[3]],
            weights: [1.0; 2],
            wind: tri.extra,
            normal: n.into(),
        }
    };

    let dst = (base_offset + tri.meta[0]) as usize;
    if tri.meta[1] == 2 {
        const B2: [[f32; 3]; 6] = [[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 1.0, 0.0], [0.5, 0.0, 0.5], [0.0, 0.5, 0.5], [0.0, 0.0, 1.0]];
        const T2: [[usize; 3]; 4] = [[0, 1, 3], [1, 4, 3], [1, 2, 4], [3, 4, 5]];
        let g = B2.map(|[w, u, v]| sample(w, u, v));
        for (ti, [a, b, c]) in T2.into_iter().enumerate() {
            out[dst + ti * 3] = g[a];
            out[dst + ti * 3 + 1] = g[b];
            out[dst + ti * 3 + 2] = g[c];
        }
    } else {
        const T: f32 = 1.0 / 3.0;
        const B3: [[f32; 3]; 10] = [
            [1.0, 0.0, 0.0], [2.0 * T, T, 0.0], [T, 2.0 * T, 0.0], [0.0, 1.0, 0.0],
            [2.0 * T, 0.0, T], [T, T, T], [0.0, 2.0 * T, T],
            [T, 0.0, 2.0 * T], [0.0, T, 2.0 * T], [0.0, 0.0, 1.0],
        ];
        const T3: [[usize; 3]; 9] = [[0, 1, 4], [1, 5, 4], [1, 2, 5], [2, 6, 5], [2, 3, 6], [4, 5, 7], [5, 8, 7], [5, 6, 8], [7, 8, 9]];
        let g = B3.map(|[w, u, v]| sample(w, u, v));
        for (ti, [a, b, c]) in T3.into_iter().enumerate() {
            out[dst + ti * 3] = g[a];
            out[dst + ti * 3 + 1] = g[b];
            out[dst + ti * 3 + 2] = g[c];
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

    fn morph(mesh: Ptr, vertices: &[Vec3], morphs: &[(u16, f32)], targets: &HashMap<u16, MorphTarget>) -> Vec<Vec3> {
        let mut out = Vec::new();
        morph_into(mesh, vertices, morphs, targets, &mut out);
        out
    }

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
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: vec![
                (0, [0.0, 0.0], [0.0, 0.0]),
                (1, [1.0, 0.0], [0.0, 0.0]),
                (2, [0.0, 1.0], [0.0, 0.0]),
                (3, [0.0, 0.0], [0.0, 0.0]),
                (4, [0.0, 1.0], [0.0, 0.0]),
                (5, [1.0, 0.0], [0.0, 0.0]),
            ],
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
        };
        let positions: Vec<Vec3> = posed.iter().map(|&(p, _)| p).collect();
        let (weld_of, weld_count) = precompute_weld_groups(&positions);
        assert_eq!(weld_of[0], weld_of[3], "seam duplicates must share weld group");
        assert_eq!(weld_of[2], weld_of[4], "seam duplicates must share weld group");
        let mut welded = Vec::new();
        compute_welded_normals_fast(&posed, &[part.clone()], &weld_of, weld_count, false, &mut welded);

        let lit = Lighting::default().at(Vec3::ZERO);
        let tess_sn_lit: Vec<(Vec3, Vec3)> = posed
            .iter()
            .enumerate()
            .map(|(vi, &(p, n))| {
                let sn = welded[weld_of[vi] as usize].0.normalize_or(n);
                (sn, lit.shade(p, sn))
            })
            .collect();
        let mut tess_tris = Vec::new();
        let mut out_verts = 0u32;
        let mut center = Vec3::ZERO;
        let mut count = 0u32;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        queue_tess_part(&part, &posed, &weld_of, &welded, &tess_sn_lit, false, 3, [0.0; 4], &mut tess_tris, &mut out_verts, &mut center, &mut count, &mut lo, &mut hi);
        assert_eq!(out_verts, 2 * 9 * 3, "2 triangles × 9 sub-tris × 3 verts");
        let mut verts = vec![Vertex { position: [0.0; 3], color: [1.0; 4], uv0: [0.0; 2], uv1: [0.0; 2], weights: [1.0; 2], wind: [0.0; 4], normal: [0.0, 0.0, 1.0] }; out_verts as usize];
        for t in &tess_tris {
            expand_tess_tri_cpu(t, 0, &mut verts);
        }
        assert!(verts.iter().all(|v| v.position.iter().all(|c| c.is_finite()) && v.normal.iter().all(|c| c.is_finite())));
        let max_sum = verts[..9 * 3].iter().map(|v| v.position[0] + v.position[1] + v.position[2]).fold(0.0f32, f32::max);
        assert!(max_sum > 1.08, "curved PN-triangle should bulge outward smoothly, got max x+y+z={max_sum}");
        assert_eq!(tessellation_lod(true, false, 10.0), 3);
        assert_eq!(tessellation_lod(true, false, 28.0), 2);
        assert_eq!(tessellation_lod(true, false, 50.0), 1);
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
