//! Authentic 2003 *Rayman 3: Hoodlum Havoc* in-game HUD, decoded directly
//! from the player's installed `tex32_*.cnt` archives (`sfx/ago_lifebar.gf`,
//! `sfx/ago_score2.gf`, `sfx/score.gf`, `sfx/medaillon_sm.gf`).
//!
//! Layout follows Ubisoft's original 2003 PC/console HUD:
//! - **Top-Left:** Wooden/steel mechanical rolling-drum Score odometer +
//!   purple/gold `COMBO` mechanical counter & glowing combo timer bar.
//! - **Bottom-Right (upper):** Rayman's extending yellow lifebar with wooden
//!   end-post, silver rails, Rayman's eyes portrait medallion, concentric
//!   rainbow Laser-Washing Powder superpower timer wheel, and glowing `x2`
//!   multiplier badge.
//! - **Bottom-Right (lower):** Boss red lifebar with matching villain icon and
//!   bold Rayman display nameplate.
//! - **World-Space Score Popups:** Authentic `sfx/score.gf` sprites (`+10`,
//!   `+10 x2`, `+30`, `+30 x2`, `+100`, `+100 x2`, `+250`, `+250 x2`, `+1500`,
//!   `+1500 x2`, `-1`).
//! - **Top-Right:** Compact classic blue/gold Teensie medallion (`medaillon_sm.gf`)
//!   with freed cage count.
//! - **First-Person Zoom & Bonus Gauge:** Classic wooden `- [L1] [R1] +` zoom
//!   bracket and silver-rail bonus gauge from `ago_lifebar.gf`.

use std::sync::Arc;

use egui::epaint::{Mesh, Vertex as EguiVertex};
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use glam::Mat4;
use r3_data::cnt::CntArchive;
use r3_sim::{CineComboHud, HudSnapshot};

use crate::assets::Assets;
use crate::ui::theme::{display, semibold};

/// Uploaded `egui` textures for the authentic 2003 Rayman 3 in-game HUD.
pub struct ClassicHudTextures {
    pub lifebar: egui::TextureHandle,
    pub score_panel: egui::TextureHandle,
    pub score_popups: egui::TextureHandle,
    pub cage_medallion: Option<egui::TextureHandle>,
    /// Whether these textures were decoded with `original = true` (bypassing `rework/`).
    pub original_mode: bool,
}

impl ClassicHudTextures {
    /// Decodes the classic 2003 HUD sprite sheets from the installed `tex32_*.cnt`
    /// archives and uploads them to `egui`. Returns `None` if core sheets are missing.
    pub fn load(
        ctx: &egui::Context,
        archives: &[(String, Arc<CntArchive>)],
        assets: &Assets,
        original_mode: bool,
    ) -> Option<Self> {
        let load_one = |tex_path: &str, tag: &str| -> Option<egui::TextureHandle> {
            for (arc_name, arc) in archives {
                if let Some(idx) = arc.entries().iter().position(|e| e.path.eq_ignore_ascii_case(tex_path)) {
                    if let Ok(resolved) = assets.texture(arc_name, arc, idx, original_mode) {
                        if let Some(mip0) = resolved.mips.first() {
                            if mip0.width > 0 && mip0.height > 0 {
                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                    [mip0.width as usize, mip0.height as usize],
                                    &mip0.rgba,
                                );
                                return Some(ctx.load_texture(
                                    format!("classic_hud_{tag}_{}", if original_mode { "orig" } else { "rework" }),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                ));
                            }
                        }
                    }
                }
            }
            None
        };

        let lifebar = load_one("sfx/ago_lifebar.gf", "lifebar")?;
        let score_panel = load_one("sfx/ago_score2.gf", "score2")?;
        let score_popups = load_one("sfx/score.gf", "scorepop")?;
        let cage_medallion = load_one("sfx/medaillon_sm.gf", "medaillon_sm");

        Some(Self {
            lifebar,
            score_panel,
            score_popups,
            cage_medallion,
            original_mode,
        })
    }

    /// Lazily loads (or reloads when `original_mode` changes) the classic HUD textures.
    pub fn ensure(
        slot: &mut Option<Self>,
        ctx: &egui::Context,
        archives: &[(String, Arc<CntArchive>)],
        assets: &Assets,
        original_mode: bool,
    ) {
        let needs_load = match slot {
            Some(t) => t.original_mode != original_mode,
            None => true,
        };
        if needs_load {
            *slot = Self::load(ctx, archives, assets, original_mode);
        }
    }
}

/// Per-frame animation state for the classic 2003 HUD (rolling odometer drums,
/// combo gold flash, damage/extend pulse, and rotating pause gears).
#[derive(Debug, Clone)]
pub struct ClassicHudAnim {
    pub displayed_score: f64,
    pub displayed_combo: f64,
    pub last_score: i32,
    pub last_combo: i32,
    pub combo_gold_flash: f32,
    pub elapsed: f32,
    initialized: bool,
}

impl Default for ClassicHudAnim {
    fn default() -> Self {
        Self {
            displayed_score: 0.0,
            displayed_combo: 0.0,
            last_score: 0,
            last_combo: 0,
            combo_gold_flash: 0.0,
            elapsed: 0.0,
            initialized: false,
        }
    }
}

impl ClassicHudAnim {
    /// Advances rolling odometer drums and flash timers smoothly toward the live HUD state.
    pub fn step(&mut self, hud: &HudSnapshot, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.elapsed += dt;
        let target_score = hud.score_total.max(0);
        let target_combo = hud.combo_points.max(0);

        if !self.initialized {
            self.displayed_score = target_score as f64;
            self.displayed_combo = target_combo as f64;
            self.last_score = target_score;
            self.last_combo = target_combo;
            self.initialized = true;
            return;
        }

        if target_combo > self.last_combo || (target_score > self.last_score && hud.combo_active) {
            self.combo_gold_flash = 1.0;
        }
        self.last_score = target_score;
        self.last_combo = target_combo;

        // Smooth mechanical drum roll: quick enough to feel snappy, slow enough
        // to visibly spin digits through intermediate values.
        let roll_toward = |cur: &mut f64, target: f64| {
            let diff = target - *cur;
            if diff.abs() < 0.02 {
                *cur = target;
            } else {
                let speed = (diff.abs() * 9.5).max(18.0);
                let step = speed * dt as f64;
                if diff.abs() <= step {
                    *cur = target;
                } else {
                    *cur += diff.signum() * step;
                }
            }
        };

        roll_toward(&mut self.displayed_score, target_score as f64);
        if hud.combo_active || target_combo > 0 {
            roll_toward(&mut self.displayed_combo, target_combo as f64);
        } else {
            self.displayed_combo = 0.0;
        }

        self.combo_gold_flash = (self.combo_gold_flash - dt * 2.2).max(0.0);
    }
}

/// Exact ink-center Y coordinates (in 256px texels) of digits `0..=9` in
/// `sfx/ago_score2.gf`'s right-hand vertical drum strip (`x = 229..256`).
const DIGIT_CENTERS_Y: [f32; 10] = [
    226.5, // 0
    202.5, // 1
    178.5, // 2
    154.5, // 3
    129.0, // 4
    106.5, // 5
    82.5,  // 6
    60.0,  // 7
    34.5,  // 8
    11.0,  // 9
];

