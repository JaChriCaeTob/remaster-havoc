//! Widescreen gameplay HUD and on-screen game text overlay (`JffTxt_*`).
//!
//! Draws cleanly at any aspect ratio (16:9, 16:10, 21:9, 32:9) with optional
//! Ultrawide HUD Safe Zone framing (`hud_safe_rect`) and optional Score-Attack /
//! Speedrun overlay:
//! - Rayman's health bar (top-left, hidden during `cinemascope` cutscenes),
//! - targeted/damaged enemy health bar (top-center),
//! - score, combo badge, and freed cages counter (top-right),
//! - optional Speedrun / Score-Attack IGT & live Combo Timer panel (top-left),
//! - script-driven `JffTxt_Affiche` subtitles/banners mapped onto a centered
//!   16:9 safe frame,
//! - subtle "Progress saved" toast when `SAV2_AutoSaveOnDisk` fires, and
//! - full-screen fade veil (`LaunchAGO(262)`).

use std::collections::HashMap;
use std::time::Instant;

use egui::epaint::{Mesh, Vertex as EguiVertex};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};
use glam::Mat4;
use r3_data::level::memory::Ptr;
use r3_sim::{campaign, CineComboHud, HudSnapshot, StatUpdateEvent, StatUpdateKind, TextAlign};

use crate::hud_classic::{self, ClassicHudAnim, ClassicHudTextures};
use crate::i18n::{self, t};
use crate::settings::{HudSafeZone, Language};
use crate::ui::theme::{ACCENT, BERRY, EMERALD, LILAC, MIST, NIGHT_DEEP, body, display, semibold};

/// Live Speedrun / Score-Attack timing metadata passed to [`draw`] when the
/// optional Speedrun HUD overlay is enabled.
#[derive(Debug, Clone, Default)]
pub struct SpeedrunHudInfo {
    pub stage_time_secs: f64,
    pub campaign_time_secs: f64,
    pub stage_name: String,
}

/// Optional layout & overlay configuration for [`draw`].
#[derive(Debug, Clone, Default)]
pub struct HudOptions {
    pub safe_zone: HudSafeZone,
    pub speedrun: Option<SpeedrunHudInfo>,
}

/// Returns the centered horizontal safe-zone rectangle for anchoring HUD
/// elements on standard, 21:9 ultrawide, and 32:9 super-ultrawide displays.
pub fn hud_safe_rect(screen: Rect, zone: HudSafeZone) -> Rect {
    let max_aspect = match zone {
        HudSafeZone::Edge => return screen,
        HudSafeZone::Ultrawide21x9 => 21.0 / 9.0,
        HudSafeZone::Standard16x9 => 16.0 / 9.0,
    };
    let target_w = screen.width().min(screen.height().max(1.0) * max_aspect);
    if target_w >= screen.width() - 0.5 {
        return screen;
    }
    let x0 = screen.center().x - target_w * 0.5;
    Rect::from_min_size(Pos2::new(x0, screen.min.y), Vec2::new(target_w, screen.height()))
}

/// Formats a stage In-Game Time in seconds as `MM:SS.cc`.
pub fn format_stage_igt(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "00:00.00".to_owned();
    }
    let total_cs = (secs * 100.0).round() as u64;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let m = total_s / 60;
    format!("{m:02}:{s:02}.{cs:02}")
}

/// Formats a total campaign run In-Game Time in seconds as `HH:MM:SS`.
pub fn format_campaign_igt(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "00:00:00".to_owned();
    }
    let total_s = (secs + 1e-6).floor() as u64;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Formats an integer score with comma thousands separators (e.g. `148,250`).
pub fn format_score_commas(score: i32) -> String {
    let neg = score < 0;
    let digits = i64::from(score).unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + usize::from(neg));
    if neg {
        out.push('-');
    }
    let len = digits.len();
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// How long an in-game collectible/secret stat-update popup remains visible.
pub const STAT_POPUP_LIFETIME_SECS: f32 = 4.4;

/// Active in-game stat-update notification card (Matuvu, Secret, Tribelle, Cage).
#[derive(Debug, Clone)]
pub struct StatPopup {
    pub event: StatUpdateEvent,
    pub spawned: Instant,
    /// Optional stagger delay in seconds when multiple discoveries fire on the same tick.
    pub delay_secs: f32,
}

impl StatPopup {
    pub fn is_expired(&self) -> bool {
        self.spawned.elapsed().as_secs_f32() >= self.delay_secs + STAT_POPUP_LIFETIME_SECS
    }
}

/// Decoded RGBA texture for a script-driven 2D HUD sprite (`LaunchAGO(125)`).
pub struct HudSpriteImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Draws gameplay HUD, script `JffTxt` overlays, save toast, cutscene skip
/// prompt, and screen fade. When `classic` is `Some`, renders the authentic
/// 2003 Rayman 3 HUD sprites (`ago_lifebar.gf`, `ago_score2.gf`, `score.gf`,
/// `medaillon_sm.gf`) instead of the Remastered HUD.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    painter: &egui::Painter,
    screen: Rect,
    hud: &HudSnapshot,
    playing: bool,
    cinemascope: bool,
    saved_toast_alpha: f32,
    skip_hint: Option<(bool, &str)>,
    fp_zoom: Option<f32>,
    sprite_textures: &HashMap<Ptr, egui::TextureHandle>,
    view_proj: Option<Mat4>,
    classic: Option<(&ClassicHudTextures, &ClassicHudAnim)>,
    lang: Language,
    opts: &HudOptions,
) {
    let hud_frame = hud_safe_rect(screen, opts.safe_zone);

    // 0. Floating 3D world-space score popups (`LaunchAGO(10027)`) projected to full screen.
    if let Some(vp) = view_proj {
        if !hud.score_popups.is_empty() {
            if let Some((ctex, _)) = classic {
                hud_classic::draw_classic_score_popups(painter, screen, hud, vp, ctex);
            } else {
                draw_score_popups(painter, screen, hud, vp);
            }
        }
    }

    // 1. Gameplay status bars (only while playing and not in a letterboxed cutscene).
    if playing && !cinemascope {
        if let (Some(reticle), Some(vp)) = (hud.turret_reticle, view_proj) {
            draw_turret_reticle(painter, screen, reticle, vp);
        }
        if let Some((ctex, canim)) = classic {
            hud_classic::draw_classic_gameplay_hud(painter, hud_frame, hud, canim, ctex);
        } else {
            draw_health_bar(painter, hud_frame, hud, lang);
            draw_powerup_bar(painter, hud_frame, hud, lang);
            if hud.boss_name.is_none() {
                draw_bonus_gauge(painter, hud_frame, hud);
            }
            draw_boss_bar(painter, hud_frame, hud, lang);
            draw_score_and_cages(painter, hud_frame, hud, lang);
        }
        if let Some(sr) = &opts.speedrun {
            draw_speedrun_overlay(painter, hud_frame, hud, sr, classic.is_some(), lang);
        }
    }

    // 1b. Cutscene score & combo meter tutorial (`LaunchAGO(10028/10029)` —
    // shown during cinemascope or when scaled up for Murfy's combo tutorial in
    // `intro_15`; during normal play `draw_score_and_cages` renders the HUD).
    let safe = safe_16_9_rect(screen);
    if let Some(combo) = hud.cine_combo_hud {
        if cinemascope || combo.scale > 22.0 {
            if let Some((ctex, _)) = classic {
                hud_classic::draw_classic_cine_combo_hud(painter, screen, safe, combo, ctex);
            } else {
                draw_cine_combo_hud(painter, screen, combo, lang);
            }
        }
    }

    // 2. Script-driven 2D HUD sprites (`LaunchAGO(125)`) and `JffTxt_Affiche`
    // text overlays (mapped onto a centered 16:9 safe frame).
    for s in &hud.sprites {
        if s.alpha <= 0.01 {
            continue;
        }
        // When our crisp widescreen first-person zoom meter is active, suppress
        // `StdCamer`'s legacy 4:3 blue slider bar (slot -110).
        if fp_zoom.is_some() && s.slot == -110 {
            continue;
        }
        // Do not clamp percentage coords: scripts slide sprites in/out from off-screen
        // (e.g. `GlobalActorModel.rule[6..7]` cage medallion) and swap min/max to
        // mirror UV quadrants (`x0 > x1` or `y0 > y1`).
        let full_screen = s.min_pct[0] <= 0.5 && s.min_pct[1] <= 0.5 && s.max_pct[0] >= 99.5 && s.max_pct[1] >= 99.5;
        let frame = if full_screen { screen } else { safe };
        let x0 = frame.min.x + (s.min_pct[0] / 100.0) * frame.width();
        let y0 = frame.min.y + (s.min_pct[1] / 100.0) * frame.height();
        let x1 = frame.min.x + (s.max_pct[0] / 100.0) * frame.width();
        let y1 = frame.min.y + (s.max_pct[1] / 100.0) * frame.height();
        let rect = Rect::from_two_pos(Pos2::new(x0, y0), Pos2::new(x1, y1));
        if rect.width() < 1.5 || rect.height() < 1.5 || !rect.intersects(screen) {
            continue;
        }
        if let Some(tex) = s.material.and_then(|p| sprite_textures.get(&p)) {
            let (u0, u1) = if x0 <= x1 { (0.0, 1.0) } else { (1.0, 0.0) };
            let (v0, v1) = if y0 <= y1 { (0.0, 1.0) } else { (1.0, 0.0) };
            let a = (s.alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            let color = Color32::from_rgba_unmultiplied(255, 255, 255, a);
            let mut mesh = Mesh::with_texture(tex.id());
            mesh.vertices.push(EguiVertex { pos: rect.left_top(), uv: Pos2::new(u0, v0), color });
            mesh.vertices.push(EguiVertex { pos: rect.right_top(), uv: Pos2::new(u1, v0), color });
            mesh.vertices.push(EguiVertex { pos: rect.right_bottom(), uv: Pos2::new(u1, v1), color });
            mesh.vertices.push(EguiVertex { pos: rect.left_bottom(), uv: Pos2::new(u0, v1), color });
            mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(mesh));
        } else if s.material.is_none() {
            let a = (s.alpha * 185.0).round().clamp(0.0, 220.0) as u8;
            painter.rect_filled(rect, CornerRadius::same(12), Color32::from_rgba_unmultiplied(16, 12, 32, a));
        }
    }

    if !hud.texts.is_empty() {
        for t in &hud.texts {
            // Suppress `StdCamer`'s legacy 4:3 `-`, `+`, and `xN.N` zoom labels
            // (slots 3, 4, 5) while our centered zoom meter is shown.
            if fp_zoom.is_some() && matches!(t.slot, 3 | 4 | 5) {
                continue;
            }
            let x = safe.min.x + (t.pos[0] / 1000.0).clamp(0.03, 0.97) * safe.width();
            let y = safe.min.y + (t.pos[1] / 1000.0).clamp(0.05, 0.95) * safe.height();
            let align = match t.align {
                TextAlign::Left => Align2::LEFT_CENTER,
                TextAlign::Center => Align2::CENTER_CENTER,
                TextAlign::Right => Align2::RIGHT_CENTER,
            };
            // Rayman 3 passes sizes around 10..40 in `pos.z`; scale gently so
            // both 10pt menu labels and 38pt subtitles stay crisp.
            let norm_size = if t.size > 20.0 { t.size * 0.55 } else { t.size * 1.4 };
            let px = (norm_size * (safe.height() / 540.0)).clamp(15.0, 34.0);
            let a = (t.alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            let color = Color32::from_rgba_unmultiplied(t.color[0], t.color[1], t.color[2], a);
            let shadow = Color32::from_rgba_unmultiplied(8, 6, 16, (a as f32 * 0.85) as u8);
            let font = if px >= 25.0 { display(px) } else { semibold(px) };
            painter.text(Pos2::new(x + 2.0, y + 2.0), align, &t.text, font.clone(), shadow);
            painter.text(Pos2::new(x, y), align, &t.text, font, color);
        }
    }

    if let Some(zoom) = fp_zoom {
        if let Some((ctex, _)) = classic {
            hud_classic::draw_classic_fp_zoom_meter(painter, hud_frame, zoom, &ctex.lifebar);
        } else {
            draw_fp_zoom_meter(painter, hud_frame, zoom);
        }
    }

    // 3. Subtle save indicator toast in the bottom-right corner of the HUD safe frame.
    let mut bottom_right_y = hud_frame.max.y - 46.0;
    if saved_toast_alpha > 0.01 {
        let a = (saved_toast_alpha.clamp(0.0, 1.0) * 235.0) as u8;
        let bg = Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), (a as f32 * 0.8) as u8);
        let fg = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), a);
        let saved_lbl = t(
            lang,
            "Progress saved",
            "Progression sauvegardée",
            "Progreso guardado",
            "Progressi salvati",
            "Fortschritt gespeichert",
        );
        let galley = painter.layout_no_wrap(saved_lbl.to_owned(), body(13.0), fg);
        let pill_w = (galley.size().x + 28.0).max(148.0);
        let pill = Rect::from_min_size(Pos2::new(hud_frame.max.x - pill_w - 20.0, bottom_right_y), Vec2::new(pill_w, 28.0));
        painter.rect_filled(pill, CornerRadius::same(14), bg);
        painter.text(pill.center(), Align2::CENTER_CENTER, saved_lbl, body(13.0), fg);
        bottom_right_y -= 36.0;
    }

    // 3b. Cutscene / intro flight skip prompt.
    if let Some((skipping, prompt)) = skip_hint {
        let label = if skipping {
            t(lang, "Skipping…", "Passage…", "Saltando…", "Salto…", "Überspringe…")
        } else {
            prompt
        };
        let galley = painter.layout_no_wrap(label.to_owned(), semibold(12.5), MIST);
        let width = (galley.size().x + 28.0).max(112.0);
        let bg = if skipping {
            Color32::from_rgba_unmultiplied(44, 28, 72, 225)
        } else {
            Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), 195)
        };
        let fg = if skipping { ACCENT } else { MIST };
        let border = if skipping {
            Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 180)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 50)
        };
        let pill = Rect::from_min_size(Pos2::new(hud_frame.max.x - width - 20.0, bottom_right_y), Vec2::new(width, 28.0));
        painter.rect_filled(pill, CornerRadius::same(14), bg);
        painter.rect_stroke(pill, CornerRadius::same(14), Stroke::new(1.0, border), egui::StrokeKind::Inside);
        painter.text(pill.center(), Align2::CENTER_CENTER, label, semibold(12.5), fg);
    }

    // 4. Full-screen fade veil (`LaunchAGO(262)`).
    if hud.screen_fade > 0.005 {
        let a = (hud.screen_fade.clamp(0.0, 1.0) * 255.0) as u8;
        painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, a));
    }
}

