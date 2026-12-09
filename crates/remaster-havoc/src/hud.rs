//! Widescreen gameplay HUD and on-screen game text overlay (`JffTxt_*`).
//!
//! Draws cleanly at any aspect ratio (16:9, 16:10, 21:9):
//! - Rayman's health bar (top-left, hidden during `cinemascope` cutscenes),
//! - targeted/damaged enemy health bar (top-center),
//! - score, combo badge, and freed cages counter (top-right),
//! - script-driven `JffTxt_Affiche` subtitles/banners mapped onto a centered
//!   16:9 safe frame,
//! - subtle "Progress saved" toast when `SAV2_AutoSaveOnDisk` fires, and
//! - full-screen fade veil (`LaunchAGO(262)`).

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use r3_sim::{HudSnapshot, TextAlign};

use crate::ui::theme::{ACCENT, BERRY, LILAC, MIST, NIGHT_DEEP, body, display, semibold};

/// Draws gameplay HUD, script `JffTxt` overlays, save toast, and screen fade.
pub fn draw(
    painter: &egui::Painter,
    screen: Rect,
    hud: &HudSnapshot,
    playing: bool,
    cinemascope: bool,
    saved_toast_alpha: f32,
) {
    // 1. Gameplay status bars (only while playing and not in a letterboxed cutscene).
    if playing && !cinemascope {
        draw_health_bar(painter, screen, hud);
        draw_target_bar(painter, screen, hud);
        draw_score_and_cages(painter, screen, hud);
    }

    // 2. Script-driven `JffTxt_Affiche` text overlays (mapped onto a centered 16:9 safe frame).
    if !hud.texts.is_empty() {
        let safe = safe_16_9_rect(screen);
        for t in &hud.texts {
            let x = safe.min.x + (t.pos[0] / 1000.0).clamp(0.03, 0.97) * safe.width();
            let y = safe.min.y + (t.pos[1] / 1000.0).clamp(0.05, 0.95) * safe.height();
            let align = match t.align {
                TextAlign::Left => Align2::LEFT_CENTER,
                TextAlign::Center => Align2::CENTER_CENTER,
                TextAlign::Right => Align2::RIGHT_CENTER,
            };
            let px = (t.size * (safe.height() / 420.0)).clamp(15.0, 44.0);
            let a = (t.alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            let color = Color32::from_rgba_unmultiplied(t.color[0], t.color[1], t.color[2], a);
            let shadow = Color32::from_rgba_unmultiplied(8, 6, 16, (a as f32 * 0.8) as u8);
            let font = if px >= 26.0 { display(px) } else { semibold(px) };
            painter.text(Pos2::new(x + 2.0, y + 2.0), align, &t.text, font.clone(), shadow);
            painter.text(Pos2::new(x, y), align, &t.text, font, color);
        }
    }

    // 3. Subtle save indicator toast in the bottom-right corner.
    if saved_toast_alpha > 0.01 {
        let a = (saved_toast_alpha.clamp(0.0, 1.0) * 235.0) as u8;
        let bg = Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), (a as f32 * 0.8) as u8);
        let fg = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), a);
        let pill = Rect::from_min_size(Pos2::new(screen.max.x - 168.0, screen.max.y - 46.0), Vec2::new(148.0, 28.0));
        painter.rect_filled(pill, CornerRadius::same(14), bg);
        painter.text(pill.center(), Align2::CENTER_CENTER, "Progress saved", body(13.0), fg);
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

