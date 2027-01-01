//! High-fidelity Organic Mushroom Giant Vortex Screw Platform (`vortex_screw`):
//! replaces static `lande/lan_pasdevis00.gf` (`moor_00`, `moor_30`, `moor_60`, `knaar_20`),
//! static `wood/wood_padvis.gf` (`wood_10`, `wood_11`, `wood_19`), AND static
//! `maraisbego/mar_mushroom.gf` (`swamp_81`, `swamp_82`, `swamp_83`) —
//! **10 CAMPAIGN LEVELS + Dev Playground!**
//!
//! - **Lean Watertight Blender 5.3 Organic Mushroom Silhouette (`assets/vortex_screw.obj`, 2,554 tris, 1 draw call):**
//!   plump, gently domed & organically uneven 56-segment toadstool pileus with wavy natural
//!   overhanging margin (walkable crown pinned flush to `orig_hi.z`), concave decurrent
//!   underside gill bell carrying 72 sculpted wavy mushroom *Lamellen* (36 primary + 36
//!   secondary intercalary gills — zero straight architectural bars!), and an organically
//!   undulating 3.1-turn helical auger stem tapering into a 4-fluted drill tip.
//! - **THREE Dedicated 1024×1024 Cycles OptiX Baked Biome Atlases (2048→1024 supersampled):**
//!   - **Limestone (`assets/vortex_screw_limestone_{albedo,pbr}.png`, `lan_pasdevis00.gf`):**
//!     petrified ancient Livid Dead grey-lavender stone-mushroom with weathered Teensie
//!     spiral rune channels, natural stone fissures, olive-emerald crevice moss, and
//!     fossilized pale travertine *Lamellen* gills underneath.
//!   - **Clearleaf Forest (`assets/vortex_screw_forest_{albedo,pbr}.png`, `wood_padvis.gf`):**
//!     luminous rose-pink & crimson spotted organic toadstool dome (warm glowing crown,
//!     botanical radial folds, recessed velvety burgundy dimple spots) opening into creamy
//!     blush-rose *Lamellen* gills over a smoky purple-slate Celtic-carved helical stem.
//!   - **Bog of Murk Swamp (`assets/vortex_screw_swamp_{albedo,pbr}.png`, `mar_mushroom.gf`):**
//!     rich bog-swamp mottled golden-amber, russet & damp olive-moss toadstool pileus with
//!     dark plum central dimple, 20 sculpted creamy-ivory fungal warts and scalloped pale
//!     blush-cream rim, opening into warm fleshy salmon-peach *Lamellen* gills over a
//!     gnarled fibrous bone-cream & moss-patinated helical auger stem (`A = 0` natural bog).
//! - **100% Optional & Toggleable:** toggles cleanly back to Ubisoft's original 2003 146–173-tri
//!   screw platforms whenever **Updated Models (`M`)** or **Classic 2003 (`F1`)** is off.

use std::ops::Range;
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::{Mesh, Wrap};

use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, PbrCharacterLook};

const VORTEX_SCREW_OBJ: &str = include_str!("../../assets/vortex_screw.obj");

const VORTEX_SCREW_LIMESTONE_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/vortex_screw_limestone_albedo.png");
const VORTEX_SCREW_LIMESTONE_PBR_PNG: &[u8] = include_bytes!("../../assets/vortex_screw_limestone_pbr.png");
const VORTEX_SCREW_FOREST_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/vortex_screw_forest_albedo.png");
const VORTEX_SCREW_FOREST_PBR_PNG: &[u8] = include_bytes!("../../assets/vortex_screw_forest_pbr.png");
const VORTEX_SCREW_SWAMP_ALBEDO_PNG: &[u8] = include_bytes!("../../assets/vortex_screw_swamp_albedo.png");
const VORTEX_SCREW_SWAMP_PBR_PNG: &[u8] = include_bytes!("../../assets/vortex_screw_swamp_pbr.png");