fn safe_16_9_rect(screen: Rect) -> Rect {
    let target_aspect = 16.0 / 9.0;
    let cur_aspect = screen.width() / screen.height().max(1.0);
    if cur_aspect > target_aspect {
        let w = screen.height() * target_aspect;
        let x0 = screen.center().x - w * 0.5;
        Rect::from_min_size(Pos2::new(x0, screen.min.y), Vec2::new(w, screen.height()))
    } else {
        screen
    }
}

fn draw_cine_combo_hud(painter: &egui::Painter, screen: Rect, combo: CineComboHud, lang: Language) {
    let safe = safe_16_9_rect(screen);
    let scale = (combo.scale / 20.0).clamp(0.65, 2.5);
    let w = 248.0 * scale;
    let h = if combo.combo_active { 62.0 * scale } else { 44.0 * scale };
    let x = safe.min.x + (combo.x_pct / 100.0).clamp(0.02, 0.92) * safe.width();
    let y = safe.min.y + (combo.y_pct / 100.0).clamp(0.04, 0.88) * safe.height();
    let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));

    let bg = Color32::from_rgba_unmultiplied(20, 14, 38, 220);
    let border = if combo.flash > 0.05 || combo.pulsing || combo.combo_active {
        Color32::from_rgba_unmultiplied(255, 214, 96, 225)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 55)
    };
    let rounding = CornerRadius::same((12.0 * scale).round().clamp(8.0, 24.0) as u8);
    painter.rect_filled(card, rounding, bg);
    painter.rect_stroke(card, rounding, Stroke::new(if combo.pulsing { 2.5 } else { 1.5 }, border), egui::StrokeKind::Inside);

    let pad_x = 12.0 * scale;
    let score_lbl = t(lang, "SCORE", "SCORE", "PUNTOS", "PUNTI", "PUNKTE");
    let combo_lbl = t(lang, "COMBO", "COMBO", "COMBO", "COMBO", "KOMBO");
    painter.text(
        Pos2::new(card.min.x + pad_x, card.min.y + 13.0 * scale),
        Align2::LEFT_CENTER,
        score_lbl,
        semibold((11.0 * scale).clamp(11.0, 22.0)),
        LILAC,
    );
    let score_col = if combo.flash > 0.15 {
        Color32::from_rgb(255, 240, 160)
    } else {
        ACCENT
    };
    painter.text(
        Pos2::new(card.max.x - pad_x, card.min.y + 13.0 * scale),
        Align2::RIGHT_CENTER,
        format!("{}", combo.score.round() as i32),
        semibold((15.0 * scale).clamp(15.0, 30.0)),
        score_col,
    );

    let bar_y0 = card.min.y + 27.0 * scale;
    let bar_y1 = card.min.y + 38.0 * scale;
    let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + pad_x, bar_y0), Pos2::new(card.max.x - pad_x, bar_y1));
    let inner_r = CornerRadius::same((5.0 * scale).round().clamp(4.0, 12.0) as u8);
    painter.rect_filled(bar_bg, inner_r, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
    let fill_ratio = if combo.combo_active { combo.combo_fill.clamp(0.0, 1.0) } else { 0.0 };
    if fill_ratio > 0.0 {
        let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * fill_ratio, bar_bg.max.y));
        let col = if combo.flash > 0.2 {
            Color32::from_rgb(255, 244, 150)
        } else {
            Color32::from_rgb(255, 186, 56)
        };
        painter.rect_filled(fill, inner_r, col);
    }

    if combo.combo_active {
        let badge = if combo.combo_points > 0.5 {
            format!("{combo_lbl}  +{}", combo.combo_points.round() as i32)
        } else {
            combo_lbl.to_owned()
        };
        painter.text(
            Pos2::new(card.center().x, card.max.y - 11.0 * scale),
            Align2::CENTER_CENTER,
            badge,
            semibold((12.0 * scale).clamp(12.0, 24.0)),
            Color32::from_rgb(255, 214, 96),
        );
    }
}

fn draw_health_bar(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot, lang: Language) {
    if hud.hp_max <= 0 {
        return;
    }
    let ratio = (hud.hp as f32 / hud.hp_max as f32).clamp(0.0, 1.0);
    let pad = 22.0;
    // Scale bar width with `hp_max` (just like Rayman 3's extending lifebar:
    // base 40 HP -> 196px, extending +18px per +10 max HP cage upgrade).
    let ext_steps = ((hud.hp_max.max(40) - 40) as f32 / 10.0).clamp(0.0, 10.0);
    let card_w = (196.0 + ext_steps * 18.0).min(screen.width() * 0.36);
    let card = Rect::from_min_size(Pos2::new(screen.min.x + pad, screen.min.y + pad), Vec2::new(card_w, 44.0));
    let bg = if hud.hp_extending {
        Color32::from_rgba_unmultiplied(24, 34, 42, 220)
    } else {
        Color32::from_rgba_unmultiplied(18, 14, 34, 195)
    };
    let border_col = if hud.hp_extending {
        Color32::from_rgba_unmultiplied(255, 224, 108, 235)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 28)
    };
    painter.rect_filled(card, CornerRadius::same(12), bg);
    painter.rect_stroke(
        card,
        CornerRadius::same(12),
        Stroke::new(if hud.hp_extending { 2.0 } else { 1.0 }, border_col),
        egui::StrokeKind::Inside,
    );

    let (title, title_col) = if hud.hp_extending {
        (
            t(
                lang,
                "LIFE EXTENDED!",
                "VIE AUGMENTÉE !",
                "¡VIDA AMPLIADA!",
                "VITA ESTESA!",
                "LEBEN ERWEITERT!",
            ),
            Color32::from_rgb(255, 226, 112),
        )
    } else {
        (t(lang, "HEALTH", "SANTÉ", "SALUD", "SALUTE", "LEBEN"), LILAC)
    };
    painter.text(
        Pos2::new(card.min.x + 12.0, card.min.y + 11.0),
        Align2::LEFT_CENTER,
        title,
        semibold(11.0),
        title_col,
    );
    painter.text(
        Pos2::new(card.max.x - 12.0, card.min.y + 11.0),
        Align2::RIGHT_CENTER,
        format!("{}/{}", hud.hp.max(0), hud.hp_max),
        semibold(12.0),
        if hud.hp_extending { Color32::from_rgb(165, 255, 196) } else { MIST },
    );

    let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + 12.0, card.min.y + 24.0), Pos2::new(card.max.x - 12.0, card.max.y - 9.0));
    painter.rect_filled(bar_bg, CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 24));
    if ratio > 0.0 {
        let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * ratio, bar_bg.max.y));
        let col = if hud.hp_extending {
            Color32::from_rgb(122, 248, 168)
        } else if ratio > 0.55 {
            Color32::from_rgb(76, 214, 142)
        } else if ratio > 0.25 {
            Color32::from_rgb(245, 189, 66)
        } else {
            BERRY
        };
        painter.rect_filled(fill, CornerRadius::same(5), col);
    }
}