/// Draws a sub-rectangle of a 256×256 (or arbitrary `tex_size`) sprite sheet.
fn blit_subrect(
    painter: &egui::Painter,
    tex: &egui::TextureHandle,
    tex_size: [f32; 2],
    src_px: [f32; 4],
    dst: Rect,
    tint: Color32,
    flip_x: bool,
) {
    if dst.width() <= 0.25 || dst.height() <= 0.25 || tint.a() == 0 {
        return;
    }
    let u0 = src_px[0] / tex_size[0];
    let v0 = src_px[1] / tex_size[1];
    let u1 = src_px[2] / tex_size[0];
    let v1 = src_px[3] / tex_size[1];
    let (ul, ur) = if flip_x { (u1, u0) } else { (u0, u1) };
    let mut mesh = Mesh::with_texture(tex.id());
    mesh.vertices.push(EguiVertex { pos: dst.left_top(), uv: Pos2::new(ul, v0), color: tint });
    mesh.vertices.push(EguiVertex { pos: dst.right_top(), uv: Pos2::new(ur, v0), color: tint });
    mesh.vertices.push(EguiVertex { pos: dst.right_bottom(), uv: Pos2::new(ur, v1), color: tint });
    mesh.vertices.push(EguiVertex { pos: dst.left_bottom(), uv: Pos2::new(ul, v1), color: tint });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Draws one mechanical rolling odometer digit (`val` in `0.0..10.0`, wrapping `9 -> 0`)
/// cropped from `sfx/ago_score2.gf`'s vertical digit strip behind a glass drum window.
fn draw_rolling_digit(
    painter: &egui::Painter,
    score_tex: &egui::TextureHandle,
    win: Rect,
    digit_val: f32,
    tint: Color32,
) {
    let v = digit_val.rem_euclid(10.0);
    let lo = (v.floor() as usize).min(9);
    let frac = v - v.floor();
    let half_h = 13.0f32;
    let x0 = 230.0f32;
    let x1 = 255.0f32;

    if lo < 9 {
        let cy = DIGIT_CENTERS_Y[lo] + (DIGIT_CENTERS_Y[lo + 1] - DIGIT_CENTERS_Y[lo]) * frac;
        let y0 = (cy - half_h).clamp(0.0, 255.0);
        let y1 = (cy + half_h).clamp(y0 + 1.0, 256.0);
        blit_subrect(painter, score_tex, [256.0, 256.0], [x0, y0, x1, y1], win, tint, false);
    } else {
        // Smooth wrap from `9` (top of strip) back around to `0` (bottom of strip):
        // split window vertically so `9` exits downward while `0` enters from the top.
        let split_y = win.min.y + win.height() * frac;
        if frac < 0.995 {
            let bot_rect = Rect::from_min_max(Pos2::new(win.min.x, split_y), win.max);
            let cy9 = DIGIT_CENTERS_Y[9];
            let sy0 = (cy9 - half_h).max(0.0);
            let sy1 = (sy0 + (2.0 * half_h) * (1.0 - frac)).min(256.0);
            blit_subrect(painter, score_tex, [256.0, 256.0], [x0, sy0, x1, sy1], bot_rect, tint, false);
        }
        if frac > 0.005 {
            let top_rect = Rect::from_min_max(win.min, Pos2::new(win.max.x, split_y));
            let cy0 = DIGIT_CENTERS_Y[0];
            let sy1 = (cy0 + half_h).min(256.0);
            let sy0 = (sy1 - (2.0 * half_h) * frac).max(0.0);
            blit_subrect(painter, score_tex, [256.0, 256.0], [x0, sy0, x1, sy1], top_rect, tint, false);
        }
    }
}

/// Computes each drum's continuous digit value (`0.0..10.0`) so carries roll
/// the higher drum smoothly only during the final 10% of the lower drum's `9 -> 0` roll.
pub(crate) fn odometer_drum_digits(value: f64, count: usize) -> Vec<f32> {
    let clamped = value.max(0.0);
    let whole = clamped.floor() as u64;
    let frac = (clamped - clamped.floor()) as f32;
    let mut digits = vec![0.0f32; count];
    let mut carry_frac = frac;
    let mut pow = 1u64;
    for i in (0..count).rev() {
        let d = ((whole / pow) % 10) as u32;
        digits[i] = d as f32 + carry_frac;
        carry_frac = if d == 9 && carry_frac > 0.0 { carry_frac } else { 0.0 };
        pow = pow.saturating_mul(10);
    }
    digits
}

/// Maps a `LaunchAGO(10027)` score popup value to its exact `(src_px)` crop
/// in `sfx/score.gf` (6 rows × 2 cols, stored horizontally mirrored in UV space).
pub(crate) fn score_gf_rect(points: i32) -> Option<[f32; 4]> {
    match points {
        -1 => Some([180.0, 4.0, 224.0, 39.0]),
        -2 => Some([28.0, 4.0, 106.0, 39.0]),
        10 => Some([172.0, 46.0, 236.0, 82.0]),
        20 => Some([26.0, 46.0, 118.0, 82.0]),
        30 => Some([170.0, 88.0, 240.0, 124.0]),
        60 => Some([24.0, 88.0, 122.0, 124.0]),
        100 => Some([160.0, 130.0, 250.0, 168.0]),
        200 => Some([14.0, 130.0, 130.0, 168.0]),
        250 => Some([160.0, 174.0, 250.0, 211.0]),
        500 => Some([14.0, 174.0, 130.0, 211.0]),
        1500 => Some([156.0, 216.0, 256.0, 254.0]),
        3000 => Some([10.0, 216.0, 130.0, 254.0]),
        _ => None,
    }
}

/// Draws the classic 2003 floating 3D world-space score popups using `sfx/score.gf`.
pub fn draw_classic_score_popups(
    painter: &egui::Painter,
    screen: Rect,
    hud: &HudSnapshot,
    view_proj: Mat4,
    tex: &ClassicHudTextures,
) {
    let s = (screen.height() / 720.0).clamp(0.75, 2.2);
    for popup in &hud.score_popups {
        let clip = view_proj * popup.position.extend(1.0);
        if clip.w <= 0.05 {
            continue;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.x.abs() > 1.05 || ndc.y.abs() > 1.05 || ndc.z <= 0.0 || ndc.z >= 1.0 {
            continue;
        }
        let sx = screen.min.x + (ndc.x * 0.5 + 0.5) * screen.width();
        let sy = screen.min.y + (0.5 - ndc.y * 0.5) * screen.height();

        let t = (popup.age / popup.lifetime.max(0.01)).clamp(0.0, 1.0);
        let alpha = ((t / 0.08).min(1.0) * ((1.0 - t) / 0.35).min(1.0)).clamp(0.0, 1.0);
        let a = (alpha * 255.0).round() as u8;
        if a < 4 {
            continue;
        }
        let pop = if t < 0.14 { 0.85 + (t / 0.14) * 0.30 } else { 1.15 - ((t - 0.14) / 0.22).min(1.0) * 0.15 };

        if let Some(src) = score_gf_rect(popup.points) {
            let w = (src[2] - src[0]) * 1.12 * s * pop;
            let h = (src[3] - src[1]) * 1.12 * s * pop;
            let dst = Rect::from_center_size(Pos2::new(sx, sy), Vec2::new(w, h));
            let tint = Color32::from_rgba_unmultiplied(255, 255, 255, a);
            // `sfx/score.gf` is authored horizontally mirrored for CPA billboard UVs; flip X right-side-out!
            blit_subrect(painter, &tex.score_popups, [256.0, 256.0], src, dst, tint, true);
        } else {
            let base_px = if popup.points >= 100 { 44.0 } else { 36.0 };
            let font = display((base_px * s * pop).clamp(24.0, 64.0));
            let label = if popup.points > 0 { format!("+{}", popup.points) } else { format!("{}", popup.points) };
            let fg = Color32::from_rgba_unmultiplied(255, 220, 74, a);
            let outline = Color32::from_rgba_unmultiplied(36, 12, 8, ((alpha * 0.95) * 255.0) as u8);
            let pos = Pos2::new(sx, sy);
            for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0), (2.0, 2.5)] {
                painter.text(Pos2::new(pos.x + dx, pos.y + dy), Align2::CENTER_CENTER, &label, font.clone(), outline);
            }
            painter.text(pos, Align2::CENTER_CENTER, &label, font, fg);
        }
    }
}

