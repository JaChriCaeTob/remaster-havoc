//! Sculpted 3D Knaaren climbable teeth-wall upgrade for `knagrott/kna_varap.gf`
//! (all **13 static draws across 3 campaign levels**: `Knaar_10` [3], `Knaar_30` [8],
//! and `Knaar_45` [2]).
//!
//! Replaces Ubisoft's flat 2D painted fang tiles with genuine watertight 3D sculpted
//! curved ivory fangs erupting out of dark recessed sandstone sockets using a clean
//! **Two-Draw Architecture** that preserves 100% exact collision, cavern seam
//! continuity, and atomic Classic 2003 (`F1`) / Original Models (`M`) toggling:
//!
//! 1. **Backing Cliff Wall Draw (0 extra wall tris)**:
//!    - Single-layer draws (`layer[0] == knagrott/kna_varap.gf`, 12/13 draws): swaps
//!      `d.modern_material` to our Cycles-baked 512×512 seamless tileable sandstone +
//!      43 sculpted dark socket cavities PBR material (`knaaren_teeth_wall_rock_{albedo,pbr}.png`,
//!      DirectX `NEG_Y` normals, raytraced 3D fang contact AO, `roughness 0.78..0.94`,
//!      `metallic = 0.0`, `albedo.a == 0`, ZERO flat painted 2D white teeth underneath).
//!    - Two-layer blended draw (`Knaar_10 node=203 p=11`, where `layer[0]` is
//!      `knagrott/kna_growall01txy.gf` on `uv0` and `layer[1]` is `knagrott/kna_varap.gf`
//!      on `uv1` with per-vertex border feathering `weights[1]`): clones the 2-layer
//!      material keeping `layer[0]` untouched for seamless cavern rock blending and swaps
//!      only `layer[1]` to our opaque rock+sockets texture (`A = 255`), while reading
//!      `uv1` and `weights[1]` to smoothly feather fang scale along the rock borders.
//!    - Sets `d.modern_vertices = Some(wall_range)` so `level.rs` gates `d.modern_material`
//!      strictly on `feat.modern_models`, keeping the backing sockets and 3D fangs in 100%
//!      atomic lockstep across Classic 2003 (`F1`), Original Models (`M`), and Modern mode.
//! 2. **Companion 3D Sculpted Ivory Fangs Draw (`vertices: 0..0`, `modern_vertices: Some(...)`)**:
//!    - Matches all 43 staggered curved fangs & iconic triple/twin clusters traced 1:1 from
//!      `knagrott/kna_varap.gf` via exact per-triangle UV Jacobian `(T_u, T_v)` mapping.
//!    - Each fang is a watertight closed C¹ cubic-arch sculpted bone claw (`8`-sided ovoid ×
//!      `4` rings + sharp tip apex + buried flat base cap = `62` tris/fang in Hero LOD;
//!      automatic `6`-sided `46`-tri Lean fallback above `18,000` tris/draw), strictly
//!      `vol6 > 0` with `0` flipped normals, seated deep inside the dark socket (`-root_sink`
//!      along `-N`) and arching proudly outward along `+N` (`0.28..1.02` units) with smooth
//!      interpolated cave RLI vertex colors and Cycles-baked 512×512 fossilized ivory PBR
//!      (`knaaren_teeth_wall_fang_{albedo,pbr}.png`, dark smoky root collar -> fluted bone
//!      shaft -> polished ivory claw tip, `metallic = 0.0`, `albedo.a == 0`).

use std::collections::HashSet;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;

use super::level::{
    DrawData, LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex,
};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const ATLAS_SIZE: u32 = 512;

const ROCK_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/knaaren_teeth_wall_rock_albedo.png");
const ROCK_PBR_PNG: &[u8] = include_bytes!("../../assets/knaaren_teeth_wall_rock_pbr.png");
const FANG_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/knaaren_teeth_wall_fang_albedo.png");
const FANG_PBR_PNG: &[u8] = include_bytes!("../../assets/knaaren_teeth_wall_fang_pbr.png");

const ROCK_ALBEDO_TEX_PATH: &str = "procedural/knaaren_teeth_wall_rock_albedo.gf";
const ROCK_OPAQUE_TEX_PATH: &str = "procedural/knaaren_teeth_wall_rock_opaque.gf";
const ROCK_PBR_TEX_PATH: &str = "procedural/knaaren_teeth_wall_rock_pbr.gf";
const FANG_ALBEDO_TEX_PATH: &str = "procedural/knaaren_teeth_wall_fang_albedo.gf";
const FANG_PBR_TEX_PATH: &str = "procedural/knaaren_teeth_wall_fang_pbr.gf";

/// Hard per-draw triangle ceiling for emitted 3D fangs (all 13 real draws fit in Hero LOD!).
const MAX_DRAW_TRIS: usize = 18_000;

/// Spatial deduplication quantization scale (`0.10` game units) so fangs near shared
/// triangle edges are emitted strictly once.
const ROOT_DEDUP_SCALE: f32 = 10.0;

/// Minimum `weights[1]` blend weight on 2-layer blended walls (`Knaar_10 node=203 p=11`)
/// below which fangs are suppressed in the surrounding `kna_growall01txy` rock border.
const BLEND_WEIGHT_MIN: f32 = 0.22;

/// Exact 1:1 fang layout descriptor traced directly from `knagrott/kna_varap.gf` in
/// top-down `level.rs` UV space (`u ∈ [0..1]` left->right, `v ∈ [0..1]` top->bottom).
#[derive(Clone, Copy)]
struct FangDef {
    u_root: f32,
    v_root: f32,
    u_tip: f32,
    v_tip: f32,
    bend_v: f32,
    r_uv: f32,
}

