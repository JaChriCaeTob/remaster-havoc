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

use super::level::{f32_to_f16, f32_to_snorm16, GpuVertex, LevelSceneData, TextureLookup};
#[cfg(test)]
use super::level::Vertex;

const WEIGHTS_ONE_F16: [u16; 2] = [0x3c00, 0x3c00]; // [1.0, 1.0] in IEEE-754 binary16
use super::lighting::{sun_of, Lighting};
use super::shadow::Sun;
use super::skin::{
    eval_bone_bounds_world, GpuSkinBatch, GpuSkinBone, GpuSkinDraw, GpuSkinPool, SkinRestCorner, SkinRestVert,
    SKIN_FLAG_IS_LIQUID_GLASS, SKIN_FLAG_IS_SKINNED, SKIN_FLAG_MIRRORED, SKIN_FLAG_UNLIT_ADDITIVE, SKIN_FLAG_USE_DQS,
    SKIN_FLAG_USE_VERTEX_DETAIL,
};
use super::tessellate::TessInputTri;
use crate::modern::ModernMaterials;

/// A triangle list of a character mesh with one material.
#[derive(Debug, Clone)]
pub(super) struct MeshPart {
    pub(super) material: usize,
    /// Optional Character PBR + enhanced-albedo material used in Modern mode
    /// (`modern && updated_models`), keeping `material` intact for Classic 2003 mode
    /// with zero geometry modification!
    pub(super) modern_material: Option<usize>,
    pub(super) diffuse: [f32; 4],
    /// Self-illumination (`Material.ambient`, mapped to `D3DMATERIAL8.Emissive`
    /// in `Rayman3.exe` `0x4950ca..0x4950fd`).
    pub(super) ambient: [f32; 4],
    /// True when CPA layer 0 uses `operation == 1` (additive `D3DTOP_SELECTARG1`
    /// of `D3DTA_TEXTURE` in `Rayman3.exe` `0x47f2ef`, unmodulated by lighting).
    pub(super) unlit_additive: bool,
    /// Per triangle corner: vertex index, texture coordinates of both layers.
    pub(super) corners: Vec<(u16, [f32; 2], [f32; 2])>,
    /// True for opaque organic parts eligible for GPU adaptive PN-Triangle smoothing.
    pub(super) smoothable: bool,
    /// True for *Half-Life: Alyx* sloshing liquid-in-glass parts
    /// (`cagbomb_bottle.gf`, `cagoufiole.gf`), which pack per-vessel slosh plane
    /// height & agitation into `Vertex::wind` and render double-sided.
    pub(super) is_liquid_glass: bool,
    /// True for Reflux's concentric arcane rune shield (`charact/shield.gf`,
    /// `charact/shield_l15.gf`, `sfx/shlid.gf`, `sfx/protection.gf`), rendered
    /// double-sided through `crystal.wgsl` Mode 7 with per-ring bone IDs packed in `uv1`.
    pub(super) is_rune_shield: bool,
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
pub(super) struct ReworkedCharPart {
    pub(super) material: usize,
    pub(super) diffuse: [f32; 4],
    pub(super) ambient: [f32; 4],
    pub(super) unlit_additive: bool,
    pub(super) corners: Vec<(u32, [f32; 2])>,
    pub(super) is_liquid_glass: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ReworkedCharacterMesh {
    pub(super) vertices: Vec<Vec3>,
    pub(super) normals: Vec<Vec3>,
    pub(super) weights: Vec<Vec<(u8, f32)>>,
    pub(super) parts: Vec<ReworkedCharPart>,
}

#[derive(Debug, Clone)]
pub(super) struct RefinedCharacterMesh {
    pub(super) inner: super::hero_subdiv::RefinedHeroMesh,
    pub(super) parts: Vec<MeshPart>,
}

/// Sparse bone-aware morph-target transfer stencil for Blender-sculpted organic
/// `ReworkedCharacterMesh` characters (Globox, Murfy, André, etc.) so 100% of
/// Rayman 3's CPA facial morph animations deform sculpted meshes seamlessly!
#[derive(Debug, Clone)]
struct ReworkMorphStencil {
    base_weld_of: Vec<u16>,
    base_weld_count: usize,
    links: Vec<[(u16, f32); 4]>,
}

impl ReworkMorphStencil {
    pub(super) fn build(
        base_verts: &[Vec3],
        base_weights: &[Vec<(u8, f32)>],
        rw_verts: &[Vec3],
        rw_weights: &[Vec<(u8, f32)>],
    ) -> Option<Self> {
        Self::build_grouped(base_verts, base_weights, rw_verts, rw_weights, None, None)
    }

    /// Bone- and optional anatomical-group-aware morph-target stencil so eyelid skin (`group 0`)
    /// never mixes with retracting eyeballs (`group 1`) even when both share the same eye bone!
    pub(super) fn build_grouped(
        base_verts: &[Vec3],
        base_weights: &[Vec<(u8, f32)>],
        rw_verts: &[Vec3],
        rw_weights: &[Vec<(u8, f32)>],
        base_groups: Option<&[u8]>,
        rw_groups: Option<&[u8]>,
    ) -> Option<Self> {
        if base_verts.is_empty() || rw_verts.is_empty() {
            return None;
        }
        let (base_weld_of, base_weld_count) = precompute_weld_groups(base_verts);
        if base_weld_count == 0 {
            return None;
        }
        let mut weld_pos = vec![Vec3::ZERO; base_weld_count];
        let mut weld_cnt = vec![0u32; base_weld_count];
        let mut weld_bone_mask = vec![0u64; base_weld_count];
        let mut weld_group_mask = vec![0u16; base_weld_count];
        for (vi, &p) in base_verts.iter().enumerate() {
            let w = base_weld_of[vi] as usize;
            weld_pos[w] += p;
            weld_cnt[w] += 1;
            if let Some(ws) = base_weights.get(vi) {
                for &(b, wt) in ws {
                    if wt > 0.15 && (b as usize) < 64 {
                        weld_bone_mask[w] |= 1u64 << b;
                    }
                }
            }
            if let Some(bg) = base_groups.and_then(|g| g.get(vi)).copied() {
                if bg < 16 {
                    weld_group_mask[w] |= 1u16 << bg;
                }
            }
        }
        for w in 0..base_weld_count {
            if weld_cnt[w] > 0 {
                weld_pos[w] /= weld_cnt[w] as f32;
            }
        }

        let mut links = Vec::with_capacity(rw_verts.len());
        for (ri, &p) in rw_verts.iter().enumerate() {
            let req_gbit = rw_groups
                .and_then(|g| g.get(ri))
                .copied()
                .filter(|&g| g < 16)
                .map_or(0u16, |g| 1u16 << g);
            let prim_bit = rw_weights
                .get(ri)
                .and_then(|ws| ws.first())
                .filter(|&&(b, wt)| wt > 0.20 && (b as usize) < 64)
                .map_or(0u64, |&(b, _)| 1u64 << b);
            let mut best = [(0u16, f32::INFINITY); 4];
            let mut any_match = false;
            // Pass 1: match BOTH anatomical morph group AND primary bone (highest fidelity).
            // Pass 2: match anatomical morph group alone (e.g. pupils retracting with eyeball group 1!).
            // Pass 3: match primary bone alone. Pass 4: unrestricted nearest neighbor.
            for pass in 0..4u8 {
                if any_match {
                    break;
                }
                if (pass == 0 || pass == 1) && req_gbit == 0 {
                    continue;
                }
                if (pass == 0 || pass == 2) && prim_bit == 0 {
                    continue;
                }
                for w in 0..base_weld_count {
                    if (pass == 0 || pass == 1) && (weld_group_mask[w] & req_gbit) == 0 {
                        continue;
                    }
                    if (pass == 0 || pass == 2) && (weld_bone_mask[w] & prim_bit) == 0 {
                        continue;
                    }
                    any_match = true;
                    let d2 = p.distance_squared(weld_pos[w]);
                    if d2 < best[3].1 {
                        best[3] = (w as u16, d2);
                        for k in (1..4).rev() {
                            if best[k].1 < best[k - 1].1 {
                                best.swap(k, k - 1);
                            }
                        }
                    }
                }
            }
            let mut sum = 0.0f32;
            let mut entry = [(0u16, 0.0f32); 4];
            for k in 0..4 {
                if best[k].1.is_finite() {
                    let wt = 1.0 / (best[k].1 + 1e-4);
                    entry[k] = (best[k].0, wt);
                    sum += wt;
                }
            }
            if sum > 0.0 {
                let inv = 1.0 / sum;
                for e in &mut entry {
                    e.1 *= inv;
                }
            }
            links.push(entry);
        }
        Some(Self { base_weld_of, base_weld_count, links })
    }

    fn eval_morphed_positions(
        &self,
        mesh_ptr: Ptr,
        rw_rest: &[Vec3],
        morphs: &[(u16, f32)],
        targets: &HashMap<u16, MorphTarget>,
        out: &mut Vec<Vec3>,
    ) -> bool {
        let mut weld_delta = vec![Vec3::ZERO; self.base_weld_count];
        let mut weld_delta_cnt = vec![0u16; self.base_weld_count];
        let mut any_delta = false;
        for &(obj, progress) in morphs {
            if progress.abs() <= 1e-6 {
                continue;
            }
            let Some(target) = targets.get(&obj) else { continue };
            if target.mesh != mesh_ptr {
                continue;
            }
            for &(vi, offset) in &target.vertices {
                let Some(&w) = self.base_weld_of.get(vi as usize) else { continue };
                let d = Vec3::from(offset) * progress;
                if d.length_squared() > 1e-12 {
                    weld_delta[w as usize] += d;
                    weld_delta_cnt[w as usize] = weld_delta_cnt[w as usize].saturating_add(1);
                    any_delta = true;
                }
            }
        }
        if !any_delta {
            return false;
        }
        for w in 0..self.base_weld_count {
            let cnt = weld_delta_cnt[w];
            if cnt > 0 {
                weld_delta[w] /= cnt as f32;
            }
        }
        out.clear();
        out.reserve(rw_rest.len());
        for (ri, &rest_p) in rw_rest.iter().enumerate() {
            let mut delta = Vec3::ZERO;
            for &(bw, wt) in &self.links[ri] {
                if wt > 0.0 {
                    delta += weld_delta[bw as usize] * wt;
                }
            }
            out.push(rest_p + delta);
        }
        true
    }
}

#[derive(Debug, Clone)]
struct GpuSkinPartSlice {
    corner_base: u32,
    tri_count: u32,
    bone_bounds: Vec<(u8, Vec3, Vec3)>,
}

#[derive(Debug, Clone, Default)]
struct GpuSkinMeshSlices {
    rework: Vec<GpuSkinPartSlice>,
    refined: Vec<GpuSkinPartSlice>,
    modern_mesh: Option<GpuSkinPartSlice>,
    classic: Vec<GpuSkinPartSlice>,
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
    /// Optional reworked mesh (built-in Blender/Sculta upgrade or external `.obj`
    /// override from `rework/meshes/`) with automatic CPA skin-weight transfer.
    rework: Option<ReworkedCharacterMesh>,
    /// Optional sparse bone-aware morph-target stencil for sculpted organic `rework`
    /// characters (e.g. Globox's 5 facial morph targets).
    rework_morph: Option<ReworkMorphStencil>,
    /// Optional morph-preserving runtime Loop-subdivided + MaterialCraft PBR
    /// upgrade for hero characters (`Rayman`, `Globox`, `Teensies`) that preserves
    /// the user's installed original meshes, bones, morph targets, and skin swaps!
    refined: Option<RefinedCharacterMesh>,
    /// Optional rest-pose per-vertex detail scale (`0.0..=1.0`) for `modern_material`
    /// character meshes (e.g. masking amphibian scales smoothly off Globox's hands).
    vertex_detail: Option<Vec<f32>>,
    /// Pre-uploaded static GPU compute-skinning slices (`skin.wgsl`), populated once
    /// during `LevelScene::upload`.
    gpu_skin: Option<GpuSkinMeshSlices>,
    /// True when `rework` came from an external user `.obj` override in `rework/meshes/`
    /// rather than a built-in remastered model.
    external_rework: bool,
    /// Deterministic FNV-1a content hash of the original CPA mesh (`rework_mesh::mesh_content_hash`).
    content_hash: u32,
    /// Bitmask of `parts` indices holding legacy additive shield companion halos
    /// (`knagrott/beam_socle03.gf`, `sfx/lightcircle_00000.gf`), softly attenuated
    /// in Modern mode so translucent colored-glass shields never blow out.
    shield_halo_mask: u64,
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
    /// Precomputed unclamped world-space mesh bounding radius per character model
    /// (with a small animation margin; kept unclamped so large airships, columns,
    /// and bosses like `NIN_m_Dirigeable` / `XAP_Celoche` / `Reflux` never clip).
    model_radii: Vec<f32>,
    /// Maximum local-space channel translation offset across a model's regular
    /// (non-`StartCine`) states, so actors whose animations translate far away
    /// from their root origin (e.g. `Dirigible`, `Tower_40` Reflux, `moor_19`
    /// Celoche) are never falsely pre-culled before posing.
    model_anim_reach: Vec<f32>,
    /// True when a character model has zero camera-dependent meshes (billboards,
    /// volumetric Lums, liquid-in-glass slosh, or Rayman wetness) so its posed
    /// vertices & tessellation triangles can be safely cached across static frames.
    model_cacheable: Vec<bool>,
    lum_sphere_inner: Option<UnitSphere>,
    /// True when built for `lept_15` (Final Battle) so Modern mode applies balanced
    /// 360°-readable stormy boss-arena character lighting instead of crushed dark shadows.
    is_lept_15: bool,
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
    pub(crate) visible: bool,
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
    /// Fast path for hidden actors: marks invisible without updating interpolation or Arcs.
    #[inline]
    pub fn set_hidden(&mut self) {
        self.visible = false;
    }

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

    /// Updates only the world transform of this character (used for Dev Playground turntable spin).
    pub fn set_transform_only(&mut self, transform: Mat4) {
        self.transform = Some(transform);
    }

    /// Sets object-table slot swaps (e.g. equipping Rayman's Throttle helmet `0<->37`
    /// or powerup gauntlets `51<->34/35/36` in the Dev Playground).
    pub fn set_object_swaps(&mut self, swaps: &[(u16, u16)]) {
        self.object_swaps = if swaps.is_empty() { None } else { Some(Arc::new(swaps.to_vec())) };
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
    /// Precomputed Dual-Quaternion representations `(q_real, q_dual, uniform_scale)` per bone
    /// for volume-preserving skinning of high-poly sculpted organic characters!
    skin_dq: Vec<Option<(glam::Quat, glam::Quat, f32)>>,
    posed: Vec<(Vec3, Vec3)>,
    posed_lit: Vec<Vec3>,
    posed_norm_packed: Vec<[i16; 4]>,
    posed_col_packed: Vec<[u16; 4]>,
    tess_sn_lit: Vec<(Vec3, Vec3)>,
    morphed: Vec<Vec3>,
    overlays: Vec<(usize, f32, f32)>,
}

/// Exact bit-level cache key for stationary / repeating-frame characters.
#[derive(Clone, PartialEq, Eq)]
struct PoseCacheKey {
    model_idx: usize,
    state: Option<Ptr>,
    frame_bits: u32,
    transform_bits: [u32; 16],
    internal_light_bits: Option<[u32; 9]>,
    sub_anims_bits: [Option<(u16, u32, u32)>; MAX_SUB_ANIMATIONS],
    blend_from_bits: Option<(u16, u32, u32)>,
    object_table: Option<Ptr>,
    cine_anim_bits: Option<(usize, u16, u32)>,
    features: crate::settings::RenderFeatures,
    tess_band: u8,
    use_modern_mesh: bool,
    use_rework_lod: bool,
}

struct CachedCharPose {
    key: PoseCacheKey,
    verts: Vec<GpuVertex>,
    draws: Vec<PosedDraw>,
    tess_tris: Vec<TessInputTri>,
    tess_draws: Vec<PosedDraw>,
    tess_out_verts: u32,
}

/// Per-character posed output cache: eliminates redundant animation evaluation,
/// sector lighting scans, vertex skinning, normal welding, and packing for
/// stationary or repeating-frame characters while remaining 100% bit-exact.
#[derive(Default)]
pub struct CharacterPoseCache {
    entries: Vec<Option<CachedCharPose>>,
}

/// A posed character draw: material, vertex range, centre, world AABB,
/// whether backface culling must be suppressed (e.g. camera-facing effect quads),
/// and the originating `CharacterRuntime` index (when emitted for an actor).
#[derive(Clone)]
pub struct PosedDraw {
    pub material: usize,
    pub vertices: Range<u32>,
    pub center: Vec3,
    pub lo: Vec3,
    pub hi: Vec3,
    pub force_double_sided: bool,
    pub rt_index: Option<u32>,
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

        // Identify all meshes referenced by CPA facial morph targets so sculpted organic
        // `rework` meshes (e.g. Globox's 5 morph targets) automatically build a sparse
        // bone-aware morph transfer stencil at level load time.
        let mut morphed_meshes: HashSet<Ptr> = HashSet::new();
        for ch in &characters.characters {
            for mt in ch.morph_targets.values() {
                morphed_meshes.insert(mt.mesh);
            }
            for table in ch.object_tables.values() {
                for mt in table.morph_targets.values() {
                    morphed_meshes.insert(mt.mesh);
                }
            }
        }