fn draw_powerup_bar(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot, lang: Language) {
    let Some(kind) = hud.powerup_kind else { return };
    if hud.powerup_fill <= 0.001 {
        return;
    }
    let (label, accent) = match kind {
        0 => (
            t(lang, "VORTEX", "TOURBILLON", "TORBELLINO", "VORTICE", "WIRBELWIND"),
            Color32::from_rgb(76, 224, 132),
        ),
        1 => (
            t(lang, "THROTTLE COPTER", "HÉLICE", "HELICÓPTERO", "ELICOTTERO", "HELIKOPTER"),
            Color32::from_rgb(252, 174, 48),
        ),
        2 => (
            t(lang, "LOCKJAW", "GRAPPIN", "GARRA", "CHELA", "KLAMMERFAUST"),
            Color32::from_rgb(76, 172, 255),
        ),
        3 => (
            t(lang, "SHOCK ROCKET", "ROQUETTE", "COHETE", "RAZZO", "SCHOCKRAKETE"),
            Color32::from_rgb(255, 118, 44),
        ),
        4 => (
            t(lang, "HEAVY METAL FIST", "POING DE FER", "PUÑO DE HIERRO", "PUGNO DI FERRO", "EISENFAUST"),
            Color32::from_rgb(236, 78, 82),
        ),
        _ => (t(lang, "POWERUP", "POUVOIR", "PODER", "POTERE", "POWER-UP"), ACCENT),
    };
    let ratio = hud.powerup_fill.clamp(0.0, 1.0);
    let pad = 22.0;
    let y = if hud.hp_max > 0 { screen.min.y + pad + 52.0 } else { screen.min.y + pad };
    let card = Rect::from_min_size(Pos2::new(screen.min.x + pad, y), Vec2::new(236.0, 44.0));
    painter.rect_filled(card, CornerRadius::same(12), Color32::from_rgba_unmultiplied(18, 14, 34, 200));
    let border = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), if ratio < 0.25 { 225 } else { 135 });
    painter.rect_stroke(card, CornerRadius::same(12), Stroke::new(1.25, border), egui::StrokeKind::Inside);

    painter.text(
        Pos2::new(card.min.x + 12.0, card.min.y + 11.0),
        Align2::LEFT_CENTER,
        label,
        semibold(10.5),
        accent,
    );
    painter.text(
        Pos2::new(card.max.x - 12.0, card.min.y + 11.0),
        Align2::RIGHT_CENTER,
        format!("{:.1}s", hud.powerup_remaining_secs.max(0.0)),
        semibold(12.0),
        if ratio < 0.25 { Color32::from_rgb(255, 136, 112) } else { MIST },
    );

    let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + 12.0, card.min.y + 24.0), Pos2::new(card.max.x - 12.0, card.max.y - 9.0));
    painter.rect_filled(bar_bg, CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 24));
    let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * ratio, bar_bg.max.y));
    painter.rect_filled(fill, CornerRadius::same(5), accent);
}

fn draw_boss_bar(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot, lang: Language) {
    let Some(raw_name) = &hud.boss_name else { return };
    if hud.boss_hp_max <= 0 || hud.boss_hp <= 0 {
        return;
    }
    let name: &str = match raw_name.as_str() {
        "Master Kaag" => t(lang, "Master Kaag", "Maître Kaag", "Maestro Kaag", "Maestro Kaag", "Meister Kaag"),
        "Count Razoff" => t(lang, "Count Razoff", "Comte Razoff", "Conde Razoff", "Conte Razoff", "Graf Razoff"),
        "Hoodlum Airship" => t(
            lang,
            "Hoodlum Airship",
            "Dirigeable Hoodlum",
            "Dirigible Hoodlum",
            "Dirigibile Hoodlum",
            "Hoodlum-Luftschiff",
        ),
        other => other,
    };
    let ratio = (hud.boss_hp as f32 / hud.boss_hp_max as f32).clamp(0.0, 1.0);
    let w = (screen.width() * 0.34).clamp(280.0, 420.0);
    let cx = screen.center().x;
    let name_y = screen.min.y + 24.0;

    // Boss name cleanly centered on top of the bar with crisp dark shadow for readability.
    let font = display(18.0);
    let shadow_col = Color32::from_rgba_unmultiplied(12, 6, 18, 225);
    for (dx, dy) in [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.4), (1.0, 1.4)] {
        painter.text(Pos2::new(cx + dx, name_y + dy), Align2::CENTER_CENTER, name, font.clone(), shadow_col);
    }
    painter.text(Pos2::new(cx, name_y), Align2::CENTER_CENTER, name, font, Color32::from_rgb(255, 236, 198));

    // Recessed boss health bar frame directly beneath the boss name.
    let frame = Rect::from_min_size(Pos2::new(cx - w * 0.5, name_y + 15.0), Vec2::new(w, 16.0));
    painter.rect_filled(frame, CornerRadius::same(8), Color32::from_rgba_unmultiplied(22, 10, 24, 215));
    painter.rect_stroke(
        frame,
        CornerRadius::same(8),
        Stroke::new(1.25, Color32::from_rgba_unmultiplied(238, 174, 96, 145)),
        egui::StrokeKind::Inside,
    );

    let bar_bg = frame.shrink2(Vec2::new(3.0, 3.0));
    painter.rect_filled(bar_bg, CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    if ratio > 0.0 {
        let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * ratio, bar_bg.max.y));
        painter.rect_filled(fill, CornerRadius::same(5), Color32::from_rgb(214, 46, 68));
        // Subtle glossy upper highlight sheen along the health fill.
        let gloss = Rect::from_min_max(
            fill.min + Vec2::new(1.0, 1.0),
            Pos2::new((fill.max.x - 1.0).max(fill.min.x + 1.0), fill.min.y + fill.height() * 0.42),
        );
        if gloss.width() > 2.0 {
            painter.rect_filled(gloss, CornerRadius::same(3), Color32::from_rgba_unmultiplied(255, 196, 188, 72));
        }
    }
}

fn draw_score_popups(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot, view_proj: Mat4) {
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
        // Smooth fade-in over first 8% and fade-out over final 35% of life.
        let alpha = ((t / 0.08).min(1.0) * ((1.0 - t) / 0.35).min(1.0)).clamp(0.0, 1.0);
        let a = (alpha * 255.0).round() as u8;
        if a < 4 {
            continue;
        }
        // Bold elastic pop-in scale so floating gem scores are immediately legible.
        let pop = if t < 0.14 { 0.88 + (t / 0.14) * 0.28 } else { 1.16 - ((t - 0.14) / 0.22).min(1.0) * 0.14 };
        let base_px = if popup.points >= 100 { 46.0 } else if popup.points >= 30 { 40.0 } else { 34.0 };
        let font = display((base_px * pop).clamp(28.0, 56.0));
        let label = if popup.points > 0 { format!("+{}", popup.points) } else { format!("{}", popup.points) };

        let fg = if popup.points >= 100 {
            Color32::from_rgba_unmultiplied(255, 168, 72, a)
        } else if popup.points >= 30 {
            Color32::from_rgba_unmultiplied(255, 224, 92, a)
        } else {
            Color32::from_rgba_unmultiplied(255, 242, 136, a)
        };
        let outline = Color32::from_rgba_unmultiplied(16, 8, 26, ((alpha * 0.95) * 255.0) as u8);
        let pos = Pos2::new(sx, sy);
        for (dx, dy) in [
            (-2.5, 0.0),
            (2.5, 0.0),
            (0.0, -2.5),
            (0.0, 2.5),
            (-1.8, -1.8),
            (1.8, -1.8),
            (-1.8, 1.8),
            (1.8, 1.8),
            (2.5, 3.5),
        ] {
            painter.text(Pos2::new(pos.x + dx, pos.y + dy), Align2::CENTER_CENTER, &label, font.clone(), outline);
        }
        painter.text(pos, Align2::CENTER_CENTER, &label, font, fg);
    }
}

fn draw_score_and_cages(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot, lang: Language) {
    let pad = 22.0;
    let w = 196.0;
    let show_combo = hud.combo_active || hud.combo_points > 0;
    let h = if show_combo { 84.0 } else { 48.0 };
    let card = Rect::from_min_size(Pos2::new(screen.max.x - pad - w, screen.min.y + pad), Vec2::new(w, h));
    painter.rect_filled(card, CornerRadius::same(12), Color32::from_rgba_unmultiplied(18, 14, 34, 198));
    let border = if show_combo {
        Color32::from_rgba_unmultiplied(255, 206, 72, 210)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 28)
    };
    painter.rect_stroke(card, CornerRadius::same(12), Stroke::new(if show_combo { 1.5 } else { 1.0 }, border), egui::StrokeKind::Inside);

    painter.text(
        Pos2::new(card.min.x + 12.0, card.min.y + 14.0),
        Align2::LEFT_CENTER,
        t(lang, "SCORE", "SCORE", "PUNTOS", "PUNTI", "PUNKTE"),
        semibold(11.0),
        LILAC,
    );
    painter.text(
        Pos2::new(card.max.x - 12.0, card.min.y + 14.0),
        Align2::RIGHT_CENTER,
        format!("{}", hud.score_total),
        semibold(16.0),
        ACCENT,
    );

    painter.text(
        Pos2::new(card.min.x + 12.0, card.min.y + 34.0),
        Align2::LEFT_CENTER,
        t(lang, "CAGES", "CAGES", "JAULAS", "GABBIE", "KÄFIGE"),
        semibold(11.0),
        LILAC,
    );
    painter.text(
        Pos2::new(card.max.x - 12.0, card.min.y + 34.0),
        Align2::RIGHT_CENTER,
        format!("{}", hud.cages_total),
        semibold(14.0),
        MIST,
    );

    if show_combo {
        let gold = Color32::from_rgb(255, 214, 84);
        painter.text(
            Pos2::new(card.min.x + 12.0, card.min.y + 55.0),
            Align2::LEFT_CENTER,
            t(lang, "COMBO", "COMBO", "COMBO", "COMBO", "KOMBO"),
            semibold(11.5),
            gold,
        );
        let right_text = if hud.combo_points > 0 {
            format!("+{}", hud.combo_points)
        } else {
            t(lang, "CHAIN!", "CHAÎNE !", "¡CADENA!", "CATENA!", "KETTE!").to_owned()
        };
        painter.text(
            Pos2::new(card.max.x - 12.0, card.min.y + 55.0),
            Align2::RIGHT_CENTER,
            right_text,
            semibold(14.0),
            Color32::from_rgb(255, 238, 132),
        );

        let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + 12.0, card.min.y + 67.0), Pos2::new(card.max.x - 12.0, card.max.y - 8.0));
        painter.rect_filled(bar_bg, CornerRadius::same(4), Color32::from_rgba_unmultiplied(255, 255, 255, 28));
        let fill_ratio = hud.combo_fill.clamp(0.0, 1.0);
        if fill_ratio > 0.0 {
            let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * fill_ratio, bar_bg.max.y));
            let col = if fill_ratio > 0.30 {
                Color32::from_rgb(255, 196, 56)
            } else {
                Color32::from_rgb(255, 108, 64)
            };
            painter.rect_filled(fill, CornerRadius::same(4), col);
        }
    }
}

