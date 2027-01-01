//! High-fidelity Shaders, VFX, Glacial Ice, Animated Ship Flag, Seamless Snowball
//! & Creature Geometry-Fix Pack (`vfx_props`):
//!
//! 1. **Bay #33 — Hoodmonger Blunderbuss Shot (`YAM_CagProjectile`, `sfx/cag_projectil_ad.gf`
//!    & `sfx/cag_projectil2_ad.gf`):** Stage-1 glowing incandescent aerodynamic plasma core +
//!    Stage-2 animated Doppler-wave Mach shock cone, 3 concentric refraction shock rings, and
//!    radial lensing halo (`crystal.wgsl::shade_plasma_core` + `shade_doppler_shot`).
//! 2. **Bay #38 — Hoodlum Ship Flag (`MAT_mFlag`, `mountain/mo_flag02.gf`):** smooth 432-tri
//!    subdivided cloth banner (`assets/ship_flag.obj`) + 2048→1024 Cycles-baked woven magenta
//!    Hoodlum "O" PBR atlas (`assets/ship_flag_{albedo,pbr}.png`) with crisp tattered cutout
//!    and smooth 60+ fps animated cloth wave flutter in `level.wgsl` (zero choppy frame-popping!).
//! 3. **Bay #58 — Ice-Block Globox (`Mic_mIceGlob`, `charact/iceglob.gf`):** Blender-sculpted
//!    chiseled clear glacial ice cube (`assets/ice_block_globox.obj`) + 38 enclosed 3D trapped
//!    air bubbles placed strictly outside Globox's body volume; Stage-1 air bubbles with physical
//!    air-in-ice TIR are refracted together with Globox by the Stage-2 IOR 1.31 glacial ice shell!
//! 4. **Bay #99 — Mansion Mouse (`Mic_mMouse`, `charact/mouse_body.gf` + untextured `part[1]`):**
//!    eliminates Ubisoft's untextured solid-white head blob (`part[1]`), replacing it with a
//!    seamless midnight-blue furred mouse head, cute dark/pink ears, and twin sculpted mirror-glossy
//!    3D eyes with warm amber-olive irises & bright catchlights (100% 6-bone skinned!).
//! 5. **Bay #104 — Flabar (`MAT_mFlabarBase`, untextured `slot 19/35 part[1]` & `slot 17/18`):**
//!    upgrades Flabar's unfinished white placeholder wing-ears and chin flap to smoothly curved
//!    shaggy teal fur & warm spotted hide matching `charact/flab_body.gf` PBR + 3D shell fur.
//! 6. **Bay #105 — Knaaren Shadow Spirit (`Mic_mEvilShadow`, `charact/evilshadow.gf`, 13 bones):**
//!    1-level Loop upres preserving all 13 bones + 512px crisp spectral albedo + ghostly prismatic
//!    RGB dispersion/refraction shader (`crystal.wgsl::shade_ghost_spirit`) + 3 softly waving
//!    short trailing spectral streak ribbons skinned to spine/robe bones (`bone[0]/bone[4]/bone[5]`).
//! 7. **Bay #108 — Giant Rolling Snowball (`SET_mGenSnowBall`, `mountain/snowball.gf`):**
//!    800-tri pole-free organic lumpy octahedral snow-clump sphere with exact per-octant
//!    octahedral `uv0` encoding paired with our 360° Object-Space Triplanar Sparkly Fluffy
//!    SSS Snow Shader in `level.wgsl` (`sss = -2.0`) so snow clumps, bumpy normal relief,
//!    and micro-crystalline glitter roll 100% rigidly with the snowball!
//!
//! **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 meshes
//! whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is disabled.

use std::sync::OnceLock;

use glam::{Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::char_pbr::{char_pbr_spec_for_texture, register_char_pbr_material, upscale_enhanced_albedo};
use super::characters::{MeshPart, ReworkedCharPart, ReworkedCharacterMesh};
use super::hero_subdiv::{subdivide_hero_mesh_iters, HeroSubdivPartInput, SubdivProfile};
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{
    BubbleLook, GlassLook, ModernLook, PbrCharacterOrganicLook, ShockwaveLook,
};

// =============================================================================
// Embedded Blender 5.3 Assets
// =============================================================================

const ICE_BLOCK_OBJ: &str = include_str!("../../assets/ice_block_globox.obj");
const SHIP_FLAG_OBJ: &str = include_str!("../../assets/ship_flag.obj");
const SHIP_FLAG_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/ship_flag_albedo.png");
const SHIP_FLAG_PBR_PNG: &[u8] = include_bytes!("../../assets/ship_flag_pbr.png");

const FLAG_ATLAS_SIZE: u32 = 1024;
pub(crate) const SHIP_FLAG_ALBEDO_TEX_PATH: &str = "procedural/ship_flag_albedo.gf";
const SHIP_FLAG_PBR_TEX_PATH: &str = "procedural/ship_flag_pbr.gf";
const MOUSE_EYE_ALBEDO_TEX_PATH: &str = "procedural/mouse_eye_albedo.gf";
const MOUSE_EYE_PBR_TEX_PATH: &str = "procedural/mouse_eye_pbr.gf";
const VFX_WHITE_TEX_PATH: &str = "procedural/vfx_crystal_white.gf";

// =============================================================================
// Shared OBJ Parser & PNG Decoder
// =============================================================================

struct ParsedObjPart {
    name: String,
    tris: Vec<[(usize, usize, usize); 3]>,
}

struct ParsedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    parts: Vec<ParsedObjPart>,
    lo: Vec3,
    hi: Vec3,
}

fn parse_obj(src: &str) -> ParsedObj {
    let mut positions = Vec::with_capacity(1024);
    let mut normals = Vec::with_capacity(2048);
    let mut uvs = Vec::with_capacity(4096);
    let mut parts: Vec<ParsedObjPart> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("o ") {
            parts.push(ParsedObjPart { name: rest.trim().to_string(), tris: Vec::new() });
            cur = Some(parts.len() - 1);
        } else if let Some(rest) = line.strip_prefix("v ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                let p = Vec3::new(x, y, z);
                lo = lo.min(p);
                hi = hi.max(p);
                positions.push(p);
            }
        } else if let Some(rest) = line.strip_prefix("vn ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) {
                normals.push(Vec3::new(x, y, z).normalize_or(Vec3::Z));
            }
        } else if let Some(rest) = line.strip_prefix("vt ") {
            let mut it = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(u), Some(v)) = (it.next(), it.next()) {
                uvs.push([u, 1.0 - v]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            if cur.is_none() {
                parts.push(ParsedObjPart { name: "default".into(), tris: Vec::new() });
                cur = Some(0);
            }
            let pi = cur.unwrap();
            let mut fv = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let mut segs = tok.split('/');
                let vi = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ti = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                let ni = segs.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                if vi > 0
                    && vi <= positions.len()
                    && ti > 0
                    && ti <= uvs.len()
                    && ni > 0
                    && ni <= normals.len()
                {
                    fv.push((vi - 1, ti - 1, ni - 1));
                }
            }
            for k in 1..fv.len().saturating_sub(1) {
                parts[pi].tris.push([fv[0], fv[k], fv[k + 1]]);
            }
        }
    }
    ParsedObj { positions, normals, uvs, parts, lo, hi }
}

fn parsed_ice_block() -> &'static ParsedObj {
    static CACHE: OnceLock<ParsedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_obj(ICE_BLOCK_OBJ))
}

fn parsed_ship_flag() -> &'static ParsedObj {
    static CACHE: OnceLock<ParsedObj> = OnceLock::new();
    CACHE.get_or_init(|| parse_obj(SHIP_FLAG_OBJ))
}

struct BakedFlagTextures {
    albedo_mips: Vec<Vec<u8>>,
    pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], expected_size: u32, label: &str) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{label} PNG header: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or_else(|| panic!("{label} PNG size"))];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{label} PNG decode: {e}"));
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected {label} PNG color type {other:?}"),
    };
    assert_eq!(info.width, expected_size, "{label} width mismatch");
    assert_eq!(info.height, expected_size, "{label} height mismatch");
    Image { width: info.width, height: info.height, rgba }
}

fn baked_ship_flag_textures() -> &'static BakedFlagTextures {
    static CACHE: OnceLock<BakedFlagTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let td0 = TextureData::from_images(vec![decode_rgba_png(SHIP_FLAG_ALBEDO_PNG, FLAG_ATLAS_SIZE, "ship_flag_albedo")])
            .expect("ship_flag_albedo mips");
        let td1 = TextureData::from_images(vec![decode_rgba_png(SHIP_FLAG_PBR_PNG, FLAG_ATLAS_SIZE, "ship_flag_pbr")])
            .expect("ship_flag_pbr mips");
        BakedFlagTextures { albedo_mips: td0.mips, pbr_mips: td1.mips }
    })
}

/// Pre-parses all embedded OBJ geometry and decodes baked PNG mipmaps off the frame
/// thread during engine startup (`render/mod.rs`) so level transitions stay stutter-free.
pub(crate) fn prewarm() {
    let _ = parsed_ice_block();
    let _ = parsed_ship_flag();
    let _ = baked_ship_flag_textures();
}

fn orig_mesh_bounds(mesh: &Mesh) -> Option<(Vec3, Vec3)> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &p in &mesh.vertices {
        let v = Vec3::from(p);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    Some((lo, hi))
}

fn ensure_vfx_white_tex(scene: &mut LevelSceneData) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == VFX_WHITE_TEX_PATH) {
        return slot;
    }
    let td = TextureData::from_images(vec![Image {
        width: 4,
        height: 4,
        rgba: vec![255u8; 4 * 4 * 4],
    }])
    .expect("vfx white tex");
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: VFX_WHITE_TEX_PATH.into(),
        source: None,
        data: td,
        transparent: false,
        light: false,
    });
    slot
}

fn get_or_register_crystal_vfx_material_with_wrap(
    scene: &mut LevelSceneData,
    tex_slot: usize,
    wrap: Wrap,
    modern: ModernLook,
    cull: bool,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.modern == Some(modern)
            && m.cull == cull
            && m.layers.len() == 1
            && m.layers[0].texture == tex_slot
            && m.layers[0].wrap == wrap
    }) {
        return existing;
    }
    let mat_idx = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![LayerData { texture: tex_slot, wrap, scroll: [0.0; 2], sphere_map: false }],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(modern),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_idx
}

fn get_or_register_crystal_vfx_material(
    scene: &mut LevelSceneData,
    tex_slot: usize,
    modern: ModernLook,
    cull: bool,
) -> usize {
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    get_or_register_crystal_vfx_material_with_wrap(scene, tex_slot, wrap, modern, cull)
}

