//! Dedicated Version History & Patch Notes screen (`Page::Changelog`) plus
//! the compact "What's New" current-update changelog card on `Page::Home`.

use std::path::PathBuf;

use egui::{Align, Color32, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

use crate::changelog::{self, ChangeKind, ReleaseNotes, RELEASES};
use crate::i18n::t;
use crate::settings::Language;
use crate::updater::{self, UpdateInfo, UpdateState, Updater};

use super::theme::*;
use super::{open_external_url, paint_focus_ring, primary_button, status_pill, Action, PageNav, RowNav};

fn change_kind_label(kind: ChangeKind, lang: Language) -> &'static str {
    match kind {
        ChangeKind::Added => t(lang, "Added", "Ajouté", "Añadido", "Aggiunto", "Neu"),
        ChangeKind::Improved => t(lang, "Improved", "Amélioré", "Mejorado", "Migliorato", "Verbessert"),
        ChangeKind::Fixed => t(lang, "Fixed", "Corrigé", "Corregido", "Corretto", "Behoben"),
    }
}

/// Which version entry is currently selected on the Version History screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VersionSelection {
    /// Incoming GitHub release discovered by the background updater.
    Incoming,
    /// Built-in release index into [`RELEASES`].
    BuiltIn(usize),
}

/// Interactive state for the dedicated Version History screen (`Page::Changelog`).
pub(super) struct ChangelogView {
    pub selected: VersionSelection,
    scroll_to_selected: bool,
}

impl Default for ChangelogView {
    fn default() -> Self {
        Self {
            selected: VersionSelection::BuiltIn(0),
            scroll_to_selected: false,
        }
    }
}

impl ChangelogView {
    pub fn reset(&mut self, has_incoming: bool) {
        self.selected = if has_incoming {
            VersionSelection::Incoming
        } else {
            VersionSelection::BuiltIn(0)
        };
        self.scroll_to_selected = true;
    }

    /// Selects a specific version by string (e.g. `"1.2.0"` or `"v1.2.0"`), for `--select`.
    pub fn select_version(&mut self, query: &str) {
        let clean = query.trim().trim_start_matches(['v', 'V']);
        if clean.eq_ignore_ascii_case("incoming") || clean.eq_ignore_ascii_case("update") {
            self.selected = VersionSelection::Incoming;
            self.scroll_to_selected = true;
            return;
        }
        if let Some(idx) = RELEASES.iter().position(|r| r.version.eq_ignore_ascii_case(clean)) {
            self.selected = VersionSelection::BuiltIn(idx);
            self.scroll_to_selected = true;
        }
    }

