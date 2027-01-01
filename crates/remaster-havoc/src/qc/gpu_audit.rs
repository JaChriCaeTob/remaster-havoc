//! Layer 2 QC auditor: single-process headless Vulkan GPU perf profiler,
//! smart auto-POI screenshot capture, and automated framebuffer visual-anomaly
//! diagnostics.
//!
//! Reuses a single `wgpu::Device`, `wgpu::Queue`, `Renderer`, `AssetHub`, and
//! offscreen render target across every level in a sweep so shaders stay hot
//! and VRAM stays flat across all ~50 levels.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::time::Instant;

use egui_wgpu::wgpu;
use glam::Vec3;
use serde::Serialize;

use crate::assets::AssetHub;
use crate::capture;
use crate::climate::Climates;
use crate::data::GameData;
use crate::render::outline::SecretFinderKind;
use crate::render::post::PostOverrides;
use crate::render::water::WaterInput;
use crate::render::wind::{self, Wind, WindUniform};
use crate::render::{self, CameraUniform, FlyCamera, GpuProfiler, LevelScene, Renderer, GPU_STAGES};
use crate::settings::{Language, Settings};
use crate::viewer;

use super::sim_audit::{QcFinding, Severity, SimPoi};
use super::QcOptions;

const WARMUP_FRAMES: usize = 25;
const POI_SETTLE_FRAMES: usize = 3;
const CLASSIC_SETTLE_FRAMES: usize = 2;
const MAX_EXTRA_POIS: usize = 3;
const PATCH_GRID_W: usize = 64;
const PATCH_GRID_H: usize = 36;

/// Hardware GPU timestamp summary for one of the 13 render passes in [`GPU_STAGES`].
#[derive(Debug, Clone, Serialize)]
pub struct GpuStageTiming {
    pub name: String,
    pub mean_us: f64,
    pub p95_us: f64,
    pub pct: f64,
}

/// Pure-Rust pixel health telemetry computed from a captured RGB framebuffer.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct FrameHealth {
    /// Mean BT.709 luminance in `0.0..=1.0`.
    pub mean_luma: f32,
    /// Median (p50) BT.709 luminance in `0.0..=1.0`.
    pub median_luma: f32,
    /// 5th-percentile BT.709 luminance in `0.0..=1.0`.
    pub p05_luma: f32,
    /// 95th-percentile BT.709 luminance in `0.0..=1.0`.
    pub p95_luma: f32,
    /// Percentage (`0.0..=100.0`) of pixels with `r <= 2 && g <= 2 && b <= 2`.
    pub pure_black_pct: f32,
    /// Percentage (`0.0..=100.0`) of a 64×36 downsampled grid occupied by the
    /// largest 4-connected pure-black patch (catches solid black shader/refraction
    /// splotches without false-triggering on thin dark outlines).
    pub largest_black_patch_pct: f32,
    /// Percentage (`0.0..=100.0`) of pixels with `r >= 252 && g >= 252 && b >= 252`.
    pub overexposed_pct: f32,
    /// Standard deviation of BT.709 luminance (detects solid/blank frames when `< 0.015`).
    pub luma_stddev: f32,
}

/// Metadata & automated visual health report for one captured screenshot.
#[derive(Debug, Clone, Serialize)]
pub struct GpuShotReport {
    pub tag: String,
    pub label: String,
    pub mode: String,
    /// Path relative to `QcOptions::out_dir` (e.g. `"shots/wood_10_spawn_modern.png"`).
    pub path: String,
    /// Camera pose `[x, y, z, yaw_deg, pitch_deg]`, directly usable with `--camera`.
    pub camera: [f32; 5],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look_at: Option<[f32; 3]>,
    pub health: FrameHealth,
}

/// Per-level Layer 2 GPU performance & visual audit results.
#[derive(Debug, Clone, Serialize)]
pub struct GpuLevelReport {
    pub load_ms: f64,
    pub upload_ms: f64,
    pub triangles: usize,
    pub draws: usize,
    pub characters: usize,
    pub vram_mb: f64,
    pub cpu_update_ms: f64,
    pub cpu_encode_ms: f64,
    pub gpu_mean_ms: f64,
    pub gpu_p50_ms: f64,
    pub gpu_p95_ms: f64,
    pub uncapped_fps: f64,
    pub has_timestamps: bool,
    pub mode_tag: String,
    pub gpu_stages_us: Vec<GpuStageTiming>,
    pub shots: Vec<GpuShotReport>,
    pub findings: Vec<QcFinding>,
}

/// Aggregate result of running a single-process Vulkan GPU sweep across levels.
pub struct GpuSweepResult {
    pub gpu_name: String,
    pub gpu_backend: String,
    pub reports: HashMap<String, Result<GpuLevelReport, String>>,
}

struct PoiCandidate {
    tag: String,
    label: String,
    pos: Vec3,
}