const ATLAS_SIZE: u32 = 1024;
pub(crate) const VORTEX_SCREW_LIMESTONE_ALBEDO_TEX_PATH: &str = "procedural/vortex_screw_limestone_albedo.gf";
const VORTEX_SCREW_LIMESTONE_PBR_TEX_PATH: &str = "procedural/vortex_screw_limestone_pbr.gf";
pub(crate) const VORTEX_SCREW_FOREST_ALBEDO_TEX_PATH: &str = "procedural/vortex_screw_forest_albedo.gf";
const VORTEX_SCREW_FOREST_PBR_TEX_PATH: &str = "procedural/vortex_screw_forest_pbr.gf";
pub(crate) const VORTEX_SCREW_SWAMP_ALBEDO_TEX_PATH: &str = "procedural/vortex_screw_swamp_albedo.gf";
const VORTEX_SCREW_SWAMP_PBR_TEX_PATH: &str = "procedural/vortex_screw_swamp_pbr.gf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScrewBiome {
    Limestone,
    ForestSlate,
    Swamp,
}

struct ParsedBakedObj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    tris: Vec<[(usize, usize, usize); 3]>,
    lo: Vec3,
    hi: Vec3,
}

fn parsed_vortex_screw() -> &'static ParsedBakedObj {
    static CACHE: OnceLock<ParsedBakedObj> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut positions = Vec::with_capacity(2048);
        let mut normals = Vec::with_capacity(4096);
        let mut uvs = Vec::with_capacity(8192);
        let mut tris = Vec::with_capacity(2560);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);

        for raw in VORTEX_SCREW_OBJ.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("v ") {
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
                    tris.push([fv[0], fv[k], fv[k + 1]]);
                }
            }
        }
        ParsedBakedObj { positions, normals, uvs, tris, lo, hi }
    })
}

struct BakedAtlasTextures {
    albedo_emissive_mips: Vec<Vec<u8>>,
    normal_pbr_mips: Vec<Vec<u8>>,
}

fn decode_rgba_png(bytes: &[u8]) -> Image {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("vortex_screw PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("vortex_screw PNG size")];
    let info = reader.next_frame(&mut buf).expect("vortex_screw PNG decode");
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => panic!("unexpected vortex_screw PNG color type {other:?}"),
    };
    assert_eq!(info.width, ATLAS_SIZE);
    assert_eq!(info.height, ATLAS_SIZE);
    Image { width: info.width, height: info.height, rgba }
}

fn decode_atlas_pair(alb_png: &[u8], pbr_png: &[u8], label: &str) -> BakedAtlasTextures {
    let td0 = TextureData::from_images(vec![decode_rgba_png(alb_png)]).expect(label);
    let td1 = TextureData::from_images(vec![decode_rgba_png(pbr_png)]).expect(label);
    BakedAtlasTextures { albedo_emissive_mips: td0.mips, normal_pbr_mips: td1.mips }
}

fn baked_limestone_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        decode_atlas_pair(
            VORTEX_SCREW_LIMESTONE_ALBEDO_PNG,
            VORTEX_SCREW_LIMESTONE_PBR_PNG,
            "vortex_screw limestone atlas",
        )
    })
}

fn baked_forest_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        decode_atlas_pair(
            VORTEX_SCREW_FOREST_ALBEDO_PNG,
            VORTEX_SCREW_FOREST_PBR_PNG,
            "vortex_screw forest atlas",
        )
    })
}

fn baked_swamp_textures() -> &'static BakedAtlasTextures {
    static CACHE: OnceLock<BakedAtlasTextures> = OnceLock::new();
    CACHE.get_or_init(|| {
        decode_atlas_pair(
            VORTEX_SCREW_SWAMP_ALBEDO_PNG,
            VORTEX_SCREW_SWAMP_PBR_PNG,
            "vortex_screw swamp atlas",
        )
    })
}

pub(crate) fn prewarm() {
    let _ = parsed_vortex_screw();
    let _ = baked_limestone_textures();
    let _ = baked_forest_textures();
    let _ = baked_swamp_textures();
}

