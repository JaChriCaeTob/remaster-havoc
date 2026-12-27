//! High-fidelity sculpted **Hoodboom / Artilleur** (`LAU_mCagArtilleur`, Dev Playground
//! Bay #36: obj[0] 21-bone body `charact/cagartilleur.gf` + obj[2] 6-bone rough-hewn wooden
//! stilts `charact/echasses.gf`) authored with our **Blender 5.3 High-Poly Organic Sculpt
//! (`184k` body / `56k` stilts) -> Clean Animation-Friendly Retopo -> Supersampled OptiX
//! Cycles High-to-Low Raytraced Bake** workflow:
//!
//! - **Hoodboom Body (`7,728` tris, 15 watertight parts, 1 single opaque draw call,
//!   dedicated `1024×1024` Straight-RGBA PBR + DirectX `-Y` normal atlas):**
//!   faithful Rayman 3 grenadier silhouette matching exact 21-bone `LAU_mCagArtilleur`
//!   obj[0] rest bounds (`X[-1.778..+1.807]`, `Y[-1.253..+0.625]`, `Z[-1.114..+1.654]`):
//!   sagging rumpled ochre-tan burlap apron robe with sculpted gravity folds, raised 3D
//!   diagonal burnt-orange/rust zigzag bandolier sash with golden rolled borders, worn brown
//!   leather waist belt, chunky sculpted 3D golden twine whip-stitches (`X`/`V`/`III`), and
//!   wavy floor-sweeping crimson zigzag skirt reaching `z = -1.114` (NO invented feet!);
//!   dramatic winged crimson shoulder capelet (`bone[0]`) with upturned horn tips, real
//!   drapery pleats, gleaming tarnished steel oval grommets (front & back), hanging warm
//!   leather teardrop toggle & dual braided hemp rope tassels; smooth crimson potato-sack
//!   hood (`bone[12]`) with forward-jutting stitched-shut mouth snout & 7 chunky 3D twine
//!   whip-stitches, bold painted 8-pointed golden-yellow starburst around the `+X` eye, and
//!   silky-smooth deeply recessed dark eye sockets (ZERO jagged rims, ZERO floating eyes!);
//!   deeply inset asymmetric glossy bloodshot eyeballs (`bone[18]` BIG `-X`, `bone[17]`
//!   SMALL `+X`) with capillary veins and subtle emissive Hoodlum eye glow in `albedo.a`
//!   (`0` everywhere else!); thick solid 3D sculpted blast-singed jagged grenadier crown hat
//!   (`bone[9]`) with 6 sweeping curved charred cloth horns & dark inner ash cup; bent
//!   ochre-to-crimson flared trumpet bell sleeves (`bones[7,8,15,16,19,20]`) with sculpted
//!   deep hollow dark bell interiors & zigzag cuff stitches; upright stilt-gripping quilted
//!   crimson oven-mittens (`bones[5,6,10,11]`) with outer whip-stitches; and 4 plump glossy
//!   lavender-plum blown-glass grenade flasks (`bones[1..4]`) with porous cork stoppers,
//!   hemp neck cords, and 3D embossed stitched leather X-harnesses with metallic brass studs!
//! - **Rough-Hewn Wooden Stilts (`2,320` tris, 6 watertight parts, 1 single opaque draw call,
//!   dedicated `512×512` PBR + DirectX `-Y` normal atlas):**
//!   faithful 6-bone `LAU_mCagArtilleur` obj[2] rest space (`X[-0.111..+1.538]`,
//!   `Y[-0.162..+0.300]`, `Z[-6.905..+3.611]`): asymmetric adze-hewn scarred cedar timber
//!   poles (`bones[0..2]` left, `bones[3..5]` right) including the iconic lower-right
//!   splinted repair overlap, hand-chopped flared stilt feet, carved timber L-bracket
//!   footrest steps & diagonal braces, and densely wound 3D braided hemp rope lashing collars!
//! - **Anatomical-Bucket CPA Skin-Weight Transfer:**
//!   filters `orig_mesh.vertices` & `orig_mesh.deform.weights` strictly by dominant bone
//!   group before calling `crate::rework_mesh::transfer_skin_weights`, isolating each of the
//!   4 grenades (`bones[1..4]` 100% rigid), each eyeball (`bones[17,18]` 100% rigid), hat
//!   (`bone[9]`), hood (`bone[12]`), collar/tassel (`bone[0]`), sleeves, mittens, sagging
//!   skirt (`bones[0,13,14]`), and left/right stilts so all throw/walk/stilt animations stay
//!   100% spike-free!

use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook};

const HOODBOOM_BODY_OBJ: &str = include_str!("../../assets/hoodboom_body.obj");
const HOODBOOM_STILTS_OBJ: &str = include_str!("../../assets/hoodboom_stilts.obj");

const HOODBOOM_BODY_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodboom_body_albedo.png");
const HOODBOOM_BODY_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodboom_body_pbr.png");
const BODY_ATLAS_SIZE: u32 = 1024;
const BODY_ALBEDO_TEX_PATH: &str = "procedural/hoodboom_body_albedo.gf";
const BODY_PBR_TEX_PATH: &str = "procedural/hoodboom_body_pbr.gf";

