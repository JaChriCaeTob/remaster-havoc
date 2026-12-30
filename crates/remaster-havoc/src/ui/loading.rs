//! Branded animated loading screen used for startup shader compilation and
//! level loading transitions.
//!
//! Renders the full-bleed `assets/banner.png` artwork with aspect-fill cover
//! projection (4:3, 16:9, 21:9, and 32:9 super-ultrawide), gentle Ken Burns
//! drift, a cinematic twilight vignette, zero-allocation deterministic Fairy
//! Council Lums & twinkling sparkles, and a frosted bottom-center progress card.

use std::sync::Arc;
use std::time::Duration;

use egui::epaint::Mesh;
use egui::{Align2, Color32, CornerRadius, FontId, Galley, Id, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::i18n::t;
use crate::settings::Language;
use crate::ui::theme::{ACCENT, LILAC, MIST, NIGHT, NIGHT_DEEP, body, display, semibold};

const BANNER_PNG: &[u8] = include_bytes!("../../assets/banner.png");
const LOGO_PNG: &[u8] = include_bytes!("../../assets/logo.png");

const TIP_COUNT: usize = 8;

/// Dynamic presentation parameters for [`BrandedLoadingScreen::draw`].
pub struct LoadingScreenParams<'a> {
    pub lang: Language,
    pub headline: &'a str,
    pub stage_label: &'a str,
    pub subtitle: &'a str,
    /// `Some(0.0..=1.0)` draws a determinate golden-to-cyan progress bar with
    /// percentage readout; `None` draws a smooth traveling indeterminate pulse.
    pub progress: Option<f32>,
    pub elapsed_secs: f32,
    /// Shows a subtle localized `Esc · Cancel` hint during cancelable loads.
    pub show_cancel_hint: bool,
}

/// Reusable, self-contained branded loading screen with lazy GPU texture upload.
#[derive(Default)]
pub struct BrandedLoadingScreen {
    banner: Option<egui::TextureHandle>,
    logo: Option<egui::TextureHandle>,
    banner_attempted: bool,
    logo_attempted: bool,
}