/// Draws the authentic 2003 Rayman 3 gameplay HUD within `frame` (either the
/// full viewport or a centered ultrawide safe-zone rect from
/// [`crate::hud::hud_safe_rect`]):
/// - Top-Left: mechanical Score odometer + purple/gold Combo counter (`ago_score2.gf`)
/// - Top-Right: compact Teensie medallion cage counter (`medaillon_sm.gf`)
/// - Bottom-Right: Rayman extending yellow lifebar + circular rainbow superpower wheel +
///   `x2` multiplier + stacked Boss red lifebar (`ago_lifebar.gf`)
/// - Top-Center: classic minigame bonus gauge (`LaunchAGO(5606)`) when active.
pub fn draw_classic_gameplay_hud(
    painter: &egui::Painter,
    frame: Rect,
    hud: &HudSnapshot,
    anim: &ClassicHudAnim,
    tex: &ClassicHudTextures,
) {
    let s = (frame.height() / 720.0).clamp(0.75, 2.15);

    // 1. Top-Left: Score odometer & Combo meter (`sfx/ago_score2.gf`)
    let score_pos = Pos2::new(frame.min.x + 20.0 * s, frame.min.y + 18.0 * s);
    let score_bottom_y = draw_classic_score_odometer(painter, &tex.score_panel, score_pos, anim.displayed_score, s);

    if hud.combo_active || hud.combo_points > 0 {
        let combo_pos = Pos2::new(score_pos.x + 2.0 * s, score_bottom_y + 4.0 * s);
        draw_classic_combo_meter(
            painter,
            &tex.score_panel,
            combo_pos,
            anim.displayed_combo,
            hud.combo_fill,
            anim.combo_gold_flash,
            false,
            s,
        );
    }

    // 2. Top-Right: Compact classic Teensie cage medallion (`sfx/medaillon_sm.gf`)
    draw_classic_cages_medallion(painter, frame, hud.cages_total, tex, s);

    // 3. Top-Center: Minigame timer/progress gauge (`LaunchAGO(5606)`), when no boss bar
    if hud.boss_name.is_none() {
        if let Some(fill) = hud.bonus_gauge {
            draw_classic_bonus_gauge(painter, frame, &tex.lifebar, fill, s);
        }
    }

    // 4. Bottom-Right: Rayman's lifebar + Superpower wheel + Boss lifebar (`sfx/ago_lifebar.gf`)
    let has_boss = hud.boss_name.is_some() && hud.boss_hp_max > 0 && hud.boss_hp > 0;
    let margin_r = 24.0 * s;
    let margin_b = 20.0 * s;

    // Boss bar sits directly below Rayman's lifebar in the bottom-right (matching Manual p.10).
    let rayman_bottom_y = if has_boss {
        let boss_y = frame.max.y - margin_b;
        draw_classic_boss_lifebar(painter, frame.max.x - margin_r, boss_y, hud, &tex.lifebar, s);
        boss_y - 68.0 * s
    } else {
        frame.max.y - margin_b
    };

    if hud.hp_max > 0 {
        draw_classic_rayman_lifebar(painter, frame.max.x - margin_r, rayman_bottom_y, hud, anim, &tex.lifebar, s);
    }
}

/// Draws Murfy's cutscene score & combo meter tutorial (`LaunchAGO(10028/10029)`)
/// using the genuine `sfx/ago_score2.gf` sprites!
pub fn draw_classic_cine_combo_hud(
    painter: &egui::Painter,
    screen: Rect,
    safe: Rect,
    combo: CineComboHud,
    tex: &ClassicHudTextures,
) {
    let base_s = (screen.height() / 720.0).clamp(0.75, 2.15);
    let scale = base_s * (combo.scale / 20.0).clamp(0.70, 2.35);
    let x = safe.min.x + (combo.x_pct / 100.0).clamp(0.02, 0.85) * safe.width();
    let y = safe.min.y + (combo.y_pct / 100.0).clamp(0.04, 0.82) * safe.height();
    let pos = Pos2::new(x, y);

    let score_bottom = draw_classic_score_odometer(painter, &tex.score_panel, pos, combo.score as f64, scale);
    if combo.combo_active || combo.combo_points > 0.5 {
        draw_classic_combo_meter(
            painter,
            &tex.score_panel,
            Pos2::new(pos.x + 2.0 * scale, score_bottom + 3.0 * scale),
            combo.combo_points as f64,
            combo.combo_fill,
            combo.flash,
            combo.pulsing,
            scale,
        );
    }
}