/// Runs the headless Vulkan GPU performance & visual-anomaly sweep across `levels`
/// in ONE GPU session (reusing device, queue, renderer, shader cache, and target texture).
pub fn run_gpu_sweep(
    settings: &Settings,
    data: &GameData,
    levels: &[String],
    sim_pois_by_level: &HashMap<&str, &[SimPoi]>,
    opts: &QcOptions,
) -> Result<GpuSweepResult, String> {
    let size = (opts.size.0.max(64), opts.size.1.max(64));
    let frames = opts.gpu_frames.max(1);

    let instance = crate::gpu::create_instance();
    let adapter = crate::gpu::request_adapter(&instance, None)?;
    let info = adapter.get_info();
    let gpu_name = info.name.clone();
    let gpu_backend = format!("{:?}", info.backend);

    let ts_features = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    let has_ts = adapter.features().contains(ts_features);
    let optional = crate::gpu::select_optional_features(&adapter);
    let required_features = (if has_ts { ts_features } else { wgpu::Features::empty() }) | optional;
    let (device, queue) = render::dlss::request_device_with_ngx(
        &adapter,
        &wgpu::DeviceDescriptor {
            label: Some("remaster-havoc qc"),
            required_features,
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        },
    )?;

    let surface_format = wgpu::TextureFormat::Rgba8Unorm;
    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("qc target"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: surface_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&Default::default());

    let shots_dir = opts.out_dir.join("shots");
    std::fs::create_dir_all(&shots_dir)
        .map_err(|e| format!("failed to create shots dir {}: {e}", shots_dir.display()))?;

    let assets = AssetHub::new(settings.rework()).current();
    let archives = data.tex32_archives.clone();

    let mut renderer = Renderer::new_with_cache(&device, surface_format, Some(&info));
    renderer.set_dlss_mode(opts.dlss_mode);
    if has_ts {
        renderer.profiler = Some(GpuProfiler::new(&device, &queue));
    }

    let mode_tag = match renderer.active_dlss_mode(true) {
        Some(m) => format!("Modern + DLSS {}", m.label()),
        None if opts.dlss_mode.is_enabled() => {
            format!("Modern (DLSS {} unavailable -> 4x MSAA)", opts.dlss_mode.label())
        }
        None => "Modern 4x MSAA".to_owned(),
    };

    println!(
        "[qc] GPU: {} ({}) | {} @ {}x{} | timestamps={}",
        gpu_name, gpu_backend, mode_tag, size.0, size.1, has_ts
    );

    let mut reports = HashMap::with_capacity(levels.len());
    let total = levels.len();

    for (idx, level_name) in levels.iter().enumerate() {
        let sim_pois = sim_pois_by_level.get(level_name.as_str()).copied().unwrap_or(&[]);
        let res = audit_single_level(
            &device,
            &queue,
            &mut renderer,
            &target_tex,
            &target_view,
            size,
            frames,
            has_ts,
            &mode_tag,
            settings,
            data,
            &archives,
            &assets,
            level_name,
            sim_pois,
            opts,
        );
        match &res {
            Ok(rep) => {
                let n_fail = rep.findings.iter().filter(|f| matches!(f.severity, Severity::Fail)).count();
                let n_warn = rep.findings.iter().filter(|f| matches!(f.severity, Severity::Warn)).count();
                println!(
                    "[qc] [gpu {}/{}] {:12} | tris={:7} | load={:5.0}ms | gpu={:5.2}/{:5.2}ms | vram={:5.0}MB | shots={} | {}f/{}w",
                    idx + 1,
                    total,
                    level_name,
                    rep.triangles,
                    rep.load_ms,
                    rep.gpu_p50_ms,
                    rep.gpu_p95_ms,
                    rep.vram_mb,
                    rep.shots.len(),
                    n_fail,
                    n_warn
                );
            }
            Err(err) => {
                eprintln!("[qc] [gpu {}/{}] {:12} | ERROR: {err}", idx + 1, total, level_name);
            }
        }
        reports.insert(level_name.clone(), res);
        // Ensure destroyed per-level GPU buffers/textures are reclaimed before loading the next level.
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
    }

    // Shut down Renderer (and NVIDIA NGX) cleanly BEFORE `device` drops.
    drop(renderer);
    drop(target_view);
    drop(target_tex);
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    Ok(GpuSweepResult { gpu_name, gpu_backend, reports })
}