impl BrandedLoadingScreen {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws the full-screen branded loading experience into `ui`.
    pub fn draw(&mut self, ui: &mut egui::Ui, params: &LoadingScreenParams<'_>) {
        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        let t = if params.elapsed_secs.is_finite() {
            params.elapsed_secs.max(0.0)
        } else {
            0.0
        };

        // Lazy-load embedded banner artwork (falling back to logo.png if banner ever fails).
        if !self.banner_attempted {
            self.banner_attempted = true;
            self.banner = load_embedded_texture(ui.ctx(), "remaster_havoc_loading_banner", BANNER_PNG);
        }
        if self.banner.is_none() && !self.logo_attempted {
            self.logo_attempted = true;
            self.logo = load_embedded_texture(ui.ctx(), "remaster_havoc_loading_logo", LOGO_PNG);
        }

        // 1. Full-bleed aspect-fill artwork with silky Ken Burns zoom & gentle drift.
        painter.rect_filled(screen, 0.0, NIGHT_DEEP);
        if let Some(banner) = &self.banner {
            let img_size = banner.resolution_vec2();
            let zoom = 1.035 + 0.025 * (t * 0.18).sin();
            let pan = Vec2::new(
                0.012 * (t * 0.13).sin(),
                0.008 * (t * 0.11 + 0.9).cos(),
            );
            let uv = cover_uv_rect(screen.size(), img_size, zoom, pan);
            painter.image(banner.id(), screen, uv, Color32::WHITE);
        } else {
            paint_fallback_backdrop(&painter, screen, self.logo.as_ref());
        }

        // 2. Cinematic twilight vignette framing the edges and grounding the bottom card.
        paint_vignette(&painter, screen);

        // 3. Measure loading card text so dynamic height fits single- or two-line tips cleanly.
        let card_w = (screen.width() * 0.52)
            .clamp(340.0, 620.0)
            .min((screen.width() - 32.0).max(260.0));
        let pad_x = 22.0f32;
        let inner_w = (card_w - pad_x * 2.0).max(160.0);

        let stage_col = MIST.gamma_multiply(0.92);
        let stage_galley = painter.layout(
            params.stage_label.to_owned(),
            body(12.5),
            stage_col,
            inner_w,
        );
        let sub_galley = (!params.subtitle.is_empty()).then(|| {
            painter.layout(
                params.subtitle.to_owned(),
                body(11.5),
                LILAC,
                inner_w,
            )
        });

        let header_and_bar_h = 58.0f32;
        let sub_h = sub_galley.as_ref().map_or(0.0, |g| 6.0 + g.size().y);
        let card_h = (header_and_bar_h + stage_galley.size().y + sub_h + 16.0).max(96.0);
        let footer_reserve = 42.0f32;
        let card_y = (screen.max.y - footer_reserve - card_h).max(screen.min.y + 24.0);
        let card = Rect::from_min_size(
            Pos2::new(screen.center().x - card_w * 0.5, card_y),
            Vec2::new(card_w, card_h),
        );

        // 4. Animated magical Fairy Council Lums, soft bokeh orbs, and twinkling sparkles.
        paint_magic_lums(&painter, screen, card, t);

        // 5. Sleek frosted twilight loading card at bottom-center.
        // Soft obsidian outer glow behind the card for crisp separation.
        painter.rect_filled(
            card.expand(3.0),
            CornerRadius::same(16),
            Color32::from_rgba_unmultiplied(8, 5, 18, 86),
        );
        let card_bg = Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), 218);
        let gold_border = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 92);
        painter.rect_filled(card, CornerRadius::same(14), card_bg);
        painter.rect_stroke(card, CornerRadius::same(14), Stroke::new(1.0, gold_border), StrokeKind::Inside);

        // Subtle frosted top specular hairline along the upper card lip.
        painter.line_segment(
            [
                Pos2::new(card.min.x + 18.0, card.min.y + 1.0),
                Pos2::new(card.max.x - 18.0, card.min.y + 1.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 232, 168, 36)),
        );

        // Top row: headline on left, crisp percentage readout on right when determinate.
        let pct_reserve = if params.progress.is_some() { 54.0 } else { 0.0 };
        let head_galley = layout_single_line_elided(
            &painter,
            params.headline,
            semibold(16.0),
            MIST,
            (inner_w - pct_reserve).max(96.0),
        );
        let head_y = card.min.y + 22.0;
        painter.galley(
            Pos2::new(card.min.x + pad_x, head_y - head_galley.size().y * 0.5),
            head_galley,
            MIST,
        );

        let target_opt = params.progress.map(|p| if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 });
        if let Some(target_frac) = target_opt {
            let pct = (target_frac * 100.0).round() as u32;
            painter.text(
                Pos2::new(card.max.x - pad_x, head_y),
                Align2::RIGHT_CENTER,
                format!("{pct}%"),
                semibold(15.0),
                ACCENT,
            );
        }

        // Animated 9px pill progress bar with golden-to-cyan fill, shimmer sweep & leading spark.
        let bar_rect = Rect::from_min_max(
            Pos2::new(card.min.x + pad_x, card.min.y + 40.0),
            Pos2::new(card.max.x - pad_x, card.min.y + 49.0),
        );
        painter.rect_filled(
            bar_rect,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
        );
        painter.rect_stroke(
            bar_rect,
            CornerRadius::same(5),
            Stroke::new(0.75, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
            StrokeKind::Inside,
        );

        let gold = ACCENT;
        let fairy_cyan = Color32::from_rgb(0x64, 0xe8, 0xff);
        if let Some(target_frac) = target_opt {
            let smooth_frac = ui
                .ctx()
                .animate_value_with_time(Id::unique("branded_loading_progress"), target_frac, 0.16)
                .clamp(0.0, 1.0);
            let fill_frac = smooth_frac.max(0.02);
            let fill_w = (bar_rect.width() * fill_frac)
                .clamp(bar_rect.height().min(bar_rect.width()), bar_rect.width());
            let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
            let right_col = lerp_color(Color32::from_rgb(0xff, 0xdd, 0x72), fairy_cyan, smooth_frac);
            paint_gradient_pill(&painter, fill_rect, gold, right_col);
            paint_bar_shimmer(&painter, bar_rect, fill_rect, t);

            // Glowing spark halo right at the leading edge of the progress fill.
            let lead = Pos2::new((fill_rect.max.x - 2.0).max(bar_rect.min.x + 4.5), bar_rect.center().y);
            let spark_pulse = 0.85 + 0.15 * (t * 7.5).sin();
            painter.circle_filled(
                lead,
                11.5 * spark_pulse,
                Color32::from_rgba_unmultiplied(right_col.r(), right_col.g(), right_col.b(), 30),
            );
            painter.circle_filled(
                lead,
                6.2 * spark_pulse,
                Color32::from_rgba_unmultiplied(255, 240, 185, 86),
            );
            painter.circle_filled(lead, 2.8, Color32::from_rgba_unmultiplied(255, 253, 242, 238));
        } else {
            // Smooth indeterminate cosine pulse traveling gracefully across the track.
            let cycle = 0.5 - 0.5 * (t * 2.05).cos();
            let pulse_w = (bar_rect.width() * 0.28).clamp(48.0, 160.0).min(bar_rect.width());
            let x0 = bar_rect.min.x + (bar_rect.width() - pulse_w) * cycle;
            let pulse_rect = Rect::from_min_size(Pos2::new(x0, bar_rect.min.y), Vec2::new(pulse_w, bar_rect.height()));
            paint_gradient_pill(&painter, pulse_rect, gold, fairy_cyan);

            let lead = Pos2::new(pulse_rect.center().x, bar_rect.center().y);
            painter.circle_filled(
                lead,
                10.0,
                Color32::from_rgba_unmultiplied(fairy_cyan.r(), fairy_cyan.g(), fairy_cyan.b(), 34),
            );
            painter.circle_filled(lead, 3.2, Color32::from_rgba_unmultiplied(255, 250, 230, 175));
        }

        // Bottom text block: live stage label + optional localized subtitle/tip.
        let stage_y = card.min.y + 58.0;
        let stage_h = stage_galley.size().y;
        painter.galley(Pos2::new(card.min.x + pad_x, stage_y), stage_galley, stage_col);
        if let Some(sg) = sub_galley {
            painter.galley(Pos2::new(card.min.x + pad_x, stage_y + stage_h + 6.0), sg, LILAC);
        }

        // 6. Subtle footer: centered version stamp + optional right-aligned Esc cancel hint.
        let footer_y = screen.max.y - 19.0;
        painter.text(
            Pos2::new(screen.center().x, footer_y),
            Align2::CENTER_CENTER,
            format!("Remaster Havoc v{}", env!("CARGO_PKG_VERSION")),
            body(11.5),
            LILAC.gamma_multiply(0.82),
        );

        if params.show_cancel_hint {
            let hint_str = crate::i18n::t(
                params.lang,
                "Esc · Back",
                "Échap · Retour",
                "Esc · Volver",
                "Esc · Indietro",
                "Esc · Zurück",
            );
            let hint_col = MIST.gamma_multiply(0.76);
            let hg = painter.layout_no_wrap(hint_str.to_owned(), body(11.5), hint_col);
            let pill_w = hg.size().x + 20.0;
            let pill_h = 22.0;
            let pill = Rect::from_min_size(
                Pos2::new((screen.max.x - pill_w - 20.0).max(screen.center().x + 110.0), footer_y - pill_h * 0.5),
                Vec2::new(pill_w, pill_h),
            );
            if pill.max.x <= screen.max.x - 8.0 {
                painter.rect_filled(
                    pill,
                    CornerRadius::same(11),
                    Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), 175),
                );
                painter.rect_stroke(
                    pill,
                    CornerRadius::same(11),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
                    StrokeKind::Inside,
                );
                painter.galley(
                    Pos2::new(pill.center().x - hg.size().x * 0.5, pill.center().y - hg.size().y * 0.5),
                    hg,
                    hint_col,
                );
            }
        }

        // Keep Ken Burns drift, drifting Lums, sparkles, and shimmer silky smooth.
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
}