/// Draws the wooden/steel mechanical 5-drum (or 6-drum for `>= 100,000`) Score odometer.
/// Returns the bottom Y coordinate of the widget.
fn draw_classic_score_odometer(
    painter: &egui::Painter,
    score_tex: &egui::TextureHandle,
    origin: Pos2,
    score_val: f64,
    scale: f32,
) -> f32 {
    let s = scale * 0.92;
    let six_digits = score_val >= 99_999.5;
    let num_drums = if six_digits { 6 } else { 5 };
    let digits = odometer_drum_digits(score_val, num_drums);

    // Frame pixel metrics from `sfx/ago_score2.gf`:
    //   5-drum frame: x = 1..226 (w = 225), y = 0..82 (h = 82)
    //   6-drum frame: [1..54] (53) + [54..90] (36) + [54..226] (172) = 261px
    let frame_h = 82.0 * s;

    // 1. Draw rolling mechanical paper digits BEHIND each transparent glass drum window.
    // 5-drum window centers in `ago_score2.gf` relative to x=1:
    //   [19..49], [55..85], [91..121], [125..155], [161..191], y = 14..62
    let mut win_ranges: Vec<(f32, f32)> = Vec::with_capacity(num_drums);
    if six_digits {
        win_ranges.push((19.0, 49.0));
        win_ranges.push((55.0, 85.0)); // inserted extra drum
        win_ranges.push((91.0, 121.0));
        win_ranges.push((127.0, 157.0));
        win_ranges.push((161.0, 191.0));
        win_ranges.push((197.0, 227.0));
    } else {
        win_ranges.push((19.0, 49.0));
        win_ranges.push((55.0, 85.0));
        win_ranges.push((91.0, 121.0));
        win_ranges.push((125.0, 155.0));
        win_ranges.push((161.0, 191.0));
    }

    // Subtle dark metallic housing behind the drums so no background bleeds between tumblers.
    let housing_w = if six_digits { 222.0 } else { 186.0 };
    let housing = Rect::from_min_size(
        Pos2::new(origin.x + 14.0 * s, origin.y + 11.0 * s),
        Vec2::new(housing_w * s, 56.0 * s),
    );
    painter.rect_filled(housing, CornerRadius::same((4.0 * s).round() as u8), Color32::from_rgba_unmultiplied(16, 14, 24, 220));

    for (i, &(wx0, wx1)) in win_ranges.iter().enumerate() {
        let win = Rect::from_min_max(
            Pos2::new(origin.x + wx0 * s, origin.y + 16.0 * s),
            Pos2::new(origin.x + wx1 * s, origin.y + 60.0 * s),
        );
        // Slightly warmer cream tint on the mechanical paper reels for authentic 2003 charm.
        draw_rolling_digit(painter, score_tex, win, digits[i], Color32::from_rgb(246, 244, 236));
    }

    // 2. Draw the semi-transparent wooden/steel odometer frame OVER the rolling digits.
    let white = Color32::WHITE;
    if six_digits {
        let r0 = Rect::from_min_size(origin, Vec2::new(53.0 * s, frame_h));
        let r1 = Rect::from_min_size(Pos2::new(r0.max.x, origin.y), Vec2::new(36.0 * s, frame_h));
        let r2 = Rect::from_min_size(Pos2::new(r1.max.x, origin.y), Vec2::new(172.0 * s, frame_h));
        blit_subrect(painter, score_tex, [256.0, 256.0], [1.0, 0.0, 54.0, 82.0], r0, white, false);
        blit_subrect(painter, score_tex, [256.0, 256.0], [54.0, 0.0, 90.0, 82.0], r1, white, false);
        blit_subrect(painter, score_tex, [256.0, 256.0], [54.0, 0.0, 226.0, 82.0], r2, white, false);
    } else {
        let r = Rect::from_min_size(origin, Vec2::new(225.0 * s, frame_h));
        blit_subrect(painter, score_tex, [256.0, 256.0], [1.0, 0.0, 226.0, 82.0], r, white, false);
    }

    origin.y + frame_h
}

/// Draws the classic Purple/Gold `COMBO` mechanical 4-drum counter + glowing countdown bar.
#[allow(clippy::too_many_arguments)]
fn draw_classic_combo_meter(
    painter: &egui::Painter,
    score_tex: &egui::TextureHandle,
    origin: Pos2,
    combo_val: f64,
    combo_fill: f32,
    gold_flash: f32,
    pulsing: bool,
    scale: f32,
) {
    let s = scale * 0.90;
    let fill = combo_fill.clamp(0.0, 1.0);
    let frame_w = 214.0 * s;
    let frame_h = 45.0 * s;

    // 1. Soft animated glow behind the COMBO strip (`sfx/ago_score2.gf` `6..224, 184..256`),
    //    scaled horizontally by remaining combo timer!
    if fill > 0.01 {
        let glow_w = (frame_w * (0.28 + 0.78 * fill)).max(36.0 * s);
        let glow_rect = Rect::from_min_size(
            Pos2::new(origin.x - 6.0 * s, origin.y - 8.0 * s),
            Vec2::new(glow_w, frame_h + 22.0 * s),
        );
        let glow_col = if gold_flash > 0.1 || pulsing {
            Color32::from_rgba_unmultiplied(255, 222, 92, 185)
        } else if fill > 0.30 {
            Color32::from_rgba_unmultiplied(228, 128, 255, 145)
        } else {
            Color32::from_rgba_unmultiplied(255, 98, 66, 175)
        };
        blit_subrect(painter, score_tex, [256.0, 256.0], [6.0, 184.0, 224.0, 256.0], glow_rect, glow_col, false);
    }

    // 2. Draw 4 rolling mechanical digits BEHIND the combo drum windows (`102..206`).
    let digits = odometer_drum_digits(combo_val, 4);
    let combo_wins = [(98.0f32, 120.0f32), (126.0, 148.0), (152.0, 174.0), (180.0, 202.0)];
    let drum_tint = if gold_flash > 0.25 || pulsing {
        Color32::from_rgb(255, 248, 206)
    } else {
        Color32::from_rgb(244, 240, 250)
    };
    for (i, &(wx0, wx1)) in combo_wins.iter().enumerate() {
        let win = Rect::from_min_max(
            Pos2::new(origin.x + wx0 * s, origin.y + 8.0 * s),
            Pos2::new(origin.x + wx1 * s, origin.y + 37.0 * s),
        );
        draw_rolling_digit(painter, score_tex, win, digits[i], drum_tint);
    }

    // 3. Draw Purple `COMBO` frame (`4..218, 82..127`), cross-fading to Gold `COMBO`
    //    (`4..212, 132..173`) when combo points increase or pulse!
    let frame_rect = Rect::from_min_size(origin, Vec2::new(frame_w, frame_h));
    let gold_amt = if pulsing { 1.0 } else { gold_flash.clamp(0.0, 1.0) };
    if gold_amt < 0.99 {
        let a = ((1.0 - gold_amt * 0.75) * 255.0).round() as u8;
        blit_subrect(
            painter,
            score_tex,
            [256.0, 256.0],
            [4.0, 82.0, 218.0, 127.0],
            frame_rect,
            Color32::from_rgba_unmultiplied(255, 255, 255, a),
            false,
        );
    }
    if gold_amt > 0.01 {
        let gold_rect = Rect::from_min_size(
            Pos2::new(origin.x, origin.y + 2.0 * s),
            Vec2::new(208.0 * s, 41.0 * s),
        );
        let a = (gold_amt * 255.0).round() as u8;
        blit_subrect(
            painter,
            score_tex,
            [256.0, 256.0],
            [4.0, 132.0, 212.0, 173.0],
            gold_rect,
            Color32::from_rgba_unmultiplied(255, 255, 255, a),
            false,
        );
    }

    // 4. Compact classic combo timer bar neatly tucked directly beneath the 4 drums.
    let bar_rect = Rect::from_min_max(
        Pos2::new(origin.x + 98.0 * s, origin.y + frame_h + 2.0 * s),
        Pos2::new(origin.x + 206.0 * s, origin.y + frame_h + 7.5 * s),
    );
    painter.rect_filled(bar_rect, CornerRadius::same(3), Color32::from_rgba_unmultiplied(16, 10, 30, 190));
    painter.rect_stroke(
        bar_rect,
        CornerRadius::same(3),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(212, 216, 232, 145)),
        egui::StrokeKind::Inside,
    );
    if fill > 0.005 {
        let inner = bar_rect.shrink(1.0);
        let fill_rect = Rect::from_min_max(inner.min, Pos2::new(inner.min.x + inner.width() * fill, inner.max.y));
        let col = if gold_amt > 0.25 {
            Color32::from_rgb(255, 232, 104)
        } else if fill > 0.30 {
            Color32::from_rgb(232, 132, 255)
        } else {
            Color32::from_rgb(255, 92, 68)
        };
        painter.rect_filled(fill_rect, CornerRadius::same(2), col);
    }
}