    /// Renders the dedicated Version History & Patch Notes screen.
    /// Returns `true` if the user clicked the Back button.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        updater: &mut Updater,
        page_nav: PageNav,
        lang: Language,
        actions: &mut Vec<Action>,
    ) -> bool {
        let p = current();
        let mut go_back = false;
        let incoming: Option<UpdateInfo> = match &updater.state {
            UpdateState::Available(info)
            | UpdateState::Downloading { info, .. }
            | UpdateState::Installing { info } => Some(info.clone()),
            _ => None,
        };
        let has_incoming = incoming.is_some();

        // Build ordered selection list so async update arrival never shifts what the user is reading.
        let mut order: Vec<VersionSelection> = Vec::with_capacity(RELEASES.len() + 1);
        if has_incoming {
            order.push(VersionSelection::Incoming);
        }
        for idx in 0..RELEASES.len() {
            order.push(VersionSelection::BuiltIn(idx));
        }
        let cur_pos = order.iter().position(|&s| s == self.selected).unwrap_or(0);
        if !order.is_empty() {
            self.selected = order[cur_pos];
            if page_nav.down {
                self.selected = order[(cur_pos + 1) % order.len()];
                self.scroll_to_selected = true;
            } else if page_nav.up {
                self.selected = order[(cur_pos + order.len() - 1) % order.len()];
                self.scroll_to_selected = true;
            }
        }

        let panel_w = ui.available_width().min(1180.0);
        ui.set_max_width(panel_w);

        // 1. Header bar: Title, installed version pill, update check action, Back button
        let mut trigger_check = false;
        let mut trigger_install: Option<UpdateInfo> = None;
        let mut trigger_restart: Option<PathBuf> = None;
        let mut trigger_open_url: Option<String> = None;

        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 42.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(t(
                        lang,
                        "Version History",
                        "Historique des versions",
                        "Historial de versiones",
                        "Cronologia versioni",
                        "Versionsverlauf",
                    ))
                    .font(display(34.0))
                    .color(p.ink),
                );
                ui.add_space(10.0);
                status_pill(
                    ui,
                    &format!(
                        "{} v{}",
                        t(lang, "Installed", "Installée", "Instalada", "Installata", "Installiert"),
                        updater::CURRENT_VERSION
                    ),
                    p.emerald,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t(lang, "Back", "Retour", "Volver", "Indietro", "Zurück"))
                                    .font(semibold(13.0))
                                    .color(p.ink),
                            )
                            .fill(p.surface)
                            .stroke(if p.dark { Stroke::NONE } else { Stroke::new(1.0, p.border) })
                            .corner_radius(7.0)
                            .min_size(Vec2::new(66.0, 28.0)),
                        )
                        .clicked()
                    {
                        go_back = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t(
                                    lang,
                                    "GitHub Releases",
                                    "Releases GitHub",
                                    "Versiones GitHub",
                                    "Release GitHub",
                                    "GitHub-Releases",
                                ))
                                .font(semibold(12.5))
                                .color(p.ink_muted),
                            )
                            .fill(p.recessed)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(7.0)
                            .min_size(Vec2::new(0.0, 28.0)),
                        )
                        .clicked()
                    {
                        trigger_open_url = Some(updater::RELEASES_PAGE_URL.to_owned());
                    }
                    if !crate::launcher::is_managed() {
                        match &updater.state {
                            UpdateState::ReadyToRestart { exe_path, version } => {
                                let label = match lang {
                                    Language::English => format!("Restart to v{version}"),
                                    Language::French => format!("Redémarrer (v{version})"),
                                    Language::Spanish => format!("Reiniciar a v{version}"),
                                    Language::Italian => format!("Riavvia a v{version}"),
                                    Language::German => format!("Neustart auf v{version}"),
                                };
                                let btn = ui.add(
                                    egui::Button::new(RichText::new(label).font(semibold(12.5)).color(p.on_emerald))
                                        .fill(p.emerald)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(7.0)
                                        .min_size(Vec2::new(0.0, 28.0)),
                                );
                                if btn.clicked() {
                                    trigger_restart = Some(exe_path.clone());
                                }
                            }
                            UpdateState::Available(info) if info.asset.is_some() => {
                                let label = match lang {
                                    Language::English => format!("Update to {}", info.tag_name),
                                    Language::French => format!("Mettre à jour ({})", info.tag_name),
                                    Language::Spanish => format!("Actualizar a {}", info.tag_name),
                                    Language::Italian => format!("Aggiorna a {}", info.tag_name),
                                    Language::German => format!("Update auf {}", info.tag_name),
                                };
                                let btn = ui.add(
                                    egui::Button::new(RichText::new(label).font(semibold(12.5)).color(p.on_accent))
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(7.0)
                                        .min_size(Vec2::new(0.0, 28.0)),
                                );
                                if btn.clicked() {
                                    trigger_install = Some(info.clone());
                                }
                            }
                            _ => {
                                let busy = updater.is_busy();
                                let label = match &updater.state {
                                    UpdateState::Checking { .. } => t(lang, "Checking…", "Vérification…", "Comprobando…", "Verifica…", "Suche…"),
                                    UpdateState::Downloading { .. } => t(lang, "Downloading…", "Téléchargement…", "Descargando…", "Download…", "Lade herunter…"),
                                    UpdateState::Installing { .. } => t(lang, "Installing…", "Installation…", "Instalando…", "Installazione…", "Installiere…"),
                                    _ => t(lang, "Check for Updates", "Vérifier les MAJ", "Buscar act.", "Cerca agg.", "Nach Updates suchen"),
                                };
                                let btn = ui.add_enabled(
                                    !busy,
                                    egui::Button::new(RichText::new(label).font(semibold(12.5)).color(p.ink))
                                        .fill(p.surface_hi)
                                        .stroke(if p.dark { Stroke::NONE } else { Stroke::new(1.0, p.border) })
                                        .corner_radius(7.0)
                                        .min_size(Vec2::new(0.0, 28.0)),
                                );
                                if btn.clicked() {
                                    trigger_check = true;
                                }
                            }
                        }
                    }
                });
            },
        );

        ui.add_space(4.0);
        // Live update status subtitle line
        let (status_line, status_col) = if crate::launcher::is_managed() {
            (
                t(
                    lang,
                    "RecompLauncher keeps Remaster Havoc up to date.",
                    "RecompLauncher maintient Remaster Havoc à jour.",
                    "RecompLauncher mantiene Remaster Havoc actualizado.",
                    "RecompLauncher mantiene Remaster Havoc aggiornato.",
                    "RecompLauncher hält Remaster Havoc aktuell.",
                )
                .to_owned(),
                p.emerald.gamma_multiply(0.92),
            )
        } else {
            match &updater.state {
                UpdateState::Available(info) => (
                    match lang {
                        Language::English => format!("Newer release {} is available on GitHub — select it on the left to view notes or install.", info.tag_name),
                        Language::French => format!("La nouvelle version {} est disponible sur GitHub — sélectionnez-la à gauche pour voir les notes ou l'installer.", info.tag_name),
                        Language::Spanish => format!("La nueva versión {} está disponible en GitHub — selecciónala a la izquierda para ver las notas o instalarla.", info.tag_name),
                        Language::Italian => format!("La nuova versione {} è disponibile su GitHub — selezionala a sinistra per le note o l'installazione.", info.tag_name),
                        Language::German => format!("Neue Version {} auf GitHub verfügbar — links auswählen, um Hinweise zu lesen oder zu installieren.", info.tag_name),
                    },
                    p.accent,
                ),
                UpdateState::Downloading { info, downloaded, total } => {
                    let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                    let msg = match lang {
                        Language::English => format!("Downloading Remaster Havoc {}… {pct}%", info.tag_name),
                        Language::French => format!("Téléchargement de Remaster Havoc {}… {pct} %", info.tag_name),
                        Language::Spanish => format!("Descargando Remaster Havoc {}… {pct}%", info.tag_name),
                        Language::Italian => format!("Download di Remaster Havoc {}… {pct}%", info.tag_name),
                        Language::German => format!("Lade Remaster Havoc {} herunter… {pct} %", info.tag_name),
                    };
                    (msg, p.accent)
                }
                UpdateState::Installing { info } => (
                    match lang {
                        Language::English => format!("Installing Remaster Havoc {}…", info.tag_name),
                        Language::French => format!("Installation de Remaster Havoc {}…", info.tag_name),
                        Language::Spanish => format!("Instalando Remaster Havoc {}…", info.tag_name),
                        Language::Italian => format!("Installazione di Remaster Havoc {}…", info.tag_name),
                        Language::German => format!("Installiere Remaster Havoc {}…", info.tag_name),
                    },
                    p.accent,
                ),
                UpdateState::ReadyToRestart { version, .. } => (
                    match lang {
                        Language::English => format!("Remaster Havoc v{version} is installed and ready — click Restart to apply."),
                        Language::French => format!("Remaster Havoc v{version} est installé — cliquez sur Redémarrer pour appliquer."),
                        Language::Spanish => format!("Remaster Havoc v{version} está instalado — pulsa Reiniciar para aplicarlo."),
                        Language::Italian => format!("Remaster Havoc v{version} è installato — clicca Riavvia per applicarlo."),
                        Language::German => format!("Remaster Havoc v{version} ist installiert — zum Anwenden auf Neustart klicken."),
                    },
                    p.emerald,
                ),
                UpdateState::UpToDate { latest, .. } => {
                    let msg = match (lang, latest.as_deref()) {
                        (Language::English, Some(tag)) => format!("You are running the latest version of Remaster Havoc (latest published release: {tag})."),
                        (Language::English, None) => "You are running the latest version of Remaster Havoc.".to_owned(),
                        (Language::French, Some(tag)) => format!("Vous utilisez la dernière version de Remaster Havoc (dernière publication : {tag})."),
                        (Language::French, None) => "Vous utilisez la dernière version de Remaster Havoc.".to_owned(),
                        (Language::Spanish, Some(tag)) => format!("Tienes la última versión de Remaster Havoc (última publicación: {tag})."),
                        (Language::Spanish, None) => "Tienes la última versión de Remaster Havoc.".to_owned(),
                        (Language::Italian, Some(tag)) => format!("Stai usando l'ultima versione di Remaster Havoc (ultima release: {tag})."),
                        (Language::Italian, None) => "Stai usando l'ultima versione di Remaster Havoc.".to_owned(),
                        (Language::German, Some(tag)) => format!("Du nutzt die neueste Version von Remaster Havoc (aktuelles Release: {tag})."),
                        (Language::German, None) => "Du nutzt die neueste Version von Remaster Havoc.".to_owned(),
                    };
                    (msg, p.emerald.gamma_multiply(0.92))
                }
                UpdateState::Failed { message, .. } => (
                    format!(
                        "{}: {message}",
                        t(lang, "Update check note", "Note de mise à jour", "Aviso de actualización", "Nota aggiornamento", "Update-Hinweis")
                    ),
                    p.berry,
                ),
                UpdateState::Checking { .. } => (
                    t(
                        lang,
                        "Checking GitHub for newer releases…",
                        "Recherche de nouvelles versions sur GitHub…",
                        "Buscando nuevas versiones en GitHub…",
                        "Verifica nuove versioni su GitHub…",
                        "Suche auf GitHub nach neuen Versionen…",
                    )
                    .to_owned(),
                    p.accent,
                ),
                UpdateState::Idle => (
                    match lang {
                        Language::English => format!("Browse release highlights and full patch notes across all {} versions.", RELEASES.len()),
                        Language::French => format!("Parcourez les points forts et notes de mise à jour des {} versions.", RELEASES.len()),
                        Language::Spanish => format!("Explora novedades y notas completas de las {} versiones.", RELEASES.len()),
                        Language::Italian => format!("Sfoglia le novità e le note di rilascio complete di tutte le {} versioni.", RELEASES.len()),
                        Language::German => format!("Durchstöbere Highlights und vollständige Patchnotes aller {} Versionen.", RELEASES.len()),
                    },
                    p.ink_muted,
                ),
            }
        };
        ui.label(RichText::new(status_line).font(body(13.2)).color(status_col));
        ui.add_space(10.0);

        // 2. Two-column master/detail view
        let body_h = (ui.available_height() - 6.0).max(220.0);
        let list_w = 248.0;
        let col_gap = 14.0;
        let detail_w = (panel_w - list_w - col_gap).max(320.0);

        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, body_h),
            Layout::left_to_right(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = col_gap;

                // Left column: Version selector list
                ui.allocate_ui_with_layout(
                    Vec2::new(list_w, body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("changelog_version_list")
                            .max_width(list_w)
                            .max_height(body_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                scroll_safe_frame().show(ui, |ui| {
                                let card_w = (list_w - 26.0).max(170.0);
                                ui.set_width(card_w);
                                ui.spacing_mut().item_spacing.y = 8.0;

                                if let Some(info) = &incoming {
                                    let is_sel = self.selected == VersionSelection::Incoming;
                                    let (rect, resp) = draw_version_list_item(
                                        ui,
                                        card_w,
                                        &info.tag_name,
                                        t(lang, "Available Update", "Mise à jour disponible", "Actualización disponible", "Aggiornamento disponibile", "Verfügbares Update"),
                                        t(lang, "GitHub Release", "Version GitHub", "Lanzamiento GitHub", "Release GitHub", "GitHub-Release"),
                                        Some((t(lang, "NEW", "NOUVEAU", "NUEVA", "NUOVA", "NEU"), p.accent)),
                                        is_sel,
                                        page_nav.show_focus && is_sel,
                                    );
                                    if resp.clicked() {
                                        self.selected = VersionSelection::Incoming;
                                    }
                                    if is_sel && self.scroll_to_selected {
                                        ui.scroll_to_rect(rect.expand(8.0), None);
                                        self.scroll_to_selected = false;
                                    }
                                }

                                for (rel_idx, rel) in RELEASES.iter().enumerate() {
                                    let is_sel = self.selected == VersionSelection::BuiltIn(rel_idx);
                                    let is_current = rel.version == updater::CURRENT_VERSION;
                                    let badge = if is_current {
                                        Some((t(lang, "CURRENT", "ACTUELLE", "ACTUAL", "ATTUALE", "AKTUELL"), p.emerald))
                                    } else {
                                        None
                                    };
                                    let (rect, resp) = draw_version_list_item(
                                        ui,
                                        card_w,
                                        &format!("v{}", rel.version),
                                        rel.title,
                                        rel.date,
                                        badge,
                                        is_sel,
                                        page_nav.show_focus && is_sel,
                                    );
                                    if resp.clicked() {
                                        self.selected = VersionSelection::BuiltIn(rel_idx);
                                    }
                                    if is_sel && self.scroll_to_selected {
                                        ui.scroll_to_rect(rect.expand(8.0), None);
                                        self.scroll_to_selected = false;
                                    }
                                }
                                });
                            });
                    },
                );

                // Right column: Selected version patch notes detail panel
                ui.allocate_ui_with_layout(
                    Vec2::new(detail_w, body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        egui::Frame::NONE
                            .fill(p.card_fill())
                            .stroke(Stroke::new(1.2, p.border))
                            .corner_radius(14.0)
                            .inner_margin(Margin::symmetric(22, 18))
                            .show(ui, |ui| {
                                let inner_w = (detail_w - 44.0).max(240.0);
                                let inner_h = (body_h - 36.0).max(160.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(inner_h);

                                match self.selected {
                                    VersionSelection::Incoming => {
                                        if let Some(info) = &incoming {
                                            draw_incoming_release_detail(
                                                ui,
                                                inner_w,
                                                inner_h,
                                                info,
                                                lang,
                                                &mut trigger_install,
                                                &mut trigger_open_url,
                                            );
                                        }
                                    }
                                    VersionSelection::BuiltIn(rel_idx) => {
                                        if let Some(rel) = RELEASES.get(rel_idx) {
                                            draw_builtin_release_detail(
                                                ui,
                                                inner_w,
                                                inner_h,
                                                rel,
                                                lang,
                                                &mut trigger_open_url,
                                            );
                                        }
                                    }
                                }
                            });
                    },
                );
            },
        );

        if trigger_check {
            updater.start_check(true);
        }
        if let Some(info) = trigger_install {
            updater.start_update(info);
        }
        if let Some(exe) = trigger_restart {
            actions.push(Action::RestartAfterUpdate(exe));
        }
        if let Some(url) = trigger_open_url {
            open_external_url(&url);
        }
        go_back
    }
}