/// Generates a clean outward-wound smooth UV-mapped icosphere centered at `center` with `radii`.
fn append_geodesic_ellipsoid(
    vertices: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    weights: &mut Vec<Vec<(u8, f32)>>,
    corners: &mut Vec<(u32, [f32; 2])>,
    center: Vec3,
    radii: Vec3,
    subdivs: u32,
    bone_weight: Option<(u8, f32)>,
    uv_fn: impl Fn(Vec3) -> [f32; 2],
) {
    let phi = (1.0 + 5.0f32.sqrt()) * 0.5;
    let mut dirs: Vec<Vec3> = vec![
        Vec3::new(-1.0,  phi, 0.0), Vec3::new( 1.0,  phi, 0.0), Vec3::new(-1.0, -phi, 0.0), Vec3::new( 1.0, -phi, 0.0),
        Vec3::new(0.0, -1.0,  phi), Vec3::new(0.0,  1.0,  phi), Vec3::new(0.0, -1.0, -phi), Vec3::new(0.0,  1.0, -phi),
        Vec3::new( phi, 0.0, -1.0), Vec3::new( phi, 0.0,  1.0), Vec3::new(-phi, 0.0, -1.0), Vec3::new(-phi, 0.0,  1.0),
    ]
    .into_iter()
    .map(Vec3::normalize)
    .collect();
    let mut tris: Vec<[usize; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..subdivs {
        let mut mid_cache = std::collections::HashMap::<(usize, usize), usize>::new();
        let mut next = Vec::with_capacity(tris.len() * 4);
        let mut get_mid = |a: usize, b: usize, ds: &mut Vec<Vec3>| -> usize {
            let key = if a < b { (a, b) } else { (b, a) };
            *mid_cache.entry(key).or_insert_with(|| {
                let m = (ds[a] + ds[b]).normalize();
                ds.push(m);
                ds.len() - 1
            })
        };
        for [a, b, c] in tris {
            let ab = get_mid(a, b, &mut dirs);
            let bc = get_mid(b, c, &mut dirs);
            let ca = get_mid(c, a, &mut dirs);
            next.push([a, ab, ca]);
            next.push([b, bc, ab]);
            next.push([c, ca, bc]);
            next.push([ab, bc, ca]);
        }
        tris = next;
    }
    let base = vertices.len() as u32;
    let inv_r = Vec3::new(1.0 / radii.x.max(1e-4), 1.0 / radii.y.max(1e-4), 1.0 / radii.z.max(1e-4));
    for &d in &dirs {
        vertices.push(center + d * radii);
        normals.push((d * inv_r).normalize_or(d));
        if let Some(bw) = bone_weight {
            weights.push(vec![bw]);
        }
    }
    for [a, b, c] in tris {
        // Ensure outward winding (`(p1 - p0).cross(p2 - p0)` aligns with outward normal)
        let (pa, pb, pc) = (dirs[a], dirs[b], dirs[c]);
        let fn_out = (pb - pa).cross(pc - pa).dot(pa + pb + pc) >= 0.0;
        let ord = if fn_out { [a, b, c] } else { [a, c, b] };
        for i in ord {
            corners.push((base + i as u32, uv_fn(dirs[i])));
        }
    }
}

// =============================================================================
// 1. Bay #33 — Hoodmonger Blunderbuss Shot (`YAM_CagProjectile`)
// =============================================================================

/// Curvature-matched analytical revolution stations `(y, r, u_axial, n_rad, n_y)`
/// for `YAM_CagProjectile`'s incandescent plasma core (16 rad segs × 10 spans = 320 tris,
/// down 69% from the 1,024-tri OBJ with <0.003 radial error).
const CAG_CORE_PROFILE: [(f32, f32, f32, f32, f32); 11] = [
    (-0.240000, 0.002000, 0.000000, 0.00000, -1.00000),
    (-0.197500, 0.076665, 0.062500, 0.77866, -0.62744),
    (-0.155000, 0.102481, 0.125000, 0.90872, -0.41741),
    (-0.070000, 0.127035, 0.250000, 0.98791, -0.15501),
    ( 0.015000, 0.132542, 0.375000, 0.99987,  0.01638),
    ( 0.100000, 0.125470, 0.500000, 0.98961,  0.14375),
    ( 0.185000, 0.108417, 0.625000, 0.96929,  0.24594),
    ( 0.270000, 0.082572, 0.750000, 0.94271,  0.33361),
    ( 0.355000, 0.048137, 0.875000, 0.90882,  0.41719),
    ( 0.397500, 0.027274, 0.937500, 0.88485,  0.46587),
    ( 0.440000, 0.002000, 1.000000, 0.00000,  1.00000),
];

/// Curvature-matched analytical revolution stations `(y, r, u_axial, n_rad, n_y)`
/// for `YAM_CagProjectile`'s Mach Doppler shock cone: densely sampled around the
/// curved bow shock and lean along the straight linear wake (24 rad segs × 12 spans
/// = 576 tris, down 89% from the 5,376-tri OBJ with <0.0012 radial error!).
const CAG_CONE_PROFILE: [(f32, f32, f32, f32, f32); 13] = [
    (-0.340000, 0.003000, 0.000000, 0.00000, -1.00000),
    (-0.310000, 0.131530, 0.017857, 0.47482, -0.88009),
    (-0.280000, 0.173385, 0.035714, 0.68045, -0.73279),
    (-0.250000, 0.200404, 0.053571, 0.79543, -0.60604),
    (-0.220000, 0.220534, 0.071429, 0.85919, -0.51166),
    (-0.160000, 0.250615, 0.107143, 0.91844, -0.39555),
    (-0.100000, 0.273905, 0.142857, 0.94264, -0.33382),
    (-0.010000, 0.302959, 0.196429, 0.95813, -0.28634),
    ( 0.110000, 0.336612, 0.267857, 0.96625, -0.25760),
    ( 0.320000, 0.390020, 0.392857, 0.97102, -0.23902),
    ( 0.620000, 0.462458, 0.571429, 0.97266, -0.23223),
    ( 0.980000, 0.548171, 0.785714, 0.97280, -0.23163),
    ( 1.340000, 0.634100, 1.000000, 0.97246, -0.23307),
];

/// Emits a shared-vertex outward-wound surface of revolution around the Y axis matching
/// `crystal.wgsl::shade_plasma_core` and `shade_doppler_shot` (`uv0 = [axial, azimuth]`).
fn append_y_revolution(
    vertices: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    corners: &mut Vec<(u32, [f32; 2])>,
    scale: f32,
    rad_segs: usize,
    profile: &[(f32, f32, f32, f32, f32)],
) {
    let base = vertices.len() as u32;
    let inv_segs = 1.0 / rad_segs as f32;
    for &(y, r, _u, nr, ny) in profile {
        let ys = y * scale;
        let rs = r * scale;
        for s in 0..rad_segs {
            let theta = (s as f32 * inv_segs) * std::f32::consts::TAU;
            let (st, ct) = theta.sin_cos();
            vertices.push(Vec3::new(rs * ct, ys, rs * st));
            normals.push(Vec3::new(nr * ct, ny, nr * st).normalize_or(Vec3::Y));
        }
    }
    let stride = rad_segs as u32;
    for ri in 0..profile.len().saturating_sub(1) {
        let u0 = profile[ri].2;
        let u1 = profile[ri + 1].2;
        let row0 = base + (ri as u32) * stride;
        let row1 = row0 + stride;
        for s in 0..rad_segs {
            let s0 = s as u32;
            let s1 = ((s + 1) % rad_segs) as u32;
            let v0 = s as f32 * inv_segs;
            let v1 = (s + 1) as f32 * inv_segs;
            let i00 = row0 + s0;
            let i01 = row0 + s1;
            let i10 = row1 + s0;
            let i11 = row1 + s1;
            corners.push((i00, [u0, v0]));
            corners.push((i10, [u1, v0]));
            corners.push((i11, [u1, v1]));
            corners.push((i00, [u0, v0]));
            corners.push((i11, [u1, v1]));
            corners.push((i01, [u0, v1]));
        }
    }
}

/// Builds the modern 3D glowing incandescent plasma core + sweeping Doppler-wave
/// shock cone & concentric refraction rings for `YAM_CagProjectile` (`sfx/cag_projectil_ad.gf`).
pub(super) fn try_build_cag_projectile_rework(
    mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || mesh.look_at != 0 {
        return None;
    }
    let (orig_lo, orig_hi) = orig_mesh_bounds(mesh)?;
    let orig_y_span = (orig_hi.y - orig_lo.y).max(0.35);
    // Reference slot 0 spans y = -0.093..+1.062 (1.155u); scale smoothly if another slot differs.
    let scale = (orig_y_span / 1.155).clamp(0.62, 1.85);

    let white_tex = ensure_vfx_white_tex(scene);
    // Stage 1 (non-glass Crystal pass, depth_write=false): incandescent plasma slug
    let core_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Bubble(BubbleLook {
            ior: 1.35,
            iridescence: -2.0, // Sentinel -> `crystal.wgsl::shade_plasma_core`
            dispersion: 0.45,
            specular: 2.0,
            arcane: false,
            world_scale: 0.35, // < 0.5 => `depth_write = false`
        }),
        true,
    );
    // Stage 2 (glass pass, depth_write=false, cull=true): smooth front-face Mach shock cone
    // with seamlessly faded tail + 4 fast-streaking expanding Doppler shock rings!
    let doppler_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Shockwave(ShockwaveLook {
            strength: -2.0, // Sentinel -> `crystal.wgsl::shade_doppler_shot`
            dispersion: 0.85,
        }),
        true,
    );

    // 488 shared vertices, 896 triangles total (320 CorePlasma + 576 DopplerCone;
    // down 86% from 6,400 tris / 19,200 verts with identical analytical shading!).
    let mut vertices = Vec::with_capacity(11 * 16 + 13 * 24);
    let mut normals = Vec::with_capacity(11 * 16 + 13 * 24);

    let mut core_corners = Vec::with_capacity(10 * 16 * 6);
    append_y_revolution(&mut vertices, &mut normals, &mut core_corners, scale, 16, &CAG_CORE_PROFILE);

    let mut cone_corners = Vec::with_capacity(12 * 24 * 6);
    append_y_revolution(&mut vertices, &mut normals, &mut cone_corners, scale, 24, &CAG_CONE_PROFILE);

    let parts = vec![
        ReworkedCharPart {
            material: core_mat,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: core_corners,
            is_liquid_glass: false,
        },
        ReworkedCharPart {
            material: doppler_mat,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: cone_corners,
            is_liquid_glass: false,
        },
    ];
    Some(ReworkedCharacterMesh { vertices, normals, weights: Vec::new(), parts })
}

/// Replaces `YAM_CagProjectile`'s blurry 2D `look_at=1` billboard (`sfx/cag_projectil2_ad.gf`)
/// with a crisp 3D radial Doppler refraction halo sphere framing the plasma slug from 360°.
pub(super) fn try_build_cag_projectile_orb_rework(
    mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || mesh.look_at != 1 || mesh.vertices.len() > 8 {
        return None;
    }
    let (orig_lo, orig_hi) = orig_mesh_bounds(mesh)?;
    let orig_r = ((orig_hi.y - orig_lo.y).max(orig_hi.z - orig_lo.z) * 0.5).clamp(0.20, 1.20);
    // Compact incandescent plasma nose aura rendered in Stage 1 (`Bubble` with `world_scale < 0.5`
    // => `depth_write = false`, `cull = true`) right alongside `CorePlasma`, so Stage 2's Mach
    // shock cone & streaking rings composite cleanly OVER and refract it with ZERO cutout edge!
    let rad = orig_r * 0.34;

    let white_tex = ensure_vfx_white_tex(scene);
    let orb_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Bubble(BubbleLook {
            ior: 1.32,
            iridescence: -2.25, // Sentinel in `(-2.5..-2.05)` -> `shade_plasma_nose_aura` (Stage 1!)
            dispersion: 0.45,
            specular: 2.0,
            arcane: false,
            world_scale: 0.35, // < 0.5 => `depth_write = false`
        }),
        true,
    );

    let mut vertices = Vec::with_capacity(42);
    let mut normals = Vec::with_capacity(42);
    let mut weights = Vec::new();
    let mut corners = Vec::with_capacity(80 * 3);
    append_geodesic_ellipsoid(
        &mut vertices,
        &mut normals,
        &mut weights,
        &mut corners,
        Vec3::ZERO,
        Vec3::splat(rad),
        1,
        None,
        |d| [d.x * 0.5 + 0.5, d.z * 0.5 + 0.5],
    );
    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights,
        parts: vec![ReworkedCharPart {
            material: orb_mat,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    })
}

// =============================================================================
// 2. Bay #38 — Hoodlum Ship Flag (`MAT_mFlag`, `mountain/mo_flag02.gf`)
// =============================================================================

fn get_or_register_ship_flag_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == SHIP_FLAG_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }
    let baked = baked_ship_flag_textures();
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: SHIP_FLAG_ALBEDO_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: FLAG_ATLAS_SIZE,
            height: FLAG_ATLAS_SIZE,
            mips: baked.albedo_mips.clone(),
            alpha: AlphaUse::Cutout,
            max_alpha: 255,
        },
        transparent: true,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: SHIP_FLAG_PBR_TEX_PATH.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: FLAG_ATLAS_SIZE,
            height: FLAG_ATLAS_SIZE,
            mips: baked.pbr_mips.clone(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_idx = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0_slot, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1_slot, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 8, // Alpha-test cutout for crisp tattered fly edge!
        operation: 0,
        additive: false,
        weighted: false,
        cull: false, // Double-sided cloth banner
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            // `emissive_boost == 0.0` enables `installed_albedo_mode` (preserves alpha cutout
            // + activates Estevez-Kulla Charlie woven cloth sheen); `sss == -1.0` activates
            // smooth 60+ fps animated cloth wave flutter in `level.wgsl::vs_main`!
            emissive_boost: 0.0,
            normal_strength: 1.18,
            sss: -1.0,
            sss_tint: [0.0, 0.0, 0.0],
            fur: None,
        })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_idx
}

/// Replaces `MAT_mFlag`'s choppy 20-vert low-fps waving banner snapshots (`mountain/mo_flag02.gf`)
/// with a smooth 432-tri cloth mesh + 1024px Cycles-baked woven magenta Hoodlum "O" PBR atlas
/// animated continuously at full frame rate (60+ fps) in `level.wgsl::vs_main`.
pub(super) fn try_build_ship_flag_rework(
    mesh: &Mesh,
    parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || parts.is_empty() || mesh.vertices.len() > 48 {
        return None;
    }
    let p0 = &parts[0];
    let mut max_u = 0.0f32;
    let mut max_v = 0.0f32;
    for &(_, uv0, _) in &p0.corners {
        max_u = max_u.max(uv0[0]);
        max_v = max_v.max(uv0[1]);
    }
    // Iconic magenta "O" Hoodlum ship banner occupies top-left quadrant (`u <= 0.56, v <= 0.56`)
    // across ALL 6 animation slots (`0, 1, 2, 3, 7, 8`) of `MAT_mFlag`!
    // Replacing all 6 with the identical canonical rest geometry guarantees ZERO frame-swap popping.
    if max_u > 0.58 || max_v > 0.58 {
        return None;
    }

    let obj = parsed_ship_flag();
    let op = obj.parts.first()?;
    let mat_idx = get_or_register_ship_flag_material(scene);

    let mut vertices = Vec::with_capacity(op.tris.len() * 3);
    let mut normals = Vec::with_capacity(op.tris.len() * 3);
    let mut corners = Vec::with_capacity(op.tris.len() * 3);
    for tri in &op.tris {
        for &(vi, ti, ni) in tri {
            let idx = vertices.len() as u32;
            // Match the original `mo_flag02.gf` top-left quadrant's visible cloth height
            // (~68% of the quad's vertical span with transparent top/bottom margin) so the
            // iconic aspect ratio and open vertical gap between stacked mast banners match 1:1.
            let mut p = obj.positions[vi];
            p.z = p.z * 0.68 + 0.08;
            vertices.push(p);
            normals.push(obj.normals[ni]);
            corners.push((idx, obj.uvs[ti]));
        }
    }
    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts: vec![ReworkedCharPart {
            material: mat_idx,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.22, 0.20, 0.24, 1.0],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    })
}