/// Draws a classic horizontal segmented capsule health fill (either yellow or red from
/// `sfx/ago_lifebar.gf`), anchored cleanly on the right end (next to the portrait
/// medallion) and shrinking smoothly toward the portrait as HP drains!
fn draw_classic_pill_fill(
    painter: &egui::Painter,
    lifebar_tex: &egui::TextureHandle,
    track_inner: Rect,
    ratio: f32,
    red_variant: bool,
    tint: Color32,
) {
    let r = ratio.clamp(0.0, 1.0);
    if r <= 0.004 || track_inner.width() <= 2.0 {
        return;
    }
    let fill_w = (track_inner.width() * r).max(track_inner.height() * 0.55).min(track_inner.width());
    let fill_rect = Rect::from_min_max(
        Pos2::new(track_inner.max.x - fill_w, track_inner.min.y),
        track_inner.max,
    );
    let (y0, y1) = if red_variant { (237.0, 254.0) } else { (107.0, 124.0) };
    let cap_l_w = (fill_rect.height() * (16.0 / 17.0)).min(fill_rect.width() * 0.45);
    let cap_r_w = (fill_rect.height() * (12.0 / 17.0)).min(fill_rect.width() * 0.45);

    let left_dst = Rect::from_min_size(fill_rect.min, Vec2::new(cap_l_w, fill_rect.height()));
    let right_dst = Rect::from_min_size(
        Pos2::new(fill_rect.max.x - cap_r_w, fill_rect.min.y),
        Vec2::new(cap_r_w, fill_rect.height()),
    );
    let mid_dst = Rect::from_min_max(
        Pos2::new(left_dst.max.x - 0.5, fill_rect.min.y),
        Pos2::new(right_dst.min.x + 0.5, fill_rect.max.y),
    );

    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [27.0, y0, 43.0, y1], left_dst, tint, false);
    if mid_dst.width() > 0.5 {
        blit_subrect(painter, lifebar_tex, [256.0, 256.0], [44.0, y0, 63.0, y1], mid_dst, tint, false);
    }
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [64.0, y0, 76.0, y1], right_dst, tint, false);
}

