//! High-fidelity Remastered Tribelle (`NIK_mTribelle`, `charact/tribelle.gf`,
//! `intro_20`, 10 levels · 13 instances, Dev Playground Bay `"Tribelle"`) authored with
//! Sculta (`assets/tribelle.sculta` -> `assets/tribelle.obj`) and paired with ONE shared
//! 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space normal atlas
//! (`assets/tribelle_{albedo,pbr}.png`).
//!
//! - **Lean Macro Silhouette (~2,258 tris across all 5 unique watertight rigid parts, 0 bones):**
//!   all 9 `charact/tribelle.gf` rigid articulated sub-meshes dispatch cleanly into 5 bespoke
//!   watertight parts cleanly spaced in `tribelle.sculta` (with exact layout offsets subtracted
//!   back to each `orig_obj*.obj`'s local animation pivot):
//!   * `tribelle_head`   (`orig_obj8.obj`, `42`v/`80`t -> `890` tris): plump curved teardrop fairy
//!     head/torso with sculpted twin baroque cheek spiral volutes, bright sunny golden-yellow
//!     front tummy with bold crimson baroque spiral swirl, and upturned comma-tail abdomen.
//!   * `tribelle_wing_a` (`orig_obj6.obj`, `11`v/`10`t -> `416` tris): tall domed, delicately
//!     scalloped watertight butterfly-petal wing anchored at `z = 0` calyx root pivot.
//!   * `tribelle_wing_b` (`orig_obj9.obj`, `11`v/`10`t -> `416` tris): tall flared S-curved,
//!     delicately scalloped watertight butterfly-petal wing anchored at `z = 0` calyx root pivot.
//!   * `tribelle_orb_lg` (`orig_obj0..2`, `29`v/`54`t -> `284` tris): smooth plump slightly-organic
//!     glossy pearl-white eyeball sclera (`r ≈ 0.085`, matching Rayman 3's iconic large left eye).
//!   * `tribelle_orb_sm` (`orig_obj3..5`, `29`v/`54`t -> `252` tris): smooth plump slightly-organic
//!     glossy pearl-white eyeball sclera (`r ≈ 0.056`, matching Rayman 3's asymmetrical right eye).
//!   * `orig_obj7.obj` (`charact/tribelle_eye.gf`, `4`v/`2`t, floating indigo-purple pupil oval)
//!     returns `None` so native alpha-cutout pupils ride cleanly flush on the glossy white corneas!
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief (`PbrCharacterOrganic` + SSS):**
//!   warm earthy crimson-vermilion & burnt-sienna powdery velvet butterfly scales with warm
//!   organic backlit subsurface scattering (`sss: 0.55`), delicate curving branching botanical
//!   wing veins in OpenGL tangent-space normals, iconic sunny golden tummy with bold crimson
//!   spiral & golden cheek volutes, softly shimmering golden-amber wing spots, and clean glossy
//!   pearl-white eyeball sclera (`roughness ≈ 0.10–0.14`) with soft pastel sky-lavender/periwinkle
//!   lower/rear ambient bounce shading.
//! - **100% Optional & Animation-Exact:**
//!   replaces all 9 rigid `charact/tribelle.gf` body/wing/eyeball meshes when **Updated Models (`M`)**
//!   is active, toggling cleanly back to the original 2003 meshes when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterOrganicLook, PbrInsectWingLook};

const TRIBELLE_OBJ: &str = include_str!("../../assets/tribelle.obj");
const TRIBELLE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/tribelle_albedo.png");
const TRIBELLE_PBR_PNG: &[u8] = include_bytes!("../../assets/tribelle_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const TRIBELLE_ALBEDO_TEX_PATH: &str = "procedural/tribelle_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TribellePartKind {
    Head,
    WingA,
    WingB,
    OrbLg,
    OrbSm,
}

impl TribellePartKind {
    #[cfg(test)]
    const ALL: [Self; 5] = [Self::Head, Self::WingA, Self::WingB, Self::OrbLg, Self::OrbSm];

    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "tribelle_head" => Some(Self::Head),
            "tribelle_wing_a" => Some(Self::WingA),
            "tribelle_wing_b" => Some(Self::WingB),
            "tribelle_orb_lg" => Some(Self::OrbLg),
            "tribelle_orb_sm" => Some(Self::OrbSm),
            _ => None,
        }
    }

    /// Exact scene layout offset in `assets/tribelle.sculta`; subtracted on load so each
    /// part restores its exact `orig_obj*.obj` local origin & wing-flap pivot!
    fn layout_offset(self) -> Vec3 {
        match self {
            Self::Head => Vec3::new(0.0, 0.0, 0.0),
            Self::WingA => Vec3::new(-0.65, 0.0, 0.0),
            Self::WingB => Vec3::new(0.65, 0.0, 0.0),
            Self::OrbLg => Vec3::new(-1.15, 0.0, 0.0),
            Self::OrbSm => Vec3::new(1.15, 0.0, 0.0),
        }
    }
}