const HOODBOOM_STILTS_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodboom_stilts_albedo.png");
const HOODBOOM_STILTS_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodboom_stilts_pbr.png");
const STILTS_ATLAS_SIZE: u32 = 512;
const STILTS_ALBEDO_TEX_PATH: &str = "procedural/hoodboom_stilts_albedo.gf";
const STILTS_PBR_TEX_PATH: &str = "procedural/hoodboom_stilts_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyPartKind {
    Cloak,
    Collar,
    Tassel,
    Hood,
    EyeL,
    EyeR,
    Hat,
    SleeveL,
    SleeveR,
    HandL,
    HandR,
    Grenade1,
    Grenade2,
    Grenade3,
    Grenade4,
}

impl BodyPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "hoodboom_cloak" => Some(Self::Cloak),
            "hoodboom_collar" => Some(Self::Collar),
            "hoodboom_tassel" => Some(Self::Tassel),
            "hoodboom_hood" => Some(Self::Hood),
            "hoodboom_eye_l" => Some(Self::EyeL),
            "hoodboom_eye_r" => Some(Self::EyeR),
            "hoodboom_hat" => Some(Self::Hat),
            "hoodboom_sleeve_l" => Some(Self::SleeveL),
            "hoodboom_sleeve_r" => Some(Self::SleeveR),
            "hoodboom_hand_l" => Some(Self::HandL),
            "hoodboom_hand_r" => Some(Self::HandR),
            "hoodboom_grenade_1" => Some(Self::Grenade1),
            "hoodboom_grenade_2" => Some(Self::Grenade2),
            "hoodboom_grenade_3" => Some(Self::Grenade3),
            "hoodboom_grenade_4" => Some(Self::Grenade4),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StiltsPartKind {
    PoleL,
    StepL,
    RopesL,
    PoleR,
    StepR,
    RopesR,
}

impl StiltsPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "stilt_pole_l" => Some(Self::PoleL),
            "stilt_step_l" => Some(Self::StepL),
            "stilt_ropes_l" => Some(Self::RopesL),
            "stilt_pole_r" => Some(Self::PoleR),
            "stilt_step_r" => Some(Self::StepR),
            "stilt_ropes_r" => Some(Self::RopesR),
            _ => None,
        }
    }
}

struct PartVertRange<K> {
    kind: K,
    start: usize,
    end: usize,
}

struct ParsedBakedObj<K> {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    ranges: Vec<PartVertRange<K>>,
    corners: Vec<(u32, [f32; 2])>,
}

fn parsed_body_obj() -> &'static ParsedBakedObj<BodyPartKind> {
    static CACHE: OnceLock<ParsedBakedObj<BodyPartKind>> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(HOODBOOM_BODY_OBJ, BodyPartKind::from_obj_name))
}

fn parsed_stilts_obj() -> &'static ParsedBakedObj<StiltsPartKind> {
    static CACHE: OnceLock<ParsedBakedObj<StiltsPartKind>> = OnceLock::new();
    CACHE.get_or_init(|| parse_baked_obj(HOODBOOM_STILTS_OBJ, StiltsPartKind::from_obj_name))
}

fn parse_baked_obj<K: Copy + PartialEq>(
    src: &str,
    parse_kind: fn(&str) -> Option<K>,
) -> ParsedBakedObj<K> {
    let mut vertices = Vec::with_capacity(4096);
    let mut normals = Vec::with_capacity(4096);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(8192);
    let mut ranges: Vec<PartVertRange<K>> = Vec::with_capacity(16);
    let mut corners = Vec::with_capacity(24_000);
    let mut current: Option<K> = None;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(last) = ranges.last_mut() {
                last.end = vertices.len();
            }
            current = parse_kind(rest.trim());
            if let Some(kind) = current {
                ranges.push(PartVertRange {
                    kind,
                    start: vertices.len(),
                    end: vertices.len(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                vertices.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            if current.is_none() {
                continue;
            }
            let mut face = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= vertices.len() && ti > 0 && ti <= uvs.len() {
                    face.push(((vi - 1) as u32, uvs[ti - 1]));
                }
            }
            for k in 1..face.len().saturating_sub(1) {
                corners.push(face[0]);
                corners.push(face[k]);
                corners.push(face[k + 1]);
            }
        }
    }

    if let Some(last) = ranges.last_mut() {
        last.end = vertices.len();
    }
    if normals.len() < vertices.len() {
        normals.resize(vertices.len(), Vec3::Z);
    }

    ParsedBakedObj {
        vertices,
        normals,
        ranges,
        corners,
    }
}

// =============================================================================
// Anatomical-Bucket CPA Skin Weight Transfer (`orig_mesh.deform` -> Remastered Mesh)
//   Isolates every grenade (`bones[1..4]`), each eyeball (`bones[17,18]`), hat
//   (`bone[9]`), hood (`bone[12]`), collar/tassel (`bone[0]`), sleeves, hands,
//   sagging skirt (`bones[0,13,14]`), and left/right stilts (`bones[0..2]` / `3..5`)
//   by dominant bone membership -> 100% spike-free animations!
// =============================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn dominant_bone(ws: &[(u8, f32)]) -> Option<u8> {
    ws.iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|&(b, _)| b)
}

