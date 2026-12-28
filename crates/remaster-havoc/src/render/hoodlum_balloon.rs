//! High-fidelity Hoodlum Balloon (`YAM_mBallonEnd`, `NIN_m_BallonManager`, Hoodmonger
//! parachute `o36`; `charact/cag_ballon.gf`) authored with Sculta
//! (`assets/hoodlum_balloon.sculta` -> `assets/hoodlum_balloon.obj`) and paired with ONE
//! shared 1024×1024 MaterialCraft-authored PBR + OpenGL tangent-space normal atlas
//! (`assets/hoodlum_balloon_{albedo,pbr}.png`).
//!
//! - **Ultra-Lean Performance-Baked 3D Silhouette (2,114 tris, 4 watertight parts, 1 draw call):**
//!   faithful slightly lopsided Rayman 3 teardrop/onion-bulb stitched gasbag matching exact
//!   original rest bounds (`lo = [-1.561, -1.561, -2.473]`, `hi = [+1.561, +1.561, +1.639]`),
//!   with 8 subtly quilted vertical gores aligned 1:1 with baked stitched seams, a reinforced
//!   stitched dark-leather crown rosette cap & pinched top tie-tab, a gathered pleated leather
//!   neck skirt peeking beneath a crooked 3-turn coiled hemp rope collar & tied side knot,
//!   a swaying drop cord, a crude nailed wooden tether crossbar & cross-cleat, and a stubby
//!   frayed hemp tassel bob.
//! - **Baked MaterialCraft PBR & OpenGL Normal Relief:**
//!   8 alternating dusty honey-ochre & warm straw-parchment leather/canvas panels (never neon
//!   yellow!) with organic mottled suede wear, 6 hand-stitched horizontal twine tacks per seam
//!   with sweeping pulled-canvas tension wrinkles radiating into every gore, 3 crooked hand-sewn
//!   scrap burlap/leather repair patches, deep gathered neck pleats, periodic seamless diagonal
//!   3-ply twisted hemp rope, and rough dark walnut-oak planks studded with 6 hammered rusty
//!   dome nails.
//! - **100% Optional & Collision-Exact:**
//!   replaces rigid 48-vert / 92-tri `YAM_mBallonEnd`, `NIN_m_BallonManager`, and Hoodmonger
//!   balloon `o36` meshes across 25+ levels + Dev Playground when **Updated Models (`M`)** is
//!   active, toggling instantly back to the original 2003 balloon when disabled or in Classic (`F1`).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const BALLOON_OBJ: &str = include_str!("../../assets/hoodlum_balloon.obj");
const BALLOON_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/hoodlum_balloon_albedo.png");
const BALLOON_PBR_PNG: &[u8] = include_bytes!("../../assets/hoodlum_balloon_pbr.png");
const ATLAS_SIZE: u32 = 1024;
const BALLOON_ALBEDO_TEX_PATH: &str = "procedural/hoodlum_balloon_albedo.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BalloonPartKind {
    Gasbag,
    CrownPatch,
    RopeRig,
    WoodTether,
}

impl BalloonPartKind {
    fn from_obj_name(name: &str) -> Option<Self> {
        match name {
            "balloon_gasbag" => Some(Self::Gasbag),
            "balloon_crown_patch" => Some(Self::CrownPatch),
            "balloon_rope_rig" => Some(Self::RopeRig),
            "balloon_wood_tether" => Some(Self::WoodTether),
            _ => None,
        }
    }
}

struct ParsedBalloonPart {
    kind: BalloonPartKind,
    tris: Vec<[(usize, Vec3); 3]>,
}

struct ParsedBalloonObj {
    positions: Vec<Vec3>,
    parts: Vec<ParsedBalloonPart>,
}

fn parsed_balloon_obj() -> &'static ParsedBalloonObj {
    static CACHE: OnceLock<ParsedBalloonObj> = OnceLock::new();
    CACHE.get_or_init(parse_balloon_obj)
}