struct ParsedTribellePart {
    kind: TribellePartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedTribelleObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedTribellePart>,
}

fn parsed_tribelle_obj() -> &'static ParsedTribelleObj {
    static CACHE: OnceLock<ParsedTribelleObj> = OnceLock::new();
    CACHE.get_or_init(parse_tribelle_obj)
}

fn parse_tribelle_obj() -> ParsedTribelleObj {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(TribellePartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in TRIBELLE_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = TribellePartKind::from_obj_name(rest.trim()) {
                raw_parts.push((kind, Vec::new()));
                current = Some(raw_parts.len() - 1);
            } else {
                current = None;
            }
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                positions.push(Vec3::new(x, y, z));
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let Some(pi) = current else { continue };
            let mut face_verts = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let _vt = segs.next();
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0 && vi <= positions.len() && ni > 0 && ni <= normals.len() {
                    face_verts.push((vi - 1, ni - 1));
                }
            }
            for k in 1..face_verts.len().saturating_sub(1) {
                raw_parts[pi].1.push([face_verts[0], face_verts[k], face_verts[k + 1]]);
            }
        }
    }

    let pos_key = |p: Vec3| -> (i32, i32, i32) {
        (
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        )
    };

    let mut parts = Vec::with_capacity(raw_parts.len());
    for (kind, raw_tris) in raw_parts {
        // Crease-aware organic smooth normals across cambered butterfly petals, plump fairy
        // cheeks, cheek spiral volutes & fluted nectar pods while keeping thin petal edges crisp.
        let mut smooth_acc: HashMap<(i32, i32, i32), Vec3> = HashMap::new();
        for tri in &raw_tris {
            let p0 = positions[tri[0].0];
            let p1 = positions[tri[1].0];
            let p2 = positions[tri[2].0];
            let area_n = (p1 - p0).cross(p2 - p0);
            for &(vi, _) in tri {
                *smooth_acc.entry(pos_key(positions[vi])).or_insert(Vec3::ZERO) += area_n;
            }
        }
        let crease_cos = match kind {
            TribellePartKind::WingA | TribellePartKind::WingB => 0.40,
            _ => 0.42,
        };
        let tris = raw_tris
            .into_iter()
            .map(|tri| {
                let mut out = [(0usize, Vec3::Z); 3];
                for k in 0..3 {
                    let (vi, ni) = tri[k];
                    let raw_n = normals[ni];
                    let sm_n = smooth_acc
                        .get(&pos_key(positions[vi]))
                        .copied()
                        .unwrap_or(raw_n)
                        .normalize_or(raw_n);
                    out[k] = (vi, if raw_n.dot(sm_n) > crease_cos { sm_n } else { raw_n });
                }
                out
            })
            .collect();
        parts.push(ParsedTribellePart { kind, tris });
    }

    ParsedTribelleObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Tribelle PBR Atlas
//   Region W1: u [0.000..0.492], v [0.000..0.540] — Wing Dorsal (+Y outer petal surface)
//   Region W2: u [0.508..1.000], v [0.000..0.540] — Wing Ventral (-Y inner petal surface)
//   Region H:  u [0.000..1.000], v [0.555..0.845] — Head & Swirled-Tummy Body (Wrap::Repeat U)
//   Region O:  u [0.000..1.000], v [0.860..1.000] — Glossy Pearl-White Eyeball Sclera (Wrap::Repeat U)
// =============================================================================