/// Returns a helpful, localized Rayman 3 / Remaster Havoc loading tip across all 5 languages.
pub fn localized_tip(lang: Language, seed: usize) -> &'static str {
    match seed % TIP_COUNT {
        0 => t(
            lang,
            "Tip: Press F1 at any time to switch instantly between Remastered and Classic 2003 visuals.",
            "Astuce : Appuyez sur F1 à tout moment pour basculer entre les graphismes Remasterisés et Classiques 2003.",
            "Consejo: Pulsa F1 en cualquier momento para alternar entre gráficos Remasterizados y Clásicos 2003.",
            "Consiglio: Premi F1 in qualsiasi momento per passare tra grafica Rimasterizzata e Classica 2003.",
            "Tipp: Drücke jederzeit F1, um sofort zwischen Remastered- und Klassik-2003-Grafik zu wechseln.",
        ),
        1 => t(
            lang,
            "Tip: Press F2 in-game to toggle between the Modern HUD and the original 2003 HUD.",
            "Astuce : Appuyez sur F2 en jeu pour basculer entre le HUD moderne et le HUD original de 2003.",
            "Consejo: Pulsa F2 en partida para alternar entre el HUD moderno y el HUD original de 2003.",
            "Consiglio: Premi F2 in gioco per alternare tra l'HUD moderno e l'HUD originale del 2003.",
            "Tipp: Drücke im Spiel F2, um zwischen dem modernen HUD und dem originalen 2003-HUD zu wechseln.",
        ),
        2 => t(
            lang,
            "Tip: Press F5 to quicksave your exact position and F9 to reload it in an instant.",
            "Astuce : Appuyez sur F5 pour sauvegarder votre position exacte et F9 pour la recharger instantanément.",
            "Consejo: Pulsa F5 para guardado rápido en tu posición exacta y F9 para recargarlo al instante.",
            "Consiglio: Premi F5 per salvare rapidamente la tua posizione esatta e F9 per ricaricarla all'istante.",
            "Tipp: Drücke F5 zum Schnellspeichern deiner genauen Position und F9 zum sofortigen Laden.",
        ),
        3 => t(
            lang,
            "Tip: Press F6 to freeze the action and explore any scene freely in Photo Mode.",
            "Astuce : Appuyez sur F6 pour figer l'action et explorer librement la scène en mode Photo.",
            "Consejo: Pulsa F6 para congelar la acción y explorar libremente cualquier escena en el modo Foto.",
            "Consiglio: Premi F6 per congelare l'azione ed esplorare liberamente la scena in modalità Foto.",
            "Tipp: Drücke F6, um die Action einzufrieren und jede Szene frei im Fotomodus zu erkunden.",
        ),
        4 => t(
            lang,
            "Tip: Save emerald green gems for the end of a combo chain — while wearing a power-up, every point is doubled!",
            "Astuce : Gardez les joyaux verts pour la fin d'un combo — avec un pouvoir actif, chaque point est doublé !",
            "Consejo: Guarda las gemas verdes para el final de un combo: con un poder activo, ¡todos los puntos se duplican!",
            "Consiglio: Conserva le gemme verdi per la fine di una combo: con un potere attivo, ogni punto raddoppia!",
            "Tipp: Hebe grüne Juwelen fürs Ende einer Kombo auf — mit aktivem Power-up zählen alle Punkte doppelt!",
        ),
        5 => t(
            lang,
            "Tip: Hold Strafe and steer left or right while punching to curve your fist around Hoodlum shields.",
            "Astuce : Maintenez le pas latéral et inclinez à gauche ou à droite en frappant pour contourner les boucliers.",
            "Consejo: Mantén Esquivar y gira a izquierda o derecha al golpear para curvar tu puño tras los escudos.",
            "Consiglio: Tieni premuto Spostamento e inclina a sinistra o destra mentre colpisci per aggirare gli scudi.",
            "Tipp: Halte Seitwärts gedrückt und lenke beim Schlagen links oder rechts, um Schilde zu umgehen.",
        ),
        6 => t(
            lang,
            "Tip: Use First-Person Look Mode to spot hidden Matuvus perched high on walls and ceilings for big bonus points.",
            "Astuce : Utilisez la vue à la 1re personne pour repérer les Matuvus cachés en hauteur et gagner un gros bonus.",
            "Consejo: Usa la vista en 1.ª persona para avistar Matuvus ocultos en lo alto y ganar grandes puntos extra.",
            "Consiglio: Usa la visuale in 1ª persona per scovare i Matuvu nascosti in alto e ottenere tanti punti bonus.",
            "Tipp: Nutze die Ego-Perspektive, um versteckte Matuvus hoch an Wänden und Decken für dicke Bonuspunkte zu finden.",
        ),
        _ => t(
            lang,
            "Tip: Every 6 freed Teensie cages permanently extend Rayman's health bar — and grimacing turns Black Lums red!",
            "Astuce : Toutes les 6 cages de Ptizêtres libérées allongent la barre de vie — et une grimace calme les Lums noirs !",
            "Consejo: Cada 6 jaulas liberadas amplían tu barra de salud, ¡y hacer una mueca vuelve rojos a los Lums negros!",
            "Consiglio: Ogni 6 gabbie liberate la barra salute si allunga — e una smorfia trasforma i Lum neri in rossi!",
            "Tipp: Alle 6 befreiten Kleinling-Käfige verlängern deine Lebensleiste — und eine Grimasse vertreibt Schwarze Lums!",
        ),
    }
}