#[allow(clippy::too_many_arguments)]
fn audit_single_level(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    target_tex: &wgpu::Texture,
    target_view: &wgpu::TextureView,
    size: (u32, u32),
    frames: usize,
    has_ts: bool,
    mode_tag: &str,
    settings: &Settings,
    data: &GameData,
    archives: &[(String, std::sync::Arc<r3_data::cnt::CntArchive>)],
    assets: &crate::assets::Assets,
    level_name: &str,
    sim_pois: &[SimPoi],
    opts: &QcOptions,
) -> Result<GpuLevelReport, String> {
    let load_t0 = Instant::now();
    let (scene_data, _hud, start_cam, _sound) =
        viewer::load(&data.dir, level_name, archives, assets, Language::English)?;
    let load_ms = load_t0.elapsed().as_secs_f64() * 1000.0;

    let light_shadow_slots = settings.display.effective_light_shadow_slots();
    let upload_t0 = Instant::now();
    let mut scene = LevelScene::upload(device, queue, renderer, scene_data);
    scene.set_modern(device, queue, renderer, true);
    scene.set_updated_models(device, queue, renderer, true);
    scene.set_shadows(true);
    scene.set_lights(queue, true, light_shadow_slots);
    scene.set_character_ai(true);
    let upload_ms = upload_t0.elapsed().as_secs_f64() * 1000.0;
    renderer.reset_dlss();

    let climate = Climates::load(&assets.rework.wind_file()).for_level(level_name);
    let mut wind = Wind::new(wind::seed_of(level_name), start_cam.position, climate);

    let dt = 1.0 / 60.0_f32;
    let aspect = size.0 as f32 / size.1.max(1) as f32;

    let mut cpu_update_us = Vec::with_capacity(frames);
    let mut cpu_encode_us = Vec::with_capacity(frames);
    let mut gpu_stage_us = vec![[0.0f64; 13]; frames];
    let mut gpu_total_us = Vec::with_capacity(frames);

    let mut elapsed = 0.0f32;
    for frame_idx in 0..(WARMUP_FRAMES + frames) {
        elapsed += dt;
        wind.update(dt, start_cam.position);
        let wind_u = wind.uniform();

        let t_upd0 = Instant::now();
        scene.update_characters(device, queue, dt, &start_cam, false);
        scene.update_cloth(queue, dt, elapsed, &wind_u, start_cam.position);
        let upd_us = t_upd0.elapsed().as_secs_f64() * 1e6;

        let cam_u = build_camera_uniform(&start_cam, aspect, elapsed, true, wind_u, &scene);
        let water_input = WaterInput {
            focus: start_cam.position.truncate(),
            dt,
            drops: scene.take_splash_drops(),
        };

        let t_enc0 = Instant::now();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("qc frame") });
        let pre_cmds = renderer.draw(
            device,
            queue,
            &mut encoder,
            target_view,
            size,
            &scene,
            &cam_u,
            &water_input,
            PostOverrides::default(),
        );
        let cmd = encoder.finish();
        let enc_us = t_enc0.elapsed().as_secs_f64() * 1e6;

        let t_sub0 = Instant::now();
        queue.submit(pre_cmds.into_iter().chain(std::iter::once(cmd)));
        let stage_us = if let Some(prof) = renderer.profiler.as_ref() {
            prof.read_us(device)
        } else {
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            [0.0; 13]
        };
        let wall_gpu_us = t_sub0.elapsed().as_secs_f64() * 1e6;

        if frame_idx >= WARMUP_FRAMES {
            let i = frame_idx - WARMUP_FRAMES;
            cpu_update_us.push(upd_us);
            cpu_encode_us.push(enc_us);
            gpu_stage_us[i] = stage_us;
            let sum_gpu: f64 = if has_ts { stage_us.iter().sum() } else { wall_gpu_us };
            gpu_total_us.push(sum_gpu);
        }
    }

    let vram = renderer.vram_breakdown(&scene);
    let vram_mb = vram.total_bytes() as f64 / (1024.0 * 1024.0);
    let triangles = scene.triangles();
    let draws = scene.draws.len();
    let characters = scene.character_count();

    let m_upd_us = mean(&cpu_update_us);
    let m_enc_us = mean(&cpu_encode_us);
    let m_cpu_us = m_upd_us + m_enc_us;
    let m_gpu_us = mean(&gpu_total_us);
    let p50_gpu_us = percentile(&gpu_total_us, 0.50);
    let p95_gpu_us = percentile(&gpu_total_us, 0.95);

    let cpu_update_ms = m_upd_us / 1000.0;
    let cpu_encode_ms = m_enc_us / 1000.0;
    let gpu_mean_ms = m_gpu_us / 1000.0;
    let gpu_p50_ms = p50_gpu_us / 1000.0;
    let gpu_p95_ms = p95_gpu_us / 1000.0;
    let uncapped_fps = 1_000_000.0 / m_cpu_us.max(p50_gpu_us).max(1.0);

    let gpu_stages_us: Vec<GpuStageTiming> = GPU_STAGES
        .iter()
        .enumerate()
        .map(|(s_idx, name)| {
            let vals: Vec<f64> = gpu_stage_us.iter().map(|a| a[s_idx]).collect();
            let sm = mean(&vals);
            let sp = percentile(&vals, 0.95);
            let pct = if m_gpu_us > 0.0 { sm / m_gpu_us * 100.0 } else { 0.0 };
            GpuStageTiming { name: (*name).to_owned(), mean_us: sm, p95_us: sp, pct }
        })
        .collect();

    let mut findings = Vec::new();
    let mut shots = Vec::new();
    let level_slug = sanitize_filename_part(level_name);

    // 1. Capture & analyze the steady-state `spawn` Modern frame (ONE GPU readback!).
    let spawn_rel = format!("shots/{level_slug}_spawn_modern.png");
    let spawn_abs = opts.out_dir.join(&spawn_rel);
    let spawn_health = capture_analyze_and_save(device, queue, target_tex, &spawn_abs)?;
    let spawn_pos = start_cam.position.to_array();
    let spawn_cam_pose = camera_pose_array(&start_cam);
    findings.extend(evaluate_frame_health("spawn", spawn_pos, &spawn_health));
    shots.push(GpuShotReport {
        tag: "spawn".to_owned(),
        label: "Spawn".to_owned(),
        mode: "modern".to_owned(),
        path: spawn_rel,
        camera: spawn_cam_pose,
        look_at: None,
        health: spawn_health,
    });

    // 2. Optional Classic 2003 spawn comparison capture.
    if opts.capture_classic {
        scene.set_modern(device, queue, renderer, false);
        scene.set_lights(queue, true, 0);
        renderer.reset_dlss();

        for _ in 0..CLASSIC_SETTLE_FRAMES {
            let wind_u = wind.uniform();
            scene.update_characters(device, queue, 0.0, &start_cam, false);
            let cam_u = build_camera_uniform(&start_cam, aspect, elapsed, false, wind_u, &scene);
            let water_input = WaterInput { focus: start_cam.position.truncate(), dt: 0.0, drops: Vec::new() };
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("qc classic shot"),
            });
            let pre_cmds = renderer.draw(
                device,
                queue,
                &mut encoder,
                target_view,
                size,
                &scene,
                &cam_u,
                &water_input,
                PostOverrides::default(),
            );
            queue.submit(pre_cmds.into_iter().chain(std::iter::once(encoder.finish())));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }

        let classic_rel = format!("shots/{level_slug}_spawn_classic.png");
        let classic_abs = opts.out_dir.join(&classic_rel);
        let classic_health = capture_analyze_and_save(device, queue, target_tex, &classic_abs)?;
        findings.extend(evaluate_frame_health("spawn/classic", spawn_pos, &classic_health));
        shots.push(GpuShotReport {
            tag: "spawn".to_owned(),
            label: "Spawn (Classic)".to_owned(),
            mode: "classic".to_owned(),
            path: classic_rel,
            camera: spawn_cam_pose,
            look_at: None,
            health: classic_health,
        });

        // Restore Modern mode for subsequent POI shots.
        scene.set_modern(device, queue, renderer, true);
        scene.set_lights(queue, true, light_shadow_slots);
        renderer.reset_dlss();
    }

    // 3. Smart Auto-POI Camera Selection (up to 3 extra Modern viewpoints).
    let extra_pois = select_extra_pois(device, queue, &mut scene, &start_cam, sim_pois);
    for poi in extra_pois {
        let poi_cam = place_poi_camera(&scene, poi.pos);
        renderer.reset_dlss();

        for _ in 0..POI_SETTLE_FRAMES {
            elapsed += dt;
            wind.update(dt, poi_cam.position);
            let wind_u = wind.uniform();
            scene.update_characters(device, queue, dt, &poi_cam, false);
            scene.update_cloth(queue, dt, elapsed, &wind_u, poi_cam.position);
            let cam_u = build_camera_uniform(&poi_cam, aspect, elapsed, true, wind_u, &scene);
            let water_input = WaterInput {
                focus: poi_cam.position.truncate(),
                dt,
                drops: scene.take_splash_drops(),
            };
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("qc poi shot"),
            });
            let pre_cmds = renderer.draw(
                device,
                queue,
                &mut encoder,
                target_view,
                size,
                &scene,
                &cam_u,
                &water_input,
                PostOverrides::default(),
            );
            queue.submit(pre_cmds.into_iter().chain(std::iter::once(encoder.finish())));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }

        let poi_rel = format!("shots/{level_slug}_{}_modern.png", poi.tag);
        let poi_abs = opts.out_dir.join(&poi_rel);
        let poi_health = capture_analyze_and_save(device, queue, target_tex, &poi_abs)?;
        let cam_pos = poi_cam.position.to_array();
        findings.extend(evaluate_frame_health(&poi.tag, cam_pos, &poi_health));
        shots.push(GpuShotReport {
            tag: poi.tag,
            label: poi.label,
            mode: "modern".to_owned(),
            path: poi_rel,
            camera: camera_pose_array(&poi_cam),
            look_at: Some(poi.pos.to_array()),
            health: poi_health,
        });
    }

    // 4. Performance budget findings.
    if triangles > 400_000 {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "perf".to_owned(),
            message: format!("high geometry count: {triangles} triangles (> 400,000 budget)"),
            pos: None,
        });
    }
    if gpu_p95_ms > 16.6 {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "perf".to_owned(),
            message: format!("GPU p95 frame time {gpu_p95_ms:.2} ms exceeds 16.6 ms (60 FPS budget)"),
            pos: None,
        });
    }
    if load_ms > 6000.0 {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "perf".to_owned(),
            message: format!("slow level load: {load_ms:.0} ms (> 6,000 ms budget)"),
            pos: None,
        });
    }

    // Explicitly drop scene BEFORE returning so VRAM is reclaimed cleanly each iteration.
    drop(scene);

    Ok(GpuLevelReport {
        load_ms,
        upload_ms,
        triangles,
        draws,
        characters,
        vram_mb,
        cpu_update_ms,
        cpu_encode_ms,
        gpu_mean_ms,
        gpu_p50_ms,
        gpu_p95_ms,
        uncapped_fps,
        has_timestamps: has_ts,
        mode_tag: mode_tag.to_owned(),
        gpu_stages_us,
        shots,
        findings,
    })
}