/// Compact Score-Attack / Speedrun HUD panel showing Stage IGT, Total Run IGT,
/// Stage Score, and a precision live Combo Timer bar. Anchored cleanly in the
/// top-left column beneath Health/Powerup (Modern HUD) or Score/Combo (Classic
/// 2003 HUD) so it never overlaps any corner HUD, FPS pill, or stat toast.
fn draw_speedrun_overlay(
    painter: &egui::Painter,
    hud_frame: Rect,
    hud: &HudSnapshot,
    sr: &SpeedrunHudInfo,
    classic_hud: bool,
    lang: Language,
) {
    let w = 236.0f32.min((hud_frame.width() - 44.0).max(180.0));
    let h = 114.0f32;
    let (x, raw_y) = if classic_hud {
        let s = (hud_frame.height() / 720.0).clamp(0.75, 2.15);
        let show_combo = hud.combo_active || hud.combo_points > 0;
        let y_off = if show_combo { 156.0 * s } else { 104.0 * s };
        (hud_frame.min.x + 20.0 * s, hud_frame.min.y + y_off)
    } else {
        let pad = 22.0;
        let has_health = hud.hp_max > 0;
        let has_powerup = hud.powerup_kind.is_some() && hud.powerup_fill > 0.001;
        let mut y_off = pad;
        if has_health {
            y_off += 52.0;
        }
        if has_powerup {
            y_off += 52.0;
        }
        (hud_frame.min.x + pad, hud_frame.min.y + y_off)
    };
    let y = raw_y.min((hud_frame.max.y - h - 16.0).max(hud_frame.min.y + 12.0));
    let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));

    let fill_ratio = hud.combo_fill.clamp(0.0, 1.0);
    let combo_active = hud.combo_active;
    let combo_accent = if !combo_active {
        Color32::from_rgb(0x84, 0xe4, 0xff)
    } else if fill_ratio > 0.55 {
        EMERALD
    } else if fill_ratio > 0.25 {
        ACCENT
    } else {
        Color32::from_rgb(255, 108, 72)
    };

    painter.rect_filled(card, CornerRadius::same(12), Color32::from_rgba_unmultiplied(16, 12, 30, 212));
    let border_col = if combo_active {
        Color32::from_rgba_unmultiplied(combo_accent.r(), combo_accent.g(), combo_accent.b(), 205)
    } else {
        Color32::from_rgba_unmultiplied(140, 170, 255, 76)
    };
    painter.rect_stroke(
        card,
        CornerRadius::same(12),
        Stroke::new(if combo_active { 1.4 } else { 1.0 }, border_col),
        egui::StrokeKind::Inside,
    );

    // Crisp left vertical accent stripe matching active combo urgency or cool cyan idle state.
    let stripe = Rect::from_min_max(
        Pos2::new(card.min.x + 1.5, card.min.y + 9.0),
        Pos2::new(card.min.x + 5.0, card.max.y - 9.0),
    );
    painter.rect_filled(
        stripe,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(combo_accent.r(), combo_accent.g(), combo_accent.b(), if combo_active { 235 } else { 155 }),
    );

    let tx0 = card.min.x + 13.0;
    let tx1 = card.max.x - 12.0;
    let inner_w = (tx1 - tx0).max(80.0);

    // Header row: elided stage name (or "SPEEDRUN") + right-aligned "IGT" badge.
    let header_col = Color32::from_rgb(0x84, 0xe4, 0xff);
    let raw_title = if sr.stage_name.trim().is_empty() {
        "SPEEDRUN"
    } else {
        sr.stage_name.trim()
    };
    let max_title_w = (inner_w - 30.0).max(60.0);
    let mut title_str = raw_title.to_owned();
    let mut title_galley = painter.layout_no_wrap(title_str.clone(), semibold(10.5), header_col);
    while title_galley.size().x > max_title_w && title_str.chars().count() > 4 {
        title_str.pop();
        let cand = format!("{}…", title_str.trim_end());
        title_galley = painter.layout_no_wrap(cand, semibold(10.5), header_col);
        if title_galley.size().x <= max_title_w {
            break;
        }
    }
    let header_y = card.min.y + 14.0;
    painter.galley(
        Pos2::new(tx0, header_y - title_galley.size().y * 0.5),
        title_galley,
        header_col,
    );
    painter.text(
        Pos2::new(tx1, header_y),
        Align2::RIGHT_CENTER,
        "IGT",
        semibold(10.0),
        LILAC.gamma_multiply(0.85),
    );

    // Stage IGT (MM:SS.cc) on left, Total Run IGT (HH:MM:SS) on right.
    let label_y = card.min.y + 28.0;
    painter.text(
        Pos2::new(tx0, label_y),
        Align2::LEFT_CENTER,
        t(lang, "STAGE", "NIVEAU", "FASE", "LIVELLO", "ABSCHNITT"),
        semibold(9.0),
        LILAC,
    );
    painter.text(
        Pos2::new(tx1, label_y),
        Align2::RIGHT_CENTER,
        t(lang, "TOTAL", "TOTAL", "TOTAL", "TOTALE", "GESAMT"),
        semibold(9.0),
        LILAC,
    );

    let time_y = card.min.y + 42.5;
    painter.text(
        Pos2::new(tx0, time_y),
        Align2::LEFT_CENTER,
        format_stage_igt(sr.stage_time_secs),
        FontId::monospace(14.5),
        MIST,
    );
    painter.text(
        Pos2::new(tx1, time_y),
        Align2::RIGHT_CENTER,
        format_campaign_igt(sr.campaign_time_secs),
        FontId::monospace(13.0),
        Color32::from_rgb(0xc8, 0xc2, 0xe2),
    );

    // Subtle divider between timers and score/combo block.
    let div_y = card.min.y + 55.0;
    painter.line_segment(
        [Pos2::new(tx0, div_y), Pos2::new(tx1, div_y)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
    );

    // Stage score formatted with commas.
    let score_y = card.min.y + 68.5;
    painter.text(
        Pos2::new(tx0, score_y),
        Align2::LEFT_CENTER,
        t(lang, "STAGE SCORE", "SCORE NIVEAU", "PUNTOS FASE", "PUNTI LIVELLO", "LEVELPUNKTE"),
        semibold(10.0),
        LILAC,
    );
    painter.text(
        Pos2::new(tx1, score_y),
        Align2::RIGHT_CENTER,
        format_score_commas(hud.score_level),
        semibold(14.0),
        ACCENT,
    );

    // Live Combo Timer label + pending combo readout.
    let combo_y = card.min.y + 87.5;
    painter.text(
        Pos2::new(tx0, combo_y),
        Align2::LEFT_CENTER,
        t(lang, "COMBO TIMER", "CHRONO COMBO", "TIEMPO COMBO", "TIMER COMBO", "KOMBO-TIMER"),
        semibold(10.0),
        if combo_active { combo_accent } else { LILAC.gamma_multiply(0.70) },
    );
    let (combo_right, combo_right_col) = if combo_active {
        let text = if hud.combo_points > 0 {
            format!("+{}", format_score_commas(hud.combo_points))
        } else {
            t(lang, "ACTIVE", "ACTIF", "ACTIVO", "ATTIVO", "AKTIV").to_owned()
        };
        (text, combo_accent)
    } else {
        (
            t(lang, "IDLE", "INACTIF", "INACTIVO", "INATTIVO", "BEREIT").to_owned(),
            LILAC.gamma_multiply(0.55),
        )
    };
    painter.text(
        Pos2::new(tx1, combo_y),
        Align2::RIGHT_CENTER,
        combo_right,
        semibold(if combo_active { 12.0 } else { 10.0 }),
        combo_right_col,
    );

    // Precision Combo Timer Bar with quarter-mark reference ticks.
    let bar_rect = Rect::from_min_max(
        Pos2::new(tx0, card.min.y + 98.0),
        Pos2::new(tx1, card.min.y + 105.0),
    );
    painter.rect_filled(
        bar_rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(255, 255, 255, if combo_active { 28 } else { 16 }),
    );
    if combo_active && fill_ratio > 0.002 {
        let fill_w = (bar_rect.width() * fill_ratio).max(4.0).min(bar_rect.width());
        let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
        painter.rect_filled(fill_rect, CornerRadius::same(4), combo_accent);
        if fill_w > 6.0 {
            let cap = Rect::from_min_max(
                Pos2::new(fill_rect.max.x - 2.5, fill_rect.min.y + 1.0),
                Pos2::new(fill_rect.max.x - 0.5, fill_rect.max.y - 1.0),
            );
            painter.rect_filled(cap, CornerRadius::same(1), Color32::from_rgba_unmultiplied(255, 252, 236, 215));
        }
    }
    for step in 1..=3 {
        let tx = bar_rect.min.x + bar_rect.width() * (step as f32 * 0.25);
        painter.line_segment(
            [Pos2::new(tx, bar_rect.min.y + 1.0), Pos2::new(tx, bar_rect.max.y - 1.0)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(14, 10, 28, 125)),
        );
    }
}