/// Computes an aspect-preserving `cover` UV rectangle inside `[0, 1] × [0, 1]`
/// for any viewport aspect ratio (4:3, 16:9, 21:9, 32:9), with optional Ken Burns
/// `zoom >= 1.0` and subtle UV `pan` offset.
pub(crate) fn cover_uv_rect(screen_size: Vec2, img_size: Vec2, zoom: f32, pan: Vec2) -> Rect {
    let sw = screen_size.x.max(1.0);
    let sh = screen_size.y.max(1.0);
    let iw = img_size.x.max(1.0);
    let ih = img_size.y.max(1.0);
    let screen_aspect = sw / sh;
    let img_aspect = iw / ih;
    let z = if zoom.is_finite() { zoom.max(1.0) } else { 1.0 };

    let (base_w, base_h) = if screen_aspect > img_aspect {
        (1.0, img_aspect / screen_aspect)
    } else {
        (screen_aspect / img_aspect, 1.0)
    };
    let uv_w = (base_w / z).clamp(0.05, 1.0);
    let uv_h = (base_h / z).clamp(0.05, 1.0);

    let max_u0 = (1.0 - uv_w).max(0.0);
    let max_v0 = (1.0 - uv_h).max(0.0);
    let px = if pan.x.is_finite() { pan.x } else { 0.0 };
    let py = if pan.y.is_finite() { pan.y } else { 0.0 };

    // Bias focal framing slightly left-of-center & above-center so the Remaster Havoc
    // logo, ancient tree, mushroom, and crystal arch remain cleanly framed on every ratio.
    let cx = 0.47 + px;
    let cy = 0.46 + py;
    let u0 = (cx - uv_w * 0.5).clamp(0.0, max_u0);
    let v0 = (cy - uv_h * 0.5).clamp(0.0, max_v0);
    Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + uv_w, v0 + uv_h))
}