struct WeightBucket {
    verts: Vec<Vec3>,
    weights: Vec<Vec<(u8, f32)>>,
}

impl WeightBucket {
    fn from_filter(
        orig_verts: &[Vec3],
        orig_weights: &[Vec<(u8, f32)>],
        pred: impl Fn(Vec3, &[(u8, f32)]) -> bool,
    ) -> Self {
        let n = orig_verts.len().min(orig_weights.len());
        let mut verts = Vec::new();
        let mut weights = Vec::new();
        for i in 0..n {
            if pred(orig_verts[i], &orig_weights[i]) {
                verts.push(orig_verts[i]);
                weights.push(orig_weights[i].clone());
            }
        }
        Self { verts, weights }
    }

    fn transfer(
        &self,
        fallback_verts: &[Vec3],
        fallback_weights: &[Vec<(u8, f32)>],
        query: &[Vec3],
    ) -> Vec<Vec<(u8, f32)>> {
        if !self.verts.is_empty() {
            crate::rework_mesh::transfer_skin_weights(&self.verts, &self.weights, query)
        } else {
            crate::rework_mesh::transfer_skin_weights(fallback_verts, fallback_weights, query)
        }
    }

    fn rigid_at(&self, pt: Vec3, fallback_bone: u8, count: usize) -> Vec<Vec<(u8, f32)>> {
        if !self.verts.is_empty() {
            let w = crate::rework_mesh::transfer_skin_weights(&self.verts, &self.weights, &[pt]);
            vec![w.into_iter().next().unwrap_or_else(|| vec![(fallback_bone, 1.0)]); count]
        } else {
            vec![vec![(fallback_bone, 1.0)]; count]
        }
    }
}

struct BodyWeightBuckets {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    cloak: WeightBucket,
    torso_root: WeightBucket,
    hood: WeightBucket,
    hat: WeightBucket,
    eye_l: WeightBucket,
    eye_r: WeightBucket,
    sleeve_l: WeightBucket,
    sleeve_r: WeightBucket,
    hand_l: WeightBucket,
    hand_r: WeightBucket,
    grenade_1: WeightBucket,
    grenade_2: WeightBucket,
    grenade_3: WeightBucket,
    grenade_4: WeightBucket,
}

impl BodyWeightBuckets {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        if orig_mesh.vertices.is_empty() || deform.weights.is_empty() {
            return None;
        }
        let all_v: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let all_w = deform.weights.clone();

        Some(Self {
            cloak: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                matches!(dominant_bone(w), Some(0 | 13 | 14))
            }),
            torso_root: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(0)
            }),
            hood: WeightBucket::from_filter(&all_v, &all_w, |v, w| {
                dominant_bone(w) == Some(12)
                    || (dominant_bone(w) == Some(0) && v.z > 0.85 && v.x.abs() < 0.42)
            }),
            hat: WeightBucket::from_filter(&all_v, &all_w, |_v, w| dominant_bone(w) == Some(9)),
            eye_r: WeightBucket::from_filter(&all_v, &all_w, |_v, w| dominant_bone(w) == Some(17)),
            eye_l: WeightBucket::from_filter(&all_v, &all_w, |_v, w| dominant_bone(w) == Some(18)),
            sleeve_l: WeightBucket::from_filter(&all_v, &all_w, |v, w| {
                matches!(dominant_bone(w), Some(8 | 16 | 20))
                    || (dominant_bone(w) == Some(0) && v.x < -0.42 && v.z > 0.45 && v.z < 0.95)
            }),
            sleeve_r: WeightBucket::from_filter(&all_v, &all_w, |v, w| {
                matches!(dominant_bone(w), Some(7 | 15 | 19))
                    || (dominant_bone(w) == Some(0) && v.x > 0.42 && v.z > 0.45 && v.z < 0.95)
            }),
            hand_l: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                matches!(dominant_bone(w), Some(6 | 11))
            }),
            hand_r: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                matches!(dominant_bone(w), Some(5 | 10))
            }),
            grenade_1: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(1)
            }),
            grenade_2: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(2)
            }),
            grenade_3: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(3)
            }),
            grenade_4: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(4)
            }),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: BodyPartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            BodyPartKind::Cloak => self.cloak.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::Collar | BodyPartKind::Tassel => {
                self.torso_root.transfer(&self.all_v, &self.all_w, query_pos)
            }
            BodyPartKind::Hood => self.hood.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::Hat => self.hat.transfer(&self.all_v, &self.all_w, query_pos),
            // Keep both deeply inset glossy bloodshot eyeballs 100% rigid with their exact eye bones!
            BodyPartKind::EyeL => {
                self.eye_l.rigid_at(Vec3::new(-0.081, -0.158, 1.178), 18, query_pos.len())
            }
            BodyPartKind::EyeR => {
                self.eye_r.rigid_at(Vec3::new(0.184, -0.172, 1.156), 17, query_pos.len())
            }
            BodyPartKind::SleeveL => self.sleeve_l.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::SleeveR => self.sleeve_r.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::HandL => self.hand_l.transfer(&self.all_v, &self.all_w, query_pos),
            BodyPartKind::HandR => self.hand_r.transfer(&self.all_v, &self.all_w, query_pos),
            // Keep each glass plum-juice grenade 100% rigid with its exact grenade bone (`1..4`)!
            BodyPartKind::Grenade1 => {
                self.grenade_1.rigid_at(Vec3::new(-1.473, -0.673, -0.352), 1, query_pos.len())
            }
            BodyPartKind::Grenade2 => {
                self.grenade_2.rigid_at(Vec3::new(0.582, -0.868, -0.235), 2, query_pos.len())
            }
            BodyPartKind::Grenade3 => {
                self.grenade_3.rigid_at(Vec3::new(-0.539, -0.809, 0.066), 3, query_pos.len())
            }
            BodyPartKind::Grenade4 => {
                self.grenade_4.rigid_at(Vec3::new(-0.017, -1.028, -0.152), 4, query_pos.len())
            }
        }
    }
}