/// Crisp, widescreen-aligned first-person telephoto zoom meter (1.0x .. 10.0x).
fn draw_fp_zoom_meter(painter: &egui::Painter, screen: Rect, zoom: f32) {
    let frac = ((zoom - 1.0) / 9.0).clamp(0.0, 1.0);
    let w = 290.0;
    let h = 44.0;
    let cx = screen.center().x;
    let y0 = screen.min.y + 22.0;
    let card = Rect::from_min_size(Pos2::new(cx - w * 0.5, y0), Vec2::new(w, h));

    painter.rect_filled(card, CornerRadius::same(12), Color32::from_rgba_unmultiplied(16, 14, 34, 205));
    painter.rect_stroke(
        card,
        CornerRadius::same(12),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(110, 175, 255, 115)),
        egui::StrokeKind::Inside,
    );

    let bar_y = card.min.y + 28.0;
    let bar_x0 = card.min.x + 30.0;
    let bar_x1 = card.max.x - 30.0;
    let bar_rect = Rect::from_min_max(Pos2::new(bar_x0, bar_y - 4.0), Pos2::new(bar_x1, bar_y + 4.0));

    // Top row: label on left, live zoom readout on right.
    painter.text(
        Pos2::new(bar_x0, card.min.y + 12.0),
        Align2::LEFT_CENTER,
        "ZOOM",
        semibold(10.5),
        LILAC,
    );
    painter.text(
        Pos2::new(bar_x1, card.min.y + 12.0),
        Align2::RIGHT_CENTER,
        format!("x{:.1}", zoom.clamp(1.0, 10.0)),
        semibold(13.0),
        Color32::from_rgb(142, 224, 255),
    );

    // Track, tick marks, active fill, and thumb indicator.
    painter.text(Pos2::new(card.min.x + 15.0, bar_y), Align2::CENTER_CENTER, "-", semibold(17.0), MIST);
    painter.text(Pos2::new(card.max.x - 15.0, bar_y), Align2::CENTER_CENTER, "+", semibold(16.0), MIST);
    painter.rect_filled(bar_rect, CornerRadius::same(4), Color32::from_rgba_unmultiplied(255, 255, 255, 34));

    // Subtle ticks at 2x..9x.
    for step in 1..9 {
        let tx = bar_x0 + (bar_x1 - bar_x0) * (step as f32 / 9.0);
        painter.line_segment(
            [Pos2::new(tx, bar_y - 3.0), Pos2::new(tx, bar_y + 3.0)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
        );
    }

    let thumb_x = bar_x0 + (bar_x1 - bar_x0) * frac;
    if frac > 0.002 {
        let fill = Rect::from_min_max(bar_rect.min, Pos2::new(thumb_x, bar_rect.max.y));
        painter.rect_filled(fill, CornerRadius::same(4), Color32::from_rgb(76, 178, 255));
    }
    painter.circle_filled(Pos2::new(thumb_x, bar_y), 6.0, Color32::from_rgb(225, 246, 255));
    painter.circle_stroke(Pos2::new(thumb_x, bar_y), 6.0, Stroke::new(1.5, Color32::from_rgb(42, 132, 232)));
}

/// Minigame timer/progress bar driven by `ZHT_BonusInterface`'s `LaunchAGO(5606)`.
fn draw_bonus_gauge(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot) {
    let Some(fill_ratio) = hud.bonus_gauge else { return };
    let ratio = fill_ratio.clamp(0.0, 1.0);
    let w = 240.0;
    let h = 34.0;
    let card = Rect::from_min_size(Pos2::new(screen.center().x - w * 0.5, screen.min.y + 22.0), Vec2::new(w, h));
    painter.rect_filled(card, CornerRadius::same(10), Color32::from_rgba_unmultiplied(18, 14, 34, 198));
    let accent = if ratio > 0.30 {
        Color32::from_rgb(255, 196, 56)
    } else {
        BERRY
    };
    painter.rect_stroke(
        card,
        CornerRadius::same(10),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 140)),
        egui::StrokeKind::Inside,
    );
    let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + 12.0, card.min.y + 12.0), Pos2::new(card.max.x - 12.0, card.max.y - 12.0));
    painter.rect_filled(bar_bg, CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 28));
    if ratio > 0.002 {
        let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * ratio, bar_bg.max.y));
        painter.rect_filled(fill, CornerRadius::same(5), accent);
    }
}

/// High-contrast Secret Finder directional guide pointing to the closest
/// uncollected Matuvu, Tribelle, Teensie Cage, or stage Secret:
/// - **Off-screen:** sleek dark-bordered arrow chevron clamped to the screen
///   border pointing directly toward the closest secret, paired with a dark
///   distance pill (`"Matuvu · 24m"`).
/// - **On-screen:** gently bobbing high-contrast downward chevron & pill above
///   the closest secret so it pops cleanly even over bright snow or sky.
pub fn draw_secret_finder_guides(
    painter: &egui::Painter,
    screen: Rect,
    targets: &[crate::render::outline::SecretFinderTarget],
    focus_pos: glam::Vec3,
    view_proj: Mat4,
    time: f32,
    lang: Language,
) {
    if targets.is_empty() {
        return;
    }
    let Some((closest, dist)) = targets
        .iter()
        .map(|t| (t, t.position.distance(focus_pos)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return;
    };

    let [r, g, b] = closest.kind.rgb();
    let accent = Color32::from_rgb(r, g, b);
    let dark_outline = Color32::from_rgba_unmultiplied(10, 6, 20, 242);
    let dark_fill = Color32::from_rgba_unmultiplied(14, 10, 26, 224);

    let world_pt = closest.position + glam::Vec3::Z * 0.85;
    let clip = view_proj * world_pt.extend(1.0);
    let behind = clip.w <= 0.05;
    let mut ndc = if !behind {
        clip.truncate() / clip.w
    } else {
        let inv_w = (-clip.w).max(0.05);
        glam::Vec3::new(-clip.x / inv_w, -clip.y / inv_w, 0.5)
    };
    let mut sx = screen.min.x + (ndc.x * 0.5 + 0.5) * screen.width();
    let mut sy = screen.min.y + (0.5 - ndc.y * 0.5) * screen.height();

    let safe_on = screen.shrink(46.0);
    let on_screen = !behind && ndc.z > 0.0 && ndc.z < 1.0 && safe_on.contains(Pos2::new(sx, sy));
    let meters = dist.round().max(1.0) as i32;
    let kind_label = match closest.kind {
        crate::render::outline::SecretFinderKind::Matuvu => "Matuvu",
        crate::render::outline::SecretFinderKind::Tribelle => "Tribelle",
        crate::render::outline::SecretFinderKind::Cage => t(
            lang,
            "Teensie Cage",
            "Cage de Ptizêtre",
            "Jaula de Diminuto",
            "Gabbia di Teens",
            "Kleinling-Käfig",
        ),
        crate::render::outline::SecretFinderKind::Secret => {
            t(lang, "Secret", "Secret", "Secreto", "Segreto", "Geheimnis")
        }
    };
    let left_lbl = t(lang, "left", "restants", "restantes", "rimasti", "übrig");
    let label = if targets.len() > 1 {
        format!("{kind_label} · {meters}m ({} {left_lbl})", targets.len())
    } else {
        format!("{kind_label} · {meters}m")
    };

    if on_screen {
        if dist < 2.2 {
            return;
        }
        let bob = (time * 4.2).sin() * 4.0;
        let tip = Pos2::new(sx, (sy - 26.0 + bob).clamp(screen.min.y + 52.0, screen.max.y - 36.0));
        // High-contrast downward chevron pointing right onto the closest secret.
        let tri = vec![
            tip,
            Pos2::new(tip.x - 11.0, tip.y - 16.0),
            Pos2::new(tip.x + 11.0, tip.y - 16.0),
        ];
        let outer = vec![
            Pos2::new(tip.x, tip.y + 3.5),
            Pos2::new(tip.x - 14.5, tip.y - 18.5),
            Pos2::new(tip.x + 14.5, tip.y - 18.5),
        ];
        painter.add(egui::Shape::convex_polygon(outer, dark_outline, Stroke::NONE));
        painter.add(egui::Shape::convex_polygon(tri, accent, Stroke::new(1.5, Color32::WHITE)));

        // Compact dark-backed pill label directly above the chevron.
        let font = semibold(12.0);
        let galley = painter.layout_no_wrap(label, font.clone(), Color32::WHITE);
        let pw = galley.size().x + 18.0;
        let ph = 22.0;
        let pill_x = (tip.x - pw * 0.5).clamp(screen.min.x + 14.0, screen.max.x - pw - 14.0);
        let pill_y = (tip.y - 23.0 - ph).max(screen.min.y + 12.0);
        let pill = Rect::from_min_size(Pos2::new(pill_x, pill_y), Vec2::new(pw, ph));
        painter.rect_filled(pill, CornerRadius::same(11), dark_fill);
        painter.rect_stroke(pill, CornerRadius::same(11), Stroke::new(1.5, accent), egui::StrokeKind::Inside);
        painter.galley(
            Pos2::new(pill.min.x + 9.0, pill.center().y - galley.size().y * 0.5),
            galley,
            Color32::WHITE,
        );
        return;
    }

    // Off-screen (or behind camera): clamp ray from screen center to edge inset.
    let center = screen.center();
    let mut dx = sx - center.x;
    let mut dy = sy - center.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        // Directly behind camera: point downward cleanly.
        ndc = glam::Vec3::new(0.0, -1.0, 0.5);
        dx = 0.0;
        dy = 1.0;
        let _ = ndc;
    } else {
        dx /= len;
        dy /= len;
    }
    let margin_x = 46.0;
    let margin_y = 52.0;
    let half_w = (screen.width() * 0.5 - margin_x).max(24.0);
    let half_h = (screen.height() * 0.5 - margin_y).max(24.0);
    let tx = if dx.abs() > 1e-4 { half_w / dx.abs() } else { f32::INFINITY };
    let ty = if dy.abs() > 1e-4 { half_h / dy.abs() } else { f32::INFINITY };
    let t = tx.min(ty);
    sx = center.x + dx * t;
    sy = center.y + dy * t;
    // Keep off-screen Secret Finder edge arrows & pills clear of the bottom-right lifebar
    // and superpower medallion so they never overlap Classic or Modern HUD elements.
    let hud_scale = (screen.height() / 720.0).clamp(0.85, 2.0);
    let br_keepout_x = screen.max.x - 360.0 * hud_scale;
    let br_keepout_y = screen.max.y - 140.0 * hud_scale;
    if sx > br_keepout_x && sy > br_keepout_y {
        if (sx - br_keepout_x) < (sy - br_keepout_y) {
            sx = br_keepout_x;
        } else {
            sy = br_keepout_y;
        }
    }

    let pulse = 1.0 + 0.10 * (time * 5.0).sin();
    let tip_len = 16.0 * pulse;
    let back_len = 11.0 * pulse;
    let wing = 11.5 * pulse;
    let perp_x = -dy;
    let perp_y = dx;

    let arrow_pts = |scale: f32| {
        vec![
            Pos2::new(sx + dx * tip_len * scale, sy + dy * tip_len * scale),
            Pos2::new(sx - dx * back_len * scale + perp_x * wing * scale, sy - dy * back_len * scale + perp_y * wing * scale),
            Pos2::new(sx - dx * (back_len * 0.42) * scale, sy - dy * (back_len * 0.42) * scale),
            Pos2::new(sx - dx * back_len * scale - perp_x * wing * scale, sy - dy * back_len * scale - perp_y * wing * scale),
        ]
    };
    let outer = arrow_pts(1.28);
    let inner = arrow_pts(1.0);
    painter.add(egui::Shape::convex_polygon(vec![outer[0], outer[1], outer[3]], dark_outline, Stroke::NONE));
    painter.add(egui::Shape::convex_polygon(vec![inner[0], inner[1], inner[2]], accent, Stroke::new(1.2, Color32::WHITE)));
    painter.add(egui::Shape::convex_polygon(vec![inner[0], inner[2], inner[3]], accent, Stroke::new(1.2, Color32::WHITE)));

    // Place the compact dark-backed label cleanly inward from the edge arrow.
    let font = semibold(12.0);
    let galley = painter.layout_no_wrap(label, font, Color32::WHITE);
    let pw = galley.size().x + 18.0;
    let ph = 22.0;
    let lx = (sx - dx * (pw * 0.5 + 24.0) - pw * 0.5).clamp(screen.min.x + 16.0, screen.max.x - pw - 16.0);
    let ly = (sy - dy * 30.0 - ph * 0.5).clamp(screen.min.y + 16.0, screen.max.y - ph - 16.0);
    let pill = Rect::from_min_size(Pos2::new(lx, ly), Vec2::new(pw, ph));
    painter.rect_filled(pill, CornerRadius::same(11), dark_fill);
    painter.rect_stroke(pill, CornerRadius::same(11), Stroke::new(1.5, accent), egui::StrokeKind::Inside);
    painter.galley(
        Pos2::new(pill.min.x + 9.0, pill.center().y - galley.size().y * 0.5),
        galley,
        Color32::WHITE,
    );
}