fn decode_png_rgba(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => raw
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => raw
            .chunks_exact(2)
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => raw.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some((info.width as usize, info.height as usize, rgba))
}

fn load_embedded_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let (w, h, rgba) = decode_png_rgba(bytes)?;
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
}

fn paint_fallback_backdrop(painter: &egui::Painter, screen: Rect, logo: Option<&egui::TextureHandle>) {
    let mut mesh = Mesh::default();
    push_quad_gradient(&mut mesh, screen, NIGHT, NIGHT, NIGHT_DEEP, NIGHT_DEEP);
    painter.add(egui::Shape::mesh(mesh));

    let glow = Pos2::new(screen.center().x, screen.center().y - screen.height() * 0.10);
    for k in (1..=26).rev() {
        painter.circle_filled(glow, 16.0 * k as f32, Color32::from_rgba_unmultiplied(0x6b, 0x4f, 0xa8, 4));
    }

    if let Some(logo) = logo {
        let sz = logo.resolution_vec2();
        let aspect = (sz.x / sz.y.max(1.0)).max(0.5);
        let max_w = (screen.width() * 0.42).clamp(220.0, 440.0);
        let max_h = (screen.height() * 0.34).clamp(110.0, 230.0);
        let lh = (max_w / aspect).min(max_h);
        let lw = lh * aspect;
        let rect = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.center().y - screen.height() * 0.08),
            Vec2::new(lw, lh),
        );
        painter.image(
            logo.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.text(
            Pos2::new(screen.center().x, screen.center().y - screen.height() * 0.08),
            Align2::CENTER_CENTER,
            "Remaster Havoc",
            display(52.0),
            MIST,
        );
    }
}

fn paint_vignette(painter: &egui::Painter, screen: Rect) {
    let w = screen.width();
    let h = screen.height();
    let clear = Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), 0);
    let top_edge = Color32::from_rgba_unmultiplied(12, 8, 24, 152);
    let bot_mid = Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), 134);
    let bot_edge = Color32::from_rgba_unmultiplied(NIGHT_DEEP.r(), NIGHT_DEEP.g(), NIGHT_DEEP.b(), 232);
    let side_edge = Color32::from_rgba_unmultiplied(10, 7, 22, 96);

    let mut mesh = Mesh::default();

    // Top twilight vignette band.
    let top_rect = Rect::from_min_max(screen.min, Pos2::new(screen.max.x, screen.min.y + h * 0.19));
    push_quad_gradient(&mut mesh, top_rect, top_edge, top_edge, clear, clear);

    // Smooth two-stop bottom twilight scrim for razor-crisp loading card contrast.
    let bot_start_y = screen.max.y - h * 0.44;
    let bot_mid_y = screen.max.y - h * 0.21;
    let bot_upper = Rect::from_min_max(Pos2::new(screen.min.x, bot_start_y), Pos2::new(screen.max.x, bot_mid_y));
    let bot_lower = Rect::from_min_max(Pos2::new(screen.min.x, bot_mid_y), screen.max);
    push_quad_gradient(&mut mesh, bot_upper, clear, clear, bot_mid, bot_mid);
    push_quad_gradient(&mut mesh, bot_lower, bot_mid, bot_mid, bot_edge, bot_edge);

    // Subtle cinema edge framing on left & right.
    let side_w = (w * 0.075).clamp(24.0, 120.0);
    let left_rect = Rect::from_min_max(screen.min, Pos2::new(screen.min.x + side_w, screen.max.y));
    let right_rect = Rect::from_min_max(Pos2::new(screen.max.x - side_w, screen.min.y), screen.max);
    push_quad_gradient(&mut mesh, left_rect, side_edge, clear, clear, side_edge);
    push_quad_gradient(&mut mesh, right_rect, clear, side_edge, side_edge, clear);

    painter.add(egui::Shape::mesh(mesh));
}