// =============================================================================
// 3. Bay #58 — Ice-Block Globox (`Mic_mIceGlob`, `charact/iceglob.gf`)
// =============================================================================

/// Replaces the milky 2003 additive cube (`charact/iceglob.gf`) with a sculpted
/// clear glacial ice cube + 38 enclosed 3D trapped air bubbles placed strictly outside
/// Globox's volume (`assets/ice_block_globox.obj`), using 2-stage optical refraction!
pub(super) fn try_build_ice_block_rework(
    mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || mesh.vertices.len() < 24 {
        return None;
    }
    let (orig_lo, orig_hi) = orig_mesh_bounds(mesh)?;
    let orig_ctr = (orig_lo + orig_hi) * 0.5;
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.25));

    let obj = parsed_ice_block();
    let obj_ctr = (obj.lo + obj.hi) * 0.5;
    let obj_sz = (obj.hi - obj.lo).max(Vec3::splat(0.25));
    let scale = orig_sz / obj_sz;
    let inv_scale = Vec3::new(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);

    let white_tex = ensure_vfx_white_tex(scene);
    // Stage 1 (non-glass Crystal pass, depth_write=false): 38 enclosed 3D trapped air bubbles!
    let bubbles_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Bubble(BubbleLook {
            ior: 1.05,
            iridescence: -1.0, // Sentinel -> `crystal.wgsl::shade_ice_bubble`
            dispersion: 0.15,
            specular: 2.2,
            arcane: false,
            world_scale: 0.35, // < 0.5 => `depth_write = false`
        }),
        true,
    );
    // Stage 2 (glass pass, depth_write=true): Clear chiseled glacial ice refracting Globox + bubbles!
    let outer_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Glass(GlassLook {
            ior: 1.31,
            transparency: 0.90,
            bump: 0.25,
            specular: 1.85,
            scale: 1.0,
            imperfections: -1.0, // Sentinel -> `crystal.wgsl::shade_glacial_ice`
        }),
        true,
    );

    let mut vertices = Vec::with_capacity(obj.positions.len() * 2);
    let mut normals = Vec::with_capacity(obj.positions.len() * 2);
    let mut parts = Vec::with_capacity(2);

    for op in &obj.parts {
        let is_bubbles = op.name.contains("Bubble");
        let mat_idx = if is_bubbles { bubbles_mat } else { outer_mat };
        let mut corners = Vec::with_capacity(op.tris.len() * 3);
        for tri in &op.tris {
            for &(vi, ti, ni) in tri {
                let idx = vertices.len() as u32;
                let p = orig_ctr + (obj.positions[vi] - obj_ctr) * scale;
                let n = (obj.normals[ni] * inv_scale).normalize_or(obj.normals[ni]);
                vertices.push(p);
                normals.push(n);
                corners.push((idx, obj.uvs[ti]));
            }
        }
        parts.push(ReworkedCharPart {
            material: mat_idx,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        });
    }
    if parts.is_empty() {
        return None;
    }
    Some(ReworkedCharacterMesh { vertices, normals, weights: Vec::new(), parts })
}

// =============================================================================
// 4. Bay #99 — Mansion Mouse (`Mic_mMouse`, `charact/mouse_body.gf` + white `part[1]`)
// =============================================================================

fn get_or_register_mouse_eye_material(scene: &mut LevelSceneData) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == MOUSE_EYE_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    // Synthesize crisp 128×128 glossy rodent eyeball atlas:
    // radial UV `(u, v)` centered at `(0.5, 0.5)`: obsidian glossy pupil (`r < 0.24`),
    // warm luminous amber-olive iris with radial striation (`0.24..0.44`), dark limbal ring,
    // soft ivory-cream sclera (`> 0.48`), mirror-wet `roughness = 0.06` (`EyeGloss` catchlights!).
    const SZ: u32 = 128;
    let mut alb = vec![0u8; (SZ * SZ * 4) as usize];
    let mut pbr = vec![0u8; (SZ * SZ * 4) as usize];
    for y in 0..SZ {
        let v = (y as f32 + 0.5) / SZ as f32;
        for x in 0..SZ {
            let u = (x as f32 + 0.5) / SZ as f32;
            let dx = u - 0.5;
            let dy = v - 0.5;
            let r = dx.hypot(dy);
            let ang = dy.atan2(dx);
            let stria = 0.5 + 0.5 * (ang * 24.0).sin() * 0.6 + 0.4 * (ang * 41.0 + 1.3).cos();

            // Specular painted twinkle backup + true mirror PBR cornea
            let glint = ((dx + 0.10).hypot(dy + 0.11) < 0.065) as u8 as f32;
            let (mut cr, mut cg, mut cb) = if r < 0.24 {
                // Deep obsidian glossy pupil
                (0.03, 0.03, 0.05)
            } else if r < 0.43 {
                // Warm golden-olive iris with dark outer limbal ring
                let t = ((r - 0.24) / 0.19).clamp(0.0, 1.0);
                let limbal = 1.0 - 0.62 * ((t - 0.72).max(0.0) / 0.28).powi(2);
                let ir = (0.36 + 0.24 * stria) * limbal;
                let ig = (0.44 + 0.26 * stria) * limbal;
                let ib = (0.10 + 0.08 * stria) * limbal;
                (ir, ig, ib)
            } else {
                // Warm ivory sclera darkening gently toward eyelid rim
                let rim_ao = (1.0 - ((r - 0.43) / 0.57).clamp(0.0, 1.0) * 0.28).clamp(0.65, 1.0);
                (0.90 * rim_ao, 0.87 * rim_ao, 0.82 * rim_ao)
            };
            if glint > 0.5 {
                cr = 1.0;
                cg = 1.0;
                cb = 1.0;
            }
            let o = ((y * SZ + x) * 4) as usize;
            alb[o] = (cr.clamp(0.0, 1.0) * 255.0).round() as u8;
            alb[o + 1] = (cg.clamp(0.0, 1.0) * 255.0).round() as u8;
            alb[o + 2] = (cb.clamp(0.0, 1.0) * 255.0).round() as u8;
            alb[o + 3] = 255;

            // Flat mirror-wet cornea normal (128, 128), metallic = 0, roughness = 0.07 (18/255)
            pbr[o] = 128;
            pbr[o + 1] = 128;
            pbr[o + 2] = 0;
            pbr[o + 3] = 18;
        }
    }
    let alb_td = TextureData::from_images(vec![Image { width: SZ, height: SZ, rgba: alb }]).expect("mouse eye alb");
    let pbr_td = TextureData::from_images(vec![Image { width: SZ, height: SZ, rgba: pbr }]).expect("mouse eye pbr");
    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: MOUSE_EYE_ALBEDO_TEX_PATH.into(),
        source: None,
        data: alb_td,
        transparent: false,
        light: false,
    });
    let tex1_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: MOUSE_EYE_PBR_TEX_PATH.into(),
        source: None,
        data: pbr_td,
        transparent: false,
        light: false,
    });
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_idx = scene.materials.len();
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
        modern: Some(ModernLook::PbrCharacterOrganic(PbrCharacterOrganicLook {
            emissive_boost: 0.0, // `installed_albedo_mode` activates twin mirror-wet eye catchlights!
            normal_strength: 0.0,
            sss: 0.0,
            sss_tint: [0.0; 3],
            fur: None, // Strictly fur-free!
        })),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_idx
}

/// Fixes **Bay #99 Mansion Mouse (`Mic_mMouse`)**: preserves the entire 6-bone body (`part[0]`)
/// with 1-level Loop smoothing & 1024px `mouse_body.gf` PBR + 3D fur, eliminates the broken
/// untextured solid-white `part[1]` head blob by mapping the smoothly subdivided head onto the
/// midnight-blue fur coat, and mounts twin sculpted mirror-glossy 3D mouse eyes + rounded ears
/// rigidly skinned to `bone[3]` (head)!
pub(super) fn try_build_mansion_mouse_rework(
    verts: &[Vec3],
    weights: &[Vec<(u8, f32)>],
    parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 6 || parts.len() != 2 {
        return None;
    }
    let p0_tex = scene
        .materials
        .get(parts[0].material)
        .and_then(|m| m.layers.first())
        .and_then(|l| scene.textures.get(l.texture))
        .map(|t| t.path.as_str())
        .unwrap_or("");
    let p1_tex = scene
        .materials
        .get(parts[1].material)
        .and_then(|m| m.layers.first())
        .and_then(|l| scene.textures.get(l.texture))
        .map(|t| t.path.as_str())
        .unwrap_or("");
    if p0_tex != "charact/mouse_body.gf" || !p1_tex.is_empty() {
        return None;
    }

    let spec = char_pbr_spec_for_texture("charact/mouse_body.gf")?;
    let body_mat = register_char_pbr_material(parts[0].material, &spec, scene)?;
    let eye_mat = get_or_register_mouse_eye_material(scene);

    // Remap `part[1]` (the mouse head on bone[3]) UVs cleanly onto `mouse_body.gf`'s dark blue
    // fur region (`u in 0.22..0.72, v in 0.42..0.82`) so the head blends seamlessly with the body!
    let mut head_corners_remapped: Vec<(u16, [f32; 2], [f32; 2])> = Vec::with_capacity(parts[1].corners.len());
    for &(vi, uv0, _) in &parts[1].corners {
        let u = 0.22 + uv0[0].clamp(0.0, 1.0) * 0.50;
        let v = 0.42 + uv0[1].clamp(0.0, 1.0) * 0.40;
        head_corners_remapped.push((vi, [u, v], [u, v]));
    }

    let inputs = [
        HeroSubdivPartInput {
            material: parts[0].material,
            diffuse: parts[0].diffuse,
            ambient: parts[0].ambient,
            unlit_additive: false,
            corners: &parts[0].corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
        },
        HeroSubdivPartInput {
            material: parts[0].material,
            diffuse: parts[0].diffuse,
            ambient: parts[0].ambient,
            unlit_additive: false,
            corners: &head_corners_remapped,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
        },
    ];
    let mat_overrides = [body_mat, body_mat];
    let is_hero = [true, true];
    let refined = subdivide_hero_mesh_iters(verts, weights, &inputs, &mat_overrides, &is_hero, None, 1)?;

    let mut out_verts = refined.vertices;
    let mut out_norms = refined.normals;
    let mut out_weights = refined.weights;
    let mut body_corners: Vec<(u32, [f32; 2])> = Vec::new();
    for rp in &refined.parts {
        for &(vi, uv0, _) in &rp.corners {
            body_corners.push((vi as u32, uv0));
        }
    }

    // Add two cute rounded dark-blue/pink mouse ears skinned to `bone[3]` (head)!
    for sx in [-1.0f32, 1.0f32] {
        let ear_ctr = Vec3::new(sx * 0.105, -0.300, 0.092);
        let ear_rad = Vec3::new(0.056, 0.024, 0.062);
        append_geodesic_ellipsoid(
            &mut out_verts,
            &mut out_norms,
            &mut out_weights,
            &mut body_corners,
            ear_ctr,
            ear_rad,
            1,
            Some((3, 1.0)),
            |d| {
                // Front face (`d.y < -0.25`) shows soft warm pink inner ear (`u=0.08..0.34, v=0.06..0.24`),
                // back/rim shows plush midnight-blue mouse fur (`u=0.30..0.60, v=0.45..0.75`)!
                if d.y < -0.25 {
                    [0.21 + d.x * 0.10, 0.14 - d.z * 0.08]
                } else {
                    [0.45 + d.x * 0.12, 0.60 + d.z * 0.12]
                }
            },
        );
    }

    // Add twin sculpted mirror-glossy 3D mouse eyeballs skinned to `bone[3]` (head),
    // looking slightly forward (-Y) and gently outward (±X) with crisp iris/pupil UV mapping!
    let mut eye_corners: Vec<(u32, [f32; 2])> = Vec::with_capacity(160 * 3);
    for sx in [-1.0f32, 1.0f32] {
        let eye_ctr = Vec3::new(sx * 0.066, -0.398, 0.056);
        let eye_rad = Vec3::new(0.044, 0.042, 0.046);
        let gaze = Vec3::new(sx * 0.42, -0.86, 0.28).normalize();
        let right = gaze.cross(Vec3::Z).normalize_or(Vec3::X);
        let up = right.cross(gaze).normalize_or(Vec3::Z);
        append_geodesic_ellipsoid(
            &mut out_verts,
            &mut out_norms,
            &mut out_weights,
            &mut eye_corners,
            eye_ctr,
            eye_rad,
            1,
            Some((3, 1.0)),
            |d| {
                let fwd = d.dot(gaze);
                if fwd > 0.15 {
                    let u = 0.5 + d.dot(right) * 0.46;
                    let v = 0.5 - d.dot(up) * 0.46;
                    [u.clamp(0.04, 0.96), v.clamp(0.04, 0.96)]
                } else {
                    [0.92, 0.92] // sclera behind iris
                }
            },
        );
    }

    Some(ReworkedCharacterMesh {
        vertices: out_verts,
        normals: out_norms,
        weights: out_weights,
        parts: vec![
            ReworkedCharPart {
                material: body_mat,
                diffuse: parts[0].diffuse,
                ambient: parts[0].ambient,
                unlit_additive: false,
                corners: body_corners,
                is_liquid_glass: false,
            },
            ReworkedCharPart {
                material: eye_mat,
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ambient: [0.06, 0.06, 0.06, 1.0],
                unlit_additive: false,
                corners: eye_corners,
                is_liquid_glass: false,
            },
        ],
    })
}