fn camera_pose_array(camera: &FlyCamera) -> [f32; 5] {
    [
        camera.position.x,
        camera.position.y,
        camera.position.z,
        camera.yaw.to_degrees(),
        camera.pitch.to_degrees(),
    ]
}

fn build_camera_uniform(
    camera: &FlyCamera,
    aspect: f32,
    elapsed: f32,
    modern: bool,
    wind_u: WindUniform,
    scene: &LevelScene,
) -> CameraUniform {
    let mut cam_u = CameraUniform {
        view_proj: camera.view_proj(aspect).to_cols_array_2d(),
        eye: [camera.position.x, camera.position.y, camera.position.z, 1.0],
        time: [elapsed, if modern { 1.0 } else { 0.0 }, 0.0, 0.0],
        fog_color: [0.0; 4],
        fog: [0.0; 4],
        background: [0.05, 0.07, 0.12, 1.0],
        clip: [0.0; 4],
        wind: wind_u,
        water_boxes: [[0.0; 4]; 4],
        water_zs: [-1.0e9; 4],
        water_mask_rect: [0.0; 4],
    };
    cam_u.set_fog(scene.fog_at(camera.position));
    cam_u
}

/// Performs ONE GPU readback, runs [`analyze_rgb_frame`] in memory, and writes the PNG to disk.
fn capture_analyze_and_save(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target_tex: &wgpu::Texture,
    path: &Path,
) -> Result<FrameHealth, String> {
    let rb = capture::readback_rgb(device, queue, target_tex)?;
    let health = analyze_rgb_frame(rb.width, rb.height, &rb.rgb);
    capture::write_png_rgb(rb.width, rb.height, &rb.rgb, path)?;
    Ok(health)
}