/// Paints 30 zero-allocation deterministic glowing Fairy Council Lums, soft bokeh
/// orbs, and 8 twinkling 4-point starlight sparkles smoothly over the artwork.
fn paint_magic_lums(painter: &egui::Painter, screen: Rect, card: Rect, t: f32) {
    const PALETTE: [Color32; 4] = [
        Color32::from_rgb(0xff, 0xd2, 0x58), // golden amber Lum
        Color32::from_rgb(0x6c, 0xe8, 0xff), // fairy cyan glow
        Color32::from_rgb(0x66, 0xec, 0xa8), // emerald gem glow
        Color32::from_rgb(0xf4, 0x90, 0xe0), // orchid fairy rose
    ];

    let w = screen.width();
    let h = screen.height();

    for i in 0..30u32 {
        let h0 = hash01(i * 5 + 11);
        let h1 = hash01(i * 5 + 12);
        let h2 = hash01(i * 5 + 13);
        let h3 = hash01(i * 5 + 14);
        let h4 = hash01(i * 5 + 15);

        let is_bokeh = i % 6 == 0;
        let speed = if is_bokeh {
            0.014 + h2 * 0.012
        } else {
            0.022 + h2 * 0.032
        };
        let phase = h3 * std::f32::consts::TAU;
        let sway_freq = 0.42 + h4 * 0.55;
        let twinkle_freq = 1.45 + h3 * 2.15;

        let y_raw = (h1 - t * speed).rem_euclid(1.0);
        let y_norm = -0.05 + y_raw * 1.10;
        let x_sway = 0.028 * (t * sway_freq + phase).sin()
            + 0.012 * (t * sway_freq * 0.57 + phase * 1.6).cos();
        let x_norm = (h0 + x_sway).rem_euclid(1.0);

        let edge_fade = (y_raw / 0.14).min(1.0) * ((1.0 - y_raw) / 0.14).min(1.0);
        let twinkle = 0.46 + 0.54 * (0.5 + 0.5 * (t * twinkle_freq + phase * 2.1).sin()).powf(1.5);
        let base_alpha = if is_bokeh { 0.44 } else { 0.88 };
        let alpha = (edge_fade * twinkle * base_alpha).clamp(0.0, 1.0);
        if alpha <= 0.02 {
            continue;
        }

        let pos = Pos2::new(screen.min.x + x_norm * w, screen.min.y + y_norm * h);
        let col = PALETTE[(i as usize) % PALETTE.len()];
        let radius = if is_bokeh {
            5.2 + h4 * 4.4
        } else {
            2.1 + h4 * 1.9
        };

        // 3-layer soft radial glow halo.
        painter.circle_filled(
            pos,
            radius * 3.6,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (alpha * 26.0).round() as u8),
        );
        painter.circle_filled(
            pos,
            radius * 2.0,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (alpha * 68.0).round() as u8),
        );
        painter.circle_filled(
            pos,
            radius * 1.05,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (alpha * 175.0).round() as u8),
        );

        // Brilliant tiny starlight core for crisp fireflies / Lums.
        if !is_bokeh {
            painter.circle_filled(
                pos,
                (radius * 0.46).max(1.15),
                Color32::from_rgba_unmultiplied(255, 252, 238, (alpha * 240.0).round() as u8),
            );
        }
    }

    // Twinkling 4-point Fairy sparkle crosses around the crystal arch, gems, and loading card.
    const SPARKLES: [(f32, f32, usize); 8] = [
        (0.76, 0.24, 1), // upper crystal arch
        (0.86, 0.19, 1), // crystal arch crown
        (0.91, 0.46, 2), // floating emerald gem near arch
        (0.88, 0.71, 0), // radiant golden gem lower-right
        (0.71, 0.49, 1), // swirling fairy butterfly stream
        (0.41, 0.31, 2), // emerald gem on logo ring
        (0.50, 0.00, 0), // subtle sparkle just above card left-center
        (0.62, 0.00, 1), // subtle sparkle just above card right-center
    ];

    for (idx, &(sx, sy, col_idx)) in SPARKLES.iter().enumerate() {
        let i = idx as u32;
        let phase = hash01(i * 7 + 91) * std::f32::consts::TAU;
        let rate = 1.6 + hash01(i * 7 + 92) * 1.4;
        let wave = (0.5 + 0.5 * (t * rate + phase).sin()).powf(2.4);
        if wave <= 0.08 {
            continue;
        }
        let drift_x = (t * 0.55 + phase).sin() * 6.0;
        let drift_y = (t * 0.48 + phase * 1.3).cos() * 4.5;
        let pos = if idx >= 6 {
            let frac = if idx == 6 { 0.16 } else { 0.84 };
            Pos2::new(card.min.x + card.width() * frac + drift_x, card.min.y - 14.0 + drift_y)
        } else {
            Pos2::new(screen.min.x + sx * w + drift_x, screen.min.y + sy * h + drift_y)
        };
        let col = PALETTE[col_idx % PALETTE.len()];
        let arm = (4.5 + 5.5 * wave) * (if idx >= 6 { 0.8 } else { 1.0 });
        let ray_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (wave * 215.0).round() as u8);
        let core_col = Color32::from_rgba_unmultiplied(255, 253, 245, (wave * 245.0).round() as u8);

        painter.circle_filled(
            pos,
            arm * 0.95,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (wave * 34.0).round() as u8),
        );
        painter.line_segment(
            [Pos2::new(pos.x - arm, pos.y), Pos2::new(pos.x + arm, pos.y)],
            Stroke::new(1.3, ray_col),
        );
        painter.line_segment(
            [Pos2::new(pos.x, pos.y - arm), Pos2::new(pos.x, pos.y + arm)],
            Stroke::new(1.3, ray_col),
        );
        let diag = arm * 0.48;
        let diag_col = Color32::from_rgba_unmultiplied(255, 250, 235, (wave * 135.0).round() as u8);
        painter.line_segment(
            [Pos2::new(pos.x - diag, pos.y - diag), Pos2::new(pos.x + diag, pos.y + diag)],
            Stroke::new(1.0, diag_col),
        );
        painter.line_segment(
            [Pos2::new(pos.x - diag, pos.y + diag), Pos2::new(pos.x + diag, pos.y - diag)],
            Stroke::new(1.0, diag_col),
        );
        painter.circle_filled(pos, 1.8, core_col);
    }
}