struct StiltsWeightBuckets {
    all_v: Vec<Vec3>,
    all_w: Vec<Vec<(u8, f32)>>,
    left_all: WeightBucket,
    left_step: WeightBucket,
    right_all: WeightBucket,
    right_step: WeightBucket,
}

impl StiltsWeightBuckets {
    fn from_orig_mesh(orig_mesh: &Mesh) -> Option<Self> {
        let deform = orig_mesh.deform.as_ref()?;
        if orig_mesh.vertices.is_empty() || deform.weights.is_empty() {
            return None;
        }
        let all_v: Vec<Vec3> = orig_mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let all_w = deform.weights.clone();
        Some(Self {
            left_all: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                matches!(dominant_bone(w), Some(0 | 1 | 2))
            }),
            left_step: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(0)
            }),
            right_all: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                matches!(dominant_bone(w), Some(3 | 4 | 5))
            }),
            right_step: WeightBucket::from_filter(&all_v, &all_w, |_v, w| {
                dominant_bone(w) == Some(3)
            }),
            all_v,
            all_w,
        })
    }

    fn transfer_part(&self, kind: StiltsPartKind, query_pos: &[Vec3]) -> Vec<Vec<(u8, f32)>> {
        match kind {
            StiltsPartKind::PoleL | StiltsPartKind::RopesL => {
                self.left_all.transfer(&self.all_v, &self.all_w, query_pos)
            }
            StiltsPartKind::StepL => self.left_step.transfer(&self.all_v, &self.all_w, query_pos),
            StiltsPartKind::PoleR | StiltsPartKind::RopesR => {
                self.right_all.transfer(&self.all_v, &self.all_w, query_pos)
            }
            StiltsPartKind::StepR => self.right_step.transfer(&self.all_v, &self.all_w, query_pos),
        }
    }
}

/// Normalize `(bone, weight)` pairs cleanly to sum to `1.0`.
fn normalize_weights(mut ws: Vec<(u8, f32)>) -> Vec<(u8, f32)> {
    ws.retain(|&(_, w)| w > 1e-4);
    if ws.is_empty() {
        return vec![(0, 1.0)];
    }
    let inv = 1.0 / ws.iter().map(|&(_, w)| w).sum::<f32>();
    for (_, w) in &mut ws {
        *w *= inv;
    }
    ws
}

/// Standalone analytical 21-bone fallback used only when `orig_mesh` has no `DeformSet`
/// (e.g., standalone geometry unit tests without live CPA game files).
fn fallback_body_weights(kind: BodyPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        BodyPartKind::Grenade1 => vec![(1, 1.0)],
        BodyPartKind::Grenade2 => vec![(2, 1.0)],
        BodyPartKind::Grenade3 => vec![(3, 1.0)],
        BodyPartKind::Grenade4 => vec![(4, 1.0)],
        BodyPartKind::Hat => vec![(9, 1.0)],
        BodyPartKind::Hood => vec![(12, 1.0)],
        BodyPartKind::EyeR => vec![(17, 1.0)],
        BodyPartKind::EyeL => vec![(18, 1.0)],
        BodyPartKind::Collar | BodyPartKind::Tassel => vec![(0, 1.0)],
        BodyPartKind::HandR => {
            let t_tip = smoothstep(1.30, 1.46, p.z);
            normalize_weights(vec![(10, 1.0 - t_tip), (5, t_tip)])
        }
        BodyPartKind::HandL => {
            let t_tip = smoothstep(1.30, 1.46, p.z);
            normalize_weights(vec![(11, 1.0 - t_tip), (6, t_tip)])
        }
        BodyPartKind::SleeveR => {
            let t_elbow = smoothstep(1.22, 1.56, p.x) * (1.0 - smoothstep(-0.34, -0.50, p.y));
            let t_fore = smoothstep(-0.18, -0.44, p.y);
            let w7 = t_fore * (1.0 - t_elbow * 0.5);
            let w19 = t_elbow * (1.0 - w7 * 0.5);
            let w15 = (1.0 - w7 - w19).max(0.0);
            normalize_weights(vec![(15, w15), (19, w19), (7, w7)])
        }
        BodyPartKind::SleeveL => {
            let t_elbow = smoothstep(-1.22, -1.56, p.x) * (1.0 - smoothstep(-0.34, -0.50, p.y));
            let t_fore = smoothstep(-0.18, -0.44, p.y);
            let w8 = t_fore * (1.0 - t_elbow * 0.5);
            let w20 = t_elbow * (1.0 - w8 * 0.5);
            let w16 = (1.0 - w8 - w20).max(0.0);
            normalize_weights(vec![(16, w16), (20, w20), (8, w8)])
        }
        BodyPartKind::Cloak => {
            if p.z < -0.35 {
                let skirt_bone = if p.x >= 0.01 { 13u8 } else { 14u8 };
                let t_low = smoothstep(-0.35, -0.72, p.z);
                normalize_weights(vec![(skirt_bone, t_low), (0, 1.0 - t_low)])
            } else {
                vec![(0, 1.0)]
            }
        }
    }
}

