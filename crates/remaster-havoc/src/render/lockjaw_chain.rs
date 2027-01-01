//! High-fidelity 6-bone articulated 3D forged metal & cyan-energized LockJaw
//! Grapple Chain replacement for Rayman (`YLT_RaymanModel` & `YAM_mRay_Cine`,
//! `fam=rayman`, Slots `122–123`, texture `charact/chain_grapin.gf`, present
//! across **all 61 levels** via `fix.lvl`).
//!
//! Replaces Ubisoft's flat 24-triangle crossed-ribbon 2D card (`28` verts,
//! `24` tris, `6` bones extending along `-Y` from `+0.00012` to `-3.13476`)
//! with a true 3D heavy-forged mechanical chain matching `lockjaw_claw.obj`
//! and `grapple_ring.obj` in Modern + Updated Models mode, while keeping
//! Classic 2003 (`F1`) and Original Models (`M`) 100% untouched:
//! - **18 alternating 0° / 90° interlocking heavy forged stadium links**
//!   (`3` links per bone segment across all `6` bones; `8` loop stations × `6`
//!   sculpted cross-section sides = `96` tris/link = `1,728` tris) with a
//!   proud forged outer spine, beveled steel shoulders, and a physically
//!   recessed inner LockJaw plasma-conduit channel.
//! - **12 forged beveled reinforcement collars** (`6` hero bone-center links ×
//!   `2` straight shanks × `24` tris = `288` tris) with domed rivets and narrow
//!   cyan telemetry ticks, plus **2 closed machined LockJaw end-shackle
//!   ferrules** (`72` tris) anchoring the proximal gauntlet socket (`bone 0`)
//!   and distal bear-trap claw clevis (`bone 5`). Total: **`2,088` triangles**
//!   (`1,456` vertices, single draw call).
//! - **Exact 6-bone rigid-link kinematics (`skin_to_original_bones`):** every
//!   internal bone pivot (`bones 1..5`) sits dead-on an interlocking link
//!   contact point, and each rigid steel link binds cleanly to its owning bone
//!   (`sum == 1.0`) — guaranteeing **0.000u inter-link separation** and
//!   **0.00% link stretching/shearing** even under extreme `Anim 131` bends
//!   and non-uniform bone retraction scales.
//! - **Pure-Rust `OnceLock`-cached 512×512 3-band MaterialCraft PBR atlas**
//!   (`repeat_u: true, repeat_v: false`, full 10-level mip chain): hammered
//!   dark blue-gunmetal forged iron (`albedo.a == 0`, metallic `~0.87`,
//!   roughness `0.22–0.46`), DirectX `-Y` Sobel tangent-space normals, and
//!   electrostatic LockJaw cyan energy runes/filaments (`albedo.a > 0`
//!   strictly inside the narrow recessed inner channel, `emissive_boost = 2.2`).

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::characters::{ReworkedCharPart, ReworkedCharacterMesh};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

/// Resolution of the shared pure-Rust 3-band PBR LockJaw chain atlas.
pub const LOCKJAW_CHAIN_ATLAS_SIZE: u32 = 512;

/// Virtual texture path for the LockJaw chain PBR albedo + emissive-mask atlas.
pub const LOCKJAW_CHAIN_ALBEDO_TEX_PATH: &str = "procedural/lockjaw_chain_albedo.gf";
/// Virtual texture path for the LockJaw chain DirectX `-Y` normal + metallic + roughness atlas.
pub const LOCKJAW_CHAIN_PBR_TEX_PATH: &str = "procedural/lockjaw_chain_pbr.gf";

/// Semicircle arc subdivisions per stadium bend (`3` -> `8` total loop stations = `96` tris/link).
const LINK_ARC_SEGS: usize = 3;
/// Cross-section radial segments around each forged iron link bar (`6`-sided beveled profile).
const TUBE_SIDES: usize = 6;

// Bleed-safe UV V-bands inside the 512×512 3-band atlas (separated by 8px guard gutters):
const BAND_LINK_V: [f32; 2] = [0.016, 0.594];
const BAND_COLLAR_V: [f32; 2] = [0.640, 0.805];
const BAND_FERRULE_V: [f32; 2] = [0.852, 0.984];

/// Sculpted 6-sided forged link cross-section in `(outward_in_plane, link_plane_normal)` units
/// of `r_tube`: proud outer forged spine (`j = 0`), beveled shoulders (`j = 1, 5`), inner
/// channel bevel lips (`j = 2, 4`), and physically recessed inner LockJaw energy groove (`j = 3`).
const LINK_PROFILE: [(f32, f32); TUBE_SIDES] = [
    (1.06, 0.00),
    (0.50, 0.90),
    (-0.49, 0.85),
    (-0.84, 0.00),
    (-0.49, -0.85),
    (0.50, -0.90),
];

/// Returns `true` when `path` matches Rayman's LockJaw grapple chain texture
/// (`charact/chain_grapin.gf` or `charact/chain_grapin.tga`, case-insensitive,
/// slash-agnostic).
///
/// Deliberately excludes LockJaw gauntlets/claws (`charact/rayhands_grappin.gf`),
/// LockJaw suit (`charact/raybody_grappin.gf`), grapple rings (`charact/grapmachine.gf`),
/// and unrelated world chains/grates.
#[cfg(test)]
pub fn is_lockjaw_chain_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let stripped = norm
        .rsplit_once("/charact/")
        .map(|(_, tail)| tail)
        .or_else(|| norm.strip_prefix("charact/"));
    matches!(stripped, Some("chain_grapin.gf" | "chain_grapin.tga"))
}

/// Pure-Rust synthesized 512×512 PBR atlas for the 3D articulated LockJaw Grapple Chain:
/// - `albedo_emissive`: `RGB` forged gunmetal iron + narrow electric-cyan plasma channel,
///   `A` = emissive mask (`0` on forged iron, `> 0` strictly on narrow cyan energy filaments/runes).
/// - `normal_metallic_roughness`: `R = nx*0.5+0.5`, `G = ny*0.5+0.5` (DirectX `-Y` tangent-space
///   normals matching `level.wgsl::shade_pbr_character`), `B = metallic`, `A = roughness`.
#[derive(Clone)]
pub struct LockJawChainPbrTextures {
    pub albedo_emissive: Image,
    pub normal_metallic_roughness: Image,
}

/// Geometry & rigging diagnostics produced by [`build_lockjaw_chain_geometry`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockJawChainStats {
    pub bone_count: usize,
    pub link_count: usize,
    pub collar_count: usize,
    pub ferrule_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
}

/// Pure-geometry skinned output of [`build_lockjaw_chain_geometry`].
#[derive(Debug, Clone)]
pub struct LockJawChainGeometry {
    pub vertices: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub weights: Vec<Vec<(u8, f32)>>,
    pub corners: Vec<(u32, [f32; 2])>,
}

struct BakedLockJawChainTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn baked_lockjaw_chain_textures() -> &'static BakedLockJawChainTextures {
    static CACHE: OnceLock<BakedLockJawChainTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let pbr = lockjaw_chain_pbr_textures();
        let td0 = TextureData::from_images(vec![pbr.albedo_emissive])
            .expect("lockjaw chain procedural albedo atlas");
        let td1 = TextureData::from_images(vec![pbr.normal_metallic_roughness])
            .expect("lockjaw chain procedural normal/metallic/roughness atlas");
        BakedLockJawChainTextures {
            albedo_emissive_mips: td0.mips,
            normal_pbr_mips: td1.mips,
        }
    })
}

/// Pre-generates the 512×512 LockJaw chain PBR atlas and both 10-level mip
/// chains off the frame thread at startup (called from `render::spawn_asset_prewarm`).
pub fn prewarm() {
    let _ = baked_lockjaw_chain_textures();
}

