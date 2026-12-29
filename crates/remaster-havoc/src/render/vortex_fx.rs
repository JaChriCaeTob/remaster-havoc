//! Volumetric 3D Vortex Cyclone VFX (`crystal.wgsl` Mode 9, `water2.x == 9.0`)
//! for Rayman 3's green **Vortex** powerup attack (`LaunchAGO(10022)` from `YAM_Poing`).
//!
//! Replaces the legacy 2D stacked sprite cards in Modern mode (Classic 2003 mode on
//! `F1` keeps the original 7-ring cards untouched) with a three-layer volumetric 3D
//! cyclone rendered in the Stage 3 `ALPHA_BLENDING` + `depth_write = false` + `scene_bg`
//! pass (zero extra render passes, zero extra VRAM, full 3D depth occlusion):
//!
//! 1. **Closed 3D Tapered Volumetric Funnel Shell (`submode = 0`, `cull = true`):**
//!    A smooth, watertight, curved tapered funnel bounding volume (narrow spinning base
//!    tip flaring smoothly into a churning anvil crown, swaying in an S-curve helix and
//!    leaning gracefully into flight velocity). Encodes exact scale-normalized local 3D
//!    coordinates in `wind` (`Float16x4` -> `in.liquid`) and the funnel's axis tilt in
//!    `uv1` (`Float32x2`) so `crystal.wgsl` performs a 16-step jittered 3D raymarch with
//!    seam-free helical turbulent jade-emerald clouds, razor spiral pressure bands, a
//!    luminous mint-white hollow low-pressure eye core, backlit turquoise rim scatter,
//!    and tangential cyclonic optical refraction of `scene_bg`.
//! 2. **3 Intertwining 3D Helical Slipstream Wind Ribbons (`submode = 1`, `cull = false`):**
//!    Tapered translucent mint-cyan aerodynamic airflow ribbons spiraling upward around
//!    the volumetric funnel in sync with its S-curve spine.
//! 3. **Orbiting Wind-Energy Flecks (`submode = 2`, `cull = false`):**
//!    Velocity-stretched glowing emerald-mint air sparks whipping upward in helical orbits
//!    around the tornado.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use r3_data::gf::Image;
use r3_data::level::geometry::Wrap;
use r3_sim::effects::ParticleEffect;

use super::characters::PosedDraw;
use super::level::{LayerData, LevelSceneData, MaterialData, SectorFogOverride, TextureSlot, Vertex};
use super::texture::{AlphaUse, TextureData};
use crate::modern::{ModernLook, VortexTornadoLook};

const VORTEX_WHITE_TEX_PATH: &str = "procedural/vortex_tornado_white.gf";

/// Default volumetric Vortex cyclone shading parameters (`crystal.wgsl` mode 9).
pub const VORTEX_TORNADO_LOOK: VortexTornadoLook = VortexTornadoLook {
    refract_strength: 0.030,
    density: 1.42,
    spin_speed: 1.0,
    glow: 1.12,
};

/// Ratio of bounding funnel height `H` to tornado `scale` (shared with `crystal.wgsl`).
const VORTEX_H_OVER_S: f32 = 2.15;
/// Bottom tip vertical offset in units of `scale` (`z_top = z_bot + VORTEX_H_OVER_S = +1.70`).
const VORTEX_Z_BOT_OVER_S: f32 = -0.45;

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Shared analytically with `crystal.wgsl::vortex_spine`: helical S-curve centerline sway
/// in scale-normalized local XY coordinates.
#[inline]
pub fn vortex_spine(h: f32, t_sync: f32) -> Vec2 {
    let whip = h * (0.48 + 0.52 * h);
    let a1 = h * 4.4 - t_sync * 6.8;
    let a2 = h * 2.5 + t_sync * 3.9 + 1.37;
    Vec2::new(
        (a1.cos() * 0.105 + a2.sin() * 0.048) * whip,
        (a1.sin() * 0.105 + a2.cos() * 0.048) * whip,
    )
}

/// Shared analytically with `crystal.wgsl::vortex_radius`: nominal visible cyclone outer
/// radius in units of `scale` as a function of normalized height `h in [0..1]`.
#[inline]
pub fn vortex_radius(h: f32) -> f32 {
    let hc = h.clamp(0.0, 1.0);
    let flare = hc.powf(1.36);
    let anvil = smoothstep(0.56, 0.90, hc) * 0.28;
    let base_pinch = 0.42 + 0.58 * smoothstep(0.0, 0.12, hc);
    let top_tuck = 1.0 - smoothstep(0.84, 1.0, hc) * 0.22;
    (0.16 + 1.02 * flare + anvil) * base_pinch * top_tuck
}