/// Compact "What's New" current-update changelog card rendered directly on `Page::Home`.
/// Returns `true` when the user activates the "Version History & Patch Notes" button.
pub(super) fn draw_home_changelog_card(ui: &mut egui::Ui, panel_w: f32, lang: Language, nav: &mut RowNav) -> bool {
    let p = current();
    let rel = changelog::current_release();
    let mut open_history = false;
    let f_btn = nav.slot();

    egui::Frame::NONE
        .fill(if p.dark { p.card.gamma_multiply(0.76) } else { p.card })
        .stroke(if f_btn.highlight {
            Stroke::new(1.8, p.accent)
        } else {
            Stroke::new(1.0, p.border.gamma_multiply(0.95))
        })
        .corner_radius(12.0)
        .inner_margin(Margin::symmetric(18, 13))
        .show(ui, |ui| {
            let inner_w = (panel_w - 36.0).max(240.0);
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                badge_chip(
                    ui,
                    &format!("{} · v{}", t(lang, "WHAT'S NEW", "NOUVEAUTÉS", "NOVEDADES", "NOVITÀ", "NEU"), rel.version),
                    p.accent,
                );
                ui.add_space(4.0);
                ui.label(RichText::new(rel.title).font(semibold(14.5)).color(p.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new(t(
                                lang,
                                "Version History →",
                                "Historique →",
                                "Historial →",
                                "Cronologia →",
                                "Versionsverlauf →",
                            ))
                            .font(semibold(12.5))
                            .color(if f_btn.highlight { p.on_accent } else { p.accent }),
                        )
                        .fill(if f_btn.highlight { p.accent } else { p.surface })
                        .stroke(Stroke::new(1.0, p.accent.gamma_multiply(0.55)))
                        .corner_radius(7.0)
                        .min_size(Vec2::new(0.0, 26.0)),
                    );
                    if f_btn.apply_ring(ui, &resp) || resp.clicked() {
                        open_history = true;
                    }
                });
            });
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for item in rel.highlights {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (dot_r, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 2.8, p.accent.gamma_multiply(0.9));
                    ui.add(
                        egui::Label::new(RichText::new(*item).font(body(13.0)).color(p.ink_muted))
                            .wrap(),
                    );
                });
            }
        });

    open_history
}