// =============================================================================
// 5. Bay #104 — Flabar (`MAT_mFlabarBase`, untextured white wing-ears & chin flap)
// =============================================================================

/// Fixes **Bay #104 Flabar's** unfinished untextured solid-white placeholder meshes:
/// - `slot 19` & `slot 35` (`part[0]` = `flab_body.gf`, `part[1]` = `""` 9-tri wing-ears):
///   subdivides and wraps them cleanly onto `flab_body.gf`'s shaggy teal 3D fur PBR material!
/// - `slot 17` & `slot 18` (`9` verts, `8` tris, `tex0 == ""` chin/collar plate):
///   subdivides and wraps onto `flab_body.gf`'s warm orange-peach hide PBR material!
pub(super) fn try_build_flabar_untextured_fix(
    verts: &[Vec3],
    weights: &[Vec<(u8, f32)>],
    parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || parts.is_empty() {
        return None;
    }

    let tex_of = |mat_idx: usize, sc: &LevelSceneData| -> String {
        sc.materials
            .get(mat_idx)
            .and_then(|m| m.layers.first())
            .and_then(|l| sc.textures.get(l.texture))
            .map(|t| t.path.clone())
            .unwrap_or_default()
    };

    // Case A: Flabar shoulder wing-ears (`slot 19` & `slot 35`, `part[0]` = flab_body.gf, `part[1]` = "")
    if parts.len() == 2 && tex_of(parts[0].material, scene) == "charact/flab_body.gf" && tex_of(parts[1].material, scene).is_empty() {
        let spec = char_pbr_spec_for_texture("charact/flab_body.gf")?;
        let flab_mat = register_char_pbr_material(parts[0].material, &spec, scene)?;

        // Map `part[1]` (the 9-tri wing-ear fan) onto `flab_body.gf`'s lush shaggy deep-teal fur
        // strip (`u in 0.04..0.33, v in 0.08..0.84`) so both ears look native & grow 3D teal fur!
        let mut wing_corners = Vec::with_capacity(parts[1].corners.len());
        for &(vi, uv0, _) in &parts[1].corners {
            let u = 0.04 + uv0[0].clamp(0.0, 1.0) * 0.29;
            let v = 0.08 + uv0[1].clamp(0.0, 1.0) * 0.76;
            wing_corners.push((vi, [u, v], [u, v]));
        }
        let inputs = [
            HeroSubdivPartInput {
                material: parts[0].material,
                diffuse: parts[0].diffuse,
                ambient: parts[0].ambient,
                unlit_additive: false,
                corners: &parts[0].corners,
                smoothable: true,
                is_liquid_glass: false,
                is_rune_shield: false,
                profile: SubdivProfile::Organic,
                use_uv1_as_uv0: false,
            },
            HeroSubdivPartInput {
                material: parts[0].material,
                diffuse: parts[0].diffuse,
                ambient: parts[0].ambient,
                unlit_additive: false,
                corners: &wing_corners,
                smoothable: true,
                is_liquid_glass: false,
                is_rune_shield: false,
                profile: SubdivProfile::Organic,
                use_uv1_as_uv0: false,
            },
        ];
        let overrides = [flab_mat, flab_mat];
        let flags = [true, true];
        let refined = subdivide_hero_mesh_iters(verts, weights, &inputs, &overrides, &flags, None, 1)?;
        let mut combined = Vec::new();
        for rp in &refined.parts {
            for &(vi, uv0, _) in &rp.corners {
                combined.push((vi as u32, uv0));
            }
        }
        return Some(ReworkedCharacterMesh {
            vertices: refined.vertices,
            normals: refined.normals,
            weights: refined.weights,
            parts: vec![ReworkedCharPart {
                material: flab_mat,
                diffuse: parts[0].diffuse,
                ambient: parts[0].ambient,
                unlit_additive: false,
                corners: combined,
                is_liquid_glass: false,
            }],
        });
    }

    // Case B: Flabar untextured chin/collar flap (`slot 17` & `slot 18`, 9 verts, 8 tris, `tex0 == ""`)
    if parts.len() == 1 && verts.len() == 9 && parts[0].corners.len() == 24 && tex_of(parts[0].material, scene).is_empty() {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for &p in verts {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let matches_chin_bounds = (lo.x + 0.344).abs() < 0.04
            && (hi.x - 0.344).abs() < 0.04
            && (lo.z + 1.028).abs() < 0.06;
        if !matches_chin_bounds {
            return None;
        }
        // Only activate when `charact/flab_body.gf` is present in this level/showcase!
        let flab_orig_mat = scene.materials.iter().position(|m| {
            m.pbr_character().is_none()
                && m.layers
                    .first()
                    .and_then(|l| scene.textures.get(l.texture))
                    .is_some_and(|t| t.path == "charact/flab_body.gf")
        })?;
        let spec = char_pbr_spec_for_texture("charact/flab_body.gf")?;
        let flab_mat = register_char_pbr_material(flab_orig_mat, &spec, scene)?;

        // Map chin flap onto Flabar's warm spotted orange-peach hide (`u in 0.42..0.58, v in 0.42..0.74`)
        let mut chin_corners = Vec::with_capacity(parts[0].corners.len());
        for &(vi, uv0, _) in &parts[0].corners {
            let u = 0.42 + ((uv0[0] - 0.48) / 0.30).clamp(0.0, 1.0) * 0.16;
            let v = 0.42 + ((uv0[1] - 0.48) / 0.50).clamp(0.0, 1.0) * 0.32;
            chin_corners.push((vi, [u, v], [u, v]));
        }
        let inputs = [HeroSubdivPartInput {
            material: flab_orig_mat,
            diffuse: [0.55, 0.55, 0.55, 1.0],
            ambient: [0.10, 0.10, 0.10, 1.0],
            unlit_additive: false,
            corners: &chin_corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
        }];
        let refined = subdivide_hero_mesh_iters(verts, weights, &inputs, &[flab_mat], &[true], None, 1)?;
        let corners = refined.parts[0].corners.iter().map(|&(vi, uv0, _)| (vi as u32, uv0)).collect();
        return Some(ReworkedCharacterMesh {
            vertices: refined.vertices,
            normals: refined.normals,
            weights: refined.weights,
            parts: vec![ReworkedCharPart {
                material: flab_mat,
                diffuse: [0.55, 0.55, 0.55, 1.0],
                ambient: [0.10, 0.10, 0.10, 1.0],
                unlit_additive: false,
                corners,
                is_liquid_glass: false,
            }],
        });
    }

    None
}

// =============================================================================
// 6. Bay #105 — Knaaren Shadow Spirit (`Mic_mEvilShadow`, 13 bones + 3D volumetric trail!)
// =============================================================================

fn get_or_register_evil_shadow_materials(orig_mat_idx: usize, scene: &mut LevelSceneData) -> Option<(usize, usize)> {
    let orig_tex_slot = scene.materials.get(orig_mat_idx)?.layers.first()?.texture;
    let enh_path = "enhanced/charact/evilshadow_spectral.gf";
    let enh_tex_slot = if let Some(existing) = scene.textures.iter().position(|t| t.path == enh_path) {
        existing
    } else {
        let src_tex = scene.textures.get(orig_tex_slot)?;
        let (rgba, sw, sh) = (
            src_tex.data.mips.first()?.clone(),
            src_tex.data.width as usize,
            src_tex.data.height as usize,
        );
        let up_img = upscale_enhanced_albedo(&rgba, sw, sh, 512, 0.34);
        let up_td = TextureData::from_images(vec![up_img])?;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: enh_path.into(),
            source: None,
            data: up_td,
            transparent: false,
            light: false,
        });
        slot
    };

    // Stage 1 (non-glass Crystal pass, `depth_write = true` via `world_scale >= 0.5`, `cull = true`):
    // Renders ONLY outward front faces with full Z-buffer occlusion so backfaces & internal bones
    // NEVER draw jagged overlapping shards over the front limbs, skull, or crisp unlined eyes!
    let body_mat = get_or_register_crystal_vfx_material(
        scene,
        enh_tex_slot,
        ModernLook::Bubble(BubbleLook {
            ior: 1.24,
            iridescence: -3.0, // Sentinel -> `crystal.wgsl::shade_ghost_spirit`
            dispersion: 0.72,
            specular: 1.6,
            arcane: false,
            world_scale: 1.0, // >= 0.5 => `depth_write = true`!
        }),
        true,
    );

    // Stage 2 (glass pass, `depth_write = false`, `cull = true`):
    // Closed convex 3D bounding sphere raymarched in true 3D volume (`shade_ghost_volumetric_trail`)
    // reading Stage 2's updated `scene_bg` (which already contains the Stage-1 Ghost Body!).
    let white_tex = ensure_vfx_white_tex(scene);
    let trail_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Shockwave(ShockwaveLook {
            strength: -1.0, // Sentinel -> `crystal.wgsl::shade_ghost_volumetric_trail`!
            dispersion: 0.72,
        }),
        true,
    );

    Some((body_mat, trail_mat))
}

/// Builds **Bay #105 Knaaren Shadow Spirit (`Mic_mEvilShadow`)**:
/// - Subtle 1-level Loop upres keeping ALL 13 bones & weights 100% intact!
/// - Stage-1 front-face depth-writing spectral body (`cull: true`, `depth_write: true`) eliminating
///   ALL backface overdraw & limb clipping, with crisp distortion-free glowing eyes and clean
///   double-sided blue head plumes!
/// - Stage-2 closed 3D convex volumetric raymarched ghostly ectoplasm trail volume (ZERO 2D cards!)
///   rigidly anchored to `bone[0]` behind the spirit!
pub(super) fn try_build_evil_shadow_rework(
    verts: &[Vec3],
    weights: &[Vec<(u8, f32)>],
    parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 13 || parts.len() != 1 {
        return None;
    }
    let (body_mat, trail_mat) = get_or_register_evil_shadow_materials(parts[0].material, scene)?;
    let inputs = [HeroSubdivPartInput {
        material: parts[0].material,
        diffuse: parts[0].diffuse,
        ambient: parts[0].ambient,
        unlit_additive: false,
        corners: &parts[0].corners,
        smoothable: true,
        is_liquid_glass: false,
        is_rune_shield: false,
        profile: SubdivProfile::Organic,
        use_uv1_as_uv0: false,
    }];
    let refined = subdivide_hero_mesh_iters(verts, weights, &inputs, &[body_mat], &[true], None, 1)?;

    let mut out_verts = refined.vertices;
    let mut out_norms = refined.normals;
    let mut out_weights = refined.weights;
    let mut body_corners: Vec<(u32, [f32; 2])> = refined.parts[0]
        .corners
        .iter()
        .map(|&(vi, uv0, _)| (vi as u32, uv0))
        .collect();

    // Ensure the 2 thin single-sided blue head plume feathers (`u in [0.43..0.61], v < 0.38`) remain
    // cleanly visible from behind under `cull: true` by emitting a tiny offset back-face shell ONLY
    // for those plume triangles (never touching solid skull/eyes/arms/robe!).
    let orig_body_tris = body_corners.len() / 3;
    for t in 0..orig_body_tris {
        let c0 = body_corners[t * 3];
        let c1 = body_corners[t * 3 + 1];
        let c2 = body_corners[t * 3 + 2];
        let cu = (c0.1[0] + c1.1[0] + c2.1[0]) / 3.0;
        let cv = (c0.1[1] + c1.1[1] + c2.1[1]) / 3.0;
        let is_plume = (0.43..=0.61).contains(&cu) && cv < 0.38;
        if is_plume {
            let mut back_idx = [0u32; 3];
            for (k, &(vi, _)) in [c0, c1, c2].iter().enumerate() {
                let p = out_verts[vi as usize];
                let n = out_norms[vi as usize];
                let w = out_weights[vi as usize].clone();
                back_idx[k] = out_verts.len() as u32;
                out_verts.push(p - n * 0.008);
                out_norms.push(-n);
                out_weights.push(w);
            }
            // Flip winding `[0, 2, 1]` so outward back-face normal faces backward cleanly.
            body_corners.push((back_idx[0], c0.1));
            body_corners.push((back_idx[2], c2.1));
            body_corners.push((back_idx[1], c1.1));
        }
    }

    // Stage 2: Closed convex 3D geodesic bounding sphere (`R = 2.05`, centered behind the spirit's
    // back/shroud at `(0.0, 1.55, -0.25)`, rigidly skinned to `bone[0]`) raymarched in true 3D
    // volume inside `crystal.wgsl::shade_ghost_volumetric_trail`. Encoding `uv0 = [d.x, d.y]` on the
    // unit sphere lets the fragment shader reconstruct the exact scale-invariant local 3D frame
    // `(X_w, Y_w, Z_w)` with zero seams from every camera angle (front, side, top, back)!
    let mut trail_corners: Vec<(u32, [f32; 2])> = Vec::with_capacity(320 * 3);
    append_geodesic_ellipsoid(
        &mut out_verts,
        &mut out_norms,
        &mut out_weights,
        &mut trail_corners,
        Vec3::new(0.0, 1.55, -0.25),
        Vec3::splat(2.05),
        2,
        Some((0, 1.0)),
        |d| [d.x, d.y],
    );

    Some(ReworkedCharacterMesh {
        vertices: out_verts,
        normals: out_norms,
        weights: out_weights,
        parts: vec![
            ReworkedCharPart {
                material: body_mat,
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ambient: [0.0; 4],
                unlit_additive: false,
                corners: body_corners,
                is_liquid_glass: false,
            },
            ReworkedCharPart {
                material: trail_mat,
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ambient: [0.0; 4],
                unlit_additive: false,
                corners: trail_corners,
                is_liquid_glass: false,
            },
        ],
    })
}