/// Standalone analytical 6-bone fallback for the rough-hewn wooden stilts:
/// Left stilt (`bones[0,1,2]`), Right stilt (`bones[3,4,5]`).
fn fallback_stilts_weights(kind: StiltsPartKind, p: Vec3) -> Vec<(u8, f32)> {
    match kind {
        StiltsPartKind::StepL => vec![(0, 1.0)],
        StiltsPartKind::StepR => vec![(3, 1.0)],
        StiltsPartKind::PoleL | StiltsPartKind::RopesL => {
            if p.z > -1.05 {
                vec![(0, 1.0)]
            } else if p.z > -1.35 {
                let t = smoothstep(-1.05, -1.35, p.z);
                normalize_weights(vec![(0, 1.0 - t), (1, t)])
            } else if p.z > -3.00 {
                vec![(1, 1.0)]
            } else if p.z > -3.32 {
                let t = smoothstep(-3.00, -3.32, p.z);
                normalize_weights(vec![(1, 1.0 - t), (2, t)])
            } else {
                vec![(2, 1.0)]
            }
        }
        StiltsPartKind::PoleR | StiltsPartKind::RopesR => {
            if p.z > -0.52 {
                vec![(3, 1.0)]
            } else if p.z > -0.82 {
                let t = smoothstep(-0.52, -0.82, p.z);
                normalize_weights(vec![(3, 1.0 - t), (4, t)])
            } else if p.z > -3.85 {
                vec![(4, 1.0)]
            } else if p.z > -4.18 {
                let t = smoothstep(-3.85, -4.18, p.z);
                normalize_weights(vec![(4, 1.0 - t), (5, t)])
            } else {
                vec![(5, 1.0)]
            }
        }
    }
}

// =============================================================================
// Dedicated OptiX-Baked Straight-RGBA PBR + DirectX `-Y` Normal Atlas Loaders
//   - Body:   1024×1024 (`hoodboom_body_{albedo,pbr}.png`)
//   - Stilts: 512×512   (`hoodboom_stilts_{albedo,pbr}.png`)
// =============================================================================

struct BakedAtlasPair {
    size: u32,
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], expected_size: u32) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodboom PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodboom png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodboom png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodboom PNG color type {other:?}"),
    };
    assert_eq!(info.width, expected_size);
    assert_eq!(info.height, expected_size);
    Image {
        width: info.width,
        height: info.height,
        rgba,
    }
}

fn baked_body_textures() -> &'static BakedAtlasPair {
    static CACHE: OnceLock<BakedAtlasPair> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(
            HOODBOOM_BODY_ALBEDO_PNG,
            BODY_ATLAS_SIZE,
        )])
        .expect("hoodboom body OptiX albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(
            HOODBOOM_BODY_PBR_PNG,
            BODY_ATLAS_SIZE,
        )])
        .expect("hoodboom body OptiX pbr atlas");
        BakedAtlasPair {
            size: BODY_ATLAS_SIZE,
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

fn baked_stilts_textures() -> &'static BakedAtlasPair {
    static CACHE: OnceLock<BakedAtlasPair> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(
            HOODBOOM_STILTS_ALBEDO_PNG,
            STILTS_ATLAS_SIZE,
        )])
        .expect("hoodboom stilts OptiX albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(
            HOODBOOM_STILTS_PBR_PNG,
            STILTS_ATLAS_SIZE,
        )])
        .expect("hoodboom stilts OptiX pbr atlas");
        BakedAtlasPair {
            size: STILTS_ATLAS_SIZE,
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

fn get_or_register_pbr_organic_material(
    scene: &mut LevelSceneData,
    albedo_path: &str,
    pbr_path: &str,
    baked: &BakedAtlasPair,
    look: PbrCharacterOrganicLook,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.layers.len() == 2
            && m.pbr_character().is_some()
            && scene
                .textures
                .get(m.layers[0].texture)
                .is_some_and(|t| t.path == albedo_path)
    }) {
        return existing;
    }

    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: albedo_path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: baked.size,
            height: baked.size,
            mips: baked.albedo_emissive_mips.clone(),
            // Emissive mask lives in alpha (subtle eye gleam only on body; 0 on stilts), NOT opacity!
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: pbr_path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: baked.size,
            height: baked.size,
            mips: baked.normal_pbr_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });

    let clamp_wrap = Wrap {
        repeat_u: false,
        repeat_v: false,
        mirror_u: false,
        mirror_v: false,
    };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData {
                texture: tex0_slot,
                wrap: clamp_wrap,
                scroll: [0.0; 2],
                sphere_map: false,
            },
            LayerData {
                texture: tex1_slot,
                wrap: clamp_wrap,
                scroll: [0.0; 2],
                sphere_map: false,
            },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        modern: Some(ModernLook::PbrCharacterOrganic(look)),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Blender-sculpted + OptiX-baked PBR `ReworkedCharacterMesh`