/// High-contrast 3D-projected aiming reticle for Upper Spire (`Tower_30`)'s
/// Armaguiddon rear turret (`Mic_mRazorFly.rule[2]`).
///
/// Tracks the gun barrel's exact world firing ray, blooms subtly with cannon
/// recoil, and highlights when an enemy shuttle enters the shot hit radius.
fn draw_turret_reticle(
    painter: &egui::Painter,
    screen: Rect,
    reticle: r3_sim::TurretReticle,
    view_proj: Mat4,
) {
    let clip = view_proj * reticle.aim_point.extend(1.0);
    if clip.w <= 0.05 {
        return;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z <= 0.0 || ndc.z >= 1.0 {
        return;
    }
    let sx = screen.min.x + (ndc.x * 0.5 + 0.5) * screen.width();
    let sy = screen.min.y + (0.5 - ndc.y * 0.5) * screen.height();
    let bounds = screen.shrink(28.0);
    let center = Pos2::new(sx.clamp(bounds.min.x, bounds.max.x), sy.clamp(bounds.min.y, bounds.max.y));

    let locked = reticle.target_locked;
    let recoil_px = reticle.recoil.clamp(0.0, 1.0) * 7.5;
    let outer_r = (if locked { 19.0 } else { 22.0 }) + recoil_px;
    let inner_gap = (if locked { 6.5 } else { 8.0 }) + recoil_px * 0.45;
    let tick_len = 8.5;

    let main_col = if locked {
        Color32::from_rgb(255, 96, 72)
    } else {
        Color32::from_rgb(255, 214, 92)
    };
    let glow_col = if locked {
        Color32::from_rgba_unmultiplied(255, 96, 72, 64)
    } else {
        Color32::from_rgba_unmultiplied(255, 214, 92, 46)
    };
    let shadow = Color32::from_rgba_unmultiplied(10, 6, 20, 210);
    let core_col = Color32::from_rgb(255, 252, 240);

    // Soft translucent halo for instant eye tracking across bright sky & explosions.
    painter.circle_stroke(center, outer_r, Stroke::new(5.0, glow_col));

    // Crisp outer target ring with dark outline for visibility over any background.
    painter.circle_stroke(center, outer_r, Stroke::new(3.6, shadow));
    painter.circle_stroke(center, outer_r, Stroke::new(1.8, main_col));

    // Four cardinal hairline ticks pointing inward toward the center pip.
    let dirs = [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)];
    for d in dirs {
        let p0 = center + d * inner_gap;
        let p1 = center + d * (inner_gap + tick_len);
        painter.line_segment([p0, p1], Stroke::new(3.8, shadow));
        painter.line_segment([p0, p1], Stroke::new(2.0, main_col));
    }

    // Four angled corner brackets around the outer perimeter (tighten on lock-on).
    let br_r = outer_r + 5.5;
    let br_arm = 6.5;
    for (sx_sign, sy_sign) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = center + Vec2::new(sx_sign * br_r * 0.72, sy_sign * br_r * 0.72);
        let h_end = corner + Vec2::new(-sx_sign * br_arm, 0.0);
        let v_end = corner + Vec2::new(0.0, -sy_sign * br_arm);
        for seg in [[corner, h_end], [corner, v_end]] {
            painter.line_segment(seg, Stroke::new(3.8, shadow));
            painter.line_segment(seg, Stroke::new(2.0, if locked { core_col } else { main_col }));
        }
    }

    // Center precision pip (matches the exact shot line).
    painter.circle_filled(center, 3.6, shadow);
    painter.circle_filled(center, 2.2, if locked { main_col } else { core_col });
}

/// Draws animated in-game stat-update popups (Matuvu spotted, Secret found,
/// Tribelle caught, Cage freed) neatly stacked on the upper-right below the
/// Score/Cages/Combo card so they never overlap health, zoom, FPS, or skip prompts.
pub fn draw_stat_popups(
    painter: &egui::Painter,
    screen: Rect,
    popups: &[StatPopup],
    hud: &HudSnapshot,
    playing: bool,
    cinemascope: bool,
    classic_hud: bool,
    lang: Language,
) {
    if popups.is_empty() {
        return;
    }
    let pad = 22.0;
    let card_w = 332.0f32.min((screen.width() - pad * 2.0).max(240.0));
    let card_h = 74.0;
    let gap = 10.0;

    // Anchor directly beneath the Score/Cages/Combo card (Remastered) or beneath the
    // compact Teensie medallion (Classic HUD), or cleanly below the FPS pill.
    let show_score_card = playing && !cinemascope;
    let combo_visible = hud.combo_active || hud.combo_points > 0;
    let mut y = screen.min.y + if show_score_card {
        if classic_hud {
            92.0
        } else if combo_visible {
            120.0
        } else {
            84.0
        }
    } else {
        48.0
    };

    for popup in popups {
        let elapsed = popup.spawned.elapsed().as_secs_f32() - popup.delay_secs;
        if elapsed < 0.0 || elapsed >= STAT_POPUP_LIFETIME_SECS {
            continue;
        }
        let fade_in = (elapsed / 0.24).clamp(0.0, 1.0);
        let ease_in = 1.0 - (1.0 - fade_in).powi(3);
        let fade_out = (1.0 - ((elapsed - (STAT_POPUP_LIFETIME_SECS - 0.72)).max(0.0) / 0.72)).clamp(0.0, 1.0);
        let alpha = (ease_in * fade_out).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let slide_in_x = (1.0 - ease_in) * 44.0;
        let slide_out_x = (1.0 - fade_out) * 20.0;
        let x = screen.max.x - pad - card_w + slide_in_x + slide_out_x;
        let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(card_w, card_h));

        let ev = &popup.event;
        let stage_complete = ev.stage_total > 0 && ev.stage_found >= ev.stage_total;
        let (headline, base_accent, plural) = match ev.kind {
            StatUpdateKind::Matuvu => (
                t(
                    lang,
                    "MATUVU SPOTTED",
                    "MATUVU REPÉRÉ",
                    "MATUVU AVISTADO",
                    "MATUVU AVVISTATO",
                    "MATUVU ENTDECKT",
                ),
                Color32::from_rgb(0x4c, 0xe0, 0xb3),
                t(lang, "Matuvus", "Matuvus", "Matuvus", "Matuvu", "Matuvus"),
            ),
            StatUpdateKind::Secret => (
                t(
                    lang,
                    "SECRET FOUND",
                    "SECRET DÉCOUVERT",
                    "SECRETO DESCUBIERTO",
                    "SEGRETO SCOPERTO",
                    "GEHEIMNIS ENTDECKT",
                ),
                Color32::from_rgb(0xff, 0x9b, 0x54),
                t(lang, "Secrets", "Secrets", "Secretos", "Segreti", "Geheimnisse"),
            ),
            StatUpdateKind::Tribelle => (
                t(
                    lang,
                    "TRIBELLE CAUGHT",
                    "TRIBELLE ATTRAPÉE",
                    "TRIBELLE ATRAPADA",
                    "TRIBELLE CATTURATA",
                    "TRIBELLE GEFANGEN",
                ),
                Color32::from_rgb(0xd8, 0x84, 0xff),
                t(lang, "Tribelles", "Tribelles", "Tribelles", "Tribelle", "Tribelles"),
            ),
            StatUpdateKind::Cage => (
                t(
                    lang,
                    "CAGE FREED",
                    "CAGE LIBÉRÉE",
                    "JAULA LIBERADA",
                    "GABBIA LIBERATA",
                    "KÄFIG BEFREIT",
                ),
                Color32::from_rgb(0xff, 0xc8, 0x45),
                t(lang, "Cages", "Cages", "Jaulas", "Gabbie", "Käfige"),
            ),
        };
        let accent = if stage_complete { EMERALD } else { base_accent };
        // Brief arrival highlight pulse over the first 0.75s.
        let flash = (1.0 - (elapsed / 0.75).clamp(0.0, 1.0)).powi(2);

        let a_bg = (224.0 * alpha).round() as u8;
        let bg = Color32::from_rgba_unmultiplied(18, 14, 34, a_bg);
        let border_alpha = ((0.55 + 0.45 * flash) * alpha).clamp(0.0, 1.0);
        let border = accent.gamma_multiply(border_alpha);

        // Soft outer arrival glow + glassmorphic card background.
        if flash > 0.02 {
            painter.rect_stroke(
                card.expand(2.5),
                CornerRadius::same(14),
                Stroke::new(3.5, accent.gamma_multiply(0.28 * flash * alpha)),
                egui::StrokeKind::Outside,
            );
        }
        painter.rect_filled(card, CornerRadius::same(12), bg);
        painter.rect_stroke(
            card,
            CornerRadius::same(12),
            Stroke::new(1.4 + 0.8 * flash, border),
            egui::StrokeKind::Inside,
        );

        // Crisp left vertical accent stripe.
        let stripe = Rect::from_min_max(
            Pos2::new(card.min.x + 1.0, card.min.y + 8.0),
            Pos2::new(card.min.x + 5.0, card.max.y - 8.0),
        );
        painter.rect_filled(stripe, CornerRadius::same(2), accent.gamma_multiply(0.95 * alpha));

        // Left circular/rounded vector emblem tile.
        let icon_rect = Rect::from_min_size(Pos2::new(card.min.x + 14.0, card.center().y - 19.0), Vec2::splat(38.0));
        painter.rect_filled(
            icon_rect,
            CornerRadius::same(10),
            base_accent.gamma_multiply(0.16 * alpha),
        );
        painter.rect_stroke(
            icon_rect,
            CornerRadius::same(10),
            Stroke::new(1.1, base_accent.gamma_multiply(0.55 * alpha)),
            egui::StrokeKind::Inside,
        );
        paint_stat_emblem(painter, icon_rect.center(), ev.kind, base_accent, alpha);

        // Text column bounds.
        let tx0 = icon_rect.max.x + 11.0;
        let tx1 = card.max.x - 13.0;

        // Top row: headline + right-aligned stage ratio pill (`1/2` or `2/2 ✓`).
        painter.text(
            Pos2::new(tx0, card.min.y + 18.0),
            Align2::LEFT_CENTER,
            headline,
            semibold(12.5),
            accent.gamma_multiply(alpha),
        );
        let pill_text = if stage_complete {
            format!("{}/{} ✓", ev.stage_found, ev.stage_total)
        } else {
            format!("{}/{}", ev.stage_found, ev.stage_total)
        };
        let pill_galley = painter.layout_no_wrap(pill_text, semibold(12.0), accent.gamma_multiply(alpha));
        let pill_w = pill_galley.size().x + 14.0;
        let pill_rect = Rect::from_min_size(
            Pos2::new(tx1 - pill_w, card.min.y + 9.0),
            Vec2::new(pill_w, 19.0),
        );
        painter.rect_filled(pill_rect, CornerRadius::same(6), accent.gamma_multiply(0.18 * alpha));
        painter.rect_stroke(
            pill_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, accent.gamma_multiply(0.55 * alpha)),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(
                pill_rect.center().x - pill_galley.size().x * 0.5,
                pill_rect.center().y - pill_galley.size().y * 0.5,
            ),
            pill_galley,
            accent.gamma_multiply(alpha),
        );

        // Middle row: stage title on left + overall campaign total on right (never overlaps).
        let stage_title = campaign::find_stage(&ev.stage_id)
            .map(|(_, _, st)| i18n::stage_title(st.id, st.title, lang))
            .unwrap_or(ev.stage_id.as_str());
        let all_found = t(lang, "All found", "Tous trouvés", "Todos hallados", "Tutti trovati", "Alle gefunden");
        let total_label = if stage_complete {
            format!("{all_found} · {}/{}", ev.campaign_found, ev.campaign_total)
        } else {
            format!("{}/{} {plural}", ev.campaign_found, ev.campaign_total)
        };
        let total_galley = painter.layout_no_wrap(total_label, body(11.5), LILAC.gamma_multiply(0.9 * alpha));
        let max_title_w = ((tx1 - tx0) - total_galley.size().x - 10.0).max(72.0);
        let mut title_display = stage_title.to_owned();
        let mut title_galley = painter.layout_no_wrap(
            title_display.clone(),
            semibold(13.0),
            MIST.gamma_multiply(0.95 * alpha),
        );
        while title_galley.size().x > max_title_w && title_display.chars().count() > 4 {
            title_display.pop();
            let candidate = format!("{}…", title_display.trim_end());
            title_galley = painter.layout_no_wrap(
                candidate.clone(),
                semibold(13.0),
                MIST.gamma_multiply(0.95 * alpha),
            );
            if title_galley.size().x <= max_title_w {
                break;
            }
        }
        let mid_y = card.min.y + 41.0;
        painter.galley(
            Pos2::new(tx0, mid_y - title_galley.size().y * 0.5),
            title_galley,
            MIST.gamma_multiply(0.95 * alpha),
        );
        painter.galley(
            Pos2::new(tx1 - total_galley.size().x, mid_y - total_galley.size().y * 0.5),
            total_galley,
            LILAC.gamma_multiply(0.9 * alpha),
        );

        // Bottom row: smoothly animated progress bar (`(found - 1)/total` -> `found/total`).
        let bar_rect = Rect::from_min_max(Pos2::new(tx0, card.max.y - 16.0), Pos2::new(tx1, card.max.y - 10.0));
        painter.rect_filled(
            bar_rect,
            CornerRadius::same(3),
            Color32::from_rgba_unmultiplied(255, 255, 255, (28.0 * alpha).round() as u8),
        );
        if ev.stage_total > 0 {
            let prev_frac = (ev.stage_found.saturating_sub(1) as f32 / ev.stage_total as f32).clamp(0.0, 1.0);
            let target_frac = (ev.stage_found as f32 / ev.stage_total as f32).clamp(0.0, 1.0);
            let bar_t = ((elapsed - 0.14) / 0.62).clamp(0.0, 1.0);
            let bar_ease = 1.0 - (1.0 - bar_t).powi(3);
            let cur_frac = prev_frac + (target_frac - prev_frac) * bar_ease;
            if cur_frac > 0.005 {
                let fill = Rect::from_min_max(
                    bar_rect.min,
                    Pos2::new(bar_rect.min.x + bar_rect.width() * cur_frac, bar_rect.max.y),
                );
                painter.rect_filled(fill, CornerRadius::same(3), accent.gamma_multiply(alpha));
            }
        }

        y += card_h + gap;
    }
}