/// Closed watertight bounding-shell outer radius enclosing `vortex_radius(h)` with generous
/// margin for the volumetric outer mist skirt and cyclonic refraction sheath, smoothly
/// domed to `0` at both poles `h = 0` and `h = 1`.
#[inline]
pub fn vortex_shell_radius(h: f32) -> f32 {
    let hc = h.clamp(0.0, 1.0);
    if hc <= 0.0 || hc >= 1.0 {
        return 0.0;
    }
    // Generous outer margin encloses all noise-displaced wispy wind tendrils (`rn <= 1.34`)
    // and clear-air refraction sheath with ZERO geometric shell clipping!
    let base_r = vortex_radius(hc) * 1.46 + 0.34;
    let cap = if hc < 0.045 {
        let u = 1.0 - hc / 0.045;
        (1.0 - u * u).max(0.0).sqrt()
    } else if hc > 0.93 {
        let u = (hc - 0.93) / 0.07;
        (1.0 - u * u).max(0.0).sqrt()
    } else {
        1.0
    };
    base_r * cap
}

/// Canonical orthonormal right-handed basis `(bx, by, bz)` from funnel axis `bz`
/// (`bz.z > 0.5`), matching `crystal.wgsl::shade_vortex_tornado` identically.
#[inline]
fn funnel_basis(bz_in: Vec3) -> (Vec3, Vec3, Vec3) {
    let bz_xy = Vec2::new(bz_in.x.clamp(-0.55, 0.55), bz_in.y.clamp(-0.55, 0.55));
    let bz_z = (1.0 - bz_xy.length_squared()).max(0.25).sqrt();
    let bz = Vec3::new(bz_xy.x, bz_xy.y, bz_z).normalize();
    let bx = Vec3::new(bz.z, 0.0, -bz.x).normalize();
    let by = bz.cross(bx);
    (bx, by, bz)
}

fn ensure_vortex_white_tex(scene: &mut LevelSceneData) -> usize {
    if let Some(slot) = scene.textures.iter().position(|t| t.path == VORTEX_WHITE_TEX_PATH) {
        return slot;
    }
    let td = TextureData::from_images(vec![Image {
        width: 4,
        height: 4,
        rgba: vec![255u8; 4 * 4 * 4],
    }])
    .expect("vortex tornado white texture");
    let slot = scene.textures.len();
    scene.textures.push(TextureSlot {
        path: VORTEX_WHITE_TEX_PATH.into(),
        source: None,
        data: TextureData { alpha: AlphaUse::None, ..td },
        transparent: false,
        light: false,
    });
    slot
}

/// Registers (or reuses) the synthetic `ModernLook::VortexTornado` material (`cull = true`)
/// shared by both the culled volumetric 3D funnel shell (`force_double_sided = false`) and
/// the double-sided helical slipstream wind ribbons + orbiting sparks (`force_double_sided = true`).
pub fn register_vortex_tornado_material(scene: &mut LevelSceneData) -> usize {
    let tex_slot = ensure_vortex_white_tex(scene);
    if let Some(existing) = scene.materials.iter().position(|m| {
        m.modern == Some(ModernLook::VortexTornado(VORTEX_TORNADO_LOOK))
            && m.cull
            && m.layers.len() == 1
            && m.layers[0].texture == tex_slot
    }) {
        return existing;
    }
    let wrap = Wrap { repeat_u: false, repeat_v: false, mirror_u: false, mirror_v: false };
    let mat_idx = scene.materials.len();
    scene.materials.push(MaterialData {
        layers: vec![LayerData { texture: tex_slot, wrap, scroll: [0.0; 2], sphere_map: false }],
        layer0_op: 2,
        operation: 0,
        additive: false,
        weighted: false,
        cull: true,
        animation: Vec::new(),
        skin_textures: Vec::new(),
        skin_layer1: Vec::new(),
        modern: Some(ModernLook::VortexTornado(VORTEX_TORNADO_LOOK)),
        receives_shadow: false,
        source: None,
        sector_fog: SectorFogOverride::Inherit,
        glitch_wall: false,
    });
    mat_idx
}