        let mut material_slots: HashMap<Option<Ptr>, usize> = HashMap::new();
        // Pre-pass 1: register all character materials so raw `.gf` textures are decoded up front.
        for mesh in characters.meshes.values() {
            for part in &mesh.parts {
                let material = part.material.and_then(|p| characters.materials.get(&p));
                material_slots
                    .entry(part.material)
                    .or_insert_with(|| scene.add_material(level, material, Some(mesh), modern, resolve));
            }
        }
        // Pre-pass 2: synthesize all uncached Hero PBR, Redesigned Suit, and Character PBR
        // 512px/1024px maps in parallel across CPU cores so entering new areas and loading
        // quicksaves never stall on single-threaded procedural texture generation!
        {
            enum PbrWarmJob {
                SuitPair {
                    path: String,
                    rgba: Vec<u8>,
                    w: usize,
                    h: usize,
                },
                HeroAlbedo {
                    path: String,
                    out_size: u32,
                    rgba: Vec<u8>,
                    w: usize,
                    h: usize,
                },
                HeroPbr {
                    spec: super::hero_pbr::HeroPbrSpec,
                    src: Option<(Vec<u8>, usize, usize)>,
                },
                CharPbr {
                    spec: super::char_pbr::CharPbrSpec,
                    path: String,
                    rgba: Vec<u8>,
                    w: usize,
                    h: usize,
                    force_opaque: bool,
                },
            }
            let mut seen_suits: HashSet<String> = HashSet::new();
            let mut seen_hero_alb: HashSet<(String, u32)> = HashSet::new();
            let mut seen_hero_pbr: HashSet<(&'static str, usize)> = HashSet::new();
            let mut seen_char_pbr: HashSet<(&'static str, String, bool)> = HashSet::new();
            let mut jobs: Vec<PbrWarmJob> = Vec::new();

            let is_suit_tex = |p: &str| {
                super::suit_costumes::SuitKind::from_texture_path(p).is_some()
                    || p == "charact/rayhands_forcefist.gf"
                    || p == "charact/rayhands_tornado.gf"
            };
            let tex_rgba = |scene: &LevelSceneData, slot: usize| -> Option<(String, Vec<u8>, usize, usize)> {
                let t = scene.textures.get(slot)?;
                if t.data.format == egui_wgpu::wgpu::TextureFormat::Rgba8Unorm && t.data.width >= 16 && t.data.height >= 16 {
                    t.data
                        .mips
                        .first()
                        .map(|m| (t.path.clone(), m.clone(), t.data.width as usize, t.data.height as usize))
                } else {
                    None
                }
            };

            for &mat_idx in material_slots.values() {
                let Some(mat) = scene.materials.get(mat_idx) else { continue };
                let tex0_slot = mat.layers.first().map(|l| l.texture);
                let tex0_path = tex0_slot
                    .and_then(|s| scene.textures.get(s))
                    .map(|t| t.path.as_str())
                    .unwrap_or("");
                if let Some(spec) = super::hero_pbr::hero_pbr_spec_for_texture(tex0_path) {
                    let alb_size = if spec.flat_pbr.is_some() { 512 } else { super::hero_pbr::HERO_PBR_SIZE };
                    if let Some(s0) = tex0_slot {
                        if let Some((path, rgba, w, h)) = tex_rgba(scene, s0) {
                            if is_suit_tex(&path) {
                                if seen_suits.insert(path.clone()) {
                                    jobs.push(PbrWarmJob::SuitPair { path, rgba, w, h });
                                }
                            } else {
                                if seen_hero_alb.insert((path.clone(), alb_size)) {
                                    jobs.push(PbrWarmJob::HeroAlbedo { path, out_size: alb_size, rgba: rgba.clone(), w, h });
                                }
                                if seen_hero_pbr.insert((spec.pbr_tex_path, s0)) {
                                    jobs.push(PbrWarmJob::HeroPbr { spec, src: Some((rgba, w, h)) });
                                }
                            }
                        }
                    }
                    for &sk in &mat.skin_textures {
                        if let Some((path, rgba, w, h)) = tex_rgba(scene, sk) {
                            if is_suit_tex(&path) {
                                if seen_suits.insert(path.clone()) {
                                    jobs.push(PbrWarmJob::SuitPair { path, rgba, w, h });
                                }
                            } else if seen_hero_alb.insert((path.clone(), alb_size)) {
                                jobs.push(PbrWarmJob::HeroAlbedo { path, out_size: alb_size, rgba, w, h });
                            }
                        }
                    }
                    for &(an, _) in &mat.animation {
                        if let Some((path, rgba, w, h)) = tex_rgba(scene, an) {
                            if seen_hero_alb.insert((path.clone(), alb_size)) {
                                jobs.push(PbrWarmJob::HeroAlbedo { path, out_size: alb_size, rgba, w, h });
                            }
                        }
                    }
                } else if let Some((target_layer, is_chrome_overlay, target_tex)) =
                    super::char_pbr::char_pbr_target_layer(mat, &scene.textures)
                {
                    if let Some(spec) = super::char_pbr::char_pbr_spec_for_texture(target_tex) {
                        let t_slot = mat.layers[target_layer].texture;
                        if let Some((path, rgba, w, h)) = tex_rgba(scene, t_slot) {
                            if seen_char_pbr.insert((spec.key, path.clone(), is_chrome_overlay)) {
                                jobs.push(PbrWarmJob::CharPbr { spec, path, rgba, w, h, force_opaque: is_chrome_overlay });
                            }
                        }
                        for &sk in &mat.skin_textures {
                            if let Some((path, rgba, w, h)) = tex_rgba(scene, sk) {
                                let sk_spec = super::char_pbr::char_pbr_spec_for_texture(&path).unwrap_or(spec);
                                if seen_char_pbr.insert((sk_spec.key, path.clone(), is_chrome_overlay)) {
                                    jobs.push(PbrWarmJob::CharPbr { spec: sk_spec, path, rgba, w, h, force_opaque: is_chrome_overlay });
                                }
                            }
                        }
                        for &(an, _) in &mat.animation {
                            if let Some((path, rgba, w, h)) = tex_rgba(scene, an) {
                                let an_spec = super::char_pbr::char_pbr_spec_for_texture(&path).unwrap_or(spec);
                                if seen_char_pbr.insert((an_spec.key, path.clone(), is_chrome_overlay)) {
                                    jobs.push(PbrWarmJob::CharPbr { spec: an_spec, path, rgba, w, h, force_opaque: is_chrome_overlay });
                                }
                            }
                        }
                    }
                }
            }

            if jobs.len() > 1 {
                let workers = std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4)
                    .min(jobs.len())
                    .max(1);
                let next_idx = std::sync::atomic::AtomicUsize::new(0);
                let jobs_ref = &jobs;
                std::thread::scope(|s| {
                    for _ in 0..workers {
                        s.spawn(|| loop {
                            let i = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= jobs_ref.len() {
                                break;
                            }
                            match &jobs_ref[i] {
                                PbrWarmJob::SuitPair { path, rgba, w, h } => {
                                    let _ = super::suit_costumes::cached_redesigned_suit_pair(path, rgba, *w, *h);
                                }
                                PbrWarmJob::HeroAlbedo { path, out_size, rgba, w, h } => {
                                    super::hero_pbr::warm_hero_albedo(path, *out_size, rgba, *w, *h);
                                }
                                PbrWarmJob::HeroPbr { spec, src } => {
                                    let src_ref = src.as_ref().map(|(b, w, h)| (b.as_slice(), *w, *h));
                                    let _ = super::hero_pbr::cached_blended_hero_pbr(spec, src_ref);
                                }
                                PbrWarmJob::CharPbr { spec, path, rgba, w, h, force_opaque } => {
                                    super::char_pbr::warm_char_pbr_pair(spec, path, rgba, *w, *h, *force_opaque);
                                }
                            }
                        });
                    }
                });
            }
        }

        struct OwnedSubdivPart {
            material: usize,
            diffuse: [f32; 4],
            ambient: [f32; 4],
            unlit_additive: bool,
            corners: Vec<(u16, [f32; 2], [f32; 2])>,
            smoothable: bool,
            is_liquid_glass: bool,
            is_rune_shield: bool,
            profile: super::hero_subdiv::SubdivProfile,
            use_uv1_as_uv0: bool,
        }
        struct SubdivJob {
            at: Ptr,
            verts: Vec<Vec3>,
            weights: Vec<Vec<(u8, f32)>>,
            parts: Vec<OwnedSubdivPart>,
            mat_overrides: Vec<usize>,
            part_is_upgraded: Vec<bool>,
            detail_scale_fn: Option<fn(Vec3) -> f32>,
            loop_iters: u8,
            powerup_attach: Option<&'static str>,
        }
        let mut subdiv_jobs: Vec<SubdivJob> = Vec::new();
        let mut meshes = HashMap::new();
        for (at, mesh) in &characters.meshes {
            let is_rayman_mesh = rayman_meshes.contains(at);
            let total_tris: usize = mesh.parts.iter().map(|p| p.triangles.len()).sum();
            let eligible_tess = mesh.look_at == 0
                && mesh.vertices.len() >= 8
                && (is_rayman_mesh || (12..=8000).contains(&total_tris));
            let mut parts = Vec::new();
            let mut shield_halo_mask = 0u64;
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
                let unlit_additive = mat_data.layer0_op == 1
                    && mat_data.bubble().is_none()
                    && !is_rune_shield
                    && mat_data.insect_wing().is_none();
                let is_liquid_glass = mat_data.liquid_glass().is_some();
                let first_tex_path = mat_data
                    .layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| t.path.as_str())
                    .unwrap_or("");
                let is_shadow_lod = first_tex_path.contains("shadowlod");
                if (first_tex_path == "knagrott/beam_socle03.gf"
                    || first_tex_path == "sfx/lightcircle_00000.gf")
                    && parts.len() < 64
                {
                    shield_halo_mask |= 1u64 << parts.len();
                }
                let part_blend = super::level::blend_of(mat_data, &scene.textures, true);
                let smoothable = eligible_tess
                    && !is_shadow_lod
                    && !mat_data.additive
                    && !mat_data.weighted
                    && !mat_data.reflective()
                    && mat_data.bubble().is_none()
                    && mat_data.insect_wing().is_none()
                    && !is_rune_shield
                    && !is_liquid_glass
                    && matches!(part_blend, super::Blend::Opaque | super::Blend::Cutout)
                    && part.triangles.len() > 6;
                parts.push(MeshPart { material: index, modern_material: None, diffuse, ambient, unlit_additive, corners, smoothable, is_liquid_glass, is_rune_shield });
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
            let mut can_tessellate = parts.iter().any(|p| p.smoothable);
            let (weld_of, weld_count) = if can_tessellate {
                precompute_weld_groups(&verts)
            } else {
                (Vec::new(), 0)
            };
            let content_hash = if !parts.is_empty() {
                crate::rework_mesh::mesh_content_hash(level, mesh, &characters.materials)
            } else {
                0
            };
            let mut external_rework = false;
            let rework = if !mesh_rework.is_empty() && !parts.is_empty() {
                match mesh_rework.load(content_hash) {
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
                        if !rw_parts.is_empty() {
                            external_rework = true;
                            Some(ReworkedCharacterMesh {
                                vertices: rw.vertices,
                                normals: rw.normals,
                                weights: rw_weights,
                                parts: rw_parts,
                            })
                        } else {
                            None
                        }
                    }
                    Some(Err(err)) => {
                        log::warn!("rework character mesh {:08x}: {err}", content_hash);
                        None
                    }
                    None => None,
                }
            } else {
                None
            };
            let rework = rework.or_else(|| {
                let first_mat = parts.first().and_then(|p| scene.materials.get(p.material));
                let is_shock_rocket = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "charact/ray_snipe_missile.gf");
                if is_shock_rocket {
                    if bones.len() == 4 {
                        return super::rocket::try_build_shock_rocket_rework(*at, &bones, &characters, scene);
                    }
                    if bones.is_empty() {
                        return super::rocket::try_build_cutscene_rocket_rework(*at, &bones, &characters, scene);
                    }
                }
                let boxpower_layer_idx = first_mat.and_then(|m| {
                    m.layers.iter().position(|l| {
                        scene
                            .textures
                            .get(l.texture)
                            .is_some_and(|t| t.path == "charact/boxpower.gf")
                    })
                });
                if let Some(layer_idx) = boxpower_layer_idx {
                    let uv_map = mesh
                        .parts
                        .first()
                        .and_then(|p| p.material)
                        .and_then(|mp| characters.materials.get(&mp))
                        .and_then(|m| m.layers.get(layer_idx))
                        .map_or(0, |l| l.uv_map as usize);
                    return super::powerup_can::try_build_powerup_can_rework(*at, mesh, &bones, uv_map, &characters, scene);
                }
                let is_piggy_bank = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "charact/cagboxes.gf");
                if is_piggy_bank {
                    return super::piggy_bank::try_build_piggy_bank_rework(mesh, &bones, scene);
                }
                let is_plum_barrel = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "objets/plumbarrel.gf");
                if is_plum_barrel {
                    return super::plum_barrel::try_build_plum_barrel_rework(mesh, &bones, scene);
                }
                let is_teensie_cage = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "charact/cage.gf");
                if is_teensie_cage {
                    return super::teensie_cage::try_build_teensie_cage_rework(mesh, &bones, scene);
                }
                let is_hoodlum_balloon = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "charact/cag_ballon.gf");
                if is_hoodlum_balloon {
                    return super::hoodlum_balloon::try_build_hoodlum_balloon_rework(mesh, &bones, scene);
                }
                let is_bouncy_mushroom = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "charact/champi.gf");
                if is_bouncy_mushroom {
                    return super::bouncy_mushroom::try_build_bouncy_mushroom_rework(mesh, &bones, scene);
                }
                let first_tex = first_mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| t.path.clone())
                    .unwrap_or_default();
                let second_tex = first_mat
                    .and_then(|m| m.layers.get(1))
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| t.path.clone())
                    .unwrap_or_default();
                match first_tex.as_str() {
                    "charact/plum_01.gf" => {
                        return super::plum::try_build_plum_rework(mesh, &bones, scene);
                    }
                    "charact/darklum.gf" => {
                        return super::black_lum::try_build_black_lum_rework(mesh, &bones, scene);
                    }
                    "charact/cham_body.gf" | "charact/cham_foot.gf" => {
                        return super::matuvu::try_build_matuvu_rework(mesh, &bones, scene);
                    }
                    "charact/tribelle.gf" => {
                        return super::tribelle::try_build_tribelle_rework(mesh, &bones, scene);
                    }
                    "charact/dirigible.gf" => {
                        return super::hoodlum_dirigible::try_build_hoodlum_dirigible_rework(mesh, &bones, scene);
                    }
                    "charact/cagsniper_gun.gf" => {
                        return super::hoodlum_weapons::try_build_hoodlum_blunderbuss_rework(mesh, &bones, scene);
                    }
                    "charact/cagbomb_bottle.gf" => {
                        return super::hoodlum_weapons::try_build_hoodlum_bomb_flask_rework(mesh, &bones, scene);
                    }
                    "charact/teensy_cour.gf" => {
                        return super::teensie_crown::try_build_teensie_crown_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Blender-sculpted Boss Inorganic Props Pack
                    "charact/razoff_gun.gf" => {
                        return super::boss_props::try_build_razoff_rifle_rework(mesh, &bones, scene);
                    }
                    "charact/raz_ball.gf" => {
                        return super::razoff_ball::try_build_razoff_ball_rework(mesh, &bones, scene);
                    }
                    "charact/beg_clothing.gf" => {
                        return super::boss_props::try_build_begoniax_fork_rework(mesh, &bones, scene);
                    }
                    "charact/beg_cauldronheadmember.gf" => {
                        return super::boss_props::try_build_begoniax_cauldron_rework(mesh, &bones, scene);
                    }
                    "charact/ref_sceptre.gf" | "charact/sceptreshine.gf" => {
                        return super::boss_props::try_build_reflux_sceptre_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Sculta + 1024px MaterialCraft Boss & Warship Ordnance Pack
                    "sfx/harpoon2.gf" => {
                        return super::boss_ordnance::try_build_razoff_harpoon_rework(mesh, &bones, scene);
                    }
                    "charact/celoche03.gf" | "charact/celoche04.gf" if bones.is_empty() => {
                        return super::boss_ordnance::try_build_celoche_torpedo_rework(mesh, &bones, scene);
                    }
                    "charact/celoche02.gf" if bones.is_empty() => {
                        return super::boss_ordnance::try_build_hoodlum_cannonball_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Sculta + 1024px MaterialCraft World Mechanical & Relic Gear Pack
                    "charact/grapmachine.gf" if bones.len() == 4 => {
                        return super::world_gear::try_build_grapple_ring_rework(mesh, &verts, &parts, &bones, scene);
                    }
                    "sfx/gold02_txy_reflect.gf" if second_tex == "charact/pickup.gf" => {
                        return super::world_gear::try_build_golden_key_rework(mesh, &bones, scene);
                    }
                    "mountain/mo_boisetcorde.gf" => {
                        return super::world_gear::try_build_flagpole_mast_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Sculta + 1024px MaterialCraft Industrial Steam Vent Grate
                    "factory/fac_railings.gf" => {
                        return super::industrial_props::try_build_factory_steam_grate_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Sculta + 1024px MaterialCraft Action & Mansion Hard-Surface Props
                    "charact/railsurf.gf" => {
                        return super::action_props::try_build_funkyboard_rework(mesh, &bones, scene);
                    }
                    "charact/raz_mine.gf" => {
                        return super::action_props::try_build_razoff_mine_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Blender-sculpted Enemy & World Inorganic Gear Pack
                    "charact/bouclius_shield.gf" => {
                        return super::enemy_gear::try_build_bouclius_shield_rework(mesh, &bones, scene);
                    }
                    "sfx/reflet_chrome01.gf" if second_tex == "charact/caggarde_ball_mul.gf" => {
                        return super::enemy_gear::try_build_spinneroo_kettlebell_rework(mesh, &bones, scene);
                    }
                    "charact/echasses.gf" => {
                        return super::enemy_gear::try_build_hoodboom_stilts_rework(mesh, &verts, &weights, &bones, scene);
                    }
                    "charact/gong.gf" => {
                        return super::enemy_gear::try_build_knaaren_gong_rework(mesh, &bones, scene);
                    }
                    "charact/twood_stick.gf" => {
                        return super::enemy_gear::try_build_teensie_staff_rework(mesh, &bones, scene);
                    }
                    "charact/gum_crown.gf" => {
                        return super::enemy_gear::try_build_gumsi_crown_rework(mesh, &bones, scene);
                    }
                    "charact/sceptre.gf" => {
                        return super::enemy_gear::try_build_gumsi_sceptre_rework(mesh, &bones, scene);
                    }
                    // High-fidelity Sculta + 1024px Baked PBR Laser-Washing Powder Powerup Gear
                    // (Throttle Rotor + Cutscene Helmet, LockJaw 3-Bone Claw + Cutscene;
                    // Heavy Metal Fist & Vortex keep Ubisoft's original models with bespoke 1024px PBR shaders!)
                    "charact/ray_heli_rotor.gf" if bones.len() == 9 => {
                        return super::powerup_gear::try_build_throttle_rotor_rework(&bones, scene);
                    }
                    "charact/raybody_superheli.gf" if bones.is_empty() => {
                        return super::powerup_gear::try_build_throttle_cutscene_rework(*at, &bones, &characters, scene);
                    }
                    "charact/rayhands_grappin.gf" if bones.len() == 3 => {
                        return super::powerup_gear::try_build_lockjaw_claw_rework(*at, mesh, &bones, &characters, scene);
                    }
                    "charact/rayhands_grappin.gf" if bones.is_empty() => {
                        return super::powerup_gear::try_build_lockjaw_cutscene_rework(*at, mesh, &bones, &characters, scene);
                    }
                    "charact/chain_grapin.gf" if bones.len() == 6 => {
                        return super::lockjaw_chain::build_lockjaw_chain_mesh(&verts, &weights, &bones, scene);
                    }
                    // Sprint-24 Shaders, VFX, Glacial Ice, Animated Ship Flag, Snowball & Creature Fixes
                    "sfx/cag_projectil_ad.gf" => {
                        return super::vfx_props::try_build_cag_projectile_rework(mesh, &bones, scene);
                    }
                    "sfx/cag_projectil2_ad.gf" => {
                        return super::vfx_props::try_build_cag_projectile_orb_rework(mesh, &bones, scene);
                    }
                    "mountain/mo_flag02.gf" => {
                        return super::vfx_props::try_build_ship_flag_rework(mesh, &parts, &bones, scene);
                    }
                    "charact/iceglob.gf" => {
                        return super::vfx_props::try_build_ice_block_rework(mesh, &bones, scene);
                    }
                    "charact/mouse_body.gf" => {
                        return super::vfx_props::try_build_mansion_mouse_rework(&verts, &weights, &parts, &bones, scene);
                    }
                    "charact/flab_body.gf" if bones.is_empty() && parts.len() == 2 => {
                        return super::vfx_props::try_build_flabar_untextured_fix(&verts, &weights, &parts, &bones, scene);
                    }
                    "" if bones.is_empty() && parts.len() == 1 && verts.len() == 9 => {
                        return super::vfx_props::try_build_flabar_untextured_fix(&verts, &weights, &parts, &bones, scene);
                    }
                    "charact/evilshadow.gf" => {
                        return super::vfx_props::try_build_evil_shadow_rework(&verts, &weights, &parts, &bones, scene);
                    }
                    "charact/teen_ghost01_ad.gf" if bones.len() == 8 => {
                        return super::vfx_props::try_build_teensie_ghost_rework(&verts, &weights, &parts, &bones, scene);
                    }
                    "sfx/reflux_fireball.gf" if bones.is_empty() || bones.len() == 2 => {
                        return super::vfx_props::try_build_reflux_fireball_rework(mesh, &bones, scene);
                    }
                    "mountain/snowball.gf" => {
                        return super::vfx_props::try_build_snowball_rework(mesh, &parts, &bones, scene);
                    }
                    // Sprint-24 Rigged Enemy Gear Pack 2 (Leptys L15 Sniper, Hoodstyler 7-Bone Gear, Heckler 4-Bone Armor/Cannon/Crane)
                    "charact/cagsniperl15.gf" if bones.len() == 13 => {
                        return super::enemy_gear_pack2::try_build_sniper_lept15_rework(mesh, &verts, &weights, &parts, &bones, scene);
                    }
                    "charact/cagoustic01.gf" if bones.len() == 7 => {
                        return super::enemy_gear_pack2::try_build_hoodstyler_gear_rework(mesh, &bones, scene);
                    }
                    "charact/hrolkhelmet.gf" if bones.len() == 4 => {
                        return super::enemy_gear_pack2::try_build_heckler_gear_rework(mesh, &bones, scene);
                    }
                    // Sprint-24 Critters, Fairies, Piranhas & Swamp Bramble Pack
                    "charact/ronce_morph.gf" if bones.len() == 7 => {
                        return super::critter_props::try_build_swamp_bramble_rework(mesh, &bones, scene);
                    }
                    "charact/fairylum.gf" if bones.len() == 6 => {
                        return super::critter_props::try_build_fairy_lum_rework(mesh, &bones, scene);
                    }
                    "charact/luisanes.gf" if bones.is_empty() => {
                        return super::critter_props::try_build_luisane_butterfly_rework(mesh, &bones, scene);
                    }
                    "charact/piranha.gf" if bones.len() == 4 => {
                        return super::critter_props::try_build_swamp_piranha_rework(mesh, &bones, scene);
                    }
                    "charact/piranhapeti.gf" if bones.len() == 15 => {
                        return super::critter_props::try_build_mini_piranha_swarm_rework(mesh, &bones, scene);
                    }
                    "charact/francesco.gf" if bones.len() == 6 => {
                        return super::critter_props::try_build_francesco_rework(mesh, &bones, scene);
                    }
                    // Sprint-24 Vehicles & Gunships Pack (Armaguiddon Shuttle + 14-Bone Razorfly Armored Ship)
                    "charact/razorfly01.gf" | "charact/shuttle01.gf" if bones.is_empty() => {
                        return super::gunships::try_build_armaguiddon_shuttle_rework(mesh, &verts, &parts, &bones, scene);
                    }
                    "charact/razorfly02.gf" | "charact/razorfly01.gf" if bones.len() == 14 => {
                        return super::gunships::try_build_razorfly_ship_rework(mesh, &bones, scene);
                    }
                    // Sprint-24 Boss Mechanical Contraptions Pack (Horrible Machine Boss Fly + Master Kaag Gantry)
                    "charact/bossfly_body.gf" if bones.len() == 11 => {
                        return super::boss_machines::try_build_horrible_machine_rework(mesh, &bones, scene);
                    }
                    "charact/masterportic.gf" if bones.len() == 7 => {
                        return super::boss_machines::try_build_master_kaag_gantry_rework(mesh, &bones, scene);
                    }
                    // Wave 2 Hero Dynamic Props & Track Planks (Teensie Highway Planks, Shoe Kart, Slapdash Paddle, Razoff Padlock)
                    "sk8/sk8_way.gf" if bones.is_empty() => {
                        return super::sk8_plank::build_sk8_plank_mesh(mesh, &bones, scene);
                    }
                    "charact/rayman.gf" if bones.is_empty() => {
                        return super::hero_props_wave2::try_replace_shoe_kart(*at, mesh, &bones, level, &characters, scene);
                    }
                    "charact/cagbaffe_baffe.gf" => {
                        return super::hero_props_wave2::try_replace_slapdash_paddle(mesh, &bones, scene);
                    }
                    "charact/raz_padlock.gf" if bones.is_empty() => {
                        return super::hero_props_wave2::try_replace_razoff_padlock(mesh, &bones, scene);
                    }
                    // Wave 3 Hero Mechanical Vehicles & Gear (Anglerfish Warship, Plum-Juice Machine, Razorfly Turret, Murfy's Manual)
                    "charact/celoche01.gf" if bones.is_empty() => {
                        return super::hoodlum_warship::try_replace_hoodlum_warship(mesh, &bones, scene);
                    }
                    "charact/plum_machine.gf" if bones.len() == 8 => {
                        return super::plum_machine::try_replace_plum_machine(mesh, &bones, scene);
                    }
                    "charact/razorfly_gun.gf" if bones.is_empty() => {
                        return super::hero_props_wave3::try_replace_razorfly_turret(mesh, &bones, scene);
                    }
                    "charact/booklet.gf" if bones.len() == 4 => {
                        return super::hero_props_wave3::try_replace_murfy_booklet(mesh, &bones, scene);
                    }
                    // Wave 4 Track W4-A — Céloche Colossal Tripod Submarine Boss (Slot 0 18-bone body/legs & Slot 1 10-bone pop-out turret)
                    "charact/celoche01.gf" if bones.len() == 18 => {
                        return super::celoche_boss::try_build_celoche_boss_rework(mesh, &bones, scene);
                    }
                    "charact/celoche03.gf" | "charact/celoche04.gf" if bones.len() == 10 => {
                        return super::celoche_boss::try_build_celoche_turret_rework(mesh, &bones, scene);
                    }
                    // Wave 4 Track W4-C — Enemy & Hero Mechanical Gear Pack #3 (Hard-Surface Only!)
                    "charact/cagflap_body.gf" if bones.len() == 5 => {
                        return super::enemy_gear_pack3::try_build_lavomatrix_gear_rework(mesh, &verts, &weights, &parts, &bones, scene);
                    }
                    "charact/skate_guard.gf" if bones.is_empty() => {
                        if let Some(reworked) = super::enemy_gear_pack3::try_build_sk8_guard_copter_slot_rework(mesh, &bones, scene) {
                            return Some(reworked);
                        }
                    }
                    "charact/razoff_hat.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack3::try_build_razoff_hat_rework(mesh, &bones, scene);
                    }
                    "charact/glob_sungla.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack3::try_build_globox_sunglasses_rework(mesh, &bones, scene);
                    }
                    "charact/beg_chair.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack3::try_build_begoniax_chair_rework(mesh, &bones, scene);
                    }
                    // Wave 5 Track W5-C2 — Colossal Architectural Columns & Rigid Character Gear Pack #4
                    "tower/tow_growall01txy.gf" if bones.len() == 13 => {
                        return super::enemy_gear_pack4::try_build_mic_column_shatter_rework(mesh, &bones, scene);
                    }
                    "tower/tow_growall01txy.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack4::try_build_mic_column_static_rework(mesh, &bones, scene);
                    }
                    "charact/teensi_forest.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack4::try_build_forest_teensie_hat_rework(mesh, &bones, scene);
                    }
                    "knagrott/iron01.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack4::try_build_razoff_shackle_rework(mesh, &bones, scene);
                    }
                    "charact/cagsniper_card.gf" if bones.is_empty() => {
                        return super::enemy_gear_pack4::try_build_sniper_card_rework(mesh, &bones, scene);
                    }
                    _ => {}
                }
                None
            });
            let rework_morph = rework.as_ref().and_then(|rw| {
                if !morphed_meshes.contains(at) {
                    return None;
                }
                ReworkMorphStencil::build(&verts, &weights, &rw.vertices, &rw.weights)
            });
            // Unified in-place morph-preserving Loop Subdivision + PBR/Enhanced-Texture
            // upgrade for ALL characters, companions, Teensies, Hoodlums, creatures & bosses:
            // preserves 100% of the user's installed original skeleton, animations, facial morph
            // targets, and runtime skin swaps while smoothing low-poly facets and upgrading materials!
            let mut vertex_detail: Option<Vec<f32>> = None;
            let refined = if rework.is_none() && modern_mesh.is_none() && mesh.look_at == 0 && !parts.is_empty() {
                let mut mat_overrides = Vec::with_capacity(parts.len());
                let mut part_is_upgraded = Vec::with_capacity(parts.len());
                let mut part_smoothable = Vec::with_capacity(parts.len());
                let mut part_profiles = Vec::with_capacity(parts.len());
                let mut part_use_uv1 = Vec::with_capacity(parts.len());
                let mut any_upgraded = false;
                let mut detail_scale_fn: Option<fn(Vec3) -> f32> = None;

                for part in &mut parts {
                    let mat_ref = scene.materials.get(part.material);
                    let tex0_path = mat_ref
                        .and_then(|m| m.layers.first())
                        .and_then(|l| scene.textures.get(l.texture))
                        .map(|t| t.path.clone())
                        .unwrap_or_default();
                    let is_shadow_lod = tex0_path.contains("shadowlod");

                    if let Some(spec) = super::hero_pbr::hero_pbr_spec_for_texture(&tex0_path) {
                        let upgraded_mat = super::hero_pbr::register_hero_pbr_material(part.material, &spec, scene);
                        part.modern_material = Some(upgraded_mat);
                        // Heavy Metal Fist & Vortex keep Ubisoft's exact original hard-surface geometry
                        // untouched (no Loop subdivision melting spikes or turbine cuffs), using only
                        // our upgraded 1024px PBR + clearcoat + anisotropic + emissive shaders!
                        let keep_exact_orig_geo = matches!(
                            tex0_path.as_str(),
                            "charact/rayhands_forcefist.gf" | "charact/rayhands_tornado.gf"
                        );
                        if keep_exact_orig_geo {
                            part.smoothable = false;
                            can_tessellate = false;
                        }
                        mat_overrides.push(upgraded_mat);
                        part_is_upgraded.push(!keep_exact_orig_geo);
                        part_smoothable.push(if keep_exact_orig_geo { false } else { part.smoothable });
                        part_profiles.push(super::hero_subdiv::SubdivProfile::Organic);
                        part_use_uv1.push(false);
                        if !keep_exact_orig_geo {
                            any_upgraded = true;
                        }
                        if detail_scale_fn.is_none() {
                            detail_scale_fn = spec.vertex_detail_scale;
                        }
                    } else if let Some((_, is_chrome_overlay, target_tex)) =
                        mat_ref.and_then(|m| super::char_pbr::char_pbr_target_layer(m, &scene.textures))
                    {
                        let target_owned = target_tex.to_owned();
                        if let Some(spec) = super::char_pbr::char_pbr_spec_for_texture(&target_owned) {
                            if let Some(up_mat) = super::char_pbr::register_char_pbr_material(part.material, &spec, scene) {
                                part.modern_material = Some(up_mat);
                                mat_overrides.push(up_mat);
                                part_is_upgraded.push(true);
                                part_smoothable.push(part.smoothable);
                                part_profiles.push(super::char_pbr::subdiv_profile_for_texture(&target_owned));
                                part_use_uv1.push(is_chrome_overlay);
                                any_upgraded = true;
                                if detail_scale_fn.is_none() {
                                    detail_scale_fn = spec.vertex_detail_scale;
                                }
                            } else {
                                mat_overrides.push(part.material);
                                part_is_upgraded.push(false);
                                part_smoothable.push(false);
                                part_profiles.push(super::hero_subdiv::SubdivProfile::Organic);
                                part_use_uv1.push(false);
                            }
                        } else {
                            mat_overrides.push(part.material);
                            part_is_upgraded.push(false);
                            part_smoothable.push(false);
                            part_profiles.push(super::hero_subdiv::SubdivProfile::Organic);
                            part_use_uv1.push(false);
                        }
                    } else if !is_shadow_lod
                        && eligible_tess
                        && part.corners.len() / 3 >= 24
                        && matches!(
                            tex0_path.as_str(),
                            "charact/evilshadow.gf"
                                | "charact/iceglob.gf"
                                | "charact/fairylum.gf"
                                | "charact/luisanes.gf"
                                | "charact/sceptreshine.gf"
                                | "charact/skate_guard02.gf"
                        )
                    {
                        // Smooth 3D additive spectral/crystal character meshes (Knaaren Shadow Spirit,
                        // Ice-Block Globox, Fairy Lum, Luisane, Reflux Sceptre Shine) while preserving
                        // their authentic CPA additive/translucent material!
                        mat_overrides.push(part.material);
                        part_is_upgraded.push(true);
                        part_smoothable.push(true);
                        part_profiles.push(super::char_pbr::subdiv_profile_for_texture(&tex0_path));
                        part_use_uv1.push(false);
                        any_upgraded = true;
                    } else {
                        mat_overrides.push(part.material);
                        part_is_upgraded.push(false);
                        part_smoothable.push(false);
                        part_profiles.push(super::hero_subdiv::SubdivProfile::Organic);
                        part_use_uv1.push(false);
                    }
                }

                if let Some(f) = detail_scale_fn {
                    vertex_detail = Some(verts.iter().map(|&p| f(p).clamp(0.0, 1.0)).collect());
                }

                if any_upgraded {
                    // For Rayman's worn powerup meshes (`slot 37` Throttle body+helmet, `slot 35` LockJaw
                    // hands, `slot 36` Vortex hands), strip the low-poly 2003 hard-surface helmet/clamps/shrouds
                    // from the Modern refined copy while preserving 100% of Rayman's original body, face,
                    // eyes, pupils & articulated gloves (and keeping Classic 2003 `parts` completely untouched!).
                    let mut powerup_attach: Option<&'static str> = None;
                    let filtered_corners: Vec<Option<Vec<(u16, [f32; 2], [f32; 2])>>> = parts
                        .iter()
                        .map(|p| {
                            let tex_p = scene
                                .materials
                                .get(p.material)
                                .and_then(|m| m.layers.first())
                                .and_then(|l| scene.textures.get(l.texture))
                                .map(|t| t.path.as_str())
                                .unwrap_or("");
                            let strip_kind = match (tex_p, bones.len()) {
                                ("charact/raybody_superheli.gf", 17) => Some("throttle_helmet"),
                                ("charact/rayhands_grappin.gf", 7) => Some("lockjaw_worn"),
                                _ => None,
                            };
                            if let Some(kind) = strip_kind {
                                powerup_attach = Some(kind);
                                let mut kept = Vec::with_capacity(p.corners.len());
                                for tri in p.corners.chunks_exact(3) {
                                    let uv_tri = [tri[0].1, tri[1].1, tri[2].1];
                                    if !super::powerup_gear::should_strip_base_powerup_tri(tex_p, bones.len(), uv_tri) {
                                        kept.extend_from_slice(tri);
                                    }
                                }
                                Some(kept)
                            } else {
                                None
                            }
                        })
                        .collect();

                    let owned_parts: Vec<OwnedSubdivPart> = parts
                        .iter()
                        .enumerate()
                        .map(|(pi, p)| OwnedSubdivPart {
                            material: p.material,
                            diffuse: p.diffuse,
                            ambient: p.ambient,
                            unlit_additive: p.unlit_additive,
                            corners: filtered_corners[pi].clone().unwrap_or_else(|| p.corners.clone()),
                            smoothable: part_smoothable[pi],
                            is_liquid_glass: p.is_liquid_glass,
                            is_rune_shield: p.is_rune_shield,
                            profile: part_profiles[pi],
                            use_uv1_as_uv0: part_use_uv1[pi],
                        })
                        .collect();
                    let base_smooth_tris: usize = owned_parts
                        .iter()
                        .enumerate()
                        .filter(|&(i, p)| p.smoothable && part_is_upgraded[i])
                        .map(|(_, p)| p.corners.len() / 3)
                        .sum();
                    let any_hard_surface = owned_parts
                        .iter()
                        .enumerate()
                        .any(|(i, p)| p.smoothable && part_is_upgraded[i] && p.profile == super::hero_subdiv::SubdivProfile::HardSurface);
                    // Compact low-poly meshes (<= 380 organic or <= 240 hard-surface base tris:
                    // Rayman fists, Bégoniax cauldron+head, Heckler helmet, Hoodstyler, Piranha,
                    // Muddibog, Bat, Mouse, Razoff hat/gun, Gumsi crown/sceptre, Snowball, etc.)
                    // receive 2 Loop iterations (16× C² smooth triangles, 100% GPU compute skinned!).
                    // Medium/large characters receive 1 Loop iteration (4× C² triangles, with
                    // optional close-up PN on purely organic medium characters <= 3,400 subdiv tris).
                    let loop_iters = if verts.len() >= 12
                        && base_smooth_tris >= 24
                        && ((!any_hard_surface && base_smooth_tris <= 380) || (any_hard_surface && base_smooth_tris <= 240))
                    {
                        2
                    } else {
                        1
                    };
                    subdiv_jobs.push(SubdivJob {
                        at: *at,
                        verts: verts.clone(),
                        weights: weights.clone(),
                        parts: owned_parts,
                        mat_overrides,
                        part_is_upgraded,
                        detail_scale_fn,
                        loop_iters,
                        powerup_attach,
                    });
                    None
                } else {
                    None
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
                    rework_morph,
                    refined,
                    vertex_detail,
                    gpu_skin: None,
                    external_rework,
                    content_hash,
                    shield_halo_mask,
                },
            );
        }
        // Execute Loop subdivision across all upgraded character meshes in parallel across CPU cores!
        if !subdiv_jobs.is_empty() {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(subdiv_jobs.len())
                .max(1);
            let next_idx = std::sync::atomic::AtomicUsize::new(0);
            let jobs_ref = &subdiv_jobs;
            let built: Vec<(Ptr, RefinedCharacterMesh, Option<&'static str>)> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..workers)
                    .map(|_| {
                        s.spawn(|| {
                            let mut local = Vec::new();
                            loop {
                                let i = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                if i >= jobs_ref.len() {
                                    break;
                                }
                                let job = &jobs_ref[i];
                                let inputs: Vec<super::hero_subdiv::HeroSubdivPartInput<'_>> = job
                                    .parts
                                    .iter()
                                    .map(|p| super::hero_subdiv::HeroSubdivPartInput {
                                        material: p.material,
                                        diffuse: p.diffuse,
                                        ambient: p.ambient,
                                        unlit_additive: p.unlit_additive,
                                        corners: &p.corners,
                                        smoothable: p.smoothable,
                                        is_liquid_glass: p.is_liquid_glass,
                                        is_rune_shield: p.is_rune_shield,
                                        profile: p.profile,
                                        use_uv1_as_uv0: p.use_uv1_as_uv0,
                                    })
                                    .collect();
                                if let Some(mut inner) = super::hero_subdiv::subdivide_hero_mesh_iters(
                                    &job.verts,
                                    &job.weights,
                                    &inputs,
                                    &job.mat_overrides,
                                    &job.part_is_upgraded,
                                    job.detail_scale_fn,
                                    job.loop_iters,
                                ) {
                                    if job.loop_iters >= 2 {
                                        inner.can_tessellate = false;
                                    }
                                    let rf_parts: Vec<MeshPart> = std::mem::take(&mut inner.parts)
                                        .into_iter()
                                        .map(|sp| MeshPart {
                                            material: sp.material,
                                            modern_material: None,
                                            diffuse: sp.diffuse,
                                            ambient: sp.ambient,
                                            unlit_additive: sp.unlit_additive,
                                            corners: sp.corners,
                                            smoothable: sp.smoothable,
                                            is_liquid_glass: sp.is_liquid_glass,
                                            is_rune_shield: sp.is_rune_shield,
                                        })
                                        .collect();
                                    local.push((job.at, RefinedCharacterMesh { inner, parts: rf_parts }, job.powerup_attach));
                                }
                            }
                            local
                        })
                    })
                    .collect();
                handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
            });
            for (at, mut rf, powerup_attach) in built {
                match powerup_attach {
                    Some("throttle_helmet") => super::powerup_gear::append_throttle_helmet_to_refined(&mut rf, scene),
                    Some("lockjaw_worn") => super::powerup_gear::append_lockjaw_worn_to_refined(&mut rf, scene),
                    _ => {}
                }
                if let Some(m) = meshes.get_mut(&at) {
                    m.refined = Some(rf);
                }
            }
        }
        let characters_list: Vec<_> = characters
            .characters
            .into_iter()
            .filter(|c| c.objects.iter().any(|o| o.is_some()) || c.object_tables.values().any(|t| t.objects.iter().any(|o| o.is_some())))
            .collect();
        let model_radii: Vec<f32> = characters_list
            .iter()
            .map(|c| {
                let mut max_r = 0.0f32;
                let all_objs = c
                    .objects
                    .iter()
                    .chain(c.object_tables.values().flat_map(|t| t.objects.iter()));
                for entry in all_objs.flatten() {
                    if let Some(m) = meshes.get(&entry.mesh) {
                        let s = Vec3::from(entry.scale).abs().max_element().max(1.0);
                        for &p in &m.vertices {
                            max_r = max_r.max(p.length() * s);
                        }
                    }
                }
                // Generous animation reach margin while keeping tiny props/gems tightly cullable,
                // without clamping huge bosses/airships/columns below their true mesh radius.
                (max_r + 5.5).max(6.0)
            })
            .collect();
        let mut anim_reach_cache: HashMap<(usize, u16), f32> = HashMap::new();
        let mut reach_pose = Pose::default();
        let mut reach_scratch = PoseScratch::default();
        let model_anim_reach: Vec<f32> = characters_list
            .iter()
            .map(|c| {
                let Some(bank) = characters.banks.get(c.bank) else { return 0.0 };
                let mut max_off = 0.0f32;
                for st in c.states.values() {
                    let Some(anim) = st.animation else { continue };
                    let off = *anim_reach_cache.entry((c.bank, anim)).or_insert_with(|| {
                        let frames = bank.frames(anim as usize).unwrap_or(1);
                        let last = frames.saturating_sub(1) as f32;
                        let mut best = 0.0f32;
                        for f in [0.0, last * 0.5, last] {
                            if bank.pose_with_into(anim as usize, f, &[], None, &mut reach_pose, &mut reach_scratch).is_ok() {
                                for ch in &reach_pose.channels {
                                    if ch.object.is_some() {
                                        let p = Vec3::new(ch.world[3][0], ch.world[3][1], ch.world[3][2]);
                                        if p.is_finite() {
                                            best = best.max(p.length());
                                        }
                                    }
                                }
                            }
                        }
                        best
                    });
                    max_off = max_off.max(off);
                }
                max_off
            })
            .collect();
        let model_cacheable: Vec<bool> = characters_list
            .iter()
            .map(|c| {
                let all_objs = c
                    .objects
                    .iter()
                    .chain(c.object_tables.values().flat_map(|t| t.objects.iter()));
                for entry in all_objs.flatten() {
                    if let Some(m) = meshes.get(&entry.mesh) {
                        if m.look_at != 0
                            || m.volumetric_lum.is_some()
                            || m.is_rayman
                            || m.parts.iter().any(|p| p.is_liquid_glass)
                            || m.rework.as_ref().is_some_and(|rw| rw.parts.iter().any(|p| p.is_liquid_glass))
                        {
                            return false;
                        }
                    }
                }
                true
            })
            .collect();
        let templates = level.always.templates.iter().map(|&(_, node)| node).collect();
        CharacterSceneData {
            banks: characters.banks,
            characters: characters_list,
            meshes,
            templates,
            lighting: Lighting::default(),
            model_radii,
            model_anim_reach,
            model_cacheable,
            lum_sphere_inner: Some(UnitSphere::icosphere(1)),
            is_lept_15: level.name.eq_ignore_ascii_case("lept_15"),
        }
    }

    pub fn count(&self) -> usize {
        self.characters.len()
    }

    /// Packs all static rest-pose character meshes (reworked, refined, and classic)
    /// into GPU storage buffers once on level upload so `skin.wgsl` can skin and
    /// light characters directly on the GPU with zero CPU vertex expansion.
    pub fn build_gpu_skin_pool(&mut self, device: &egui_wgpu::wgpu::Device, pool_gen: u64) -> Option<GpuSkinPool> {
        use egui_wgpu::wgpu::util::DeviceExt;
        let mut rest_verts: Vec<SkinRestVert> = Vec::new();
        let mut rest_corners: Vec<SkinRestCorner> = Vec::new();

        let compute_bone_bounds = |verts: &[Vec3], weights: &[Vec<(u8, f32)>], is_skinned: bool, vis: &mut dyn Iterator<Item = usize>| -> Vec<(u8, Vec3, Vec3)> {
            if !is_skinned || weights.is_empty() {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = Vec3::splat(f32::NEG_INFINITY);
                for vi in vis {
                    if let Some(&p) = verts.get(vi) {
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
                return if lo.x.is_finite() { vec![(u8::MAX, lo, hi)] } else { Vec::new() };
            }
            let mut per_bone: HashMap<u8, (Vec3, Vec3)> = HashMap::new();
            for vi in vis {
                let Some(&p) = verts.get(vi) else { continue };
                match weights.get(vi) {
                    Some(ws) if !ws.is_empty() => {
                        for &(b, w) in ws {
                            if w > 0.0 {
                                per_bone
                                    .entry(b)
                                    .and_modify(|(lo, hi)| {
                                        *lo = lo.min(p);
                                        *hi = hi.max(p);
                                    })
                                    .or_insert((p, p));
                            }
                        }
                    }
                    _ => {
                        per_bone
                            .entry(u8::MAX)
                            .and_modify(|(lo, hi)| {
                                *lo = lo.min(p);
                                *hi = hi.max(p);
                            })
                            .or_insert((p, p));
                    }
                }
            }
            per_bone.into_iter().map(|(b, (lo, hi))| (b, lo, hi)).collect()
        };

        for mesh in self.meshes.values_mut() {
            let is_skinned = !mesh.bones.is_empty();
            let mut slices = GpuSkinMeshSlices::default();

            if let Some(rw) = mesh.rework.as_ref() {
                let v_base = rest_verts.len() as u32;
                rest_verts.reserve(rw.vertices.len());
                for (i, &p) in rw.vertices.iter().enumerate() {
                    let n = rw.normals.get(i).copied().unwrap_or(Vec3::Z);
                    let ws = rw.weights.get(i).map(Vec::as_slice).unwrap_or(&[]);
                    rest_verts.push(SkinRestVert::from_rest(p, n, 1.0, ws));
                }
                slices.rework.reserve(rw.parts.len());
                for part in &rw.parts {
                    let tri_count = (part.corners.len() / 3) as u32;
                    let corner_base = rest_corners.len() as u32;
                    rest_corners.reserve(tri_count as usize * 3);
                    for &(vi, uv0) in &part.corners[..tri_count as usize * 3] {
                        rest_corners.push(SkinRestCorner {
                            vert_idx: v_base + vi,
                            _pad: 0,
                            uv0,
                            uv1: uv0,
                        });
                    }
                    let mut iter = part.corners[..tri_count as usize * 3].iter().map(|&(vi, _)| vi as usize);
                    let bone_bounds = compute_bone_bounds(&rw.vertices, &rw.weights, is_skinned, &mut iter);
                    slices.rework.push(GpuSkinPartSlice { corner_base, tri_count, bone_bounds });
                }
            }

            if let Some(rf) = mesh.refined.as_ref() {
                let v_base = rest_verts.len() as u32;
                rest_verts.reserve(rf.inner.vertices.len());
                for (i, &p) in rf.inner.vertices.iter().enumerate() {
                    let n = rf.inner.normals.get(i).copied().unwrap_or(Vec3::Z);
                    let det = rf.inner.vertex_detail.get(i).copied().unwrap_or(1.0);
                    let ws = rf.inner.weights.get(i).map(Vec::as_slice).unwrap_or(&[]);
                    rest_verts.push(SkinRestVert::from_rest(p, n, det, ws));
                }
                slices.refined.reserve(rf.parts.len());
                for part in &rf.parts {
                    let tri_count = (part.corners.len() / 3) as u32;
                    let corner_base = rest_corners.len() as u32;
                    rest_corners.reserve(tri_count as usize * 3);
                    for &(vi, uv0, uv1) in &part.corners[..tri_count as usize * 3] {
                        rest_corners.push(SkinRestCorner {
                            vert_idx: v_base + vi as u32,
                            _pad: 0,
                            uv0,
                            uv1,
                        });
                    }
                    let mut iter = part.corners[..tri_count as usize * 3].iter().map(|&(vi, _, _)| vi as usize);
                    let bone_bounds = compute_bone_bounds(&rf.inner.vertices, &rf.inner.weights, is_skinned, &mut iter);
                    slices.refined.push(GpuSkinPartSlice { corner_base, tri_count, bone_bounds });
                }
            }

            if let Some(pm) = mesh.modern_mesh.as_ref() {
                let v_base = rest_verts.len() as u32;
                rest_verts.reserve(pm.vertices.len());
                for (i, &p) in pm.vertices.iter().enumerate() {
                    let n = pm.normals.get(i).copied().unwrap_or(Vec3::Z);
                    rest_verts.push(SkinRestVert::from_rest(p, n, 1.0, &[]));
                }
                let tri_count = (pm.corners.len() / 3) as u32;
                let corner_base = rest_corners.len() as u32;
                rest_corners.reserve(tri_count as usize * 3);
                for &(vi, uv0, uv1) in &pm.corners[..tri_count as usize * 3] {
                    rest_corners.push(SkinRestCorner {
                        vert_idx: v_base + vi as u32,
                        _pad: 0,
                        uv0,
                        uv1,
                    });
                }
                let mut iter = pm.corners[..tri_count as usize * 3].iter().map(|&(vi, _, _)| vi as usize);
                let bone_bounds = compute_bone_bounds(&pm.vertices, &[], false, &mut iter);
                slices.modern_mesh = Some(GpuSkinPartSlice { corner_base, tri_count, bone_bounds });
            }

            if !mesh.parts.is_empty() && !mesh.vertices.is_empty() {
                let v_base = rest_verts.len() as u32;
                rest_verts.reserve(mesh.vertices.len());
                for (i, &p) in mesh.vertices.iter().enumerate() {
                    let n = mesh.normals.get(i).copied().unwrap_or(Vec3::Z);
                    let det = mesh.vertex_detail.as_ref().and_then(|vd| vd.get(i).copied()).unwrap_or(1.0);
                    let ws = mesh.weights.get(i).map(Vec::as_slice).unwrap_or(&[]);
                    rest_verts.push(SkinRestVert::from_rest(p, n, det, ws));
                }
                slices.classic.reserve(mesh.parts.len());
                for part in &mesh.parts {
                    let tri_count = (part.corners.len() / 3) as u32;
                    let corner_base = rest_corners.len() as u32;
                    rest_corners.reserve(tri_count as usize * 3);
                    for &(vi, uv0, uv1) in &part.corners[..tri_count as usize * 3] {
                        rest_corners.push(SkinRestCorner {
                            vert_idx: v_base + vi as u32,
                            _pad: 0,
                            uv0,
                            uv1,
                        });
                    }
                    let mut iter = part.corners[..tri_count as usize * 3].iter().map(|&(vi, _, _)| vi as usize);
                    let bone_bounds = compute_bone_bounds(&mesh.vertices, &mesh.weights, is_skinned, &mut iter);
                    slices.classic.push(GpuSkinPartSlice { corner_base, tri_count, bone_bounds });
                }
            }

            mesh.gpu_skin = Some(slices);
        }

        if rest_verts.is_empty() || rest_corners.is_empty() {
            return None;
        }
        let rest_verts_buf = device.create_buffer_init(&egui_wgpu::wgpu::util::BufferInitDescriptor {
            label: Some("character skin rest verts"),
            contents: bytemuck::cast_slice(&rest_verts),
            usage: egui_wgpu::wgpu::BufferUsages::STORAGE,
        });
        let rest_corners_buf = device.create_buffer_init(&egui_wgpu::wgpu::util::BufferInitDescriptor {
            label: Some("character skin rest corners"),
            contents: bytemuck::cast_slice(&rest_corners),
            usage: egui_wgpu::wgpu::BufferUsages::STORAGE,
        });
        Some(GpuSkinPool {
            rest_verts: rest_verts_buf,
            rest_corners: rest_corners_buf,
            gen: pool_gen,
        })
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

    /// Merges a donor `CharacterSceneData` (typically filtered to a few showcase
    /// models from one level) into `self`, remapping all `Ptr`s with `donor_tag`
    /// and shifting animation bank indices so multiple donor levels coexist safely
    /// in the Dev Model Showcase Playground. Returns the new model indices in `self`.
    pub(crate) fn merge_donor(&mut self, donor_tag: u32, donor: CharacterSceneData) -> Vec<usize> {
        let tag_bits = (donor_tag & 0x3F) << 26;
        let remap_ptr = |p: Ptr| Ptr {
            file: p.file,
            offset: tag_bits | (p.offset & 0x03FF_FFFF),
        };
        let bank_offset = self.banks.len();
        self.banks.extend(donor.banks);
        if self.lum_sphere_inner.is_none() {
            self.lum_sphere_inner = donor.lum_sphere_inner.or_else(|| Some(UnitSphere::icosphere(1)));
        }
        for (ptr, mesh) in donor.meshes {
            self.meshes.insert(remap_ptr(ptr), mesh);
        }
        let mut out_indices = Vec::with_capacity(donor.characters.len());
        for (i, mut ch) in donor.characters.into_iter().enumerate() {
            let model_idx = self.characters.len();
            ch.node = model_idx;
            ch.bank += bank_offset;
            ch.state = ch.state.map(remap_ptr);
            let mut new_states = HashMap::with_capacity(ch.states.len());
            for (k, mut st) in ch.states {
                st.at = remap_ptr(st.at);
                st.next = st.next.map(remap_ptr);
                for tr in &mut st.transitions {
                    tr.target = remap_ptr(tr.target);
                    tr.via = remap_ptr(tr.via);
                }
                for p in &mut st.prohibited {
                    *p = remap_ptr(*p);
                }
                new_states.insert(remap_ptr(k), st);
            }
            ch.states = new_states;
            for entry in ch.objects.iter_mut().flatten() {
                entry.mesh = remap_ptr(entry.mesh);
            }
            for mt in ch.morph_targets.values_mut() {
                mt.mesh = remap_ptr(mt.mesh);
            }
            let mut new_tables = HashMap::with_capacity(ch.object_tables.len());
            for (k, mut tbl) in ch.object_tables {
                for entry in tbl.objects.iter_mut().flatten() {
                    entry.mesh = remap_ptr(entry.mesh);
                }
                for mt in tbl.morph_targets.values_mut() {
                    mt.mesh = remap_ptr(mt.mesh);
                }
                new_tables.insert(remap_ptr(k), tbl);
            }
            ch.object_tables = new_tables;
            self.characters.push(ch);
            self.model_radii.push(donor.model_radii.get(i).copied().unwrap_or(16.0));
            self.model_anim_reach.push(donor.model_anim_reach.get(i).copied().unwrap_or(0.0));
            self.model_cacheable.push(donor.model_cacheable.get(i).copied().unwrap_or(false));
            out_indices.push(model_idx);
        }
        out_indices
    }

    /// Creates a visible `CharacterRuntime` for a specific model index, state index,
    /// animation frame, transform, and optional channel hide mask.
    pub(crate) fn runtime_for_model(
        &self,
        model_idx: usize,
        state_index: Option<u16>,
        frame: f32,
        transform: Mat4,
        hidden_channels: Option<Arc<HashSet<i16>>>,
    ) -> CharacterRuntime {
        let model = &self.characters[model_idx];
        let state = state_index
            .and_then(|idx| model.states.values().find(|s| s.index == idx).map(|s| s.at))
            .or(model.state)
            .or_else(|| model.states.keys().next().copied());
        CharacterRuntime {
            node: model.node,
            model: Some(model_idx),
            state,
            frame,
            transform: Some(transform),
            visible: true,
            internal_light: None,
            sub_animations: [None; MAX_SUB_ANIMATIONS],
            blend_from: None,
            hidden_channels,
            channel_overrides: None,
            object_table: None,
            object_swaps: None,
            cine_anim: None,
        }
    }

    /// Returns a `hidden_channels` mask that hides every animation channel in
    /// `(model_idx, state_index, frame)` EXCEPT those drawing one of `keep_objects`.
    pub(crate) fn hidden_channels_except_objects(
        &self,
        model_idx: usize,
        state_index: u16,
        frame: f32,
        keep_objects: &[u16],
    ) -> HashSet<i16> {
        let mut hidden = HashSet::new();
        let Some(model) = self.characters.get(model_idx) else { return hidden };
        let Some(st) = model.states.values().find(|s| s.index == state_index) else { return hidden };
        let Some(anim) = st.animation else { return hidden };
        let Some(bank) = self.banks.get(model.bank) else { return hidden };
        let Ok(pose) = bank.pose(anim as usize, frame) else { return hidden };
        for c in &pose.channels {
            let keep = c.object.is_some_and(|o| keep_objects.contains(&o));
            if !keep {
                hidden.insert(c.id);
            }
        }
        hidden
    }

    /// Inspects the active meshes drawn by `rt` to report `(has_builtin_upgrade, has_external_override, primary_hash)`.
    pub(crate) fn inspect_runtime_upgrade(&self, rt: &CharacterRuntime) -> (bool, bool, u32) {
        let Some(model_idx) = rt.model else { return (false, false, 0) };
        let Some(model) = self.characters.get(model_idx) else { return (false, false, 0) };
        let Some(st) = rt.state.and_then(|p| model.states.get(&p)) else { return (false, false, 0) };
        let Some(anim) = st.animation else { return (false, false, 0) };
        let Some(bank) = self.banks.get(model.bank) else { return (false, false, 0) };
        let Ok(pose) = bank.pose(anim as usize, rt.frame) else { return (false, false, 0) };
        let mut builtin = false;
        let mut external = false;
        let mut best_hash = 0u32;
        let mut best_tris = 0usize;
        for c in &pose.channels {
            if rt.hidden_channels.as_ref().is_some_and(|h| h.contains(&c.id)) {
                continue;
            }
            let Some(obj) = c.object else { continue };
            let Some(entry) = model.objects.get(obj as usize).copied().flatten() else { continue };
            let Some(mesh) = self.meshes.get(&entry.mesh) else { continue };
            let tris: usize = mesh.parts.iter().map(|p| p.corners.len() / 3).sum();
            if tris >= best_tris && mesh.content_hash != 0 {
                best_tris = tris;
                best_hash = mesh.content_hash;
            }
            if mesh.external_rework {
                external = true;
            } else if mesh.rework.is_some()
                || mesh.modern_mesh.is_some()
                || mesh.refined.is_some()
                || mesh.parts.iter().any(|p| p.modern_material.is_some())
            {
                builtin = true;
            }
        }
        (builtin, external, best_hash)
    }

    #[cfg(test)]
    pub(crate) fn dump_runtime_reference(
        &self,
        rt: &CharacterRuntime,
        scene: &LevelSceneData,
        out_dir: &std::path::Path,
        tag: &str,
    ) {
        use std::fmt::Write as _;
        let l_idx_of = |mat: Option<&super::level::MaterialData>, layer: usize| -> usize {
            mat.and_then(|m| m.layers.get(layer)).map_or(0, |l| l.texture)
        };
        let save_rgba_png_u8 = |path: &std::path::Path, w: u32, h: u32, rgba: &[u8]| {
            if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
                return;
            }
            if let Ok(file) = std::fs::File::create(path) {
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                if let Ok(mut writer) = enc.write_header() {
                    let _ = writer.write_image_data(&rgba[..(w * h * 4) as usize]);
                }
            }
        };
        let _ = std::fs::create_dir_all(out_dir);
        let Some(model_idx) = rt.model else { return };
        let Some(model) = self.characters.get(model_idx) else { return };
        let Some(st) = rt.state.and_then(|p| model.states.get(&p)) else { return };
        let Some(anim) = st.animation else { return };
        let Some(bank) = self.banks.get(model.bank) else { return };
        let Ok(pose) = bank.pose(anim as usize, rt.frame) else { return };

        let mut report = String::new();
        let _ = writeln!(report, "=== {tag} (model_idx={model_idx}, total_objects={}, pose_channels={}) ===", model.objects.len(), pose.channels.len());
        let mut dumped_tex: HashSet<usize> = HashSet::new();
        let mut seen_slots: HashSet<u16> = HashSet::new();

        for c in &pose.channels {
            if rt.hidden_channels.as_ref().is_some_and(|h| h.contains(&c.id)) {
                continue;
            }
            let Some(mut obj) = c.object else { continue };
            if let Some(&(_, rep)) = rt
                .object_swaps
                .as_deref()
                .map_or(&[][..], |v| v.as_slice())
                .iter()
                .find(|&&(from, _)| from == obj)
            {
                obj = rep;
            }
            if !seen_slots.insert(obj) {
                continue;
            }
            let Some(entry) = model.objects.get(obj as usize).copied().flatten() else { continue };
            let Some(mesh) = self.meshes.get(&entry.mesh) else { continue };
            let tris: usize = mesh.parts.iter().map(|p| p.corners.len() / 3).sum();
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for &v in &mesh.vertices {
                lo = lo.min(v);
                hi = hi.max(v);
            }
            let _ = writeln!(
                report,
                "SLOT {obj:3} (ch={:2}, parent={:?}) | ptr=0x{:x} | hash=0x{:08x} | verts={} tris={} | bones={} | look_at={} | rework={} refined={} | lo=({:.3},{:.3},{:.3}) hi=({:.3},{:.3},{:.3})",
                c.id,
                c.parent,
                entry.mesh.offset,
                mesh.content_hash,
                mesh.vertices.len(),
                tris,
                mesh.bones.len(),
                mesh.look_at,
                mesh.rework.is_some(),
                mesh.refined.is_some(),
                lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
            );
            // Per-bone vertex bounding boxes
            if !mesh.bones.is_empty() {
                let mut b_lo = vec![Vec3::splat(f32::INFINITY); mesh.bones.len()];
                let mut b_hi = vec![Vec3::splat(f32::NEG_INFINITY); mesh.bones.len()];
                let mut b_cnt = vec![0usize; mesh.bones.len()];
                for (vi, ws) in mesh.weights.iter().enumerate() {
                    let p = mesh.vertices[vi];
                    for &(bi, w) in ws {
                        if w > 0.15 && (bi as usize) < mesh.bones.len() {
                            b_lo[bi as usize] = b_lo[bi as usize].min(p);
                            b_hi[bi as usize] = b_hi[bi as usize].max(p);
                            b_cnt[bi as usize] += 1;
                        }
                    }
                }
                for bi in 0..mesh.bones.len() {
                    if b_cnt[bi] > 0 {
                        let _ = writeln!(
                            report,
                            "    bone[{bi:2}]: verts={:4} lo=({:+.3},{:+.3},{:+.3}) hi=({:+.3},{:+.3},{:+.3})",
                            b_cnt[bi], b_lo[bi].x, b_lo[bi].y, b_lo[bi].z, b_hi[bi].x, b_hi[bi].y, b_hi[bi].z
                        );
                    }
                }
            }
            for (pi, part) in mesh.parts.iter().enumerate() {
                let mat = scene.materials.get(part.material);
                let tex0 = mat
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| (l_idx_of(mat, 0), t.path.as_str(), t.data.width, t.data.height, t.transparent));
                let tex1 = mat
                    .and_then(|m| m.layers.get(1))
                    .and_then(|l| scene.textures.get(l.texture))
                    .map(|t| (l_idx_of(mat, 1), t.path.as_str(), t.data.width, t.data.height, t.transparent));
                let anim_n = mat.map_or(0, |m| m.animation.len());
                let additive = mat.is_some_and(|m| m.additive);
                let cull = mat.is_none_or(|m| m.cull);
                let modern_kind = mat.and_then(|m| m.modern.as_ref()).map(|k| format!("{k:?}"));
                let mod_mat_kind = part
                    .modern_material
                    .and_then(|mi| scene.materials.get(mi))
                    .and_then(|m| m.modern.as_ref())
                    .map(|k| format!("{k:?}"));
                let _ = writeln!(
                    report,
                    "  part[{pi}]: tris={:4} mat={} mod_mat={:?} additive={} cull={} unlit_add={} anim_frames={} tex0={:?} tex1={:?} modern={:?} mod_mat_kind={:?}",
                    part.corners.len() / 3,
                    part.material,
                    part.modern_material,
                    additive,
                    cull,
                    part.unlit_additive,
                    anim_n,
                    tex0,
                    tex1,
                    modern_kind,
                    mod_mat_kind
                );
                // Dump original tex0 + animation frames as PNGs
                if let Some(m) = mat {
                    let mut tex_ids: Vec<(usize, String)> = Vec::new();
                    for l in &m.layers {
                        if let Some(ts) = scene.textures.get(l.texture) {
                            tex_ids.push((l.texture, ts.path.clone()));
                        }
                    }
                    for (fi, &(ti, _dur)) in m.animation.iter().enumerate() {
                        if let Some(ts) = scene.textures.get(ti) {
                            tex_ids.push((ti, format!("{}_frame{:02}", ts.path, fi)));
                        }
                    }
                    for (tid, tname) in tex_ids {
                        if dumped_tex.insert(tid) {
                            if let Some(ts) = scene.textures.get(tid) {
                                if let Some(mip0) = ts.data.mips.first() {
                                    let clean: String = tname
                                        .chars()
                                        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                                        .collect();
                                    let p = out_dir.join(format!("{tag}_tex_{clean}.png"));
                                    save_rgba_png_u8(&p, ts.data.width, ts.data.height, mip0);
                                }
                            }
                        }
                    }
                }
            }
            // Export exact original 2003 OBJ + bone weights for Blender reference!
            let obj_path = out_dir.join(format!("{tag}_slot{obj:03}_mesh.obj"));
            let mut obj_s = String::new();
            let _ = writeln!(obj_s, "# {tag} slot {obj} verts={} tris={} bones={}", mesh.vertices.len(), tris, mesh.bones.len());
            for (vi, v) in mesh.vertices.iter().enumerate() {
                let _ = writeln!(obj_s, "v {:.6} {:.6} {:.6}", v.x, v.y, v.z);
                if let Some(ws) = mesh.weights.get(vi) {
                    if !ws.is_empty() {
                        let _ = write!(obj_s, "# bw {vi}");
                        for &(bi, w) in ws {
                            let _ = write!(obj_s, " {bi}:{w:.4}");
                        }
                        let _ = writeln!(obj_s);
                    }
                }
            }
            for n in &mesh.normals {
                let _ = writeln!(obj_s, "vn {:.6} {:.6} {:.6}", n.x, n.y, n.z);
            }
            let mut vt_idx = 1usize;
            for (pi, part) in mesh.parts.iter().enumerate() {
                let tpath = scene
                    .materials
                    .get(part.material)
                    .and_then(|m| m.layers.first())
                    .and_then(|l| scene.textures.get(l.texture))
                    .map_or("unknown", |t| t.path.as_str());
                let _ = writeln!(obj_s, "g part_{pi}_{}", tpath.replace(['/', '.'], "_"));
                for tri in part.corners.chunks_exact(3) {
                    for &(_, uv0, _) in tri {
                        let _ = writeln!(obj_s, "vt {:.6} {:.6}", uv0[0], 1.0 - uv0[1]);
                    }
                    let i0 = tri[0].0 as usize + 1;
                    let i1 = tri[1].0 as usize + 1;
                    let i2 = tri[2].0 as usize + 1;
                    let _ = writeln!(
                        obj_s,
                        "f {i0}/{}/{i0} {i1}/{}/{i1} {i2}/{}/{i2}",
                        vt_idx,
                        vt_idx + 1,
                        vt_idx + 2
                    );
                    vt_idx += 3;
                }
            }
            let _ = std::fs::write(obj_path, obj_s);
        }
        let _ = std::fs::write(out_dir.join(format!("{tag}_info.txt")), report);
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

    /// Measures the world AABB `(lo, hi)` and effective output triangle count of `runtime`
    /// with explicit `modern` & `updated_models` flags (used by the Dev Playground & tests).
    pub fn measure_pose(&self, runtime: &[CharacterRuntime], eye: Vec3, modern: bool, updated_models: bool) -> (Option<(Vec3, Vec3)>, usize) {
        let features = if modern {
            crate::settings::RenderFeatures { modern_models: updated_models, ..crate::settings::RenderFeatures::ALL }
        } else {
            crate::settings::RenderFeatures::CLASSIC
        };
        let mut gpu_verts = Vec::new();
        let mut draws = Vec::new();
        let mut tess_tris = Vec::new();
        let mut tess_draws = Vec::new();
        let mut tess_out_verts = 0u32;
        let mut scratch = CharacterPoseScratch::default();
        self.pose_into_gpu(
            runtime,
            eye,
            Vec3::Z,
            features,
            0.0,
            None,
            None,
            None,
            None,
            None,
            None,
            &mut scratch,
            &mut gpu_verts,
            &mut draws,
            &mut tess_tris,
            &mut tess_draws,
            &mut tess_out_verts,
        );
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for v in &gpu_verts {
            let p = Vec3::from(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
            any = true;
        }
        for tri in &tess_tris {
            for p4 in [tri.p0_c0, tri.p1_c1, tri.p2_c2] {
                let p = Vec3::new(p4[0], p4[1], p4[2]);
                lo = lo.min(p);
                hi = hi.max(p);
                any = true;
            }
        }
        let total_tris = gpu_verts.len() / 3 + tess_out_verts as usize / 3;
        (any.then_some((lo, hi)), total_tris)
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
        let mut gpu_verts = Vec::new();
        let mut tess_tris = Vec::new();
        let mut tess_draws = Vec::new();
        let mut tess_out_verts = 0u32;
        let mut scratch = CharacterPoseScratch::default();
        let features = if modern { crate::settings::RenderFeatures::ALL } else { crate::settings::RenderFeatures::CLASSIC };
        self.pose_into_gpu(runtime, eye, cam_up, features, rayman_wetness, None, None, None, None, None, None, &mut scratch, &mut gpu_verts, draws, &mut tess_tris, &mut tess_draws, &mut tess_out_verts);
        let vert_base = vertices.len() as u32;
        vertices.extend(gpu_verts.into_iter().map(GpuVertex::to_vertex));
        for d in draws.iter_mut() {
            d.vertices = (d.vertices.start + vert_base)..(d.vertices.end + vert_base);
        }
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
    /// emit straight into packed 56-byte `(vertices, draws)`, while smoothable
    /// characters within LOD range (`< 42u`) emit compact base triangles into
    /// `(tess_tris, tess_draws)` for parallel Curved PN-Triangle expansion in `tessellate.wgsl`.
    #[allow(clippy::too_many_arguments)]
    pub fn pose_into_gpu(
        &self,
        runtime: &[CharacterRuntime],
        eye: Vec3,
        cam_up: Vec3,
        features: crate::settings::RenderFeatures,
        rayman_wetness: f32,
        slosh_by_rt: Option<&HashMap<usize, ([f32; 2], f32)>>,
        force_pose_rts: Option<&HashSet<usize>>,
        visibility: Option<(&super::environment::Environment, &super::environment::VisibleSectors)>,
        cull_frustums: Option<(&super::camera::Frustum, Option<&super::camera::Frustum>)>,
        mut pose_cache: Option<&mut CharacterPoseCache>,
        mut gpu_skin: Option<&mut GpuSkinBatch>,
        scratch: &mut CharacterPoseScratch,
        vertices: &mut Vec<GpuVertex>,
        draws: &mut Vec<PosedDraw>,
        tess_tris: &mut Vec<TessInputTri>,
        tess_draws: &mut Vec<PosedDraw>,
        tess_out_verts: &mut u32,
    ) {
        if let Some(cache) = pose_cache.as_deref_mut() {
            if cache.entries.len() < runtime.len() {
                cache.entries.resize_with(runtime.len(), || None);
            } else if cache.entries.len() > runtime.len() {
                cache.entries.truncate(runtime.len());
            }
        }
        for (rt_idx, rt) in runtime.iter().enumerate() {
            if !rt.visible {
                continue;
            }
            let Some(model_idx) = rt.model else { continue };
            let model = &self.characters[model_idx];
            let character = rt.transform.unwrap_or_else(|| Mat4::from_cols_array_2d(&model.transform));
            let char_pos = character.w_axis.truncate();
            let char_dist_sq = char_pos.distance_squared(eye);
            let char_scale = character
                .x_axis
                .truncate()
                .length_squared()
                .max(character.y_axis.truncate().length_squared())
                .max(character.z_axis.truncate().length_squared())
                .sqrt()
                .max(1.0);
            let mesh_r = self.model_radii.get(model_idx).copied().unwrap_or(16.0);
            let anim_reach = self.model_anim_reach.get(model_idx).copied().unwrap_or(0.0);
            let is_cine = rt.cine_anim.is_some();
            // Cutscene tracks (`rt.cine_anim`) anchor `actor.transform` at `ref_transform`
            // while animating channels up to 300+ units away (e.g. `intro_15` `cine_intro15_03b`
            // places the Hoodlum airship & crew ~91u from the Fairy Council door `ref_transform`,
            // directly in front of the camera while `ref_transform` sits behind the camera!).
            // Large non-cutscene state offsets (e.g. `Tower_40` Reflux, `moor_19` Celoche,
            // `NIN_m_Dirigeable`) also shift far from `char_pos` and must be evaluated after posing.
            let has_large_anim_offset = is_cine || anim_reach * char_scale > 8.0;
            let pre_cull_r = (mesh_r + anim_reach) * char_scale;
            let force_pose = force_pose_rts.is_some_and(|s| s.contains(&rt_idx));
            let tagged_rt = force_pose.then_some(rt_idx as u32);
            // Skip skeletal posing, CPU skinning, and GPU uploads for distant characters
            // sitting inside culled sectors or completely behind both main and reflection frustums
            // (keeps all nearby actors within 20u for close point-light & sun shadows, keeps
            // Secret Finder targets posed behind walls in adjacent sectors for X-ray outlines,
            // and never pre-culls `StartCine` tracks on their un-animated `ref_transform`).
            if !is_cine && char_dist_sq > 20.0 * 20.0 {
                if let Some((main_f, refl_f)) = cull_frustums {
                    if !main_f.intersects_sphere(char_pos, pre_cull_r)
                        && !refl_f.is_some_and(|rf| rf.intersects_sphere(char_pos, pre_cull_r))
                    {
                        continue;
                    }
                }
            }
            if !force_pose && !has_large_anim_offset && char_dist_sq > 45.0 * 45.0 {
                if let Some((env, vis)) = visibility {
                    if !env.is_point_visible_fast(vis, char_pos) {
                        continue;
                    }
                }
            }
            let char_dist = char_dist_sq.sqrt();
            // Scale the rework LOD cutoff with the character's bounding radius so small/medium
            // actors stay at 64..160 m while colossal bosses & ships (Céloche ~90 m radius,
            // Hoodlum Warship, Winged Reflux) never pop back to 2003 geometry while filling the screen.
            let rework_lod_dist = (mesh_r.max(6.0) * 7.5).clamp(64.0, 640.0);
            let mut eff_dist = char_dist;
            let mut use_rework_lod = features.modern_models && eff_dist < rework_lod_dist;
            let can_cache = pose_cache.is_some()
                && !has_large_anim_offset
                && self.model_cacheable.get(model_idx).copied().unwrap_or(false)
                && rt.hidden_channels.is_none()
                && rt.channel_overrides.is_none()
                && rt.object_swaps.is_none();
            let cache_key = can_cache.then(|| {
                let cols = character.to_cols_array();
                let mut transform_bits = [0u32; 16];
                for i in 0..16 {
                    transform_bits[i] = cols[i].to_bits();
                }
                let internal_light_bits = rt.internal_light.map(|(a, d, c)| {
                    [
                        a.x.to_bits(), a.y.to_bits(), a.z.to_bits(),
                        d.x.to_bits(), d.y.to_bits(), d.z.to_bits(),
                        c.x.to_bits(), c.y.to_bits(), c.z.to_bits(),
                    ]
                });
                let sub_anims_bits = rt.sub_animations.map(|o| o.map(|(a, f, w)| (a, f.to_bits(), w.to_bits())));
                let blend_from_bits = rt.blend_from.map(|(a, f, w)| (a, f.to_bits(), w.to_bits()));
                let cine_anim_bits = rt.cine_anim.map(|(b, a, f)| (b, a, f.to_bits()));
                let tess_band = if !features.modern_models || char_dist >= 42.0 {
                    1
                } else if char_dist >= 22.0 {
                    2
                } else {
                    3
                };
                PoseCacheKey {
                    model_idx,
                    state: rt.state,
                    frame_bits: rt.frame.to_bits(),
                    transform_bits,
                    internal_light_bits,
                    sub_anims_bits,
                    blend_from_bits,
                    object_table: rt.object_table,
                    cine_anim_bits,
                    features,
                    tess_band,
                    use_modern_mesh: features.modern_models && char_dist < 58.0,
                    use_rework_lod,
                }
            });
            if let (Some(key), Some(cache)) = (cache_key.as_ref(), pose_cache.as_deref()) {
                if let Some(entry) = cache.entries[rt_idx].as_ref() {
                    if &entry.key == key {
                        let v_base = vertices.len() as u32;
                        vertices.extend_from_slice(&entry.verts);
                        for d in &entry.draws {
                            draws.push(PosedDraw {
                                vertices: (d.vertices.start + v_base)..(d.vertices.end + v_base),
                                rt_index: tagged_rt,
                                ..*d
                            });
                        }
                        if !entry.tess_tris.is_empty() {
                            let t_base = *tess_out_verts;
                            tess_tris.reserve(entry.tess_tris.len());
                            for tri in &entry.tess_tris {
                                let mut t = *tri;
                                t.meta[0] += t_base;
                                tess_tris.push(t);
                            }
                            for d in &entry.tess_draws {
                                tess_draws.push(PosedDraw {
                                    vertices: (d.vertices.start + t_base)..(d.vertices.end + t_base),
                                    rt_index: tagged_rt,
                                    ..*d
                                });
                            }
                            *tess_out_verts += entry.tess_out_verts;
                        }
                        continue;
                    }
                }
            }
            let rec_v_start = vertices.len();
            let rec_d_start = draws.len();
            let rec_tt_start = tess_tris.len();
            let rec_td_start = tess_draws.len();
            let rec_tv_start = *tess_out_verts;
            let rec_sd_start = gpu_skin.as_deref().map_or(0, |b| b.draws.len());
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
            r3_sim::apply_channel_overrides_into(character, &scratch.pose, rt.channel_overrides.as_deref(), &mut scratch.channel_worlds);
            solve_matuvu_leg_ik(&scratch.pose, &mut scratch.channel_worlds);
            let (objects, morph_targets) = rt
                .object_table
                .and_then(|p| model.object_tables.get(&p))
                .map(|t| (&t.objects, &t.morph_targets))
                .unwrap_or((&model.objects, &model.morph_targets));
            let mut eff_pos = char_pos;
            if has_large_anim_offset {
                // Compute true posed world bounds across active object channels (fallback to all
                // channels) so cutscene actors and large-offset animations use accurate frustum
                // culling, close-up reworked/tessellation LOD distances, and local sector lighting!
                let mut p_lo = Vec3::splat(f32::INFINITY);
                let mut p_hi = Vec3::splat(f32::NEG_INFINITY);
                for (ci, channel) in scratch.pose.channels.iter().enumerate() {
                    if channel.object.is_none()
                        || rt.hidden_channels.as_deref().is_some_and(|h| h.contains(&channel.id))
                    {
                        continue;
                    }
                    let wp = scratch.channel_worlds[ci].w_axis.truncate();
                    if wp.is_finite() {
                        p_lo = p_lo.min(wp);
                        p_hi = p_hi.max(wp);
                    }
                }
                for &(mesh_ci, _, link) in &scratch.pose.bone_links {
                    let Some(mch) = scratch.pose.channels.get(mesh_ci) else { continue };
                    if mch.object.is_none()
                        || rt.hidden_channels.as_deref().is_some_and(|h| h.contains(&mch.id))
                    {
                        continue;
                    }
                    if let Some(wm) = scratch.channel_worlds.get(link) {
                        let wp = wm.w_axis.truncate();
                        if wp.is_finite() {
                            p_lo = p_lo.min(wp);
                            p_hi = p_hi.max(wp);
                        }
                    }
                }
                if !p_lo.x.is_finite() {
                    for wm in &scratch.channel_worlds {
                        let wp = wm.w_axis.truncate();
                        if wp.is_finite() {
                            p_lo = p_lo.min(wp);
                            p_hi = p_hi.max(wp);
                        }
                    }
                }
                if p_lo.x.is_finite() {
                    let posed_pos = (p_lo + p_hi) * 0.5;
                    let posed_r = (p_hi - p_lo).length() * 0.5 + mesh_r * char_scale;
                    let posed_dist_sq = posed_pos.distance_squared(eye);
                    if posed_dist_sq > 20.0 * 20.0 {
                        if let Some((main_f, refl_f)) = cull_frustums {
                            if !main_f.intersects_sphere(posed_pos, posed_r)
                                && !refl_f.is_some_and(|rf| rf.intersects_sphere(posed_pos, posed_r))
                            {
                                continue;
                            }
                        }
                    }
                    if !force_pose && !is_cine && posed_dist_sq > 45.0 * 45.0 {
                        if let Some((env, vis)) = visibility {
                            if !env.is_point_visible_fast(vis, posed_pos) {
                                continue;
                            }
                        }
                    }
                    if is_cine || posed_pos.distance_squared(char_pos) > 4.0 * 4.0 {
                        eff_pos = posed_pos;
                    }
                    eff_dist = posed_dist_sq.sqrt();
                    use_rework_lod = features.modern_models && eff_dist < rework_lod_dist;
                }
            }
            let mut lit = self.lighting.at(eff_pos);
            if self.is_lept_15 && (features.updated_textures || features.modern_vfx) {
                lit.apply_lept_15_arena_lighting();
            }
            if let Some((ambient, direction, color)) = rt.internal_light {
                lit.add_own_light(ambient, direction, color);
            }
            let lit_gpu = gpu_skin.is_some().then(|| lit.pack_gpu());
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
                let effective_look_at = if features.modern_vfx && mesh.volumetric_lum.is_some() { 2 } else { mesh.look_at };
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
                let use_rework = use_rework_lod.then_some(()).and_then(|()| mesh.rework.as_ref());
                let use_refined = (use_rework.is_none() && use_rework_lod && features.updated_textures)
                    .then_some(())
                    .and_then(|()| mesh.refined.as_ref());
                // Use high-poly procedural gem/bubble meshes within 58u (compact base mesh beyond).
                let use_modern_mesh = (use_rework.is_none() && use_refined.is_none() && features.modern_models && eff_dist < 58.0)
                    .then_some(())
                    .and_then(|()| mesh.modern_mesh.as_ref());
                let has_active_morph = !channel.morphs.is_empty()
                    && channel.morphs.iter().any(|&(obj, progress)| {
                        progress.abs() > 1e-6 && morph_targets.get(&obj).is_some_and(|t| t.mesh == entry.mesh)
                    });
                // Fast path: GPU compute skinning (`skin.wgsl`) for all non-morphed,
                // non-billboard, non-PN-tessellated character meshes (reworked, refined, modern_mesh, & classic).
                // Uploads only ~1-2 KB of bone matrices + draw descriptors instead of MBs of vertices!
                if let (Some(batch), Some(slices), Some(lit_packed)) = (gpu_skin.as_deref_mut(), mesh.gpu_skin.as_ref(), lit_gpu) {
                    if mesh.look_at == 0 && !(features.modern_vfx && mesh.volumetric_lum.is_some()) && !has_active_morph {
                        let mirrored = object.determinant() < 0.0;
                        let char_extra = if features.updated_textures {
                            if use_refined.is_some() {
                                [if mesh.is_rayman { rayman_wetness.clamp(0.0, 1.0) } else { 0.0 }, 1.0, 0.0, 0.0]
                            } else if mesh.is_rayman {
                                [rayman_wetness.clamp(0.0, 1.0), 0.36, 0.0, 0.0]
                            } else {
                                [0.0, 0.16, 0.0, 0.0]
                            }
                        } else {
                            [0.0; 4]
                        };
                        let (lit_ambient, par_len, par_dir, par_col, pt_len, pt_pos_reach, pt_col) = lit_packed;
                        if let Some(rw) = use_rework {
                            let bone_base = batch.bones.len() as u32;
                            let (bone_count, skin_flags) = if !is_skinned || rw.weights.is_empty() {
                                batch.bones.push(GpuSkinBone::from_affine(aff, None));
                                (1u32, 0u32)
                            } else {
                                batch.bones.reserve(scratch.skin.len());
                                for &m in &scratch.skin {
                                    batch.bones.push(GpuSkinBone::from_affine(m, affine_to_dual_quat(m)));
                                }
                                (scratch.skin.len() as u32, SKIN_FLAG_IS_SKINNED | SKIN_FLAG_USE_DQS)
                            };
                            for (pi, part) in rw.parts.iter().enumerate() {
                                let Some(slice) = slices.rework.get(pi) else { continue };
                                if slice.tri_count == 0 {
                                    continue;
                                }
                                let (lo, hi) = eval_bone_bounds_world(&slice.bone_bounds, aff, &scratch.skin);
                                let center = (lo + hi) * 0.5;
                                let mut flags = skin_flags;
                                if mirrored {
                                    flags |= SKIN_FLAG_MIRRORED;
                                }
                                if part.unlit_additive {
                                    flags |= SKIN_FLAG_UNLIT_ADDITIVE;
                                }
                                let (liquid_center_inv_h, liquid_slosh) = if part.is_liquid_glass {
                                    flags |= SKIN_FLAG_IS_LIQUID_GLASS;
                                    let half_h = ((hi.z - lo.z) * 0.5).max(0.08);
                                    let (wob, agi) = slosh_by_rt.and_then(|m| m.get(&rt_idx).copied()).unwrap_or(([0.0, 0.0], 0.12));
                                    ([center.x, center.y, center.z, 1.0 / half_h], [wob[0], wob[1], agi, 0.0])
                                } else {
                                    ([0.0; 4], [0.0; 4])
                                };
                                let out_start = batch.total_out_verts;
                                let v_cnt = slice.tri_count * 3;
                                batch.total_tris += slice.tri_count;
                                batch.total_out_verts += v_cnt;
                                batch.draws.push(GpuSkinDraw {
                                    range: [batch.total_tris, slice.corner_base, out_start, flags],
                                    counts: [bone_base, bone_count, par_len, pt_len],
                                    diffuse: part.diffuse,
                                    ambient: [part.ambient[0], part.ambient[1], part.ambient[2], 1.0],
                                    char_extra,
                                    liquid_center_inv_h,
                                    liquid_slosh,
                                    lit_ambient,
                                    lit_par_dir: par_dir,
                                    lit_par_col: par_col,
                                    lit_pt_pos_reach: pt_pos_reach,
                                    lit_pt_col: pt_col,
                                });
                                batch.posed_draws.push(PosedDraw {
                                    material: part.material,
                                    vertices: out_start..(out_start + v_cnt),
                                    center,
                                    lo,
                                    hi,
                                    force_double_sided: false,
                                    rt_index: tagged_rt,
                                });
                            }
                            continue;
                        }
                        if let (Some(_pm), Some(slice)) = (use_modern_mesh, slices.modern_mesh.as_ref()) {
                            if slice.tri_count > 0 && !mesh.parts.is_empty() {
                                let bone_base = batch.bones.len() as u32;
                                batch.bones.push(GpuSkinBone::from_affine(aff, None));
                                let (lo, hi) = eval_bone_bounds_world(&slice.bone_bounds, aff, &[]);
                                let center = (lo + hi) * 0.5;
                                for part in &mesh.parts {
                                    let mut flags = if mirrored { SKIN_FLAG_MIRRORED } else { 0u32 };
                                    if part.unlit_additive {
                                        flags |= SKIN_FLAG_UNLIT_ADDITIVE;
                                    }
                                    let is_liq = features.modern_water_glass && part.is_liquid_glass;
                                    let (liquid_center_inv_h, liquid_slosh) = if is_liq {
                                        flags |= SKIN_FLAG_IS_LIQUID_GLASS;
                                        let half_h = ((hi.z - lo.z) * 0.5).max(0.08);
                                        let (wob, agi) = slosh_by_rt.and_then(|m| m.get(&rt_idx).copied()).unwrap_or(([0.0, 0.0], 0.12));
                                        ([center.x, center.y, center.z, 1.0 / half_h], [wob[0], wob[1], agi, 0.0])
                                    } else {
                                        ([0.0; 4], [0.0; 4])
                                    };
                                    let out_start = batch.total_out_verts;
                                    let v_cnt = slice.tri_count * 3;
                                    batch.total_tris += slice.tri_count;
                                    batch.total_out_verts += v_cnt;
                                    batch.draws.push(GpuSkinDraw {
                                        range: [batch.total_tris, slice.corner_base, out_start, flags],
                                        counts: [bone_base, 1, par_len, pt_len],
                                        diffuse: part.diffuse,
                                        ambient: [part.ambient[0], part.ambient[1], part.ambient[2], 1.0],
                                        char_extra,
                                        liquid_center_inv_h,
                                        liquid_slosh,
                                        lit_ambient,
                                        lit_par_dir: par_dir,
                                        lit_par_col: par_col,
                                        lit_pt_pos_reach: pt_pos_reach,
                                        lit_pt_col: pt_col,
                                    });
                                    batch.posed_draws.push(PosedDraw {
                                        material: part.material,
                                        vertices: out_start..(out_start + v_cnt),
                                        center,
                                        lo,
                                        hi,
                                        force_double_sided: is_liq || part.is_rune_shield,
                                        rt_index: tagged_rt,
                                    });
                                }
                            }
                            continue;
                        }
                        let (active_parts, active_slices, active_weights_empty, active_can_tess, max_subdiv, use_detail) = match use_refined {
                            Some(rf) => (
                                rf.parts.as_slice(),
                                slices.refined.as_slice(),
                                rf.inner.weights.is_empty(),
                                rf.inner.can_tessellate,
                                2u32,
                                true,
                            ),
                            None => (
                                mesh.parts.as_slice(),
                                slices.classic.as_slice(),
                                mesh.weights.is_empty(),
                                mesh.can_tessellate,
                                3u32,
                                false,
                            ),
                        };
                        let subdiv = tessellation_lod(features.modern_models && active_can_tess, mesh.is_rayman, eff_dist).min(max_subdiv);
                        if subdiv == 1 || !active_parts.iter().any(|p| p.smoothable) {
                            let bone_base = batch.bones.len() as u32;
                            let (bone_count, skin_flags) = if !is_skinned || active_weights_empty {
                                batch.bones.push(GpuSkinBone::from_affine(aff, None));
                                (1u32, 0u32)
                            } else if use_refined.is_some() {
                                batch.bones.reserve(scratch.skin.len());
                                for &m in &scratch.skin {
                                    batch.bones.push(GpuSkinBone::from_affine(m, affine_to_dual_quat(m)));
                                }
                                (scratch.skin.len() as u32, SKIN_FLAG_IS_SKINNED | SKIN_FLAG_USE_DQS)
                            } else {
                                batch.bones.reserve(scratch.skin.len());
                                for &m in &scratch.skin {
                                    batch.bones.push(GpuSkinBone::from_affine(m, None));
                                }
                                (scratch.skin.len() as u32, SKIN_FLAG_IS_SKINNED)
                            };
                            let use_char_pbr = features.updated_textures && use_refined.is_none();
                            for (pi, part) in active_parts.iter().enumerate() {
                                let Some(slice) = active_slices.get(pi) else { continue };
                                if slice.tri_count == 0 {
                                    continue;
                                }
                                let part_is_pbr = use_char_pbr && part.modern_material.is_some();
                                let part_mat = if part_is_pbr {
                                    part.modern_material.unwrap_or(part.material)
                                } else {
                                    part.material
                                };
                                let part_char_extra = if part_is_pbr {
                                    [char_extra[0], 1.0, char_extra[2], char_extra[3]]
                                } else {
                                    char_extra
                                };
                                let (lo, hi) = eval_bone_bounds_world(&slice.bone_bounds, aff, &scratch.skin);
                                let center = (lo + hi) * 0.5;
                                let mut flags = skin_flags;
                                if mirrored {
                                    flags |= SKIN_FLAG_MIRRORED;
                                }
                                if part.unlit_additive {
                                    flags |= SKIN_FLAG_UNLIT_ADDITIVE;
                                }
                                let is_liq = features.modern_water_glass && part.is_liquid_glass;
                                let (liquid_center_inv_h, liquid_slosh) = if is_liq {
                                    flags |= SKIN_FLAG_IS_LIQUID_GLASS;
                                    let half_h = ((hi.z - lo.z) * 0.5).max(0.08);
                                    let (wob, agi) = slosh_by_rt.and_then(|m| m.get(&rt_idx).copied()).unwrap_or(([0.0, 0.0], 0.12));
                                    ([center.x, center.y, center.z, 1.0 / half_h], [wob[0], wob[1], agi, 0.0])
                                } else {
                                    if use_detail || (part_is_pbr && mesh.vertex_detail.is_some()) {
                                        flags |= SKIN_FLAG_USE_VERTEX_DETAIL;
                                    }
                                    ([0.0; 4], [0.0; 4])
                                };
                                let out_start = batch.total_out_verts;
                                let v_cnt = slice.tri_count * 3;
                                batch.total_tris += slice.tri_count;
                                batch.total_out_verts += v_cnt;
                                let is_halo = use_refined.is_none() && pi < 64 && (mesh.shield_halo_mask & (1u64 << pi)) != 0;
                                let (part_diff, part_dim) = if features.modern_vfx && is_halo {
                                    ([part.diffuse[0], part.diffuse[1], part.diffuse[2], part.diffuse[3] * 0.28], 0.24)
                                } else {
                                    (part.diffuse, 1.0)
                                };
                                batch.draws.push(GpuSkinDraw {
                                    range: [batch.total_tris, slice.corner_base, out_start, flags],
                                    counts: [bone_base, bone_count, par_len, pt_len],
                                    diffuse: part_diff,
                                    ambient: [part.ambient[0], part.ambient[1], part.ambient[2], part_dim],
                                    char_extra: part_char_extra,
                                    liquid_center_inv_h,
                                    liquid_slosh,
                                    lit_ambient,
                                    lit_par_dir: par_dir,
                                    lit_par_col: par_col,
                                    lit_pt_pos_reach: pt_pos_reach,
                                    lit_pt_col: pt_col,
                                });
                                batch.posed_draws.push(PosedDraw {
                                    material: part_mat,
                                    vertices: out_start..(out_start + v_cnt),
                                    center,
                                    lo,
                                    hi,
                                    force_double_sided: is_liq || part.is_rune_shield,
                                    rt_index: tagged_rt,
                                });
                            }
                            continue;
                        }
                    }
                }
                let mut rework_morphed = false;
                let has_morphs = use_rework.is_none() && use_modern_mesh.is_none() && has_active_morph;
                if let Some(rw) = use_rework {
                    if !channel.morphs.is_empty() {
                        if let Some(st) = mesh.rework_morph.as_ref() {
                            rework_morphed = st.eval_morphed_positions(entry.mesh, &rw.vertices, &channel.morphs, morph_targets, &mut scratch.morphed);
                        }
                    }
                } else if has_morphs {
                    if let Some(rf) = use_refined {
                        rf.inner.eval_morphed_positions(entry.mesh, &mesh.vertices, &channel.morphs, morph_targets, &mut scratch.morphed);
                    } else {
                        morph_into(entry.mesh, &mesh.vertices, &channel.morphs, morph_targets, &mut scratch.morphed);
                    }
                }
                let (source, source_normals, active_weights): (&[Vec3], &[Vec3], &[Vec<(u8, f32)>]) =
                    match (use_rework, use_refined, use_modern_mesh) {
                        (Some(rw), _, _) => (
                            if rework_morphed { &scratch.morphed } else { &rw.vertices },
                            &rw.normals,
                            &rw.weights,
                        ),
                        (None, Some(rf), _) => (
                            if has_morphs { &scratch.morphed } else { &rf.inner.vertices },
                            &rf.inner.normals,
                            &rf.inner.weights,
                        ),
                        (None, None, Some(pm)) => (&pm.vertices, &pm.normals, &[]),
                        (None, None, None) => (if has_morphs { &scratch.morphed } else { &mesh.vertices }, &mesh.normals, &mesh.weights),
                    };
                scratch.posed.clear();
                scratch.posed.reserve(source.len());
                if !is_skinned || active_weights.is_empty() {
                    let sx2 = aff.matrix3.x_axis.length_squared();
                    let sy2 = aff.matrix3.y_axis.length_squared();
                    let sz2 = aff.matrix3.z_axis.length_squared();
                    let uniform_ortho = sx2 > 1e-6
                        && (sx2 - sy2).abs() <= sx2 * 1e-3
                        && (sx2 - sz2).abs() <= sx2 * 1e-3
                        && aff.matrix3.x_axis.dot(aff.matrix3.y_axis).abs() <= sx2 * 1e-3
                        && aff.matrix3.x_axis.dot(aff.matrix3.z_axis).abs() <= sx2 * 1e-3
                        && aff.matrix3.y_axis.dot(aff.matrix3.z_axis).abs() <= sx2 * 1e-3;
                    if uniform_ortho && source_normals.len() == source.len() {
                        let inv_s = 1.0 / sx2.sqrt();
                        let nmat = glam::Mat3A::from_cols(
                            aff.matrix3.x_axis * inv_s,
                            aff.matrix3.y_axis * inv_s,
                            aff.matrix3.z_axis * inv_s,
                        );
                        for i in 0..source.len() {
                            let p = aff.transform_point3(source[i]);
                            let n = Vec3::from(nmat * glam::Vec3A::from(source_normals[i]));
                            scratch.posed.push((p, n));
                        }
                    } else {
                        for i in 0..source.len() {
                            let v = source[i];
                            let n = source_normals.get(i).copied().unwrap_or(Vec3::Z);
                            scratch.posed.push((aff.transform_point3(v), aff.transform_vector3(n).normalize_or(Vec3::Z)));
                        }
                    }
                } else {
                    let skin_max = scratch.skin.len() - 1;
                    // Volume-preserving Dual-Quaternion Skinning for sculpted & Loop-subdivided
                    // multi-bone meshes (prevents candy-wrapper shoulder/armpit/elbow/knee pinch!).
                    let use_dqs = use_rework.is_some() || use_refined.is_some();
                    if use_dqs {
                        scratch.skin_dq.clear();
                        scratch.skin_dq.reserve(scratch.skin.len());
                        for m in &scratch.skin {
                            scratch.skin_dq.push(affine_to_dual_quat(*m));
                        }
                    }
                    for i in 0..source.len() {
                        let v = source[i];
                        let n = source_normals.get(i).copied().unwrap_or(Vec3::Z);
                        let pair = match active_weights.get(i) {
                            Some(ws) if ws.len() == 1 => {
                                let m = scratch.skin[(ws[0].0 as usize).min(skin_max)];
                                (m.transform_point3(v), m.transform_vector3(n).normalize_or(Vec3::Z))
                            }
                            Some(ws) if !ws.is_empty() => {
                                if use_dqs {
                                    if let Some(res) = skin_vert_dqs(v, n, ws, &scratch.skin_dq, skin_max) {
                                        res
                                    } else {
                                        let (mut p, mut nn) = (Vec3::ZERO, Vec3::ZERO);
                                        for &(b, w) in ws {
                                            let m = scratch.skin[(b as usize).min(skin_max)];
                                            p += m.transform_point3(v) * w;
                                            nn += m.transform_vector3(n) * w;
                                        }
                                        (p, nn.normalize_or(Vec3::Z))
                                    }
                                } else {
                                    let (mut p, mut nn) = (Vec3::ZERO, Vec3::ZERO);
                                    for &(b, w) in ws {
                                        let m = scratch.skin[(b as usize).min(skin_max)];
                                        p += m.transform_point3(v) * w;
                                        nn += m.transform_vector3(n) * w;
                                    }
                                    (p, nn.normalize_or(Vec3::Z))
                                }
                            }
                            _ => (aff.transform_point3(v), aff.transform_vector3(n).normalize_or(Vec3::Z)),
                        };
                        scratch.posed.push(pair);
                    }
                }
                // a mirrored object (negative scale) winds the other way
                let mirrored = object.determinant() < 0.0;
                let char_extra = if features.updated_textures {
                    if use_refined.is_some() {
                        [if mesh.is_rayman { rayman_wetness.clamp(0.0, 1.0) } else { 0.0 }, 1.0, 0.0, 0.0]
                    } else if mesh.is_rayman {
                        [rayman_wetness.clamp(0.0, 1.0), 0.36, 0.0, 0.0]
                    } else {
                        [0.0, 0.16, 0.0, 0.0]
                    }
                } else {
                    [0.0; 4]
                };
                let refined_detail = use_refined.map(|rf| rf.inner.vertex_detail.as_slice());
                let char_extra_packed = [
                    f32_to_f16(char_extra[0]),
                    f32_to_f16(char_extra[1]),
                    f32_to_f16(char_extra[2]),
                    f32_to_f16(char_extra[3]),
                ];
                if let Some(rw) = use_rework {
                    // Precompute vertex lighting & packed normals ONCE per unique vertex.
                    scratch.posed_lit.clear();
                    scratch.posed_norm_packed.clear();
                    scratch.posed_lit.reserve(scratch.posed.len());
                    scratch.posed_norm_packed.reserve(scratch.posed.len());
                    for &(p, n) in &scratch.posed {
                        scratch.posed_lit.push(lit.shade(p, n));
                        scratch.posed_norm_packed.push([f32_to_snorm16(n.x), f32_to_snorm16(n.y), f32_to_snorm16(n.z), 0]);
                    }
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
                        let d = part.diffuse;
                        let a = part.ambient;
                        let d3_f16 = f32_to_f16(d[3]);
                        let unlit_col = [0x3c00, 0x3c00, 0x3c00, d3_f16];
                        if !part.unlit_additive {
                            scratch.posed_col_packed.clear();
                            scratch.posed_col_packed.reserve(scratch.posed_lit.len());
                            for &light in &scratch.posed_lit {
                                scratch.posed_col_packed.push([
                                    f32_to_f16((d[0] * light.x + a[0]).min(1.45)),
                                    f32_to_f16((d[1] * light.y + a[1]).min(1.45)),
                                    f32_to_f16((d[2] * light.z + a[2]).min(1.45)),
                                    d3_f16,
                                ]);
                            }
                        }
                        vertices.reserve(part.corners.len());
                        let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
                        for tri in part.corners.chunks_exact(3) {
                            for k in order {
                                let (vi, uv0) = tri[k];
                                let Some(&(p, _)) = scratch.posed.get(vi as usize) else { continue };
                                let color = if part.unlit_additive { unlit_col } else { scratch.posed_col_packed[vi as usize] };
                                let wind = if let Some((vc, half_h, wob, agi)) = liquid_frame {
                                    let h_norm = ((p.z - vc.z) / half_h).clamp(-1.0, 1.0);
                                    let slosh_dz = ((p.x - vc.x) * wob[0] + (p.y - vc.y) * wob[1]) / half_h;
                                    [f32_to_f16(h_norm), f32_to_f16(slosh_dz), f32_to_f16(agi), 0x3c00]
                                } else {
                                    char_extra_packed
                                };
                                vertices.push(GpuVertex {
                                    position: p.into(),
                                    color,
                                    uv0,
                                    uv1: uv0,
                                    weights: WEIGHTS_ONE_F16,
                                    wind,
                                    normal: scratch.posed_norm_packed[vi as usize],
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
                                rt_index: tagged_rt,
                            });
                        }
                    }
                    continue;
                }
                // Distance-adaptive tessellation LOD:
                //   - subdiv 3 (9× tris): Rayman within 26u, any character within 18u
                //   - subdiv 2 (4× tris): mid-range 18..42u (and cap for already 4× Loop-subdivided heroes -> 16× total!)
                //   - subdiv 1 (pass-through): far characters >= 42u (zero GPU tessellation cost)
                let (active_parts, active_weld_of, active_weld_count, active_can_tess, max_subdiv) = match use_refined {
                    Some(rf) => (
                        rf.parts.as_slice(),
                        rf.inner.weld_of.as_slice(),
                        rf.inner.weld_count,
                        rf.inner.can_tessellate,
                        2u32,
                    ),
                    None => (
                        mesh.parts.as_slice(),
                        mesh.weld_of.as_slice(),
                        mesh.weld_count,
                        mesh.can_tessellate,
                        3u32,
                    ),
                };
                let subdiv = tessellation_lod(features.modern_models && active_can_tess, mesh.is_rayman, eff_dist).min(max_subdiv);
                let mut plain_lit_ready = false;
                let mut plain_norm_ready = false;
                if subdiv > 1 {
                    compute_welded_normals_fast(&scratch.posed, active_parts, active_weld_of, active_weld_count, mirrored, &mut scratch.weld_scratch);
                    // Precompute crease-aware shading normal & lighting ONCE per unique vertex.
                    scratch.tess_sn_lit.clear();
                    scratch.tess_sn_lit.reserve(scratch.posed.len());
                    for (vi, &(p, an)) in scratch.posed.iter().enumerate() {
                        let wn = active_weld_of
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
                let use_char_pbr = features.updated_textures && use_refined.is_none();
                for (pi, part) in active_parts.iter().enumerate() {
                    let part_is_pbr = use_char_pbr && part.modern_material.is_some();
                    let part_mat = if part_is_pbr {
                        part.modern_material.unwrap_or(part.material)
                    } else {
                        part.material
                    };
                    let part_char_extra = if part_is_pbr {
                        [char_extra[0], 1.0, char_extra[2], char_extra[3]]
                    } else {
                        char_extra
                    };
                    let part_extra_packed = if part_is_pbr {
                        [char_extra_packed[0], f32_to_f16(1.0), char_extra_packed[2], char_extra_packed[3]]
                    } else {
                        char_extra_packed
                    };
                    let part_detail = refined_detail
                        .or_else(|| part_is_pbr.then_some(()).and_then(|()| mesh.vertex_detail.as_deref()));
                    if subdiv > 1 && part.smoothable {
                        let start = *tess_out_verts;
                        let mut center = Vec3::ZERO;
                        let mut count = 0u32;
                        let mut lo = Vec3::splat(f32::INFINITY);
                        let mut hi = Vec3::splat(f32::NEG_INFINITY);
                        queue_tess_part(
                            part,
                            &scratch.posed,
                            active_weld_of,
                            &scratch.weld_scratch,
                            &scratch.tess_sn_lit,
                            part_detail,
                            mirrored,
                            subdiv,
                            part_char_extra,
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
                                material: part_mat,
                                vertices: start..end,
                                center: center / count as f32,
                                lo,
                                hi,
                                force_double_sided: false,
                                rt_index: tagged_rt,
                            });
                        }
                        continue;
                    }
                    if !plain_norm_ready {
                        scratch.posed_norm_packed.clear();
                        scratch.posed_norm_packed.reserve(scratch.posed.len());
                        for &(_, n) in &scratch.posed {
                            scratch.posed_norm_packed.push([f32_to_snorm16(n.x), f32_to_snorm16(n.y), f32_to_snorm16(n.z), 0]);
                        }
                        plain_norm_ready = true;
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
                    let is_halo = use_refined.is_none() && pi < 64 && (mesh.shield_halo_mask & (1u64 << pi)) != 0;
                    let dim = if features.modern_vfx && mesh.volumetric_lum.is_some() {
                        0.55
                    } else if features.modern_vfx && is_halo {
                        0.24
                    } else {
                        1.0
                    };
                    let liquid_frame = (features.modern_water_glass && part.is_liquid_glass).then(|| {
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
                    let d = part.diffuse;
                    let a = part.ambient;
                    let d3_val = if features.modern_vfx && is_halo { d[3] * 0.28 } else { d[3] };
                    let d3_f16 = f32_to_f16(d3_val);
                    let dim_f16 = f32_to_f16(dim);
                    let unlit_col = [dim_f16, dim_f16, dim_f16, d3_f16];
                    if !part.unlit_additive {
                        scratch.posed_col_packed.clear();
                        scratch.posed_col_packed.reserve(scratch.posed_lit.len());
                        for &light in &scratch.posed_lit {
                            scratch.posed_col_packed.push([
                                f32_to_f16((d[0] * light.x + a[0]).min(1.45) * dim),
                                f32_to_f16((d[1] * light.y + a[1]).min(1.45) * dim),
                                f32_to_f16((d[2] * light.z + a[2]).min(1.45) * dim),
                                d3_f16,
                            ]);
                        }
                    }
                    vertices.reserve(corners.len());
                    let order: [usize; 3] = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
                    for tri in corners.chunks_exact(3) {
                        for k in order {
                            let (vi, uv0, uv1) = tri[k];
                            let Some(&(p, _)) = scratch.posed.get(vi as usize) else { continue };
                            let color = if part.unlit_additive { unlit_col } else { scratch.posed_col_packed[vi as usize] };
                            let wind = if let Some((vc, half_h, wob, agi)) = liquid_frame {
                                let h_norm = ((p.z - vc.z) / half_h).clamp(-1.0, 1.0);
                                let slosh_dz = ((p.x - vc.x) * wob[0] + (p.y - vc.y) * wob[1]) / half_h;
                                [f32_to_f16(h_norm), f32_to_f16(slosh_dz), f32_to_f16(agi), 0x3c00]
                            } else if let Some(vd) = part_detail {
                                let det = vd.get(vi as usize).copied().unwrap_or(1.0);
                                [part_extra_packed[0], f32_to_f16(det), part_extra_packed[2], part_extra_packed[3]]
                            } else {
                                part_extra_packed
                            };
                            vertices.push(GpuVertex {
                                position: p.into(),
                                color,
                                uv0,
                                uv1,
                                weights: WEIGHTS_ONE_F16,
                                wind,
                                normal: scratch.posed_norm_packed[vi as usize],
                            });
                            center += p;
                            lo = lo.min(p);
                            hi = hi.max(p);
                        }
                    }
                    if let (true, Some((half_r, core_uv))) = (features.modern_vfx, mesh.volumetric_lum) {
                        let scale = (raw_object.x_axis.truncate().length()
                            + raw_object.y_axis.truncate().length()
                            + raw_object.z_axis.truncate().length())
                            * (1.0 / 3.0);
                        let lum_center = raw_object.w_axis.truncate();
                        let r_base = half_r * scale;
                        if r_base > 0.01 && eff_dist < 55.0 {
                            if let Some(inner) = self.lum_sphere_inner.as_ref() {
                                emit_volumetric_lum_shells(
                                    lum_center,
                                    r_base,
                                    core_uv,
                                    eye,
                                    eff_dist,
                                    inner,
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
                            material: part_mat,
                            vertices: start..end,
                            center: center / (end - start) as f32,
                            lo,
                            hi,
                            force_double_sided: liquid_frame.is_some() || part.is_rune_shield,
                            rt_index: tagged_rt,
                        });
                    }
                }
            }
            let used_gpu_skin = gpu_skin.as_deref().is_some_and(|b| b.draws.len() > rec_sd_start);
            if let (false, Some(key), Some(cache)) = (used_gpu_skin, cache_key, pose_cache.as_deref_mut()) {
                let v_base = rec_v_start as u32;
                let verts = vertices[rec_v_start..].to_vec();
                let mut c_draws = Vec::with_capacity(draws.len() - rec_d_start);
                for d in &draws[rec_d_start..] {
                    c_draws.push(PosedDraw {
                        vertices: (d.vertices.start - v_base)..(d.vertices.end - v_base),
                        ..*d
                    });
                }
                let mut c_tris = Vec::with_capacity(tess_tris.len() - rec_tt_start);
                for tri in &tess_tris[rec_tt_start..] {
                    let mut t = *tri;
                    t.meta[0] -= rec_tv_start;
                    c_tris.push(t);
                }
                let mut c_tdraws = Vec::with_capacity(tess_draws.len() - rec_td_start);
                for d in &tess_draws[rec_td_start..] {
                    c_tdraws.push(PosedDraw {
                        vertices: (d.vertices.start - rec_tv_start)..(d.vertices.end - rec_tv_start),
                        ..*d
                    });
                }
                cache.entries[rt_idx] = Some(CachedCharPose {
                    key,
                    verts,
                    draws: c_draws,
                    tess_tris: c_tris,
                    tess_draws: c_tdraws,
                    tess_out_verts: *tess_out_verts - rec_tv_start,
                });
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
/// Converts a proper right-handed uniform-scale orthonormal `Affine3A` into a
/// Dual Quaternion `(q_real, q_dual, scale)`.
///
/// Returns `None` for mirrored (`det < 0`), sheared (non-orthogonal columns,
/// e.g. a non-uniformly scaled bone composed with a rotated inverse-bind matrix
/// such as `Tower_40` Reflux's jaw or back crystal), or non-uniformly scaled
/// bones so callers fall back cleanly to exact LBS.
#[inline]
fn affine_to_dual_quat(m: Affine3A) -> Option<(glam::Quat, glam::Quat, f32)> {
    let x = Vec3::from(m.matrix3.x_axis);
    let y = Vec3::from(m.matrix3.y_axis);
    let z = Vec3::from(m.matrix3.z_axis);
    let sx = x.length();
    let sy = y.length();
    let sz = z.length();
    if sx < 1e-4 || sy < 1e-4 || sz < 1e-4 {
        return None;
    }
    let s_avg = (sx + sy + sz) * (1.0 / 3.0);
    if (sx - s_avg).abs() > s_avg * 0.005
        || (sy - s_avg).abs() > s_avg * 0.005
        || (sz - s_avg).abs() > s_avg * 0.005
    {
        return None;
    }
    let rx = x / sx;
    let ry = y / sy;
    let rz = z / sz;
    if rx.dot(ry).abs() > 0.005 || rx.dot(rz).abs() > 0.005 || ry.dot(rz).abs() > 0.005 {
        return None;
    }
    if rx.cross(ry).dot(rz) <= 0.99 {
        return None;
    }
    let qr = glam::Quat::from_mat3(&glam::Mat3::from_cols(rx, ry, rz)).normalize();
    let t = Vec3::from(m.translation);
    // `q_dual = 0.5 * (t_quat * q_real)`
    let tq = glam::Quat::from_xyzw(t.x, t.y, t.z, 0.0);
    let qd = (tq * qr) * 0.5;
    Some((qr, qd, s_avg))
}

#[inline]
fn skin_vert_dqs(
    v: Vec3,
    n: Vec3,
    ws: &[(u8, f32)],
    dqs: &[Option<(glam::Quat, glam::Quat, f32)>],
    skin_max: usize,
) -> Option<(Vec3, Vec3)> {
    let (r0, d0, s0) = dqs[(ws[0].0 as usize).min(skin_max)]?;
    let mut qr = r0 * ws[0].1;
    let mut qd = d0 * ws[0].1;
    let mut sc = s0 * ws[0].1;
    for &(b, w) in &ws[1..] {
        let (rb, db, sb) = dqs[(b as usize).min(skin_max)]?;
        // Each bone's dual quaternion bakes `s_i` into `t_i = p_i - s_i * R_i * c_i`;
        // blending bones with different scales creates large screw-translation drift
        // on offset joints (e.g. `Tower_40` Reflux's jaw/back crystal), so fall back to LBS.
        if (sb - s0).abs() > s0.max(sb) * 0.005 {
            return None;
        }
        let sign = if r0.dot(rb) < 0.0 { -w } else { w };
        qr += rb * sign;
        qd += db * sign;
        sc += sb * w;
    }
    let len = qr.length();
    if len < 1e-6 {
        return None;
    }
    let inv = 1.0 / len;
    let qr = qr * inv;
    let qd = qd * inv;
    let t_q = (qd * qr.conjugate()) * 2.0;
    let t = Vec3::new(t_q.x, t_q.y, t_q.z);
    let p = qr * (v * sc) + t;
    let nn = (qr * n).normalize_or(Vec3::Z);
    Some((p, nn))
}

/// Exact analytical 2-bone leg IK for 14-channel `NIK_mChameleon` (Matuvu) animations where
/// the 4 grounded feet (`ch[4,7,10,13]`) are unparented world roots: solves exact `(hip -> knee -> ankle)`
/// geometry preserving the animated knee pole plane so ALL 4 lower legs lock onto ALL 4 foot ankle hubs
/// with zero gap on every frame (fixing the rear-foot detachment in `anim=30` and slight drift in `anim=31/32`).
fn solve_matuvu_leg_ik(pose: &Pose, channel_worlds: &mut [Mat4]) {
    if pose.channels.len() != 14 || channel_worlds.len() != 14 {
        return;
    }
    const CHAINS: [(usize, usize, usize); 4] = [(2, 3, 4), (5, 6, 7), (8, 9, 10), (11, 12, 13)];
    for &(u, l, f) in &CHAINS {
        if pose.channels[l].parent != Some(u) || pose.channels[f].parent.is_some() {
            return;
        }
        if !matches!(pose.channels[u].object, Some(5 | 13))
            || !matches!(pose.channels[l].object, Some(4 | 12))
            || !matches!(pose.channels[f].object, Some(3 | 11))
        {
            return;
        }
    }
    for &(u, l, f) in &CHAINS {
        let w_u = channel_worlds[u];
        let w_l = channel_worlds[l];
        let w_f = channel_worlds[f];
        let hip = w_u.w_axis.truncate();
        let orig_knee = w_l.w_axis.truncate();
        let ankle_tgt = w_f.transform_point3(Vec3::new(0.0, 0.010, 0.020));
        let su = w_u.z_axis.truncate().length().max(1e-4);
        let sl = w_l.z_axis.truncate().length().max(1e-4);
        let l1 = 0.261 * su;
        let l2 = 0.234 * sl;
        let to_tgt = ankle_tgt - hip;
        let dist = to_tgt.length();
        if dist < 1e-4 {
            continue;
        }
        let dir = to_tgt / dist;
        let raw_pole = (orig_knee - hip) - dir * (orig_knee - hip).dot(dir);
        let pole = raw_pole.normalize_or(Vec3::Z);
        let d = dist.clamp((l1 - l2).abs() + 0.01, (l1 + l2) * 0.998);
        let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
        let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
        let knee = hip + dir * (l1 * cos_a) + pole * (l1 * sin_a);

        let orig_u_dir = (-w_u.z_axis.truncate()).normalize_or(Vec3::NEG_Z);
        let new_u_dir = (knee - hip).normalize_or(orig_u_dir);
        let rot_u = Mat4::from_quat(glam::Quat::from_rotation_arc(orig_u_dir, new_u_dir));
        let mut u_lin = w_u;
        u_lin.w_axis = glam::Vec4::W;
        let mut new_w_u = rot_u * u_lin;
        new_w_u.w_axis = hip.extend(1.0);
        channel_worlds[u] = new_w_u;

        let orig_l_dir = (-w_l.z_axis.truncate()).normalize_or(Vec3::NEG_Z);
        let new_l_dir = (ankle_tgt - knee).normalize_or(orig_l_dir);
        let rot_l = Mat4::from_quat(glam::Quat::from_rotation_arc(orig_l_dir, new_l_dir));
        let mut l_lin = w_l;
        l_lin.w_axis = glam::Vec4::W;
        let mut new_w_l = rot_l * l_lin;
        new_w_l.w_axis = knee.extend(1.0);
        channel_worlds[l] = new_w_l;
    }
}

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
    vertex_detail: Option<&[f32]>,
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
        let tri_extra = if let Some(vd) = vertex_detail {
            let d0 = vd.get(i0 as usize).copied().unwrap_or(1.0);
            let d1 = vd.get(i1 as usize).copied().unwrap_or(1.0);
            let d2 = vd.get(i2 as usize).copied().unwrap_or(1.0);
            [char_extra[0], (d0 + d1 + d2) * (1.0 / 3.0), char_extra[2], char_extra[3]]
        } else {
            char_extra
        };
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
            extra: tri_extra,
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
    dist: f32,
    sphere: &UnitSphere,
    vertices: &mut Vec<GpuVertex>,
    center: &mut Vec3,
    lo: &mut Vec3,
    hi: &mut Vec3,
) {
    // 3 nested icosphere(1) shells up close (720 verts vs 2,160), 2 mid-range (480 verts),
    // with per-vertex glow precomputed once per unique sphere vertex (42 vs 240 powf calls).
    let shells_all: [(f32, f32, [f32; 3]); 3] = [
        (0.16 * r_base, 0.65, [1.20, 0.96, 0.72]),
        (0.30 * r_base, 1.35, [1.10, 0.28, 0.18]),
        (0.48 * r_base, 2.30, [0.64, 0.08, 0.05]),
    ];
    let count = if dist < 28.0 { 3 } else { 2 };
    let view = (eye - lum_center).normalize_or(Vec3::Z);
    let mut ring_verts: [GpuVertex; 64] = [GpuVertex::from_parts([0.0; 3], [0.0; 4], core_uv, core_uv, [1.0; 2], [0.0; 4], [0.0, 0.0, 1.0]); 64];
    let n_dirs = sphere.dirs.len().min(ring_verts.len());
    for &(radius, power, rgb) in &shells_all[..count] {
        for i in 0..n_dirs {
            let n = sphere.dirs[i];
            let p = lum_center + n * radius;
            let ndv = n.dot(view).max(0.0);
            let glow = if ndv > 0.0 { ndv.powf(power) } else { 0.0 };
            ring_verts[i] = GpuVertex::from_parts(
                p.into(),
                [rgb[0] * glow, rgb[1] * glow, rgb[2] * glow, 1.0],
                core_uv,
                core_uv,
                [1.0; 2],
                [0.0; 4],
                n.into(),
            );
            *lo = lo.min(p);
            *hi = hi.max(p);
        }
        vertices.reserve(sphere.tris.len() * 3);
        let tri_sum = lum_center * (sphere.tris.len() as f32 * 3.0);
        *center += tri_sum;
        for &[a, b, c] in &sphere.tris {
            vertices.push(ring_verts[a as usize]);
            vertices.push(ring_verts[b as usize]);
            vertices.push(ring_verts[c as usize]);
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
            modern_material: None,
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
        queue_tess_part(&part, &posed, &weld_of, &welded, &tess_sn_lit, None, false, 3, [0.0; 4], &mut tess_tris, &mut out_verts, &mut center, &mut count, &mut lo, &mut hi);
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
        let center_pt = Vec3::new(5.0, -3.0, 2.0);
        let eye_above = center_pt + Vec3::new(0.0, 0.0, 6.0);
        let mut verts = Vec::new();
        let mut c = Vec3::ZERO;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        emit_volumetric_lum_shells(center_pt, 0.70, [0.75, 0.25], eye_above, 6.0, &inner, &mut verts, &mut c, &mut lo, &mut hi);
        assert!(!verts.is_empty());
        let size = hi - lo;
        assert!(size.x > 0.6 && size.y > 0.6 && size.z > 0.6, "Lum shells must span all 3 axes, got {size:?}");
        let top_lit = verts.iter().map(|v| v.to_vertex()).any(|v| v.position[2] > center_pt.z + 0.1 && v.color[0] > 0.8);
        assert!(top_lit, "top hemisphere facing overhead camera must glow brightly");
    }

    #[test]
    fn intro_15_airship_cutscene_stays_visible_and_high_lod() {
        use egui_wgpu::wgpu;

        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            return;
        };
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("issue2_intro15_airship_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let shot_out = std::env::var_os("ISSUE2_SHOT_OUT").map(std::path::PathBuf::from);
        let size = if shot_out.is_some() { (1280, 720) } else { (320, 180) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("issue2_intro15_target"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let mut renderer = super::super::Renderer::new(&device, fmt);
        renderer.set_dlss_mode(crate::settings::DlssMode::Off);
        renderer.set_quality(crate::settings::GraphicsQuality::High);

        let level = Level::load(&dir, "intro_15").expect("load intro_15");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("intro_15 geo");
        let modern = ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            TextureLookup {
                source: None,
                images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };
        let chars = Characters::read(&level).expect("intro_15 chars");
        let ai = Arc::new(r3_data::level::ai::Ai::read(&level).expect("intro_15 ai"));
        let sectors = r3_data::level::sector::Sector::read_all(&level.memory, &level.scene).expect("intro_15 sectors");
        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
        data.characters = CharacterSceneData::build(&level, chars.clone(), &mut data, &modern, &mut lookup);
        data.environment = crate::render::environment::Environment::new(&sectors);
        data.world = Some(r3_sim::World::new(&level, ai, &chars));
        let has_rework_dirigible_tex = data
            .textures
            .iter()
            .any(|t| t.path == "procedural/hoodlum_dirigible_albedo.gf");

        let mut scene = crate::render::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_modern(&device, &queue, &mut renderer, true);
        scene.set_updated_models(&device, &queue, &mut renderer, true);
        renderer.cancel_era_transition();

        // Advance past intro_15 opening cutscene cleanly, then trigger the Fairy Council
        // door sequence (`FRG_SwitchSwap_01` -> `cine_intro15_03a` -> `cine_intro15_03b`).
        if let Some(w) = scene.world_mut() {
            for name in ["NIN_ODA_MultiCineTextLcher_I2", "NIN_m_MurfyIntro15_I1"] {
                if let Some(aid) = w.find(name) {
                    w.actors[aid].active = false;
                }
            }
        }
        let mut cam = crate::render::FlyCamera::new(Vec3::new(370.0, 80.0, 10.0), 0.0, 0.0);
        for _ in 0..5 {
            scene.update_characters(&device, &queue, 1.0 / 60.0, &cam, false);
        }
        if let Some(w) = scene.world_mut() {
            w.end_cine("");
            if let Some(ray) = w.main_actor {
                w.actors[ray].set_position(Vec3::new(370.0, 80.0, 8.0));
            }
            if let Some(trig) = w.find("FRG_SwitchSwap_01") {
                w.actors[trig].custom_bits |= 1u64 << 32;
            }
        }

        // Step through `cine_intro15_03b` and verify the airship & crew are visible from
        // the very beginning of the approach (`tick 5`) through close-up (`tick 110`), even
        // while their cutscene `ref_transform` sits 44..82u BEHIND the camera at `(378.1, 87.4, 7.5)`.
        let count_airship_region = |scene: &crate::render::LevelScene| -> (usize, u32, u32) {
            let mut count = 0usize;
            let mut total_tris = 0u32;
            let mut max_draw_tris = 0u32;
            for d in &scene.draws {
                if d.dynamic
                    && d.center.x > 275.0
                    && d.center.x < 318.0
                    && d.center.y > 45.0
                    && d.center.y < 90.0
                    && d.center.z > 10.0
                    && d.center.z < 55.0
                {
                    let tris = (d.vertices.end - d.vertices.start) / 3;
                    count += 1;
                    total_tris += tris;
                    max_draw_tris = max_draw_tris.max(tris);
                }
            }
            (count, total_tris, max_draw_tris)
        };
        let mut early_03b_stats: Option<(usize, u32, u32)> = None;
        let mut reached_03b = false;
        let mut ticks_in_03b = 0usize;
        for _ in 0..1400 {
            if let Some(w) = scene.world() {
                if let Some((eye, tgt, _)) = w.camera_view() {
                    if eye.distance(tgt) > 0.1 {
                        cam = crate::render::FlyCamera::looking_at_with_up(eye, tgt, w.camera_up());
                    }
                }
            }
            scene.update_characters(&device, &queue, 1.0 / 60.0, &cam, false);
            if scene.world().is_some_and(|w| w.cine.is_playing("cine_intro15_03b")) {
                ticks_in_03b += 1;
                if ticks_in_03b == 5 {
                    early_03b_stats = Some(count_airship_region(&scene));
                }
                if ticks_in_03b >= 110 {
                    reached_03b = true;
                    break;
                }
            }
        }
        assert!(reached_03b, "intro_15 must enter cine_intro15_03b after FRG_SwitchSwap_01");
        let (early_draws, early_tris, early_max_tris) = early_03b_stats.expect("early cine_intro15_03b sample");
        assert!(
            early_draws >= 4 && early_max_tris >= 3_200,
            "airship & crew must already be visible at start of cine_intro15_03b (draws={early_draws}, total_tris={early_tris}, max_draw_tris={early_max_tris})"
        );
        if let Some(w) = scene.world() {
            if let Some((eye, tgt, _)) = w.camera_view() {
                cam = crate::render::FlyCamera::looking_at_with_up(eye, tgt, w.camera_up());
            }
        }
        // Final pose & render with the exact live `cine_intro15_03b` camera!
        scene.update_characters(&device, &queue, 0.0, &cam, false);

        let (airship_region_draws, airship_tris, max_single_draw_tris) = count_airship_region(&scene);
        eprintln!(
            "cine_intro15_03b cam=({:.1},{:.1},{:.1}) fwd=({:.2},{:.2},{:.2}) rework_dirigible_tex={} early=({},{},{}) mid=({},{},{})",
            cam.position.x,
            cam.position.y,
            cam.position.z,
            cam.forward().x,
            cam.forward().y,
            cam.forward().z,
            has_rework_dirigible_tex,
            early_draws,
            early_tris,
            early_max_tris,
            airship_region_draws,
            airship_tris,
            max_single_draw_tris,
        );

        let mut u = crate::render::CameraUniform {
            view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
            eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
            time: [2.0, 1.0, 0.0, 0.0],
            fog_color: [0.0; 4],
            fog: [0.0; 4],
            background: [0.12, 0.16, 0.28, 1.0],
            clip: [0.0; 4],
            wind: crate::render::wind::WindUniform::CALM,
            water_boxes: [[0.0; 4]; 4],
            water_zs: [-1.0e9; 4],
            water_mask_rect: [0.0; 4],
        };
        u.set_fog(scene.fog_at(cam.position));
        let wi = crate::render::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
        let mut enc = device.create_command_encoder(&Default::default());
        let pre = renderer.draw(
            &device,
            &queue,
            &mut enc,
            &view,
            size,
            &scene,
            &u,
            &wi,
            crate::render::post::PostOverrides::default(),
        );
        queue.submit(pre.into_iter().chain([enc.finish()]));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        if let Some(p) = shot_out {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            crate::capture::save_png(&device, &queue, &tex, &p).expect("save intro_15 airship shot");
        }

        assert!(
            airship_region_draws >= 4,
            "Hoodlum airship (`NIN_m_Dirigeable_I3`) and its 3 crew Hoodlums must NOT be frustum-culled during cine_intro15_03b (got {} draws, {} tris)",
            airship_region_draws,
            airship_tris,
        );
        assert!(
            max_single_draw_tris >= 3_200,
            "NIN_m_Dirigeable_I3 must render at full close-up reworked LOD (~4,042 tris) during cine_intro15_03b (got max draw {max_single_draw_tris} tris; total {airship_tris})",
        );
    }

    #[test]
    fn dqs_rejects_sheared_non_uniform_and_mismatched_scale_bones() {
        // Reproduces `Tower_40` Reflux's jaw (`bone 22`: 39.5 deg inv-bind * non-uniform scale `[1.97, 1.00, 2.28]`)
        // and back crystal (`bone 24`: 27 deg inv-bind * `[1.25, 1.25, 0.85]`): the composed matrix has
        // nearly equal column lengths (`[1.97, 1.64, 1.87]` and `[1.19, 1.14, 0.97]`) but is strongly sheared!
        let inv_bind_jaw = Mat4::from_rotation_x(39.5f32.to_radians()) * Mat4::from_translation(Vec3::new(-0.8, 34.6, -3.3));
        let world_jaw = Mat4::from_scale(Vec3::new(1.97, 1.00, 2.28));
        let m_jaw = Affine3A::from_mat4(world_jaw * inv_bind_jaw);
        assert!(
            affine_to_dual_quat(m_jaw).is_none(),
            "sheared jaw matrix (rotated inv-bind * non-uniform scale) must reject DQS and fall back to LBS"
        );

        let inv_bind_orb = Mat4::from_rotation_x(27.0f32.to_radians()) * Mat4::from_translation(Vec3::new(-0.7, 12.8, -20.4));
        let world_orb = Mat4::from_scale(Vec3::new(1.25, 1.25, 0.85));
        let m_orb = Affine3A::from_mat4(world_orb * inv_bind_orb);
        assert!(
            affine_to_dual_quat(m_orb).is_none(),
            "sheared back-crystal matrix must reject DQS and fall back to LBS"
        );

        // Two strictly orthonormal uniform-scale bones with DIFFERENT scales (e.g. `1.0` vs `1.66`):
        // each bone individually has a valid DQ, but blending them must return `None` to avoid screw drift.
        let m_head = Affine3A::from_rotation_translation(glam::Quat::from_rotation_x(0.4), Vec3::new(0.0, 28.0, -9.0));
        let m_scaled = Affine3A::from_scale_rotation_translation(
            Vec3::splat(1.66),
            glam::Quat::from_rotation_x(-0.3),
            Vec3::new(0.0, 48.0, -14.0),
        );
        let dqs = [affine_to_dual_quat(m_head), affine_to_dual_quat(m_scaled)];
        assert!(dqs[0].is_some() && dqs[1].is_some());
        assert!(
            skin_vert_dqs(Vec3::new(0.8, -24.7, 22.9), Vec3::Y, &[(0, 0.5), (1, 0.5)], &dqs, 1).is_none(),
            "blending two bones with different uniform scales must reject DQS and fall back to LBS"
        );

        // Genuine rigid uniform-scale joint (matching scales `1.5` and `1.5`) still uses smooth DQS!
        let m_a = Affine3A::from_scale_rotation_translation(Vec3::splat(1.5), glam::Quat::from_rotation_z(0.2), Vec3::new(1.0, 2.0, 3.0));
        let m_b = Affine3A::from_scale_rotation_translation(Vec3::splat(1.5), glam::Quat::from_rotation_z(0.8), Vec3::new(1.2, 2.1, 3.0));
        let dqs_same = [affine_to_dual_quat(m_a), affine_to_dual_quat(m_b)];
        assert!(
            skin_vert_dqs(Vec3::new(0.5, -0.3, 0.2), Vec3::Z, &[(0, 0.6), (1, 0.4)], &dqs_same, 1).is_some(),
            "matching uniform-scale orthonormal bones must keep smooth volume-preserving DQS"
        );
    }
}