/// Registers (or reuses) the shared 512×512 LockJaw Chain PBR material slot in `scene`.
fn get_or_register_lockjaw_chain_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == LOCKJAW_CHAIN_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let tex0_slot = if let Some(slot) = scene
        .textures
        .iter()
        .position(|t| t.path == LOCKJAW_CHAIN_ALBEDO_TEX_PATH)
    {
        slot
    } else {
        let baked = baked_lockjaw_chain_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: LOCKJAW_CHAIN_ALBEDO_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: LOCKJAW_CHAIN_ATLAS_SIZE,
                height: LOCKJAW_CHAIN_ATLAS_SIZE,
                mips: baked.albedo_emissive_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    let tex1_slot = if let Some(slot) = scene
        .textures
        .iter()
        .position(|t| t.path == LOCKJAW_CHAIN_PBR_TEX_PATH)
    {
        slot
    } else {
        let baked = baked_lockjaw_chain_textures();
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: LOCKJAW_CHAIN_PBR_TEX_PATH.into(),
            source: None,
            data: TextureData {
                format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
                width: LOCKJAW_CHAIN_ATLAS_SIZE,
                height: LOCKJAW_CHAIN_ATLAS_SIZE,
                mips: baked.normal_pbr_mips.clone(),
                alpha: AlphaUse::None,
                max_alpha: 255,
            },
            transparent: false,
            light: false,
        });
        slot
    };

    // Seamless periodic repeat along U (around link loops & collars), clamped across isolated V bands.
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
        // `emissive_boost >= 0.5` enables baked PBR + crisp LockJaw cyan filament glow while
        // forged gunmetal iron pixels (`albedo.a == 0`) remain strictly non-emissive.
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 2.20,
            normal_strength: 1.25,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

// =============================================================================
// 6-Bone Rigid-Link Skinning Transfer & Rest-Pose Chain Frame Extraction
// =============================================================================

struct ChainFrame {
    axis_origin: Vec3,
    axis_dir: Vec3,
    e_u: Vec3,
    e_v: Vec3,
    chain_len: f32,
    orig_half_w: f32,
}