/// Emits volumetric 3D Vortex cyclone meshes (closed raymarched funnel shell + 3 intertwining
/// 3D helical slipstream wind ribbons + orbiting velocity-streaked air sparks) for every
/// active `kind == 10022` Vortex tornado projectile in `particles`.
///
/// Zero allocations when no `kind == 10022` tornado is active.
pub fn vortex_tornado_draws(
    particles: &[ParticleEffect],
    elapsed: f32,
    vortex_material: usize,
    eye: Vec3,
    vertices: &mut Vec<Vertex>,
    draws: &mut Vec<PosedDraw>,
) {
    for p in particles {
        if p.kind != 10022 {
            continue;
        }
        // Match Classic 2003 unfurl & smooth dissolution timing so gameplay feedback aligns 1:1.
        let grow = (p.total_age / 0.11).clamp(0.25, 1.0);
        let fade_t = ((p.age - 0.035).max(0.0) / (p.lifetime - 0.035).max(0.02)).clamp(0.0, 1.0);
        let alive = 1.0 - fade_t;
        let scale = p.size * grow * (0.35 + 0.65 * alive);
        let intensity = (p.color[3] * alive).clamp(0.0, 1.0);
        if alive <= 0.02 || scale <= 0.05 || intensity <= 0.01 {
            continue;
        }

        // Deterministic per-tornado phase seed (handles multiple simultaneous Vortex projectiles).
        let hash = (p.handle as u32).wrapping_mul(2_654_435_761);
        let seed = ((hash & 0xffff) as f32) * (1.0 / 65535.0);
        let t_sync = elapsed + seed * 17.31;

        // Graceful aerodynamic lean into flight velocity + lively continuous cyclone precession.
        let prec_ang = t_sync * 4.6 + seed * TAU;
        let mut tilt_xy = Vec2::new(prec_ang.cos(), prec_ang.sin()) * 0.058;
        let horiz_v = Vec2::new(p.velocity.x, p.velocity.y);
        let speed = horiz_v.length();
        if speed > 0.05 {
            let lean = (speed * 0.014).clamp(0.0, 0.20);
            tilt_xy += (horiz_v / speed) * lean;
        }
        let tilt_len = tilt_xy.length();
        if tilt_len > 0.24 {
            tilt_xy *= 0.24 / tilt_len;
        }
        let raw_bz = Vec3::new(tilt_xy.x, tilt_xy.y, (1.0 - tilt_xy.length_squared()).max(0.5).sqrt());
        let (bx, by, bz) = funnel_basis(raw_bz);
        let bz_uv1 = [bz.x, bz.y];

        // Funnel base origin (local h = 0) and world-space center for back-to-front sorting.
        let base_origin = p.position + bz * (VORTEX_Z_BOT_OVER_S * scale);
        let funnel_center = base_origin + bz * (0.52 * VORTEX_H_OVER_S * scale);

        // =====================================================================
        // 1. Closed 3D Tapered Volumetric Funnel Shell (`submode = 0`, `cull = true`)
        // =====================================================================
        const RAD_SEGS: usize = 18;
        const H_SEGS: usize = 12;
        const COLS: usize = RAD_SEGS + 1;
        // Non-uniform height rings pack extra smoothness around the bottom tip & flaring bell cap.
        const H_RINGS: [f32; H_SEGS + 1] = [
            0.00, 0.03, 0.08, 0.16, 0.27, 0.39, 0.52, 0.65, 0.77, 0.87, 0.93, 0.97, 1.00,
        ];

        let mut grid_pos = Vec::with_capacity((H_SEGS + 1) * COLS);
        let mut grid_local = Vec::with_capacity((H_SEGS + 1) * COLS);
        let mut grid_nrm = Vec::with_capacity((H_SEGS + 1) * COLS);

        for (ai, &h) in H_RINGS.iter().enumerate() {
            let r = vortex_shell_radius(h);
            let c_xy = vortex_spine(h, t_sync);
            let eps = 0.005;
            let h_lo = (h - eps).max(0.0);
            let h_hi = (h + eps).min(1.0);
            let dh = (h_hi - h_lo).max(1e-5);
            let dr_dz = (vortex_shell_radius(h_hi) - vortex_shell_radius(h_lo)) / (dh * VORTEX_H_OVER_S);
            let dc_dz = (vortex_spine(h_hi, t_sync) - vortex_spine(h_lo, t_sync)) / (dh * VORTEX_H_OVER_S);

            for ri in 0..=RAD_SEGS {
                let u = ri as f32 / RAD_SEGS as f32;
                let theta = u * TAU;
                let (st, ct) = theta.sin_cos();
                let lx = c_xy.x + r * ct;
                let ly = c_xy.y + r * st;
                let lz = h * VORTEX_H_OVER_S;
                let world_p = base_origin + bx * (lx * scale) + by * (ly * scale) + bz * (lz * scale);

                let n_local = if ai == 0 {
                    Vec3::NEG_Z
                } else if ai == H_SEGS {
                    Vec3::Z
                } else {
                    // Exact surface normal `T_theta x T_z` for the swaying tapered funnel shell!
                    let t_theta = Vec3::new(-st, ct, 0.0);
                    let t_z = Vec3::new(dc_dz.x + dr_dz * ct, dc_dz.y + dr_dz * st, 1.0);
                    t_theta.cross(t_z).normalize_or(Vec3::new(ct, st, 0.0))
                };
                let n_world = (bx * n_local.x + by * n_local.y + bz * n_local.z).normalize_or(Vec3::Z);

                grid_pos.push(world_p);
                grid_local.push([lx, ly, h, scale]);
                grid_nrm.push(n_world);
            }
        }

        let funnel_start = vertices.len() as u32;
        let mut flo = Vec3::splat(f32::INFINITY);
        let mut fhi = Vec3::splat(f32::NEG_INFINITY);
        let funnel_col = [0.22, 0.96, 0.58, 1.0];
        let uv0_funnel = [t_sync, intensity];

        let mut push_funnel_vert = |idx: usize| {
            let wp = grid_pos[idx];
            flo = flo.min(wp);
            fhi = fhi.max(wp);
            vertices.push(Vertex {
                position: wp.to_array(),
                color: funnel_col,
                uv0: uv0_funnel,
                uv1: bz_uv1,
                weights: [1.0; 2],
                wind: grid_local[idx],
                normal: grid_nrm[idx].to_array(),
            });
        };

        for ai in 0..H_SEGS {
            let row0 = ai * COLS;
            let row1 = (ai + 1) * COLS;
            for ri in 0..RAD_SEGS {
                let i00 = row0 + ri;
                let i01 = row0 + ri + 1;
                let i10 = row1 + ri;
                let i11 = row1 + ri + 1;
                // Outward CCW winding (`T_theta x T_h` points outward); skip degenerate pole tris cleanly.
                if ai > 0 {
                    push_funnel_vert(i00);
                    push_funnel_vert(i01);
                    push_funnel_vert(i11);
                }
                if ai + 1 < H_SEGS {
                    push_funnel_vert(i00);
                    push_funnel_vert(i11);
                    push_funnel_vert(i10);
                }
            }
        }

        let funnel_end = vertices.len() as u32;
        if funnel_end > funnel_start {
            draws.push(PosedDraw {
                material: vortex_material,
                vertices: funnel_start..funnel_end,
                center: funnel_center,
                lo: flo,
                hi: fhi,
                force_double_sided: false,
                rt_index: None,
            });
        }

        // =====================================================================
        // 2. 3 Intertwining 3D Helical Slipstream Wind Ribbons (`submode = 1`)
        //  + 3. 10 Orbiting Glowing Wind-Energy Flecks (`submode = 2`)
        // Batched into one double-sided draw biased slightly toward `eye` so
        // back-to-front sorting always renders them cleanly OVER their funnel.
        // =====================================================================
        let fx_start = vertices.len() as u32;
        let mut rlo = Vec3::splat(f32::INFINITY);
        let mut rhi = Vec3::splat(f32::NEG_INFINITY);

        const RIBBON_COUNT: usize = 3;
        const RIBBON_SEGS: usize = 80;
        let ribbon_col = [0.36, 1.0, 0.56, 1.0];

        for rk in 0..RIBBON_COUNT {
            let phase_frac = rk as f32 / RIBBON_COUNT as f32;
            let theta_offset = phase_frac * TAU + seed * TAU;
            let turns = 2.65 + 0.22 * rk as f32;
            let spin_rate = 11.0 + 1.4 * rk as f32;
            let h_min = 0.06 + 0.03 * rk as f32;
            let h_max = 0.86 - 0.02 * rk as f32;
            let max_half_w = (0.064 + 0.014 * (rk % 2) as f32) * scale;

            let mut left_pts = Vec::with_capacity(RIBBON_SEGS + 1);
            let mut right_pts = Vec::with_capacity(RIBBON_SEGS + 1);
            let mut rib_nrms = Vec::with_capacity(RIBBON_SEGS + 1);
            let mut rib_hs = Vec::with_capacity(RIBBON_SEGS + 1);

            for si in 0..=RIBBON_SEGS {
                let u = si as f32 / RIBBON_SEGS as f32;
                let h = h_min + (h_max - h_min) * u;
                let c_xy = vortex_spine(h, t_sync);
                let r_rib = vortex_radius(h) * (0.98 + 0.16 * (u * PI * 2.0 + rk as f32 * 1.1).sin()) + 0.09;
                let theta = theta_offset + u * turns * TAU - t_sync * spin_rate;
                let (st, ct) = theta.sin_cos();

                let lx = c_xy.x + r_rib * ct;
                let ly = c_xy.y + r_rib * st;
                let lz = h * VORTEX_H_OVER_S;
                let center_p = base_origin + bx * (lx * scale) + by * (ly * scale) + bz * (lz * scale);

                let rad_w = (bx * ct + by * st).normalize_or(bx);
                // Smooth outward-angled ribbon width vector (tapers cleanly to 0 at both endpoints!)
                let width_dir = (bz * 0.90 + rad_w * 0.43).normalize_or(bz);
                let half_w = max_half_w * (u * PI).sin().max(0.0).powf(0.85);
                let nrm_w = (rad_w * 0.90 - bz * 0.43).normalize_or(rad_w);

                let p_lo = center_p - width_dir * half_w;
                let p_hi = center_p + width_dir * half_w;
                rlo = rlo.min(p_lo).min(p_hi);
                rhi = rhi.max(p_lo).max(p_hi);

                left_pts.push(p_lo);
                right_pts.push(p_hi);
                rib_nrms.push(nrm_w);
                rib_hs.push(h);
            }

            let uv1_rib = [phase_frac, 0.0];
            for si in 0..RIBBON_SEGS {
                let u0 = si as f32 / RIBBON_SEGS as f32;
                let u1 = (si + 1) as f32 / RIBBON_SEGS as f32;
                let mk = |pt: Vec3, n: Vec3, u: f32, v: f32, h: f32| Vertex {
                    position: pt.to_array(),
                    color: ribbon_col,
                    uv0: [t_sync, intensity],
                    uv1: uv1_rib,
                    weights: [1.0; 2],
                    wind: [u, v, h, -1.0],
                    normal: n.to_array(),
                };
                let v00 = mk(left_pts[si], rib_nrms[si], u0, 0.0, rib_hs[si]);
                let v01 = mk(right_pts[si], rib_nrms[si], u0, 1.0, rib_hs[si]);
                let v10 = mk(left_pts[si + 1], rib_nrms[si + 1], u1, 0.0, rib_hs[si + 1]);
                let v11 = mk(right_pts[si + 1], rib_nrms[si + 1], u1, 1.0, rib_hs[si + 1]);
                vertices.extend([v00, v10, v11, v00, v11, v01]);
            }
        }

        // Orbiting glowing velocity-streaked wind sparks / energy flecks (`submode = 2`)
        const FLECK_COUNT: usize = 14;
        let fleck_col = [0.52, 1.0, 0.64, 1.0];
        for fi in 0..FLECK_COUNT {
            let f_seed = (fi as f32 * 0.618_034 + seed * 1.73).rem_euclid(1.0);
            let rise_speed = 0.85 + 0.55 * (fi as f32 * 0.37 + seed).rem_euclid(1.0);
            let cycle = (t_sync * rise_speed + f_seed).rem_euclid(1.0);
            let h = 0.06 + 0.80 * cycle;
            let env = smoothstep(0.0, 0.14, cycle) * smoothstep(1.0, 0.78, cycle);
            if env <= 0.02 {
                continue;
            }

            let c_xy = vortex_spine(h, t_sync);
            let r_orbit = vortex_radius(h) * (1.02 + 0.38 * f_seed) + 0.11;
            let spin_w = 13.0 + 4.5 * f_seed;
            let theta = f_seed * TAU + cycle * 9.0 - t_sync * spin_w;
            let (st, ct) = theta.sin_cos();

            let lx = c_xy.x + r_orbit * ct;
            let ly = c_xy.y + r_orbit * st;
            let lz = h * VORTEX_H_OVER_S;
            let pos_w = base_origin + bx * (lx * scale) + by * (ly * scale) + bz * (lz * scale);

            // Elongate spark cleanly along its instantaneous 3D helical swirl velocity vector!
            let tang_w = (bx * (-st) + by * ct + bz * 0.34).normalize_or(bx);
            let to_eye = (eye - pos_w).normalize_or(Vec3::Y);
            let side_w = tang_w.cross(to_eye).normalize_or(bz);
            let len_half = (0.075 + 0.042 * f_seed) * scale * (0.7 + 0.3 * env);
            let wid_half = (0.019 + 0.009 * f_seed) * scale;
            let n_w = to_eye.to_array();
            let fleck_alpha = (intensity * env).clamp(0.0, 1.0);

            let p00 = pos_w - tang_w * len_half - side_w * wid_half;
            let p10 = pos_w + tang_w * len_half - side_w * wid_half;
            let p11 = pos_w + tang_w * len_half + side_w * wid_half;
            let p01 = pos_w - tang_w * len_half + side_w * wid_half;
            rlo = rlo.min(p00).min(p10).min(p11).min(p01);
            rhi = rhi.max(p00).max(p10).max(p11).max(p01);

            let mk = |pt: Vec3, qu: f32, qv: f32| Vertex {
                position: pt.to_array(),
                color: fleck_col,
                uv0: [t_sync, fleck_alpha],
                uv1: [f_seed, 0.0],
                weights: [1.0; 2],
                wind: [qu, qv, h, -2.0],
                normal: n_w,
            };
            let v00 = mk(p00, -1.0, -1.0);
            let v10 = mk(p10, 1.0, -1.0);
            let v11 = mk(p11, 1.0, 1.0);
            let v01 = mk(p01, -1.0, 1.0);
            vertices.extend([v00, v10, v11, v00, v11, v01]);
        }

        let fx_end = vertices.len() as u32;
        if fx_end > fx_start {
            // Bias center slightly toward `eye` so back-to-front sorting always draws the
            // ribbons & orbiting sparks strictly AFTER the refractive volumetric funnel.
            let to_eye = eye - funnel_center;
            let dist_eye = to_eye.length();
            let bias = if dist_eye > 1e-4 {
                (to_eye / dist_eye) * (dist_eye * 0.02).min(0.15)
            } else {
                Vec3::ZERO
            };
            draws.push(PosedDraw {
                material: vortex_material,
                vertices: fx_start..fx_end,
                center: funnel_center + bias,
                lo: rlo,
                hi: rhi,
                force_double_sided: true,
                rt_index: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::level::GpuVertex;

    fn sample_vortex_particle(handle: i32, pos: Vec3, vel: Vec3, age: f32, total_age: f32) -> ParticleEffect {
        ParticleEffect {
            handle,
            kind: 10022,
            position: pos,
            velocity: vel,
            material: None,
            size: 1.28,
            color: [0.42, 1.0, 0.56, 0.92],
            age,
            total_age,
            lifetime: 0.14,
            persistent: false,
        }
    }

    #[test]
    fn shell_radius_strictly_encloses_visible_cloud_funnel_and_caps_cleanly() {
        assert_eq!(vortex_shell_radius(0.0), 0.0, "bottom pole must close cleanly");
        assert_eq!(vortex_shell_radius(1.0), 0.0, "top pole must close cleanly");
        // Across the active density range `h in [0.03..0.95]`, the bounding shell must strictly
        // exceed `1.12 * vortex_radius(h)` so non-zero cloud density never clips the shell wall.
        for i in 3..=95 {
            let h = i as f32 / 100.0;
            let r_vis = vortex_radius(h);
            let r_shell = vortex_shell_radius(h);
            assert!(
                r_shell > r_vis * 1.12,
                "bounding shell at h={h:.2} ({r_shell:.3}) must enclose 1.12 * cloud radius ({:.3})",
                r_vis * 1.12
            );
        }
        assert!(vortex_radius(0.88) > vortex_radius(0.15) * 4.0, "funnel must flare dramatically from base tip to crown");
    }

    #[test]
    fn vortex_draws_emit_outward_funnel_ribbons_and_flecks_with_gpu_safe_attributes() {
        let particles = vec![
            // Non-vortex particle must be ignored completely
            ParticleEffect { kind: 10010, ..sample_vortex_particle(1, Vec3::ZERO, Vec3::ZERO, 0.01, 0.2) },
            // Active flying Vortex tornado leaning into +X flight velocity
            sample_vortex_particle(7, Vec3::new(3.0, -2.0, 1.5), Vec3::new(14.0, 0.0, 0.0), 0.01, 0.35),
        ];
        let eye = Vec3::new(3.0, -10.0, 3.0);
        let mut verts = Vec::new();
        let mut draws = Vec::new();
        vortex_tornado_draws(&particles, 1.25, 42, eye, &mut verts, &mut draws);

        assert_eq!(draws.len(), 2, "one active Vortex tornado must emit 2 draws (culled funnel + double-sided ribbons/flecks)");
        let funnel = &draws[0];
        let ribbons = &draws[1];
        assert_eq!(funnel.material, 42);
        assert_eq!(ribbons.material, 42);
        assert!(!funnel.force_double_sided, "volumetric funnel shell must use back-face culling (1 raymarch per pixel)");
        assert!(ribbons.force_double_sided, "helical ribbons & flecks must be double-sided");
        assert!(
            ribbons.center.distance_squared(eye) < funnel.center.distance_squared(eye),
            "ribbons draw must sort closer to eye than funnel so ribbons composite cleanly over the funnel"
        );

        // Verify funnel leans gently into +X flight velocity (`bz.x > 0` in `uv1.x`).
        let f_verts = &verts[funnel.vertices.start as usize..funnel.vertices.end as usize];
        assert!(f_verts.len() >= 300 && f_verts.len() % 3 == 0);
        assert!(f_verts[0].uv1[0] > 0.08, "tornado axis must lean into +X flight velocity (bz.x={})", f_verts[0].uv1[0]);

        // Verify EVERY triangle of the closed volumetric funnel winds strictly outward (CCW)!
        for tri in f_verts.chunks_exact(3) {
            let a = Vec3::from(tri[0].position);
            let b = Vec3::from(tri[1].position);
            let c = Vec3::from(tri[2].position);
            let geo_n = (b - a).cross(c - a);
            assert!(geo_n.length_squared() > 1e-10, "degenerate funnel triangle detected");
            let avg_n = (Vec3::from(tri[0].normal) + Vec3::from(tri[1].normal) + Vec3::from(tri[2].normal)) / 3.0;
            assert!(
                geo_n.dot(avg_n) > 0.0,
                "funnel triangle winding must align with outward smooth normal (dot={})",
                geo_n.dot(avg_n)
            );
        }

        // Verify ribbons (`wind[3] == -1.0`) and orbiting flecks (`wind[3] == -2.0`) both present.
        let r_verts = &verts[ribbons.vertices.start as usize..ribbons.vertices.end as usize];
        let rib_count = r_verts.iter().filter(|v| v.wind[3] < -0.5 && v.wind[3] > -1.5).count();
        let fleck_count = r_verts.iter().filter(|v| v.wind[3] < -1.5).count();
        assert!(rib_count >= 3 * 24 * 6, "must emit 3 helical wind ribbons (got {rib_count} verts)");
        assert!(fleck_count >= 6 * 6, "must emit orbiting wind-energy flecks (got {fleck_count} verts)");

        // Verify EVERY vertex survives `GpuVertex` packing (`Float16x4`, `Snorm16x4`) cleanly with `[0..1]` color!
        for v in &verts {
            assert!(Vec3::from(v.position).is_finite());
            for &c in &v.color {
                assert!((0.0..=1.0).contains(&c) && c.is_finite(), "color component out of [0..1]: {c}");
            }
            for &w in &v.wind {
                assert!(w.is_finite() && w.abs() < 64.0, "wind component unsafe for f16: {w}");
            }
            let n = Vec3::from(v.normal);
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "normal must be finite unit vec: {n:?}");
            let gv = GpuVertex::from_vertex(v);
            assert!(gv.position.iter().all(|x| x.is_finite()));
            let rt = gv.to_vertex();
            for k in 0..4 {
                assert!(
                    (rt.wind[k] - v.wind[k]).abs() < 0.015,
                    "wind[{k}] failed f16 round-trip: {} -> {}",
                    v.wind[k],
                    rt.wind[k]
                );
                assert!(
                    (rt.color[k] - v.color[k]).abs() < 0.01,
                    "color[{k}] failed f16 round-trip: {} -> {}",
                    v.color[k],
                    rt.color[k]
                );
            }
            for k in 0..3 {
                assert!(
                    (rt.normal[k] - v.normal[k]).abs() < 0.002,
                    "normal[{k}] failed snorm16 round-trip: {} -> {}",
                    v.normal[k],
                    rt.normal[k]
                );
            }
        }
    }

    #[test]
    fn expired_or_non_vortex_particles_emit_zero_draws() {
        let particles = vec![
            sample_vortex_particle(1, Vec3::ZERO, Vec3::ZERO, 0.139, 0.40), // faded out (`alive <= 0.02`)
            ParticleEffect { kind: 10026, ..sample_vortex_particle(2, Vec3::ZERO, Vec3::ZERO, 0.0, 0.2) },
        ];
        let mut verts = Vec::new();
        let mut draws = Vec::new();
        vortex_tornado_draws(&particles, 0.5, 12, Vec3::new(0.0, -5.0, 2.0), &mut verts, &mut draws);
        assert!(verts.is_empty() && draws.is_empty(), "expired or non-10022 particles must emit nothing");
    }

    /// Live Vulkan visual verification of the volumetric 3D Vortex Cyclone (`crystal.wgsl` Mode 9)
    /// flying across Clearleaf Forest (`wood_10`). Gated on `VORTEX_PREVIEW_DIR`.
    #[test]
    fn gpu_render_vortex_tornado_in_wood10() {
        let Some(out_dir) = std::env::var_os("VORTEX_PREVIEW_DIR").map(std::path::PathBuf::from) else {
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
            label: Some("vortex_verify"),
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
            label: Some("vortex_target"),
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

        let level = r3_data::level::Level::load(&dir, "wood_10").expect("wood_10");
        let geo = r3_data::level::geometry::StaticGeometry::read(&level).expect("geo");
        let chars = r3_data::level::character::Characters::read(&level).expect("chars");
        let ai = std::sync::Arc::new(r3_data::level::ai::Ai::read(&level).expect("ai"));
        let mut data = super::super::level::LevelSceneData::build(&level, &geo, &modern, &mut lookup);
        data.characters = super::super::characters::CharacterSceneData::build(&level, chars.clone(), &mut data, &modern, &mut lookup);
        let mut w = r3_sim::World::new(&level, ai, &chars);
        let (ray_pos, ray_fwd) = w.main_actor.map_or((Vec3::ZERO, Vec3::Y), |a| {
            let act = &w.actors[a];
            let mut f = act.sighting();
            f.z = 0.0;
            (act.position(), f.normalize_or(Vec3::Y))
        });
        // Place the flying Vortex cyclone in the open sunlit grassy clearing past the waterfall
        // in Clearleaf Forest (`wood_10`) so zero waterfall/cliff geometry sits between camera & VFX!
        let ray_right = ray_fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let tornado_pos = ray_pos + ray_fwd * 10.5 + ray_right * 3.0 + Vec3::Z * 0.2;
        w.effects.elapsed = 1.4;
        w.effects.particles.push(ParticleEffect {
            handle: 42,
            kind: 10022,
            position: tornado_pos,
            velocity: ray_fwd * 9.5,
            material: None,
            size: 1.35,
            age: 0.02,
            total_age: 0.45,
            lifetime: 0.14,
            color: [0.35, 1.0, 0.56, 0.95],
            persistent: false,
        });
        data.world = Some(w);
        let mut scene = super::super::level::LevelScene::upload(&device, &queue, &mut renderer, data);
        scene.set_modern(&device, &queue, &mut renderer, true);

        let mut render = |name: &str, eye: Vec3, target: Vec3, is_modern: bool| {
            scene.set_modern(&device, &queue, &mut renderer, is_modern);
            renderer.cancel_era_transition();
            let dir_v = (target - eye).normalize();
            let cam = super::super::FlyCamera::new(eye, dir_v.y.atan2(dir_v.x), dir_v.z.clamp(-0.99, 0.99).asin());
            scene.update_characters(&device, &queue, 0.0, &cam, false);
            let mut u = super::super::CameraUniform {
                view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
                eye: [cam.position.x, cam.position.y, cam.position.z, 1.0],
                time: [1.4, if is_modern { 1.0 } else { 0.0 }, 0.0, 0.0],
                fog_color: [0.0; 4],
                fog: [0.0; 4],
                background: [0.18, 0.34, 0.56, 1.0],
                clip: [0.0; 4],
                wind: super::super::wind::WindUniform::CALM,
                water_boxes: [[0.0; 4]; 4],
                water_zs: [-1.0e9; 4],
                water_mask_rect: [0.0; 4],
            };
            u.set_fog(scene.fog_at(cam.position));
            let wi = super::super::water::WaterInput { focus: cam.position.truncate(), dt: 1.0 / 60.0, drops: Vec::new() };
            let mut enc = device.create_command_encoder(&Default::default());
            let pre = renderer.draw(&device, &queue, &mut enc, &view, size, &mut scene, &u, &wi, super::super::post::PostOverrides::default());
            queue.submit(pre.into_iter().chain([enc.finish()]));
            let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
            crate::capture::save_png(&device, &queue, &tex, &out_dir.join(format!("{name}.png"))).expect("save vortex png");
        };

        let center = tornado_pos + Vec3::Z * 1.15;
        // Unobstructed open-clearing views (side silhouette, elevated 3/4 eye-view, Classic 2003)
        render("vortex_modern_side", tornado_pos - ray_fwd * 4.8 + ray_right * 1.8 + Vec3::Z * 1.6, center, true);
        render("vortex_modern_closeup", tornado_pos - ray_fwd * 3.1 - ray_right * 1.5 + Vec3::Z * 2.5, center, true);
        render("vortex_classic_side", tornado_pos - ray_fwd * 4.8 + ray_right * 1.8 + Vec3::Z * 1.6, center, false);
    }
}