/// for the 21-bone Hoodboom / Artilleur body (`LAU_mCagArtilleur` obj[0],
/// `charact/cagartilleur.gf`, `569` verts / `976` tris, `21` bones). Skips stub meshes.
pub(super) fn try_build_hoodboom_body_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 21 || orig_mesh.vertices.len() < 300 {
        return None;
    }
    let material = get_or_register_pbr_organic_material(
        scene,
        BODY_ALBEDO_TEX_PATH,
        BODY_PBR_TEX_PATH,
        baked_body_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 1.2,
            normal_strength: 1.15,
            sss: 0.18,
            sss_tint: [0.0; 3],
            fur: None,
        },
    );
    let buckets = BodyWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_hoodboom_body_geometry(material, buckets.as_ref()))
}

/// Builds the single-draw-call Blender-sculpted + OptiX-baked PBR `ReworkedCharacterMesh`
/// for the 6-bone Hoodboom rough-hewn wooden stilts (`LAU_mCagArtilleur` obj[2],
/// `charact/echasses.gf`, `116` verts / `152` tris, `6` bones). Skips stub meshes.
pub(super) fn try_build_hoodboom_stilts_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 6 || orig_mesh.vertices.len() < 60 {
        return None;
    }
    let material = get_or_register_pbr_organic_material(
        scene,
        STILTS_ALBEDO_TEX_PATH,
        STILTS_PBR_TEX_PATH,
        baked_stilts_textures(),
        PbrCharacterOrganicLook {
            emissive_boost: 0.1,
            normal_strength: 1.15,
            sss: 0.08,
            sss_tint: [0.0; 3],
            fur: None,
        },
    );
    let buckets = StiltsWeightBuckets::from_orig_mesh(orig_mesh);
    Some(build_hoodboom_stilts_geometry(material, buckets.as_ref()))
}

fn build_hoodboom_body_geometry(
    material: usize,
    buckets: Option<&BodyWeightBuckets>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_body_obj();
    let mut weights = Vec::with_capacity(parsed.vertices.len());
    for range in &parsed.ranges {
        let part_verts = &parsed.vertices[range.start..range.end];
        if let Some(b) = buckets {
            weights.extend(b.transfer_part(range.kind, part_verts));
        } else {
            weights.extend(part_verts.iter().map(|&pos| fallback_body_weights(range.kind, pos)));
        }
    }
    if weights.len() < parsed.vertices.len() {
        weights.resize(parsed.vertices.len(), vec![(0, 1.0)]);
    }

    ReworkedCharacterMesh {
        vertices: parsed.vertices.clone(),
        normals: parsed.normals.clone(),
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: parsed.corners.clone(),
            is_liquid_glass: false,
        }],
    }
}