// =============================================================================
// 7. Bay #108 — Giant Rolling Snowball (`SET_mGenSnowBall`, `mountain/snowball.gf`)
// =============================================================================

/// Subdivisions per octahedron face edge (`8 * N^2 = 800` triangles, `4 * N^2 + 2 = 402` shared vertices).
/// Every triangle lies strictly inside a single octant, so GPU linear interpolation of octahedral `uv0`
/// never crosses an octahedral boundary fold and `snowball_oct_decode(uv0)` in `level.wgsl` reconstructs
/// the exact continuous 3D object-space unit sphere direction with zero poles and zero seams.
const SNOWBALL_OCT_SUBDIVS: usize = 10;

/// Smooth C∞ isotropic multi-octave snow-clump radius multiplier (`~0.88..1.12`) on `S^2`,
/// giving the rolling snowball organic hand-packed snow mounds with zero poles or axis bias.
fn snowball_lump_radius(d: Vec3) -> f32 {
    let m1 = (d.x * 2.15 + d.y * 1.45 - d.z * 1.75 + 0.4).sin()
        * (d.y * 1.85 + d.z * 2.25 + 1.1).cos();
    let m2 = (d.z * 2.60 - d.x * 1.90 + d.y * 1.35 + 2.3).sin()
        * (d.x * 2.10 + d.z * 1.55 - 0.8).cos();
    let c1 = (d.x * 4.35 - d.y * 3.80 + d.z * 2.95 + 0.7).sin()
        * (d.y * 4.10 + d.z * 3.60 - d.x * 2.40 + 1.9).cos();
    let c2 = (d.z * 4.90 + d.x * 3.45 + d.y * 3.15 - 1.4).sin()
        * (d.x * 3.70 - d.z * 4.25 + d.y * 2.85 + 0.3).cos();
    let f1 = (d.x * 7.60 + d.y * 6.40 - d.z * 5.80 + 2.7).sin()
        * (d.y * 6.90 - d.z * 7.20 + d.x * 5.10 - 0.9).cos();
    1.0 + 0.052 * m1 + 0.040 * m2 + 0.028 * c1 + 0.022 * c2 + 0.012 * f1
}

/// Maps barycentric integer coordinates `(i, j)` (`i + j <= n`) inside octant `(sx, sy, sz)`
/// (`sx, sy, sz ∈ {-1, +1}`) to octahedral UV in `[0, 1]^2`.
///
/// Within each octant, `(ou, ov)` is affine in `(i, j)`, so GPU linear interpolation of `uv0`
/// across any sub-triangle decodes via `snowball_oct_decode` to exact continuous L1-projected
/// unit sphere directions with zero cut crossings anywhere on `S^2`.
fn snowball_octant_uv(sx: i32, sy: i32, sz: i32, i: usize, j: usize, n: usize) -> [f32; 2] {
    let fi = i as f32 / n as f32;
    let fj = j as f32 / n as f32;
    let (ou, ov) = if sz > 0 {
        (sx as f32 * fi, sy as f32 * fj)
    } else {
        (sx as f32 * (1.0 - fj), sy as f32 * (1.0 - fi))
    };
    [ou * 0.5 + 0.5, ov * 0.5 + 0.5]
}

/// Builds the 800-tri octahedral lumpy snowball mesh with shared manifold vertices across
/// octant edges (guaranteeing 100% seamless smooth area-weighted normals) and per-corner
/// octant-local octahedral `uv0` coordinates.
fn build_octahedral_snowball_mesh(
    orig_ctr: Vec3,
    orig_sz: Vec3,
) -> (Vec<Vec3>, Vec<Vec3>, Vec<(u32, [f32; 2])>) {
    let n = SNOWBALL_OCT_SUBDIVS;
    let mut vert_map: std::collections::HashMap<(i32, i32, i32), u32> =
        std::collections::HashMap::with_capacity(4 * n * n + 2);
    let mut raw_pos: Vec<Vec3> = Vec::with_capacity(4 * n * n + 2);
    let mut tri_indices: Vec<[u32; 3]> = Vec::with_capacity(8 * n * n);
    let mut corners: Vec<(u32, [f32; 2])> = Vec::with_capacity(8 * n * n * 3);

    let mut get_or_insert = |key: (i32, i32, i32)| -> u32 {
        *vert_map.entry(key).or_insert_with(|| {
            let idx = raw_pos.len() as u32;
            let d = Vec3::new(key.0 as f32, key.1 as f32, key.2 as f32).normalize();
            raw_pos.push(d * snowball_lump_radius(d));
            idx
        })
    };

    for sx in [-1i32, 1i32] {
        for sy in [-1i32, 1i32] {
            for sz in [-1i32, 1i32] {
                let outward = sx * sy * sz > 0;
                let mut emit_tri = |a: (usize, usize), b: (usize, usize), c: (usize, usize)| {
                    let key_of = |(i, j): (usize, usize)| -> (i32, i32, i32) {
                        let k = n - i - j;
                        (sx * i as i32, sy * j as i32, sz * k as i32)
                    };
                    let va = get_or_insert(key_of(a));
                    let vb = get_or_insert(key_of(b));
                    let vc = get_or_insert(key_of(c));
                    let uva = snowball_octant_uv(sx, sy, sz, a.0, a.1, n);
                    let uvb = snowball_octant_uv(sx, sy, sz, b.0, b.1, n);
                    let uvc = snowball_octant_uv(sx, sy, sz, c.0, c.1, n);
                    if outward {
                        tri_indices.push([va, vb, vc]);
                        corners.push((va, uva));
                        corners.push((vb, uvb));
                        corners.push((vc, uvc));
                    } else {
                        tri_indices.push([va, vc, vb]);
                        corners.push((va, uva));
                        corners.push((vc, uvc));
                        corners.push((vb, uvb));
                    }
                };

                for i in 0..n {
                    for j in 0..(n - i) {
                        emit_tri((i, j), (i + 1, j), (i, j + 1));
                        if i + j + 1 < n {
                            emit_tri((i + 1, j), (i + 1, j + 1), (i, j + 1));
                        }
                    }
                }
            }
        }
    }

    // Fit displaced snowball span cleanly to the original mesh dimensions while keeping
    // the rotation pivot centered at `orig_ctr` so the rolling ball never wobbles off-axis.
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &p in &raw_pos {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let raw_span = (hi - lo).max(Vec3::splat(0.5));
    let scale = orig_sz / raw_span;
    let vertices: Vec<Vec3> = raw_pos.iter().map(|&p| orig_ctr + p * scale).collect();

    // Smooth area-weighted vertex normals across the closed shared-vertex manifold so
    // lighting is 100% seamless across every octant boundary and both poles.
    let mut norm_acc = vec![Vec3::ZERO; vertices.len()];
    for &[a, b, c] in &tri_indices {
        let pa = vertices[a as usize];
        let pb = vertices[b as usize];
        let pc = vertices[c as usize];
        let fn_area = (pb - pa).cross(pc - pa);
        norm_acc[a as usize] += fn_area;
        norm_acc[b as usize] += fn_area;
        norm_acc[c as usize] += fn_area;
    }
    let normals: Vec<Vec3> = norm_acc
        .into_iter()
        .enumerate()
        .map(|(i, acc)| {
            let fallback = (vertices[i] - orig_ctr).normalize_or(Vec3::Z);
            acc.normalize_or(fallback)
        })
        .collect();

    (vertices, normals, corners)
}

/// Replaces the pole-stretched low-poly 2003 UV-sphere (`mountain/snowball.gf`, 160 tris)
/// with an 800-tri pole-free organic lumpy octahedral snow-clump sphere carrying exact
/// per-octant octahedral `uv0` object-space coordinates for our rolling 360° Object-Space
/// Triplanar Sparkly Fluffy SSS Snow Shader in `level.wgsl` (`sss = -2.0`).
pub(super) fn try_build_snowball_rework(
    mesh: &Mesh,
    parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !bones.is_empty() || parts.is_empty() || mesh.vertices.len() < 24 {
        return None;
    }
    let (orig_lo, orig_hi) = orig_mesh_bounds(mesh)?;
    let orig_ctr = (orig_lo + orig_hi) * 0.5;
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.5));

    let spec = char_pbr_spec_for_texture("mountain/snowball.gf")?;
    let snow_mat = register_char_pbr_material(parts[0].material, &spec, scene)?;
    // Keep octahedral object-space UVs strictly locked to the mesh (no inherited UV scroll).
    if let Some(m) = scene.materials.get_mut(snow_mat) {
        for layer in &mut m.layers {
            layer.scroll = [0.0; 2];
        }
    }

    let (vertices, normals, corners) = build_octahedral_snowball_mesh(orig_ctr, orig_sz);
    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights: Vec::new(),
        parts: vec![ReworkedCharPart {
            material: snow_mat,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.16, 0.20, 0.26, 1.0],
            unlit_additive: false,
            corners,
            is_liquid_glass: false,
        }],
    })
}

// =============================================================================
// 8. Wave 3 — Teensie Ghost Spectral Refraction (`SET_mTeensyGhost`, 8 bones)
// =============================================================================

fn upscale_spectral_ghost_tex(
    orig_mat_idx: usize,
    enh_path: &str,
    sharp_strength: f32,
    transparent: bool,
    scene: &mut LevelSceneData,
) -> Option<(usize, Wrap)> {
    let orig_layer = scene.materials.get(orig_mat_idx)?.layers.first()?;
    let orig_tex_slot = orig_layer.texture;
    let orig_wrap = orig_layer.wrap;
    let enh_tex_slot = if let Some(existing) = scene.textures.iter().position(|t| t.path == enh_path) {
        existing
    } else {
        let src_tex = scene.textures.get(orig_tex_slot)?;
        let (rgba, sw, sh) = (
            src_tex.data.mips.first()?.clone(),
            src_tex.data.width as usize,
            src_tex.data.height as usize,
        );
        let up_img = upscale_enhanced_albedo(&rgba, sw, sh, 512, sharp_strength);
        let up_td = TextureData::from_images(vec![up_img])?;
        let slot = scene.textures.len();
        scene.textures.push(TextureSlot {
            path: enh_path.into(),
            source: None,
            data: up_td,
            transparent,
            light: false,
        });
        slot
    };
    Some((enh_tex_slot, orig_wrap))
}

/// Builds **Wave 3 Teensie Ghost (`SET_mTeensyGhost`)** spectral refraction rework
/// across `moor_00`, `moor_30`, `moor_60` & the Dev Playground bay:
/// - 1-level organic Loop subdivision preserving 100% of all 8 bones & skinning weights
/// - 512px crisp upscaled `teen_ghost01_ad.gf` & `teen_ghost02_ad.gf` textures
/// - Part 0 (`teen_ghost01_ad.gf`, head + floating hands, `cull: true`): front-face
///   depth-writing aquamarine-cyan spectral ectoplasm (`iridescence = -4.0`) with real-time
///   refraction, turquoise/violet chromatic dispersion, rising spirit wisps, and strict
///   ink-black preservation of the Teensie Ghost's crisp dark eyes & cheerful grin!
/// - Part 1 (`teen_ghost02_ad.gf`, conical robe & tattered hem, `cull: false`): alpha-faded
///   cyan-aqua spectral refraction (`iridescence = -4.5`) preserving original texture wrap
///   so the tattered floating hem shimmers & dissolves cleanly into the mist!
fn mat_tex0_path(scene: &LevelSceneData, mat_idx: usize) -> &str {
    scene
        .materials
        .get(mat_idx)
        .and_then(|m| m.layers.first())
        .and_then(|l| scene.textures.get(l.texture))
        .map(|t| t.path.as_str())
        .unwrap_or("")
}