const FANG_LAYOUT: [FangDef; 43] = [
    // --- Row 1 (v = 0.02..0.11) ---
    FangDef { u_root: 0.052, v_root: 0.048, u_tip: 0.218, v_tip: 0.064, bend_v: -0.011, r_uv: 0.021 },
    FangDef { u_root: 0.256, v_root: 0.073, u_tip: 0.318, v_tip: 0.091, bend_v: -0.005, r_uv: 0.013 },
    FangDef { u_root: 0.410, v_root: 0.077, u_tip: 0.550, v_tip: 0.114, bend_v: -0.009, r_uv: 0.019 },
    FangDef { u_root: 0.516, v_root: 0.063, u_tip: 0.724, v_tip: 0.022, bend_v: 0.013, r_uv: 0.022 },
    FangDef { u_root: 0.950, v_root: 0.065, u_tip: 0.782, v_tip: 0.052, bend_v: 0.009, r_uv: 0.019 },
    // --- Row 2 (v = 0.11..0.26) ---
    FangDef { u_root: 0.305, v_root: 0.148, u_tip: 0.076, v_tip: 0.155, bend_v: -0.012, r_uv: 0.021 },
    FangDef { u_root: 0.292, v_root: 0.256, u_tip: 0.064, v_tip: 0.206, bend_v: 0.016, r_uv: 0.024 },
    FangDef { u_root: 0.578, v_root: 0.175, u_tip: 0.802, v_tip: 0.117, bend_v: 0.012, r_uv: 0.023 },
    FangDef { u_root: 0.556, v_root: 0.228, u_tip: 0.774, v_tip: 0.186, bend_v: -0.008, r_uv: 0.019 },
    FangDef { u_root: 0.830, v_root: 0.163, u_tip: 0.960, v_tip: 0.166, bend_v: -0.005, r_uv: 0.014 },
    FangDef { u_root: 0.516, v_root: 0.263, u_tip: 0.392, v_tip: 0.222, bend_v: 0.007, r_uv: 0.016 },
    // --- Row 3 (v = 0.27..0.42) ---
    FangDef { u_root: 0.574, v_root: 0.312, u_tip: 0.424, v_tip: 0.293, bend_v: -0.007, r_uv: 0.018 },
    FangDef { u_root: 0.072, v_root: 0.357, u_tip: 0.264, v_tip: 0.308, bend_v: 0.012, r_uv: 0.022 },
    FangDef { u_root: 0.032, v_root: 0.409, u_tip: 0.172, v_tip: 0.413, bend_v: 0.006, r_uv: 0.016 },
    FangDef { u_root: 0.530, v_root: 0.393, u_tip: 0.350, v_tip: 0.336, bend_v: 0.018, r_uv: 0.022 },
    FangDef { u_root: 0.390, v_root: 0.390, u_tip: 0.310, v_tip: 0.371, bend_v: 0.005, r_uv: 0.012 },
    // Right-mid iconic triple cluster:
    FangDef { u_root: 0.672, v_root: 0.308, u_tip: 0.850, v_tip: 0.309, bend_v: -0.005, r_uv: 0.015 },
    FangDef { u_root: 0.644, v_root: 0.350, u_tip: 0.890, v_tip: 0.336, bend_v: 0.006, r_uv: 0.021 },
    FangDef { u_root: 0.664, v_root: 0.394, u_tip: 0.928, v_tip: 0.382, bend_v: -0.007, r_uv: 0.016 },
    // --- Row 4 (v = 0.42..0.56) ---
    FangDef { u_root: 0.066, v_root: 0.502, u_tip: 0.268, v_tip: 0.422, bend_v: 0.024, r_uv: 0.025 },
    FangDef { u_root: 0.116, v_root: 0.562, u_tip: 0.214, v_tip: 0.532, bend_v: 0.009, r_uv: 0.015 },
    FangDef { u_root: 0.396, v_root: 0.501, u_tip: 0.340, v_tip: 0.487, bend_v: 0.004, r_uv: 0.012 },
    FangDef { u_root: 0.370, v_root: 0.536, u_tip: 0.284, v_tip: 0.520, bend_v: 0.004, r_uv: 0.013 },
    FangDef { u_root: 0.512, v_root: 0.468, u_tip: 0.700, v_tip: 0.432, bend_v: 0.010, r_uv: 0.019 },
    FangDef { u_root: 0.464, v_root: 0.511, u_tip: 0.598, v_tip: 0.522, bend_v: -0.006, r_uv: 0.016 },
    FangDef { u_root: 0.654, v_root: 0.526, u_tip: 0.782, v_tip: 0.546, bend_v: -0.006, r_uv: 0.017 },
    FangDef { u_root: 0.954, v_root: 0.510, u_tip: 0.846, v_tip: 0.467, bend_v: 0.009, r_uv: 0.016 },
    // --- Row 5 (v = 0.56..0.79) ---
    // Center-left hero triple cluster:
    FangDef { u_root: 0.522, v_root: 0.594, u_tip: 0.252, v_tip: 0.576, bend_v: 0.007, r_uv: 0.019 },
    FangDef { u_root: 0.538, v_root: 0.652, u_tip: 0.280, v_tip: 0.626, bend_v: 0.013, r_uv: 0.024 },
    FangDef { u_root: 0.494, v_root: 0.722, u_tip: 0.254, v_tip: 0.660, bend_v: 0.022, r_uv: 0.024 },
    // Left staggered slim claws:
    FangDef { u_root: 0.240, v_root: 0.668, u_tip: 0.104, v_tip: 0.634, bend_v: 0.006, r_uv: 0.013 },
    FangDef { u_root: 0.314, v_root: 0.746, u_tip: 0.134, v_tip: 0.700, bend_v: 0.012, r_uv: 0.017 },
    FangDef { u_root: 0.190, v_root: 0.784, u_tip: 0.042, v_tip: 0.734, bend_v: 0.012, r_uv: 0.017 },
    // Right bold duo:
    FangDef { u_root: 0.708, v_root: 0.678, u_tip: 0.942, v_tip: 0.660, bend_v: -0.011, r_uv: 0.025 },
    FangDef { u_root: 0.668, v_root: 0.774, u_tip: 0.920, v_tip: 0.710, bend_v: 0.014, r_uv: 0.024 },
    // --- Row 6 (v = 0.80..0.98) ---
    FangDef { u_root: 0.328, v_root: 0.900, u_tip: 0.080, v_tip: 0.814, bend_v: 0.022, r_uv: 0.026 },
    FangDef { u_root: 0.386, v_root: 0.972, u_tip: 0.148, v_tip: 0.932, bend_v: 0.012, r_uv: 0.019 },
    FangDef { u_root: 0.318, v_root: 0.836, u_tip: 0.384, v_tip: 0.858, bend_v: -0.005, r_uv: 0.012 },
    FangDef { u_root: 0.382, v_root: 0.826, u_tip: 0.452, v_tip: 0.850, bend_v: -0.005, r_uv: 0.012 },
    FangDef { u_root: 0.568, v_root: 0.956, u_tip: 0.494, v_tip: 0.926, bend_v: 0.006, r_uv: 0.014 },
    // Bottom-right twin long fangs:
    FangDef { u_root: 0.952, v_root: 0.838, u_tip: 0.642, v_tip: 0.878, bend_v: -0.025, r_uv: 0.023 },
    FangDef { u_root: 0.942, v_root: 0.898, u_tip: 0.658, v_tip: 0.912, bend_v: -0.006, r_uv: 0.018 },
    FangDef { u_root: 0.836, v_root: 0.968, u_tip: 0.982, v_tip: 0.924, bend_v: 0.010, r_uv: 0.018 },
];

/// Identifies whether `path` is Rayman 3's Knaaren climbable teeth-wall texture
/// (`knagrott/kna_varap.gf` or `.tga`, case- and slash-insensitive).
///
/// Strictly rejects non-Knaaren climbable wall textures such as `wood/wood_varap.gf`,
/// `concile/con_varap.gf`, and `bonus/pi2_varappe03_cj_ps2.gf`.
pub(crate) fn is_knaaren_teeth_wall_texture(path: &str) -> bool {
    let norm = path.trim().to_ascii_lowercase().replace('\\', "/");
    let has_tail = |file: &str| {
        let needle = format!("knagrott/{file}");
        norm == needle || norm.ends_with(&format!("/{needle}"))
    };
    has_tail("kna_varap.gf") || has_tail("kna_varap.tga")
}

/// Summary statistics returned by [`build_knaaren_teeth_wall_fangs`].
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TeethWallStats {
    pub input_triangles: usize,
    pub emitted_fangs: usize,
    pub tris_per_fang: usize,
    pub output_triangles: usize,
}

// =============================================================================
// OnceLock-Cached Cycles-Baked 512×512 PBR Atlas Decoding & Material Registration
// =============================================================================