fn parse_balloon_obj() -> ParsedBalloonObj {
    let mut positions = Vec::with_capacity(1200);
    let mut normals = Vec::with_capacity(2400);
    let mut raw_parts: Vec<(BalloonPartKind, Vec<[(usize, usize); 3]>)> = Vec::new();
    let mut current: Option<usize> = None;

    for raw_line in BALLOON_OBJ.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            if let Some(kind) = BalloonPartKind::from_obj_name(rest.trim()) {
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
        // Crease-aware area-weighted smooth normals: soft quilted curvature on gasbag,
        // crown leather cap & coiled rope; crisp hand-hewn plank chamfers on wood tether!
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
            BalloonPartKind::Gasbag => 0.35,
            BalloonPartKind::WoodTether => 0.72,
            _ => 0.48,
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
        parts.push(ParsedBalloonPart { kind, tris });
    }

    ParsedBalloonObj { positions, parts }
}

// =============================================================================
// Analytical UV Mapping onto Shared 1024×1024 MaterialCraft Hoodlum Balloon Atlas
//   Region A: u [0.000..1.000] Repeat, v [0.000..0.6406] — 8 Stitched Ochre Gores + Patches + Pleated Neck
//   Region B: u [0.000..0.3379],       v [0.6543..1.000] — Stitched Leather Crown Rosette Cap
//   Region C: u [0.3574..0.6699],      v [0.6543..1.000] — Seamless Periodic Diagonal Twisted Hemp Rope
//   Region D: u [0.6895..1.000],       v [0.6543..1.000] — Rough Nailed Wooden Tether Crossbar & Cleat
// =============================================================================