/// Selects up to 3 diverse extra POIs from `sim_pois`, supplemented by
/// `scene.secret_finder_targets()` when `sim_pois` did not supply a secret/collectible POI.
fn select_extra_pois(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut LevelScene,
    start_cam: &FlyCamera,
    sim_pois: &[SimPoi],
) -> Vec<PoiCandidate> {
    let mut candidates = Vec::new();
    let mut sim_tags = HashSet::new();

    for poi in sim_pois {
        if !poi.pos.iter().all(|v| v.is_finite()) {
            continue;
        }
        let tag = sanitize_filename_part(&poi.tag);
        sim_tags.insert(tag.clone());
        candidates.push(PoiCandidate { tag, label: poi.label.clone(), pos: Vec3::from(poi.pos) });
    }

    // Query Secret Finder targets if `sim_pois` didn't already cover secret/cage/collectible slots.
    let need_sf = candidates.len() < MAX_EXTRA_POIS
        || (!sim_tags.contains("secret") && !sim_tags.contains("cage"));
    if need_sf {
        let sf_targets = collect_secret_finder_targets(device, queue, scene, start_cam);
        for target in sf_targets {
            if !target.position.is_finite() {
                continue;
            }
            let (tag, label) = match target.kind {
                SecretFinderKind::Secret => ("secret", "Secret"),
                SecretFinderKind::Cage => ("cage", "Teensie Cage"),
                SecretFinderKind::Matuvu => ("matuvu", "Matuvu"),
                SecretFinderKind::Tribelle => ("tribelle", "Tribelle"),
            };
            if sim_tags.contains(tag) {
                continue;
            }
            candidates.push(PoiCandidate {
                tag: tag.to_owned(),
                label: label.to_owned(),
                pos: target.position,
            });
        }
    }

    // Prioritize high-signal categories first: boss -> secret -> cage -> climb -> matuvu -> tribelle -> other.
    candidates.sort_by_key(|c| poi_tag_priority(&c.tag));

    let mut chosen: Vec<PoiCandidate> = Vec::with_capacity(MAX_EXTRA_POIS);
    let mut chosen_tags = HashSet::new();
    let mut deferred = Vec::new();

    let is_far_enough = |pos: Vec3, chosen: &[PoiCandidate]| -> bool {
        if pos.distance(start_cam.position) < 4.0 {
            return false;
        }
        chosen.iter().all(|prev| pos.distance(prev.pos) >= 5.0)
    };

    // Pass 1: pick at most one POI per distinct tag for maximum scene coverage.
    for cand in candidates {
        if chosen.len() >= MAX_EXTRA_POIS {
            break;
        }
        if !is_far_enough(cand.pos, &chosen) {
            continue;
        }
        if chosen_tags.insert(cand.tag.clone()) {
            chosen.push(cand);
        } else {
            deferred.push(cand);
        }
    }

    // Pass 2: fill any remaining slots from deferred candidates.
    for cand in deferred {
        if chosen.len() >= MAX_EXTRA_POIS {
            break;
        }
        if is_far_enough(cand.pos, &chosen) {
            chosen.push(cand);
        }
    }

    // Ensure every chosen POI has a unique filename-safe tag (never colliding with "spawn").
    let mut used_tags: HashSet<String> = HashSet::from(["spawn".to_owned()]);
    for poi in &mut chosen {
        let base = if poi.tag == "spawn" { "poi_spawn".to_owned() } else { poi.tag.clone() };
        let mut unique = base.clone();
        let mut suffix = 2usize;
        while !used_tags.insert(unique.clone()) {
            unique = format!("{base}_{suffix}");
            suffix += 1;
        }
        poi.tag = unique;
    }

    chosen
}

fn collect_secret_finder_targets(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut LevelScene,
    start_cam: &FlyCamera,
) -> Vec<crate::render::outline::SecretFinderTarget> {
    if !scene.secret_finder_targets().is_empty() {
        return scene.secret_finder_targets().to_vec();
    }
    let toggled = if let Some(w) = scene.world_mut() {
        if !w.cheats.secret_finder {
            w.cheats.secret_finder = true;
            true
        } else {
            false
        }
    } else {
        false
    };
    if !toggled {
        return Vec::new();
    }
    scene.update_characters(device, queue, 0.0, start_cam, false);
    let targets = scene.secret_finder_targets().to_vec();
    if let Some(w) = scene.world_mut() {
        w.cheats.secret_finder = false;
    }
    // Clear Secret Finder outlines/beacons before rendering clean QC screenshots.
    scene.update_characters(device, queue, 0.0, start_cam, false);
    targets
}