#[allow(clippy::too_many_arguments)]
fn draw_version_list_item(
    ui: &mut egui::Ui,
    width: f32,
    version_label: &str,
    subtitle: &str,
    date_label: &str,
    badge: Option<(&str, Color32)>,
    selected: bool,
    focused: bool,
) -> (Rect, egui::Response) {
    let pal = current();
    let height = 66.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if selected {
        pal.card_hi
    } else if resp.hovered() {
        pal.card_hover
    } else if pal.dark {
        pal.card.gamma_multiply(0.75)
    } else {
        pal.card
    };
    let stroke = if focused {
        Stroke::new(2.2, pal.accent)
    } else if selected {
        Stroke::new(1.6, pal.accent.gamma_multiply(0.85))
    } else {
        Stroke::new(1.0, pal.border.gamma_multiply(if pal.dark { 0.55 } else { 0.85 }))
    };
    let p = ui.painter();
    p.rect_filled(rect, 10.0, fill);
    p.rect_stroke(rect, 10.0, stroke, StrokeKind::Inside);
    if focused {
        paint_focus_ring(ui, rect, 10.0);
    }

    let inner = rect.shrink2(Vec2::new(12.0, 8.0));
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_width(inner.width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.allocate_ui_with_layout(
                Vec2::new(inner.width(), 19.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(version_label)
                            .font(semibold(15.0))
                            .color(if selected { pal.ink } else { pal.ink.gamma_multiply(0.92) }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((tag, col)) = badge {
                            badge_chip(ui, tag, col);
                        } else {
                            ui.label(RichText::new(date_label).font(body(11.0)).color(pal.ink_muted.gamma_multiply(0.82)));
                        }
                    });
                },
            );
            ui.add(
                egui::Label::new(
                    RichText::new(subtitle)
                        .font(body(12.2))
                        .color(if selected { pal.accent } else { pal.ink_muted }),
                )
                .truncate(),
            );
            if badge.is_some() {
                ui.label(RichText::new(date_label).font(body(10.8)).color(pal.ink_muted.gamma_multiply(0.78)));
            }
        },
    );
    ui.advance_cursor_after_rect(rect);
    (rect, resp)
}