/// Draws the sweeping annular rainbow superpower gauge from `sfx/ago_lifebar.gf`
/// (`3..68, 160..233`, center `(35.5, 196.5)`), sweeping clockwise from 12 o'clock.
fn draw_powerup_rainbow_ring(
    painter: &egui::Painter,
    lifebar_tex: &egui::TextureHandle,
    center: Pos2,
    inner_r: f32,
    outer_r: f32,
    fill_ratio: f32,
    tint: Color32,
) {
    let ratio = fill_ratio.clamp(0.0, 1.0);
    // Dark recessed annular track behind the rainbow sweep so elapsed time reads clearly.
    let segs_bg = 40usize;
    let bg_col = Color32::from_rgba_unmultiplied(14, 16, 32, 185);
    let mut bg_mesh = Mesh::default();
    for i in 0..=segs_bg {
        let ang = -std::f32::consts::FRAC_PI_2 + (i as f32 / segs_bg as f32) * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        bg_mesh.vertices.push(EguiVertex {
            pos: Pos2::new(center.x + c * inner_r, center.y + s * inner_r),
            uv: Pos2::ZERO,
            color: bg_col,
        });
        bg_mesh.vertices.push(EguiVertex {
            pos: Pos2::new(center.x + c * outer_r, center.y + s * outer_r),
            uv: Pos2::ZERO,
            color: bg_col,
        });
    }
    for i in 0..segs_bg as u32 {
        let base = i * 2;
        bg_mesh.indices.extend_from_slice(&[base, base + 1, base + 3, base, base + 3, base + 2]);
    }
    painter.add(egui::Shape::mesh(bg_mesh));

    if ratio <= 0.005 {
        return;
    }

    // Active rainbow sweep sampling `sfx/ago_lifebar.gf` exact circle centered at `(35.5, 200.5)`
    // (`x=3..68, y=168..233`, inner radius 19.5px, outer radius 32.5px; inset slightly to stay
    // strictly clear of the `L1/R1` bracket above and red health pill below).
    let steps = ((ratio * 48.0).ceil() as usize).clamp(3, 48);
    let uv_cx = 35.5f32 / 256.0;
    let uv_cy = 200.5f32 / 256.0;
    let uv_r_in = 20.0f32 / 256.0;
    let uv_r_out = 31.8f32 / 256.0;

    let mut mesh = Mesh::with_texture(lifebar_tex.id());
    for i in 0..=steps {
        let frac = i as f32 / steps as f32;
        // Start at 12 o'clock (-PI/2) and sweep clockwise cleanly so the remaining
        // wedge always meets the 12 o'clock metallic notch at the top.
        let ang = -std::f32::consts::FRAC_PI_2 + frac * ratio * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        mesh.vertices.push(EguiVertex {
            pos: Pos2::new(center.x + c * inner_r, center.y + s * inner_r),
            uv: Pos2::new(uv_cx + c * uv_r_in, uv_cy + s * uv_r_in),
            color: tint,
        });
        mesh.vertices.push(EguiVertex {
            pos: Pos2::new(center.x + c * outer_r, center.y + s * outer_r),
            uv: Pos2::new(uv_cx + c * uv_r_out, uv_cy + s * uv_r_out),
            color: tint,
        });
    }
    for i in 0..steps as u32 {
        let base = i * 2;
        mesh.indices.extend_from_slice(&[base, base + 1, base + 3, base, base + 3, base + 2]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Draws Rayman's classic bottom-right extending yellow lifebar + Rayman eyes
/// portrait medallion + active Laser-Washing Powder circular rainbow gauge & `x2` badge.
fn draw_classic_rayman_lifebar(
    painter: &egui::Painter,
    right_x: f32,
    bottom_y: f32,
    hud: &HudSnapshot,
    anim: &ClassicHudAnim,
    lifebar_tex: &egui::TextureHandle,
    scale: f32,
) {
    // 1 texture pixel in `sfx/ago_lifebar.gf` equals `px` UI points so every rail bar,
    // wooden bracket bolt, medallion stud, and double-ring wall shares one exact scale.
    let px = scale * 1.18;
    let ratio = (hud.hp as f32 / hud.hp_max.max(1) as f32).clamp(0.0, 1.0);
    let has_powerup = hud.powerup_kind.is_some() && hud.powerup_fill > 0.001;

    // Horizontal rail length grows smoothly leftward with `hp_max` (extending every 6 freed
    // Teensie cages from 40 HP up to 110+ HP, matching 2003 Rayman 3).
    // Exact rail sprite height in `ago_lifebar.gf`: `y = 94..115` (`21px`: 3px top pipe,
    // 15px interior, 3px bottom pipe).
    let ext_steps = ((hud.hp_max.max(40) - 40) as f32 / 10.0).clamp(0.0, 10.0);
    let rail_straight_w = (124.0 + ext_steps * 17.0) * px;
    let rail_cap_w = 24.0 * px; // exact `x = 224..248`
    let rail_h = 21.0 * px;     // exact `y = 94..115`
    let wood_w = 17.0 * px;     // exact `x = 109..126` (wood post + bolts + 4px rail merge stub)
    let wood_h = 30.0 * px;     // exact `y = 52..82` (bars sit at `y = 56..77`, i.e. +4px top, +5px bottom)

    // Reserve room at right edge when concentric superpower ring expands around portrait.
    let ring_overhang = if has_powerup { 18.0 * px } else { 7.0 * px };
    let rail_right = right_x - ring_overhang;
    let rail_top = bottom_y - rail_h;
    let rail_straight_left = rail_right - rail_cap_w - rail_straight_w;

    // 1. Dark recessed backing strictly inside the 15px silver-pipe interior (`y = 97..112`),
    //    tucked cleanly behind the left wooden bracket so zero vertical gap shows at the wood edge.
    let track_inner = Rect::from_min_max(
        Pos2::new(rail_straight_left - 2.5 * px, rail_top + 2.8 * px),
        Pos2::new(rail_right - 3.6 * px, bottom_y - 2.8 * px),
    );
    painter.rect_filled(track_inner, CornerRadius::same((6.5 * px).round() as u8), Color32::from_rgba_unmultiplied(16, 18, 36, 195));

    // 2. Classic yellow segmented health fill (pulses warm red-orange at <=25% HP,
    //    shimmers gold during 6-cage lifebar extension).
    let low_hp = ratio <= 0.25 && !hud.hp_extending;
    let pulse = 0.5 + 0.5 * (anim.elapsed * 7.5).sin();
    let fill_tint = if hud.hp_extending {
        Color32::from_rgb(255, 255, (200.0 + 55.0 * pulse) as u8)
    } else if low_hp {
        Color32::from_rgb(255, (140.0 + 90.0 * pulse) as u8, (110.0 + 70.0 * pulse) as u8)
    } else {
        Color32::WHITE
    };
    draw_classic_pill_fill(painter, lifebar_tex, track_inner, ratio, low_hp && pulse < 0.45, fill_tint);

    // 3. Silver horizontal rail track + right rounded endcap + left wooden bracket.
    //    `wood_ray` has its horizontal bars at `y=56..77` (4px below `y=52`), so offsetting
    //    `rail_top - 4.0 * px` locks the wood bolts onto the silver pipes to the exact subpixel.
    let rail_mid_dst = Rect::from_min_size(Pos2::new(rail_straight_left, rail_top), Vec2::new(rail_straight_w, rail_h));
    let rail_cap_dst = Rect::from_min_size(Pos2::new(rail_right - rail_cap_w, rail_top), Vec2::new(rail_cap_w, rail_h));
    let wood_dst = Rect::from_min_size(
        Pos2::new(rail_straight_left - wood_w + 4.0 * px, rail_top - 4.0 * px),
        Vec2::new(wood_w, wood_h),
    );
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [92.0, 94.0, 224.0, 115.0], rail_mid_dst, Color32::WHITE, false);
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [224.0, 94.0, 248.0, 115.0], rail_cap_dst, Color32::WHITE, false);
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [109.0, 52.0, 126.0, 82.0], wood_dst, Color32::WHITE, false);

    // 4. Portrait medallion (and concentric rainbow Superpower Gauge when active!).
    //    Perch right above the curved right cap (`x ≈ 235` on the `224..248` cap -> `rail_right - 13 * px`).
    let medallion_cx = rail_right - 13.0 * px;
    if has_powerup {
        // Exact `power_ring_frame` bounds excluding the boss rail below (`y >= 225`):
        // `[186.5, 157.5, 254.5, 224.8]` (`68.0 × 67.3` texels), concentric circles centered
        // at `(220.5, 191.15)` = exact bbox center, with bottom silver stud at `y = 224.5`.
        let ring_w = 68.0 * px;
        let ring_h = 67.3 * px;
        let ring_center = Pos2::new(medallion_cx, rail_top - ring_h * 0.5 + 1.5 * px);
        let ring_rect = Rect::from_center_size(ring_center, Vec2::new(ring_w, ring_h));

        // Subtle pulse when superpower is almost expired (<25% left).
        let warn_pulse = if hud.powerup_fill < 0.25 {
            0.55 + 0.45 * (anim.elapsed * 11.0).sin()
        } else {
            1.0
        };
        let ring_tint = Color32::from_rgba_unmultiplied(255, 255, 255, (warn_pulse * 255.0).round() as u8);

        // Rainbow sweeping timer wheel seated strictly inside the metallic concentric channel
        // (inner metallic ring midline = 18.8px, outer metallic ring midline = 31.5px).
        draw_powerup_rainbow_ring(
            painter,
            lifebar_tex,
            ring_center,
            18.5 * px,
            31.2 * px,
            hud.powerup_fill,
            ring_tint,
        );

        // Inner Rayman portrait disc (`1..32, 2..33`, which already carries the circular blue
        // glass fill) sized cleanly inside the inner silver ring (`r = 18.0 * px`).
        let eyes_dst = Rect::from_center_size(ring_center, Vec2::splat(36.0 * px));
        blit_subrect(painter, lifebar_tex, [256.0, 256.0], [1.0, 2.0, 32.0, 33.0], eyes_dst, Color32::WHITE, false);

        // Metallic double concentric frame (`186.5..254.5, 157.5..224.8`) cleanly over the wheel
        // and portrait with zero boss-rail bleed underneath.
        blit_subrect(painter, lifebar_tex, [256.0, 256.0], [186.5, 157.5, 254.5, 224.8], ring_rect, Color32::WHITE, false);

        // Iconic golden `x2` multiplier badge (`133..168, 4..31`, strictly clear of the
        // neighboring monster-eye icon at `x<=131`) floating beside the superpower ring!
        let bob = (anim.elapsed * 4.5).sin() * 2.0 * px;
        let x2_dst = Rect::from_min_size(
            Pos2::new(ring_rect.min.x - 39.0 * px, ring_rect.min.y + 8.0 * px + bob),
            Vec2::new(35.0 * px, 27.0 * px),
        );
        blit_subrect(painter, lifebar_tex, [256.0, 256.0], [133.0, 4.0, 168.0, 31.0], x2_dst, Color32::WHITE, false);
    } else {
        // Normal blue glass portrait medallion (`213.5..255.5, 51.5..93.8`, circle center `(234.5, 72.5)`)
        // perched right atop the curved cap with its silver connecting stud resting on `rail_top`.
        let med_w = 42.0 * px;
        let med_h = 42.3 * px;
        let med_dst = Rect::from_min_size(
            Pos2::new(medallion_cx - med_w * 0.5, rail_top - med_h + 1.5 * px),
            Vec2::new(med_w, med_h),
        );
        blit_subrect(painter, lifebar_tex, [256.0, 256.0], [213.5, 51.5, 255.5, 93.8], med_dst, Color32::WHITE, false);
        let eyes_center = Pos2::new(med_dst.center().x, med_dst.min.y + 21.0 * px);
        let eyes_dst = Rect::from_center_size(eyes_center, Vec2::splat(34.0 * px));
        blit_subrect(painter, lifebar_tex, [256.0, 256.0], [1.0, 2.0, 32.0, 33.0], eyes_dst, Color32::WHITE, false);
    }

    // Subtle "LIFE EXTENDED!" callout during the 6-cage health upgrade sequence.
    if hud.hp_extending {
        let pos = Pos2::new(rail_straight_left + rail_straight_w * 0.45, rail_top - 12.0 * px);
        let font = display((15.0 * px).clamp(13.0, 24.0));
        painter.text(pos + Vec2::new(1.5, 1.5), Align2::CENTER_CENTER, "LIFE EXTENDED!", font.clone(), Color32::from_rgba_unmultiplied(12, 8, 22, 230));
        painter.text(pos, Align2::CENTER_CENTER, "LIFE EXTENDED!", font, Color32::from_rgb(255, 232, 108));
    }
}