pub(super) fn try_build_teensie_ghost_rework(
    verts: &[Vec3],
    weights: &[Vec<(u8, f32)>],
    parts: &[MeshPart],
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if bones.len() != 8 || parts.len() != 2 {
        return None;
    }
    if mat_tex0_path(scene, parts[0].material) != "charact/teen_ghost01_ad.gf"
        || mat_tex0_path(scene, parts[1].material) != "charact/teen_ghost02_ad.gf"
    {
        return None;
    }

    let (body_tex, body_wrap) = upscale_spectral_ghost_tex(
        parts[0].material,
        "enhanced/charact/teen_ghost01_spectral.gf",
        0.32,
        false,
        scene,
    )?;
    let (hem_tex, hem_wrap_orig) = upscale_spectral_ghost_tex(
        parts[1].material,
        "enhanced/charact/teen_ghost02_spectral.gf",
        0.22,
        true,
        scene,
    )?;
    // `part[1]` UVs wrap across `u in [0.03..1.13], v in [-0.19..0.52]` to tile the cyan robe seamlessly!
    let hem_wrap = Wrap {
        repeat_u: true,
        repeat_v: true,
        mirror_u: hem_wrap_orig.mirror_u,
        mirror_v: hem_wrap_orig.mirror_v,
    };

    let body_mat = get_or_register_crystal_vfx_material_with_wrap(
        scene,
        body_tex,
        body_wrap,
        ModernLook::Bubble(BubbleLook {
            ior: 1.18,
            iridescence: -4.0, // Sentinel -> `crystal.wgsl::shade_ghost_spirit` (Teensie Ghost head/hands)
            dispersion: 0.28,
            specular: 1.15,
            arcane: false,
            world_scale: 1.0, // >= 0.5 => `depth_write = true`
        }),
        true,
    );
    let hem_mat = get_or_register_crystal_vfx_material_with_wrap(
        scene,
        hem_tex,
        hem_wrap,
        ModernLook::Bubble(BubbleLook {
            ior: 1.14,
            iridescence: -4.5, // Sentinel -> `crystal.wgsl::shade_ghost_spirit` (Teensie Ghost wispy hem)
            dispersion: 0.22,
            specular: 0.90,
            arcane: false,
            world_scale: 1.0,
        }),
        false,
    );

    let inputs = [
        HeroSubdivPartInput {
            material: parts[0].material,
            diffuse: parts[0].diffuse,
            ambient: parts[0].ambient,
            unlit_additive: false,
            corners: &parts[0].corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
        },
        HeroSubdivPartInput {
            material: parts[1].material,
            diffuse: parts[1].diffuse,
            ambient: parts[1].ambient,
            unlit_additive: false,
            corners: &parts[1].corners,
            smoothable: true,
            is_liquid_glass: false,
            is_rune_shield: false,
            profile: SubdivProfile::Organic,
            use_uv1_as_uv0: false,
        },
    ];
    let mat_overrides = [body_mat, hem_mat];
    let is_hero = [true, true];
    let refined = subdivide_hero_mesh_iters(verts, weights, &inputs, &mat_overrides, &is_hero, None, 1)?;

    let out_parts = refined
        .parts
        .into_iter()
        .zip([body_mat, hem_mat])
        .map(|(rp, mat_idx)| ReworkedCharPart {
            material: mat_idx,
            diffuse: [1.0, 1.0, 1.0, 1.0],
            ambient: [0.0; 4],
            unlit_additive: false,
            corners: rp.corners.into_iter().map(|(vi, uv0, _)| (vi as u32, uv0)).collect(),
            is_liquid_glass: false,
        })
        .collect();

    Some(ReworkedCharacterMesh {
        vertices: refined.vertices,
        normals: refined.normals,
        weights: refined.weights,
        parts: out_parts,
    })
}

// =============================================================================
// 9. Wave 3 — Reflux Boss 3D Volumetric Solar-Magma Fireball (`Tower_40` `YAM_mRefluxProj`)
// =============================================================================

/// Appends a clean closed, pole-free, outward-wound (`vol6 > 0`) unit octahedral sphere
/// (`8 * n^2` triangles, `4 * n^2 + 2` shared vertices) centered at `center` with `radius`.
fn append_octa_sphere(
    vertices: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    weights: &mut Vec<Vec<(u8, f32)>>,
    corners: &mut Vec<(u32, [f32; 2])>,
    center: Vec3,
    radius: f32,
    n: usize,
    bone_weight: Option<(u8, f32)>,
) {
    let mut vert_map: std::collections::HashMap<(i32, i32, i32), u32> =
        std::collections::HashMap::with_capacity(4 * n * n + 2);
    let mut get_or_insert = |key: (i32, i32, i32)| -> u32 {
        *vert_map.entry(key).or_insert_with(|| {
            let idx = vertices.len() as u32;
            let d = Vec3::new(key.0 as f32, key.1 as f32, key.2 as f32).normalize();
            vertices.push(center + d * radius);
            normals.push(d);
            if let Some(bw) = bone_weight {
                weights.push(vec![bw]);
            }
            idx
        })
    };

    for sx in [-1i32, 1i32] {
        for sy in [-1i32, 1i32] {
            for sz in [-1i32, 1i32] {
                let outward = sx * sy * sz > 0;
                let mut emit_tri = |a: (usize, usize), b: (usize, usize), c: (usize, usize)| {
                    let key_of = |(i, j): (usize, usize)| -> (i32, i32, i32) {
                        let k = n - i - j;
                        (sx * i as i32, sy * j as i32, sz * k as i32)
                    };
                    let ka = key_of(a);
                    let kb = key_of(b);
                    let kc = key_of(c);
                    let va = get_or_insert(ka);
                    let vb = get_or_insert(kb);
                    let vc = get_or_insert(kc);
                    let uv_of = |key: (i32, i32, i32)| -> [f32; 2] {
                        let d = Vec3::new(key.0 as f32, key.1 as f32, key.2 as f32).normalize();
                        [d.x * 0.5 + 0.5, d.z * 0.5 + 0.5]
                    };
                    let ca = (va, uv_of(ka));
                    let cb = (vb, uv_of(kb));
                    let cc = (vc, uv_of(kc));
                    let ord = if outward { [ca, cb, cc] } else { [ca, cc, cb] };
                    corners.extend_from_slice(&ord);
                };
                for i in 0..n {
                    for j in 0..(n - i) {
                        emit_tri((i, j), (i + 1, j), (i, j + 1));
                        if i + j + 1 < n {
                            emit_tri((i + 1, j), (i + 1, j + 1), (i, j + 1));
                        }
                    }
                }
            }
        }
    }
}

/// Builds the shared vertex/normal/weight buffers and `[core_corners, corona_corners]`
/// for Reflux's 3D volumetric solar-magma fireball (`200 + 128 = 328` tris total, `vol6 > 0`).
fn build_reflux_fireball_geometry(
    orig_lo: Vec3,
    orig_hi: Vec3,
    bones: &[Mat4],
) -> (Vec<Vec3>, Vec<Vec3>, Vec<Vec<(u8, f32)>>, Vec<(u32, [f32; 2])>, Vec<(u32, [f32; 2])>) {
    let orig_ctr = (orig_lo + orig_hi) * 0.5;
    let half_ext = (orig_hi - orig_lo) * 0.5;
    let max_half = half_ext.x.max(half_ext.y).max(half_ext.z);
    // `Tower_40` `YAM_mRefluxProj` Slots 0/1 have half-extent 1.228m -> `rad ≈ 0.95m`.
    let rad = (max_half * 0.77).clamp(0.45, 1.45);
    let core_r = rad * 0.70;
    let corona_r = rad * 1.12;

    let (core_ctr, corona_ctr, core_bw, corona_bw) = if bones.len() == 2 {
        let bone_pos = |m: Mat4| -> Option<Vec3> {
            (m.determinant().abs() > 1e-6).then(|| m.inverse().w_axis.truncate())
        };
        let b0 = bone_pos(bones[0])
            .filter(|p| p.is_finite() && p.length() < 8.0)
            .unwrap_or(Vec3::new(orig_ctr.x, orig_ctr.y, orig_hi.z));
        let b1 = bone_pos(bones[1]).filter(|p| p.is_finite() && p.length() < 8.0);
        // Keep corona strictly concentric with core; if bone 1 shares the pivot, bind corona to bone 1
        // so counter-rotating animations spin the solar corona smoothly around the molten magma core!
        if let Some(p1) = b1.filter(|&p1| (p1 - b0).length() < 0.35) {
            (b0, p1, Some((0u8, 1.0f32)), Some((1u8, 1.0f32)))
        } else {
            (b0, b0, Some((0u8, 1.0f32)), Some((0u8, 1.0f32)))
        }
    } else {
        (orig_ctr, orig_ctr, None, None)
    };

    let mut vertices = Vec::with_capacity(102 + 66);
    let mut normals = Vec::with_capacity(102 + 66);
    let mut weights = if bones.is_empty() { Vec::new() } else { Vec::with_capacity(102 + 66) };
    let mut core_corners = Vec::with_capacity(200 * 3);
    let mut corona_corners = Vec::with_capacity(128 * 3);

    // Inner blazing molten-magma core sphere (`8 * 5^2 = 200` tris, `102` verts)
    append_octa_sphere(&mut vertices, &mut normals, &mut weights, &mut core_corners, core_ctr, core_r, 5, core_bw);
    // Outer translucent heat-refraction & golden-ember solar corona shell (`8 * 4^2 = 128` tris, `66` verts)
    append_octa_sphere(&mut vertices, &mut normals, &mut weights, &mut corona_corners, corona_ctr, corona_r, 4, corona_bw);

    (vertices, normals, weights, core_corners, corona_corners)
}