fn get_or_register_vortex_screw_material(scene: &mut LevelSceneData, biome: ScrewBiome) -> usize {
    let (alb_path, pbr_path, baked, emissive_boost, normal_strength) = match biome {
        ScrewBiome::Limestone => (
            VORTEX_SCREW_LIMESTONE_ALBEDO_TEX_PATH,
            VORTEX_SCREW_LIMESTONE_PBR_TEX_PATH,
            baked_limestone_textures(),
            0.75,
            1.24,
        ),
        ScrewBiome::ForestSlate => (
            VORTEX_SCREW_FOREST_ALBEDO_TEX_PATH,
            VORTEX_SCREW_FOREST_PBR_TEX_PATH,
            baked_forest_textures(),
            1.25,
            1.24,
        ),
        ScrewBiome::Swamp => (
            VORTEX_SCREW_SWAMP_ALBEDO_TEX_PATH,
            VORTEX_SCREW_SWAMP_PBR_TEX_PATH,
            baked_swamp_textures(),
            0.75,
            1.24,
        ),
    };

    if let Some(existing) = scene.materials.iter().position(|m| {
        m.pbr_character().is_some()
            && m.layers
                .first()
                .and_then(|l| scene.textures.get(l.texture))
                .is_some_and(|t| t.path == alb_path)
    }) {
        return existing;
    }

    let tex0_slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: alb_path.into(),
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
        path: pbr_path.into(),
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

    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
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
            emissive_boost,
            normal_strength,
        })),
        receives_shadow: true,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_slot
}

fn mesh_bounds(mesh: &Mesh) -> Option<(Vec3, Vec3)> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &v in &mesh.vertices {
        let p = Vec3::from(v);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    Some((lo, hi))
}

/// Detects standalone giant Vortex helical screw platforms across 10 campaign levels:
/// - `lande/lan_pasdevis00.gf` (`moor_00`, `moor_30`, `moor_60`, `knaar_20`) -> `Limestone`
/// - `wood/wood_padvis.gf` (`wood_10`, `wood_11`, `wood_19`) -> `ForestSlate`
/// - `maraisbego/mar_mushroom.gf` (`swamp_81`, `swamp_82`, `swamp_83` — 10 giant helical
///   screw platforms `tris=146..158, sz=7.10×6.58×8.21..9.85m`; flat decorative swamp
///   toadstools have `tris=68..94, sz.z=0.63..2.62m` and are strictly excluded!) -> `Swamp`
pub(super) fn detect_standalone_vortex_screw(mesh: &Mesh, layer0_path: &str) -> Option<ScrewBiome> {
    let norm = layer0_path.to_ascii_lowercase().replace('\\', "/");
    let biome = if norm == "lande/lan_pasdevis00.gf"
        || norm == "lande/lan_pasdevis00.tga"
        || norm.ends_with("/lande/lan_pasdevis00.gf")
        || norm.ends_with("/lande/lan_pasdevis00.tga")
    {
        ScrewBiome::Limestone
    } else if norm == "wood/wood_padvis.gf"
        || norm == "wood/wood_padvis.tga"
        || norm.ends_with("/wood/wood_padvis.gf")
        || norm.ends_with("/wood/wood_padvis.tga")
    {
        ScrewBiome::ForestSlate
    } else if norm == "maraisbego/mar_mushroom.gf"
        || norm == "maraisbego/mar_mushroom.tga"
        || norm.ends_with("/maraisbego/mar_mushroom.gf")
        || norm.ends_with("/maraisbego/mar_mushroom.tga")
    {
        ScrewBiome::Swamp
    } else {
        return None;
    };
    if mesh.parts.len() != 1 {
        return None;
    }
    let tris = &mesh.parts[0].triangles;
    if tris.len() < 100 || tris.len() > 260 {
        return None;
    }
    let (lo, hi) = mesh_bounds(mesh)?;
    let sz = hi - lo;
    // Giant screw platform footprint (`~5.0..9.0m` wide, `~6.0..11.0m` tall)
    if sz.x >= 4.2 && sz.x <= 9.5 && sz.y >= 4.2 && sz.y <= 9.5 && sz.z >= 5.5 && sz.z <= 12.0 {
        Some(biome)
    } else {
        None
    }
}