/// Draws celebratory standalone Achievement Unlocked toasts cleanly centered near
/// the bottom of the screen (automatically skipped when RecompLauncher sends `quiet`).
#[allow(dead_code)]
pub fn draw_achievement_toasts(
    painter: &egui::Painter,
    screen: Rect,
    toasts: &[crate::achievements::AchievementToast],
) {
    draw_achievement_toasts_in(painter, screen, toasts, Language::English);
}

/// Draws celebratory standalone Achievement Unlocked toasts localized in `lang`
/// cleanly centered near the bottom of the screen (automatically skipped when
/// RecompLauncher sends `quiet`).
pub fn draw_achievement_toasts_in(
    painter: &egui::Painter,
    screen: Rect,
    toasts: &[crate::achievements::AchievementToast],
    lang: Language,
) {
    if toasts.is_empty() {
        return;
    }
    let max_card_w = (screen.width() - 36.0).max(260.0);
    let min_card_w = 388.0f32.min(max_card_w);
    let card_h = 74.0;
    let gap = 10.0;
    let mut bottom_y = screen.max.y - 34.0;
    let unlocked_hdr = t(
        lang,
        "ACHIEVEMENT UNLOCKED",
        "SUCCÈS DÉBLOQUÉ",
        "LOGRO DESBLOQUEADO",
        "OBIETTIVO SBLOCCATO",
        "ERFOLG FREIGESCHALTET",
    );
    let pts_lbl = t(lang, "PTS", "PTS", "PTS", "PT", "PKT");

    for toast in toasts.iter().rev() {
        let elapsed = toast.spawned.elapsed().as_secs_f32();
        if elapsed < 0.0 || elapsed >= crate::achievements::TOAST_LIFETIME_SECS {
            continue;
        }
        let fade_in = (elapsed / 0.26).clamp(0.0, 1.0);
        let ease_in = 1.0 - (1.0 - fade_in).powi(3);
        let fade_out = (1.0 - ((elapsed - (crate::achievements::TOAST_LIFETIME_SECS - 0.72)).max(0.0) / 0.72)).clamp(0.0, 1.0);
        let alpha = (ease_in * fade_out).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }

        let header = format!("{unlocked_hdr}  ·  +{} {pts_lbl}", toast.def.points);
        let title_str = toast.def.title_in(lang);
        let desc_str = toast.def.description_in(lang);

        let gold = Color32::from_rgb(0xff, 0xc8, 0x45);
        let accent = if toast.def.bonus {
            Color32::from_rgb(0x6e, 0xd8, 0xff)
        } else {
            gold
        };
        let hdr_g = painter.layout_no_wrap(header, semibold(11.0), accent.gamma_multiply(alpha));
        let title_g = painter.layout_no_wrap(title_str.to_owned(), semibold(16.0), MIST.gamma_multiply(alpha));
        let desc_g = painter.layout_no_wrap(desc_str.to_owned(), body(12.2), LILAC.gamma_multiply(0.92 * alpha));
        let needed_w = 14.0 + 42.0 + 12.0 + hdr_g.size().x.max(title_g.size().x).max(desc_g.size().x) + 18.0;
        let card_w = needed_w.clamp(min_card_w, max_card_w.min(580.0));

        let slide_y = (1.0 - ease_in) * 28.0 + (1.0 - fade_out) * 14.0;
        let x = screen.center().x - card_w * 0.5;
        let y = bottom_y - card_h + slide_y;
        let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(card_w, card_h));

        let flash = (1.0 - (elapsed / 0.85).clamp(0.0, 1.0)).powi(2);
        let bg = Color32::from_rgba_unmultiplied(18, 14, 34, (232.0 * alpha).round() as u8);
        let border = accent.gamma_multiply(((0.60 + 0.40 * flash) * alpha).clamp(0.0, 1.0));

        if flash > 0.02 {
            painter.rect_stroke(
                card.expand(3.0),
                CornerRadius::same(15),
                Stroke::new(4.0, accent.gamma_multiply(0.30 * flash * alpha)),
                egui::StrokeKind::Outside,
            );
        }
        painter.rect_filled(card, CornerRadius::same(13), bg);
        painter.rect_stroke(card, CornerRadius::same(13), Stroke::new(1.5 + 0.8 * flash, border), egui::StrokeKind::Inside);

        let icon_rect = Rect::from_min_size(Pos2::new(card.min.x + 14.0, card.center().y - 21.0), Vec2::splat(42.0));
        painter.rect_filled(icon_rect, CornerRadius::same(11), accent.gamma_multiply(0.18 * alpha));
        painter.rect_stroke(icon_rect, CornerRadius::same(11), Stroke::new(1.2, accent.gamma_multiply(0.65 * alpha)), egui::StrokeKind::Inside);

        let c = icon_rect.center();
        let outer_r = 12.5f32;
        let inner_r = 5.4f32;
        let mut pts = Vec::with_capacity(10);
        for i in 0..10 {
            let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { outer_r } else { inner_r };
            pts.push(Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r));
        }
        let fg = accent.gamma_multiply(alpha);
        for i in 0..5 {
            let a = pts[i * 2];
            let b = pts[(i * 2 + 1) % 10];
            let prev = pts[(i * 2 + 9) % 10];
            painter.add(egui::Shape::convex_polygon(vec![c, prev, a, b], fg, Stroke::NONE));
        }

        let text_x = icon_rect.max.x + 12.0;
        painter.galley(Pos2::new(text_x, card.min.y + 11.0), hdr_g, accent.gamma_multiply(alpha));
        painter.galley(Pos2::new(text_x, card.min.y + 27.0), title_g, MIST.gamma_multiply(alpha));
        painter.galley(Pos2::new(text_x, card.min.y + 48.0), desc_g, LILAC.gamma_multiply(0.92 * alpha));

        bottom_y -= card_h + gap;
    }
}