/// Replaces `Tower_40` `YAM_mRefluxProj`'s flat 2-tri / 4-tri billboard cards
/// (`sfx/reflux_fireball.gf`, Slots 0 [`0` bones, `look_at=1`] & 1 [`2` bones]) with a
/// **3D volumetric solar-magma fireball** (`328` tris total):
/// - Stage 1 (`depth_write = true`, `cull = true`): inner blazing turbulent molten-magma core
///   with dark volcanic crust plates & incandescent orange-gold fissures (`iridescence = -6.0`)!
/// - Stage 3 (`ALPHA_BLENDING`, `depth_write = false`, `cull = true`): outer translucent
///   convective heat-refraction & golden-ember solar corona shell (`Shockwave { strength: -3.0 }`)
///   refracting both the Stage-1 magma core and the `Tower_40` sky/arena cleanly!
pub(super) fn try_build_reflux_fireball_rework(
    orig_mesh: &Mesh,
    bones: &[Mat4],
    scene: &mut LevelSceneData,
) -> Option<ReworkedCharacterMesh> {
    if !(bones.is_empty() || bones.len() == 2) || orig_mesh.vertices.len() > 16 {
        return None;
    }
    let (orig_lo, orig_hi) = orig_mesh_bounds(orig_mesh)?;
    let (vertices, normals, weights, core_corners, corona_corners) =
        build_reflux_fireball_geometry(orig_lo, orig_hi, bones);

    let white_tex = ensure_vfx_white_tex(scene);
    // Stage 1 (non-glass Crystal pass, `depth_write = true`, `cull = true`):
    // Blazing 3D molten-magma core with dark volcanic crust islands & glowing gold veins!
    let core_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Bubble(BubbleLook {
            ior: 1.38,
            iridescence: -6.0, // Sentinel -> `crystal.wgsl::shade_reflux_fireball_core`
            dispersion: 0.35,
            specular: 1.85,
            arcane: false,
            world_scale: 1.0, // >= 0.5 => `depth_write = true`
        }),
        true,
    );
    // Stage 3 (`level post-blend refract`, `ALPHA_BLENDING`, `depth_write = false`, `cull = true`):
    // Translucent optical heat-refraction & golden-ember solar corona shell refracting the
    // Stage-1 magma core and background cleanly with ZERO black patches or white blobs!
    let corona_mat = get_or_register_crystal_vfx_material(
        scene,
        white_tex,
        ModernLook::Shockwave(ShockwaveLook {
            strength: -3.0, // Sentinel -> `crystal.wgsl::shade_reflux_fireball_corona` (Stage 3!)
            dispersion: 0.45,
        }),
        true,
    );

    Some(ReworkedCharacterMesh {
        vertices,
        normals,
        weights,
        parts: vec![
            ReworkedCharPart {
                material: core_mat,
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ambient: [0.0; 4],
                unlit_additive: false,
                corners: core_corners,
                is_liquid_glass: false,
            },
            ReworkedCharPart {
                material: corona_mat,
                diffuse: [1.0, 1.0, 1.0, 1.0],
                ambient: [0.0; 4],
                unlit_additive: false,
                corners: corona_corners,
                is_liquid_glass: false,
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use glam::Vec3;
    use r3_data::gf::Image;

    use super::super::dev_playground::build_dev_playground;
    use super::super::level::TextureLookup;
    use super::super::FlyCamera;
    use crate::modern::ModernMaterials;
    use crate::rework_mesh::MeshReworkIndex;

    /// Live Vulkan multi-angle & close-up verification harness for Bays #07, #24, #33, #105, #108.
    /// Gated on `VFX_FIXES_VERIFY_DIR` so normal `cargo test` runs stay instant.
    #[test]
    fn vfx_fixes_verify_shots() {
        let Some(out_dir) = std::env::var_os("VFX_FIXES_VERIFY_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            panic!("no Rayman 3 install found");
        };
        let _ = std::fs::create_dir_all(&out_dir);

        let instance = crate::gpu::create_instance();
        let adapter = crate::gpu::request_adapter(&instance, None).expect("adapter");
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let (device, queue) = pollster::block_on(adapter.request_device(&egui_wgpu::wgpu::DeviceDescriptor {
            label: Some("vfx_fixes_verify"),
            required_features: optional_hdr,
            required_limits: egui_wgpu::wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: egui_wgpu::wgpu::MemoryHints::Performance,
            trace: Default::default(),
        }))
        .expect("device");

        let size = (1024u32, 768u32);
        let fmt = egui_wgpu::wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&egui_wgpu::wgpu::TextureDescriptor {
            label: Some("vfx_fixes_target"),
            size: egui_wgpu::wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: egui_wgpu::wgpu::TextureDimension::D2,
            format: fmt,
            usage: egui_wgpu::wgpu::TextureUsages::RENDER_ATTACHMENT | egui_wgpu::wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let mut renderer = super::super::Renderer::new(&device, fmt);
        renderer.set_dlss_mode(crate::settings::DlssMode::Off);
        renderer.set_quality(crate::settings::GraphicsQuality::High);

        let modern = ModernMaterials::load(Path::new("/nonexistent"));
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
                images: Some(vec![Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let (data, _) = build_dev_playground(&dir, &modern, &MeshReworkIndex::default(), &mut lookup).expect("playground");
        let bays = data.dev_showcase.clone();
        let mut scene = super::super::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_character_ai(false);

        let look_at = |eye: Vec3, tgt: Vec3| -> FlyCamera {
            let d = (tgt - eye).normalize();
            FlyCamera::new(eye, d.y.atan2(d.x), d.z.clamp(-0.99, 0.99).asin())
        };

        let mut render = |name: &str, eye: Vec3, tgt: Vec3, time_s: f32| {
            let c = look_at(eye, tgt);
            scene.set_modern(&device, &queue, &mut renderer, true);
            scene.set_updated_models(&device, &queue, &mut renderer, true);
            renderer.cancel_era_transition();
            scene.update_characters(&device, &queue, 0.0, &c, false);
            let mut u = super::super::CameraUniform {
                view_proj: c.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [c.position.x, c.position.y, c.position.z, 1.0],
                time: [time_s, 1.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.64, 0.75, 0.88, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(c.position));
            let wi = super::super::water::WaterInput { focus: c.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &scene, &u, &wi, super::super::post::PostOverrides::default());
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
            let out_p = out_dir.join(format!("{name}.png"));
            crate::capture::save_png(&device, &queue, &tex, &out_p).expect("save png");
            eprintln!("Saved {name} -> {}", out_p.display());
        };

        // Bay #07: Vortex Tornado Fist (close-up front-left matching user screenshot + rear checkered collar view!)
        if let Some(b7) = bays.iter().find(|b| b.bay == 7) {
            let f = b7.focus;
            let e_def = b7.inspect_eye;
            render("bay07_vortex_fist_closeup", f + (e_def - f) * 0.58, f, 1.5);
            render("bay07_vortex_fist_rear_checkered", f + Vec3::new(-0.95, 0.72, 0.42), f, 1.5);
        }
        // Also verify Rayman's worn Vortex suit hands are 100% untouched!
        if let Some(bv) = bays.iter().find(|b| b.title.contains("Rayman") && b.title.contains("Vortex")) {
            render("bay_vortex_worn_hands", bv.inspect_eye, bv.focus, 1.5);
        }
        // Bay #33: Hoodmonger Blunderbuss Shot (side close-up at 2 timestamps t=1.50s & t=1.68s to verify ring streak motion!)
        if let Some(b33) = bays.iter().find(|b| b.bay == 33) {
            let f = b33.focus;
            let e_close = f + Vec3::new(-1.35, -1.65, 0.35);
            render("bay33_blunderbuss_t150", e_close, f, 1.50);
            render("bay33_blunderbuss_t168", e_close, f, 1.68);
        }
        // Bay #105: Knaaren Shadow Spirit (front close-up on eyes & body + 3/4 side view of 3D volumetric trail!)
        if let Some(b105) = bays.iter().find(|b| b.bay == 105) {
            let f = b105.focus;
            render("bay105_ghost_front_closeup", f + (b105.inspect_eye - f) * 0.65, f + Vec3::new(0.0, 0.0, 0.20), 1.5);
            render("bay105_ghost_side_volumetric", f + Vec3::new(-4.8, -2.6, 1.2), f + Vec3::new(0.0, 0.6, 0.0), 1.5);
            render("bay105_ghost_rear_volumetric", f + Vec3::new(3.6, 4.4, 1.5), f + Vec3::new(0.0, 0.4, 0.0), 1.5);
        }
        // Bay #108: Giant Rolling Snowball (tight close-up matching user screenshot + full view!)
        if let Some(b108) = bays.iter().find(|b| b.bay == 108) {
            let f = b108.focus;
            render("bay108_snowball_closeup", f + (b108.inspect_eye - f) * 0.62, f, 1.5);
            render("bay108_snowball_full", b108.inspect_eye, f, 1.5);
        }
    }

    /// Exact CPU mirror of `level.wgsl::snowball_oct_decode` for mesh UV/seam verification.
    fn oct_decode_cpu(uv: [f32; 2]) -> Vec3 {
        let fold = |x: f32| -> f32 {
            let f = (x * 0.5).rem_euclid(1.0) * 2.0 - 1.0;
            1.0 - f.abs() * 2.0
        };
        let e0 = fold(uv[0]);
        let e1 = fold(uv[1]);
        let z = 1.0 - e0.abs() - e1.abs();
        let t = (-z).max(0.0);
        let x = e0 + if e0 >= 0.0 { -t } else { t };
        let y = e1 + if e1 >= 0.0 { -t } else { t };
        Vec3::new(x, y, z).normalize()
    }

    /// Verifies that the octahedral snowball mesh has:
    /// 1. Exact closed-manifold vertex & triangle counts (`4*N^2 + 2` verts, `8*N^2` tris),
    /// 2. Zero triangles crossing an octahedral boundary fold (every corner & interior barycentric
    ///    sample decodes smoothly to the exact unit sphere direction with `dot > 0.999`),
    /// 3. Strictly outward-wound triangles and seamless smooth unit normals across all octant edges!
    #[test]
    fn octahedral_snowball_mesh_is_seamless_and_cut_free() {
        let ctr = Vec3::new(1.5, -2.25, 0.75);
        let sz = Vec3::splat(11.4);
        let (verts, norms, corners) = super::build_octahedral_snowball_mesh(ctr, sz);

        let n = super::SNOWBALL_OCT_SUBDIVS;
        assert_eq!(verts.len(), 4 * n * n + 2, "closed octahedral sphere vertex count");
        assert_eq!(corners.len(), 8 * n * n * 3, "octahedral sphere triangle corner count");
        assert_eq!(norms.len(), verts.len());

        // Every vertex has a clean outward unit normal (shared seamlessly across octant edges!).
        for (vi, (&p, &nm)) in verts.iter().zip(norms.iter()).enumerate() {
            let dir = (p - ctr).normalize();
            assert!((nm.length() - 1.0).abs() < 1e-5, "vert {vi} normal must be unit length");
            assert!(nm.dot(dir) > 0.80, "vert {vi} smooth normal must point outward (dot={})", nm.dot(dir));
        }

        // Check every single triangle: no octahedral boundary crossings, continuous interior UV decode,
        // outward winding, and consistent decoded directions across coincident octant-edge corners.
        let mut decoded_by_vert: Vec<Option<Vec3>> = vec![None; verts.len()];
        for (ti, tri) in corners.chunks_exact(3).enumerate() {
            let p0 = verts[tri[0].0 as usize] - ctr;
            let p1 = verts[tri[1].0 as usize] - ctr;
            let p2 = verts[tri[2].0 as usize] - ctr;

            // Outward winding check
            let fn_vec = (p1 - p0).cross(p2 - p0);
            let centroid = p0 + p1 + p2;
            assert!(fn_vec.dot(centroid) > 0.0, "tri {ti} must be outward wound");

            // All 3 corners must lie within [0, 1]^2 and never cross an octahedral cut!
            // In octahedral [-1, 1]^2 space, the fold edges are the diamond diagonals |u|+|v|=1
            // and the axes u=0, v=0. A single octant never spans opposite signs of u or v,
            // nor mixes northern (|u|+|v| < 1) and southern (|u|+|v| > 1) interiors.
            let mut min_eu = f32::INFINITY;
            let mut max_eu = f32::NEG_INFINITY;
            let mut min_ev = f32::INFINITY;
            let mut max_ev = f32::NEG_INFINITY;
            let mut min_l1 = f32::INFINITY;
            let mut max_l1 = f32::NEG_INFINITY;

            for &(vi, uv) in tri {
                assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]), "tri {ti} uv out of [0,1]");
                let eu = uv[0] * 2.0 - 1.0;
                let ev = uv[1] * 2.0 - 1.0;
                min_eu = min_eu.min(eu);
                max_eu = max_eu.max(eu);
                min_ev = min_ev.min(ev);
                max_ev = max_ev.max(ev);
                let l1 = eu.abs() + ev.abs();
                min_l1 = min_l1.min(l1);
                max_l1 = max_l1.max(l1);

                let dec = oct_decode_cpu(uv);
                let pos_dir = (verts[vi as usize] - ctr).normalize();
                // Account for tiny per-axis span normalization difference (`< 1%`) on `orig_sz`.
                assert!(
                    dec.dot(pos_dir) > 0.999,
                    "tri {ti} vert {vi}: oct_decode(uv)={dec:?} vs pos_dir={pos_dir:?} (dot={})",
                    dec.dot(pos_dir)
                );

                // Every corner sharing an octant-boundary vertex must decode to the EXACT same 3D direction!
                if let Some(prev) = decoded_by_vert[vi as usize] {
                    assert!(
                        prev.dot(dec) > 0.999999,
                        "vert {vi} octant seam mismatch: prev={prev:?} vs dec={dec:?}"
                    );
                } else {
                    decoded_by_vert[vi as usize] = Some(dec);
                }
            }

            assert!(
                !(min_eu < -1e-5 && max_eu > 1e-5),
                "tri {ti} crosses octahedral u=0 cut: eu in [{min_eu}, {max_eu}]"
            );
            assert!(
                !(min_ev < -1e-5 && max_ev > 1e-5),
                "tri {ti} crosses octahedral v=0 cut: ev in [{min_ev}, {max_ev}]"
            );
            assert!(
                !(min_l1 < 1.0 - 1e-5 && max_l1 > 1.0 + 1e-5),
                "tri {ti} crosses octahedral equator fold |u|+|v|=1: l1 in [{min_l1}, {max_l1}]"
            );

            // Interior barycentric interpolation test: hardware linear UV interpolation inside the
            // triangle must decode continuously right onto the triangle's spherical direction!
            let uv_mid = [
                (tri[0].1[0] + tri[1].1[0] + tri[2].1[0]) / 3.0,
                (tri[0].1[1] + tri[1].1[1] + tri[2].1[1]) / 3.0,
            ];
            let dec_mid = oct_decode_cpu(uv_mid);
            let dir_mid = (p0 + p1 + p2).normalize();
            assert!(
                dec_mid.dot(dir_mid) > 0.999,
                "tri {ti} interior interpolated oct_decode={dec_mid:?} vs dir_mid={dir_mid:?} (dot={})",
                dec_mid.dot(dir_mid)
            );
        }
    }

    #[test]
    fn gpu_verify_doctor_office_and_shockwave() {
        use crate::render::{
            characters::CharacterSceneData, level, post::PostOverrides, water, wind::WindUniform, CameraUniform,
            FlyCamera, LevelScene, LevelSceneData, Renderer,
        };
        let Some(out_dir) = std::env::var_os("SHOCKWAVE_PREVIEW_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let Some(dir) = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
        else {
            panic!("no Rayman 3 install found");
        };
        let _ = std::fs::create_dir_all(&out_dir);

        let modern = crate::modern::ModernMaterials::load(std::path::Path::new("/nonexistent"));
        let archives: Vec<_> = ["tex32_1.cnt", "tex32_2.cnt"]
            .into_iter()
            .filter_map(|f| r3_data::cnt::CntArchive::open(dir.join(f)).ok())
            .collect();
        let mut lookup = |path: &str| -> level::TextureLookup {
            for a in &archives {
                if let Some(entry) = a.entries().iter().find(|e| e.path.eq_ignore_ascii_case(path)) {
                    if let Ok(bytes) = a.read(entry) {
                        if let Ok(t) = r3_data::gf::decode(&bytes) {
                            return level::TextureLookup { source: None, images: Some(t.mips) };
                        }
                    }
                }
            }
            level::TextureLookup {
                source: None,
                images: Some(vec![r3_data::gf::Image { width: 1, height: 1, rgba: vec![128, 128, 128, 255] }]),
            }
        };

        let instance = crate::gpu::create_instance();
        let adapter = crate::gpu::request_adapter(&instance, None).expect("adapter");
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let (device, queue) = pollster::block_on(adapter.request_device(&egui_wgpu::wgpu::DeviceDescriptor {
            label: Some("shockwave_verify"),
            required_features: optional_hdr,
            required_limits: egui_wgpu::wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: egui_wgpu::wgpu::MemoryHints::Performance,
            trace: Default::default(),
        }))
        .expect("device");

        let size = (1024u32, 768u32);
        let fmt = egui_wgpu::wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&egui_wgpu::wgpu::TextureDescriptor {
            label: Some("sw_target"),
            size: egui_wgpu::wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: egui_wgpu::wgpu::TextureDimension::D2,
            format: fmt,
            usage: egui_wgpu::wgpu::TextureUsages::RENDER_ATTACHMENT | egui_wgpu::wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let mut renderer = Renderer::new(&device, fmt);
        renderer.set_dlss_mode(crate::settings::DlssMode::Off);
        renderer.set_quality(crate::settings::GraphicsQuality::High);

        let level = r3_data::level::Level::load(&dir, "menu_10").expect("menu_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("geo");
        let chars = r3_data::level::character::Characters::read(&level).expect("chars");
        let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).expect("ai"));
        let mut data = LevelSceneData::build(&level, &geo, &modern, &mut lookup);
        data.characters = CharacterSceneData::build(&level, chars.clone(), &mut data, &modern, &mut lookup);
        let mut w = r3_sim::World::new(&level, ai, &chars);

        let snipe_id = w.find("FHF_YAM_M_CagouSnipeBase_I1").expect("sniper");
        let snipe_pos = w.actors[snipe_id].position();

        // Unobstructed camera left of the staircase looking directly across the bright white/gold
        // stained-glass floor (`ptz_vitrail01.gf`, z = -113.1) at the sniper, two shots, and blast!
        let eye = snipe_pos + Vec3::new(-9.5, -13.5, 3.2);
        let target = snipe_pos + Vec3::new(-4.5, -1.5, 1.8);
        let dir_v = (target - eye).normalize();
        let cam = FlyCamera::new(eye, dir_v.y.atan2(dir_v.x), dir_v.z.clamp(-0.99, 0.99).asin());

        // Position two Blunderbuss shots flying straight over the open bright glass floor!
        let shot_dir = (eye - (snipe_pos + Vec3::new(-7.0, -2.0, 1.4))).normalize();
        let proj_ids: Vec<_> = w
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| a.name.contains("CagProjectile"))
            .map(|(i, _)| i)
            .collect();
        for (idx, &pid) in proj_ids.iter().take(2).enumerate() {
            let p = if idx == 0 {
                snipe_pos + Vec3::new(-8.2, -5.8, 1.25)
            } else {
                snipe_pos + Vec3::new(-6.6, -4.6, 1.55)
            };
            let right = shot_dir.cross(Vec3::Z).normalize_or(Vec3::X);
            let up = right.cross(shot_dir).normalize_or(Vec3::Z);
            let mut m = glam::Mat4::from_translation(p);
            m.x_axis = right.extend(0.0);
            m.y_axis = shot_dir.extend(0.0);
            m.z_axis = up.extend(0.0);
            w.actors[pid].transform = m;
            w.actors[pid].spo_flags &= !0x02;
            w.actors[pid].active = true;
        }

        // Shock Rocket detonation cleanly visible over the open bright white/gold glass floor!
        let blast_pos = snipe_pos + Vec3::new(-3.2, -3.0, 2.5);
        w.effects.emit_rocket_explosion(blast_pos);
        for sw in &mut w.effects.shockwaves {
            sw.age = 0.14;
        }
        for vfx in &mut w.effects.volumetric_fx {
            vfx.age = 0.14;
        }

        data.world = Some(w);
        let mut scene = LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_modern(&device, &queue, &mut renderer, true);

        let render_shot = |renderer: &mut Renderer, scene: &mut LevelScene, time: f32, fname: &str| {
            scene.update_characters(&device, &queue, 0.0, &cam, false);
            let mut u = CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [time, 1.0, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.12, 0.14, 0.24, 1.0],
                clip: [0.0; 4],
                wind: WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam.position));
            let wi = water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(&device, &queue, &mut enc, &view, size, scene, &u, &wi, PostOverrides::default());
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
            crate::capture::save_png(&device, &queue, &tex, &out_dir.join(fname)).expect("save png");
        };

        render_shot(&mut renderer, &mut scene, 1.4, "menu10_open_floor_fixed.png");

        if let Some(world) = scene.world_mut() {
            for sw in &mut world.effects.shockwaves {
                sw.age = 0.25;
            }
            for vfx in &mut world.effects.volumetric_fx {
                vfx.age = 0.25;
            }
        }
        render_shot(&mut renderer, &mut scene, 1.5, "menu10_open_floor_expanded.png");
    }

    #[test]
    fn post_blend_vfx_routing_separates_stage1_stage2_and_stage3_draws() {
        // Verify that Doctor's Office glass floors (`Glass`) stay in Stage 2,
        // inner plasma cores (`iridescence in (-2.5, -1.5]`) route to post-blend emissive,
        // and shockwaves / Doppler cones / ghost trails / standalone bubbles route to Stage 3
        // so none of them ever sample a stale pre-glass backdrop.
        use crate::modern::{BubbleLook, CrystalLook, GlassLook, ModernLook, ShockwaveLook};
        let is_emissive = |look: &ModernLook| {
            matches!(look, ModernLook::Bubble(b) if b.iridescence <= -1.5 && b.iridescence > -2.5)
        };
        let is_refract = |look: &ModernLook| {
            matches!(
                look,
                ModernLook::HeatHaze(_)
                    | ModernLook::VortexTornado(_)
                    | ModernLook::Shockwave(_)
            ) || matches!(look, ModernLook::Bubble(b) if b.iridescence >= 0.0)
        };
        let is_glass = |look: &ModernLook| {
            matches!(
                look,
                ModernLook::Glass(_)
                    | ModernLook::Crystal(CrystalLook { diamond: true, .. })
                    | ModernLook::RuneShield(_)
            )
        };

        let glass_floor = ModernLook::Glass(GlassLook {
            ior: 1.5,
            transparency: 0.7,
            bump: 0.1,
            specular: 1.0,
            scale: 1.0,
            imperfections: 0.0,
        });
        let shockwave = ModernLook::Shockwave(ShockwaveLook { strength: 1.55, dispersion: 0.72 });
        let doppler = ModernLook::Shockwave(ShockwaveLook { strength: -2.0, dispersion: 0.85 });
        let ghost_trail = ModernLook::Shockwave(ShockwaveLook { strength: -1.0, dispersion: 0.72 });
        let plasma_core = ModernLook::Bubble(BubbleLook {
            ior: 1.35,
            iridescence: -2.0,
            dispersion: 0.45,
            specular: 2.0,
            arcane: false,
            world_scale: 0.35,
        });
        let plasma_aura = ModernLook::Bubble(BubbleLook {
            ior: 1.32,
            iridescence: -2.25,
            dispersion: 0.45,
            specular: 2.0,
            arcane: false,
            world_scale: 0.35,
        });
        let soap_bubble = ModernLook::Bubble(BubbleLook {
            ior: 1.36,
            iridescence: 1.65,
            dispersion: 0.88,
            specular: 1.85,
            arcane: false,
            world_scale: 1.0,
        });
        let ice_bubble = ModernLook::Bubble(BubbleLook {
            ior: 1.05,
            iridescence: -1.0,
            dispersion: 0.15,
            specular: 2.2,
            arcane: false,
            world_scale: 0.35,
        });
        let ghost_body = ModernLook::Bubble(BubbleLook {
            ior: 1.24,
            iridescence: -3.0,
            dispersion: 0.72,
            specular: 1.6,
            arcane: false,
            world_scale: 1.0,
        });
        let teensie_ghost_body = ModernLook::Bubble(BubbleLook {
            ior: 1.18,
            iridescence: -4.0,
            dispersion: 0.28,
            specular: 1.15,
            arcane: false,
            world_scale: 1.0,
        });
        let teensie_ghost_hem = ModernLook::Bubble(BubbleLook {
            ior: 1.14,
            iridescence: -4.5,
            dispersion: 0.22,
            specular: 0.90,
            arcane: false,
            world_scale: 1.0,
        });
        let reflux_magma_core = ModernLook::Bubble(BubbleLook {
            ior: 1.38,
            iridescence: -6.0,
            dispersion: 0.35,
            specular: 1.85,
            arcane: false,
            world_scale: 1.0,
        });
        let reflux_solar_corona = ModernLook::Shockwave(ShockwaveLook {
            strength: -3.0,
            dispersion: 0.45,
        });

        assert!(is_glass(&glass_floor) && !is_refract(&glass_floor) && !is_emissive(&glass_floor));
        for vfx in [&shockwave, &doppler, &ghost_trail, &soap_bubble, &reflux_solar_corona] {
            assert!(is_refract(vfx) && !is_glass(vfx) && !is_emissive(vfx));
        }
        for core in [&plasma_core, &plasma_aura] {
            assert!(is_emissive(core) && !is_refract(core) && !is_glass(core));
        }
        for stage1 in [&ice_bubble, &ghost_body, &teensie_ghost_body, &teensie_ghost_hem, &reflux_magma_core] {
            assert!(!is_glass(stage1) && !is_refract(stage1) && !is_emissive(stage1));
        }
    }

    #[test]
    fn reflux_fireball_3d_spheres_have_positive_volume_and_clean_weights() {
        use glam::Mat4;
        // Test both Slot 0 (rigid, 0 bones) and Slot 1 (skinned, 2 bones) bounds from Tower_40.
        let cases: [(&str, Vec3, Vec3, Vec<Mat4>); 2] = [
            (
                "slot0_rigid",
                Vec3::new(0.0, -1.228448, -1.228448),
                Vec3::new(0.0, 1.228448, 1.228448),
                Vec::new(),
            ),
            (
                "slot1_2bone",
                Vec3::new(-1.228448, -1.228448, -1.05),
                Vec3::new(1.228448, 1.228448, 0.0),
                vec![Mat4::IDENTITY, Mat4::IDENTITY],
            ),
        ];

        for (label, lo, hi, bones) in cases {
            let (verts, norms, weights, core_corners, corona_corners) =
                super::build_reflux_fireball_geometry(lo, hi, &bones);
            assert_eq!(core_corners.len(), 200 * 3, "{label}: inner magma core should have 200 tris");
            assert_eq!(corona_corners.len(), 128 * 3, "{label}: outer corona shell should have 128 tris");
            assert_eq!(verts.len(), norms.len());
            if bones.is_empty() {
                assert!(weights.is_empty(), "{label}: rigid slot must have empty weights");
            } else {
                assert_eq!(weights.len(), verts.len(), "{label}: skinned slot must weight every vertex");
                for (vi, ws) in weights.iter().enumerate() {
                    let sum: f32 = ws.iter().map(|(_, w)| *w).sum();
                    assert!((sum - 1.0).abs() < 1e-5, "{label} vert {vi} weights must sum to 1");
                    assert!(ws.iter().all(|&(b, _)| (b as usize) < bones.len()), "{label} vert {vi} bone in range");
                }
            }

            // Compute exact 6× signed volume (`vol6 > 0`) for BOTH concentric 3D spheres!
            for (part_name, corners) in [("core", &core_corners), ("corona", &corona_corners)] {
                let mut sum_p = Vec3::ZERO;
                let mut cnt = 0usize;
                for &(vi, _) in corners {
                    sum_p += verts[vi as usize];
                    cnt += 1;
                }
                let ctr = sum_p / cnt.max(1) as f32;
                let mut vol6 = 0.0f32;
                for tri in corners.chunks_exact(3) {
                    let a = verts[tri[0].0 as usize] - ctr;
                    let b = verts[tri[1].0 as usize] - ctr;
                    let c = verts[tri[2].0 as usize] - ctr;
                    let tri_vol6 = a.dot(b.cross(c));
                    assert!(tri_vol6 > 0.0, "{label}/{part_name}: triangle must be outward CCW wound");
                    vol6 += tri_vol6;
                }
                assert!(vol6 > 0.5, "{label}/{part_name}: closed 3D sphere must have positive volume (vol6={vol6})");
            }
            for (vi, &n) in norms.iter().enumerate() {
                assert!((n.length() - 1.0).abs() < 1e-5, "{label} vert {vi} normal must be unit length");
            }
        }
    }
}