/// Picks the best-matching villain portrait icon from `sfx/ago_lifebar.gf` for a boss.
fn boss_portrait_src(boss_name: &str) -> [f32; 4] {
    let lower = boss_name.to_ascii_lowercase();
    if lower.contains("razoff") || lower.contains("bégoniax") || lower.contains("begoniax") {
        // Stitched face/snout icon (`1..32, 34..65`)
        [1.0, 34.0, 32.0, 65.0]
    } else if lower.contains("reflux") || lower.contains("céloche") || lower.contains("celoche") || lower.contains("knaaren") {
        // Monster spiral eye (`96..127, 2..33`)
        [96.0, 2.0, 127.0, 33.0]
    } else {
        // Classic Hoodlum stitched eyes (`34..65, 2..33`)
        [34.0, 2.0, 65.0, 33.0]
    }
}

/// Draws the classic 2003 red Boss lifebar stacked right beneath Rayman's lifebar in the bottom-right.
fn draw_classic_boss_lifebar(
    painter: &egui::Painter,
    right_x: f32,
    bottom_y: f32,
    hud: &HudSnapshot,
    lifebar_tex: &egui::TextureHandle,
    scale: f32,
) {
    let Some(name) = &hud.boss_name else { return };
    let px = scale * 1.12;
    let ratio = (hud.boss_hp as f32 / hud.boss_hp_max.max(1) as f32).clamp(0.0, 1.0);

    let rail_straight_w = 188.0 * px;
    let rail_cap_w = 20.0 * px; // exact `x = 218..238`
    let rail_h = 21.0 * px;     // exact `y = 225..246`
    let wood_w = 17.0 * px;     // exact `x = 112..129`
    let wood_h = 31.0 * px;     // exact `y = 182..213` (bars at `y = 187..208`, +5px top)

    let rail_right = right_x - 7.0 * px;
    let rail_top = bottom_y - rail_h;
    let rail_straight_left = rail_right - rail_cap_w - rail_straight_w;

    // 1. Dark backing strictly inside the boss track (`y = 228..243`), tucked behind wood post.
    let track_inner = Rect::from_min_max(
        Pos2::new(rail_straight_left - 2.5 * px, rail_top + 2.8 * px),
        Pos2::new(rail_right - 3.6 * px, bottom_y - 2.8 * px),
    );
    painter.rect_filled(track_inner, CornerRadius::same((6.5 * px).round() as u8), Color32::from_rgba_unmultiplied(24, 10, 20, 200));

    // 2. Classic red segmented capsule fill (right-anchored toward the boss portrait).
    draw_classic_pill_fill(painter, lifebar_tex, track_inner, ratio, true, Color32::WHITE);

    // 3. Metallic rail + curved endcap + wooden bracket (exact 1:1 pipe alignment).
    let rail_mid_dst = Rect::from_min_size(Pos2::new(rail_straight_left, rail_top), Vec2::new(rail_straight_w, rail_h));
    let rail_cap_dst = Rect::from_min_size(Pos2::new(rail_right - rail_cap_w, rail_top), Vec2::new(rail_cap_w, rail_h));
    let wood_dst = Rect::from_min_size(
        Pos2::new(rail_straight_left - wood_w + 4.0 * px, rail_top - 5.0 * px),
        Vec2::new(wood_w, wood_h),
    );
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [90.0, 225.0, 218.0, 246.0], rail_mid_dst, Color32::WHITE, false);
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [218.0, 225.0, 238.0, 246.0], rail_cap_dst, Color32::WHITE, false);
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [112.0, 182.0, 129.0, 213.0], wood_dst, Color32::WHITE, false);

    // 4. Boss portrait medallion perched at the right end of the boss bar.
    let med_w = 38.0 * px;
    let med_h = 38.3 * px;
    let medallion_cx = rail_right - 11.0 * px;
    let med_dst = Rect::from_min_size(
        Pos2::new(medallion_cx - med_w * 0.5, rail_top - med_h + 1.5 * px),
        Vec2::new(med_w, med_h),
    );
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [213.5, 51.5, 255.5, 93.8], med_dst, Color32::from_rgb(255, 200, 205), false);
    let icon_center = Pos2::new(med_dst.center().x, med_dst.min.y + 18.2 * px);
    let icon_dst = Rect::from_center_size(icon_center, Vec2::splat(32.5 * px));
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], boss_portrait_src(name), icon_dst, Color32::WHITE, false);

    // 5. Crisp Boss Name sitting cleanly right above the boss rail to the left of the medallion.
    let name_pos = Pos2::new(med_dst.min.x - 8.0 * px, rail_top - 10.5 * px);
    let font = display((16.0 * px).clamp(14.0, 26.0));
    let shadow = Color32::from_rgba_unmultiplied(12, 6, 18, 230);
    for (dx, dy) in [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.4), (1.4, 1.4)] {
        painter.text(name_pos + Vec2::new(dx, dy), Align2::RIGHT_CENTER, name, font.clone(), shadow);
    }
    painter.text(name_pos, Align2::RIGHT_CENTER, name, font, Color32::from_rgb(255, 224, 186));
}

/// Draws the compact classic blue/gold Teensie medallion + freed cages count in the top-right
/// (tucked cleanly below the optional top-right FPS pill).
fn draw_classic_cages_medallion(
    painter: &egui::Painter,
    screen: Rect,
    cages_total: i32,
    tex: &ClassicHudTextures,
    scale: f32,
) {
    let s = scale;
    let icon_sz = 36.0 * s;
    let x_right = screen.max.x - 20.0 * s;
    let y_top = screen.min.y + 42.0 * s;
    let icon_rect = Rect::from_min_size(Pos2::new(x_right - icon_sz, y_top), Vec2::splat(icon_sz));

    if let Some(med) = &tex.cage_medallion {
        blit_subrect(painter, med, [64.0, 64.0], [0.0, 0.0, 64.0, 64.0], icon_rect, Color32::WHITE, false);
    }
    let label = format!("{cages_total}");
    let font = display((22.0 * s).clamp(16.0, 34.0));
    let text_pos = Pos2::new(icon_rect.min.x - 7.0 * s, icon_rect.center().y + 1.0 * s);
    let shadow = Color32::from_rgba_unmultiplied(10, 6, 22, 235);
    for (dx, dy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5), (1.5, 2.0)] {
        painter.text(text_pos + Vec2::new(dx, dy), Align2::RIGHT_CENTER, &label, font.clone(), shadow);
    }
    painter.text(text_pos, Align2::RIGHT_CENTER, &label, font, Color32::from_rgb(255, 220, 96));
}