fn poi_tag_priority(tag: &str) -> u8 {
    match tag {
        "boss" => 0,
        "secret" => 1,
        "cage" => 2,
        "climb" => 3,
        "matuvu" => 4,
        "tribelle" => 5,
        _ => 6,
    }
}

/// Places a camera ~9u away and +2.5u above `poi_pos`, testing 4 horizontal
/// directions against `scene.camera_collision().ray(...)` to pick the most
/// unobstructed sightline, looking directly at `poi_pos`.
fn place_poi_camera(scene: &LevelScene, poi_pos: Vec3) -> FlyCamera {
    const DIST: f32 = 9.0;
    const HEIGHT: f32 = 2.5;
    const RAY_Z_LIFT: f32 = 0.5;
    const WALL_MARGIN: f32 = 0.75;
    const MIN_DIST: f32 = 1.5;

    const DIRS: [(f32, f32); 4] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];

    let ray_origin = poi_pos + Vec3::new(0.0, 0.0, RAY_Z_LIFT);
    let collision = scene.camera_collision();

    let mut best_eye = poi_pos + Vec3::new(DIST, 0.0, HEIGHT);
    let mut best_clear = -1.0_f32;

    for (dx, dy) in DIRS {
        let desired = poi_pos + Vec3::new(dx * DIST, dy * DIST, HEIGHT);
        let delta = desired - ray_origin;
        let full_len = delta.length();
        let (clear_dist, eye) = match collision.ray(ray_origin, desired, false) {
            None => (full_len, desired),
            Some(hit) => {
                let safe_t = (hit.distance - WALL_MARGIN).max(MIN_DIST).min(full_len);
                let dir = delta / full_len.max(1e-5);
                (hit.distance, ray_origin + dir * safe_t)
            }
        };
        if clear_dist > best_clear {
            best_clear = clear_dist;
            best_eye = eye;
        }
    }

    FlyCamera::looking_at(best_eye, poi_pos)
}

/// Fast pure-Rust pixel analyzer on an 8-bit RGB framebuffer (`width * height * 3` bytes).
pub fn analyze_rgb_frame(width: u32, height: u32, rgb: &[u8]) -> FrameHealth {
    let w = width as usize;
    let h = height as usize;
    let pixel_count = w.saturating_mul(h);
    let byte_len = pixel_count.saturating_mul(3);
    if pixel_count == 0 || rgb.len() < byte_len {
        return FrameHealth {
            mean_luma: 0.0,
            median_luma: 0.0,
            p05_luma: 0.0,
            p95_luma: 0.0,
            pure_black_pct: 100.0,
            largest_black_patch_pct: 100.0,
            overexposed_pct: 0.0,
            luma_stddev: 0.0,
        };
    }

    let gw = PATCH_GRID_W.min(w);
    let gh = PATCH_GRID_H.min(h);
    let cell_count = gw * gh;
    let mut cell_total = vec![0u32; cell_count];
    let mut cell_black = vec![0u32; cell_count];

    let mut hist = [0u32; 1024];
    let mut sum_luma = 0.0_f64;
    let mut sum_luma_sq = 0.0_f64;
    let mut pure_black = 0u64;
    let mut overexposed = 0u64;

    let pixels = &rgb[..byte_len];
    for (y, row) in pixels.chunks_exact(w * 3).enumerate() {
        let gy = (y * gh) / h;
        let row_cell_base = gy * gw;
        for (x, px) in row.chunks_exact(3).enumerate() {
            let (r, g, b) = (px[0], px[1], px[2]);
            let luma = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0;
            let luma_f64 = luma as f64;
            sum_luma += luma_f64;
            sum_luma_sq += luma_f64 * luma_f64;

            let bin = (luma * 1023.0).round().clamp(0.0, 1023.0) as usize;
            hist[bin] += 1;

            let cell = row_cell_base + (x * gw) / w;
            cell_total[cell] += 1;

            if r <= 2 && g <= 2 && b <= 2 {
                pure_black += 1;
                cell_black[cell] += 1;
            }
            if r >= 252 && g >= 252 && b >= 252 {
                overexposed += 1;
            }
        }
    }

    let n = pixel_count as f64;
    let mean = sum_luma / n;
    let variance = (sum_luma_sq / n - mean * mean).max(0.0);
    let luma_stddev = variance.sqrt() as f32;

    let quantile = |q: f64| -> f32 {
        let target = ((n - 1.0) * q).round() as u64;
        let mut acc = 0u64;
        for (i, &c) in hist.iter().enumerate() {
            acc += c as u64;
            if acc > target {
                return i as f32 / 1023.0;
            }
        }
        1.0
    };

    // A downsampled cell counts as pure-black when >= 75% of its pixels are pure black.
    // This separates solid black shader/refraction patches from thin dark outlines.
    let is_black_cell: Vec<bool> = cell_total
        .iter()
        .zip(cell_black.iter())
        .map(|(&tot, &blk)| tot > 0 && blk.saturating_mul(4) >= tot.saturating_mul(3))
        .collect();

    let mut visited = vec![false; cell_count];
    let mut queue = VecDeque::new();
    let mut max_patch_cells = 0usize;

    for idx in 0..cell_count {
        if visited[idx] || !is_black_cell[idx] {
            continue;
        }
        visited[idx] = true;
        queue.push_back(idx);
        let mut comp_size = 0usize;
        while let Some(cur) = queue.pop_front() {
            comp_size += 1;
            let cx = cur % gw;
            let cy = cur / gw;
            if cx > 0 {
                let nb = cur - 1;
                if !visited[nb] && is_black_cell[nb] {
                    visited[nb] = true;
                    queue.push_back(nb);
                }
            }
            if cx + 1 < gw {
                let nb = cur + 1;
                if !visited[nb] && is_black_cell[nb] {
                    visited[nb] = true;
                    queue.push_back(nb);
                }
            }
            if cy > 0 {
                let nb = cur - gw;
                if !visited[nb] && is_black_cell[nb] {
                    visited[nb] = true;
                    queue.push_back(nb);
                }
            }
            if cy + 1 < gh {
                let nb = cur + gw;
                if !visited[nb] && is_black_cell[nb] {
                    visited[nb] = true;
                    queue.push_back(nb);
                }
            }
        }
        if comp_size > max_patch_cells {
            max_patch_cells = comp_size;
        }
    }

    FrameHealth {
        mean_luma: mean as f32,
        median_luma: quantile(0.50),
        p05_luma: quantile(0.05),
        p95_luma: quantile(0.95),
        pure_black_pct: (pure_black as f64 / n * 100.0) as f32,
        largest_black_patch_pct: (max_patch_cells as f64 / cell_count as f64 * 100.0) as f32,
        overexposed_pct: (overexposed as f64 / n * 100.0) as f32,
        luma_stddev,
    }
}