const WING_A_EDGES: &[(f32, f32, f32, f32, f32)] = &[
    (-0.002, -0.013, -0.010,  0.013, -0.009),
    ( 0.048, -0.044, -0.006,  0.042,  0.032),
    ( 0.125, -0.104,  0.000,  0.098,  0.094),
    ( 0.225, -0.172,  0.013,  0.156,  0.164),
    ( 0.335, -0.208,  0.021,  0.184,  0.198),
    ( 0.445, -0.202,  0.024,  0.178,  0.208),
    ( 0.565, -0.232,  0.029,  0.198,  0.234),
    ( 0.675, -0.241,  0.033,  0.202,  0.244),
    ( 0.780, -0.214,  0.042,  0.174,  0.210),
    ( 0.875, -0.198,  0.050,  0.164,  0.184),
    ( 0.955, -0.152,  0.047,  0.142,  0.146),
    ( 1.030, -0.088,  0.038,  0.112,  0.104),
    ( 1.095, -0.022,  0.030,  0.088,  0.064),
    ( 1.146,  0.028,  0.023,  0.072,  0.036),
    ( 1.174,  0.053,  0.020,  0.068,  0.021),
];

const WING_B_EDGES: &[(f32, f32, f32, f32, f32)] = &[
    (-0.002, -0.013, -0.010,  0.013, -0.010),
    ( 0.048, -0.044, -0.028,  0.042,  0.004),
    ( 0.125, -0.106, -0.056,  0.100,  0.025),
    ( 0.220, -0.164, -0.100,  0.150,  0.029),
    ( 0.325, -0.198, -0.124,  0.184,  0.032),
    ( 0.435, -0.194, -0.110,  0.178,  0.056),
    ( 0.560, -0.228, -0.098,  0.198,  0.088),
    ( 0.675, -0.241, -0.086,  0.202,  0.124),
    ( 0.775, -0.214, -0.032,  0.174,  0.182),
    ( 0.870, -0.198,  0.028,  0.154,  0.238),
    ( 0.945, -0.166,  0.118,  0.096,  0.288),
    ( 1.005, -0.124,  0.226,  0.024,  0.332),
    ( 1.048, -0.094,  0.314, -0.024,  0.364),
    ( 1.072, -0.078,  0.366, -0.048,  0.382),
    ( 1.085, -0.072,  0.391, -0.058,  0.392),
];

const HEAD_SPINE_KNOTS: &[(f32, f32, f32)] = &[
    (-0.338,  0.010, 0.256),
    (-0.252,  0.008, 0.142),
    (-0.168,  0.006, 0.102),
    (-0.078,  0.005, 0.074),
    (-0.034,  0.005, 0.062),
    ( 0.036,  0.003, 0.036),
    ( 0.076, -0.001, 0.005),
];

fn interp_wing_edges(table: &[(f32, f32, f32, f32, f32)], z: f32) -> (f32, f32, f32, f32) {
    let first = table[0];
    if z <= first.0 {
        return (first.1, first.2, first.3, first.4);
    }
    let last = table[table.len() - 1];
    if z >= last.0 {
        return (last.1, last.2, last.3, last.4);
    }
    for w in table.windows(2) {
        let (a, b) = (w[0], w[1]);
        if z >= a.0 && z <= b.0 {
            let t = (z - a.0) / (b.0 - a.0).max(1e-6);
            return (
                a.1 + t * (b.1 - a.1),
                a.2 + t * (b.2 - a.2),
                a.3 + t * (b.3 - a.3),
                a.4 + t * (b.4 - a.4),
            );
        }
    }
    (last.1, last.2, last.3, last.4)
}

fn interp_head_spine(z: f32) -> (f32, f32) {
    let first = HEAD_SPINE_KNOTS[0];
    if z <= first.0 {
        return (first.1, first.2);
    }
    let last = HEAD_SPINE_KNOTS[HEAD_SPINE_KNOTS.len() - 1];
    if z >= last.0 {
        return (last.1, last.2);
    }
    for w in HEAD_SPINE_KNOTS.windows(2) {
        let (a, b) = (w[0], w[1]);
        if z >= a.0 && z <= b.0 {
            let t = (z - a.0) / (b.0 - a.0).max(1e-6);
            return (a.1 + t * (b.1 - a.1), a.2 + t * (b.2 - a.2));
        }
    }
    (last.1, last.2)
}

#[inline]
fn unwrap_tri_u(uvs: &mut [[f32; 2]; 3]) {
    let lo = uvs[0][0].min(uvs[1][0]).min(uvs[2][0]);
    let hi = uvs[0][0].max(uvs[1][0]).max(uvs[2][0]);
    if hi - lo > 0.5 {
        for uv in uvs.iter_mut() {
            if uv[0] < 0.5 {
                uv[0] += 1.0;
            }
        }
    }
}