#[inline]
fn azimuth_front_u(x: f32, y: f32) -> f32 {
    // 0.0 faces -Y (front), 0.25 = +X, 0.50 = +Y back, 0.75 = -X.
    // Exact 45° gore seams from `hoodlum_balloon.sculta` land on u = k / 8!
    (x.atan2(-y) / TAU).rem_euclid(1.0)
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

/// Estimates the subtle horizontal centerline drift `(ox, oy)` of the lopsided gasbag
/// so the 8 baked gore seams track the 8 physical 3D recessed seams all the way down
/// into the narrow gathered neck skirt (`z = -1.95`).
#[inline]
fn gasbag_center_xy(z: f32) -> (f32, f32) {
    if z < -1.60 {
        let t = ((-1.60 - z) / 0.35).clamp(0.0, 1.0);
        (-0.026 - 0.022 * t, -0.008 - 0.010 * t)
    } else if z < 0.56 {
        let t = ((z + 1.60) / 2.16).clamp(0.0, 1.0);
        (-0.026 + 0.046 * t, -0.008 + 0.018 * t)
    } else {
        let t = ((z - 0.56) / 1.04).clamp(0.0, 1.0);
        (0.020 - 0.016 * t, 0.010 - 0.010 * t)
    }
}

/// Estimates the swaying centerline `(cx, cy)` of the hanging rope rig from the neck
/// collar (`z = -1.69`) down through the wooden tether bar to the tassel (`z = -2.47`).
#[inline]
fn rope_center_xy(z: f32) -> (f32, f32) {
    let t = ((-1.69 - z) / 0.70).clamp(0.0, 1.0);
    (-0.032 - 0.082 * t, -0.010 - 0.044 * t)
}

fn compute_balloon_tri_uvs(kind: BalloonPartKind, p: [Vec3; 3], n: [Vec3; 3]) -> [[f32; 2]; 3] {
    let c = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
    let navg = (n[0] + n[1] + n[2]).normalize_or(Vec3::Z);

    match kind {
        BalloonPartKind::Gasbag => {
            // Region A: Wrap::Repeat on U, v in [0.004..0.636]
            //   tv = 0.00..0.84 -> gasbag crown to neck cinch (z = +1.60..-1.60)
            //   tv = 0.84..0.99 -> cinched neck & ruffled pleated skirt (z = -1.60..-1.95)
            let mut out = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let (cx, cy) = gasbag_center_xy(p[i].z);
                let dx = p[i].x - cx;
                let dy = p[i].y - cy;
                let rad = dx.hypot(dy);
                let tv = if p[i].z >= -1.60 {
                    ((1.60 - p[i].z) / 3.20).clamp(0.0, 1.0) * 0.840
                } else {
                    0.840 + ((-1.60 - p[i].z) / 0.355).clamp(0.0, 1.0) * 0.155
                };
                out[i][1] = 0.004 + tv * 0.632;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(dx, dy);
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
        BalloonPartKind::CrownPatch => {
            // Region B: circular top-down leather crown rosette (`u 0.009..0.329, v 0.663..0.991`)
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let sx = ((p[i].x - 0.006) / 0.340).clamp(-1.0, 1.0);
                let sy = ((p[i].y - 0.001) / 0.340).clamp(-1.0, 1.0);
                out[i] = [0.169 + sx * 0.160, 0.827 + sy * 0.164];
            }
            out
        }
        BalloonPartKind::RopeRig => {
            // Region C: periodic seamless diagonal 3-ply twisted hemp rope (`u 0.3574..0.6699, v 0.662..0.992`)
            // Split collar (`c.z > -1.84`) vs hanging drop cord/lashing/tassel (`c.z <= -1.84`)
            // so the rope twist frequency matches the physical scale of both assemblies!
            let is_collar = c.z > -1.84;
            let mut raw = [[0.0; 2]; 3];
            let mut pole = [false; 3];
            let mut ref_u = 0.0f32;
            let mut has_ref = false;
            for i in 0..3 {
                let (cx, cy) = rope_center_xy(p[i].z);
                let dx = p[i].x - cx;
                let dy = p[i].y - cy;
                let rad = dx.hypot(dy);
                let vt = if is_collar {
                    ((-1.52 - p[i].z) / 0.33).clamp(0.0, 1.0)
                } else {
                    ((-1.83 - p[i].z) / 0.65).clamp(0.0, 1.0)
                };
                raw[i][1] = 0.662 + vt * 0.330;
                if rad < 1e-4 {
                    pole[i] = true;
                } else {
                    let u = azimuth_front_u(dx, dy);
                    raw[i][0] = u;
                    if !has_ref {
                        ref_u = u;
                        has_ref = true;
                    }
                }
            }
            for i in 0..3 {
                if pole[i] {
                    raw[i][0] = ref_u;
                }
            }
            unwrap_tri_u(&mut raw);
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                // Clamp within active periodic span [0..1] (with 6px apron in atlas!) -> zero gutter bleed!
                let u_clamped = raw[i][0].clamp(0.0, 1.0);
                out[i] = [0.3574 + u_clamped * 0.3125, raw[i][1]];
            }
            out
        }
        BalloonPartKind::WoodTether => {
            // Region D: rough dark oak plank + 6 hammered rusty dome nails (`u 0.697..0.992, v 0.662..0.992`)
            // Project onto the crooked wooden crossbar's principal axis (angled ~34° in XY)!
            let center = Vec3::new(-0.084, -0.036, -2.145);
            let use_plan_v = navg.z.abs() > 0.55;
            let mut out = [[0.0; 2]; 3];
            for i in 0..3 {
                let d = p[i] - center;
                let along = d.x * 0.829 + d.y * 0.559;
                let cross = -d.x * 0.559 + d.y * 0.829;
                let lu = ((along + 0.275) / 0.550).clamp(0.01, 0.99);
                let lv = if use_plan_v {
                    ((cross + 0.125) / 0.250).clamp(0.01, 0.99)
                } else {
                    ((0.125 - d.z) / 0.250).clamp(0.01, 0.99)
                };
                out[i] = [0.697 + lu * 0.295, 0.662 + lv * 0.330];
            }
            out
        }
    }
}

// =============================================================================
// MaterialCraft-Baked 1024×1024 PBR + OpenGL Normal Atlas Loader (OnceLock)
// =============================================================================

struct BakedBalloonTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("hoodlum balloon PBR png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("hoodlum balloon png buf size")];
    let info = reader.next_frame(&mut buf).expect("hoodlum balloon png decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected hoodlum balloon PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn baked_balloon_textures() -> &'static BakedBalloonTextures {
    static CACHE: OnceLock<BakedBalloonTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(BALLOON_ALBEDO_PNG)])
            .expect("hoodlum balloon MaterialCraft albedo atlas");
        let td1 = TextureData::from_images(vec![decode_rgba_png(BALLOON_PBR_PNG)])
            .expect("hoodlum balloon MaterialCraft pbr atlas");
        BakedBalloonTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Registers (or reuses) the single shared 1024×1024 MaterialCraft PBR material slot