fn paint_gradient_pill(painter: &egui::Painter, rect: Rect, left_col: Color32, right_col: Color32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    if rect.width() <= rect.height() {
        painter.rect_filled(rect, CornerRadius::same(5), left_col);
        return;
    }
    let r = rect.height() * 0.5;
    painter.circle_filled(Pos2::new(rect.min.x + r, rect.center().y), r, left_col);
    painter.circle_filled(Pos2::new(rect.max.x - r, rect.center().y), r, right_col);

    let mid = Rect::from_min_max(
        Pos2::new(rect.min.x + r, rect.min.y),
        Pos2::new(rect.max.x - r, rect.max.y),
    );
    let mut mesh = Mesh::default();
    push_quad_gradient(&mut mesh, mid, left_col, right_col, right_col, left_col);
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_bar_shimmer(painter: &egui::Painter, bar_rect: Rect, fill_rect: Rect, t: f32) {
    let phase = (t * 0.68).fract();
    let shimmer_w = (bar_rect.width() * 0.24).clamp(44.0, 140.0);
    let sx0 = bar_rect.min.x - shimmer_w + (bar_rect.width() + shimmer_w) * phase;
    let clip = fill_rect.shrink2(Vec2::new(2.0, 1.0));
    if clip.width() <= 2.0 || clip.height() <= 1.0 {
        return;
    }
    let band = Rect::from_min_size(Pos2::new(sx0, clip.min.y), Vec2::new(shimmer_w, clip.height())).intersect(clip);
    if band.width() <= 2.0 {
        return;
    }
    let clear = Color32::from_rgba_unmultiplied(255, 255, 255, 0);
    let bright = Color32::from_rgba_unmultiplied(255, 255, 255, 108);
    let mid_x = band.center().x;
    let left_half = Rect::from_min_max(band.min, Pos2::new(mid_x, band.max.y));
    let right_half = Rect::from_min_max(Pos2::new(mid_x, band.min.y), band.max);
    let mut mesh = Mesh::default();
    push_quad_gradient(&mut mesh, left_half, clear, bright, bright, clear);
    push_quad_gradient(&mut mesh, right_half, bright, clear, clear, bright);
    painter.add(egui::Shape::mesh(mesh));
}

fn push_quad_gradient(mesh: &mut Mesh, rect: Rect, tl: Color32, tr: Color32, br: Color32, bl: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

fn layout_single_line_elided(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    if galley.size().x <= max_width || max_width <= 24.0 {
        return galley;
    }
    let mut s = text.to_owned();
    while s.chars().count() > 4 {
        s.pop();
        let candidate = format!("{}…", s.trim_end());
        galley = painter.layout_no_wrap(candidate, font.clone(), color);
        if galley.size().x <= max_width {
            break;
        }
    }
    galley
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

#[inline]
fn hash01(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_banner_and_logo_decode_cleanly() {
        let (bw, bh, brgba) = decode_png_rgba(BANNER_PNG).expect("banner.png must decode cleanly");
        assert_eq!((bw, bh), (1280, 598));
        assert_eq!(brgba.len(), bw * bh * 4);
        assert!(brgba.chunks_exact(4).any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));

        let (lw, lh, lrgba) = decode_png_rgba(LOGO_PNG).expect("logo.png fallback must decode cleanly");
        assert!(lw > 100 && lh > 100);
        assert_eq!(lrgba.len(), lw * lh * 4);
    }

    #[test]
    fn localized_tips_cover_all_five_languages_and_seeds() {
        for lang in Language::ALL {
            let mut seen = std::collections::HashSet::new();
            for seed in 0..TIP_COUNT {
                let tip = localized_tip(lang, seed);
                assert!(!tip.trim().is_empty(), "empty tip for {lang:?} seed {seed}");
                assert!(seen.insert(tip), "duplicate tip for {lang:?} seed {seed}");
            }
            // Wrapping beyond TIP_COUNT stays deterministic and valid.
            assert_eq!(localized_tip(lang, TIP_COUNT), localized_tip(lang, 0));
            assert_eq!(localized_tip(lang, TIP_COUNT + 3), localized_tip(lang, 3));
        }
        // Distinct translations across languages.
        assert_ne!(localized_tip(Language::English, 0), localized_tip(Language::French, 0));
        assert_ne!(localized_tip(Language::English, 0), localized_tip(Language::Spanish, 0));
        assert_ne!(localized_tip(Language::English, 0), localized_tip(Language::Italian, 0));
        assert_ne!(localized_tip(Language::English, 0), localized_tip(Language::German, 0));
    }

    #[test]
    fn cover_uv_rect_preserves_aspect_without_stretching_across_ratios() {
        let img = Vec2::new(1280.0, 598.0);
        let screens = [
            Vec2::new(1024.0, 768.0),  // 4:3
            Vec2::new(1920.0, 1080.0), // 16:9
            Vec2::new(3440.0, 1440.0), // 21:9
            Vec2::new(5120.0, 1440.0), // 32:9
        ];
        for screen in screens {
            for zoom in [1.0f32, 1.04, 1.08] {
                let uv = cover_uv_rect(screen, img, zoom, Vec2::new(0.012, -0.008));
                assert!(uv.min.x >= -1e-5 && uv.min.y >= -1e-5, "UV min out of bounds for {screen:?}: {uv:?}");
                assert!(uv.max.x <= 1.0 + 1e-5 && uv.max.y <= 1.0 + 1e-5, "UV max out of bounds for {screen:?}: {uv:?}");
                let sampled_aspect = (uv.width() * img.x) / (uv.height() * img.y);
                let screen_aspect = screen.x / screen.y;
                assert!(
                    (sampled_aspect - screen_aspect).abs() < 0.01,
                    "aspect mismatch on {screen:?} zoom={zoom}: sampled={sampled_aspect}, screen={screen_aspect}"
                );
            }
        }
    }

    #[test]
    fn branded_loading_screen_renders_determinate_and_indeterminate_cleanly() {
        let ctx = egui::Context::default();
        let mut screen = BrandedLoadingScreen::new();
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0)));
        let mut out = ctx.run_ui(input, |ui| {
            screen.draw(
                ui,
                &LoadingScreenParams {
                    lang: Language::English,
                    headline: "Preparing Shaders…",
                    stage_label: "Compiling water, glass & crystal shaders…",
                    subtitle: localized_tip(Language::English, 4),
                    progress: Some(0.62),
                    elapsed_secs: 2.35,
                    show_cancel_hint: true,
                },
            );
            screen.draw(
                ui,
                &LoadingScreenParams {
                    lang: Language::German,
                    headline: "Lade Der Feenrat…",
                    stage_label: "Dekodiere Texturen & Charaktere…",
                    subtitle: localized_tip(Language::German, 2),
                    progress: None,
                    elapsed_secs: 4.10,
                    show_cancel_hint: false,
                },
            );
        });
        assert!(out.shapes.len() > 20, "loading screen must emit artwork, vignette, Lums, and card shapes");
        out.textures_delta.clear();
    }
}