struct BakedTeethWallTextures {
    rock_albedo_mips: Vec<Vec<u8>>,
    rock_opaque_mips: Vec<Vec<u8>>,
    rock_pbr_mips: Vec<Vec<u8>>,
    fang_albedo_mips: Vec<Vec<u8>>,
    fang_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8], label: &str) -> Image {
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
    assert_eq!(info.width, ATLAS_SIZE, "{label} width");
    assert_eq!(info.height, ATLAS_SIZE, "{label} height");
    Image { width: info.width, height: info.height, rgba }
}

fn baked_teeth_wall_textures() -> &'static BakedTeethWallTextures {
    static CACHE: OnceLock<BakedTeethWallTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        let rock_alb_img = decode_rgba_png(ROCK_ALBEDO_PNG, "knaaren_teeth_wall_rock_albedo");
        let mut rock_opaque_rgba = rock_alb_img.rgba.clone();
        for px in rock_opaque_rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let rock_opaque_img = Image {
            width: rock_alb_img.width,
            height: rock_alb_img.height,
            rgba: rock_opaque_rgba,
        };
        let rock_pbr_img = decode_rgba_png(ROCK_PBR_PNG, "knaaren_teeth_wall_rock_pbr");
        let fang_alb_img = decode_rgba_png(FANG_ALBEDO_PNG, "knaaren_teeth_wall_fang_albedo");
        let fang_pbr_img = decode_rgba_png(FANG_PBR_PNG, "knaaren_teeth_wall_fang_pbr");

        let td_ra = TextureData::from_images(vec![rock_alb_img]).expect("rock albedo mips");
        let td_ro = TextureData::from_images(vec![rock_opaque_img]).expect("rock opaque mips");
        let td_rp = TextureData::from_images(vec![rock_pbr_img]).expect("rock pbr mips");
        let td_fa = TextureData::from_images(vec![fang_alb_img]).expect("fang albedo mips");
        let td_fp = TextureData::from_images(vec![fang_pbr_img]).expect("fang pbr mips");

        BakedTeethWallTextures {
            rock_albedo_mips: td_ra.mips,
            rock_opaque_mips: td_ro.mips,
            rock_pbr_mips: td_rp.mips,
            fang_albedo_mips: td_fa.mips,
            fang_pbr_mips: td_fp.mips,
        }
    })
}

/// Pre-decodes and builds mipmaps for both Cycles-baked 512×512 Knaaren teeth-wall PBR
/// atlases off the frame thread so entering `Knaar_10`/`Knaar_30`/`Knaar_45` incurs zero hitch.
pub(crate) fn prewarm() {
    let _ = baked_teeth_wall_textures();
}

fn get_or_register_tex_slot(scene: &mut LevelSceneData, path: &str, mips: &[Vec<u8>]) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == path) {
        return slot;
    }
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: path.into(),
        source: None,
        data: TextureData {
            format: egui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: mips.to_vec(),
            alpha: AlphaUse::None,
            max_alpha: 255,
        },
        transparent: false,
        light: false,
    });
    slot
}

/// Registers (or reuses) the seamless tileable rock+sockets `PbrCharacter` material
/// for single-layer `knagrott/kna_varap.gf` wall draws.
fn get_or_register_rock_pbr_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == ROCK_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_teeth_wall_textures();
    let tex0 = get_or_register_tex_slot(scene, ROCK_ALBEDO_TEX_PATH, &baked.rock_albedo_mips);
    let tex1 = get_or_register_tex_slot(scene, ROCK_PBR_TEX_PATH, &baked.rock_pbr_mips);
    let wrap = Wrap { repeat_u: true, repeat_v: true, mirror_u: false, mirror_v: false };

    let slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1, wrap, scroll: [0.0; 2], sphere_map: false },
        ],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        // `emissive_boost >= 0.5` activates baked `PbrCharacter` mode on static geometry
        // (`albedo.a == 0` guarantees strictly zero emissive glow).
        modern: Some(ModernLook::PbrCharacter(PbrCharacterLook {
            emissive_boost: 0.65,
            normal_strength: 1.30,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    slot
}

/// Clones a 2-layer vertex-blended cavern wall material (e.g. `Knaar_10 node=203 p=11`:
/// `layer[0] = kna_growall01txy.gf`, `layer[1] = kna_varap.gf`), preserving `layer[0]`
/// and border feathering while swapping only `layer[1]` to our opaque sculpted rock+sockets
/// albedo texture (`A = 255`, zero flat painted 2D white teeth!).
fn get_or_register_blended_rock_material(
    scene: &mut LevelSceneData,
    orig_mat_idx: usize,
) -> usize {
    let baked = baked_teeth_wall_textures();
    let rock_opaque_tex = get_or_register_tex_slot(scene, ROCK_OPAQUE_TEX_PATH, &baked.rock_opaque_mips);

    let orig = &scene.materials[orig_mat_idx];
    let l0_tex = orig.layers[0].texture;
    let sector_fog = orig.sector_fog;
    let operation = orig.operation;
    let layer0_op = orig.layer0_op;

    if let Some(existing) = scene.materials.iter().position(|m| {
        m.layers.len() == 2
            && m.layers[0].texture == l0_tex
            && m.layers[1].texture == rock_opaque_tex
            && m.operation == operation
            && m.layer0_op == layer0_op
            && m.sector_fog == sector_fog
    }) {
        return existing;
    }

    let layers: Vec<LayerData> = orig
        .layers
        .iter()
        .enumerate()
        .map(|(li, l)| LayerData {
            texture: if li == 1 { rock_opaque_tex } else { l.texture },
            wrap: l.wrap,
            scroll: l.scroll,
            sphere_map: l.sphere_map,
        })
        .collect();
    let new_mat = MaterialData {
        layers,
        layer0_op: orig.layer0_op,
        operation: orig.operation,
        additive: orig.additive,
        weighted: orig.weighted,
        cull: orig.cull,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: orig.modern,
        receives_shadow: orig.receives_shadow,
        source: None,
        sector_fog,
        glitch_wall: orig.glitch_wall,
    };
    let slot = scene.materials.len();
    scene.materials.push(new_mat);
    slot
}

/// Registers (or reuses) the shared 512×512 sculpted ivory fang `PbrCharacter` material
/// (`repeat_u: true` seamlessly around circumference, `repeat_v: false` root->tip, `cull: true`).
fn get_or_register_fang_material(
    scene: &mut LevelSceneData,
    sector_fog: SectorFogOverride,
) -> usize {
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.sector_fog == sector_fog
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == FANG_ALBEDO_TEX_PATH)
    }) {
        return existing;
    }

    let baked = baked_teeth_wall_textures();
    let tex0 = get_or_register_tex_slot(scene, FANG_ALBEDO_TEX_PATH, &baked.fang_albedo_mips);
    let tex1 = get_or_register_tex_slot(scene, FANG_PBR_TEX_PATH, &baked.fang_pbr_mips);
    let wrap = Wrap { repeat_u: true, repeat_v: false, mirror_u: false, mirror_v: false };

    let slot = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![
            LayerData { texture: tex0, wrap, scroll: [0.0; 2], sphere_map: false },
            LayerData { texture: tex1, wrap, scroll: [0.0; 2], sphere_map: false },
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
            emissive_boost: 0.65,
            normal_strength: 1.22,
        })),
        receives_shadow: true,
        source: None,
        sector_fog,
        glitch_wall: false,
    });
    slot
}

// =============================================================================
// Public Scene Upgrade Entry Point (Two-Draw Architecture)
// =============================================================================