fn draw_health_bar(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot) {
    if hud.hp_max <= 0 {
        return;
    }
    let ratio = (hud.hp as f32 / hud.hp_max as f32).clamp(0.0, 1.0);
    let pad = 22.0;
    let card = Rect::from_min_size(Pos2::new(screen.min.x + pad, screen.min.y + pad), Vec2::new(236.0, 44.0));
    let bg = Color32::from_rgba_unmultiplied(18, 14, 34, 195);
    painter.rect_filled(card, CornerRadius::same(12), bg);
    painter.rect_stroke(card, CornerRadius::same(12), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)), egui::StrokeKind::Inside);

    painter.text(
        Pos2::new(card.min.x + 12.0, card.min.y + 11.0),
        Align2::LEFT_CENTER,
        "HEALTH",
        semibold(11.0),
        LILAC,
    );
    painter.text(
        Pos2::new(card.max.x - 12.0, card.min.y + 11.0),
        Align2::RIGHT_CENTER,
        format!("{}/{}", hud.hp.max(0), hud.hp_max),
        semibold(12.0),
        MIST,
    );

    let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + 12.0, card.min.y + 24.0), Pos2::new(card.max.x - 12.0, card.max.y - 9.0));
    painter.rect_filled(bar_bg, CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 24));
    if ratio > 0.0 {
        let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * ratio, bar_bg.max.y));
        let col = if ratio > 0.55 {
            Color32::from_rgb(76, 214, 142)
        } else if ratio > 0.25 {
            Color32::from_rgb(245, 189, 66)
        } else {
            BERRY
        };
        painter.rect_filled(fill, CornerRadius::same(5), col);
    }
}

fn draw_target_bar(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot) {
    let Some(name) = &hud.target_name else { return };
    if hud.target_hp_max <= 0 {
        return;
    }
    let ratio = (hud.target_hp as f32 / hud.target_hp_max as f32).clamp(0.0, 1.0);
    let w = 220.0;
    let card = Rect::from_min_size(Pos2::new(screen.center().x - w * 0.5, screen.min.y + 22.0), Vec2::new(w, 40.0));
    painter.rect_filled(card, CornerRadius::same(10), Color32::from_rgba_unmultiplied(24, 12, 26, 195));
    painter.rect_stroke(card, CornerRadius::same(10), Stroke::new(1.0, Color32::from_rgba_unmultiplied(235, 95, 110, 80)), egui::StrokeKind::Inside);

    let clean_name = name.trim_start_matches("BEN_").trim_start_matches("Mic_").replace('_', " ");
    painter.text(
        Pos2::new(card.center().x, card.min.y + 11.0),
        Align2::CENTER_CENTER,
        clean_name,
        semibold(12.0),
        MIST,
    );
    let bar_bg = Rect::from_min_max(Pos2::new(card.min.x + 12.0, card.min.y + 23.0), Pos2::new(card.max.x - 12.0, card.max.y - 8.0));
    painter.rect_filled(bar_bg, CornerRadius::same(4), Color32::from_rgba_unmultiplied(255, 255, 255, 24));
    if ratio > 0.0 {
        let fill = Rect::from_min_max(bar_bg.min, Pos2::new(bar_bg.min.x + bar_bg.width() * ratio, bar_bg.max.y));
        painter.rect_filled(fill, CornerRadius::same(4), BERRY);
    }
}

fn draw_score_and_cages(painter: &egui::Painter, screen: Rect, hud: &HudSnapshot) {
    let pad = 22.0;
    let w = 186.0;
    let h = if hud.combo_points > 0 { 68.0 } else { 48.0 };
    let card = Rect::from_min_size(Pos2::new(screen.max.x - pad - w, screen.min.y + pad), Vec2::new(w, h));
    painter.rect_filled(card, CornerRadius::same(12), Color32::from_rgba_unmultiplied(18, 14, 34, 195));
    painter.rect_stroke(card, CornerRadius::same(12), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)), egui::StrokeKind::Inside);

    painter.text(
        Pos2::new(card.min.x + 12.0, card.min.y + 14.0),
        Align2::LEFT_CENTER,
        "SCORE",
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
        "CAGES",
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

    if hud.combo_points > 0 {
        painter.text(
            Pos2::new(card.center().x, card.min.y + 54.0),
            Align2::CENTER_CENTER,
            format!("COMBO +{}", hud.combo_points),
            semibold(12.0),
            Color32::from_rgb(255, 214, 96),
        );
    }
}