fn draw_builtin_release_detail(
    ui: &mut egui::Ui,
    inner_w: f32,
    inner_h: f32,
    rel: &ReleaseNotes,
    lang: Language,
    trigger_open_url: &mut Option<String>,
) {
    let p = current();
    let is_current = rel.version == updater::CURRENT_VERSION;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("v{}", rel.version)).font(display(28.0)).color(p.ink));
        ui.add_space(6.0);
        if is_current {
            badge_chip(
                ui,
                t(lang, "CURRENT VERSION", "VERSION ACTUELLE", "VERSIÓN ACTUAL", "VERSIONE ATTUALE", "AKTUELLE VERSION"),
                p.emerald,
            );
        } else {
            badge_chip(
                ui,
                t(lang, "PREVIOUS RELEASE", "VERSION PRÉCÉDENTE", "VERSIÓN ANTERIOR", "VERSIONE PRECEDENTE", "FRÜHERE VERSION"),
                p.ink_muted,
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tag_url = format!("{}/tag/v{}", updater::RELEASES_PAGE_URL, rel.version);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(t(lang, "View on GitHub", "Voir sur GitHub", "Ver en GitHub", "Vedi su GitHub", "Auf GitHub ansehen"))
                            .font(semibold(12.0))
                            .color(p.ink_muted),
                    )
                    .fill(p.recessed)
                    .stroke(if p.dark { Stroke::NONE } else { Stroke::new(1.0, p.border) })
                    .corner_radius(6.0)
                    .min_size(Vec2::new(0.0, 24.0)),
                )
                .clicked()
            {
                *trigger_open_url = Some(tag_url);
            }
            ui.label(RichText::new(rel.date).font(body(12.5)).color(p.ink_muted.gamma_multiply(0.85)));
        });
    });

    ui.add_space(4.0);
    ui.label(RichText::new(rel.title).font(semibold(18.0)).color(p.accent));
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(rel.summary).font(body(13.8)).color(p.ink_muted)).wrap());

    ui.add_space(10.0);
    let sep = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover()).0;
    ui.painter().rect_filled(sep, 0.0, p.divider);
    ui.add_space(10.0);

    let scroll_h = (inner_h - 118.0).max(100.0);
    egui::ScrollArea::vertical()
        .id_salt(("changelog_detail_scroll", rel.version))
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            scroll_safe_frame().show(ui, |ui| {
            ui.set_width((inner_w - 28.0).max(190.0));
            ui.spacing_mut().item_spacing.y = 6.0;
            for group in rel.sections {
                let col = match group.kind {
                    ChangeKind::Added => p.emerald,
                    ChangeKind::Improved => p.cyan,
                    ChangeKind::Fixed => p.amber,
                };
                ui.add_space(4.0);
                badge_chip(ui, change_kind_label(group.kind, lang), col);
                ui.add_space(2.0);
                for item in group.items {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 9.0;
                        let (dot_r, _) = ui.allocate_exact_size(Vec2::new(8.0, 18.0), Sense::hover());
                        ui.painter().circle_filled(dot_r.center(), 3.0, col);
                        ui.add(
                            egui::Label::new(
                                RichText::new(*item)
                                    .font(body(13.8))
                                    .color(p.ink.gamma_multiply(0.94)),
                            )
                            .wrap(),
                        );
                    });
                }
                ui.add_space(8.0);
            }
            });
        });
}