/// Upgrades every static `knagrott/kna_varap.gf` climbable teeth wall in `scene` with
/// Cycles-baked sandstone+sockets rock materials and watertight 3D sculpted curved ivory
/// fangs in Modern + Updated Models mode, leaving Classic 2003 (`F1`) and Original Models
/// (`M`) 100% untouched.
///
/// Designed to be invoked right after `super::static_geo::refine_static_geometry(&mut out)`
/// so emitted 3D fangs seat flush onto any PN-triangle-refined cavern cliff curvature.
pub(crate) fn upgrade_knaaren_teeth_walls(scene: &mut LevelSceneData) {
    let orig_draw_count = scene.draws.len();

    // Collect candidate draw indices & which layer carries `knagrott/kna_varap.gf` (`0` or `1`).
    let mut targets: Vec<(usize, usize)> = Vec::new();
    for di in 0..orig_draw_count {
        let d = &scene.draws[di];
        if d.initially_hidden
            || d.is_flame
            || d.is_cauldron_legacy
            || d.modern_only
            || d.reflection_only
            || d.vertices.len() < 3
        {
            continue;
        }
        let Some(mat) = scene.materials.get(d.material) else { continue };
        let varap_layer = mat.layers.iter().take(2).position(|l| {
            scene
                .textures
                .get(l.texture)
                .is_some_and(|t| is_knaaren_teeth_wall_texture(&t.path))
        });
        if let Some(layer_idx) = varap_layer {
            targets.push((di, layer_idx));
        }
    }

    if targets.is_empty() {
        return;
    }

    let mut new_draws: Vec<DrawData> = Vec::with_capacity(targets.len());
    let mut added_modern_tris = 0usize;

    for (di, varap_layer) in targets {
        let d = &scene.draws[di];
        let wall_range = d.modern_vertices.clone().unwrap_or_else(|| d.vertices.clone());
        let start = wall_range.start as usize;
        let end = wall_range.end as usize;
        if end < start + 3 || end > scene.vertices.len() {
            continue;
        }
        let orig_mat_idx = d.material;
        let owner_node = d.node;
        let owner_sector = d.sector;
        let no_reflection = d.no_reflection;
        let sector_fog = scene.materials[orig_mat_idx].sector_fog;

        let (fang_verts, _stats) =
            build_knaaren_teeth_wall_fangs(&scene.vertices[start..end], varap_layer);
        if fang_verts.is_empty() {
            continue;
        }

        // 1. Backing wall draw: 0 extra wall vertices! Tie `modern_material` to `feat.modern_models`
        //    by ensuring `modern_vertices` is `Some(wall_range)` so Classic 2003 (`F1`) AND Original
        //    Models (`M` off) both restore the original 2D `kna_varap.gf` teeth wall atomically.
        let rock_mat = if varap_layer == 0 {
            get_or_register_rock_pbr_material(scene, sector_fog)
        } else {
            get_or_register_blended_rock_material(scene, orig_mat_idx)
        };
        {
            let wall_draw = &mut scene.draws[di];
            wall_draw.modern_vertices = Some(wall_range);
            wall_draw.modern_material = Some(rock_mat);
        }

        // 2. Companion 3D sculpted ivory fangs draw (`vertices: 0..0`, `modern_vertices: Some(...)`,
        //    `cull: true`): hidden cleanly whenever Classic 2003 or Original Models is active, zero
        //    collision/rain/scatter overhead, and moves in rigid lockstep if attached to an SPO.
        let fang_mat = get_or_register_fang_material(scene, sector_fog);
        let mut lo = Vec3::MAX;
        let mut hi = Vec3::MIN;
        let mut sum = Vec3::ZERO;
        for v in &fang_verts {
            let p = Vec3::from(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
            sum += p;
        }
        let center = sum / fang_verts.len() as f32;
        let fang_start = scene.vertices.len() as u32;
        added_modern_tris += fang_verts.len() / 3;
        scene.vertices.extend_from_slice(&fang_verts);
        let fang_end = scene.vertices.len() as u32;

        new_draws.push(DrawData {
            vertices: 0..0,
            modern_vertices: Some(fang_start..fang_end),
            modern_material: Some(fang_mat),
            node: owner_node,
            sector: owner_sector,
            material: fang_mat,
            center: center.into(),
            lo: lo.into(),
            hi: hi.into(),
            plane: None,
            initially_hidden: false,
            double_sided: false,
            is_flame: false,
            is_cauldron_legacy: false,
            modern_only: false,
            reflection_only: false,
            no_reflection,
            diamond_material: None,
        });
    }

    scene.draws.extend(new_draws);
    scene.modern_triangles = scene.modern_triangles.saturating_add(added_modern_tris);
}

// =============================================================================
// Procedural 3D Watertight Sculpted Curved Ivory Fang Emitter
// =============================================================================

#[inline]
fn hash01(seed: u32) -> f32 {
    let mut n = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    n = ((n >> ((n >> 28).wrapping_add(4))) ^ n).wrapping_mul(277_803_737);
    n ^= n >> 22;
    (n & 0x00ff_ffff) as f32 / 16_777_215.0
}

#[inline]
fn clamp_rli_color(c: [f32; 4], tint_mul: [f32; 3]) -> [f32; 4] {
    // Keep 3D bone fangs unmistakably bright cream-ivory even on shadowed canyon walls
    // (matching the high gameplay readability of `knagrott/kna_varap.gf`) while preserving
    // local emerald-abyss and blue-torch color tinting.
    [
        (c[0] * tint_mul[0] * 1.18).clamp(0.76, 1.38),
        (c[1] * tint_mul[1] * 1.14).clamp(0.74, 1.38),
        (c[2] * tint_mul[2] * 1.06).clamp(0.68, 1.34),
        1.0,
    ]
}

#[inline]
fn make_vertex(pos: Vec3, normal: Vec3, uv: [f32; 2], color: [f32; 4]) -> Vertex {
    let n = normal.normalize_or(Vec3::Z);
    Vertex {
        position: pos.into(),
        color,
        uv0: uv,
        uv1: uv,
        weights: [1.0, 1.0],
        wind: [0.0; 4],
        normal: n.into(),
    }
}

#[inline]
fn push_tri_oriented(out: &mut Vec<Vertex>, a: Vertex, b: Vertex, c: Vertex, out_hint: Vec3) {
    let pa = Vec3::from(a.position);
    let pb = Vec3::from(b.position);
    let pc = Vec3::from(c.position);
    let geo = (pb - pa).cross(pc - pa);
    if geo.length_squared() < 1e-12 {
        return;
    }
    if geo.dot(out_hint) >= 0.0 {
        out.push(a);
        out.push(b);
        out.push(c);
    } else {
        out.push(a);
        out.push(c);
        out.push(b);
    }
}

#[derive(Clone, Copy)]
struct FangPlacement {
    p_root: Vec3,
    n_out: Vec3,
    tu: Vec3,
    tv: Vec3,
    color: [f32; 4],
    def_idx: u8,
    tile_seed: u32,
    scale_mul: f32,
}

#[derive(Clone, Copy)]
enum FangLod {
    /// 8-sided ovoid × 4 C¹ spine rings + sharp tip apex + 6-tri buried base cap = 62 tris/fang.
    Hero,
    /// 6-sided ovoid × 4 C¹ spine rings + sharp tip apex + 4-tri buried base cap = 46 tris/fang.
    Lean,
    /// 6-sided ovoid × 3 C¹ spine rings + sharp tip apex + 4-tri buried base cap = 34 tris/fang.
    UltraLean,
}

impl FangLod {
    #[inline]
    fn sides(self) -> usize {
        match self {
            Self::Hero => 8,
            Self::Lean | Self::UltraLean => 6,
        }
    }

    #[inline]
    fn tris_per_fang(self) -> usize {
        match self {
            Self::Hero => 62,
            Self::Lean => 46,
            Self::UltraLean => 34,
        }
    }
}

/// Emits watertight 3D sculpted curved ivory fangs for a wall draw's triangle slice
/// (`varap_layer == 0` reads `uv0` with full weight; `varap_layer == 1` reads `uv1`
/// and modulates/culls border fangs using `weights[1]`).
pub(crate) fn build_knaaren_teeth_wall_fangs(
    wall_verts: &[Vertex],
    varap_layer: usize,
) -> (Vec<Vertex>, TeethWallStats) {
    let input_triangles = wall_verts.len() / 3;
    if input_triangles == 0 {
        return (Vec::new(), TeethWallStats::default());
    }

    let mut placements: Vec<FangPlacement> = Vec::with_capacity(input_triangles * 6);
    let mut seen_roots: HashSet<[i32; 3]> = HashSet::with_capacity(input_triangles * 6);

    for tri in wall_verts.chunks_exact(3) {
        let p0 = Vec3::from(tri[0].position);
        let p1 = Vec3::from(tri[1].position);
        let p2 = Vec3::from(tri[2].position);
        let raw_n = (p1 - p0).cross(p2 - p0);
        let area2 = raw_n.length();
        if area2 < 1e-5 {
            continue;
        }
        let n_face = raw_n / area2;

        let get_uv = |v: &Vertex| -> Vec2 {
            if varap_layer == 1 {
                Vec2::from(v.uv1)
            } else {
                Vec2::from(v.uv0)
            }
        };
        let u0 = get_uv(&tri[0]);
        let u1 = get_uv(&tri[1]);
        let u2 = get_uv(&tri[2]);
        let du1 = u1 - u0;
        let du2 = u2 - u0;
        let det_uv = du1.x * du2.y - du1.y * du2.x;
        if det_uv.abs() < 1e-6 {
            continue;
        }

        let inv_det = 1.0 / det_uv;
        let dp1 = p1 - p0;
        let dp2 = p2 - p0;
        let tu = (dp1 * du2.y - dp2 * du1.y) * inv_det;
        let tv = (dp2 * du1.x - dp1 * du2.x) * inv_det;
        if tu.length_squared() < 1e-6 || tv.length_squared() < 1e-6 {
            continue;
        }

        let u_min = u0.x.min(u1.x).min(u2.x).floor() as i32;
        let u_max = u0.x.max(u1.x).max(u2.x).floor() as i32;
        let v_min = u0.y.min(u1.y).min(u2.y).floor() as i32;
        let v_max = u0.y.max(u1.y).max(u2.y).floor() as i32;
        // Guard against corrupted/extreme UV spans on stray degenerate polygons.
        if (u_max - u_min) > 64 || (v_max - v_min) > 64 {
            continue;
        }

        let vn0 = Vec3::from(tri[0].normal);
        let vn1 = Vec3::from(tri[1].normal);
        let vn2 = Vec3::from(tri[2].normal);
        let w0 = if varap_layer == 1 { tri[0].weights[1] } else { 1.0 };
        let w1 = if varap_layer == 1 { tri[1].weights[1] } else { 1.0 };
        let w2 = if varap_layer == 1 { tri[2].weights[1] } else { 1.0 };
        if varap_layer == 1 && w0.max(w1).max(w2) < BLEND_WEIGHT_MIN {
            continue;
        }

        for tv_i in v_min..=v_max {
            for tu_i in u_min..=u_max {
                let tile_seed = (tu_i as u32).wrapping_mul(374_761_393)
                    ^ (tv_i as u32).wrapping_mul(668_265_263);
                for (fi, def) in FANG_LAYOUT.iter().enumerate() {
                    let q = Vec2::new(tu_i as f32 + def.u_root, tv_i as f32 + def.v_root);
                    let dq = q - u0;
                    let b1 = (dq.x * du2.y - dq.y * du2.x) * inv_det;
                    let b2 = (du1.x * dq.y - du1.y * dq.x) * inv_det;
                    let b0 = 1.0 - b1 - b2;
                    if b0 < -0.005 || b1 < -0.005 || b2 < -0.005 {
                        continue;
                    }

                    let scale_mul = if varap_layer == 1 {
                        let w_varap = (b0 * w0 + b1 * w1 + b2 * w2).clamp(0.0, 1.0);
                        if w_varap < BLEND_WEIGHT_MIN {
                            continue;
                        }
                        let t = ((w_varap - BLEND_WEIGHT_MIN) / (0.72 - BLEND_WEIGHT_MIN)).clamp(0.0, 1.0);
                        0.45 + 0.55 * (t * t * (3.0 - 2.0 * t))
                    } else {
                        1.0
                    };

                    let p_root = p0 * b0 + p1 * b1 + p2 * b2;
                    let rkey = [
                        (p_root.x * ROOT_DEDUP_SCALE).round() as i32,
                        (p_root.y * ROOT_DEDUP_SCALE).round() as i32,
                        (p_root.z * ROOT_DEDUP_SCALE).round() as i32,
                    ];
                    if !seen_roots.insert(rkey) {
                        continue;
                    }

                    // Interpolate smooth vertex normal and ALWAYS orient strictly outward (+n_face)
                    // so fangs erupt cleanly into the cavern, never backward into the cliff!
                    let mut n_out = (vn0 * b0 + vn1 * b1 + vn2 * b2).normalize_or(n_face);
                    if n_out.dot(n_face) < 0.0 {
                        n_out = -n_out;
                    }
                    // Blend strongly toward geometric face normal on steep bends so the root collar
                    // stays flush inside the rock socket without lifting on sharp edges.
                    n_out = (n_out * 0.65 + n_face * 0.35).normalize_or(n_face);
                    if n_out.dot(n_face) < 0.15 {
                        n_out = n_face;
                    }

                    let interp_c = [
                        tri[0].color[0] * b0 + tri[1].color[0] * b1 + tri[2].color[0] * b2,
                        tri[0].color[1] * b0 + tri[1].color[1] * b1 + tri[2].color[1] * b2,
                        tri[0].color[2] * b0 + tri[1].color[2] * b1 + tri[2].color[2] * b2,
                        1.0,
                    ];
                    let j = hash01(tile_seed ^ (fi as u32).wrapping_mul(1_597_334_677)) - 0.5;
                    let tint = [1.0 + j * 0.07, 1.0 + j * 0.05, 1.0 - j * 0.06];
                    let color = clamp_rli_color(interp_c, tint);

                    placements.push(FangPlacement {
                        p_root,
                        n_out,
                        tu,
                        tv,
                        color,
                        def_idx: fi as u8,
                        tile_seed,
                        scale_mul,
                    });
                }
            }
        }
    }

    if placements.is_empty() {
        return (
            Vec::new(),
            TeethWallStats {
                input_triangles,
                ..TeethWallStats::default()
            },
        );
    }

    // Select automatic LOD tier honoring MAX_DRAW_TRIS (all 13 campaign draws run in Hero LOD!).
    let lod = if placements.len() * FangLod::Hero.tris_per_fang() <= MAX_DRAW_TRIS {
        FangLod::Hero
    } else if placements.len() * FangLod::Lean.tris_per_fang() <= MAX_DRAW_TRIS {
        FangLod::Lean
    } else {
        FangLod::UltraLean
    };
    let max_fangs = (MAX_DRAW_TRIS / lod.tris_per_fang()).max(1);
    let step = if placements.len() > max_fangs {
        placements.len() as f32 / max_fangs as f32
    } else {
        1.0
    };

    let mut out = Vec::with_capacity(placements.len().min(max_fangs) * lod.tris_per_fang() * 3);
    let mut emitted_fangs = 0usize;
    let mut cursor = 0.0f32;
    while (cursor as usize) < placements.len() && emitted_fangs < max_fangs {
        let pl = placements[cursor as usize];
        if emit_single_fang(&mut out, &pl, lod) {
            emitted_fangs += 1;
        }
        cursor += step;
    }

    let output_triangles = out.len() / 3;
    (
        out,
        TeethWallStats {
            input_triangles,
            emitted_fangs,
            tris_per_fang: lod.tris_per_fang(),
            output_triangles,
        },
    )
}

/// Emits one watertight closed C¹ curved sculpted ivory fang into `out`.
/// Returns `true` when emitted cleanly with strictly positive signed volume (`vol6 > 0`).
fn emit_single_fang(out: &mut Vec<Vertex>, pl: &FangPlacement, lod: FangLod) -> bool {
    let def = FANG_LAYOUT[pl.def_idx as usize];
    let n = pl.n_out.normalize_or(Vec3::Z);
    let tu_t = pl.tu - n * pl.tu.dot(n);
    let tv_t = pl.tv - n * pl.tv.dot(n);
    let lu = tu_t.length();
    let lv = tv_t.length();
    if lu < 1e-4 || lv < 1e-4 {
        return false;
    }

    let du = def.u_tip - def.u_root;
    let dv = def.v_tip - def.v_root;
    let chord_raw = tu_t * du + tv_t * dv;
    let raw_len = chord_raw.length();
    if raw_len < 1e-4 {
        return false;
    }
    let chord_dir = chord_raw / raw_len;

    let length = raw_len.clamp(0.32, 2.10) * pl.scale_mul;
    let len_scale = length / raw_len;

    // Prevent exaggerated transverse curvature on strongly anisotropic UV walls (m/V > 1.35 * m/U).
    let tv_bend_cap = lv.min(lu * 1.35) / lv;
    let plump = (def.r_uv / 0.020).clamp(0.68, 1.38);
    let r_from_len = length * 0.155 * plump;
    let iso_uv = (lu * lv).sqrt().clamp(4.0, 13.5);
    let r_from_uv = def.r_uv * iso_uv * 0.94 * pl.scale_mul;
    let base_r = (0.52 * r_from_len + 0.48 * r_from_uv).clamp(0.072, 0.31);

    let h01 = hash01(pl.def_idx as u32 ^ pl.tile_seed.wrapping_mul(31));
    let lift = (length * (0.44 + 0.15 * h01)).clamp(0.28, 1.02) * pl.scale_mul;
    // Sink buried ring 0 deeply enough inside rock that ZERO base vertex pokes above z = 0!
    let root_sink = (base_r * 1.05).max(0.14);

    // Smooth C¹ cubic Bezier outward arch along +N.
    let z0 = -root_sink;
    let z1 = 0.22 * lift;
    let z2 = 0.62 * lift;
    let z3 = 0.45 * lift;

    let eval_spine = |t: f32| -> Vec3 {
        let om = 1.0 - t;
        let u_ctrl = 0.46 * du;
        let v_ctrl = 0.46 * dv + 2.0 * def.bend_v * tv_bend_cap;
        let u_off = 2.0 * om * t * u_ctrl + t * t * du;
        let v_off = 2.0 * om * t * v_ctrl + t * t * dv;
        let z_off = om * om * om * z0
            + 3.0 * om * om * t * z1
            + 3.0 * om * t * t * z2
            + t * t * t * z3;
        pl.p_root + (tu_t * u_off + tv_t * v_off) * len_scale + n * z_off
    };

    const HERO_RINGS: [(f32, f32, f32); 4] = [
        (0.00, 1.08, 0.00), // Deep buried flat base strictly inside rock
        (0.20, 0.94, 0.24), // Root collar emerging out of dark socket into warm ivory
        (0.52, 0.64, 0.64), // Bright curved fossilized ivory mid-shaft
        (0.82, 0.28, 0.89), // Graceful slender gleaming ivory claw neck
    ];
    const ULTRA_RINGS: [(f32, f32, f32); 3] = [
        (0.00, 1.08, 0.00),
        (0.30, 0.84, 0.34),
        (0.76, 0.36, 0.84),
    ];
    let ring_specs: &[(f32, f32, f32)] = match lod {
        FangLod::Hero | FangLod::Lean => &HERO_RINGS,
        FangLod::UltraLean => &ULTRA_RINGS,
    };
    let n_rings = ring_specs.len();
    let sides = lod.sides();

    let mut centers = [Vec3::ZERO; 4];
    for (ri, &(t, _, _)) in ring_specs.iter().enumerate() {
        centers[ri] = eval_spine(t);
    }
    let tip_pos = eval_spine(1.0);

    let mut ring_pos = [[Vec3::ZERO; 8]; 4];
    let mut ring_nrm = [[Vec3::Z; 8]; 4];
    let mut ring_vw = [0.0f32; 4];

    for (ri, &(_, rfac, vw)) in ring_specs.iter().enumerate() {
        ring_vw[ri] = vw;
        let c = centers[ri];
        let (tan, side, out_ax) = if ri == 0 {
            // Keep buried ring 0 strictly parallel to the wall plane so ALL base vertices stay
            // seated deep inside the cliff (`-root_sink` along `-n`), zero flat cutoff visible!
            let s = chord_dir.cross(n).normalize_or(tu_t.normalize_or(Vec3::X));
            (n, s, chord_dir)
        } else {
            let nxt = if ri + 1 < n_rings { centers[ri + 1] } else { tip_pos };
            let prv = centers[ri - 1];
            let t_vec = (nxt - prv).normalize_or(chord_dir);
            let mut s = t_vec.cross(n).normalize_or(tu_t.normalize_or(Vec3::X));
            let mut o = s.cross(t_vec).normalize_or(n);
            if o.dot(n) < 0.0 {
                o = -o;
                s = -s;
            }
            (t_vec, s, o)
        };

        let r_side = base_r * rfac * 1.12;
        let r_out = base_r * rfac * 0.90;
        let taper_tilt = if ri == 0 { 0.0 } else { 0.22 };

        for s_i in 0..sides {
            let ang = TAU * (s_i as f32) / (sides as f32);
            let ca = ang.cos();
            let sa = ang.sin();
            let (p, radial) = if ri == 0 {
                // Match ring 1's `+out_ax` (-chord_dir component) for zero circumferential twist!
                let p = c + side * (ca * r_side) - out_ax * (sa * r_out);
                let rad = (side * (ca / r_side) - out_ax * (sa / r_out)).normalize_or(side);
                (p, rad)
            } else {
                let ridge = 1.0 + 0.05 * sa.max(0.0);
                let p = c + side * (ca * r_side) + out_ax * (sa * r_out * ridge);
                let rad = (side * (ca / r_side) + out_ax * (sa / r_out)).normalize_or(out_ax);
                (p, (rad + tan * taper_tilt).normalize_or(rad))
            };
            ring_pos[ri][s_i] = p;
            ring_nrm[ri][s_i] = radial;
        }
    }

    let start_len = out.len();
    let inv_sides = 1.0 / sides as f32;

    // 1. Tube side bands
    for ri in 0..n_rings - 1 {
        let v0 = ring_vw[ri];
        let v1 = ring_vw[ri + 1];
        let c_mid = (centers[ri] + centers[ri + 1]) * 0.5;
        for s_i in 0..sides {
            let sn = (s_i + 1) % sides;
            let u0 = s_i as f32 * inv_sides;
            let u1 = (s_i + 1) as f32 * inv_sides;
            let va = make_vertex(ring_pos[ri][s_i], ring_nrm[ri][s_i], [u0, v0], pl.color);
            let vb = make_vertex(ring_pos[ri][sn], ring_nrm[ri][sn], [u1, v0], pl.color);
            let vc = make_vertex(ring_pos[ri + 1][sn], ring_nrm[ri + 1][sn], [u1, v1], pl.color);
            let vd = make_vertex(ring_pos[ri + 1][s_i], ring_nrm[ri + 1][s_i], [u0, v1], pl.color);
            let out_hint = (ring_pos[ri][s_i]
                + ring_pos[ri][sn]
                + ring_pos[ri + 1][sn]
                + ring_pos[ri + 1][s_i])
                * 0.25
                - c_mid;
            push_tri_oriented(out, va, vb, vc, out_hint);
            push_tri_oriented(out, va, vc, vd, out_hint);
        }
    }

    // 2. Sharp claw tip cone
    let last_ri = n_rings - 1;
    let v_last = ring_vw[last_ri];
    let tip_tan = (tip_pos - centers[last_ri]).normalize_or(chord_dir);
    for s_i in 0..sides {
        let sn = (s_i + 1) % sides;
        let u0 = s_i as f32 * inv_sides;
        let u1 = (s_i + 1) as f32 * inv_sides;
        let um = 0.5 * (u0 + u1);
        let tip_n = ((ring_nrm[last_ri][s_i] + ring_nrm[last_ri][sn]) * 0.55 + tip_tan * 0.45)
            .normalize_or(tip_tan);
        let va = make_vertex(ring_pos[last_ri][s_i], ring_nrm[last_ri][s_i], [u0, v_last], pl.color);
        let vb = make_vertex(ring_pos[last_ri][sn], ring_nrm[last_ri][sn], [u1, v_last], pl.color);
        let vt = make_vertex(tip_pos, tip_n, [um, 1.0], pl.color);
        let out_hint = (ring_pos[last_ri][s_i] + ring_pos[last_ri][sn]) * 0.5 - centers[last_ri];
        push_tri_oriented(out, va, vb, vt, out_hint);
    }

    // 3. Closed flat buried base cap (facing strictly `-n` into the cliff for watertight `vol6 > 0`)
    let cap_n = -n;
    let v_cap0 = make_vertex(ring_pos[0][0], cap_n, [0.0, 0.0], pl.color);
    for s_i in 1..sides - 1 {
        let v_cap_a = make_vertex(
            ring_pos[0][s_i + 1],
            cap_n,
            [(s_i + 1) as f32 * inv_sides, 0.0],
            pl.color,
        );
        let v_cap_b = make_vertex(
            ring_pos[0][s_i],
            cap_n,
            [s_i as f32 * inv_sides, 0.0],
            pl.color,
        );
        push_tri_oriented(out, v_cap0, v_cap_a, v_cap_b, cap_n);
    }

    // Verify strictly positive signed volume (`vol6 > 0`) on the emitted watertight fang.
    let ref_pt = centers[1.min(n_rings - 1)];
    let mut vol6 = 0.0f32;
    for tri in out[start_len..].chunks_exact(3) {
        let a = Vec3::from(tri[0].position) - ref_pt;
        let b = Vec3::from(tri[1].position) - ref_pt;
        let c = Vec3::from(tri[2].position) - ref_pt;
        vol6 += a.dot(b.cross(c));
    }
    if vol6 <= 0.0 {
        out.truncate(start_len);
        return false;
    }
    true
}

// =============================================================================
// Unit & Real-Level Ground-Truth Verification Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn mk_vert(pos: [f32; 3], uv: [f32; 2], normal: [f32; 3]) -> Vertex {
        Vertex {
            position: pos,
            color: [1.0, 1.0, 1.0, 1.0],
            uv0: uv,
            uv1: uv,
            weights: [1.0, 1.0],
            wind: [0.0; 4],
            normal,
        }
    }

    fn verify_fang_mesh_watertight(verts: &[Vertex], tris_per_fang: usize, wall_normal_hint: Option<Vec3>) {
        assert!(!verts.is_empty());
        assert_eq!(verts.len() % (tris_per_fang * 3), 0);
        let mut flipped_nrm = 0usize;
        for fang in verts.chunks_exact(tris_per_fang * 3) {
            let mut centroid = Vec3::ZERO;
            for v in fang {
                centroid += Vec3::from(v.position);
            }
            centroid /= fang.len() as f32;

            let mut vol6 = 0.0f32;
            let mut max_proj = f32::NEG_INFINITY;
            let mut min_proj = f32::INFINITY;
            for tri in fang.chunks_exact(3) {
                let a = Vec3::from(tri[0].position);
                let b = Vec3::from(tri[1].position);
                let c = Vec3::from(tri[2].position);
                let geo = (b - a).cross(c - a);
                assert!(geo.length_squared() > 1e-12, "degenerate fang triangle");
                let avg_n = Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal);
                if geo.dot(avg_n) < 0.0 {
                    flipped_nrm += 1;
                }
                vol6 += (a - centroid).dot((b - centroid).cross(c - centroid));
                if let Some(wn) = wall_normal_hint {
                    for p in [a, b, c] {
                        let d = p.dot(wn);
                        max_proj = max_proj.max(d);
                        min_proj = min_proj.min(d);
                    }
                }
            }
            assert!(vol6 > 1e-5, "fang must be strictly outward watertight (vol6={vol6})");
            if wall_normal_hint.is_some() {
                assert!(max_proj > 0.15, "fang must protrude outward along +N (max={max_proj})");
                assert!(min_proj < -0.05, "fang base must seat inside wall (min={min_proj})");
            }
        }
        assert_eq!(flipped_nrm, 0, "fang mesh must have 0 flipped vertex normals");
    }

    #[test]
    fn texture_matcher_identifies_only_knaaren_teeth_wall() {
        assert!(is_knaaren_teeth_wall_texture("knagrott/kna_varap.gf"));
        assert!(is_knaaren_teeth_wall_texture("KNAGROTT\\KNA_VARAP.TGA"));
        assert!(is_knaaren_teeth_wall_texture("textures/knagrott/kna_varap.gf"));
        assert!(!is_knaaren_teeth_wall_texture("wood/wood_varap.gf"));
        assert!(!is_knaaren_teeth_wall_texture("concile/con_varap.gf"));
        assert!(!is_knaaren_teeth_wall_texture("bonus/pi2_varappe03_cj_ps2.gf"));
        assert!(!is_knaaren_teeth_wall_texture("knagrott/kna_growall01txy.gf"));
        assert!(!is_knaaren_teeth_wall_texture("knagrott/dead_chaine_2.gf"));
    }

    #[test]
    fn baked_cycles_pbr_atlases_pass_channel_and_non_emissive_invariants() {
        let rock_alb = decode_rgba_png(ROCK_ALBEDO_PNG, "rock_albedo");
        let rock_pbr = decode_rgba_png(ROCK_PBR_PNG, "rock_pbr");
        let fang_alb = decode_rgba_png(FANG_ALBEDO_PNG, "fang_albedo");
        let fang_pbr = decode_rgba_png(FANG_PBR_PNG, "fang_pbr");

        for (label, img) in [("rock_alb", &rock_alb), ("fang_alb", &fang_alb)] {
            assert_eq!((img.width, img.height), (ATLAS_SIZE, ATLAS_SIZE));
            assert!(
                img.rgba.chunks_exact(4).all(|px| px[3] == 0),
                "{label} must have strictly albedo.a == 0 (non-emissive)"
            );
        }

        // Rock PBR: matte dielectric (metallic == 0), high roughness (0.76..0.95), varied DirectX normals
        let (mut r_min, mut r_max, mut nx_lo, mut nx_hi) = (255u8, 0u8, 255u8, 0u8);
        for px in rock_pbr.rgba.chunks_exact(4) {
            assert_eq!(px[2], 0, "rock must have metallic == 0");
            r_min = r_min.min(px[3]);
            r_max = r_max.max(px[3]);
            nx_lo = nx_lo.min(px[0]);
            nx_hi = nx_hi.max(px[0]);
        }
        assert!(r_min >= 190 && r_max <= 246, "rock roughness out of [0.75..0.96]: {r_min}..{r_max}");
        assert!(nx_hi - nx_lo > 80, "rock normal map must carry crisp relief: {nx_lo}..{nx_hi}");

        // Fang PBR: organic ivory (metallic == 0), roughness span from gleaming tip (~0.25) to rough root (~0.90)
        let (mut fr_min, mut fr_max) = (255u8, 0u8);
        for px in fang_pbr.rgba.chunks_exact(4) {
            assert_eq!(px[2], 0, "fang must have metallic == 0");
            fr_min = fr_min.min(px[3]);
            fr_max = fr_max.max(px[3]);
        }
        assert!(fr_min <= 80 && fr_max >= 210, "fang roughness must span polished tip to rough root: {fr_min}..{fr_max}");
    }

    #[test]
    fn synthetic_1x1_tile_emits_43_watertight_outward_fangs() {
        // 7m x 7m vertical wall facing -Y: +X = +u, -Z = +v
        let n = [0.0, -1.0, 0.0];
        let v0 = mk_vert([-3.5, 0.0, 3.5], [0.0, 0.0], n);
        let v1 = mk_vert([-3.5, 0.0, -3.5], [0.0, 1.0], n);
        let v2 = mk_vert([3.5, 0.0, -3.5], [1.0, 1.0], n);
        let v3 = mk_vert([3.5, 0.0, 3.5], [1.0, 0.0], n);
        let wall = vec![v0, v1, v2, v0, v2, v3];

        let (fangs, stats) = build_knaaren_teeth_wall_fangs(&wall, 0);
        assert_eq!(stats.emitted_fangs, FANG_LAYOUT.len());
        assert_eq!(stats.tris_per_fang, 62);
        assert_eq!(stats.output_triangles, 43 * 62);
        verify_fang_mesh_watertight(&fangs, stats.tris_per_fang, Some(Vec3::NEG_Y));
    }

    #[test]
    fn real_campaign_levels_upgrade_all_13_kna_varap_draws_watertight() {
        let dir = std::env::var_os("R3_DATA")
            .map(std::path::PathBuf::from)
            .or_else(r3_data::install::guess)
            .and_then(|d| r3_data::install::data_dir(&d))
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    "/home/stabilergott/Games/gog/rayman-3-hoodlum-havoc/drive_c/GOG Games/Rayman 3/Gamedatabin",
                )
            });
        if !dir.exists() {
            return;
        }
        let modern = crate::modern::ModernMaterials::load(Path::new("/nonexistent"));
        let dummy = || super::super::level::TextureLookup {
            source: None,
            images: Some(vec![r3_data::gf::Image {
                width: 1,
                height: 1,
                rgba: vec![200, 180, 150, 255],
            }]),
        };

        let expected: &[(&str, usize)] = &[("Knaar_10", 3), ("Knaar_30", 8), ("Knaar_45", 2)];
        let mut total_draws = 0usize;
        let mut total_fangs = 0usize;
        let mut total_tris = 0usize;

        for &(lvl_name, expected_draws) in expected {
            let level = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("geo");
            let mut scene = LevelSceneData::build(&level, &geo, &modern, &mut |_| dummy());

            // Count draws already upgraded (if wired in level.rs) vs invoke directly if standalone.
            let pre_fang_draws = scene
                .draws
                .iter()
                .filter(|d| {
                    d.modern_material
                        .and_then(|mi| scene.materials.get(mi))
                        .and_then(|m| m.layers.first())
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| t.path == FANG_ALBEDO_TEX_PATH)
                })
                .count();
            if pre_fang_draws == 0 {
                upgrade_knaaren_teeth_walls(&mut scene);
            }

            let fang_draws: Vec<&DrawData> = scene
                .draws
                .iter()
                .filter(|d| {
                    d.modern_material
                        .and_then(|mi| scene.materials.get(mi))
                        .and_then(|m| m.layers.first())
                        .and_then(|l| scene.textures.get(l.texture))
                        .is_some_and(|t| t.path == FANG_ALBEDO_TEX_PATH)
                })
                .collect();
            assert_eq!(
                fang_draws.len(),
                expected_draws,
                "{lvl_name} must upgrade all {expected_draws} kna_varap draws"
            );

            let mut lvl_fangs = 0usize;
            let mut lvl_tris = 0usize;
            for d in &fang_draws {
                assert_eq!(d.vertices, 0..0, "fang draw must be hidden in Classic/Original Models");
                assert!(!d.modern_only, "fang draw must toggle atomically via feat.modern_models");
                let r = d.modern_vertices.as_ref().expect("fang modern_vertices");
                let slice = &scene.vertices[r.start as usize..r.end as usize];
                let tris = slice.len() / 3;
                assert!(tris > 0 && tris <= MAX_DRAW_TRIS, "{lvl_name} draw tris={tris} out of budget");
                let tpf = if (slice[1].uv0[0] - 0.125).abs() < 0.01 {
                    62
                } else if tris % 46 == 0 {
                    46
                } else {
                    34
                };
                verify_fang_mesh_watertight(slice, tpf, None);
                lvl_fangs += tris / tpf;
                lvl_tris += tris;
            }
            println!("[{lvl_name}] draws={} fangs={} tris={}", fang_draws.len(), lvl_fangs, lvl_tris);
            total_draws += fang_draws.len();
            total_fangs += lvl_fangs;
            total_tris += lvl_tris;
        }
        assert_eq!(total_draws, 13, "all 13 kna_varap draws across Knaar_10/30/45 must upgrade");
        println!("[TOTAL] draws={total_draws} fangs={total_fangs} tris={total_tris}");
    }
}