fn compute_tribelle_tri_uvs(kind: TribellePartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        TribellePartKind::WingA | TribellePartKind::WingB => {
            let (table, z_max) = if kind == TribellePartKind::WingA {
                (WING_A_EDGES, 1.174f32)
            } else {
                (WING_B_EDGES, 1.085f32)
            };
            let (xl_c, yl_c, xr_c, yr_c) = interp_wing_edges(table, c.z);
            let dorsal_dir = Vec3::new(-(yr_c - yl_c), xr_c - xl_c, 0.0);
            let is_dorsal = navg.dot(dorsal_dir) >= 0.0;
            let (u_min, u_max) = if is_dorsal { (0.005, 0.487) } else { (0.513, 0.995) };

            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let (xl, _yl, xr, _yr) = interp_wing_edges(table, p[i].z);
                let su = ((p[i].x - xl) / (xr - xl).max(0.015)).clamp(0.0, 1.0);
                let sv = ((z_max - p[i].z) / (z_max + 0.002)).clamp(0.0, 1.0);
                out[i] = [u_min + su * (u_max - u_min), 0.005 + sv * 0.530];
            }
            out
        }
        TribellePartKind::Head => {
            // Seamless cylindrical wrap around curved spine (`u=0.50` = front `-Y`, `0/1` = back `+Y`)
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.5f32;
            let mut has_ref = false;
            for i in 0..3 {
                let (cx, cy) = interp_head_spine(p[i].z);
                let dx = p[i].x - cx;
                let dy = p[i].y - cy;
                let tv = ((0.077 - p[i].z) / 0.416).clamp(0.0, 1.0);
                out[i][1] = 0.560 + tv * 0.280;
                if dx.hypot(dy) < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = (0.5 + dx.atan2(-dy) / TAU).rem_euclid(1.0);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
        TribellePartKind::OrbLg | TribellePartKind::OrbSm => {
            let (z_lo, z_hi) = if kind == TribellePartKind::OrbLg {
                (-0.082f32, 0.084f32)
            } else {
                (-0.054f32, 0.0555f32)
            };
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.5f32;
            let mut has_ref = false;
            for i in 0..3 {
                let tv = ((z_hi - p[i].z) / (z_hi - z_lo)).clamp(0.0, 1.0);
                out[i][1] = 0.865 + tv * 0.130;
                if p[i].x.hypot(p[i].y) < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = (0.5 + p[i].x.atan2(-p[i].y) / TAU).rem_euclid(1.0);
                    out[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    out[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut out);
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedTribelleTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("tribelle PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("tribelle png buf size")];
    let info = reader.next_frame(&mut buf).expect("tribelle png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected tribelle PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

pub(crate) fn prewarm() {
    let _ = parsed_tribelle_obj();
    let _ = baked_tribelle_textures();
}

fn baked_tribelle_textures() -> &'static BakedTribelleTextures {
    static CACHE: OnceLock<BakedTribelleTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(TRIBELLE_ALBEDO_PNG)])
            .expect("tribelle MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(TRIBELLE_PBR_PNG)])
            .expect("tribelle MaterialCraft pbr atlas");
        BakedTribelleTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the shared 1024×1024 MaterialCraft PBR material slots
/// `(body_mat, wing_mat)` for all Tribelle (`NIK_mTribelle`, `charact/tribelle.gf`) meshes.
fn get_or_register_tribelle_materials(scene: &mut LevelSceneData) -> (usize, usize) {
    let is_tribelle_mat = |m: &MaterialData| {
        m.layers
            .first()
            .and_then(|l| scene.textures.get(l.texture))
            .is_some_and(|t| t.path == TRIBELLE_ALBEDO_TEX_PATH)
    };
    let existing_body = scene
        .materials
        .iter()
        .position(|m| is_tribelle_mat(m) && m.pbr_character().is_some());
    let existing_wings = scene
        .materials
        .iter()
        .position(|m| is_tribelle_mat(m) && m.insect_wing().is_some());
    if let (Some(body), Some(wings)) = (existing_body, existing_wings) {
        return (body, wings);
    }

    let baked = baked_tribelle_textures();
    let tex0_slot = scene
        .textures
        .iter()
        .position(|t| t.path == TRIBELLE_ALBEDO_TEX_PATH)
        .unwrap_or_else(|| {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: TRIBELLE_ALBEDO_TEX_PATH.into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    mips: baked.albedo_emissive_mips.clone(),
                    alpha: AlphaUse::None,
                    max_alpha: 255,
                },
                transparent: false,
                light: false,
            });
            slot
        });
    let tex1_slot = scene
        .textures
        .iter()
        .position(|t| t.path == "procedural/tribelle_pbr.gf")
        .unwrap_or_else(|| {
            let slot = scene.textures.len();
            scene.textures.push(TextureSlot {
                path: "procedural/tribelle_pbr.gf".into(),
                source: None,
                data: TextureData {
                    format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    mips: baked.normal_pbr_mips.clone(),
                    alpha: AlphaUse::None,
                    max_alpha: 255,
                },
                transparent: false,
                light: false,
            });
            slot
        });

    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };
    let make_mat = |modern: ModernLook| MaterialData {
        layers: vec![
            LayerData { texture: tex0_slot, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1_slot, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(modern),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    };
    let body = existing_body.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(make_mat(ModernLook::PbrCharacterOrganic(
            PbrCharacterOrganicLook {
                emissive_boost: 1.65,
                normal_strength: 1.20,
                sss: 0.55,
                sss_tint: [0.0; 3],
                fur: None,
            },
        )));
        s
    });
    let wings = existing_wings.unwrap_or_else(|| {
        let s = scene.materials.len();
        scene.materials.push(make_mat(ModernLook::PbrInsectWing(PbrInsectWingLook {
            opacity: 0.46,
            vein_opacity: 0.42,
            iridescence: 0.50,
            normal_strength: 1.20,
        })));
        s
    });
    (body, wings)
}

fn classify_tribelle_mesh(vert_count: usize, hi_z: f32, bones_empty: bool) -> Option<TribellePartKind> {
    if !bones_empty || vert_count == 0 {
        return None;
    }
    if vert_count == 29 && hi_z > 0.07 {
        Some(TribellePartKind::OrbLg)
    } else if vert_count == 29 && hi_z <= 0.07 {
        Some(TribellePartKind::OrbSm)
    } else if vert_count >= 35 {
        Some(TribellePartKind::Head)
    } else if hi_z > 1.12 {
        Some(TribellePartKind::WingA)
    } else if hi_z <= 1.12 && hi_z > 0.80 {
        Some(TribellePartKind::WingB)
    } else {
        None
    }
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for any of the 9 rigid `NIK_mTribelle` body/wing/orb meshes (`charact/tribelle.gf`,
/// `0` bones). Returns `None` for non-matching meshes (including alpha-cutout blinking
/// `tribelle_eye.gf` quads so blinking animations stay cleanly intact).
pub(super) fn try_build_tribelle_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.is_empty() {
        return None;
    }
    let hi_z = orig_mesh
        .vertices
        .iter()
        .fold(f32::NEG_INFINITY, |acc, v| acc.max(v[2]));
    let kind = classify_tribelle_mesh(orig_mesh.vertices.len(), hi_z, true)?;
    let (body_material, wing_material) = get_or_register_tribelle_materials(scene);
    let material = if matches!(kind, TribellePartKind::WingA | TribellePartKind::WingB) {
        wing_material
    } else {
        body_material
    };
    Some(build_tribelle_part_geometry(kind, material))
}

fn build_tribelle_part_geometry(kind: TribellePartKind, material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_tribelle_obj();
    let part = parsed
        .parts
        .iter()
        .find(|p| p.kind == kind)
        .expect("tribelle.obj missing expected part");
    let offset = kind.layout_offset();
    let tri_count = part.tris.len();

    let mut vertices = Vec::with_capacity(tri_count);
    let mut normals = Vec::with_capacity(tri_count);
    let mut corners = Vec::with_capacity(tri_count * 3);
    let mut vert_map: HashMap<(usize, i32, i32, i32), u32> = HashMap::with_capacity(tri_count);

    for &tri in &part.tris {
        let p_local = [
            parsed.positions[tri[0].0] - offset,
            parsed.positions[tri[1].0] - offset,
            parsed.positions[tri[2].0] - offset,
        ];
        let n_local = [tri[0].1, tri[1].1, tri[2].1];
        let uvs = compute_tribelle_tri_uvs(kind, p_local, n_local);

        for k in 0..3 {
            let (vi, n_vec) = tri[k];
            let key = (
                vi,
                (n_vec.x * 1000.0).round() as i32,
                (n_vec.y * 1000.0).round() as i32,
                (n_vec.z * 1000.0).round() as i32,
            );
            let out_idx = *vert_map.entry(key).or_insert_with(|| {
                let idx = vertices.len() as u32;
                vertices.push(p_local[k]);
                normals.push(n_vec);
                idx
            });
            corners.push((out_idx, uvs[k]));
        }
    }

    ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculta_tribelle_parses_all_5_unique_parts_in_bounds() {
        let parsed = parsed_tribelle_obj();
        assert_eq!(parsed.parts.len(), 5, "expected all 5 unique Tribelle parts");

        let mut total_tris = 0usize;
        for kind in TribellePartKind::ALL {
            let rw = build_tribelle_part_geometry(kind, 0);
            assert_eq!(rw.parts.len(), 1, "{kind:?} must render in ONE single opaque draw call");
            assert!(rw.weights.is_empty(), "{kind:?} is a rigid 0-bone mesh");
            assert_eq!(rw.vertices.len(), rw.normals.len());
            let tris = rw.parts[0].corners.len() / 3;
            assert!(tris >= 150, "{kind:?} unexpectedly low tris: {tris}");
            total_tris += tris;

            let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for (i, &v) in rw.vertices.iter().enumerate() {
                lo = lo.min(v);
                hi = hi.max(v);
                assert!((rw.normals[i].length() - 1.0).abs() < 1e-3, "{kind:?} non-unit normal");
            }
            for &(_, uv) in &rw.parts[0].corners {
                assert!(uv[0].is_finite() && uv[1].is_finite());
                assert!((0.0..=1.0).contains(&uv[1]), "{kind:?} V out of [0..1]: {}", uv[1]);
            }

            // Verify exact offset-restored local AABB against `orig_obj*.obj`!
            match kind {
                TribellePartKind::Head => {
                    // `orig_obj8.obj`: lo=[-0.116,-0.048,-0.340]..hi=[+0.126,+0.269,+0.078]
                    assert!((lo.x - (-0.116)).abs() < 0.025 && (hi.x - 0.126).abs() < 0.025, "head X: {}..{}", lo.x, hi.x);
                    assert!((lo.y - (-0.048)).abs() < 0.020 && (hi.y - 0.269).abs() < 0.020, "head Y: {}..{}", lo.y, hi.y);
                    assert!((lo.z - (-0.340)).abs() < 0.020 && (hi.z - 0.078).abs() < 0.020, "head Z: {}..{}", lo.z, hi.z);
                }
                TribellePartKind::WingA => {
                    // `orig_obj6.obj`: lo=[-0.241,-0.010,-0.002]..hi=[+0.203,+0.248,+1.174]
                    assert!((lo.x - (-0.241)).abs() < 0.025 && (hi.x - 0.203).abs() < 0.025, "wing_a X: {}..{}", lo.x, hi.x);
                    assert!((lo.z - (-0.002)).abs() < 0.015 && (hi.z - 1.174).abs() < 0.020, "wing_a Z: {}..{}", lo.z, hi.z);
                }
                TribellePartKind::WingB => {
                    // `orig_obj9.obj`: lo=[-0.241,-0.128,-0.002]..hi=[+0.203,+0.393,+1.085]
                    assert!((lo.x - (-0.241)).abs() < 0.025 && (hi.x - 0.203).abs() < 0.025, "wing_b X: {}..{}", lo.x, hi.x);
                    assert!((hi.y - 0.393).abs() < 0.025, "wing_b flared tip Y: {}", hi.y);
                    assert!((lo.z - (-0.002)).abs() < 0.015 && (hi.z - 1.085).abs() < 0.020, "wing_b Z: {}..{}", lo.z, hi.z);
                }
                TribellePartKind::OrbLg => {
                    // `orig_obj0..2`: lo=[-0.085,-0.087,-0.081]..hi=[+0.085,+0.087,+0.086]
                    assert!(lo.min_element() > -0.10 && hi.max_element() < 0.10, "orb_lg bounds: {lo:?}..{hi:?}");
                    assert!(hi.z > 0.075 && lo.z < -0.070, "orb_lg Z: {}..{}", lo.z, hi.z);
                }
                TribellePartKind::OrbSm => {
                    // `orig_obj3..5`: lo=[-0.056,-0.058,-0.054]..hi=[+0.056,+0.058,+0.057]
                    assert!(lo.min_element() > -0.07 && hi.max_element() < 0.07, "orb_sm bounds: {lo:?}..{hi:?}");
                    assert!(hi.z > 0.050 && lo.z < -0.048, "orb_sm Z: {}..{}", lo.z, hi.z);
                }
            }
        }

        assert!(
            (1_600..=2_300).contains(&total_tris),
            "expected lean ~1,600..2,300 unique tris across all 5 parts, got {total_tris}"
        );

        // Verify deterministic dispatch across all 10 `NIK_mTribelle` sub-mesh signatures:
        assert_eq!(classify_tribelle_mesh(29, 0.0859, true), Some(TribellePartKind::OrbLg));
        assert_eq!(classify_tribelle_mesh(29, 0.0573, true), Some(TribellePartKind::OrbSm));
        assert_eq!(classify_tribelle_mesh(42, 0.0777, true), Some(TribellePartKind::Head));
        assert_eq!(classify_tribelle_mesh(11, 1.1740, true), Some(TribellePartKind::WingA));
        assert_eq!(classify_tribelle_mesh(11, 1.0849, true), Some(TribellePartKind::WingB));
        assert_eq!(classify_tribelle_mesh(4, 0.0474, true), None); // `orig_obj7` eye quad untouched
        assert_eq!(classify_tribelle_mesh(42, 0.0777, false), None); // skinned guard
    }

    #[test]
    fn materialcraft_tribelle_atlas_has_crimson_scales_gold_swirls_emissive_spots_and_normals() {
        let baked = baked_tribelle_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);
        assert_eq!(p.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let crimson_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 140 && px[1] < 95 && px[2] < 65)
            .count();
        let gold_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 205 && px[1] > 140 && px[2] < 135)
            .count();
        let emissive_spot_px = a
            .chunks_exact(4)
            .filter(|px| (55..=165).contains(&px[3]))
            .count();
        let max_emissive = a.chunks_exact(4).map(|px| px[3]).max().unwrap_or(0);
        let velvet_px = p.chunks_exact(4).filter(|px| px[3] > 140).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 12 || (px[1] as i32 - 128).abs() > 12)
            .count();

        // Check crisp branching wing-vein & scale normals specifically inside Region W1
        let w = ATLAS_SIZE as usize;
        let mut wing_vein_normals = 0usize;
        for py in 0..552 {
            for px in 0..503 {
                let idx = (py * w + px) * 4;
                if (p[idx] as i32 - 128).abs() > 14 || (p[idx + 1] as i32 - 128).abs() > 14 {
                    wing_vein_normals += 1;
                }
            }
        }

        // Check Region O (`v 0.860..1.000`, rows 884..1020): clean glossy pearl-white eyeball
        // sclera with soft pastel sky-lavender/periwinkle lower/rear rim bounce & ZERO spots!
        let mut eye_total_px = 0usize;
        let mut eye_pearl_px = 0usize;
        let mut eye_rim_px = 0usize;
        let mut eye_red_yellow_px = 0usize;
        let mut eye_glossy_px = 0usize;
        let mut eye_bumpy_nm_px = 0usize;
        let mut eye_max_emissive = 0u8;
        for py in 884..1020 {
            for px in 0..w {
                let idx = (py * w + px) * 4;
                let (r, g, b, em) = (a[idx], a[idx + 1], a[idx + 2], a[idx + 3]);
                let (nx, ny, rg) = (p[idx], p[idx + 1], p[idx + 3]);
                eye_total_px += 1;
                if r >= 225 && g >= 225 && b >= 230 {
                    eye_pearl_px += 1;
                }
                if (b as i32) > (r as i32) + 8 && b >= 200 && r >= 155 {
                    eye_rim_px += 1;
                }
                if r > 180 && b < 150 {
                    eye_red_yellow_px += 1;
                }
                if rg <= 42 {
                    eye_glossy_px += 1;
                }
                if (nx as i32 - 128).abs() > 10 || (ny as i32 - 128).abs() > 10 {
                    eye_bumpy_nm_px += 1;
                }
                eye_max_emissive = eye_max_emissive.max(em);
            }
        }
        // Front/upper cornea center sample (`u=0.50, tv≈0.20` -> `px=512, py=910`)
        let front_idx = (910 * w + 512) * 4;
        assert!(
            a[front_idx] >= 240 && a[front_idx + 1] >= 238 && a[front_idx + 2] >= 244,
            "expected warm pearl-ivory front cornea (~246,245,250), got ({},{},{})",
            a[front_idx],
            a[front_idx + 1],
            a[front_idx + 2]
        );
        assert!(
            p[front_idx + 3] <= 34,
            "expected crisp glossy eyeball cornea roughness (<=0.133), got {}",
            p[front_idx + 3]
        );

        assert!(crimson_px > 400_000, "expected velvety crimson-vermilion butterfly scales, got {crimson_px}");
        assert!(gold_px > 120_000, "expected sunset-gold tummy, cheek swirls & wing spots, got {gold_px}");
        assert!(emissive_spot_px > 50_000, "expected softly shimmering emissive golden spots & swirls, got {emissive_spot_px}");
        assert!(max_emissive <= 165, "emissive must remain warm storybook shimmer (<=0.65), got {max_emissive}");
        assert!(velvet_px > 750_000, "expected velvety matte butterfly scale roughness on wings & body, got {velvet_px}");
        assert!(tilted_normals > 300_000, "expected rich veins, scales & spiral normal relief, got {tilted_normals}");
        assert!(wing_vein_normals > 120_000, "expected delicate branching wing veins in Region W1, got {wing_vein_normals}");
        assert!(eye_pearl_px > 60_000, "expected bright pearl-white eyeball sclera in Region O, got {eye_pearl_px}");
        assert!(eye_rim_px > 40_000, "expected pastel sky-lavender/periwinkle eyeball rim shading in Region O, got {eye_rim_px}");
        assert_eq!(eye_red_yellow_px, 0, "eyeball sclera Region O must have ZERO red/yellow spots!");
        assert_eq!(eye_glossy_px, eye_total_px, "entire eyeball sclera Region O must be crisp glossy (roughness <= 0.165)");
        assert_eq!(eye_bumpy_nm_px, 0, "eyeball sclera Region O must have smooth subtle normals (no bumpy ribs)");
        assert_eq!(eye_max_emissive, 0, "eyeball sclera Region O must have zero emissive bleed");
    }

    #[test]
    fn gpu_render_tribelle_closeup() {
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
            label: Some("tribelle_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("TRIBELLE_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tribelle_target"),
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

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> super::super::level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return super::super::level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            super::super::level::TextureLookup {
                source: None,
                images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let (data, _) = super::super::dev_playground::build_dev_playground(
            &dir,
            &modern,
            &crate::rework_mesh::MeshReworkIndex::default(),
            &mut lookup,
        )
        .expect("dev playground");
        let bay = data
            .dev_showcase
            .iter()
            .find(|i| i.title == "Tribelle" || i.internal_name == "NIK_mTribelle")
            .expect("Tribelle bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            bay.modern_tris >= 1_500 && bay.modern_tris > bay.orig_tris * 4,
            "unexpected Tribelle bay tris: orig={} modern={}",
            bay.orig_tris,
            bay.modern_tris
        );
        eprintln!(
            "Dev Playground Bay #{}: {} | orig={} tris -> modern={} tris | size={:.2}x{:.2}x{:.2}",
            bay.bay, bay.title, bay.orig_tris, bay.modern_tris, bay.size.x, bay.size.y, bay.size.z,
        );

        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let look_at = |eye: Vec3, tgt: Vec3| -> super::super::FlyCamera {
            let d = (tgt - eye).normalize();
            super::super::FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };
        let render_shot = |renderer: &mut super::super::Renderer,
                           scene: &mut super::super::LevelScene,
                           cam: &super::super::FlyCamera,
                           updated_models: bool,
                           out_file: Option<&std::path::Path>| {
            scene.set_modern(&device, &queue, renderer, true);
            scene.set_updated_models(&device, &queue, renderer, updated_models);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [1.5, 1.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.64, 0.75, 0.88, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam.position));
            let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(
                &device,
                &queue,
                &mut enc,
                &view,
                size,
                scene,
                &u,
                &wi,
                super::super::post::PostOverrides::default(),
            );
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            if let Some(p) = out_file {
                crate::capture::save_png(&device, &queue, &tex, p).expect("save tribelle preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(0.42, -1.65, 0.58), c);
        let cam_side = look_at(c + Vec3::new(1.55, -0.58, 0.52), c);

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_tribelle_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_side,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_tribelle_side.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_tribelle_classic.png")).as_deref(),
        );

        // Confirm real campaign `intro_20` (`NIK_mTribelle`) hooks cleanly!
        let lvl = r3_data::level::Level::load(&dir, "intro_20").expect("intro_20");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == TRIBELLE_ALBEDO_TEX_PATH),
            "intro_20 must register the upgraded Tribelle MaterialCraft PBR texture!"
        );
    }
}