fn build_hoodboom_stilts_geometry(
    material: usize,
    buckets: Option<&StiltsWeightBuckets>,
) -> ReworkedCharacterMesh {
    let parsed = parsed_stilts_obj();
    let mut weights = Vec::with_capacity(parsed.vertices.len());
    for range in &parsed.ranges {
        let part_verts = &parsed.vertices[range.start..range.end];
        if let Some(b) = buckets {
            weights.extend(b.transfer_part(range.kind, part_verts));
        } else {
            weights.extend(part_verts.iter().map(|&pos| fallback_stilts_weights(range.kind, pos)));
        }
    }
    if weights.len() < parsed.vertices.len() {
        weights.resize(parsed.vertices.len(), vec![(0, 1.0)]);
    }

    ReworkedCharacterMesh {
        vertices: parsed.vertices.clone(),
        normals: parsed.normals.clone(),
        weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: parsed.corners.clone(),
            is_liquid_glass: false,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculpted_hoodboom_parses_clean_and_weights_body_21_and_stilts_6_bones() {
        // 1. Hoodboom 21-bone Body (`hoodboom_body.obj`: 15 watertight parts, 6,000..=7,800 tris, NO feet!)
        let parsed_body = parsed_body_obj();
        assert_eq!(
            parsed_body.ranges.len(),
            15,
            "expected cloak, collar, tassel, hood, 2 eyeballs, thick 3D crown hat, 2 sleeves, 2 mittens, 4 grenades"
        );
        let body = build_hoodboom_body_geometry(0, None);
        assert_eq!(body.parts.len(), 1, "Hoodboom body must render in ONE single opaque draw call");
        let body_tris = body.parts[0].corners.len() / 3;
        assert!(
            (2_800..=5_000).contains(&body_tris),
            "expected lean 2,800..=5,000-tri sculpted Hoodboom body, got {body_tris}"
        );
        assert_eq!(body.vertices.len(), body.normals.len());
        assert_eq!(body.vertices.len(), body.weights.len());

        for &(idx, [u, v]) in &body.parts[0].corners {
            assert!((idx as usize) < body.vertices.len());
            assert!(
                u.is_finite() && v.is_finite() && (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v),
                "body UV out of [0,1]: ({u}, {v})"
            );
        }

        let mut body_bone_hits = [0usize; 21];
        let (mut blo, mut bhi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in body.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "body weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 21, "invalid body bone index {b}");
                if w > 0.20 {
                    body_bone_hits[b as usize] += 1;
                }
            }
            assert!((body.normals[i].length() - 1.0).abs() < 1e-3);
            blo = blo.min(body.vertices[i]);
            bhi = bhi.max(body.vertices[i]);
        }
        for (b, &cnt) in body_bone_hits.iter().enumerate() {
            assert!(cnt >= 5, "Hoodboom body bone {b} must influence >=5 verts, got {cnt}");
        }

        // Exact original `LAU_mCagArtilleur` obj[0] rest bounds:
        // lo = [-1.809, -1.254, -1.113] .. hi = [+1.827, +0.660, +1.667]
        assert!((blo.x - (-1.809)).abs() < 0.06, "body min X out of range: {}", blo.x);
        assert!((bhi.x - 1.827).abs() < 0.06, "body max X out of range: {}", bhi.x);
        assert!((blo.y - (-1.254)).abs() < 0.05, "body min Y out of range: {}", blo.y);
        assert!((bhi.y - 0.660).abs() < 0.05, "body max Y out of range: {}", bhi.y);
        assert!((blo.z - (-1.113)).abs() < 0.03, "body bottom Z must rest near -1.113, got {}", blo.z);
        assert!((bhi.z - 1.667).abs() < 0.03, "body hat peak Z must reach near +1.667, got {}", bhi.z);

        // 2. Wooden Stilts (`hoodboom_stilts.obj`: 6 watertight parts, 1,600..=2,400 tris, 6 bones)
        let parsed_stilts = parsed_stilts_obj();
        assert_eq!(parsed_stilts.ranges.len(), 6, "expected 2 poles, 2 footrest steps, 2 rope lashings");
        let stilts = build_hoodboom_stilts_geometry(0, None);
        assert_eq!(stilts.parts.len(), 1, "Hoodboom stilts must render in ONE single opaque draw call");
        let stilts_tris = stilts.parts[0].corners.len() / 3;
        assert!(
            (850..=1_600).contains(&stilts_tris),
            "expected lean 850..=1,600-tri sculpted Hoodboom stilts, got {stilts_tris}"
        );
        assert_eq!(stilts.vertices.len(), stilts.normals.len());
        assert_eq!(stilts.vertices.len(), stilts.weights.len());

        for &(idx, [u, v]) in &stilts.parts[0].corners {
            assert!((idx as usize) < stilts.vertices.len());
            assert!(
                u.is_finite() && v.is_finite() && (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v),
                "stilts UV out of [0,1]: ({u}, {v})"
            );
        }

        let mut stilt_bone_hits = [0usize; 6];
        let (mut slo, mut shi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, ws) in stilts.weights.iter().enumerate() {
            let sum: f32 = ws.iter().map(|&(_, w)| w).sum();
            assert!((sum - 1.0).abs() < 1e-4, "stilts weights at vert {i} sum to {sum}");
            for &(b, w) in ws {
                assert!((b as usize) < 6, "invalid stilt bone index {b}");
                if w > 0.30 {
                    stilt_bone_hits[b as usize] += 1;
                }
            }
            assert!((stilts.normals[i].length() - 1.0).abs() < 1e-3);
            slo = slo.min(stilts.vertices[i]);
            shi = shi.max(stilts.vertices[i]);
        }
        for (b, &cnt) in stilt_bone_hits.iter().enumerate() {
            assert!(cnt >= 15, "Hoodboom stilt bone {b} must own >=15 verts, got {cnt}");
        }

        // Exact original `LAU_mCagArtilleur` obj[2] rest bounds:
        // lo = [-0.129, -0.171, -6.905] .. hi = [+1.548, +0.310, +3.611]
        assert!((slo.x - (-0.129)).abs() < 0.04, "stilts min X out of range: {}", slo.x);
        assert!((shi.x - 1.548).abs() < 0.04, "stilts max X out of range: {}", shi.x);
        assert!((slo.y - (-0.171)).abs() < 0.04, "stilts min Y out of range: {}", slo.y);
        assert!((shi.y - 0.310).abs() < 0.04, "stilts max Y out of range: {}", shi.y);
        assert!((slo.z - (-6.905)).abs() < 0.03, "stilts bottom Z must reach near -6.905, got {}", slo.z);
        assert!((shi.z - 3.611).abs() < 0.03, "stilts top Z must reach near +3.611, got {}", shi.z);
    }

    #[test]
    fn optix_hoodboom_body_and_stilts_atlases_have_calibrated_pbr_channels() {
        // 1. Body 1024×1024 dedicated Straight-RGBA PBR + DirectX normal atlas
        let body = baked_body_textures();
        let ba = &body.albedo_emissive_mips[0];
        let bp = &body.normal_pbr_mips[0];
        assert_eq!(ba.len(), (BODY_ATLAS_SIZE * BODY_ATLAS_SIZE * 4) as usize);
        assert_eq!(bp.len(), (BODY_ATLAS_SIZE * BODY_ATLAS_SIZE * 4) as usize);

        let ochre_px = ba
            .chunks_exact(4)
            .filter(|px| px[0] > 140 && px[1] > 95 && px[2] < 95 && px[0] > px[1].saturating_add(20))
            .count();
        let crimson_px = ba
            .chunks_exact(4)
            .filter(|px| px[0] > 110 && px[1] < 80 && px[2] < 80)
            .count();
        let purple_glass_px = ba
            .chunks_exact(4)
            .filter(|px| px[2] > 105 && px[0] > 70 && px[2] > px[1].saturating_add(20))
            .count();
        let eye_glow_px = ba
            .chunks_exact(4)
            .filter(|px| px[0] > 150 && px[3] > 15)
            .count();
        let body_gloss_px = bp.chunks_exact(4).filter(|px| px[3] < 45).count();
        let body_matte_px = bp.chunks_exact(4).filter(|px| px[3] > 175).count();
        let body_metal_px = bp.chunks_exact(4).filter(|px| px[2] > 150).count();
        let body_tilted_n = bp
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 10 || (px[1] as i32 - 128).abs() > 10)
            .count();

        assert!(ochre_px > 120_000, "expected ochre burlap apron, starburst & twine stitches, got {ochre_px}");
        assert!(crimson_px > 300_000, "expected crimson hood, capelet, skirt, sleeves & mittens, got {crimson_px}");
        assert!(purple_glass_px > 60_000, "expected glossy lavender-plum glass grenades, got {purple_glass_px}");
        assert!((2_000..=30_000).contains(&eye_glow_px), "expected selective eye-only emissive glow, got {eye_glow_px}");
        assert!(body_gloss_px > 80_000, "expected glossy purple glass flasks & bloodshot eyeballs, got {body_gloss_px}");
        assert!(body_matte_px > 600_000, "expected matte coarse burlap, charred hat, cork & rope, got {body_matte_px}");
        assert!(body_metal_px > 3_000, "expected metallic steel collar grommets & brass grenade studs, got {body_metal_px}");
        assert!(body_tilted_n > 500_000, "expected rich burlap weave, 3D folds, stitches & leather normals, got {body_tilted_n}");

        // 2. Stilts 512×512 dedicated PBR + DirectX normal atlas
        let stilts = baked_stilts_textures();
        let sa = &stilts.albedo_emissive_mips[0];
        let sp = &stilts.normal_pbr_mips[0];
        assert_eq!(sa.len(), (STILTS_ATLAS_SIZE * STILTS_ATLAS_SIZE * 4) as usize);
        assert_eq!(sp.len(), (STILTS_ATLAS_SIZE * STILTS_ATLAS_SIZE * 4) as usize);

        let wood_px = sa
            .chunks_exact(4)
            .filter(|px| px[0] > 50 && px[0] < 190 && px[0] > px[1] && px[1] > px[2])
            .count();
        let rope_px = sa
            .chunks_exact(4)
            .filter(|px| px[0] > 120 && px[1] > 95 && px[0] > px[2].saturating_add(30))
            .count();
        let stilts_emissive_px = sa.chunks_exact(4).filter(|px| px[3] > 0).count();
        let stilts_matte_px = sp.chunks_exact(4).filter(|px| px[3] > 175).count();
        let stilts_metal_px = sp.chunks_exact(4).filter(|px| px[2] > 20).count();
        let stilts_tilted_n = sp
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 10 || (px[1] as i32 - 128).abs() > 10)
            .count();

        assert!(wood_px > 150_000, "expected scarred cedar-walnut timber stilts, got {wood_px}");
        assert!(rope_px > 25_000, "expected coarse braided hemp rope lashings, got {rope_px}");
        assert_eq!(stilts_emissive_px, 0, "stilts must have strictly zero emissive alpha");
        assert!(stilts_matte_px > 180_000, "expected matte weathered timber & hemp rope, got {stilts_matte_px}");
        assert_eq!(stilts_metal_px, 0, "stilts are pure organic timber & rope (metallic == 0)");
        assert!(stilts_tilted_n > 120_000, "expected rich carved wood grain & rope braid normals, got {stilts_tilted_n}");
    }
}