/// for all Hoodlum Balloons (`YAM_mBallonEnd`, `NIN_m_BallonManager`, `o36`) in a scene.
fn get_or_register_balloon_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == BALLOON_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_balloon_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: BALLOON_ALBEDO_TEX_PATH.into(),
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
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: "procedural/hoodlum_balloon_pbr.gf".into(),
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

    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_slot = scene.materials.len();
    scene.materials.push(MaterialData {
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
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 2.0,
            normal_strength: 1.22,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

/// Builds the single-draw-call Sculta + MaterialCraft PBR `ReworkedCharacterMesh`
/// for any rigid Hoodlum Balloon (`YAM_mBallonEnd`, `NIN_m_BallonManager`, Hoodmonger
/// balloon `o36`; `charact/cag_ballon.gf`, `48` verts / `92` tris, `0` bones).
/// Guard cleanly skips unrelated `SET_mTeensyGhost` / `o35` meshes.
pub(super) fn try_build_hoodlum_balloon_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || orig_mesh.vertices.len() != 48 {
        return None;
    }
    let material = get_or_register_balloon_material(scene);
    Some(build_hoodlum_balloon_geometry(material))
}

fn build_hoodlum_balloon_geometry(material: usize) -> ReworkedCharacterMesh {
    let parsed = parsed_balloon_obj();
    let total_tris: usize = parsed.parts.iter().map(|p| p.tris.len()).sum();
    let mut vertices = Vec::with_capacity(total_tris * 2);
    let mut normals = Vec::with_capacity(total_tris * 2);
    let mut corners = Vec::with_capacity(total_tris * 3);
    let mut vert_map: HashMap<(u8, usize, i32, i32, i32), u32> = HashMap::with_capacity(total_tris * 2);

    for part in &parsed.parts {
        let part_tag = part.kind as u8;
        for &tri in &part.tris {
            let p_local = [
                parsed.positions[tri[0].0],
                parsed.positions[tri[1].0],
                parsed.positions[tri[2].0],
            ];
            let n_local = [tri[0].1, tri[1].1, tri[2].1];
            let uvs = compute_balloon_tri_uvs(part.kind, p_local, n_local);
            for k in 0..3 {
                let (vi, n_vec) = tri[k];
                let key = (
                    part_tag,
                    vi,
                    (n_vec.x * 1000.0).round() as i32,
                    (n_vec.y * 1000.0).round() as i32,
                    (n_vec.z * 1000.0).round() as i32,
                );
                let out_idx = *vert_map.entry(key).or_insert_with(|| {
                    let idx = vertices.len() as u32;
                    vertices.push(parsed.positions[vi]);
                    normals.push(n_vec);
                    idx
                });
                corners.push((out_idx, uvs[k]));
            }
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
    fn sculta_hoodlum_balloon_parses_lean_in_one_draw_and_fits_bounds() {
        let parsed = parsed_balloon_obj();
        assert_eq!(parsed.parts.len(), 4, "expected all 4 Hoodlum Balloon parts");
        let rw = build_hoodlum_balloon_geometry(0);
        assert_eq!(rw.parts.len(), 1, "Hoodlum Balloon must render in ONE single opaque draw call");
        let tris = rw.parts[0].corners.len() / 3;
        assert!(
            (1_600..=2_300).contains(&tris),
            "expected lean performance-baked 1,600..2,300-tri Hoodlum Balloon, got {tris}"
        );
        assert!(rw.weights.is_empty(), "Hoodlum Balloon is a rigid 0-bone mesh");

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in &rw.vertices {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // Original `YAM_mBallonEnd` (`orig_obj0.obj`) bounds:
        // lo = [-1.561, -1.561, -2.473], hi = [+1.561, +1.561, +1.639]
        assert!((lo.z - (-2.473)).abs() < 0.04, "tether bottom must rest near z=-2.473, got {}", lo.z);
        assert!((hi.z - 1.639).abs() < 0.04, "crown apex must peak near z=+1.639, got {}", hi.z);
        assert!(lo.x > -1.62 && lo.x < -1.40, "X min out of range: {}", lo.x);
        assert!(hi.x > 1.45 && hi.x < 1.62, "X max out of range: {}", hi.x);
        assert!(lo.y > -1.62 && lo.y < -1.40, "Y min out of range: {}", lo.y);
        assert!(hi.y > 1.40 && hi.y < 1.62, "Y max out of range: {}", hi.y);
    }

    #[test]
    fn materialcraft_balloon_atlas_has_canvas_stitching_rope_and_wood() {
        let baked = baked_balloon_textures();
        let a = &baked.albedo_emissive_mips[0];
        let p = &baked.normal_pbr_mips[0];
        assert_eq!(a.len(), (ATLAS_SIZE * ATLAS_SIZE * 4) as usize);

        let ochre_canvas_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 125 && px[1] > 85 && px[2] < 145 && px[0] > px[2].saturating_add(40))
            .count();
        let dark_stitch_and_wood_px = a
            .chunks_exact(4)
            .filter(|px| px[0] < 95 && px[1] < 65 && px[2] < 40)
            .count();
        let neon_yellow_px = a
            .chunks_exact(4)
            .filter(|px| px[0] > 235 && px[1] > 215 && px[2] < 65)
            .count();
        let metallic_nails = p.chunks_exact(4).filter(|px| px[2] > 100).count();
        let matte_canvas_rope_wood = p.chunks_exact(4).filter(|px| px[3] > 165).count();
        let tilted_normals = p
            .chunks_exact(4)
            .filter(|px| (px[0] as i32 - 128).abs() > 14 || (px[1] as i32 - 128).abs() > 14)
            .count();

        assert!(ochre_canvas_px > 300_000, "expected muted dusty ochre canvas/hemp gores, got {ochre_canvas_px}");
        assert!(dark_stitch_and_wood_px > 150_000, "expected dark stitching, rope grooves & rough wood, got {dark_stitch_and_wood_px}");
        assert_eq!(neon_yellow_px, 0, "balloon palette must stay dusty muted ochre (ZERO neon yellow!), got {neon_yellow_px}");
        assert!(metallic_nails > 1_800, "expected hammered rusty dome nails on wooden tether, got {metallic_nails}");
        assert!(matte_canvas_rope_wood > 900_000, "expected tactile matte canvas, rope & oak, got {matte_canvas_rope_wood}");
        assert!(tilted_normals > 200_000, "expected gore seams, radiating wrinkles, rope twist & nails, got {tilted_normals}");
    }

    #[test]
    fn gpu_render_hoodlum_balloon_closeup() {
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
            label: Some("hoodlum_balloon_gpu_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let preview_dir = std::env::var_os("BALLOON_PREVIEW_DIR").map(std::path::PathBuf::from);
        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hoodlum_balloon_target"),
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
            .find(|i| i.internal_name == "YAM_mBallonEnd")
            .expect("Hoodlum Balloon bay")
            .clone();
        assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn);
        assert!(
            (1_600..=2_300).contains(&bay.modern_tris) && bay.orig_tris == 92,
            "unexpected Hoodlum Balloon bay tris: orig={} modern={}",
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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save balloon preview");
            }
        };

        let c = bay.focus;
        let cam_front = look_at(c + Vec3::new(2.35, -5.05, 0.30), c + Vec3::new(0.0, 0.0, -0.15));
        let cam_macro = look_at(c + Vec3::new(1.15, -2.35, -1.20), c + Vec3::new(-0.04, -0.04, -1.45));
        let cam_top = look_at(c + Vec3::new(0.55, -2.95, 3.65), c + Vec3::new(0.0, 0.0, 0.95));

        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_balloon_front.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_macro,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_balloon_macro.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_top,
            true,
            preview_dir.as_deref().map(|d| d.join("ingame_balloon_top.png")).as_deref(),
        );
        render_shot(
            &mut renderer,
            &mut scene,
            &cam_front,
            false,
            preview_dir.as_deref().map(|d| d.join("ingame_balloon_classic.png")).as_deref(),
        );

        // Also confirm real campaign `intro_15` (`YAM_mBallonEnd`) hooks cleanly!
        let lvl = r3_data::level::Level::load(&dir, "intro_15").expect("intro_15");
        let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
        let chars = r3_data::level::character::Characters::read(&lvl).expect("chars");
        let mut lvl_data = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
        let _cs = super::super::characters::CharacterSceneData::build(&lvl, chars, &mut lvl_data, &modern, &mut lookup);
        assert!(
            lvl_data.textures.iter().any(|t| t.path == BALLOON_ALBEDO_TEX_PATH),
            "intro_15 must register the upgraded Hoodlum Balloon MaterialCraft PBR texture!"
        );
    }
}