/// Evaluates calibrated visual-anomaly thresholds for a captured screenshot.
pub fn evaluate_frame_health(tag: &str, camera_pos: [f32; 3], health: &FrameHealth) -> Vec<QcFinding> {
    let mut findings = Vec::new();
    if health.pure_black_pct >= 85.0 {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: "visual".to_owned(),
            message: format!(
                "[{tag}] frame is {:.1}% pure black (broken render or camera in void)",
                health.pure_black_pct
            ),
            pos: Some(camera_pos),
        });
        return findings;
    }
    if health.luma_stddev < 0.012 {
        findings.push(QcFinding {
            severity: Severity::Fail,
            category: "visual".to_owned(),
            message: format!(
                "[{tag}] blank/solid-color frame (luma_stddev={:.4}, mean_luma={:.3})",
                health.luma_stddev, health.mean_luma
            ),
            pos: Some(camera_pos),
        });
        return findings;
    }
    if health.largest_black_patch_pct >= 12.0 {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "visual".to_owned(),
            message: format!(
                "[{tag}] large pure-black patch ({:.1}% of frame; possible black shader/refraction splotch)",
                health.largest_black_patch_pct
            ),
            pos: Some(camera_pos),
        });
    }
    if health.overexposed_pct >= 18.0 {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "visual".to_owned(),
            message: format!(
                "[{tag}] overexposed frame ({:.1}% near-white pixels; possible blown-out shield/bloom)",
                health.overexposed_pct
            ),
            pos: Some(camera_pos),
        });
    }
    if health.median_luma < 0.045 {
        findings.push(QcFinding {
            severity: Severity::Warn,
            category: "visual".to_owned(),
            message: format!(
                "[{tag}] crushed-dark arena lighting (median_luma={:.3}, mean_luma={:.3})",
                health.median_luma, health.mean_luma
            ),
            pos: Some(camera_pos),
        });
    }
    findings
}

fn sanitize_filename_part(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "poi".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.iter().sum::<f64>() / v.len() as f64
}