/// Appends the Cycles-baked Giant Vortex Screw Platform aligned 1:1 with `orig_mesh`'s exact AABB & walkable top deck.
pub(super) fn append_vortex_screw_modern_geometry(
    out: &mut LevelSceneData,
    orig_mesh: &Mesh,
    biome: ScrewBiome,
    inst_mat: Mat4,
    avg_lit: [f32; 4],
) -> (Range<u32>, usize) {
    let mat_slot = get_or_register_vortex_screw_material(out, biome);
    let parsed = parsed_vortex_screw();
    let (orig_lo, orig_hi) = mesh_bounds(orig_mesh).unwrap_or((parsed.lo, parsed.hi));
    let orig_ctr = Vec3::new((orig_lo.x + orig_hi.x) * 0.5, (orig_lo.y + orig_hi.y) * 0.5, orig_hi.z);
    let orig_sz = (orig_hi - orig_lo).max(Vec3::splat(0.5));
    let mod_ctr = Vec3::new((parsed.lo.x + parsed.hi.x) * 0.5, (parsed.lo.y + parsed.hi.y) * 0.5, parsed.hi.z);
    let mod_sz = (parsed.hi - parsed.lo).max(Vec3::splat(0.5));
    let scale = orig_sz / mod_sz;
    // Pin top walkable deck EXACTLY to `orig_hi.z` so Rayman's feet stay 100% flush with platform collision!
    let fit = Mat4::from_translation(orig_ctr) * Mat4::from_scale(scale) * Mat4::from_translation(-mod_ctr);
    let world = inst_mat * fit;
    let n_mat = Mat3::from_mat4(world).inverse().transpose();

    let start = out.vertices.len() as u32;
    for &tri in &parsed.tris {
        for &(vi, ti, ni) in &tri {
            let wp = world.transform_point3(parsed.positions[vi]);
            let wn = (n_mat * parsed.normals[ni]).normalize_or(Vec3::Z);
            let uv = parsed.uvs[ti];
            out.vertices.push(Vertex {
                position: wp.into(),
                color: avg_lit,
                uv0: uv,
                uv1: uv,
                weights: [1.0; 2],
                wind: [0.0; 4],
                normal: wn.into(),
            });
        }
    }
    let end = out.vertices.len() as u32;
    (start..end, mat_slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_wgpu::wgpu;

    #[test]
    fn vortex_screw_sculta_mesh_and_atlas_valid() {
        let s = parsed_vortex_screw();
        let tris = s.tris.len();
        assert!((1600..=3000).contains(&tris), "vortex_screw tris={tris}");
        for (label, tex) in [
            ("limestone", baked_limestone_textures()),
            ("forest", baked_forest_textures()),
            ("swamp", baked_swamp_textures()),
        ] {
            assert!(!tex.albedo_emissive_mips.is_empty(), "{label} albedo mips");
            assert!(!tex.normal_pbr_mips.is_empty(), "{label} pbr mips");
            assert_eq!(
                tex.albedo_emissive_mips[0].len(),
                (ATLAS_SIZE * ATLAS_SIZE * 4) as usize,
                "{label} albedo size"
            );
            // Verify non-blank normal & roughness channels (prevents GPU OOM blank-bake regressions!)
            let pbr = &tex.normal_pbr_mips[0];
            let (mut r_lo, mut r_hi) = (255u8, 0u8);
            let (mut g_lo, mut g_hi) = (255u8, 0u8);
            let (mut a_lo, mut a_hi) = (255u8, 0u8);
            for px in pbr.chunks_exact(4) {
                r_lo = r_lo.min(px[0]);
                r_hi = r_hi.max(px[0]);
                g_lo = g_lo.min(px[1]);
                g_hi = g_hi.max(px[1]);
                a_lo = a_lo.min(px[3]);
                a_hi = a_hi.max(px[3]);
            }
            assert!(r_hi - r_lo >= 60 && g_hi - g_lo >= 60, "{label} flat normal map");
            assert!(a_hi - a_lo >= 40, "{label} flat roughness map ({a_lo}..{a_hi})");
        }
        // Swamp biome must keep natural non-emissive alpha == 0
        let swamp_alb = &baked_swamp_textures().albedo_emissive_mips[0];
        assert!(swamp_alb.chunks_exact(4).all(|px| px[3] == 0), "swamp screw must be non-emissive");
    }

    #[test]
    fn vortex_screw_live_vulkan_verification() {
        let Some(dir) = r3_data::install::guess() else { return };
        let preview_dir = std::env::var_os("PACK4_PREVIEW_DIR").map(std::path::PathBuf::from);
        let instance = crate::gpu::create_instance();
        let Ok(adapter) = crate::gpu::request_adapter(&instance, None) else { return };
        let optional_hdr = crate::gpu::select_hdr_feature(&adapter);
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vortex_screw_test"),
            required_features: optional_hdr,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        })) else {
            return;
        };

        let size = if preview_dir.is_some() { (1024, 768) } else { (320, 240) };
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vortex_screw_target"),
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

        let bay_lime = data.dev_showcase.iter().find(|i| i.title == "Vortex Screw (Limestone)").expect("Limestone screw bay").clone();
        let bay_wood = data.dev_showcase.iter().find(|i| i.title == "Vortex Screw (Forest)").expect("Forest screw bay").clone();
        for bay in [&bay_lime, &bay_wood] {
            assert_eq!(bay.status, super::super::dev_playground::UpgradeStatus::BuiltIn, "{} must be BuiltIn", bay.title);
            assert!(bay.modern_tris > bay.orig_tris + 600);
            eprintln!("Bay #{}: {} | orig={} -> modern={}", bay.bay, bay.title, bay.orig_tris, bay.modern_tris);
        }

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
                crate::capture::save_png(&device, &queue, &tex, p).expect("save vortex_screw shot");
            }
        };

        if let Some(pdir) = preview_dir.as_deref() {
            std::fs::create_dir_all(pdir).unwrap();
            for (bay, tag) in [(&bay_lime, "screw_limestone"), (&bay_wood, "screw_forest")] {
                let cam = look_at(bay.focus + Vec3::new(5.8, -10.5, 4.6), bay.focus);
                render_shot(&mut renderer, &mut scene, &cam, true, Some(&pdir.join(format!("{tag}_modern.png"))));
                render_shot(&mut renderer, &mut scene, &cam, false, Some(&pdir.join(format!("{tag}_orig.png"))));
            }
        } else {
            let cam = look_at(bay_lime.focus + Vec3::new(5.8, -10.5, 4.6), bay_lime.focus);
            render_shot(&mut renderer, &mut scene, &cam, true, None);
        }

        // Verify all 3 biome campaign levels (`moor_00`, `wood_10`, `swamp_81`, `swamp_82`) hook their dedicated 1024×1024 biome atlases!
        for (lvl_name, expected_path) in [
            ("moor_00", VORTEX_SCREW_LIMESTONE_ALBEDO_TEX_PATH),
            ("wood_10", VORTEX_SCREW_FOREST_ALBEDO_TEX_PATH),
            ("swamp_81", VORTEX_SCREW_SWAMP_ALBEDO_TEX_PATH),
            ("swamp_82", VORTEX_SCREW_SWAMP_ALBEDO_TEX_PATH),
        ] {
            let lvl = r3_data::level::Level::load(&dir, lvl_name).expect(lvl_name);
            let geo = r3_data::level::geometry::StaticGeometry::read(&lvl).expect("geo");
            let ldata = LevelSceneData::build(&lvl, &geo, &modern, &mut lookup);
            assert!(
                ldata.textures.iter().any(|t| t.path == expected_path),
                "{lvl_name} must register {expected_path} biome PBR atlas!"
            );
        }
    }
}