/// Crisp vector emblems for Matuvu, Secret, Tribelle, and Cage stat popups
/// (avoids font-dependent emoji glyphs).
fn paint_stat_emblem(painter: &egui::Painter, c: Pos2, kind: StatUpdateKind, col: Color32, alpha: f32) {
    let fg = col.gamma_multiply(alpha);
    let bright = Color32::from_rgb(255, 252, 240).gamma_multiply(alpha);
    let dark = NIGHT_DEEP.gamma_multiply(alpha);
    match kind {
        StatUpdateKind::Matuvu => {
            // Stylized chameleon eye: outer ring, bright iris, dark pupil, specular glint.
            painter.circle_stroke(c, 11.0, Stroke::new(2.0, fg));
            painter.circle_filled(c, 7.2, fg.gamma_multiply(0.35));
            painter.circle_filled(c, 4.2, dark);
            painter.circle_filled(Pos2::new(c.x - 1.8, c.y - 1.8), 1.8, bright);
        }
        StatUpdateKind::Secret => {
            // Radiant symmetric 4-point discovery star.
            let r_out = 12.0;
            let r_mid = 3.6;
            let v_diamond = vec![
                Pos2::new(c.x, c.y - r_out),
                Pos2::new(c.x + r_mid, c.y),
                Pos2::new(c.x, c.y + r_out),
                Pos2::new(c.x - r_mid, c.y),
            ];
            let h_diamond = vec![
                Pos2::new(c.x - r_out, c.y),
                Pos2::new(c.x, c.y - r_mid),
                Pos2::new(c.x + r_out, c.y),
                Pos2::new(c.x, c.y + r_mid),
            ];
            painter.circle_filled(c, 7.5, fg.gamma_multiply(0.22));
            painter.add(egui::Shape::convex_polygon(v_diamond, fg, Stroke::NONE));
            painter.add(egui::Shape::convex_polygon(h_diamond, fg, Stroke::NONE));
            painter.circle_filled(c, 3.0, bright);
        }
        StatUpdateKind::Tribelle => {
            // Twin luminous butterfly wings + glowing core.
            let left_wing = vec![
                Pos2::new(c.x - 1.5, c.y),
                Pos2::new(c.x - 11.0, c.y - 8.5),
                Pos2::new(c.x - 10.0, c.y + 4.5),
            ];
            let right_wing = vec![
                Pos2::new(c.x + 1.5, c.y),
                Pos2::new(c.x + 11.0, c.y - 8.5),
                Pos2::new(c.x + 10.0, c.y + 4.5),
            ];
            painter.add(egui::Shape::convex_polygon(left_wing, fg, Stroke::NONE));
            painter.add(egui::Shape::convex_polygon(right_wing, fg, Stroke::NONE));
            painter.circle_filled(Pos2::new(c.x, c.y + 0.5), 3.0, bright);
        }
        StatUpdateKind::Cage => {
            // Miniature rounded cage frame with bars + golden light core.
            let cage = Rect::from_center_size(c, Vec2::new(19.0, 20.0));
            painter.rect_stroke(cage, CornerRadius::same(4), Stroke::new(2.0, fg), egui::StrokeKind::Inside);
            for dx in [-4.0f32, 0.0, 4.0] {
                painter.line_segment(
                    [Pos2::new(c.x + dx, cage.min.y + 2.0), Pos2::new(c.x + dx, cage.max.y - 2.0)],
                    Stroke::new(1.4, fg),
                );
            }
            painter.circle_filled(c, 3.2, bright);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stat_popups_render_all_kinds_and_expire_cleanly() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let active_spawn = Instant::now() - Duration::from_millis(600);
        let expired_spawn = Instant::now() - Duration::from_secs(10);
        let popups = vec![
            StatPopup {
                event: StatUpdateEvent {
                    kind: StatUpdateKind::Matuvu,
                    stage_id: "swamp_83".to_owned(), // longest stage title ("Count Razoff's Grounds")
                    stage_found: 1,
                    stage_total: 1,
                    world_found: 4,
                    world_total: 5,
                    campaign_found: 15,
                    campaign_total: campaign::TOTAL_CAMPAIGN_MATUVUS,
                },
                spawned: active_spawn,
                delay_secs: 0.0,
            },
            StatPopup {
                event: StatUpdateEvent {
                    kind: StatUpdateKind::Secret,
                    stage_id: "wood_10".to_owned(),
                    stage_found: 1,
                    stage_total: 2,
                    world_found: 3,
                    world_total: 6,
                    campaign_found: 5,
                    campaign_total: campaign::TOTAL_CAMPAIGN_SECRETS,
                },
                spawned: active_spawn,
                delay_secs: 0.14,
            },
            StatPopup {
                event: StatUpdateEvent {
                    kind: StatUpdateKind::Tribelle,
                    stage_id: "wood_10".to_owned(),
                    stage_found: 2,
                    stage_total: 2,
                    world_found: 2,
                    world_total: 4,
                    campaign_found: 4,
                    campaign_total: campaign::TOTAL_CAMPAIGN_TRIBELLES,
                },
                spawned: active_spawn,
                delay_secs: 0.28,
            },
            StatPopup {
                event: StatUpdateEvent {
                    kind: StatUpdateKind::Cage,
                    stage_id: "wood_19".to_owned(),
                    stage_found: 3,
                    stage_total: 4,
                    world_found: 8,
                    world_total: 10,
                    campaign_found: 12,
                    campaign_total: campaign::TOTAL_CAMPAIGN_CAGES as usize,
                },
                spawned: active_spawn,
                delay_secs: 0.42,
            },
        ];
        assert!(!popups[0].is_expired());
        let expired = StatPopup { spawned: expired_spawn, ..popups[0].clone() };
        assert!(expired.is_expired());

        let mut hud = HudSnapshot::default();
        hud.combo_active = true;
        hud.combo_points = 500;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            draw_stat_popups(painter, screen, &popups, &hud, true, false, false, Language::English);
            draw_stat_popups(painter, screen, &popups, &hud, true, false, false, Language::German);
        });
        assert!(!out.shapes.is_empty(), "stat popups must emit painted HUD shapes");
        out.textures_delta.clear();
    }

    #[test]
    fn hud_safe_rect_handles_16x9_21x9_and_32x9_displays() {
        let s16 = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        assert_eq!(hud_safe_rect(s16, HudSafeZone::Edge), s16);
        assert_eq!(hud_safe_rect(s16, HudSafeZone::Ultrawide21x9), s16);
        assert_eq!(hud_safe_rect(s16, HudSafeZone::Standard16x9), s16);

        let s21 = Rect::from_min_size(Pos2::ZERO, Vec2::new(3440.0, 1440.0));
        assert_eq!(hud_safe_rect(s21, HudSafeZone::Edge), s21);
        let r21_in_21 = hud_safe_rect(s21, HudSafeZone::Ultrawide21x9);
        assert!((r21_in_21.width() - 3360.0).abs() < 0.1);
        assert!((r21_in_21.center().x - s21.center().x).abs() < 0.1);
        assert_eq!(r21_in_21.height(), 1440.0);
        let r16_in_21 = hud_safe_rect(s21, HudSafeZone::Standard16x9);
        assert!((r16_in_21.width() - 2560.0).abs() < 0.1);
        assert!((r16_in_21.min.x - 440.0).abs() < 0.1);
        assert!((r16_in_21.max.x - 3000.0).abs() < 0.1);

        let s32 = Rect::from_min_size(Pos2::ZERO, Vec2::new(5120.0, 1440.0));
        assert_eq!(hud_safe_rect(s32, HudSafeZone::Edge), s32);
        let r21_in_32 = hud_safe_rect(s32, HudSafeZone::Ultrawide21x9);
        assert!((r21_in_32.width() - 3360.0).abs() < 0.1);
        assert!((r21_in_32.min.x - 880.0).abs() < 0.1);
        assert!((r21_in_32.max.x - 4240.0).abs() < 0.1);
        let r16_in_32 = hud_safe_rect(s32, HudSafeZone::Standard16x9);
        assert!((r16_in_32.width() - 2560.0).abs() < 0.1);
        assert!((r16_in_32.min.x - 1280.0).abs() < 0.1);
        assert!((r16_in_32.max.x - 3840.0).abs() < 0.1);
    }

    #[test]
    fn speedrun_igt_and_score_formatting() {
        assert_eq!(format_stage_igt(0.0), "00:00.00");
        assert_eq!(format_stage_igt(-2.5), "00:00.00");
        assert_eq!(format_stage_igt(f64::NAN), "00:00.00");
        assert_eq!(format_stage_igt(1.15), "00:01.15");
        assert_eq!(format_stage_igt(59.999), "01:00.00");
        assert_eq!(format_stage_igt(125.07), "02:05.07");

        assert_eq!(format_campaign_igt(0.0), "00:00:00");
        assert_eq!(format_campaign_igt(-1.0), "00:00:00");
        assert_eq!(format_campaign_igt(f64::INFINITY), "00:00:00");
        assert_eq!(format_campaign_igt(59.9), "00:00:59");
        assert_eq!(format_campaign_igt(60.0), "00:01:00");
        assert_eq!(format_campaign_igt(3661.2), "01:01:01");
        assert_eq!(format_campaign_igt(36_000.0), "10:00:00");

        assert_eq!(format_score_commas(0), "0");
        assert_eq!(format_score_commas(850), "850");
        assert_eq!(format_score_commas(1_000), "1,000");
        assert_eq!(format_score_commas(148_250), "148,250");
        assert_eq!(format_score_commas(-12_500), "-12,500");
    }

    #[test]
    fn draw_renders_speedrun_overlay_inside_ultrawide_safe_zone() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(5120.0, 1440.0));
        let mut hud = HudSnapshot::default();
        hud.hp = 40;
        hud.hp_max = 50;
        hud.score_total = 42_650;
        hud.score_level = 12_480;
        hud.combo_active = true;
        hud.combo_points = 1_640;
        hud.combo_fill = 0.74;
        hud.powerup_kind = Some(1);
        hud.powerup_fill = 0.6;
        hud.powerup_remaining_secs = 8.4;

        let sprites = HashMap::new();
        let opts = HudOptions {
            safe_zone: HudSafeZone::Standard16x9,
            speedrun: Some(SpeedrunHudInfo {
                stage_time_secs: 84.32,
                campaign_time_secs: 2540.0,
                stage_name: "Forest Clearing".to_owned(),
            }),
        };

        let mut input = egui::RawInput::default();
        input.screen_rect = Some(screen);
        let mut out = ctx.run_ui(input, |ui| {
            let painter = ui.painter();
            draw(
                painter,
                screen,
                &hud,
                true,
                false,
                0.8,
                None,
                None,
                &sprites,
                None,
                None,
                Language::English,
                &opts,
            );
        });
        assert!(out.shapes.len() > 15, "HUD + speedrun overlay must emit painted shapes");
        out.textures_delta.clear();
    }
}