fn draw_incoming_release_detail(
    ui: &mut egui::Ui,
    inner_w: f32,
    inner_h: f32,
    info: &UpdateInfo,
    lang: Language,
    trigger_install: &mut Option<UpdateInfo>,
    trigger_open_url: &mut Option<String>,
) {
    let p = current();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&info.tag_name).font(display(28.0)).color(p.ink));
        ui.add_space(6.0);
        badge_chip(
            ui,
            t(lang, "AVAILABLE UPDATE", "MISE À JOUR DISPONIBLE", "ACTUALIZACIÓN DISPONIBLE", "AGGIORNAMENTO DISPONIBILE", "VERFÜGBARES UPDATE"),
            p.accent,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button(t(lang, "Open on GitHub", "Ouvrir sur GitHub", "Abrir en GitHub", "Apri su GitHub", "Auf GitHub öffnen"))
                .clicked()
            {
                *trigger_open_url = Some(info.html_url.clone());
            }
            if let Some(asset) = &info.asset {
                let base = t(lang, "Update & Restart", "Mettre à jour & redémarrer", "Actualizar y reiniciar", "Aggiorna e riavvia", "Updaten & Neustarten");
                let label = if asset.size > 0 {
                    format!("{base} ({})", updater::format_bytes(asset.size))
                } else {
                    base.to_owned()
                };
                if primary_button(ui, &label).clicked() {
                    *trigger_install = Some(info.clone());
                }
            }
        });
    });

    ui.add_space(6.0);
    let upgrade_line = match lang {
        Language::English => format!("Upgrade from v{} to {} — your saves, settings, and Rayman 3 files are preserved.", updater::CURRENT_VERSION, info.tag_name),
        Language::French => format!("Mise à niveau de v{} vers {} — vos sauvegardes, paramètres et fichiers Rayman 3 sont conservés.", updater::CURRENT_VERSION, info.tag_name),
        Language::Spanish => format!("Actualiza de v{} a {} — tus partidas, ajustes y archivos de Rayman 3 se conservan.", updater::CURRENT_VERSION, info.tag_name),
        Language::Italian => format!("Aggiorna da v{} a {} — salvataggi, impostazioni e file di Rayman 3 restano intatti.", updater::CURRENT_VERSION, info.tag_name),
        Language::German => format!("Upgrade von v{} auf {} — Spielstände, Einstellungen und Rayman-3-Dateien bleiben erhalten.", updater::CURRENT_VERSION, info.tag_name),
    };
    ui.label(RichText::new(upgrade_line).font(body(13.8)).color(p.ink_muted));
    ui.add_space(10.0);
    let sep = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover()).0;
    ui.painter().rect_filled(sep, 0.0, p.divider);
    ui.add_space(10.0);

    let scroll_h = (inner_h - 110.0).max(100.0);
    egui::ScrollArea::vertical()
        .id_salt(("changelog_incoming_scroll", &info.tag_name))
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            scroll_safe_frame().show(ui, |ui| {
            ui.set_width((inner_w - 28.0).max(190.0));
            let body_text = if info.notes.trim().is_empty() {
                info.summary.as_str()
            } else {
                info.notes.as_str()
            };
            for raw_line in body_text.lines() {
                let line = raw_line.trim();
                if line.is_empty() {
                    ui.add_space(6.0);
                    continue;
                }
                if let Some(heading) = line.strip_prefix("### ").or_else(|| line.strip_prefix("## ")).or_else(|| line.strip_prefix("# ")) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(heading.trim()).font(semibold(15.5)).color(p.accent));
                } else if let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (dot_r, _) = ui.allocate_exact_size(Vec2::new(8.0, 18.0), Sense::hover());
                        ui.painter().circle_filled(dot_r.center(), 2.8, p.accent);
                        ui.add(egui::Label::new(RichText::new(bullet.trim()).font(body(13.8)).color(p.ink.gamma_multiply(0.94))).wrap());
                    });
                } else {
                    ui.add(egui::Label::new(RichText::new(line).font(body(13.8)).color(p.ink_muted)).wrap());
                }
            }
            });
        });
}

fn badge_chip(ui: &mut egui::Ui, label: &str, color: Color32) {
    let p = current();
    egui::Frame::NONE
        .fill(p.tint_fill(color))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).font(semibold(11.0)).color(color));
        });
}