fn percentile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut sorted = v.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = ((sorted.len() as f64 * p) as usize).min(sorted.len().saturating_sub(1));
    sorted[idx]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_gradient(w: u32, h: u32, min_v: u8, max_v: u8) -> Vec<u8> {
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        let span = (max_v - min_v) as f32;
        for y in 0..h {
            for x in 0..w {
                let t = (x as f32 / (w - 1).max(1) as f32 + y as f32 / (h - 1).max(1) as f32) * 0.5;
                let v = (min_v as f32 + t * span).round().clamp(0.0, 255.0) as u8;
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        rgb
    }

    #[test]
    fn analyze_normal_gradient_is_healthy() {
        let (w, h) = (128, 72);
        let rgb = make_gradient(w, h, 24, 220);
        let health = analyze_rgb_frame(w, h, &rgb);
        assert!((0.40..=0.56).contains(&health.mean_luma), "mean_luma={}", health.mean_luma);
        assert!((0.40..=0.56).contains(&health.median_luma), "median_luma={}", health.median_luma);
        assert!(health.p05_luma < 0.25, "p05_luma={}", health.p05_luma);
        assert!(health.p95_luma > 0.70, "p95_luma={}", health.p95_luma);
        assert!(health.luma_stddev > 0.10, "luma_stddev={}", health.luma_stddev);
        assert_eq!(health.pure_black_pct, 0.0);
        assert_eq!(health.largest_black_patch_pct, 0.0);
        assert_eq!(health.overexposed_pct, 0.0);

        let findings = evaluate_frame_health("spawn", [0.0; 3], &health);
        assert!(findings.is_empty(), "expected no findings, got {findings:?}");
    }

    #[test]
    fn analyze_solid_black_fails() {
        let (w, h) = (128, 72);
        let rgb = vec![0u8; (w * h * 3) as usize];
        let health = analyze_rgb_frame(w, h, &rgb);
        assert_eq!(health.mean_luma, 0.0);
        assert_eq!(health.median_luma, 0.0);
        assert_eq!(health.pure_black_pct, 100.0);
        assert_eq!(health.largest_black_patch_pct, 100.0);
        assert_eq!(health.luma_stddev, 0.0);

        let findings = evaluate_frame_health("spawn", [1.0, 2.0, 3.0], &health);
        assert!(
            findings.iter().any(|f| matches!(f.severity, Severity::Fail) && f.category == "visual"),
            "expected visual Fail on solid black frame, got {findings:?}"
        );
    }

    #[test]
    fn analyze_solid_gray_blank_fails() {
        let (w, h) = (128, 72);
        let rgb = vec![128u8; (w * h * 3) as usize];
        let health = analyze_rgb_frame(w, h, &rgb);
        assert_eq!(health.pure_black_pct, 0.0);
        assert!(health.luma_stddev < 0.001, "luma_stddev={}", health.luma_stddev);

        let findings = evaluate_frame_health("spawn", [0.0; 3], &health);
        assert!(
            findings.iter().any(|f| matches!(f.severity, Severity::Fail) && f.category == "visual"),
            "expected visual Fail on flat gray frame, got {findings:?}"
        );
    }

    #[test]
    fn analyze_black_patch_center_warns_without_failing() {
        let (w, h) = (128, 72);
        let mut rgb = make_gradient(w, h, 40, 210);
        // Carve a centered 64x36 solid black rectangle (exact 25% of frame).
        for y in 18..54 {
            for x in 32..96 {
                let off = ((y * w + x) * 3) as usize;
                rgb[off] = 0;
                rgb[off + 1] = 0;
                rgb[off + 2] = 0;
            }
        }
        let health = analyze_rgb_frame(w, h, &rgb);
        assert!((24.0..=26.0).contains(&health.pure_black_pct), "pure_black_pct={}", health.pure_black_pct);
        assert!(
            (22.0..=27.0).contains(&health.largest_black_patch_pct),
            "largest_black_patch_pct={}",
            health.largest_black_patch_pct
        );
        assert!(health.luma_stddev > 0.10);

        let findings = evaluate_frame_health("boss", [10.0, 20.0, 5.0], &health);
        assert!(!findings.iter().any(|f| matches!(f.severity, Severity::Fail)));
        assert!(
            findings.iter().any(|f| matches!(f.severity, Severity::Warn) && f.message.contains("pure-black patch")),
            "expected pure-black patch warning, got {findings:?}"
        );
    }

    #[test]
    fn analyze_overexposed_white_frame_warns() {
        let (w, h) = (128, 72);
        let mut rgb = make_gradient(w, h, 30, 180);
        // Overexpose top 35% of the frame (~25 rows out of 72).
        for y in 0..26 {
            for x in 0..w {
                let off = ((y * w + x) * 3) as usize;
                rgb[off] = 255;
                rgb[off + 1] = 255;
                rgb[off + 2] = 255;
            }
        }
        let health = analyze_rgb_frame(w, h, &rgb);
        assert!(health.overexposed_pct > 30.0, "overexposed_pct={}", health.overexposed_pct);
        assert!(health.luma_stddev > 0.10);

        let findings = evaluate_frame_health("spawn", [0.0; 3], &health);
        assert!(!findings.iter().any(|f| matches!(f.severity, Severity::Fail)));
        assert!(
            findings.iter().any(|f| matches!(f.severity, Severity::Warn) && f.message.contains("overexposed")),
            "expected overexposed warning, got {findings:?}"
        );
    }

    #[test]
    fn analyze_dark_frame_warns() {
        let (w, h) = (128, 72);
        // Crushed-dark scene (above pure-black threshold <= 2, below median_luma < 0.045)
        // with a small lit region so it isn't classified as a flat blank frame.
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                if x < 36 && y < 20 {
                    rgb.extend_from_slice(&[135, 135, 135]);
                } else {
                    rgb.extend_from_slice(&[6, 7, 9]);
                }
            }
        }
        let health = analyze_rgb_frame(w, h, &rgb);
        assert_eq!(health.pure_black_pct, 0.0);
        assert!(health.median_luma < 0.045, "median_luma={}", health.median_luma);
        assert!(health.luma_stddev > 0.05, "luma_stddev={}", health.luma_stddev);

        let findings = evaluate_frame_health("secret", [0.0; 3], &health);
        assert!(!findings.iter().any(|f| matches!(f.severity, Severity::Fail)));
        assert!(
            findings.iter().any(|f| matches!(f.severity, Severity::Warn) && f.message.contains("dark")),
            "expected crushed-dark warning, got {findings:?}"
        );
    }

    #[test]
    fn analyze_thin_dark_outlines_do_not_trigger_black_patch() {
        let (w, h) = (256, 144);
        let mut rgb = make_gradient(w, h, 40, 210);
        // Draw crisp 1-pixel black outlines every 8 rows and columns.
        for y in 0..h {
            for x in 0..w {
                if x % 8 == 0 || y % 8 == 0 {
                    let off = ((y * w + x) * 3) as usize;
                    rgb[off] = 0;
                    rgb[off + 1] = 0;
                    rgb[off + 2] = 0;
                }
            }
        }
        let health = analyze_rgb_frame(w, h, &rgb);
        assert!(health.pure_black_pct > 20.0, "expected thin lines to contribute >20% raw black pixels");
        assert_eq!(
            health.largest_black_patch_pct, 0.0,
            "thin outlines must not trigger large connected black patch"
        );
    }
}