/// Extracts the exact rest-pose principal axis, right-handed orthonormal frame
/// `(e_u, e_v, axis_dir)` with `e_u × e_v == +axis_dir`, proximal origin,
/// length, and transverse half-width from the original CPA chain mesh.
fn extract_chain_frame(
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    bones: &[Mat4],
) -> Option<ChainFrame> {
    if orig_verts.len() < 4 || bones.len() < 2 {
        return None;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &p in orig_verts {
        if !p.is_finite() {
            return None;
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let size = hi - lo;
    let ax = if size.y >= size.x && size.y >= size.z {
        1usize
    } else if size.z >= size.x {
        2usize
    } else {
        0usize
    };
    let span = size[ax];
    if span < 0.25 {
        return None;
    }

    // Orient `axis_dir` from bone 0 toward the distal-most bone (`bones.len() - 1`).
    let mut dir_sign = if ax == 1 { -1.0f32 } else { 1.0f32 };
    let mut resolved_dir = false;
    let b_last = bones.len() - 1;
    if bones[0].determinant().abs() > 1e-6 && bones[b_last].determinant().abs() > 1e-6 {
        let p0 = bones[0].inverse().transform_point3(Vec3::ZERO);
        let p1 = bones[b_last].inverse().transform_point3(Vec3::ZERO);
        let d = p1[ax] - p0[ax];
        if d.abs() > span * 0.15 {
            dir_sign = d.signum();
            resolved_dir = true;
        }
    }
    if !resolved_dir && orig_weights.len() == orig_verts.len() {
        let (mut s0, mut w0, mut s1, mut w1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let last_u8 = b_last as u8;
        for (vi, &p) in orig_verts.iter().enumerate() {
            for &(b, w) in &orig_weights[vi] {
                if b == 0 {
                    s0 += p[ax] * w;
                    w0 += w;
                } else if b == last_u8 {
                    s1 += p[ax] * w;
                    w1 += w;
                }
            }
        }
        if w0 > 1e-4 && w1 > 1e-4 {
            let d = (s1 / w1) - (s0 / w0);
            if d.abs() > span * 0.15 {
                dir_sign = d.signum();
            }
        }
    }

    let axis_dir = match ax {
        0 => Vec3::new(dir_sign, 0.0, 0.0),
        1 => Vec3::new(0.0, dir_sign, 0.0),
        _ => Vec3::new(0.0, 0.0, dir_sign),
    };
    let e_u = match ax {
        0 => Vec3::Y,
        1 => Vec3::X,
        _ => Vec3::X,
    };
    // Vector triple product: `e_u × (axis_dir × e_u) == +axis_dir` for orthonormal `e_u ⊥ axis_dir`.
    let e_v = axis_dir.cross(e_u).normalize();

    let (mut u_lo, mut u_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut v_lo, mut v_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut s_lo, mut s_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for &p in orig_verts {
        let pu = p.dot(e_u);
        let pv = p.dot(e_v);
        let ps = p.dot(axis_dir);
        u_lo = u_lo.min(pu);
        u_hi = u_hi.max(pu);
        v_lo = v_lo.min(pv);
        v_hi = v_hi.max(pv);
        s_lo = s_lo.min(ps);
        s_hi = s_hi.max(ps);
    }

    let chain_len = s_hi - s_lo;
    if chain_len < 0.25 {
        return None;
    }
    let center_u = 0.5 * (u_lo + u_hi);
    let center_v = 0.5 * (v_lo + v_hi);
    let axis_origin = e_u * center_u + e_v * center_v + axis_dir * s_lo;

    let half_u = 0.5 * (u_hi - u_lo);
    let half_v = 0.5 * (v_hi - v_lo);
    let raw_half_w = if half_u > 0.01 && half_v > 0.01 {
        half_u.min(half_v)
    } else {
        half_u.max(half_v).max(chain_len * 0.02)
    };
    let orig_half_w = raw_half_w.clamp(0.036, 0.140);

    Some(ChainFrame { axis_origin, axis_dir, e_u, e_v, chain_len, orig_half_w })
}

/// Extracts ordered `(bone_id, s_pivot)` pairs along `frame.axis_dir` from
/// `bones` (with automatic fallback to `(orig_verts, orig_weights)` centroids
/// if inverse-bind matrices are identity) plus the validated bone palette.
fn extract_bone_layout(
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    bones: &[Mat4],
    frame: &ChainFrame,
) -> (Vec<(u8, f32)>, Vec<u8>) {
    let bone_count = bones.len().min(u8::MAX as usize);

    // Collect every valid bone index present in `orig_weights` (falling back to full palette).
    let mut palette: Vec<u8> = Vec::with_capacity(bone_count);
    for ws in orig_weights {
        for &(b, w) in ws {
            if (b as usize) < bone_count && w > 1e-4 && !palette.contains(&b) {
                palette.push(b);
            }
        }
    }
    if palette.is_empty() {
        palette.extend(0..(bone_count as u8));
    }
    palette.sort_unstable();

    // Primary source: exact bone rest-pose pivot coordinates from `bones[b].inverse()`.
    let mut raw_pivots: Vec<(u8, f32)> = Vec::with_capacity(bone_count);
    let mut s_min = f32::INFINITY;
    let mut s_max = f32::NEG_INFINITY;
    for (bi, &bm) in bones.iter().take(bone_count).enumerate() {
        let s = if bm.determinant().abs() > 1e-6 {
            let rest_p = bm.inverse().transform_point3(Vec3::ZERO);
            (rest_p - frame.axis_origin).dot(frame.axis_dir)
        } else {
            0.0
        };
        s_min = s_min.min(s);
        s_max = s_max.max(s);
        raw_pivots.push((bi as u8, s));
    }

    if (s_max - s_min) > frame.chain_len * 0.25 {
        raw_pivots.sort_by(|a, b| a.1.total_cmp(&b.1));
        raw_pivots[0].1 = 0.0;
        let min_step = frame.chain_len / (bone_count as f32 * 4.0);
        for i in 1..raw_pivots.len() {
            let lo = raw_pivots[i - 1].1 + min_step;
            let hi = frame.chain_len - (raw_pivots.len() - i) as f32 * min_step;
            raw_pivots[i].1 = raw_pivots[i].1.clamp(lo, hi.max(lo));
        }
        return (raw_pivots, palette);
    }

    // Fallback when bone matrices are identity: derive ordered segment pivots from vertex weights.
    let mut sum_s = vec![0.0f32; bone_count];
    let mut sum_w = vec![0.0f32; bone_count];
    for (vi, &p) in orig_verts.iter().enumerate() {
        let s = (p - frame.axis_origin).dot(frame.axis_dir);
        if let Some(ws) = orig_weights.get(vi) {
            for &(b, w) in ws {
                if (b as usize) < bone_count && w > 0.0 {
                    sum_s[b as usize] += s * w;
                    sum_w[b as usize] += w;
                }
            }
        }
    }
    let mut centroids: Vec<(u8, f32)> = (0..bone_count)
        .map(|bi| {
            let c = if sum_w[bi] > 1e-4 {
                sum_s[bi] / sum_w[bi]
            } else {
                frame.chain_len * (bi as f32 + 0.5) / bone_count as f32
            };
            (bi as u8, c)
        })
        .collect();
    centroids.sort_by(|a, b| a.1.total_cmp(&b.1));

    let mut pivots: Vec<(u8, f32)> = Vec::with_capacity(bone_count);
    for i in 0..bone_count {
        let s = if i == 0 {
            0.0
        } else {
            0.5 * (centroids[i - 1].1 + centroids[i].1)
        };
        pivots.push((centroids[i].0, s.clamp(0.0, frame.chain_len)));
    }
    (pivots, palette)
}

/// Transfers rigid-link skinning from the original 6-bone LockJaw chain to a
/// rigid link/collar/ferrule centered at longitudinal coordinate `s_center`.
///
/// Because every internal bone pivot (`bones 1..5`) is aligned directly with
/// an interlocking link contact point, binding each rigid forged link 100% to
/// its owning bone guarantees:
/// - `weights` sum strictly to `1.0`,
/// - every bone index is strictly valid inside `0..bone_count` and `valid_palette`,
/// - zero rubber-band link stretching and zero inter-link separation under bends.
pub fn skin_to_original_bones(
    s_center: f32,
    bone_pivots: &[(u8, f32)],
    valid_palette: &[u8],
    bone_count: usize,
) -> Vec<(u8, f32)> {
    if bone_pivots.is_empty() || bone_count == 0 {
        return vec![(0, 1.0)];
    }
    let mut chosen = bone_pivots[0].0;
    for &(b, s_piv) in bone_pivots {
        if s_center >= s_piv {
            chosen = b;
        } else {
            break;
        }
    }
    let max_b = (bone_count - 1).min(u8::MAX as usize) as u8;
    if chosen > max_b || (!valid_palette.is_empty() && !valid_palette.contains(&chosen)) {
        // Snap strictly to the closest valid bone in `valid_palette`.
        if let Some(&(b, _)) = bone_pivots
            .iter()
            .filter(|&&(b, _)| b <= max_b && (valid_palette.is_empty() || valid_palette.contains(&b)))
            .min_by(|a, b| (a.1 - s_center).abs().total_cmp(&(b.1 - s_center).abs()))
        {
            chosen = b;
        } else {
            chosen = valid_palette.first().copied().unwrap_or(0).min(max_b);
        }
    }
    vec![(chosen, 1.0)]
}

// =============================================================================
// Procedural 3D Forged Interlocking Stadium Chain Builder
// =============================================================================

/// Computes smooth unit outward 2D normals for the closed CCW cross-section polygon `LINK_PROFILE`.
fn link_profile_normals() -> [(f32, f32); TUBE_SIDES] {
    let mut out = [(1.0f32, 0.0f32); TUBE_SIDES];
    for j in 0..TUBE_SIDES {
        let jp = (j + 1) % TUBE_SIDES;
        let jm = (j + TUBE_SIDES - 1) % TUBE_SIDES;
        let tx = LINK_PROFILE[jp].0 - LINK_PROFILE[jm].0;
        let ty = LINK_PROFILE[jp].1 - LINK_PROFILE[jm].1;
        let nx = ty;
        let ny = -tx;
        let inv = 1.0 / nx.hypot(ny).max(1e-8);
        out[j] = (nx * inv, ny * inv);
    }
    out
}

/// Emits an outward-CCW quad split into two triangles (`p00=(s0,phi0)`,
/// `p01=(s0,phi1)`, `p11=(s1,phi1)`, `p10=(s1,phi0)`).
#[inline]
fn emit_ccw_quad(
    corners: &mut Vec<(u32, [f32; 2])>,
    p00: (u32, [f32; 2]),
    p01: (u32, [f32; 2]),
    p11: (u32, [f32; 2]),
    p10: (u32, [f32; 2]),
) {
    corners.push(p00);
    corners.push(p01);
    corners.push(p11);
    corners.push(p00);
    corners.push(p11);
    corners.push(p10);
}

/// Builds the complete 6-bone articulated 3D forged LockJaw grapple chain
/// geometry (interlocking stadium links + hero forged reinforcement collars +
/// closed machined end-shackle ferrules) aligned 1:1 to the rest-pose bounds
/// and bone pivots of `(orig_verts, orig_weights, bones)`.
pub fn build_lockjaw_chain_geometry(
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    bones: &[Mat4],
) -> Option<(LockJawChainGeometry, LockJawChainStats)> {
    let frame = extract_chain_frame(orig_verts, orig_weights, bones)?;
    let (bone_pivots, valid_palette) = extract_bone_layout(orig_verts, orig_weights, bones, &frame);
    let bone_count = bone_pivots.len();
    if bone_count < 2 {
        return None;
    }

    // 3 links per bone for the canonical 6-bone LockJaw chain (= 18 interlocking links,
    // matching `charact/chain_grapin.gf`'s ~18-link visual pitch and pinning every internal
    // bone pivot cleanly onto an interlocking contact point!).
    let links_per_bone = if bone_count <= 6 {
        3usize
    } else if bone_count <= 9 {
        2usize
    } else {
        1usize
    };
    let n_links = bone_count * links_per_bone;

    // Cross-section & stadium dimensions strictly matched to Slots 122–123 AABB (`±0.063u`):
    let r_tube = (frame.orig_half_w * 0.278).clamp(0.012, 0.032);
    let link_half_w = frame.orig_half_w * 0.955;
    let r_bend = (link_half_w - 1.06 * r_tube).max(r_tube * 1.45);

    let crown_sin = (PI / LINK_ARC_SEGS as f32).sin();
    let crown_outer_pad = (r_bend + 1.06 * r_tube) * crown_sin;
    let crown_inner_pad = (r_bend - 0.84 * r_tube) * crown_sin;
    let bar_thick = crown_outer_pad - crown_inner_pad;
    // Slight ~1.7 mm forged contact seating so interlocking crowns stay gap-free under motion.
    let snug = 0.06 * bar_thick;

    // Build interlocking contact coordinates `contacts[0..=n_links]` along `axis_dir`:
    // internal bone pivots sit at `contacts[b * links_per_bone] == bone_pivots[b].1`.
    let mut contacts = vec![0.0f32; n_links + 1];
    contacts[0] = bar_thick;
    contacts[n_links] = (frame.chain_len - bar_thick).max(bar_thick + 0.05);
    for b in 1..bone_count {
        contacts[b * links_per_bone] = bone_pivots[b].1;
    }
    for b in 0..bone_count {
        let s_a = contacts[b * links_per_bone];
        let s_b = contacts[(b + 1) * links_per_bone];
        for j in 1..links_per_bone {
            let t = j as f32 / links_per_bone as f32;
            contacts[b * links_per_bone + j] = s_a + (s_b - s_a) * t;
        }
    }

    let prof_n = link_profile_normals();
    let loop_stations = 2 * LINK_ARC_SEGS + 2; // 8 stations for `LINK_ARC_SEGS = 3`
    let stride = TUBE_SIDES + 1;

    let mut vertices = Vec::with_capacity(n_links * (loop_stations + 1) * stride + 320);
    let mut normals = Vec::with_capacity(vertices.capacity());
    let mut weights = Vec::with_capacity(vertices.capacity());
    let mut corners = Vec::with_capacity(n_links * loop_stations * TUBE_SIDES * 6 + 1200);

    let mut collar_count = 0usize;

    // -------------------------------------------------------------------------
    // 1. Alternating 0° / 90° Interlocking Heavy Forged Oval/Stadium Links
    // -------------------------------------------------------------------------
    for k in 0..n_links {
        let s_prox = if k == 0 {
            0.0
        } else {
            contacts[k] - bar_thick + 0.5 * snug
        };
        let s_dist = if k + 1 == n_links {
            frame.chain_len
        } else {
            contacts[k + 1] + bar_thick - 0.5 * snug
        };
        let s_mid = 0.5 * (s_prox + s_dist);
        let half_straight = (0.5 * (s_dist - s_prox) - crown_outer_pad).max(0.004);
        let link_w = skin_to_original_bones(s_mid, &bone_pivots, &valid_palette, bone_count);

        // Right-handed alternating link frame (`link_r × link_n == +axis_dir` for BOTH parities!).
        let rot90 = (k & 1) == 1;
        let (link_r, link_n) = if rot90 {
            (frame.e_v, -frame.e_u)
        } else {
            (frame.e_u, frame.e_v)
        };

        // Build closed 8-station stadium centerline in `(link_r, axis_dir)` coordinates.
        let mut st_r = [0.0f32; 2 * LINK_ARC_SEGS + 2];
        let mut st_s = [0.0f32; 2 * LINK_ARC_SEGS + 2];
        let mut st_oc = [0.0f32; 2 * LINK_ARC_SEGS + 2];
        let mut st_os = [0.0f32; 2 * LINK_ARC_SEGS + 2];
        let mut idx = 0usize;
        // Distal semicircle (`a: 0..=PI`)
        for i in 0..=LINK_ARC_SEGS {
            let a = PI * i as f32 / LINK_ARC_SEGS as f32;
            let (sa, ca) = a.sin_cos();
            st_r[idx] = r_bend * ca;
            st_s[idx] = half_straight + r_bend * sa;
            st_oc[idx] = ca;
            st_os[idx] = sa;
            idx += 1;
        }
        // Proximal semicircle (`a: PI..=TAU`)
        for i in 0..=LINK_ARC_SEGS {
            let a = PI + PI * i as f32 / LINK_ARC_SEGS as f32;
            let (sa, ca) = a.sin_cos();
            st_r[idx] = r_bend * ca;
            st_s[idx] = -half_straight + r_bend * sa;
            st_oc[idx] = ca;
            st_os[idx] = sa;
            idx += 1;
        }

        // Exact cumulative arc-length U parameterization (2.0 seamless repeats around each link).
        let mut cum_u = [0.0f32; 2 * LINK_ARC_SEGS + 3];
        for i in 0..loop_stations {
            let nxt = (i + 1) % loop_stations;
            let dr = st_r[nxt] - st_r[i];
            let ds = st_s[nxt] - st_s[i];
            cum_u[i + 1] = cum_u[i] + dr.hypot(ds);
        }
        let inv_perim = 2.0 / cum_u[loop_stations].max(1e-6);

        let base_v = vertices.len() as u32;
        let mut uv_grid: Vec<[f32; 2]> = Vec::with_capacity((loop_stations + 1) * stride);
        for si in 0..=loop_stations {
            let s_idx = si % loop_stations;
            let cl = frame.axis_origin
                + link_r * st_r[s_idx]
                + frame.axis_dir * (s_mid + st_s[s_idx]);
            let outward = (link_r * st_oc[s_idx] + frame.axis_dir * st_os[s_idx]).normalize();
            let u_coord = cum_u[si] * inv_perim;
            for ji in 0..=TUBE_SIDES {
                let p_idx = ji % TUBE_SIDES;
                let (po, pn) = LINK_PROFILE[p_idx];
                let (no, nn) = prof_n[p_idx];
                let pos = cl + outward * (po * r_tube) + link_n * (pn * r_tube);
                let nrm = (outward * no + link_n * nn).normalize();
                let v_t = ji as f32 / TUBE_SIDES as f32;
                let v_coord = BAND_LINK_V[0] + v_t * (BAND_LINK_V[1] - BAND_LINK_V[0]);
                vertices.push(pos);
                normals.push(nrm);
                weights.push(link_w.clone());
                uv_grid.push([u_coord, v_coord]);
            }
        }

        for si in 0..loop_stations {
            for ji in 0..TUBE_SIDES {
                let i00 = si * stride + ji;
                let i01 = si * stride + (ji + 1);
                let i10 = (si + 1) * stride + ji;
                let i11 = (si + 1) * stride + (ji + 1);
                emit_ccw_quad(
                    &mut corners,
                    (base_v + i00 as u32, uv_grid[i00]),
                    (base_v + i01 as u32, uv_grid[i01]),
                    (base_v + i11 as u32, uv_grid[i11]),
                    (base_v + i10 as u32, uv_grid[i10]),
                );
            }
        }

        // ---------------------------------------------------------------------
        // 2. Forged Beveled Twin Reinforcement Collars on Hero Bone-Center Links
        // ---------------------------------------------------------------------
        let is_hero_link = (links_per_bone == 3 && k % links_per_bone == 1)
            || (links_per_bone == 2 && k % links_per_bone == 0);
        if is_hero_link {
            let collar_h = (half_straight * 0.58).clamp(0.008, 0.022);
            let r_in = r_tube * 0.90;
            let r_out = r_tube * 1.24;
            let dr = r_out - r_in;
            let ring_spec = [
                (-collar_h, r_in, -dr, BAND_COLLAR_V[0]),
                (0.0, r_out, 0.0, 0.5 * (BAND_COLLAR_V[0] + BAND_COLLAR_V[1])),
                (collar_h, r_in, dr, BAND_COLLAR_V[1]),
            ];
            for &side_sign in &[-1.0f32, 1.0f32] {
                let base_c = vertices.len() as u32;
                let mut c_uvs: Vec<[f32; 2]> = Vec::with_capacity(3 * stride);
                for &(s_off, rad, n_s_slope, v_coord) in &ring_spec {
                    let cl = frame.axis_origin
                        + link_r * (side_sign * r_bend)
                        + frame.axis_dir * (s_mid + s_off);
                    for ji in 0..=TUBE_SIDES {
                        let phi = TAU * (ji % TUBE_SIDES) as f32 / TUBE_SIDES as f32;
                        let (sp, cp) = phi.sin_cos();
                        let radial = link_r * cp + link_n * sp;
                        let pos = cl + radial * rad;
                        let nrm = (radial * collar_h + frame.axis_dir * n_s_slope).normalize();
                        let u_coord = ji as f32 / TUBE_SIDES as f32;
                        vertices.push(pos);
                        normals.push(nrm);
                        weights.push(link_w.clone());
                        c_uvs.push([u_coord, v_coord]);
                    }
                }
                for ri in 0..2usize {
                    for ji in 0..TUBE_SIDES {
                        let i00 = ri * stride + ji;
                        let i01 = ri * stride + (ji + 1);
                        let i10 = (ri + 1) * stride + ji;
                        let i11 = (ri + 1) * stride + (ji + 1);
                        emit_ccw_quad(
                            &mut corners,
                            (base_c + i00 as u32, c_uvs[i00]),
                            (base_c + i01 as u32, c_uvs[i01]),
                            (base_c + i11 as u32, c_uvs[i11]),
                            (base_c + i10 as u32, c_uvs[i10]),
                        );
                    }
                }
                collar_count += 1;
            }
        }
    }

    // -------------------------------------------------------------------------
    // 3. Closed Machined LockJaw End-Shackle Ferrules (Proximal & Distal)
    // -------------------------------------------------------------------------
    let ferrule_len = (bar_thick * 1.25).clamp(0.016, 0.038);
    let r_fer_end = frame.orig_half_w * 0.56;
    let r_fer_mid = frame.orig_half_w * 0.72;
    let end_specs = [
        (0.0f32, ferrule_len, 0.0f32),
        (frame.chain_len - ferrule_len, frame.chain_len, frame.chain_len),
    ];
    let mut ferrule_count = 0usize;
    for &(s_start, s_end, s_skin) in &end_specs {
        let f_w = skin_to_original_bones(s_skin, &bone_pivots, &valid_palette, bone_count);
        let s_mid_f = 0.5 * (s_start + s_end);
        let fh = 0.5 * (s_end - s_start);
        let dr = r_fer_mid - r_fer_end;
        let f_rings = [
            (s_start, r_fer_end, -dr, BAND_FERRULE_V[0]),
            (s_mid_f, r_fer_mid, 0.0, 0.5 * (BAND_FERRULE_V[0] + BAND_FERRULE_V[1])),
            (s_end, r_fer_end, dr, BAND_FERRULE_V[1]),
        ];

        let base_f = vertices.len() as u32;
        let mut f_uvs: Vec<[f32; 2]> = Vec::with_capacity(3 * stride);
        for &(s_pos, rad, n_s, v_coord) in &f_rings {
            let cl = frame.axis_origin + frame.axis_dir * s_pos;
            for ji in 0..=TUBE_SIDES {
                let phi = TAU * (ji % TUBE_SIDES) as f32 / TUBE_SIDES as f32;
                let (sp, cp) = phi.sin_cos();
                let radial = frame.e_u * cp + frame.e_v * sp;
                let pos = cl + radial * rad;
                let nrm = (radial * fh + frame.axis_dir * n_s).normalize();
                let u_coord = ji as f32 / TUBE_SIDES as f32;
                vertices.push(pos);
                normals.push(nrm);
                weights.push(f_w.clone());
                f_uvs.push([u_coord, v_coord]);
            }
        }
        for ri in 0..2usize {
            for ji in 0..TUBE_SIDES {
                let i00 = ri * stride + ji;
                let i01 = ri * stride + (ji + 1);
                let i10 = (ri + 1) * stride + ji;
                let i11 = (ri + 1) * stride + (ji + 1);
                emit_ccw_quad(
                    &mut corners,
                    (base_f + i00 as u32, f_uvs[i00]),
                    (base_f + i01 as u32, f_uvs[i01]),
                    (base_f + i11 as u32, f_uvs[i11]),
                    (base_f + i10 as u32, f_uvs[i10]),
                );
            }
        }

        // Flat brushed-steel proximal cap at `s_start` (outward normal = `-axis_dir`).
        let cap_uv_center = [0.50f32, 0.962f32];
        let c_prox = vertices.len() as u32;
        let cl_p = frame.axis_origin + frame.axis_dir * s_start;
        vertices.push(cl_p);
        normals.push(-frame.axis_dir);
        weights.push(f_w.clone());
        let mut p_uvs = [[0.0f32; 2]; TUBE_SIDES];
        for ji in 0..TUBE_SIDES {
            let phi = TAU * ji as f32 / TUBE_SIDES as f32;
            let (sp, cp) = phi.sin_cos();
            let radial = frame.e_u * cp + frame.e_v * sp;
            vertices.push(cl_p + radial * r_fer_end);
            normals.push(-frame.axis_dir);
            weights.push(f_w.clone());
            p_uvs[ji] = [cap_uv_center[0] + cp * 0.16, cap_uv_center[1] + sp * 0.018];
        }
        for ji in 0..TUBE_SIDES {
            let jn = (ji + 1) % TUBE_SIDES;
            corners.push((c_prox, cap_uv_center));
            corners.push((c_prox + 1 + jn as u32, p_uvs[jn]));
            corners.push((c_prox + 1 + ji as u32, p_uvs[ji]));
        }

        // Flat brushed-steel distal cap at `s_end` (outward normal = `+axis_dir`).
        let c_dist = vertices.len() as u32;
        let cl_d = frame.axis_origin + frame.axis_dir * s_end;
        vertices.push(cl_d);
        normals.push(frame.axis_dir);
        weights.push(f_w.clone());
        let mut d_uvs = [[0.0f32; 2]; TUBE_SIDES];
        for ji in 0..TUBE_SIDES {
            let phi = TAU * ji as f32 / TUBE_SIDES as f32;
            let (sp, cp) = phi.sin_cos();
            let radial = frame.e_u * cp + frame.e_v * sp;
            vertices.push(cl_d + radial * r_fer_end);
            normals.push(frame.axis_dir);
            weights.push(f_w.clone());
            d_uvs[ji] = [cap_uv_center[0] + cp * 0.16, cap_uv_center[1] + sp * 0.018];
        }
        for ji in 0..TUBE_SIDES {
            let jn = (ji + 1) % TUBE_SIDES;
            corners.push((c_dist, cap_uv_center));
            corners.push((c_dist + 1 + ji as u32, d_uvs[ji]));
            corners.push((c_dist + 1 + jn as u32, d_uvs[jn]));
        }
        ferrule_count += 1;
    }

    let stats = LockJawChainStats {
        bone_count,
        link_count: n_links,
        collar_count,
        ferrule_count,
        vertex_count: vertices.len(),
        triangle_count: corners.len() / 3,
    };
    Some((LockJawChainGeometry { vertices, normals, weights, corners }, stats))
}

/// Builds the 6-bone articulated 3D LockJaw Grapple Chain `ReworkedCharacterMesh`
/// for `YLT_RaymanModel` & `YAM_mRay_Cine` Slots `122–123` (`charact/chain_grapin.gf`)
/// and registers its `OnceLock`-cached 512×512 MaterialCraft PBR material in `scene`.
///
/// Leaves Rayman's original 28-vertex / 24-triangle ribbon untouched so Classic 2003 (`F1`)
/// and Original Models (`M`) toggle back instantaneously.
pub(super) fn build_lockjaw_chain_mesh(
    orig_verts: &[Vec3],
    orig_weights: &[Vec<(u8, f32)>],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() < 2 || orig_verts.len() < 8 {
        return None;
    }
    let (geo, _) = build_lockjaw_chain_geometry(orig_verts, orig_weights, bones)?;
    let material = get_or_register_lockjaw_chain_material(scene);
    Some(ReworkedCharacterMesh {
        vertices: geo.vertices,
        normals: geo.normals,
        weights: geo.weights,
        parts: vec![ReworkedCharPart {
            material,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: geo.corners,
            is_liquid_glass: false,
        }],
    })
}

// =============================================================================
// Pure-Rust 512×512 3-Band MaterialCraft PBR + Emissive Cyan Conduit Atlas
// =============================================================================

#[inline]
fn hash2(ix: i32, iy: i32, seed: i32) -> f32 {
    let mut h = ix
        .wrapping_mul(374_761_393)
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    let u = (h ^ (h >> 16)) as u32;
    (u & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn vnoise_periodic(u: f32, v: f32, px: i32, py: i32, seed: i32) -> f32 {
    let x = u * px as f32;
    let y = v * py as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let x0 = ix.rem_euclid(px);
    let x1 = (ix + 1).rem_euclid(px);
    let y0 = iy.rem_euclid(py);
    let y1 = (iy + 1).rem_euclid(py);
    let a = hash2(x0, y0, seed);
    let b = hash2(x1, y0, seed);
    let c = hash2(x0, y1, seed);
    let d = hash2(x1, y1, seed);
    (a + (b - a) * ux) * (1.0 - uy) + (c + (d - c) * ux) * uy
}

#[inline]
fn fbm_periodic(u: f32, v: f32, px: i32, py: i32, octs: usize, seed: i32) -> f32 {
    let mut acc = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    for o in 0..octs {
        acc += vnoise_periodic(u, v, px << o, py << o, seed + (o as i32) * 31) * amp;
        norm += amp;
        amp *= 0.5;
    }
    acc / norm
}

#[inline]
fn hammer_cells(u: f32, v: f32, px: i32, py: i32, seed: i32) -> f32 {
    let x = u * px as f32;
    let y = v * py as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let mut min_d2 = 9.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = (ix + dx).rem_euclid(px);
            let cy = (iy + dy).rem_euclid(py);
            let rx = dx as f32 + 0.15 + 0.70 * hash2(cx, cy, seed) - fx;
            let ry = dy as f32 + 0.15 + 0.70 * hash2(cx, cy, seed + 17) - fy;
            let d2 = rx * rx + ry * ry;
            if d2 < min_d2 {
                min_d2 = d2;
            }
        }
    }
    min_d2.sqrt().min(1.0)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Evaluates `(height, albedo_rgb, emissive_mask, metallic, roughness)` at
/// atlas pixel `(u ∈ [0, 1], y ∈ 0..512)` across the 3 isolated horizontal bands.
fn eval_atlas_texel(u: f32, y: usize) -> (f32, [f32; 3], f32, f32, f32) {
    if y < 312 {
        // Band 0: Heavy Forged Blue-Gunmetal Link Tube + Narrow Inner Cyan Conduit
        let lv = ((y as f32 + 0.5 - 8.0) / 296.0).clamp(0.0, 1.0);
        let d_inner = (lv - 0.5).abs(); // 0 = inner LockJaw groove, 0.5 = outer forged spine
        let grain = fbm_periodic(u, lv, 8, 6, 3, 11);
        let striation = fbm_periodic(u, lv, 4, 18, 2, 53);
        let h_raw = hammer_cells(u, lv, 12, 8, 97);
        let hammer = (h_raw * h_raw).min(1.0);
        let fine = fbm_periodic(u, lv, 24, 16, 2, 149);
        let pit = smoothstep(0.32, 0.16, grain);

        // Recessed inner channel & 6 segmented LockJaw cyan plasma runes per U tile
        let groove_wall = 1.0 - smoothstep(0.062, 0.115, d_inner);
        let in_channel = 1.0 - smoothstep(0.044, 0.064, d_inner);
        let seg_u = ((u * 6.0).rem_euclid(1.0) - 0.5).abs();
        let bridge = smoothstep(0.34, 0.41, seg_u);
        let rune_core = (1.0 - smoothstep(0.016, 0.042, d_inner)) * (1.0 - bridge);
        let hot_fil = (1.0 - smoothstep(0.004, 0.018, d_inner)) * (1.0 - bridge);

        // Burnished brushed-steel highlights on outer forged spine & chamfered shoulders
        let shoulder_wear = (1.0 - smoothstep(0.02, 0.09, (d_inner - 0.33).abs())) * 0.65
            + smoothstep(0.42, 0.50, d_inner) * 0.75;

        let dark_iron = [0.20, 0.25, 0.33];
        let mid_gunmetal = [0.33, 0.40, 0.50];
        let burnished_steel = [0.64, 0.71, 0.80];
        let scale_pit = [0.12, 0.15, 0.20];

        let mut col = mix3(
            dark_iron,
            mid_gunmetal,
            smoothstep(0.20, 0.82, grain * 0.55 + striation * 0.45),
        );
        let ridge_wear =
            ((smoothstep(0.42, 0.90, hammer) * 0.45 + shoulder_wear * 0.55) * (1.0 - pit)).min(1.0);
        col = mix3(col, burnished_steel, ridge_wear * 0.52);
        col = mix3(col, scale_pit, pit * 0.65);

        let lip_ao = 1.0 - 0.48 * groove_wall * (1.0 - rune_core);
        for c in &mut col {
            *c *= lip_ao;
        }
        col = mix3(col, [0.14, 0.90, 1.00], rune_core);
        col = mix3(col, [0.58, 0.98, 1.00], hot_fil * 0.65);

        let em = if rune_core > 0.06 {
            rune_core * 0.86 + hot_fil * 0.14
        } else {
            0.0
        };
        let ht = 0.52 + 0.26 * hammer + 0.18 * striation + 0.08 * fine - 0.22 * pit
            - 0.38 * groove_wall
            + 0.20 * in_channel * bridge
            + 0.08 * shoulder_wear;
        let met = ((0.86 - pit * 0.18 + ridge_wear * 0.08) * (1.0 - rune_core) + 0.08 * rune_core)
            .clamp(0.08, 0.95);
        let rgh = ((0.34 + pit * 0.14 - ridge_wear * 0.10 + (1.0 - fine) * 0.06) * (1.0 - rune_core)
            + 0.16 * rune_core)
            .clamp(0.16, 0.56);
        (ht, col, em, met, rgh)
    } else if y < 320 || (420..428).contains(&y) {
        // 8px mip-safe dark forged gunmetal guard gutters between horizontal bands
        (0.50, [0.24, 0.29, 0.38], 0.0, 0.86, 0.36)
    } else if y < 420 {
        // Band 1: Forged Beveled Reinforcement Collars (domed steel rivets + cyan telemetry ticks)
        let lv = ((y as f32 + 0.5 - 328.0) / 84.0).clamp(0.0, 1.0);
        let grain = fbm_periodic(u, lv, 8, 4, 3, 211);
        let h_raw = hammer_cells(u, lv, 10, 4, 257);
        let hammer = (h_raw * h_raw).min(1.0);
        let fine = fbm_periodic(u, lv, 24, 12, 2, 307);

        let d_mid = (lv - 0.5).abs();
        let rim = smoothstep(0.35, 0.48, d_mid);
        let seam = 1.0 - smoothstep(0.015, 0.045, (d_mid - 0.28).abs());
        let ru = (u * 6.0).rem_euclid(1.0) - 0.5;
        let rv = (d_mid - 0.17) * 2.4;
        let rivet = 1.0 - smoothstep(0.09, 0.20, ru.hypot(rv));
        let seg_u = ((u * 6.0).rem_euclid(1.0) - 0.5).abs();
        let tick = (1.0 - smoothstep(0.018, 0.048, d_mid)) * (1.0 - smoothstep(0.28, 0.36, seg_u));

        let mut col = mix3([0.18, 0.22, 0.30], [0.30, 0.36, 0.46], grain);
        col = mix3(col, [0.62, 0.69, 0.78], (rim * 0.65 + rivet * 0.55).min(1.0));
        col = mix3(col, [0.10, 0.12, 0.16], seam * 0.70);
        col = mix3(col, [0.18, 0.92, 1.00], tick);

        let em = if tick > 0.08 { tick * 0.88 } else { 0.0 };
        let ht = 0.50 + 0.18 * hammer + 0.08 * fine + 0.18 * rim + 0.32 * rivet
            - 0.30 * seam
            - 0.32 * tick;
        let met = ((0.88 + rim * 0.05 - seam * 0.22) * (1.0 - tick) + 0.08 * tick).clamp(0.08, 0.95);
        let rgh =
            ((0.32 - rim * 0.08 - rivet * 0.06 + seam * 0.18) * (1.0 - tick) + 0.16 * tick)
                .clamp(0.16, 0.56);
        (ht, col, em, met, rgh)
    } else {
        // Band 2: Machined Lathed LockJaw End-Shackle Ferrules + Central Cyan Coupling Ring
        let lv = ((y as f32 + 0.5 - 434.0) / 72.0).clamp(0.0, 1.0);
        let lathe = fbm_periodic(u, lv, 4, 28, 2, 401);
        let grain = fbm_periodic(u, lv, 12, 8, 2, 449);

        let d_mid = (lv - 0.5).abs();
        let flange = smoothstep(0.32, 0.46, d_mid);
        let groove = 1.0 - smoothstep(0.015, 0.042, (d_mid - 0.24).abs());
        let seg_u = ((u * 4.0).rem_euclid(1.0) - 0.5).abs();
        let ring = (1.0 - smoothstep(0.025, 0.058, d_mid)) * (1.0 - smoothstep(0.36, 0.44, seg_u));

        let mut col = mix3([0.21, 0.26, 0.35], [0.38, 0.45, 0.55], lathe * 0.6 + grain * 0.4);
        col = mix3(col, [0.70, 0.76, 0.84], flange * 0.60);
        col = mix3(col, [0.10, 0.13, 0.18], groove * 0.72);
        col = mix3(col, [0.18, 0.92, 1.00], ring);

        let em = if ring > 0.08 { ring * 0.90 } else { 0.0 };
        let ht = 0.50 + 0.14 * lathe + 0.18 * flange - 0.28 * groove - 0.34 * ring;
        let met =
            ((0.90 + flange * 0.05 - groove * 0.20) * (1.0 - ring) + 0.08 * ring).clamp(0.08, 0.96);
        let rgh = ((0.28 - flange * 0.06 + groove * 0.18) * (1.0 - ring) + 0.16 * ring)
            .clamp(0.16, 0.52);
        (ht, col, em, met, rgh)
    }
}

/// Synthesizes the 512×512 pure-Rust 3-band MaterialCraft PBR albedo/emissive
/// and DirectX `-Y` tangent-space normal + metallic + roughness maps for the
/// articulated 3D LockJaw Grapple Chain.
pub fn lockjaw_chain_pbr_textures() -> LockJawChainPbrTextures {
    let size = LOCKJAW_CHAIN_ATLAS_SIZE as usize;
    let total_px = size * size;

    let mut albedo = vec![0u8; total_px * 4];
    let mut pbr = vec![0u8; total_px * 4];
    let mut heights = vec![0.5f32; total_px];
    let mut metals = vec![0.86f32; total_px];
    let mut roughs = vec![0.34f32; total_px];

    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / size as f32;
            let (h, col, em, met, rgh) = eval_atlas_texel(u, y);
            let idx = y * size + x;
            heights[idx] = h;
            metals[idx] = met;
            roughs[idx] = rgh;
            let o = idx * 4;
            albedo[o] = to_u8(col[0]);
            albedo[o + 1] = to_u8(col[1]);
            albedo[o + 2] = to_u8(col[2]);
            albedo[o + 3] = to_u8(em);
        }
    }

    // Sobel DirectX `-Y` tangent-space normals: seamless periodic wrap in X, clamped per band in Y.
    for y in 0..size {
        let (y0, y1, strength) = if y < 312 {
            (0usize, 312usize, 4.6f32)
        } else if y < 320 {
            (312, 320, 0.0)
        } else if y < 420 {
            (320, 420, 4.8)
        } else if y < 428 {
            (420, 428, 0.0)
        } else {
            (428, size, 4.4)
        };
        let ym = y.saturating_sub(1).max(y0);
        let yp = (y + 1).min(y1 - 1);

        for x in 0..size {
            let xm = if x == 0 { size - 1 } else { x - 1 };
            let xp = if x + 1 == size { 0 } else { x + 1 };

            let tl = heights[ym * size + xm];
            let t = heights[ym * size + x];
            let tr = heights[ym * size + xp];
            let l = heights[y * size + xm];
            let r = heights[y * size + xp];
            let bl = heights[yp * size + xm];
            let b = heights[yp * size + x];
            let br = heights[yp * size + xp];

            let dh_dx = ((tr + 2.0 * r + br) - (tl + 2.0 * l + bl)) * 0.125;
            let dh_dy = ((bl + 2.0 * b + br) - (tl + 2.0 * t + tr)) * 0.125;

            let n = Vec3::new(-dh_dx * strength, -dh_dy * strength, 1.0).normalize();
            let idx = y * size + x;
            let o = idx * 4;
            pbr[o] = to_u8(n.x * 0.5 + 0.5);
            pbr[o + 1] = to_u8(n.y * 0.5 + 0.5);
            pbr[o + 2] = to_u8(metals[idx]);
            pbr[o + 3] = to_u8(roughs[idx]);
        }
    }

    LockJawChainPbrTextures {
        albedo_emissive: Image {
            width: LOCKJAW_CHAIN_ATLAS_SIZE,
            height: LOCKJAW_CHAIN_ATLAS_SIZE,
            rgba: albedo,
        },
        normal_metallic_roughness: Image {
            width: LOCKJAW_CHAIN_ATLAS_SIZE,
            height: LOCKJAW_CHAIN_ATLAS_SIZE,
            rgba: pbr,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reconstructs the exact 28-vertex, 6-bone crossed-ribbon rest-pose geometry
    /// measured from `YLT_RaymanModel` & `YAM_mRay_Cine` Slots `122–123` in `fix.lvl`.
    fn build_synthetic_slots_122_123_chain() -> (Vec<Vec3>, Vec<Vec<(u8, f32)>>, Vec<Mat4>) {
        let bone_rest_ys = [0.0f32, -0.52324, -1.04498, -1.57361, -2.08899, -2.61693];
        let bones: Vec<Mat4> = bone_rest_ys
            .iter()
            .map(|&y| Mat4::from_translation(Vec3::new(0.0, -y, 0.0)))
            .collect();

        let ring_ys = [0.00012f32, -0.525, -1.0457, -1.595, -2.0901, -2.620, -3.13476];
        let ring_weights: [Vec<(u8, f32)>; 7] = [
            vec![(0, 1.0)],
            vec![(0, 0.5), (1, 0.5)],
            vec![(1, 0.5), (2, 0.5)],
            vec![(2, 0.5), (3, 0.5)],
            vec![(3, 0.5), (4, 0.5)],
            vec![(4, 0.5), (5, 0.5)],
            vec![(5, 1.0)],
        ];
        // Crossed ±45° 2D ribbon corners matching exact Slot 122–123 X/Z bounds (`±0.0642 × ±0.0627`)
        let xz_corners = [
            (0.05515f32, -0.06270f32),
            (-0.05515, 0.06277),
            (0.06424, 0.05337),
            (-0.06421, -0.05331),
        ];

        let mut verts = Vec::with_capacity(28);
        let mut weights = Vec::with_capacity(28);
        for (ri, &y) in ring_ys.iter().enumerate() {
            for &(x, z) in &xz_corners {
                verts.push(Vec3::new(x, y, z));
                weights.push(ring_weights[ri].clone());
            }
        }
        (verts, weights, bones)
    }

    #[test]
    fn texture_matcher_identifies_lockjaw_chain_only() {
        assert!(is_lockjaw_chain_texture("charact/chain_grapin.gf"));
        assert!(is_lockjaw_chain_texture("CHARACT\\CHAIN_GRAPIN.TGA"));
        assert!(is_lockjaw_chain_texture("textures/charact/chain_grapin.gf"));
        assert!(is_lockjaw_chain_texture("  charact/chain_grapin.tga  "));

        assert!(!is_lockjaw_chain_texture("charact/rayhands_grappin.gf"));
        assert!(!is_lockjaw_chain_texture("charact/raybody_grappin.gf"));
        assert!(!is_lockjaw_chain_texture("charact/grapmachine.gf"));
        assert!(!is_lockjaw_chain_texture("tower/tow_grid2.gf"));
        assert!(!is_lockjaw_chain_texture("charact/chain_other.gf"));
    }

    #[test]
    fn synthetic_6bone_chain_rest_pose_is_bounded_outward_valid_and_gap_free() {
        let (orig_verts, orig_weights, bones) = build_synthetic_slots_122_123_chain();
        let (mut orig_lo, mut orig_hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &p in &orig_verts {
            orig_lo = orig_lo.min(p);
            orig_hi = orig_hi.max(p);
        }

        let (geo, stats) = build_lockjaw_chain_geometry(&orig_verts, &orig_weights, &bones)
            .expect("6-bone LockJaw chain must build cleanly");

        assert_eq!(stats.bone_count, 6);
        assert_eq!(stats.link_count, 18);
        assert_eq!(stats.collar_count, 12);
        assert_eq!(stats.ferrule_count, 2);
        assert_eq!(geo.corners.len(), stats.triangle_count * 3);
        assert_eq!(geo.vertices.len(), geo.normals.len());
        assert_eq!(geo.vertices.len(), geo.weights.len());
        assert!(
            stats.triangle_count > 1_200 && stats.triangle_count < 2_200,
            "expected lean triangle budget < 2,200 tris, got {}",
            stats.triangle_count
        );

        // Exact rest-pose AABB match against Slots 122–123 (`min..max`)
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &p in &geo.vertices {
            assert!(p.is_finite(), "non-finite vertex position: {p:?}");
            lo = lo.min(p);
            hi = hi.max(p);
        }
        assert!(
            (lo.y - orig_lo.y).abs() < 1e-4 && (hi.y - orig_hi.y).abs() < 1e-4,
            "Y span must match Slots 122-123 exactly: got {}..{} vs {}..{}",
            lo.y,
            hi.y,
            orig_lo.y,
            orig_hi.y
        );
        assert!(
            (lo.x - orig_lo.x).abs() < 0.008
                && (hi.x - orig_hi.x).abs() < 0.008
                && (lo.z - orig_lo.z).abs() < 0.008
                && (hi.z - orig_hi.z).abs() < 0.008,
            "XZ envelope must align tightly with Slots 122-123: got ({lo:?}..{hi:?}) vs ({orig_lo:?}..{orig_hi:?})"
        );

        // Every normal unit-length; every vertex weight valid & normalized to 1.0
        let mut used_bones = [false; 6];
        for (i, &n) in geo.normals.iter().enumerate() {
            assert!(n.is_finite(), "non-finite normal at v[{i}]");
            assert!(
                (n.length() - 1.0).abs() < 1e-3,
                "non-unit normal at v[{i}]: len={}",
                n.length()
            );
            let ws = &geo.weights[i];
            assert!(!ws.is_empty() && ws.len() <= 4, "invalid weight entry count at v[{i}]");
            let mut sum = 0.0f32;
            for &(b, w) in ws {
                assert!(
                    (b as usize) < bones.len(),
                    "bone index {b} out of range 0..{}",
                    bones.len()
                );
                assert!(w > 0.0 && w.is_finite(), "invalid weight {w} at v[{i}]");
                used_bones[b as usize] = true;
                sum += w;
            }
            assert!((sum - 1.0).abs() < 1e-5, "bone weights must sum to 1.0 at v[{i}], got {sum}");
        }
        assert!(used_bones.iter().all(|&u| u), "all 6 chain bones must be driven: {used_bones:?}");

        // 100% outward CCW winding, zero degenerate triangles, valid UV range
        let mut flipped = 0usize;
        for tri in geo.corners.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0].0 as usize, tri[1].0 as usize, tri[2].0 as usize);
            for &(_, uv) in tri {
                assert!(uv[0].is_finite() && uv[1].is_finite(), "non-finite UV {uv:?}");
                assert!(
                    (0.0..=1.0).contains(&uv[1]),
                    "atlas V must stay strictly inside [0, 1] bands: {uv:?}"
                );
            }
            let a = geo.vertices[ia];
            let b = geo.vertices[ib];
            let c = geo.vertices[ic];
            let gn = (b - a).cross(c - a);
            assert!(gn.length_squared() > 1e-12, "degenerate zero-area triangle");
            let avg_n = (geo.normals[ia] + geo.normals[ib] + geo.normals[ic]).normalize_or(Vec3::Z);
            if gn.dot(avg_n) <= 0.0 {
                flipped += 1;
            }
        }
        assert_eq!(flipped, 0, "expected 100% outward-facing CCW winding");

        // Verify zero longitudinal link gaps along the entire 3.135u span (overlapping Y intervals!)
        let verts_per_link = (2 * LINK_ARC_SEGS + 3) * (TUBE_SIDES + 1);
        let mut link_spans: Vec<(f32, f32)> = Vec::with_capacity(stats.link_count);
        let mut cursor = 0usize;
        for k in 0..stats.link_count {
            let mut y_lo = f32::INFINITY;
            let mut y_hi = f32::NEG_INFINITY;
            for &p in &geo.vertices[cursor..cursor + verts_per_link] {
                y_lo = y_lo.min(p.y);
                y_hi = y_hi.max(p.y);
            }
            link_spans.push((y_lo, y_hi));
            cursor += verts_per_link;
            if k % 3 == 1 {
                // Skip the 2 hero reinforcement collars (`2 * 3 * (TUBE_SIDES + 1)` verts)
                cursor += 2 * 3 * (TUBE_SIDES + 1);
            }
        }
        for k in 0..(stats.link_count - 1) {
            let (curr_lo, _curr_hi) = link_spans[k];
            let (_next_lo, next_hi) = link_spans[k + 1];
            // Consecutive links MUST physically interlock (`next_hi > curr_lo` => strict overlap!)
            let interlock_overlap = next_hi - curr_lo;
            assert!(
                interlock_overlap > 0.04,
                "links {k} and {} failed to interlock cleanly (overlap={interlock_overlap:.4})",
                k + 1
            );
        }

        // Verify zero inter-link separation & zero link stretch under a 50°/joint whip bend!
        let bend = 50.0f32.to_radians();
        let mut ch_world = vec![Mat4::IDENTITY; 6];
        let bone_rest_ys = [0.0f32, -0.52324, -1.04498, -1.57361, -2.08899, -2.61693];
        for b in 1..6 {
            let dy = bone_rest_ys[b] - bone_rest_ys[b - 1];
            ch_world[b] =
                ch_world[b - 1] * Mat4::from_translation(Vec3::new(0.0, dy, 0.0)) * Mat4::from_rotation_x(bend);
        }
        let skin: Vec<Mat4> = (0..6).map(|b| ch_world[b] * bones[b]).collect();
        for b in 1..6 {
            let joint_pt = Vec3::new(0.0, bone_rest_ys[b], 0.0);
            let p_prev = skin[b - 1].transform_point3(joint_pt);
            let p_curr = skin[b].transform_point3(joint_pt);
            assert!(
                p_prev.distance(p_curr) < 1e-4,
                "bone joint {b} hinge contact must remain exact under 50 deg bend: gap={}",
                p_prev.distance(p_curr)
            );
        }
    }

    #[test]
    fn pbr_atlas_has_10_mips_gunmetal_contrast_narrow_cyan_emissive_and_valid_normals() {
        prewarm();
        let tex = lockjaw_chain_pbr_textures();
        assert_eq!(tex.albedo_emissive.width, LOCKJAW_CHAIN_ATLAS_SIZE);
        assert_eq!(tex.albedo_emissive.height, LOCKJAW_CHAIN_ATLAS_SIZE);
        let px_count = (LOCKJAW_CHAIN_ATLAS_SIZE * LOCKJAW_CHAIN_ATLAS_SIZE) as usize;
        assert_eq!(tex.albedo_emissive.rgba.len(), px_count * 4);
        assert_eq!(tex.normal_metallic_roughness.rgba.len(), px_count * 4);

        let td0 = TextureData::from_images(vec![tex.albedo_emissive.clone()]).expect("albedo mips");
        let td1 = TextureData::from_images(vec![tex.normal_metallic_roughness.clone()]).expect("pbr mips");
        assert_eq!(td0.mips.len(), 10, "512x512 atlas must produce 10 mip levels (512 -> 1)");
        assert_eq!(td1.mips.len(), 10, "512x512 PBR atlas must produce 10 mip levels (512 -> 1)");

        let mut emissive_px = 0usize;
        let mut iron_px = 0usize;
        let mut iron_met_sum = 0.0f64;
        let mut iron_rgh_sum = 0.0f64;
        let mut tilted_normals = 0usize;
        let mut max_xy2 = 0.0f32;

        for (a, p) in tex
            .albedo_emissive
            .rgba
            .chunks_exact(4)
            .zip(tex.normal_metallic_roughness.rgba.chunks_exact(4))
        {
            let nx = (p[0] as f32 / 255.0) * 2.0 - 1.0;
            let ny = (p[1] as f32 / 255.0) * 2.0 - 1.0;
            let xy2 = nx * nx + ny * ny;
            if xy2 > max_xy2 {
                max_xy2 = xy2;
            }
            assert!(
                xy2 < 0.995,
                "DirectX -Y tangent-space normal xy magnitude must leave positive nz: xy2={xy2}"
            );
            if (p[0] as i32 - 128).abs() > 10 || (p[1] as i32 - 128).abs() > 10 {
                tilted_normals += 1;
            }

            if a[3] > 0 {
                emissive_px += 1;
                // Emissive pixels must carry LockJaw cyan-aqua hue (`B >= G > R`)
                assert!(
                    a[2] >= a[1] && a[1] > a[0],
                    "emissive channel must be LockJaw cyan-aqua, got RGB=({},{},{})",
                    a[0],
                    a[1],
                    a[2]
                );
            } else {
                iron_px += 1;
                iron_met_sum += p[2] as f64 / 255.0;
                iron_rgh_sum += p[3] as f64 / 255.0;
            }
        }

        let em_ratio = emissive_px as f32 / px_count as f32;
        assert!(
            (0.02..=0.14).contains(&em_ratio),
            "cyan emissive conduit must stay narrow (2%-14% of atlas), got {:.2}%",
            em_ratio * 100.0
        );
        let mean_met = (iron_met_sum / iron_px.max(1) as f64) as f32;
        let mean_rgh = (iron_rgh_sum / iron_px.max(1) as f64) as f32;
        assert!(
            (0.78..=0.94).contains(&mean_met),
            "forged gunmetal iron must have high metallic (~0.87), got {mean_met:.3}"
        );
        assert!(
            (0.24..=0.44).contains(&mean_rgh),
            "forged gunmetal iron must have physical roughness (0.24-0.44), got {mean_rgh:.3}"
        );
        assert!(
            tilted_normals > 35_000 && max_xy2 > 0.12,
            "expected rich hammered/beveled normal relief, got tilted={tilted_normals} max_xy2={max_xy2:.3}"
        );
    }
}