/// Draws the classic First-Person Look Mode zoom bar using the wooden `- [L1] [R1] +`
/// graphic from `sfx/ago_lifebar.gf` (`2..105, 127..164`) plus a live blue zoom bar.
pub fn draw_classic_fp_zoom_meter(
    painter: &egui::Painter,
    screen: Rect,
    zoom: f32,
    lifebar_tex: &egui::TextureHandle,
) {
    let s = (screen.height() / 720.0).clamp(0.8, 2.0);
    let frac = ((zoom - 1.0) / 9.0).clamp(0.0, 1.0);
    let cx = screen.center().x;
    let y0 = screen.min.y + 16.0 * s;

    let frame_w = 186.0 * s;
    let frame_h = 66.0 * s;
    let dst = Rect::from_min_size(Pos2::new(cx - frame_w * 0.5, y0), Vec2::new(frame_w, frame_h));

    // Classic blue zoom fill bar neatly inside the horizontal silver rails of `- [L1] [R1] +`.
    let track = Rect::from_min_max(
        Pos2::new(dst.min.x + 28.0 * s, dst.min.y + 20.0 * s),
        Pos2::new(dst.max.x - 28.0 * s, dst.max.y - 22.0 * s),
    );
    painter.rect_filled(track, CornerRadius::same(4), Color32::from_rgba_unmultiplied(12, 18, 42, 185));
    if frac > 0.005 {
        let fill = Rect::from_min_max(track.min, Pos2::new(track.min.x + track.width() * frac, track.max.y));
        painter.rect_filled(fill, CornerRadius::same(4), Color32::from_rgb(76, 186, 255));
    }

    // Wooden `- [L1] [R1] +` bracket overlay.
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [2.0, 127.0, 105.0, 164.0], dst, Color32::WHITE, false);

    // Crisp `xN.N` readout directly beneath the wooden zoom bracket.
    let label = format!("x{:.1}", zoom.clamp(1.0, 10.0));
    let font = semibold((14.5 * s).clamp(13.0, 22.0));
    let pos = Pos2::new(cx, dst.max.y + 8.0 * s);
    painter.text(pos + Vec2::new(1.5, 1.5), Align2::CENTER_CENTER, &label, font.clone(), Color32::from_rgba_unmultiplied(8, 8, 20, 230));
    painter.text(pos, Align2::CENTER_CENTER, &label, font, Color32::from_rgb(168, 230, 255));
}

/// Draws the classic minigame timer/progress bar (`LaunchAGO(5606)`) using `ago_lifebar.gf`.
fn draw_classic_bonus_gauge(
    painter: &egui::Painter,
    screen: Rect,
    lifebar_tex: &egui::TextureHandle,
    fill_ratio: f32,
    scale: f32,
) {
    let px = scale * 1.12;
    let ratio = fill_ratio.clamp(0.0, 1.0);
    let cx = screen.center().x;
    let rail_w = 174.0 * px;
    let cap_w = 24.0 * px;
    let rail_h = 21.0 * px;
    let wood_w = 17.0 * px;
    let wood_h = 30.0 * px;
    let total_w = wood_w + rail_w + cap_w;
    let left_x = cx - total_w * 0.5 + wood_w;
    let top_y = screen.min.y + 22.0 * px;

    let track_inner = Rect::from_min_max(
        Pos2::new(left_x + 1.0 * px, top_y + 2.8 * px),
        Pos2::new(left_x + rail_w + cap_w - 3.6 * px, top_y + rail_h - 2.8 * px),
    );
    painter.rect_filled(track_inner, CornerRadius::same((6.5 * px).round() as u8), Color32::from_rgba_unmultiplied(16, 18, 36, 195));
    draw_classic_pill_fill(painter, lifebar_tex, track_inner, ratio, ratio <= 0.30, Color32::WHITE);

    let mid_dst = Rect::from_min_size(Pos2::new(left_x, top_y), Vec2::new(rail_w, rail_h));
    let cap_dst = Rect::from_min_size(Pos2::new(left_x + rail_w, top_y), Vec2::new(cap_w, rail_h));
    let wood_dst = Rect::from_min_size(Pos2::new(left_x - wood_w + 4.0 * px, top_y - 4.0 * px), Vec2::new(wood_w, wood_h));
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [92.0, 94.0, 224.0, 115.0], mid_dst, Color32::WHITE, false);
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [224.0, 94.0, 248.0, 115.0], cap_dst, Color32::WHITE, false);
    blit_subrect(painter, lifebar_tex, [256.0, 256.0], [109.0, 52.0, 126.0, 82.0], wood_dst, Color32::WHITE, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odometer_drums_roll_digits_and_carry_cleanly() {
        assert_eq!(odometer_drum_digits(0.0, 5), vec![0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(odometer_drum_digits(12345.0, 5), vec![1.0, 2.0, 3.0, 4.0, 5.0]);
        let carry = odometer_drum_digits(199.5, 5);
        assert!((carry[4] - 9.5).abs() < 1e-4);
        assert!((carry[3] - 9.5).abs() < 1e-4);
        assert!((carry[2] - 1.5).abs() < 1e-4);
        assert!((carry[1] - 0.0).abs() < 1e-4);
        assert_eq!(odometer_drum_digits(148250.0, 6), vec![1.0, 4.0, 8.0, 2.0, 5.0, 0.0]);
    }

    #[test]
    fn score_gf_lookup_covers_all_standard_and_doubled_tiers() {
        for pts in [-1, -2, 10, 20, 30, 60, 100, 200, 250, 500, 1500, 3000] {
            let r = score_gf_rect(pts).expect("standard score tier must map into score.gf");
            assert!(r[2] > r[0] && r[3] > r[1] && r[2] <= 256.0 && r[3] <= 256.0);
        }
        assert!(score_gf_rect(777).is_none());
    }

    #[test]
    fn classic_hud_renders_all_widgets_without_panics() {
        let ctx = egui::Context::default();
        let blank = egui::ColorImage::filled([256, 256], Color32::WHITE);
        let mk = |name: &str| ctx.load_texture(name, blank.clone(), egui::TextureOptions::LINEAR);
        let tex = ClassicHudTextures {
            lifebar: mk("lb"),
            score_panel: mk("sc"),
            score_popups: mk("sp"),
            cage_medallion: Some(mk("cm")),
            original_mode: true,
        };
        let mut hud = HudSnapshot::default();
        hud.hp = 35;
        hud.hp_max = 60;
        hud.score_total = 128_450;
        hud.combo_active = true;
        hud.combo_points = 840;
        hud.combo_fill = 0.65;
        hud.cages_total = 19;
        hud.powerup_kind = Some(2);
        hud.powerup_fill = 0.72;
        hud.boss_name = Some("Count Razoff".to_owned());
        hud.boss_hp = 60;
        hud.boss_hp_max = 100;

        let mut anim = ClassicHudAnim::default();
        anim.step(&hud, 0.016);
        hud.score_total = 128_700;
        anim.step(&hud, 0.016);

        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            draw_classic_gameplay_hud(painter, screen, &hud, &anim, &tex);
            draw_classic_fp_zoom_meter(painter, screen, 4.5, &tex.lifebar);
        });
        assert!(out.shapes.len() > 20, "classic HUD should emit meshes for score drums, combo, lifebars, powerup ring, and zoom");
        out.textures_delta.clear();

        // Ultrawide 32:9 display with centered 16:9 HUD safe zone renders cleanly too.
        let ultrawide = Rect::from_min_size(Pos2::ZERO, Vec2::new(5120.0, 1440.0));
        let safe_frame = crate::hud::hud_safe_rect(ultrawide, crate::settings::HudSafeZone::Standard16x9);
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(ultrawide);
        let mut out_uw = ctx.run_ui(input, |ui| {
            let painter = ui.painter();
            draw_classic_gameplay_hud(painter, safe_frame, &hud, &anim, &tex);
            draw_classic_fp_zoom_meter(painter, safe_frame, 3.0, &tex.lifebar);
        });
        assert!(out_uw.shapes.len() > 20, "classic HUD must emit shapes cleanly inside ultrawide safe zone");
        out_uw.textures_delta.clear();
    }
}
