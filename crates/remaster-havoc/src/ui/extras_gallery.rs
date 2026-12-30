//! Extras Gallery: Cutscene Theater (`.bik` Bink movie browser) and
//! Soundtrack Jukebox (Ubisoft DARE `.HXC` world music player with live
//! 16-band spectrum equalizer).
//!
//! Self-contained UI & lightweight `cpal` playback module designed to integrate
//! cleanly into `ui/mod.rs` and `main.rs` across both Light and Dark themes and
//! all 5 Rayman 3 languages (English, French, Spanish, Italian, German).

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use egui::{
    Align, Align2, Color32, FontId, Key, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, TextEdit, Vec2,
};
use r3_data::sound::{
    AudioArchives, DecodedAudio, EventAction, ResolvedSegment, SoundBank, WaveKey, LANG_EN,
};
use r3_sim::campaign::{find_stage, world_by_env, CAMPAIGN_WORLDS};

use crate::data::GameData;
use crate::gamepad::GamepadFrame;
use crate::i18n::{self, t};
use crate::settings::{AudioSettings, Language};
use crate::ui::theme::{
    body, current, display, paint_horizontal_scroll_fades, scroll_safe_frame, semibold,
    status_pill, UiPalette,
};

/// Minimum track length (in seconds) required for a DARE music cue to appear
/// in the Soundtrack Jukebox, filtering out short SFX & fanfare clips.
const MIN_TRACK_DURATION_SECS: f32 = 8.0;

/// Number of frequency bands rendered in the live Jukebox equalizer.
const EQ_BANDS: usize = 16;

/// World group identifier assigned to non-campaign bonus / minigame sound banks.
const BONUS_WORLD_ENV: u8 = 10;

/// Logarithmically spaced center frequencies (Hz) for the 16-band RBJ bandpass
/// equalizer filter bank (`55 Hz .. 10.5 kHz`).
const EQ_FREQS_HZ: [f32; EQ_BANDS] = [
    55.0, 80.0, 115.0, 165.0, 230.0, 320.0, 450.0, 630.0, 880.0, 1250.0, 1750.0, 2500.0, 3500.0,
    5000.0, 7200.0, 10500.0,
];

/// Perceptual pink-spectrum tilt weights so treble bars stay lively alongside
/// bass-heavy Rayman 3 funk/disco tracks.
const EQ_BAND_GAIN: [f32; EQ_BANDS] = [
    1.15, 1.10, 1.12, 1.18, 1.25, 1.35, 1.48, 1.62, 1.78, 1.96, 2.15, 2.38, 2.65, 2.95, 3.30, 3.70,
];

// ===========================================================================
// Public API
// ===========================================================================

/// Active sub-screen inside [`ExtrasGallery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryTab {
    Cutscenes,
    Jukebox,
}

/// High-level action emitted by [`ExtrasGallery::show`] for the parent app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GalleryAction {
    /// Request fullscreen Bink `.bik` cutscene playback via `crate::video`.
    PlayCutscene { path: PathBuf, title: String },
}

/// Interactive Extras Gallery hosting Cutscene Theater and Soundtrack Jukebox.
pub struct ExtrasGallery {
    tab: GalleryTab,

    // --- Cutscene Theater state ---
    cutscenes_dir: Option<PathBuf>,
    cutscenes_lang: Option<Language>,
    cutscenes: Vec<CutsceneEntry>,
    cutscene_filter: CutsceneFilter,
    cutscene_focus: usize,
    cutscene_scroll_focus: bool,
    ffmpeg_ready: Option<bool>,

    // --- Soundtrack Jukebox state ---
    jukebox_dir: Option<PathBuf>,
    jukebox_scan_rx: Option<Receiver<Result<JukeboxCatalog, String>>>,
    jukebox_catalog: Option<Result<JukeboxCatalog, String>>,
    jukebox_search: String,
    jukebox_world_filter: Option<u8>,
    jukebox_focus: usize,
    jukebox_scroll_focus: bool,
    jukebox_worlds_scroll_x: f32,
    jukebox_worlds_scroll_delta: f32,

    // --- Background track decode & playback state ---
    archives: Option<Arc<AudioArchives>>,
    decode_gen: u64,
    decode_rx: Option<Receiver<(u64, usize, Result<Arc<DecodedTrack>, String>)>>,
    loading_track_idx: Option<usize>,
    active_track_idx: Option<usize>,
    decode_error: Option<String>,
    player: JukeboxPlayer,

    // --- Equalizer UI animation state ---
    eq_smoothed: [f32; EQ_BANDS],
    eq_peaks: [f32; EQ_BANDS],
    focus_visible: bool,
}

impl Default for ExtrasGallery {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ExtrasGallery {
    fn drop(&mut self) {
        self.stop_playback();
    }
}

impl ExtrasGallery {
    /// Creates a new lazily-initialized [`ExtrasGallery`] (no disk scan or audio
    /// device initialization occurs until opened/shown).
    pub fn new() -> Self {
        Self {
            tab: GalleryTab::Cutscenes,
            cutscenes_dir: None,
            cutscenes_lang: None,
            cutscenes: Vec::new(),
            cutscene_filter: CutsceneFilter::All,
            cutscene_focus: 0,
            cutscene_scroll_focus: false,
            ffmpeg_ready: None,
            jukebox_dir: None,
            jukebox_scan_rx: None,
            jukebox_catalog: None,
            jukebox_search: String::new(),
            jukebox_world_filter: None,
            jukebox_focus: 0,
            jukebox_scroll_focus: false,
            jukebox_worlds_scroll_x: 0.0,
            jukebox_worlds_scroll_delta: 0.0,
            archives: None,
            decode_gen: 0,
            decode_rx: None,
            loading_track_idx: None,
            active_track_idx: None,
            decode_error: None,
            player: JukeboxPlayer::new(),
            eq_smoothed: [0.0; EQ_BANDS],
            eq_peaks: [0.0; EQ_BANDS],
            focus_visible: false,
        }
    }

    /// Switches to `tab` and prepares focus/status state cleanly.
    pub fn open(&mut self, tab: GalleryTab) {
        self.tab = tab;
        if tab == GalleryTab::Cutscenes && self.ffmpeg_ready == Some(false) {
            // Re-check once when returning from Options → Data & Updates after installing FFmpeg.
            self.ffmpeg_ready = None;
        }
        self.cutscene_scroll_focus = true;
        self.jukebox_scroll_focus = true;
    }

    /// Immediately stops Soundtrack Jukebox playback and releases the `cpal`
    /// output stream (safe to call anytime, including when leaving Extras,
    /// launching a level, or closing the app).
    pub fn stop_playback(&mut self) {
        self.decode_gen = self.decode_gen.wrapping_add(1);
        self.decode_rx = None;
        self.loading_track_idx = None;
        self.active_track_idx = None;
        self.player.stop_and_release();
        self.eq_smoothed = [0.0; EQ_BANDS];
        self.eq_peaks = [0.0; EQ_BANDS];
    }

    /// True whenever the Soundtrack Jukebox is currently playing, paused on an
    /// active track, or decoding a requested track (so ambient Main Menu BGM
    /// cleanly yields without overlapping).
    pub fn owns_audio(&self) -> bool {
        self.active_track_idx.is_some()
            || self.loading_track_idx.is_some()
            || self.player.is_playing()
    }

    /// Updates the live playback volume (`0.0..=1.0`, lock-free).
    pub fn set_volume(&mut self, vol: f32) {
        self.player.set_volume(vol);
    }

    /// Clears all cached `.bik` and `.HXC` scan results after the game folder changes.
    pub fn data_changed(&mut self) {
        self.stop_playback();
        self.cutscenes_dir = None;
        self.cutscenes_lang = None;
        self.cutscenes.clear();
        self.cutscene_focus = 0;
        self.ffmpeg_ready = None;
        self.jukebox_dir = None;
        self.jukebox_scan_rx = None;
        self.jukebox_catalog = None;
        self.jukebox_focus = 0;
        self.archives = None;
        self.active_track_idx = None;
        self.decode_error = None;
    }

    /// Draws the active Extras Gallery screen (`Cutscene Theater` or `Soundtrack Jukebox`).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        data: &Result<GameData, String>,
        lang: Language,
        audio_settings: AudioSettings,
        pad: GamepadFrame,
    ) -> Option<GalleryAction> {
        // Keep Jukebox volume continuously synchronized with live AudioSettings.
        let effective_vol = effective_jukebox_volume(audio_settings);
        self.set_volume(effective_vol);

        // Poll async background Jukebox scan & track decoding.
        self.poll_background_tasks(ui);

        let typing = ui.ctx().egui_wants_keyboard_input();
        let (kb_up, kb_down, kb_enter, kb_space, mouse_moved) = ui.input(|i| {
            (
                !typing && i.key_pressed(Key::ArrowUp),
                !typing && i.key_pressed(Key::ArrowDown),
                !typing && i.key_pressed(Key::Enter),
                !typing && i.key_pressed(Key::Space),
                i.pointer.delta().length_sq() > 2.0,
            )
        });
        if mouse_moved {
            self.focus_visible = false;
        }
        if kb_up || kb_down || pad.nav_up || pad.nav_down || pad.l1_pressed || pad.r1_pressed {
            self.focus_visible = true;
        }

        // LB / RB switches seamlessly between Cutscene Theater and Soundtrack Jukebox.
        if pad.l1_pressed || pad.r1_pressed {
            let next = match self.tab {
                GalleryTab::Cutscenes => GalleryTab::Jukebox,
                GalleryTab::Jukebox => GalleryTab::Cutscenes,
            };
            self.open(next);
        }

        let p = current();
        let panel_w = ui.max_rect().width().min(960.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);

        // Header row: screen title + compact tab switcher pills
        self.draw_header(ui, panel_w, lang, p);
        ui.add_space(12.0);

        let Ok(game_data) = data else {
            self.draw_no_data_notice(ui, panel_w, lang, p);
            return None;
        };

        let mut action = None;
        match self.tab {
            GalleryTab::Cutscenes => {
                self.ensure_cutscenes_scanned(&game_data.dir, lang);
                let nav_up = kb_up || pad.nav_up;
                let nav_down = kb_down || pad.nav_down;
                let confirm = kb_enter || kb_space || pad.south_pressed;
                action = self.show_cutscenes(ui, panel_w, lang, nav_up, nav_down, confirm);
            }
            GalleryTab::Jukebox => {
                self.ensure_jukebox_scanned(&game_data.dir);
                let nav_up = kb_up || pad.nav_up;
                let nav_down = kb_down || pad.nav_down;
                let confirm = kb_enter || pad.south_pressed;
                let toggle_play = kb_space || pad.west_pressed;
                self.show_jukebox(
                    ui,
                    &game_data.dir,
                    panel_w,
                    lang,
                    audio_settings,
                    nav_up,
                    nav_down,
                    confirm,
                    toggle_play,
                );
            }
        }

        // Stop Jukebox music right before launching a fullscreen Bink cutscene so
        // cutscene audio and Jukebox audio never collide.
        if action.is_some() {
            self.stop_playback();
        }
        action
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, panel_w: f32, lang: Language, p: UiPalette) {
        let title = match self.tab {
            GalleryTab::Cutscenes => t(
                lang,
                "Cutscene Theater",
                "Cinémathèque",
                "Sala de cinemáticas",
                "Sala filmati",
                "Videothek",
            ),
            GalleryTab::Jukebox => t(
                lang,
                "Soundtrack Jukebox",
                "Jukebox musical",
                "Jukebox de banda sonora",
                "Jukebox colonna sonora",
                "Soundtrack-Jukebox",
            ),
        };
        let subtitle = match self.tab {
            GalleryTab::Cutscenes => t(
                lang,
                "Rewatch Rayman 3 story FMVs, Teensie Doctor interludes, and bonus shorts in fullscreen.",
                "Revoyez les cinématiques de l'histoire, les intermèdes des Docteurs Ptizêtres et les courts-métrages bonus.",
                "Vuelve a ver las cinemáticas de la historia, los interludios de los Doctores Diminutos y los cortos extra.",
                "Rivedi i filmati della storia, gli intermezzi dei Dottori Teens e i corti bonus a schermo intero.",
                "Sieh dir Rayman 3-Zwischensequenzen, Kleinling-Doktor-Intermezzi und Bonus-Clips im Vollbild an.",
            ),
            GalleryTab::Jukebox => t(
                lang,
                "Stream Rayman 3's original DARE world themes straight from your game's sound banks.",
                "Écoutez les thèmes musicaux originaux de Rayman 3 directement depuis les banques audio du jeu.",
                "Escucha los temas musicales originales de Rayman 3 directamente desde los bancos de sonido del juego.",
                "Ascolta i brani musicali originali di Rayman 3 direttamente dai banchi audio del gioco.",
                "Höre Rayman 3s originale DARE-Weltmusik direkt aus den Soundbänken deiner Installation.",
            ),
        };

        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 44.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new(title).font(display(34.0)).color(p.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let tabs = [
                        (
                            GalleryTab::Cutscenes,
                            t(
                                lang,
                                "Cutscenes",
                                "Cinématiques",
                                "Cinemáticas",
                                "Filmati",
                                "Videos",
                            ),
                        ),
                        (
                            GalleryTab::Jukebox,
                            t(lang, "Jukebox", "Jukebox", "Jukebox", "Jukebox", "Jukebox"),
                        ),
                    ];
                    egui::Frame::NONE
                        .fill(p.surface)
                        .stroke(if p.dark {
                            Stroke::NONE
                        } else {
                            Stroke::new(1.0, p.border)
                        })
                        .corner_radius(9.0)
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.horizontal(|ui| {
                                for (tab_val, label) in tabs {
                                    let active = self.tab == tab_val;
                                    let btn = egui::Button::new(
                                        RichText::new(label).font(semibold(13.5)).color(if active {
                                            p.on_accent
                                        } else {
                                            p.ink
                                        }),
                                    )
                                    .fill(if active {
                                        p.accent
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(6.5)
                                    .min_size(Vec2::new(98.0, 28.0));
                                    if ui.add(btn).clicked() && !active {
                                        self.open(tab_val);
                                    }
                                }
                            });
                        });
                });
            },
        );
        ui.label(RichText::new(subtitle).font(body(14.0)).color(p.ink_muted));
    }

    fn draw_no_data_notice(&self, ui: &mut egui::Ui, panel_w: f32, lang: Language, p: UiPalette) {
        egui::Frame::NONE
            .fill(p.card_fill())
            .stroke(Stroke::new(1.0, p.berry.gamma_multiply(0.55)))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(20, 18))
            .show(ui, |ui| {
                ui.set_width((panel_w - 40.0).max(260.0));
                ui.label(
                    RichText::new(t(
                        lang,
                        "Rayman 3 installation required",
                        "Installation de Rayman 3 requise",
                        "Se requiere la instalación de Rayman 3",
                        "Installazione di Rayman 3 richiesta",
                        "Rayman 3-Installation erforderlich",
                    ))
                    .font(semibold(17.0))
                    .color(p.berry),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t(
                        lang,
                        "Select your Rayman 3 game folder in Options → Data & Updates to browse cutscenes and soundtrack music.",
                        "Indiquez votre dossier Rayman 3 dans Options → Données & MAJ pour accéder aux cinématiques et à la bande-son.",
                        "Indica tu carpeta de Rayman 3 en Opciones → Datos y act. para ver cinemáticas y escuchar la banda sonora.",
                        "Seleziona la cartella di Rayman 3 in Opzioni → Dati e agg. per accedere ai filmati e alla colonna sonora.",
                        "Wähle deinen Rayman-3-Ordner unter Optionen → Daten & Updates, um Videos und Soundtrack freizuschalten.",
                    ))
                    .font(body(14.0))
                    .color(p.ink_muted),
                );
            });
    }

    fn poll_background_tasks(&mut self, ui: &egui::Ui) {
        if let Some(rx) = &self.jukebox_scan_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.jukebox_scan_rx = None;
                    self.jukebox_catalog = Some(res);
                    self.jukebox_focus = 0;
                    ui.ctx().request_repaint();
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.jukebox_scan_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(60));
                }
            }
        }

        if let Some(rx) = &self.decode_rx {
            match rx.try_recv() {
                Ok((gen, track_idx, result)) => {
                    self.decode_rx = None;
                    if gen == self.decode_gen {
                        self.loading_track_idx = None;
                        match result {
                            Ok(decoded) => {
                                self.decode_error = None;
                                self.active_track_idx = Some(track_idx);
                                self.player.play_track(decoded);
                            }
                            Err(e) => {
                                log::warn!("jukebox: failed to decode track #{track_idx}: {e}");
                                self.decode_error = Some(e);
                            }
                        }
                        ui.ctx().request_repaint();
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.decode_rx = None;
                    self.loading_track_idx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(32));
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Cutscene Theater implementation
    // -----------------------------------------------------------------------

    fn ensure_cutscenes_scanned(&mut self, data_dir: &Path, lang: Language) {
        if self.ffmpeg_ready.is_none() {
            self.ffmpeg_ready = Some(crate::video::is_ffmpeg_available());
        }
        let need_scan = self.cutscenes_dir.as_deref() != Some(data_dir)
            || self.cutscenes_lang != Some(lang);
        if need_scan {
            self.cutscenes = scan_cutscenes(data_dir, lang);
            self.cutscenes_dir = Some(data_dir.to_path_buf());
            self.cutscenes_lang = Some(lang);
            if self.cutscene_focus >= self.cutscenes.len() {
                self.cutscene_focus = 0;
            }
        }
    }

    fn show_cutscenes(
        &mut self,
        ui: &mut egui::Ui,
        panel_w: f32,
        lang: Language,
        nav_up: bool,
        nav_down: bool,
        confirm: bool,
    ) -> Option<GalleryAction> {
        let p = current();
        let ffmpeg_ok = self.ffmpeg_ready.unwrap_or(false);

        // Status & category filter bar
        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 34.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let filters = [
                    (
                        CutsceneFilter::All,
                        t(lang, "All", "Tout", "Todo", "Tutti", "Alle"),
                    ),
                    (
                        CutsceneFilter::Story,
                        t(lang, "Story", "Histoire", "Historia", "Storia", "Story"),
                    ),
                    (
                        CutsceneFilter::Bonus,
                        t(lang, "Bonus", "Bonus", "Extras", "Bonus", "Bonus"),
                    ),
                ];
                ui.spacing_mut().item_spacing.x = 6.0;
                for (f_val, label) in filters {
                    let active = self.cutscene_filter == f_val;
                    let btn = egui::Button::new(RichText::new(label).font(semibold(13.0)).color(
                        if active { p.on_accent } else { p.ink },
                    ))
                    .fill(if active { p.accent } else { p.surface })
                    .stroke(if active || p.dark {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, p.border)
                    })
                    .corner_radius(8.0)
                    .min_size(Vec2::new(72.0, 28.0));
                    if ui.add(btn).clicked() && !active {
                        self.cutscene_filter = f_val;
                        self.cutscene_focus = 0;
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ffmpeg_ok {
                        status_pill(
                            ui,
                            t(
                                lang,
                                "FFmpeg Ready",
                                "FFmpeg prêt",
                                "FFmpeg listo",
                                "FFmpeg pronto",
                                "FFmpeg bereit",
                            ),
                            p.emerald,
                        );
                    } else {
                        status_pill(
                            ui,
                            t(
                                lang,
                                "FFmpeg Missing",
                                "FFmpeg manquant",
                                "Falta FFmpeg",
                                "FFmpeg assente",
                                "FFmpeg fehlt",
                            ),
                            p.amber,
                        );
                    }
                    let count_text = match lang {
                        Language::English => format!("{} movie(s)", self.cutscenes.len()),
                        Language::French => format!("{} vidéo(s)", self.cutscenes.len()),
                        Language::Spanish => format!("{} vídeo(s)", self.cutscenes.len()),
                        Language::Italian => format!("{} filmato/i", self.cutscenes.len()),
                        Language::German => format!("{} Video(s)", self.cutscenes.len()),
                    };
                    ui.label(RichText::new(count_text).font(semibold(13.0)).color(p.ink_muted));
                });
            },
        );

        // Helpful localized hint pointing to Options → Data & Updates when FFmpeg is unavailable
        if !ffmpeg_ok {
            ui.add_space(8.0);
            let mut recheck = false;
            egui::Frame::NONE
                .fill(p.warn_bg)
                .stroke(Stroke::new(1.0, p.amber.gamma_multiply(0.65)))
                .corner_radius(10.0)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 32.0).max(260.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width((panel_w - 170.0).max(180.0));
                            ui.label(
                                RichText::new(t(
                                    lang,
                                    "FFmpeg is needed to play Bink (.bik) cutscenes",
                                    "FFmpeg est requis pour lire les cinématiques Bink (.bik)",
                                    "Se necesita FFmpeg para reproducir cinemáticas Bink (.bik)",
                                    "FFmpeg è necessario per riprodurre i filmati Bink (.bik)",
                                    "FFmpeg wird benötigt, um Bink-Videos (.bik) abzuspielen",
                                ))
                                .font(semibold(14.0))
                                .color(p.amber),
                            );
                            ui.label(
                                RichText::new(t(
                                    lang,
                                    "Open Options → Data & Updates to install FFmpeg in one click, then return here.",
                                    "Ouvrez Options → Données & MAJ pour installer FFmpeg en un clic, puis revenez ici.",
                                    "Abre Opciones → Datos y act. para instalar FFmpeg con un clic y vuelve aquí.",
                                    "Apri Opzioni → Dati e agg. per installare FFmpeg con un clic, poi torna qui.",
                                    "Öffne Optionen → Daten & Updates, um FFmpeg mit einem Klick zu installieren.",
                                ))
                                .font(body(13.0))
                                .color(p.ink),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let btn = egui::Button::new(
                                RichText::new(t(
                                    lang,
                                    "Re-check",
                                    "Revérifier",
                                    "Comprobar",
                                    "Ricontrolla",
                                    "Neu prüfen",
                                ))
                                .font(semibold(13.0))
                                .color(p.ink),
                            )
                            .fill(p.surface)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(7.0)
                            .min_size(Vec2::new(96.0, 28.0));
                            if ui.add(btn).clicked() {
                                recheck = true;
                            }
                        });
                    });
                });
            if recheck {
                self.ffmpeg_ready = Some(crate::video::is_ffmpeg_available());
            }
        }

        ui.add_space(10.0);

        let visible_indices: Vec<usize> = self
            .cutscenes
            .iter()
            .enumerate()
            .filter(|(_, c)| self.cutscene_filter.matches(c.category))
            .map(|(i, _)| i)
            .collect();

        if visible_indices.is_empty() {
            egui::Frame::NONE
                .fill(p.card_fill())
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(12.0)
                .inner_margin(Margin::symmetric(20, 22))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 40.0).max(260.0));
                    ui.label(
                        RichText::new(t(
                            lang,
                            "No Bink (.bik) cutscenes were found in your Rayman 3 Videos folder.",
                            "Aucune cinématique Bink (.bik) trouvée dans le dossier Videos de Rayman 3.",
                            "No se encontraron cinemáticas Bink (.bik) en la carpeta Videos de Rayman 3.",
                            "Nessun filmato Bink (.bik) trovato nella cartella Videos di Rayman 3.",
                            "Keine Bink-Videos (.bik) im Videos-Ordner deiner Rayman-3-Installation gefunden.",
                        ))
                        .font(body(14.5))
                        .color(p.ink_muted),
                    );
                });
            return None;
        }

        if self.cutscene_focus >= visible_indices.len() {
            self.cutscene_focus = visible_indices.len() - 1;
        }
        if nav_down {
            self.cutscene_focus = (self.cutscene_focus + 1) % visible_indices.len();
            self.cutscene_scroll_focus = true;
        } else if nav_up {
            self.cutscene_focus =
                (self.cutscene_focus + visible_indices.len() - 1) % visible_indices.len();
            self.cutscene_scroll_focus = true;
        }

        let mut action: Option<GalleryAction> = None;
        let scroll_focus = std::mem::take(&mut self.cutscene_scroll_focus);
        let focus_visible = self.focus_visible;
        let mut hovered_row: Option<usize> = None;

        ScrollArea::vertical()
            .id_salt("extras_cutscene_theater_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_safe_frame().show(ui, |ui| {
                let row_outer_w = (panel_w - 30.0).max(260.0);
                ui.set_width(row_outer_w);
                let card_inner_w = (row_outer_w - 32.0).max(220.0);

                for (vis_idx, &entry_idx) in visible_indices.iter().enumerate() {
                    let entry = &self.cutscenes[entry_idx];
                    let is_focused = self.cutscene_focus == vis_idx;
                    let show_ring = focus_visible && is_focused;
                    let title = cutscene_title(&entry.stem_lower, lang);
                    let badge_col = cutscene_badge_color(entry.category, p);
                    let cat_label = cutscene_category_label(entry.category, lang);

                    let frame_resp = egui::Frame::NONE
                        .fill(if show_ring { p.card_hi } else { p.card_fill() })
                        .stroke(Stroke::new(
                            if show_ring { 2.0 } else { 1.0 },
                            if show_ring { p.accent } else { p.border },
                        ))
                        .corner_radius(11.0)
                        .inner_margin(Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_width(card_inner_w);
                            ui.horizontal(|ui| {
                                // Clickable left info area (non-overlapping with the Play button)
                                let info_resp = ui
                                    .horizontal(|ui| {
                                        let (badge_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(38.0, 38.0),
                                            Sense::hover(),
                                        );
                                        paint_film_badge(
                                            ui.painter(),
                                            badge_rect,
                                            vis_idx + 1,
                                            badge_col,
                                            p,
                                        );
                                        ui.add_space(6.0);

                                        ui.vertical(|ui| {
                                            ui.set_max_width((card_inner_w - 180.0).max(160.0));
                                            ui.label(
                                                RichText::new(&title)
                                                    .font(semibold(16.0))
                                                    .color(p.ink),
                                            );
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                draw_mini_chip(ui, cat_label, badge_col, p);
                                                if let Some(env) = entry.world_env {
                                                    ui.label(
                                                        RichText::new(i18n::world_name(env, lang))
                                                            .font(body(12.5))
                                                            .color(p.ink_muted),
                                                    );
                                                }
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {}",
                                                        entry.filename,
                                                        format_file_size(entry.file_size_bytes)
                                                    ))
                                                    .font(body(11.5))
                                                    .color(p.ink_muted.gamma_multiply(0.85)),
                                                );
                                            });
                                        });
                                    })
                                    .response;

                                let info_click = ui
                                    .interact(
                                        info_resp.rect,
                                        ui.scope_id().with(("cutscene_row", entry_idx)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(if ffmpeg_ok {
                                        egui::CursorIcon::PointingHand
                                    } else {
                                        egui::CursorIcon::Default
                                    });
                                if ffmpeg_ok && info_click.clicked() {
                                    action = Some(GalleryAction::PlayCutscene {
                                        path: entry.path.clone(),
                                        title: title.clone(),
                                    });
                                }

                                // Play button on right (crisp vector play icon, zero emoji font dependency)
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let play_label = t(
                                        lang,
                                        "Play",
                                        "Lire",
                                        "Ver",
                                        "Riproduci",
                                        "Abspielen",
                                    );
                                    let resp = draw_media_button(
                                        ui,
                                        MediaIcon::Play,
                                        play_label,
                                        false,
                                        ffmpeg_ok,
                                        ffmpeg_ok,
                                        show_ring && ffmpeg_ok,
                                        104.0,
                                        p,
                                    );
                                    if resp.clicked() {
                                        action = Some(GalleryAction::PlayCutscene {
                                            path: entry.path.clone(),
                                            title: title.clone(),
                                        });
                                    }
                                });
                            });
                        })
                        .response;

                    if ui.rect_contains_pointer(frame_resp.rect) {
                        hovered_row = Some(vis_idx);
                    }
                    if is_focused && confirm && ffmpeg_ok && action.is_none() {
                        action = Some(GalleryAction::PlayCutscene {
                            path: entry.path.clone(),
                            title,
                        });
                    }
                    if is_focused && scroll_focus {
                        frame_resp.scroll_to_me(Some(Align::Center));
                    }
                    ui.add_space(8.0);
                }
                });
            });

        if let Some(h) = hovered_row {
            self.cutscene_focus = h;
        }
        action
    }

    // -----------------------------------------------------------------------
    // Soundtrack Jukebox implementation
    // -----------------------------------------------------------------------

    fn ensure_jukebox_scanned(&mut self, data_dir: &Path) {
        if self.jukebox_dir.as_deref() == Some(data_dir) {
            return;
        }
        self.jukebox_dir = Some(data_dir.to_path_buf());
        self.jukebox_catalog = None;
        let dir = data_dir.to_path_buf();
        let (tx, rx) = mpsc::channel();
        self.jukebox_scan_rx = Some(rx);
        let spawned = thread::Builder::new()
            .name("r3-jukebox-scan".into())
            .spawn(move || {
                let res = scan_jukebox_catalog(&dir);
                let _ = tx.send(res);
            });
        if let Err(e) = spawned {
            self.jukebox_scan_rx = None;
            self.jukebox_catalog = Some(Err(format!("Could not start soundtrack scan: {e}")));
        }
    }

    fn start_playing_track(&mut self, data_dir: &Path, track_idx: usize) {
        let Some(Ok(catalog)) = &self.jukebox_catalog else {
            return;
        };
        let Some(track) = catalog.tracks.get(track_idx) else {
            return;
        };
        let segments = track.segments.clone();
        let loop_start_idx = track.loop_start_idx;

        if self.archives.is_none() {
            match AudioArchives::open(data_dir) {
                Ok(arch) => self.archives = Some(Arc::new(arch)),
                Err(e) => {
                    self.decode_error = Some(format!("Audio archives unavailable: {e}"));
                    return;
                }
            }
        }
        let Some(archives) = self.archives.clone() else {
            return;
        };

        self.decode_gen = self.decode_gen.wrapping_add(1);
        let gen = self.decode_gen;
        self.loading_track_idx = Some(track_idx);
        self.active_track_idx = Some(track_idx);
        self.decode_error = None;

        let (tx, rx) = mpsc::channel();
        self.decode_rx = Some(rx);
        let spawned = thread::Builder::new()
            .name("r3-jukebox-decode".into())
            .spawn(move || {
                let res = decode_track_segments(&archives, &segments, loop_start_idx);
                let _ = tx.send((gen, track_idx, res));
            });
        if let Err(e) = spawned {
            self.decode_rx = None;
            self.loading_track_idx = None;
            self.decode_error = Some(format!("Decode worker failed: {e}"));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_jukebox(
        &mut self,
        ui: &mut egui::Ui,
        data_dir: &Path,
        panel_w: f32,
        lang: Language,
        audio_settings: AudioSettings,
        nav_up: bool,
        nav_down: bool,
        confirm: bool,
        toggle_play: bool,
    ) {
        let p = current();
        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1);

        // Animate equalizer bands smoothly from lock-free audio callback telemetry.
        let is_playing = self.player.is_playing();
        let live_eq = self.player.read_eq_bands();
        for i in 0..EQ_BANDS {
            let target = if is_playing { live_eq[i] } else { 0.0 };
            let rise = (dt * 26.0).min(1.0);
            let fall = (dt * 11.0).min(1.0);
            let alpha = if target > self.eq_smoothed[i] { rise } else { fall };
            self.eq_smoothed[i] += (target - self.eq_smoothed[i]) * alpha;
            if self.eq_smoothed[i] < 0.003 {
                self.eq_smoothed[i] = 0.0;
            }
            if self.eq_smoothed[i] >= self.eq_peaks[i] {
                self.eq_peaks[i] = self.eq_smoothed[i];
            } else {
                self.eq_peaks[i] = (self.eq_peaks[i] - dt * 0.55).max(self.eq_smoothed[i]);
            }
        }
        if is_playing
            || self.loading_track_idx.is_some()
            || self.eq_peaks.iter().any(|&v| v > 0.004)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }

        // Handle scan-in-progress or scan error states
        if self.jukebox_scan_rx.is_some() && self.jukebox_catalog.is_none() {
            egui::Frame::NONE
                .fill(p.card_fill())
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(12.0)
                .inner_margin(Margin::symmetric(20, 22))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 40.0).max(260.0));
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Scanning Rayman 3 sound banks (.HXC)…",
                            "Analyse des banques audio de Rayman 3 (.HXC)…",
                            "Escaneando bancos de sonido de Rayman 3 (.HXC)…",
                            "Scansione dei banchi audio di Rayman 3 (.HXC)…",
                            "Durchsuche Rayman 3-Soundbänke (.HXC)…",
                        ))
                        .font(semibold(15.5))
                        .color(p.ink),
                    );
                });
            return;
        }

        let catalog_err = match &self.jukebox_catalog {
            Some(Err(e)) => Some(e.clone()),
            _ => None,
        };
        if let Some(err) = catalog_err {
            egui::Frame::NONE
                .fill(p.card_fill())
                .stroke(Stroke::new(1.0, p.berry.gamma_multiply(0.55)))
                .corner_radius(12.0)
                .inner_margin(Margin::symmetric(20, 18))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 40.0).max(260.0));
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Could not scan soundtrack banks",
                            "Impossible d'analyser les banques musicales",
                            "No se pudieron leer los bancos de música",
                            "Impossibile leggere i banchi musicali",
                            "Soundtrack-Bänke konnten nicht gelesen werden",
                        ))
                        .font(semibold(16.0))
                        .color(p.berry),
                    );
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).font(body(13.5)).color(p.ink_muted));
                });
            return;
        }

        // Snapshot filtered track indices without borrowing `self.jukebox_catalog` across mutations.
        let search_lower = self.jukebox_search.trim().to_ascii_lowercase();
        let (filtered_indices, available_worlds, total_tracks, active_meta) = {
            let Some(Ok(catalog)) = &self.jukebox_catalog else {
                return;
            };
            let mut filtered = Vec::new();
            for (idx, tr) in catalog.tracks.iter().enumerate() {
                if let Some(want_env) = self.jukebox_world_filter {
                    if tr.world_env != want_env {
                        continue;
                    }
                }
                if !search_lower.is_empty() {
                    let wname = jukebox_world_label(tr.world_env, lang).to_ascii_lowercase();
                    let matches = tr.title.to_ascii_lowercase().contains(&search_lower)
                        || tr.event_name.to_ascii_lowercase().contains(&search_lower)
                        || tr.stage_id.to_ascii_lowercase().contains(&search_lower)
                        || wname.contains(&search_lower);
                    if !matches {
                        continue;
                    }
                }
                filtered.push(idx);
            }
            let active_meta = self.active_track_idx.and_then(|idx| {
                catalog.tracks.get(idx).map(|tr| {
                    (
                        tr.title.clone(),
                        tr.event_name.clone(),
                        tr.world_env,
                        tr.stage_id.clone(),
                        tr.duration_secs,
                    )
                })
            });
            (
                filtered,
                catalog.world_envs.clone(),
                catalog.tracks.len(),
                active_meta,
            )
        };

        // Handle natural end-of-track auto-advance (when loop is off).
        let mut requested_track: Option<usize> = None;
        if self.player.take_finished() {
            if let Some(cur) = self.active_track_idx {
                if let Some(pos) = filtered_indices.iter().position(|&i| i == cur) {
                    if pos + 1 < filtered_indices.len() {
                        requested_track = Some(filtered_indices[pos + 1]);
                    }
                }
            }
        }

        // 1. Now Playing Deck + Live 16-Band Spectrum Equalizer
        let (pos_secs, total_secs_live) = self.player.playback_times();
        let total_secs = if total_secs_live > 0.1 {
            total_secs_live
        } else {
            active_meta.as_ref().map_or(0.0, |m| m.4)
        };
        let active_world_accent = active_meta
            .as_ref()
            .map(|m| world_accent_color(m.2, p))
            .unwrap_or(p.accent);
        let mut cmd_prev = false;
        let mut cmd_next = false;
        let mut cmd_play_pause = toggle_play;
        let mut cmd_stop = false;
        let mut cmd_toggle_loop = false;
        let mut cmd_seek_frac: Option<f32> = None;

        egui::Frame::NONE
            .fill(p.card_fill())
            .stroke(Stroke::new(1.2, active_world_accent.gamma_multiply(0.55)))
            .corner_radius(13.0)
            .inner_margin(Margin::symmetric(18, 14))
            .show(ui, |ui| {
                let inner_w = (panel_w - 39.0).max(260.0);
                ui.set_width(inner_w);

                // Top row: Track info on left, Live 16-band Equalizer on right
                ui.horizontal(|ui| {
                    let gap = 16.0;
                    ui.spacing_mut().item_spacing.x = gap;
                    let eq_w = (inner_w * 0.40).clamp(180.0, 320.0);
                    let info_w = (inner_w - eq_w - gap).max(160.0);

                    ui.vertical(|ui| {
                        ui.set_width(info_w);
                        if let Some((title, ev_name, env, stage_id, _)) = &active_meta {
                            ui.horizontal(|ui| {
                                let state_badge = if self.loading_track_idx.is_some() {
                                    (
                                        t(
                                            lang,
                                            "Loading…",
                                            "Chargement…",
                                            "Cargando…",
                                            "Caricamento…",
                                            "Lade…",
                                        ),
                                        p.amber,
                                    )
                                } else if is_playing {
                                    (
                                        t(
                                            lang,
                                            "Now Playing",
                                            "En lecture",
                                            "Reproduciendo",
                                            "In riproduzione",
                                            "Wird abgespielt",
                                        ),
                                        p.emerald,
                                    )
                                } else if self.player.has_track() {
                                    (
                                        t(lang, "Paused", "En pause", "En pausa", "In pausa", "Pausiert"),
                                        p.amber,
                                    )
                                } else {
                                    (
                                        t(lang, "Stopped", "Arrêté", "Detenido", "Fermo", "Gestoppt"),
                                        p.ink_muted,
                                    )
                                };
                                draw_mini_chip(ui, state_badge.0, state_badge.1, p);
                                draw_mini_chip(
                                    ui,
                                    jukebox_world_label(*env, lang),
                                    active_world_accent,
                                    p,
                                );
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new(title).font(display(22.0)).color(p.ink));
                            let stage_label = localized_stage_label(stage_id, lang);
                            ui.label(
                                RichText::new(format!("{stage_label} · {ev_name}"))
                                    .font(FontId::monospace(11.5))
                                    .color(p.ink_muted),
                            );
                        } else {
                            draw_mini_chip(
                                ui,
                                t(lang, "Ready", "Prêt", "Listo", "Pronto", "Bereit"),
                                p.accent,
                                p,
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(t(
                                    lang,
                                    "Select any world theme below",
                                    "Sélectionnez un thème musical ci-dessous",
                                    "Selecciona un tema musical abajo",
                                    "Seleziona un brano musicale qui sotto",
                                    "Wähle unten einen Soundtrack-Titel",
                                ))
                                .font(semibold(17.5))
                                .color(p.ink),
                            );
                            let count_note = match lang {
                                Language::English => format!("{total_tracks} original Rayman 3 tracks cataloged"),
                                Language::French => format!("{total_tracks} pistes originales de Rayman 3 répertoriées"),
                                Language::Spanish => format!("{total_tracks} pistas originales de Rayman 3 catalogadas"),
                                Language::Italian => format!("{total_tracks} tracce originali di Rayman 3 catalogate"),
                                Language::German => format!("{total_tracks} originale Rayman-3-Tracks gefunden"),
                            };
                            ui.label(RichText::new(count_note).font(body(13.0)).color(p.ink_muted));
                        }
                    });

                    let (eq_rect, _) = ui.allocate_exact_size(Vec2::new(eq_w, 66.0), Sense::hover());
                    paint_equalizer(
                        ui.painter(),
                        eq_rect,
                        &self.eq_smoothed,
                        &self.eq_peaks,
                        active_world_accent,
                        p,
                    );
                });

                // Optional audio device or decode notice (never panics!)
                if let Some(note) = self.player.device_error() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "{} ({note})",
                            t(
                                lang,
                                "No audio output device available",
                                "Aucun périphérique audio disponible",
                                "No hay dispositivo de salida de audio",
                                "Nessun dispositivo audio disponibile",
                                "Kein Audioausgabegerät verfügbar",
                            )
                        ))
                        .font(body(12.5))
                        .color(p.amber),
                    );
                } else if let Some(err) = &self.decode_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).font(body(12.5)).color(p.berry));
                }

                ui.add_space(10.0);

                // Seekable live progress bar (`MM:SS / MM:SS`)
                let frac = if total_secs > 0.01 {
                    (pos_secs / total_secs).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(
                        RichText::new(format_duration_mmss(pos_secs))
                            .font(FontId::monospace(12.5))
                            .color(p.ink),
                    );
                    let bar_w = (inner_w - 118.0).max(80.0);
                    let (bar_rect, bar_resp) =
                        ui.allocate_exact_size(Vec2::new(bar_w, 18.0), Sense::click_and_drag());
                    let bar_resp = bar_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    paint_progress_bar(
                        ui.painter(),
                        bar_rect,
                        frac,
                        bar_resp.hovered() || bar_resp.dragged(),
                        active_world_accent,
                        p,
                    );
                    if (bar_resp.clicked() || bar_resp.dragged()) && self.player.has_track() {
                        if let Some(pos) = bar_resp.interact_pointer_pos() {
                            let f = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0))
                                .clamp(0.0, 1.0);
                            cmd_seek_frac = Some(f);
                        }
                    }
                    ui.label(
                        RichText::new(format_duration_mmss(total_secs))
                            .font(FontId::monospace(12.5))
                            .color(p.ink_muted),
                    );
                });

                ui.add_space(8.0);

                // Transport buttons (pure vector media icons — zero Unicode/emoji tofu) + Loop + Volume
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let can_step = !filtered_indices.is_empty();

                    if draw_media_button(
                        ui,
                        MediaIcon::Prev,
                        t(lang, "Prev", "Préc.", "Ant.", "Prec.", "Zurück"),
                        false,
                        false,
                        can_step,
                        false,
                        82.0,
                        p,
                    )
                    .clicked()
                    {
                        cmd_prev = true;
                    }

                    let (play_icon, play_text) = if is_playing {
                        (
                            MediaIcon::Pause,
                            t(lang, "Pause", "Pause", "Pausa", "Pausa", "Pause"),
                        )
                    } else {
                        (
                            MediaIcon::Play,
                            t(lang, "Play", "Lire", "Reproducir", "Play", "Abspielen"),
                        )
                    };
                    if draw_media_button(
                        ui,
                        play_icon,
                        play_text,
                        false,
                        true,
                        can_step,
                        false,
                        114.0,
                        p,
                    )
                    .clicked()
                    {
                        cmd_play_pause = true;
                    }

                    let can_stop = self.player.has_track() || self.loading_track_idx.is_some();
                    if draw_media_button(
                        ui,
                        MediaIcon::Stop,
                        t(lang, "Stop", "Stop", "Parar", "Stop", "Stopp"),
                        false,
                        false,
                        can_stop,
                        false,
                        78.0,
                        p,
                    )
                    .clicked()
                    {
                        cmd_stop = true;
                    }

                    if draw_media_button(
                        ui,
                        MediaIcon::Next,
                        t(lang, "Next", "Suiv.", "Sig.", "Succ.", "Weiter"),
                        true,
                        false,
                        can_step,
                        false,
                        82.0,
                        p,
                    )
                    .clicked()
                    {
                        cmd_next = true;
                    }

                    let looping = self.player.is_looping();
                    if draw_media_button(
                        ui,
                        MediaIcon::Loop,
                        t(lang, "Loop", "Boucle", "Bucle", "Ripeti", "Schleife"),
                        false,
                        looping,
                        true,
                        false,
                        92.0,
                        p,
                    )
                    .clicked()
                    {
                        cmd_toggle_loop = true;
                    }

                    // Right-aligned live volume badge synced to AudioSettings
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let vol_pct = (effective_jukebox_volume(audio_settings) * 100.0).round() as u32;
                        let (vol_txt, vol_col) = if audio_settings.muted || vol_pct == 0 {
                            (
                                t(lang, "Muted", "Muet", "Silenciado", "Muto", "Stumm").to_owned(),
                                p.amber,
                            )
                        } else {
                            (
                                format!(
                                    "{} {vol_pct}%",
                                    t(lang, "Music", "Musique", "Música", "Musica", "Musik")
                                ),
                                p.ink_muted,
                            )
                        };
                        draw_mini_chip(ui, &vol_txt, vol_col, p);
                    });
                });
            });

        // Apply transport controls right away
        if cmd_toggle_loop {
            self.player.set_looping(!self.player.is_looping());
        }
        if let Some(frac) = cmd_seek_frac {
            self.player.seek_fraction(frac);
        }
        if cmd_stop {
            self.stop_playback();
        } else if cmd_prev && !filtered_indices.is_empty() {
            let next_idx = match self.active_track_idx.and_then(|c| {
                filtered_indices.iter().position(|&i| i == c)
            }) {
                Some(pos) => filtered_indices[(pos + filtered_indices.len() - 1) % filtered_indices.len()],
                None => filtered_indices[0],
            };
            requested_track = Some(next_idx);
        } else if cmd_next && !filtered_indices.is_empty() {
            let next_idx = match self.active_track_idx.and_then(|c| {
                filtered_indices.iter().position(|&i| i == c)
            }) {
                Some(pos) => filtered_indices[(pos + 1) % filtered_indices.len()],
                None => filtered_indices[0],
            };
            requested_track = Some(next_idx);
        } else if cmd_play_pause {
            if self.player.has_track() {
                self.player.toggle_pause();
            } else if !filtered_indices.is_empty() {
                let pick = filtered_indices
                    .get(self.jukebox_focus)
                    .copied()
                    .unwrap_or(filtered_indices[0]);
                requested_track = Some(pick);
            }
        }

        ui.add_space(10.0);

        // 2. Search & Scrollable World Filter Bar (strictly bounded to `panel_w` with edge fades)
        let search_w = (panel_w * 0.28).clamp(160.0, 215.0);

        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 34.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(
                    TextEdit::singleline(&mut self.jukebox_search)
                        .hint_text(t(
                            lang,
                            "Search tracks…",
                            "Rechercher un titre…",
                            "Buscar pistas…",
                            "Cerca brani…",
                            "Titel suchen…",
                        ))
                        .desired_width(search_w),
                );
                if !self.jukebox_search.is_empty() {
                    let (clr_rect, clr_resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
                    let clr_resp = clr_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(
                        clr_rect,
                        6.0,
                        if clr_resp.hovered() { p.surface_hi } else { p.surface },
                    );
                    paint_media_icon(
                        ui.painter(),
                        clr_rect.center(),
                        10.0,
                        MediaIcon::ClearX,
                        if clr_resp.hovered() { p.ink } else { p.ink_muted },
                    );
                    if clr_resp.clicked() {
                        self.jukebox_search.clear();
                    }
                }

                // Strictly bounded horizontal scroll viewport using exact remaining width
                let strip_w = ui.available_width().max(100.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(strip_w, 32.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_max_width(strip_w);
                        let mut scroll = ScrollArea::horizontal()
                            .id_salt("jukebox_world_filter_pills")
                            .max_width(strip_w)
                            .max_height(32.0)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            );
                        if self.jukebox_worlds_scroll_delta.abs() > 0.5 {
                            let target_x = (self.jukebox_worlds_scroll_x + self.jukebox_worlds_scroll_delta).max(0.0);
                            scroll = scroll.horizontal_scroll_offset(target_x);
                            self.jukebox_worlds_scroll_delta = 0.0;
                        }

                        let out = scroll.show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.horizontal(|ui| {
                                ui.add_space(4.0);
                                let all_active = self.jukebox_world_filter.is_none();
                                let all_btn = egui::Button::new(
                                    RichText::new(t(
                                        lang,
                                        "All Worlds",
                                        "Tous les mondes",
                                        "Todos",
                                        "Tutti",
                                        "Alle Welten",
                                    ))
                                    .font(semibold(12.5))
                                    .color(if all_active { p.on_accent } else { p.ink }),
                                )
                                .fill(if all_active { p.accent } else { p.surface })
                                .stroke(if all_active || p.dark {
                                    Stroke::NONE
                                } else {
                                    Stroke::new(1.0, p.border)
                                })
                                .corner_radius(7.0)
                                .min_size(Vec2::new(0.0, 26.0));
                                if ui.add(all_btn).clicked() {
                                    self.jukebox_world_filter = None;
                                    self.jukebox_focus = 0;
                                }

                                for &env in &available_worlds {
                                    let active = self.jukebox_world_filter == Some(env);
                                    let col = world_accent_color(env, p);
                                    let label = if env <= 9 {
                                        format!("{env}. {}", short_world_label(env, lang))
                                    } else {
                                        jukebox_world_label(env, lang).to_owned()
                                    };
                                    let btn = egui::Button::new(
                                        RichText::new(label).font(semibold(12.0)).color(if active {
                                            p.on_accent
                                        } else {
                                            p.ink
                                        }),
                                    )
                                    .fill(if active { col } else { p.surface })
                                    .stroke(if active {
                                        Stroke::NONE
                                    } else {
                                        Stroke::new(1.0, col.gamma_multiply(0.45))
                                    })
                                    .corner_radius(7.0)
                                    .min_size(Vec2::new(0.0, 26.0));
                                    if ui.add(btn).clicked() {
                                        self.jukebox_world_filter =
                                            if active { None } else { Some(env) };
                                        self.jukebox_focus = 0;
                                    }
                                }
                                ui.add_space(4.0);
                            });
                        });

                        let max_scroll = (out.content_size.x - out.inner_rect.width()).max(0.0);
                        self.jukebox_worlds_scroll_x = out.state.clamped_offset().x.clamp(0.0, max_scroll);
                        let fade_left = self.jukebox_worlds_scroll_x > 2.0;
                        let fade_right = self.jukebox_worlds_scroll_x < max_scroll - 2.0;
                        let fade_w = 38.0;
                        paint_horizontal_scroll_fades(
                            ui.painter(),
                            out.inner_rect,
                            p.bg,
                            fade_left,
                            fade_right,
                            fade_w,
                        );

                        // Allow clicking the faded left/right chevron zones to step-scroll smoothly
                        if fade_left {
                            let hit = Rect::from_min_size(
                                out.inner_rect.min,
                                Vec2::new(26.0, out.inner_rect.height()),
                            );
                            if ui
                                .interact(
                                    hit,
                                    ui.scope_id().with("jukebox_worlds_step_left"),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.jukebox_worlds_scroll_delta -= 180.0;
                                ui.ctx().request_repaint();
                            }
                        }
                        if fade_right {
                            let hit = Rect::from_min_max(
                                Pos2::new(out.inner_rect.max.x - 26.0, out.inner_rect.min.y),
                                out.inner_rect.max,
                            );
                            if ui
                                .interact(
                                    hit,
                                    ui.scope_id().with("jukebox_worlds_step_right"),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.jukebox_worlds_scroll_delta += 180.0;
                                ui.ctx().request_repaint();
                            }
                        }

                        // Translate vertical mouse wheel over the pill strip into horizontal scroll
                        if let Some(hover_pos) = ui.input(|i| i.pointer.hover_pos()) {
                            if out.inner_rect.contains(hover_pos) {
                                let wheel_y = ui.input(|i| i.smooth_scroll_delta.y);
                                let wheel_x = ui.input(|i| i.smooth_scroll_delta.x);
                                if wheel_y.abs() > 0.5 && wheel_x.abs() < 0.5 && max_scroll > 1.0 {
                                    self.jukebox_worlds_scroll_delta -= wheel_y * 1.4;
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    },
                );
            },
        );

        ui.add_space(8.0);

        // 3. Scrollable World-Grouped Track List
        if filtered_indices.is_empty() {
            egui::Frame::NONE
                .fill(p.card_fill())
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(10.0)
                .inner_margin(Margin::symmetric(18, 18))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 36.0).max(240.0));
                    ui.label(
                        RichText::new(t(
                            lang,
                            "No soundtrack tracks match your filter.",
                            "Aucune piste ne correspond à votre filtre.",
                            "Ninguna pista coincide con tu filtro.",
                            "Nessuna traccia corrisponde al filtro.",
                            "Keine Soundtrack-Titel entsprechen deinem Filter.",
                        ))
                        .font(body(14.0))
                        .color(p.ink_muted),
                    );
                });
        } else {
            if self.jukebox_focus >= filtered_indices.len() {
                self.jukebox_focus = filtered_indices.len() - 1;
            }
            if nav_down {
                self.jukebox_focus = (self.jukebox_focus + 1) % filtered_indices.len();
                self.jukebox_scroll_focus = true;
            } else if nav_up {
                self.jukebox_focus =
                    (self.jukebox_focus + filtered_indices.len() - 1) % filtered_indices.len();
                self.jukebox_scroll_focus = true;
            }
            if confirm {
                requested_track = Some(filtered_indices[self.jukebox_focus]);
            }

            let scroll_focus = std::mem::take(&mut self.jukebox_scroll_focus);
            let focus_visible = self.focus_visible;
            let active_idx = self.active_track_idx;
            let loading_idx = self.loading_track_idx;
            let has_loaded_track = self.player.has_track();
            let mut hovered_vis: Option<usize> = None;
            let mut toggle_active_pause = false;

            if let Some(Ok(catalog)) = &self.jukebox_catalog {
                ScrollArea::vertical()
                    .id_salt("extras_jukebox_tracklist_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        scroll_safe_frame().show(ui, |ui| {
                        let row_w = (panel_w - 30.0).max(240.0);
                        ui.set_width(row_w);
                        let mut last_env: Option<u8> = None;

                        for (vis_pos, &track_idx) in filtered_indices.iter().enumerate() {
                            let tr = &catalog.tracks[track_idx];
                            if last_env != Some(tr.world_env) {
                                if last_env.is_some() {
                                    ui.add_space(10.0);
                                }
                                last_env = Some(tr.world_env);
                                let wcol = world_accent_color(tr.world_env, p);
                                let wtitle = if tr.world_env <= 9 {
                                    format!(
                                        "{} {} · {}",
                                        t(lang, "World", "Monde", "Mundo", "Mondo", "Welt"),
                                        tr.world_env,
                                        jukebox_world_label(tr.world_env, lang)
                                    )
                                } else {
                                    jukebox_world_label(tr.world_env, lang).to_owned()
                                };
                                ui.horizontal(|ui| {
                                    let (bar_r, _) =
                                        ui.allocate_exact_size(Vec2::new(4.0, 18.0), Sense::hover());
                                    ui.painter().rect_filled(bar_r, 2.0, wcol);
                                    ui.label(RichText::new(wtitle).font(semibold(15.0)).color(wcol));
                                });
                                ui.add_space(4.0);
                            }

                            let is_active = active_idx == Some(track_idx);
                            let is_loading = loading_idx == Some(track_idx);
                            let is_focused = self.jukebox_focus == vis_pos;
                            let show_ring = focus_visible && is_focused;
                            let wcol = world_accent_color(tr.world_env, p);

                            let fill = if is_active {
                                p.tint_fill(wcol)
                            } else if show_ring {
                                p.card_hi
                            } else {
                                p.card_fill()
                            };
                            let border_col = if is_active {
                                wcol
                            } else if show_ring {
                                p.accent
                            } else {
                                p.border
                            };

                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(row_w, 44.0), Sense::click());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let bg = if resp.hovered() && !is_active {
                                p.card_hover
                            } else {
                                fill
                            };
                            let painter = ui.painter();
                            painter.rect_filled(rect, 9.0, bg);
                            painter.rect_stroke(
                                rect,
                                9.0,
                                Stroke::new(if is_active || show_ring { 1.5 } else { 1.0 }, border_col),
                                StrokeKind::Inside,
                            );

                            // Left icon: animated playing dot / crisp vector pause or music-note glyph
                            let icon_center = Pos2::new(rect.left() + 20.0, rect.center().y);
                            if is_active && is_playing {
                                painter.circle_filled(icon_center, 5.5, wcol);
                                painter.circle_filled(icon_center, 2.2, p.glow_core);
                            } else if is_loading {
                                painter.circle_filled(icon_center, 4.5, p.amber);
                            } else {
                                paint_media_icon(
                                    painter,
                                    icon_center,
                                    11.0,
                                    if is_active {
                                        MediaIcon::Pause
                                    } else {
                                        MediaIcon::MusicNote
                                    },
                                    if is_active { wcol } else { p.ink_muted },
                                );
                            }

                            // Track title + stage subtitle
                            let text_left = rect.left() + 40.0;
                            painter.text(
                                Pos2::new(text_left, rect.top() + 14.5),
                                Align2::LEFT_CENTER,
                                &tr.title,
                                semibold(14.5),
                                p.ink,
                            );
                            let sub = format!(
                                "{} · {}",
                                localized_stage_label(&tr.stage_id, lang),
                                tr.event_name
                            );
                            painter.text(
                                Pos2::new(text_left, rect.bottom() - 12.0),
                                Align2::LEFT_CENTER,
                                sub,
                                body(11.5),
                                p.ink_muted,
                            );

                            // Duration right-aligned
                            painter.text(
                                Pos2::new(rect.right() - 14.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                format_duration_mmss(tr.duration_secs),
                                FontId::monospace(12.5),
                                if is_active { wcol } else { p.ink_muted },
                            );

                            if resp.hovered() {
                                hovered_vis = Some(vis_pos);
                            }
                            if resp.clicked() {
                                if is_active && has_loaded_track && !is_loading {
                                    toggle_active_pause = true;
                                } else {
                                    requested_track = Some(track_idx);
                                }
                            }
                            if is_focused && scroll_focus {
                                resp.scroll_to_me(Some(Align::Center));
                            }
                            ui.add_space(5.0);
                        }
                        });
                    });
            }

            if toggle_active_pause {
                self.player.toggle_pause();
            }
            if let Some(h) = hovered_vis {
                self.jukebox_focus = h;
            }
        }

        if let Some(idx) = requested_track {
            self.start_playing_track(data_dir, idx);
        }
    }
}

// ===========================================================================
// Cutscene Theater — Scanning, Metadata, Prettification & Sorting
// ===========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CutsceneCategory {
    Story,
    Promo,
    Bonus,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CutsceneFilter {
    All,
    Story,
    Bonus,
}

impl CutsceneFilter {
    fn matches(self, cat: CutsceneCategory) -> bool {
        match self {
            Self::All => true,
            Self::Story => cat == CutsceneCategory::Story,
            Self::Bonus => matches!(cat, CutsceneCategory::Bonus | CutsceneCategory::Promo | CutsceneCategory::Other),
        }
    }
}

#[derive(Debug, Clone)]
struct CutsceneEntry {
    path: PathBuf,
    filename: String,
    stem_lower: String,
    category: CutsceneCategory,
    world_env: Option<u8>,
    sort_order: u16,
    file_size_bytes: u64,
}

fn cutscene_category_label(cat: CutsceneCategory, lang: Language) -> &'static str {
    match cat {
        CutsceneCategory::Story => t(lang, "Story", "Histoire", "Historia", "Storia", "Story"),
        CutsceneCategory::Promo => t(lang, "Trailer", "Bande-annonce", "Tráiler", "Trailer", "Trailer"),
        CutsceneCategory::Bonus => t(lang, "Bonus Short", "Court bonus", "Corto extra", "Corto bonus", "Bonus-Clip"),
        CutsceneCategory::Other => t(lang, "Movie", "Vidéo", "Vídeo", "Video", "Video"),
    }
}

fn cutscene_badge_color(cat: CutsceneCategory, p: UiPalette) -> Color32 {
    match cat {
        CutsceneCategory::Story => p.accent,
        CutsceneCategory::Promo => p.cyan,
        CutsceneCategory::Bonus => p.emerald,
        CutsceneCategory::Other => p.violet,
    }
}

/// Classifies a `.bik` filename stem into `(category, optional_world_env, sort_order)`.
fn classify_cutscene(stem_lower: &str) -> (CutsceneCategory, Option<u8>, u16) {
    match stem_lower {
        "intro" => (CutsceneCategory::Story, Some(1), 10),
        "intro2" => (CutsceneCategory::Story, Some(1), 15),
        "menu10" => (CutsceneCategory::Story, Some(2), 20),
        "swamp51" => (CutsceneCategory::Story, Some(3), 30),
        "menu20" => (CutsceneCategory::Story, Some(4), 40),
        "kna60" => (CutsceneCategory::Story, Some(5), 50),
        "menu30" => (CutsceneCategory::Story, Some(5), 60),
        "mount4x" => (CutsceneCategory::Story, Some(7), 70),
        "fact22" => (CutsceneCategory::Story, Some(8), 80),
        "outro" => (CutsceneCategory::Story, Some(9), 90),
        "credits" => (CutsceneCategory::Story, Some(9), 95),
        "trailer" => (CutsceneCategory::Promo, None, 200),
        "teaser" => (CutsceneCategory::Promo, None, 205),
        "ubi" | "logo" => (CutsceneCategory::Promo, None, 210),
        "balloon" => (CutsceneCategory::Bonus, None, 300),
        "brkplier" => (CutsceneCategory::Bonus, None, 310),
        "bulb" => (CutsceneCategory::Bonus, None, 320),
        "crzplier" => (CutsceneCategory::Bonus, None, 330),
        "hammer" => (CutsceneCategory::Bonus, None, 340),
        "harry" => (CutsceneCategory::Bonus, None, 350),
        "james" => (CutsceneCategory::Bonus, None, 360),
        "satyr" => (CutsceneCategory::Bonus, None, 370),
        "toilet" => (CutsceneCategory::Bonus, None, 380),
        _ => (CutsceneCategory::Other, None, 500),
    }
}

/// Returns a clean, human-readable localized title for any Rayman 3 `.bik` stem,
/// falling back to [`prettify_cutscene_stem`] for custom or extra `.bik` files.
fn cutscene_title(stem: &str, lang: Language) -> String {
    let lower = stem.trim().to_ascii_lowercase();
    let known: Option<&'static str> = match lower.as_str() {
        "intro" => Some(t(
            lang,
            "Intro Movie — André & Globox",
            "Cinématique d'intro — André & Globox",
            "Vídeo de introducción — André y Globox",
            "Filmato iniziale — André e Globox",
            "Intro-Film — André & Globox",
        )),
        "intro2" => Some(t(
            lang,
            "Intro Movie II — The Fairy Council",
            "Cinématique d'intro II — Le Concile des Fées",
            "Introducción II — El Concilio de las Hadas",
            "Filmato iniziale II — Il Concilio delle Fate",
            "Intro-Film II — Der Feenrat",
        )),
        "menu10" => Some(t(
            lang,
            "Doctor Otto Psi — Clearleaf Forest",
            "Docteur Otto Psi — Forêt de Clairefeuille",
            "Doctor Otto Psi — Bosque de Claro de Hoja",
            "Dottor Otto Psi — Foresta di Chiarafoglia",
            "Doktor Otto Psi — Wald der Klaren Blätter",
        )),
        "swamp51" => Some(t(
            lang,
            "Escape from Razoff's Dungeon",
            "Évasion du donjon de Razoff",
            "Huida de la mazmorra de Razoff",
            "Fuga dalle segrete di Razoff",
            "Flucht aus Razoffs Kerker",
        )),
        "menu20" => Some(t(
            lang,
            "Doctor Roméo Patti — Land of the Livid Dead",
            "Docteur Roméo Patti — Lande aux Esprits Frappés",
            "Doctor Roméo Patti — Tierra de los Muertos Lívidos",
            "Dottor Roméo Patti — Terra dei Morti Lividi",
            "Doktor Roméo Patti — Land der wandelnden Seelen",
        )),
        "kna60" => Some(t(
            lang,
            "Gumsi & The Scepter of the Leptys",
            "Gumsi et le Sceptre du Leptys",
            "Gumsi y el Cetro del Leptys",
            "Gumsi e lo Scettro del Leptys",
            "Gumsi & Das Zepter des Leptys",
        )),
        "menu30" => Some(t(
            lang,
            "Doctor Art Rytus — The Teensie Doctors",
            "Docteur Art Rytus — Les Docteurs Ptizêtres",
            "Doctor Art Rytus — Los Doctores Diminutos",
            "Dottor Art Rytus — I Dottori Teens",
            "Doktor Art Rytus — Die Kleinling-Doktoren",
        )),
        "mount4x" => Some(t(
            lang,
            "Summit Descent — Hoodlum HQ Arrival",
            "Descente du Sommet — Arrivée au QG Hoodlum",
            "Descenso de la Cumbre — Llegada al Cuartel",
            "Discesa dalla Cima — Arrivo al QG Hoodlum",
            "Gipfelabfahrt — Ankunft im Hoodlum-HQ",
        )),
        "fact22" => Some(t(
            lang,
            "Hoodlum Headquarters — Machine Escape",
            "QG Hoodlum — Évasion de l'Horrible Machine",
            "Cuartel General Hoodlum — Escape de la máquina",
            "QG Hoodlum — Fuga dalla Macchina Orribile",
            "Hoodlum-Hauptquartier — Flucht aus der Maschine",
        )),
        "outro" => Some(t(
            lang,
            "Ending Epilogue — André's Return",
            "Épilogue final — Le retour d'André",
            "Epílogo final — El regreso de André",
            "Epilogo finale — Il ritorno di André",
            "Endsequenz — Andrés Rückkehr",
        )),
        "credits" => Some(t(
            lang,
            "Ending Credits",
            "Crédits de fin",
            "Créditos finales",
            "Titoli di coda",
            "Abspann",
        )),
        "trailer" => Some(t(
            lang,
            "Rayman 3 Official Trailer",
            "Bande-annonce officielle de Rayman 3",
            "Tráiler oficial de Rayman 3",
            "Trailer ufficiale di Rayman 3",
            "Offizieller Rayman 3-Trailer",
        )),
        "teaser" => Some(t(
            lang,
            "Rayman 3 Teaser Movie",
            "Teaser de Rayman 3",
            "Avance de Rayman 3",
            "Teaser di Rayman 3",
            "Rayman 3-Teaser",
        )),
        "ubi" | "logo" => Some(t(
            lang,
            "Ubisoft Studio Logo",
            "Logo Ubisoft",
            "Logotipo de Ubisoft",
            "Logo Ubisoft",
            "Ubisoft-Logo",
        )),
        "balloon" => Some(t(
            lang,
            "Wanna Kick Rayman? — Balloon",
            "Wanna Kick Rayman? — Ballon",
            "Wanna Kick Rayman? — Globo",
            "Wanna Kick Rayman? — Palloncino",
            "Wanna Kick Rayman? — Ballon",
        )),
        "brkplier" => Some(t(
            lang,
            "Wanna Kick Rayman? — Broken Pliers",
            "Wanna Kick Rayman? — Pince cassée",
            "Wanna Kick Rayman? — Alicates rotos",
            "Wanna Kick Rayman? — Pinze rotte",
            "Wanna Kick Rayman? — Kaputte Zange",
        )),
        "bulb" => Some(t(
            lang,
            "Wanna Kick Rayman? — Light Bulb",
            "Wanna Kick Rayman? — Ampoule",
            "Wanna Kick Rayman? — Bombilla",
            "Wanna Kick Rayman? — Lampadina",
            "Wanna Kick Rayman? — Glühbirne",
        )),
        "crzplier" => Some(t(
            lang,
            "Wanna Kick Rayman? — Crazy Pliers",
            "Wanna Kick Rayman? — Pince folle",
            "Wanna Kick Rayman? — Alicates locos",
            "Wanna Kick Rayman? — Pinze impazzite",
            "Wanna Kick Rayman? — Verrückte Zange",
        )),
        "hammer" => Some(t(
            lang,
            "Wanna Kick Rayman? — Hammer",
            "Wanna Kick Rayman? — Marteau",
            "Wanna Kick Rayman? — Martillo",
            "Wanna Kick Rayman? — Martello",
            "Wanna Kick Rayman? — Hammer",
        )),
        "harry" => Some(t(
            lang,
            "Wanna Kick Rayman? — Harry",
            "Wanna Kick Rayman? — Harry",
            "Wanna Kick Rayman? — Harry",
            "Wanna Kick Rayman? — Harry",
            "Wanna Kick Rayman? — Harry",
        )),
        "james" => Some(t(
            lang,
            "Wanna Kick Rayman? — Agent James",
            "Wanna Kick Rayman? — Agent James",
            "Wanna Kick Rayman? — Agente James",
            "Wanna Kick Rayman? — Agente James",
            "Wanna Kick Rayman? — Agent James",
        )),
        "satyr" => Some(t(
            lang,
            "Wanna Kick Rayman? — Satyr",
            "Wanna Kick Rayman? — Satyre",
            "Wanna Kick Rayman? — Sátiro",
            "Wanna Kick Rayman? — Satiro",
            "Wanna Kick Rayman? — Satyr",
        )),
        "toilet" => Some(t(
            lang,
            "Wanna Kick Rayman? — Toilet",
            "Wanna Kick Rayman? — Toilettes",
            "Wanna Kick Rayman? — Baño",
            "Wanna Kick Rayman? — Bagno",
            "Wanna Kick Rayman? — Toilette",
        )),
        _ => None,
    };
    known
        .map(str::to_owned)
        .unwrap_or_else(|| prettify_cutscene_stem(stem))
}

/// Prettifies an arbitrary `.bik` filename stem into a readable Title Case label.
fn prettify_cutscene_stem(stem: &str) -> String {
    let raw = stem.trim().trim_end_matches(".bik").trim_end_matches(".BIK");
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = raw.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' || ch == '.' || ch.is_whitespace() {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let split_camel = prev.is_some_and(|p| p.is_ascii_lowercase() && ch.is_ascii_uppercase());
        let split_digit = prev.is_some_and(|p| {
            (p.is_ascii_alphabetic() && ch.is_ascii_digit())
                || (p.is_ascii_digit() && ch.is_ascii_alphabetic())
        });
        if (split_camel || split_digit) && !cur.is_empty() {
            words.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    if words.is_empty() {
        return stem.to_owned();
    }
    words
        .into_iter()
        .map(|w| {
            let mut it = w.chars();
            match it.next() {
                Some(first) => {
                    let mut out = String::new();
                    for c in first.to_uppercase() {
                        out.push(c);
                    }
                    out.push_str(&it.as_str().to_lowercase());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sort_cutscenes(entries: &mut [CutsceneEntry]) {
    entries.sort_by(|a, b| {
        a.sort_order
            .cmp(&b.sort_order)
            .then_with(|| a.stem_lower.cmp(&b.stem_lower))
    });
}

fn language_folder_priority(folder_name: &str, lang: Language) -> u8 {
    let f = folder_name.trim().to_ascii_lowercase();
    let matches_lang = match lang {
        Language::English => matches!(f.as_str(), "english" | "en" | "eng" | "uk" | "us"),
        Language::French => matches!(f.as_str(), "french" | "francais" | "français" | "fr" | "fra"),
        Language::Spanish => matches!(f.as_str(), "spanish" | "espanol" | "español" | "es" | "spa"),
        Language::Italian => matches!(f.as_str(), "italian" | "italiano" | "it" | "ita"),
        Language::German => matches!(f.as_str(), "german" | "deutsch" | "de" | "deu" | "ger"),
    };
    if matches_lang {
        0
    } else if matches!(f.as_str(), "english" | "en" | "eng") {
        2
    } else {
        3
    }
}

/// Scans `<install>/Videos/` and `<data_dir>/Videos/` (including optional
/// language subdirectories like `English/`, `French/`, `Spanish/`, `Italian/`,
/// `German/`) for all playable `.bik` cutscenes.
fn scan_cutscenes(data_dir: &Path, lang: Language) -> Vec<CutsceneEntry> {
    let mut video_roots = Vec::new();
    let mut push_ci_video_dirs = |base: &Path| {
        if let Ok(rd) = std::fs::read_dir(base) {
            for entry in rd.flatten() {
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case("videos"))
                    && entry.path().is_dir()
                {
                    let p = entry.path();
                    if !video_roots.contains(&p) {
                        video_roots.push(p);
                    }
                }
            }
        }
    };
    if let Some(parent) = data_dir.parent() {
        push_ci_video_dirs(parent);
    }
    push_ci_video_dirs(data_dir);

    // Deduplicate by lowercase stem, honoring active language subfolder > root Videos/ > English > other.
    let mut best_by_stem: HashMap<String, (u8, CutsceneEntry)> = HashMap::new();

    for root in video_roots {
        collect_bik_dir(&root, 1, &mut best_by_stem);
        if let Ok(rd) = std::fs::read_dir(&root) {
            for sub in rd.flatten() {
                let path = sub.path();
                if path.is_dir() {
                    let prio = sub
                        .file_name()
                        .to_str()
                        .map_or(3, |n| language_folder_priority(n, lang));
                    collect_bik_dir(&path, prio, &mut best_by_stem);
                }
            }
        }
    }

    let mut list: Vec<CutsceneEntry> = best_by_stem.into_values().map(|(_, e)| e).collect();
    sort_cutscenes(&mut list);
    list
}

fn collect_bik_dir(dir: &Path, priority: u8, best: &mut HashMap<String, (u8, CutsceneEntry)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_bik = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("bik"));
        if !is_bik {
            continue;
        }
        let Some(filename) = path.file_name().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem_lower = stem.to_ascii_lowercase();
        let (category, world_env, sort_order) = classify_cutscene(&stem_lower);
        let file_size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let candidate = CutsceneEntry {
            path,
            filename,
            stem_lower: stem_lower.clone(),
            category,
            world_env,
            sort_order,
            file_size_bytes,
        };
        match best.get(&stem_lower) {
            Some((cur_prio, _)) if *cur_prio <= priority => {}
            _ => {
                best.insert(stem_lower, (priority, candidate));
            }
        }
    }
}

// ===========================================================================
// Soundtrack Jukebox — Catalog Scanning, Filtering & Track Title Prettifier
// ===========================================================================

struct JukeboxCatalog {
    tracks: Vec<JukeboxTrack>,
    world_envs: Vec<u8>,
}

struct JukeboxTrack {
    event_name: String,
    title: String,
    world_env: u8,
    stage_id: String,
    duration_secs: f32,
    loop_start_idx: usize,
    segments: Vec<ResolvedSegment>,
}

/// Returns `true` if a DARE event qualifies as a genuine Jukebox soundtrack track
/// (musical `Play_M*` / `Play_Play_M*` event, not a jingle/outro/SFX, and `>= 8s`).
fn is_jukebox_track_candidate(event_name: &str, is_jingle: bool, duration_secs: f32) -> bool {
    if is_jingle || !duration_secs.is_finite() || duration_secs < MIN_TRACK_DURATION_SECS {
        return false;
    }
    let lower = event_name.trim().to_ascii_lowercase();
    let is_music_prefix = lower.starts_with("play_m") || lower.starts_with("play_play_m");
    if !is_music_prefix {
        return false;
    }
    if lower.starts_with("play_mj_")
        || lower.starts_with("play_mjt_")
        || lower.starts_with("play_mgr_")
        || lower.starts_with("play_mvt_rm_")
        || lower.ends_with("_ou")
        || lower.ends_with("_ou2")
        || lower.ends_with("_outro")
        || lower.ends_with("_01out")
    {
        return false;
    }
    true
}

fn scan_jukebox_catalog(data_dir: &Path) -> Result<JukeboxCatalog, String> {
    let sound_dir = find_sound_dir_ci(data_dir)
        .ok_or_else(|| format!("World/Sound directory not found under {}", data_dir.display()))?;

    // Map lowercase `.HXC` stem -> list of files (main + optional trans/ companion).
    let mut hxc_by_stem: HashMap<String, Vec<PathBuf>> = HashMap::new();
    collect_hxc_dir(&sound_dir, &mut hxc_by_stem);
    if let Some(trans) = find_ci_subdir(&sound_dir, "trans") {
        collect_hxc_dir(&trans, &mut hxc_by_stem);
    }

    if hxc_by_stem.is_empty() {
        return Err(format!("No .HXC sound banks found in {}", sound_dir.display()));
    }

    // Load FIXE.HXC once as fallback wave metadata if any stage bank references shared waves.
    let fixe_bank = hxc_by_stem
        .get("fixe")
        .and_then(|paths| {
            let mut b = SoundBank::default();
            for p in paths {
                let _ = b.merge_hxc_file(p);
            }
            Some(b)
        })
        .unwrap_or_default();

    let mut visited_stems: HashSet<String> = HashSet::new();
    visited_stems.insert("fixe".to_owned());

    // Build ordered scan plan: canonical campaign stages (Worlds 1..=9), then extra bonus banks.
    let mut scan_order: Vec<(u8, String)> = Vec::new();
    for world in CAMPAIGN_WORLDS {
        for stage in world.stages {
            let stem = stage.id.to_ascii_lowercase();
            if hxc_by_stem.contains_key(&stem) && visited_stems.insert(stem.clone()) {
                scan_order.push((world.env, stem));
            }
        }
    }
    let mut remaining: Vec<String> = hxc_by_stem
        .keys()
        .filter(|k| !visited_stems.contains(k.as_str()))
        .cloned()
        .collect();
    remaining.sort();
    for stem in remaining {
        scan_order.push((BONUS_WORLD_ENV, stem));
    }

    let mut seen_event_ids: HashSet<u32> = HashSet::new();
    let mut seen_wave_sigs: HashSet<Vec<WaveKey>> = HashSet::new();
    let mut tracks: Vec<JukeboxTrack> = Vec::new();

    for (world_env, stem) in scan_order {
        let Some(paths) = hxc_by_stem.get(&stem) else {
            continue;
        };
        let mut bank = SoundBank::default();
        for path in paths {
            if let Err(e) = bank.merge_hxc_file(path) {
                log::debug!("jukebox: skipping unreadable bank {}: {e}", path.display());
            }
        }
        let jingles = bank.jingle_event_ids();

        let mut candidates: Vec<(u32, String)> = bank
            .events
            .iter()
            .filter_map(|(&id, ev)| {
                if ev.action != EventAction::Play {
                    return None;
                }
                let lower = ev.name.to_ascii_lowercase();
                if lower.starts_with("play_m") || lower.starts_with("play_play_m") {
                    Some((id, ev.name.clone()))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

        for (event_id, event_name) in candidates {
            if seen_event_ids.contains(&event_id) {
                continue;
            }
            let resolved = bank
                .resolve(event_id, LANG_EN, 1)
                .or_else(|| {
                    // Fallback: copy missing wave entries from FIXE if needed.
                    if fixe_bank.waves.is_empty() {
                        return None;
                    }
                    let mut merged = bank.clone();
                    for (k, v) in &fixe_bank.waves {
                        merged.waves.entry(*k).or_insert_with(|| v.clone());
                    }
                    merged.resolve(event_id, LANG_EN, 1)
                });
            let Some(resolved) = resolved else {
                continue;
            };
            let duration_secs: f32 = resolved
                .segments
                .iter()
                .map(|s| s.wave.duration_secs())
                .sum();
            let is_jingle = jingles.contains(&event_id);
            if !is_jukebox_track_candidate(&event_name, is_jingle, duration_secs) {
                continue;
            }
            let sig: Vec<WaveKey> = resolved.segments.iter().map(|s| s.wave.key).collect();
            if sig.is_empty() || !seen_wave_sigs.insert(sig) {
                continue;
            }
            seen_event_ids.insert(event_id);
            let title = prettify_jukebox_track_title(&event_name);
            tracks.push(JukeboxTrack {
                event_name,
                title,
                world_env,
                stage_id: stem.clone(),
                duration_secs,
                loop_start_idx: resolved.loop_start_idx,
                segments: resolved.segments,
            });
        }
    }

    let mut world_envs: Vec<u8> = Vec::new();
    for tr in &tracks {
        if !world_envs.contains(&tr.world_env) {
            world_envs.push(tr.world_env);
        }
    }
    world_envs.sort_unstable();

    Ok(JukeboxCatalog { tracks, world_envs })
}

fn find_ci_subdir(parent: &Path, name: &str) -> Option<PathBuf> {
    let direct = parent.join(name);
    if direct.is_dir() {
        return Some(direct);
    }
    let rd = std::fs::read_dir(parent).ok()?;
    for entry in rd.flatten() {
        if entry.path().is_dir()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
        {
            return Some(entry.path());
        }
    }
    None
}

fn find_sound_dir_ci(data_dir: &Path) -> Option<PathBuf> {
    let world = find_ci_subdir(data_dir, "World")?;
    find_ci_subdir(&world, "Sound")
}

fn collect_hxc_dir(dir: &Path, map: &mut HashMap<String, Vec<PathBuf>>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_hxc = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("hxc"));
        if !is_hxc {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            map.entry(stem.to_ascii_lowercase()).or_default().push(path);
        }
    }
}

/// Converts a DARE soundtrack event name (e.g. `Play_MWt_For_01ExploA`,
/// `Play_MGt_Sk10_01Funk`, `Play_Play_M_Credits`) into a clean display title.
fn prettify_jukebox_track_title(event_name: &str) -> String {
    let lower = event_name.trim().to_ascii_lowercase();
    let curated: Option<&'static str> = match lower.as_str() {
        "play_mit_mur_01flight" => Some("Murfy's Flight"),
        "play_mit_mur_01fighta01" => Some("Murfy's Escort Battle"),
        "play_mit_for_01exploa" => Some("Glade of Dreams — Exploration"),
        "play_mit_fo_01platformt" => Some("Glade of Dreams — Platforming"),
        "play_mit_con_01introa_00" => Some("Fairy Council — Entrance"),
        "play_mit_con_01explooua" => Some("Outer Fairy Council I"),
        "play_mit_con_02explooua" => Some("Outer Fairy Council II"),
        "play_mit_con_01exploinav1" => Some("Council Chambers I"),
        "play_mit_con_01exploinav2" => Some("Council Chambers II"),
        "play_mit_con_01exploinb" => Some("Heart of the World I"),
        "play_mit_con_02exploinb" => Some("Heart of the World II"),
        "play_mit_con_01exploinc" => Some("Council Sanctuary"),
        "play_mit_con_01exploind" => Some("Council Finale I"),
        "play_mit_con_02exploind" => Some("Council Finale II"),
        "play_m_diskoteuf" => Some("Teensie Disco Party"),
        "play_m_diskoout" => Some("Teensie Disco Groove"),
        "play_play_m_credits" => Some("End Credits Theme"),
        "play_mgt_sk10_01disco" => Some("Teensie Highway — Disco"),
        "play_mgt_sk10_01funk" => Some("Teensie Highway — Funk"),
        "play_mgt_sk10_01bigbeat" => Some("Teensie Highway — Big Beat"),
        "play_mgt_sk10_01james" => Some("Teensie Highway — Spy Groove"),
        "play_mgt_sk10_01fallroom" => Some("Teensie Highway — Warp Zone"),
        "play_mwt_for_01exploa" => Some("Clearleaf Forest — Main Theme"),
        "play_mwt_fo_01platforma" => Some("Clearleaf Forest — Platforming"),
        "play_mwt_wd11_01explo" => Some("Forest Clearing — Exploration"),
        "play_mwt_wd11_01waterfall" => Some("Forest Waterfall"),
        "play_mwt_wd19_01explo" => Some("Doctor's Trail — Exploration"),
        "play_mwt_wd19_01platform" => Some("Doctor's Trail — Platforming"),
        "play_mwt_mas_01fighta_00" => Some("Master Kaag — Battle I"),
        "play_mwt_mas_01fightb_00" => Some("Master Kaag — Battle II"),
        "play_mvt_glo_01drunk" => Some("Globox's Plum Juice Theme"),
        "play_mwt_plum_01game_00" | "play_mrt_plummra_01game" => Some("Plum Challenge"),
        "play_mst_swbg_01explo_in" => Some("Bégoniax's Bayou"),
        "play_mst_bg_01meet_1" => Some("Meeting Bégoniax I"),
        "play_mst_bg_01meet_2" => Some("Meeting Bégoniax II"),
        "play_mst_swg_01expdark_in" => Some("Dark Marsh Exploration"),
        "play_mst_swrz_01explo" | "play_mst_swrz_01explo_in" => Some("Razoff's Swamp Grounds"),
        "play_mst_rz_01explo" | "play_mst_rz_01explo_in" => Some("Razoff's Mansion"),
        "play_mst_rz_01fighta" => Some("Count Razoff — Boss Battle I"),
        "play_mst_rz_01fightb_in" => Some("Count Razoff — Boss Battle II"),
        "play_mrt_mra_01explo" | "play_mrt_mra_01explo_in" => Some("Livid Shores — Exploration"),
        "play_mrt_mra_01platform" => Some("Tower of the Dead — Platforming"),
        "play_mrt_mrb_01explo_in" => Some("Land of the Livid Dead — Exploration I"),
        "play_mrt_mrc_01explo_in" => Some("Land of the Livid Dead — Exploration II"),
        "play_mrt_mrd_01explo1" => Some("Land of the Livid Dead — Exploration III"),
        "play_mrt_mrd_01explo2" => Some("Land of the Livid Dead — Exploration IV"),
        "play_mrt_mr_01lake_01" => Some("Céloche's Lake"),
        "play_mct_cel_01fight" => Some("Céloche — Boss Battle I"),
        "play_mct_cel_02fight" => Some("Céloche — Boss Battle II"),
        "play_mkt_kn_01exploa" => Some("Knaaren Caverns — Exploration I"),
        "play_mkt_kn_01explob" => Some("Knaaren Caverns — Exploration II"),
        "play_mkt_kn_01exploc" => Some("Knaaren Caverns — Exploration III"),
        "play_mkt_kn_01platforma" => Some("Knaaren Trials — Platforming I"),
        "play_mkt_kn_01platformb" => Some("Knaaren Trials — Platforming II"),
        "play_mkt_kn_01attack" => Some("Knaaren Pursuit"),
        "play_mkt_lepkn_01statue" => Some("Temple of the Leptys — Statue Chamber"),
        "play_mkt_r1kn_01intro" => Some("Reflux Arena Entrance"),
        "play_mbt_shoe_01theme" => Some("Rayman's Runaway Shoe"),
        "play_mnt_01grapnel" => Some("Longest Shortcut — Grappling I"),
        "play_mnt_02grapnel" => Some("Longest Shortcut — Grappling II"),
        "play_mnt_01balloon" | "play_mnt_02ballon" => Some("Longest Shortcut — Balloons"),
        "play_mnt_01toby" => Some("Longest Shortcut — LockJaw I"),
        "play_mnt_02toby" => Some("Longest Shortcut — LockJaw II"),
        "play_mnt_01plateform" => Some("Longest Shortcut — Platforming I"),
        "play_mnt_02plateform" => Some("Longest Shortcut — Platforming II"),
        "play_mlt_sea10" => Some("The Looming Sea"),
        "play_mnt_high_02explo" => Some("Snowy Slopes — Exploration"),
        "play_mnt_ski_01game" => Some("Avalanche Snowboard Run"),
        "play_mft_fact_01explo" => Some("Hoodlum HQ — Exploration I"),
        "play_mft_fact_02explo" => Some("Hoodlum HQ — Exploration II"),
        "play_mft_fact_03explo" => Some("Hoodlum HQ — Exploration III"),
        "play_mft_fact_04explo" => Some("Hoodlum HQ — Exploration IV"),
        "play_mft_fact_05explo" => Some("Hoodlum HQ — Exploration V"),
        "play_mft_fact_01platform" => Some("Hoodlum HQ — Platforming I"),
        "play_mft_fact_02platform" => Some("Hoodlum HQ — Platforming II"),
        "play_mft_fact_03platform" => Some("Hoodlum HQ — Platforming III"),
        "play_mft_flight01" => Some("Hoodlum HQ — Escape Flight"),
        "play_mtt_tower_01explo" => Some("Tower of the Leptys — Ascent I"),
        "play_mtt_tower_02explo" => Some("Tower of the Leptys — Ascent II"),
        "play_mtt_tower_01plateform" => Some("Tower of the Leptys — Platforming"),
        "play_mtt_tw30_01explo_a" => Some("Upper Spire — Exploration I"),
        "play_mtt_tw30_01explo_b" => Some("Upper Spire — Exploration II"),
        "play_mtt_tw30_01explo_c" => Some("Upper Spire — Exploration III"),
        "play_mtt_tw30_01fight_a" => Some("Upper Spire — Battle I"),
        "play_mtt_tw30_01fight_b" => Some("Upper Spire — Battle II"),
        "play_mtt_r2kn_01fight_00" => Some("Reflux Awakening — Phase I"),
        "play_mtt_r3kn_01fight_00" => Some("Reflux Awakening — Phase II"),
        "play_mtt_r4kn_01fight_00" => Some("Reflux Awakening — Phase III"),
        "play_mtt_r5kn_01fighta_00" => Some("Final Battle — Reflux I"),
        "play_mtt_r5kn_01fightb_00" => Some("Final Battle — Reflux II"),
        "play_mtt_r5kn_01fightc_00" => Some("Final Battle — Reflux III"),
        "play_mbt_ballmap" => Some("Minigame — Ball Arena"),
        "play_mbt_snipemap" => Some("Minigame — Hoodlum Sniper"),
        "play_mbt_01helico01" => Some("Minigame — Throttle Copter"),
        _ => None,
    };
    if let Some(title) = curated {
        return title.to_owned();
    }

    // Algorithmic fallback: strip Play_ & DARE category prefix (`MWt_`, `MCt_`, `M_`, etc.)
    let mut s = event_name.trim();
    loop {
        if let Some(rest) = strip_prefix_ci(s, "play_") {
            s = rest;
        } else {
            break;
        }
    }
    // Strip 1-3 char DARE music group prefix followed by '_' (e.g. `MIt_`, `MCt_`, `M_`).
    if let Some((head, tail)) = s.split_once('_') {
        if head.len() <= 3 && head.as_bytes().first().is_some_and(|b| b.eq_ignore_ascii_case(&b'm')) {
            s = tail;
        }
    }
    let cleaned = prettify_cutscene_stem(s);
    let mut out_words: Vec<String> = Vec::new();
    for w in cleaned.split_whitespace() {
        let mapped = match w.to_ascii_lowercase().as_str() {
            "explo" => "Exploration",
            "plateform" | "platform" => "Platforming",
            "cagou" | "mcag" | "mcagou" => "Hoodlum",
            "amb" => "Ambush",
            "rythmic" => "Rhythmic",
            "smal" => "Skirmish",
            "med" => "Battle",
            "cine" => "Cutscene",
            "ballon" => "Balloon",
            "sorcier" => "Sorcerer",
            "stic" => "Stumbleboom",
            "in" | "00" => continue,
            _ => w,
        };
        out_words.push(mapped.to_owned());
    }
    if out_words.is_empty() {
        prettify_cutscene_stem(event_name)
    } else {
        out_words.join(" ")
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        .then(|| &s[prefix.len()..])
}

fn jukebox_world_label(env: u8, lang: Language) -> &'static str {
    if (1..=9).contains(&env) {
        i18n::world_name(env, lang)
    } else {
        t(
            lang,
            "Bonus & Minigames",
            "Bonus & Mini-jeux",
            "Extras y minijuegos",
            "Bonus e minigiochi",
            "Bonus & Minispiele",
        )
    }
}

fn short_world_label(env: u8, lang: Language) -> &'static str {
    match env {
        1 => t(lang, "Fairy Council", "Concile", "Concilio", "Concilio", "Feenrat"),
        2 => t(lang, "Clearleaf", "Clairefeuille", "Claro de Hoja", "Chiarafoglia", "Wald"),
        3 => t(lang, "Bog of Murk", "Marais", "Ciénaga", "Palude", "Moor"),
        4 => t(lang, "Livid Dead", "Lande", "Muertos", "Morti Lividi", "Seelenland"),
        5 => t(lang, "Knaaren", "Knaarens", "Knaaren", "Knaaren", "Knaaren"),
        6 => t(lang, "Shortcut", "Raccourci", "Atajo", "Scorciatoia", "Abkürzung"),
        7 => t(lang, "Summit", "Sommet", "Cumbre", "Cima", "Gipfel"),
        8 => t(lang, "Hoodlum HQ", "QG Hoodlum", "Cuartel HQ", "QG Hoodlum", "Hoodlum-HQ"),
        9 => t(lang, "Leptys Tower", "Tour Leptys", "Torre Leptys", "Torre Leptys", "Leptys-Turm"),
        _ => jukebox_world_label(env, lang),
    }
}

fn localized_stage_label(stage_id: &str, lang: Language) -> String {
    if let Some((_, _, stage)) = find_stage(stage_id) {
        return i18n::stage_title(stage.id, stage.title, lang).to_owned();
    }
    match stage_id.to_ascii_lowercase().as_str() {
        "ballmap" => t(lang, "Ball Arena", "Arène Ballon", "Arena Balón", "Arena Palla", "Ball-Arena").to_owned(),
        "snipe_00" => t(lang, "Hoodlum Sniper", "Sniper Hoodlum", "Francotirador", "Cecchino Hoodlum", "Hoodlum-Scharfschütze").to_owned(),
        "toudi_00" => t(lang, "Throttle Copter", "Hélicoptère", "Helicóptero", "Elicottero", "Helikopter-Kurs").to_owned(),
        "menumap" => t(lang, "Main Menu", "Menu principal", "Menú principal", "Menu principale", "Hauptmenü").to_owned(),
        other => prettify_cutscene_stem(other),
    }
}

fn world_accent_color(env: u8, p: UiPalette) -> Color32 {
    if let Some(world) = world_by_env(env) {
        p.adapt_accent(world.accent_rgb)
    } else {
        p.violet
    }
}

// ===========================================================================
// Track Decoding & Stitching
// ===========================================================================

/// Decoded interleaved stereo `f32` track ready for lock-free realtime playback.
struct DecodedTrack {
    sample_rate: u32,
    /// Interleaved stereo samples (`[L0, R0, L1, R1, ...]`), length = `total_frames * 2`.
    samples: Vec<f32>,
    total_frames: usize,
    /// Frame to wrap back to when looping (skips leading `*_In` intro segments).
    loop_start_frame: usize,
}

fn decode_track_segments(
    archives: &AudioArchives,
    segments: &[ResolvedSegment],
    loop_start_idx: usize,
) -> Result<Arc<DecodedTrack>, String> {
    if segments.is_empty() {
        return Err("Track contains no audio segments".into());
    }

    let mut decoded_segs: Vec<(DecodedAudio, f32)> = Vec::with_capacity(segments.len());
    for seg in segments {
        match archives.decode(&seg.wave) {
            Ok(audio) if !audio.samples.is_empty() && audio.sample_rate > 0 => {
                decoded_segs.push((audio, seg.gain_linear));
            }
            Ok(_) => {}
            Err(e) => {
                log::debug!("jukebox: skipping unreadable segment {}: {e}", seg.wav_name);
            }
        }
    }
    if decoded_segs.is_empty() {
        return Err("Could not decode any audio segments from Data.hst / Data.hos".into());
    }

    let base_rate = decoded_segs[0].0.sample_rate.max(8000);
    let mut stereo: Vec<f32> = Vec::new();
    let mut loop_start_frame = 0usize;

    for (seg_idx, (audio, gain_linear)) in decoded_segs.iter().enumerate() {
        if seg_idx == loop_start_idx {
            loop_start_frame = stereo.len() / 2;
        }
        let ch = audio.channels.max(1) as usize;
        let frames = audio.samples.len() / ch;
        if frames == 0 {
            continue;
        }
        let scale = gain_linear.clamp(0.0, 2.5) * (1.0 / 32768.0);
        if audio.sample_rate == base_rate {
            stereo.reserve(frames * 2);
            if ch == 1 {
                for &s in &audio.samples[..frames] {
                    let v = s as f32 * scale;
                    stereo.push(v);
                    stereo.push(v);
                }
            } else {
                for f in 0..frames {
                    stereo.push(audio.samples[f * ch] as f32 * scale);
                    stereo.push(audio.samples[f * ch + 1] as f32 * scale);
                }
            }
        } else {
            // Resample mismatched segment sample rates smoothly to `base_rate`.
            let ratio = audio.sample_rate as f64 / base_rate as f64;
            let out_frames = ((frames as f64) / ratio).round().max(1.0) as usize;
            stereo.reserve(out_frames * 2);
            for out_f in 0..out_frames {
                let src_pos = (out_f as f64 * ratio).min((frames - 1) as f64);
                let i0 = src_pos as usize;
                let i1 = (i0 + 1).min(frames - 1);
                let frac = (src_pos - i0 as f64) as f32;
                if ch == 1 {
                    let s0 = audio.samples[i0] as f32;
                    let s1 = audio.samples[i1] as f32;
                    let v = (s0 + (s1 - s0) * frac) * scale;
                    stereo.push(v);
                    stereo.push(v);
                } else {
                    let l0 = audio.samples[i0 * ch] as f32;
                    let r0 = audio.samples[i0 * ch + 1] as f32;
                    let l1 = audio.samples[i1 * ch] as f32;
                    let r1 = audio.samples[i1 * ch + 1] as f32;
                    stereo.push((l0 + (l1 - l0) * frac) * scale);
                    stereo.push((r0 + (r1 - r0) * frac) * scale);
                }
            }
        }
    }

    let total_frames = stereo.len() / 2;
    if total_frames == 0 {
        return Err("Decoded track is empty".into());
    }
    if loop_start_frame >= total_frames {
        loop_start_frame = 0;
    }

    // Gentle peak safety normalization if any stacked segment exceeds full scale.
    let peak = stereo.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    if peak > 0.96 {
        let norm = 0.95 / peak;
        for s in &mut stereo {
            *s *= norm;
        }
    }

    Ok(Arc::new(DecodedTrack {
        sample_rate: base_rate,
        samples: stereo,
        total_frames,
        loop_start_frame,
    }))
}

// ===========================================================================
// Lightweight Lock-Free `cpal 0.18.2` Jukebox Player & 16-Band Equalizer DSP
// ===========================================================================

/// Unconditionally stable 2-pole RBJ constant-peak-gain bandpass biquad filter
/// (Direct Form II Transposed, zero heap allocations, denormal-safe).
#[derive(Clone, Copy)]
struct EqBiquad {
    b0: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl EqBiquad {
    fn bandpass(freq_hz: f32, q: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let fc = freq_hz.clamp(20.0, sr * 0.42);
        let w0 = 2.0 * PI * fc / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q.max(0.5));
        let inv_a0 = 1.0 / (1.0 + alpha);
        Self {
            b0: alpha * inv_a0,
            a1: (-2.0 * cos_w0) * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        let mut nz1 = -self.a1 * y + self.z2;
        let mut nz2 = -self.b0 * x - self.a2 * y;
        if nz1.abs() < 1e-18 {
            nz1 = 0.0;
        }
        if nz2.abs() < 1e-18 {
            nz2 = 0.0;
        }
        self.z1 = nz1;
        self.z2 = nz2;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

enum JukeboxOp {
    LoadTrack(Arc<DecodedTrack>),
    SetPlaying(bool),
    SeekFrame(u64),
    Stop,
}

struct JukeboxShared {
    cursor_frame: AtomicU64,
    total_frames: AtomicU64,
    sample_rate: AtomicU32,
    playing: AtomicBool,
    finished: AtomicBool,
    looping: AtomicBool,
    volume_bits: AtomicU32,
    eq_bands: [AtomicU32; EQ_BANDS],
}

impl JukeboxShared {
    fn new(initial_volume: f32, looping: bool) -> Self {
        Self {
            cursor_frame: AtomicU64::new(0),
            total_frames: AtomicU64::new(0),
            sample_rate: AtomicU32::new(44100),
            playing: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            looping: AtomicBool::new(looping),
            volume_bits: AtomicU32::new(initial_volume.clamp(0.0, 1.0).to_bits()),
            eq_bands: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
        }
    }
}

/// Pure realtime playback & 16-band spectrum analysis core owned exclusively by
/// the `cpal` audio callback (zero locks, zero allocations per buffer).
struct JukeboxAudioCore {
    device_rate: f32,
    track: Option<Arc<DecodedTrack>>,
    cursor: f64,
    playing: bool,
    cur_gain: f32,
    eq_filters: [EqBiquad; EQ_BANDS],
    eq_env: [f32; EQ_BANDS],
    shared: Arc<JukeboxShared>,
    op_rx: Receiver<JukeboxOp>,
}

impl JukeboxAudioCore {
    fn new(device_rate: f32, shared: Arc<JukeboxShared>, op_rx: Receiver<JukeboxOp>) -> Self {
        let eq_filters = std::array::from_fn(|i| EqBiquad::bandpass(EQ_FREQS_HZ[i], 2.1, device_rate));
        Self {
            device_rate: device_rate.max(8000.0),
            track: None,
            cursor: 0.0,
            playing: false,
            cur_gain: 0.0,
            eq_filters,
            eq_env: [0.0; EQ_BANDS],
            shared,
            op_rx,
        }
    }

    fn drain_ops(&mut self) {
        while let Ok(op) = self.op_rx.try_recv() {
            match op {
                JukeboxOp::LoadTrack(track) => {
                    self.shared
                        .total_frames
                        .store(track.total_frames as u64, Ordering::Relaxed);
                    self.shared
                        .sample_rate
                        .store(track.sample_rate, Ordering::Relaxed);
                    self.shared.cursor_frame.store(0, Ordering::Relaxed);
                    self.shared.finished.store(false, Ordering::Relaxed);
                    self.shared.playing.store(true, Ordering::Relaxed);
                    self.track = Some(track);
                    self.cursor = 0.0;
                    self.playing = true;
                    for f in &mut self.eq_filters {
                        f.reset();
                    }
                }
                JukeboxOp::SetPlaying(play) => {
                    if self.track.is_some() {
                        if play {
                            if let Some(tr) = &self.track {
                                if (self.cursor as usize) >= tr.total_frames {
                                    self.cursor = 0.0;
                                }
                            }
                            self.shared.finished.store(false, Ordering::Relaxed);
                        }
                        self.playing = play;
                        self.shared.playing.store(play, Ordering::Relaxed);
                    }
                }
                JukeboxOp::SeekFrame(frame) => {
                    if let Some(tr) = &self.track {
                        let clamped = (frame as usize).min(tr.total_frames.saturating_sub(1));
                        self.cursor = clamped as f64;
                        self.shared
                            .cursor_frame
                            .store(clamped as u64, Ordering::Relaxed);
                        self.shared.finished.store(false, Ordering::Relaxed);
                    }
                }
                JukeboxOp::Stop => {
                    self.playing = false;
                    self.cursor = 0.0;
                    self.track = None;
                    self.shared.playing.store(false, Ordering::Relaxed);
                    self.shared.cursor_frame.store(0, Ordering::Relaxed);
                    self.shared.total_frames.store(0, Ordering::Relaxed);
                    self.shared.finished.store(false, Ordering::Relaxed);
                    for f in &mut self.eq_filters {
                        f.reset();
                    }
                }
            }
        }
    }

    fn render_into(&mut self, out: &mut [f32], channels: usize) {
        self.drain_ops();
        if channels == 0 {
            return;
        }
        let frames = out.len() / channels;
        if frames == 0 {
            return;
        }

        let target_vol =
            f32::from_bits(self.shared.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let looping = self.shared.looping.load(Ordering::Relaxed);
        let dt = 1.0 / self.device_rate;
        let gain_slew = (dt * 95.0).min(1.0);

        let mut band_sq = [0.0f32; EQ_BANDS];
        let mut active_samples = 0usize;

        for f in 0..frames {
            let want_gain = if self.playing && self.track.is_some() {
                target_vol
            } else {
                0.0
            };
            self.cur_gain += (want_gain - self.cur_gain) * gain_slew;

            let (mut raw_l, mut raw_r) = (0.0f32, 0.0f32);
            if self.playing {
                if let Some(track) = &self.track {
                    let total = track.total_frames;
                    if total > 0 {
                        let idx0 = self.cursor as usize;
                        if idx0 >= total {
                            if looping {
                                self.cursor = track.loop_start_frame.min(total - 1) as f64;
                            } else {
                                self.playing = false;
                                self.cursor = total as f64;
                                self.shared.playing.store(false, Ordering::Relaxed);
                                self.shared.finished.store(true, Ordering::Relaxed);
                            }
                        }
                        if self.playing {
                            let i0 = (self.cursor as usize).min(total - 1);
                            let i1 = if i0 + 1 < total {
                                i0 + 1
                            } else if looping {
                                track.loop_start_frame.min(total - 1)
                            } else {
                                i0
                            };
                            let frac = (self.cursor - i0 as f64) as f32;
                            let l0 = track.samples[i0 * 2];
                            let r0 = track.samples[i0 * 2 + 1];
                            let l1 = track.samples[i1 * 2];
                            let r1 = track.samples[i1 * 2 + 1];
                            raw_l = l0 + (l1 - l0) * frac;
                            raw_r = r0 + (r1 - r0) * frac;

                            self.cursor += track.sample_rate as f64 / self.device_rate as f64;
                            if (self.cursor as usize) >= total {
                                if looping {
                                    self.cursor = track.loop_start_frame.min(total - 1) as f64;
                                } else {
                                    self.playing = false;
                                    self.cursor = total as f64;
                                    self.shared.playing.store(false, Ordering::Relaxed);
                                    self.shared.finished.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                }
            }

            // Analyze live pre-master PCM signal whenever audible so equalizer bars
            // stay crisp even at low master volume, while falling to zero when muted/paused.
            if self.playing && target_vol > 0.001 {
                let mono = 0.5 * (raw_l + raw_r);
                active_samples += 1;
                for b in 0..EQ_BANDS {
                    let y = self.eq_filters[b].process(mono);
                    band_sq[b] += y * y;
                }
            }

            let out_l = soft_limit(raw_l * self.cur_gain);
            let out_r = soft_limit(raw_r * self.cur_gain);
            let base = f * channels;
            if channels == 1 {
                out[base] = 0.5 * (out_l + out_r);
            } else {
                out[base] = out_l;
                out[base + 1] = out_r;
                for extra in &mut out[base + 2..base + channels] {
                    *extra = 0.0;
                }
            }
        }

        // Publish playback position & 16-band RMS equalizer levels lock-free.
        self.shared
            .cursor_frame
            .store(self.cursor.max(0.0) as u64, Ordering::Relaxed);

        let block_dt = frames as f32 / self.device_rate;
        let decay = (block_dt * 12.0).min(1.0);
        for b in 0..EQ_BANDS {
            let level = if active_samples > 0 {
                let rms = (band_sq[b] / active_samples as f32).sqrt();
                // Gentle logarithmic compression maps subtle quiet passages & loud peaks smoothly to 0..=1.
                let weighted = rms * EQ_BAND_GAIN[b] * 2.8;
                (weighted / (1.0 + weighted * 0.65)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if level > self.eq_env[b] {
                self.eq_env[b] += (level - self.eq_env[b]) * (block_dt * 42.0).min(1.0);
            } else {
                self.eq_env[b] += (level - self.eq_env[b]) * decay;
            }
            self.shared.eq_bands[b].store(self.eq_env[b].to_bits(), Ordering::Relaxed);
        }
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if x.abs() <= 0.90 {
        x
    } else {
        x.signum() * (0.90 + 0.10 * ((x.abs() - 0.90) / 0.10).tanh())
    }
}

/// Lightweight, cross-platform `cpal 0.18.2` audio player for the Soundtrack Jukebox.
struct JukeboxPlayer {
    stream: Option<cpal::Stream>,
    op_tx: Option<Sender<JukeboxOp>>,
    shared: Arc<JukeboxShared>,
    has_track: bool,
    volume: f32,
    looping: bool,
    device_error: Option<String>,
}

impl JukeboxPlayer {
    fn new() -> Self {
        let initial_vol = 0.8;
        let looping = true;
        Self {
            stream: None,
            op_tx: None,
            shared: Arc::new(JukeboxShared::new(initial_vol, looping)),
            has_track: false,
            volume: initial_vol,
            looping,
            device_error: None,
        }
    }

    fn ensure_stream(&mut self) -> bool {
        if self.stream.is_some() && self.op_tx.is_some() {
            return true;
        }
        if std::env::var_os("RH_NO_AUDIO").is_some() {
            self.device_error = Some("RH_NO_AUDIO set".into());
            return false;
        }

        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(JukeboxShared::new(self.volume, self.looping));
        match open_jukebox_stream(shared.clone(), rx) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.op_tx = Some(tx);
                self.shared = shared;
                self.device_error = None;
                true
            }
            Err(err) => {
                log::warn!("jukebox: {err}; degrading gracefully");
                self.stream = None;
                self.op_tx = None;
                self.device_error = Some(err);
                false
            }
        }
    }

    fn play_track(&mut self, track: Arc<DecodedTrack>) {
        self.has_track = true;
        if !self.ensure_stream() {
            // Still record track metadata so UI displays duration safely without panicking.
            self.shared
                .total_frames
                .store(track.total_frames as u64, Ordering::Relaxed);
            self.shared
                .sample_rate
                .store(track.sample_rate, Ordering::Relaxed);
            self.shared.cursor_frame.store(0, Ordering::Relaxed);
            self.shared.playing.store(false, Ordering::Relaxed);
            return;
        }
        if let Some(tx) = &self.op_tx {
            let _ = tx.send(JukeboxOp::LoadTrack(track));
        }
    }

    fn toggle_pause(&mut self) {
        if !self.has_track {
            return;
        }
        let next = !self.is_playing();
        if let Some(tx) = &self.op_tx {
            let _ = tx.send(JukeboxOp::SetPlaying(next));
        }
    }

    fn seek_fraction(&mut self, frac: f32) {
        if !self.has_track {
            return;
        }
        let total = self.shared.total_frames.load(Ordering::Relaxed);
        if total == 0 {
            return;
        }
        let frame = ((total as f64) * (frac.clamp(0.0, 1.0) as f64)).round() as u64;
        if let Some(tx) = &self.op_tx {
            let _ = tx.send(JukeboxOp::SeekFrame(frame));
        }
    }

    fn stop_and_release(&mut self) {
        if let Some(tx) = self.op_tx.take() {
            let _ = tx.send(JukeboxOp::Stop);
        }
        self.stream = None;
        self.has_track = false;
        self.shared.playing.store(false, Ordering::Relaxed);
        self.shared.cursor_frame.store(0, Ordering::Relaxed);
        self.shared.finished.store(false, Ordering::Relaxed);
        for band in &self.shared.eq_bands {
            band.store(0.0f32.to_bits(), Ordering::Relaxed);
        }
    }

    fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.0);
        self.shared
            .volume_bits
            .store(self.volume.to_bits(), Ordering::Relaxed);
    }

    fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
        self.shared.looping.store(looping, Ordering::Relaxed);
    }

    fn is_looping(&self) -> bool {
        self.looping
    }

    fn is_playing(&self) -> bool {
        self.stream.is_some() && self.shared.playing.load(Ordering::Relaxed)
    }

    fn has_track(&self) -> bool {
        self.has_track
    }

    fn take_finished(&self) -> bool {
        self.shared.finished.swap(false, Ordering::Relaxed)
    }

    fn playback_times(&self) -> (f32, f32) {
        let sr = self.shared.sample_rate.load(Ordering::Relaxed).max(1) as f32;
        let cur = self.shared.cursor_frame.load(Ordering::Relaxed) as f32;
        let tot = self.shared.total_frames.load(Ordering::Relaxed) as f32;
        ((cur / sr).min(tot / sr), tot / sr)
    }

    fn read_eq_bands(&self) -> [f32; EQ_BANDS] {
        std::array::from_fn(|i| {
            f32::from_bits(self.shared.eq_bands[i].load(Ordering::Relaxed)).clamp(0.0, 1.0)
        })
    }

    fn device_error(&self) -> Option<&str> {
        self.device_error.as_deref()
    }
}

/// Opens a `cpal 0.18.2` output stream supporting all 6 standard PCM sample
/// formats (`F32`, `F64`, `I16`, `U16`, `I32`, `U32`) across Linux, Windows,
/// and macOS, returning an error cleanly if no audio output device exists.
fn open_jukebox_stream(
    shared: Arc<JukeboxShared>,
    op_rx: Receiver<JukeboxOp>,
) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default audio output device".to_owned())?;
    let mut config = device
        .default_output_config()
        .map_err(|e| format!("default_output_config failed: {e}"))?;

    let supported_fmt = |f: cpal::SampleFormat| {
        matches!(
            f,
            cpal::SampleFormat::F32
                | cpal::SampleFormat::I16
                | cpal::SampleFormat::U16
                | cpal::SampleFormat::I32
                | cpal::SampleFormat::U32
                | cpal::SampleFormat::F64
        )
    };
    if !supported_fmt(config.sample_format()) {
        if let Ok(mut ranges) = device.supported_output_configs() {
            if let Some(best) =
                ranges.find(|r| supported_fmt(r.sample_format()) && r.channels() >= 1)
            {
                config = best.with_max_sample_rate();
            }
        }
    }

    let sample_rate = config.sample_rate() as f32;
    let channels = config.channels().max(1) as usize;
    let mut core = JukeboxAudioCore::new(sample_rate, shared, op_rx);
    let err_fn = |err| log::warn!("jukebox audio stream error: {err}");
    let stream_cfg: cpal::StreamConfig = config.clone().into();

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [f32], _| {
                core.render_into(data, channels);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::F64 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [f64], _| {
                    scratch.resize(data.len(), 0.0f32);
                    core.render_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = src.clamp(-1.0, 1.0) as f64;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [i16], _| {
                    scratch.resize(data.len(), 0.0f32);
                    core.render_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [u16], _| {
                    scratch.resize(data.len(), 0.0f32);
                    core.render_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = ((src.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I32 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [i32], _| {
                    scratch.resize(data.len(), 0.0f32);
                    core.render_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) as f64 * i32::MAX as f64) as i32;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U32 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [u32], _| {
                    scratch.resize(data.len(), 0.0f32);
                    core.render_into(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = ((src.clamp(-1.0, 1.0) as f64 * 0.5 + 0.5) * u32::MAX as f64) as u32;
                    }
                },
                err_fn,
                None,
            )
        }
        other => return Err(format!("unsupported sample format {other:?}")),
    }
    .map_err(|e| format!("build_output_stream failed: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("stream.play() failed: {e}"))?;
    Ok(stream)
}

// ===========================================================================
// Formatting & Visual Helpers
// ===========================================================================

fn effective_jukebox_volume(audio: AudioSettings) -> f32 {
    if audio.muted {
        0.0
    } else {
        (audio.master * audio.music).clamp(0.0, 1.0)
    }
}

/// Formats a duration in seconds as `MM:SS` (clamping invalid/negative values to `00:00`).
fn format_duration_mmss(secs: f32) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "00:00".to_owned();
    }
    let total = secs.floor() as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}

fn format_file_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes as f64 >= KB {
        format!("{:.0} KB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Crisp pure-vector media glyphs drawn via [`egui::Painter`] so transport
/// controls never rely on OS emoji/symbol fonts (preventing tofu rectangles).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaIcon {
    Prev,
    Play,
    Pause,
    Stop,
    Next,
    Loop,
    MusicNote,
    ClearX,
}

fn paint_media_icon(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    icon: MediaIcon,
    color: Color32,
) {
    let r = size * 0.5;
    match icon {
        MediaIcon::Play => {
            let pts = vec![
                Pos2::new(center.x - r * 0.65, center.y - r * 0.85),
                Pos2::new(center.x + r * 0.90, center.y),
                Pos2::new(center.x - r * 0.65, center.y + r * 0.85),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        MediaIcon::Pause => {
            let bar_w = (size * 0.26).max(2.2);
            let bar_h = size * 0.84;
            let gap = size * 0.16;
            let left = Rect::from_center_size(
                Pos2::new(center.x - (bar_w + gap) * 0.5, center.y),
                Vec2::new(bar_w, bar_h),
            );
            let right = Rect::from_center_size(
                Pos2::new(center.x + (bar_w + gap) * 0.5, center.y),
                Vec2::new(bar_w, bar_h),
            );
            painter.rect_filled(left, 1.2, color);
            painter.rect_filled(right, 1.2, color);
        }
        MediaIcon::Stop => {
            let side = size * 0.76;
            let sq = Rect::from_center_size(center, Vec2::splat(side));
            painter.rect_filled(sq, 1.8, color);
        }
        MediaIcon::Prev => {
            let bar_w = (size * 0.20).max(2.0);
            let bar_h = size * 0.82;
            let bar = Rect::from_center_size(
                Pos2::new(center.x - r * 0.68, center.y),
                Vec2::new(bar_w, bar_h),
            );
            painter.rect_filled(bar, 1.0, color);
            let pts = vec![
                Pos2::new(center.x + r * 0.80, center.y - r * 0.82),
                Pos2::new(center.x - r * 0.42, center.y),
                Pos2::new(center.x + r * 0.80, center.y + r * 0.82),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        MediaIcon::Next => {
            let bar_w = (size * 0.20).max(2.0);
            let bar_h = size * 0.82;
            let bar = Rect::from_center_size(
                Pos2::new(center.x + r * 0.68, center.y),
                Vec2::new(bar_w, bar_h),
            );
            painter.rect_filled(bar, 1.0, color);
            let pts = vec![
                Pos2::new(center.x - r * 0.80, center.y - r * 0.82),
                Pos2::new(center.x + r * 0.42, center.y),
                Pos2::new(center.x - r * 0.80, center.y + r * 0.82),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        MediaIcon::Loop => {
            let stroke = Stroke::new((size * 0.14).max(1.5), color);
            let lx = center.x - r * 0.72;
            let rx = center.x + r * 0.72;
            let ty = center.y - r * 0.46;
            let by = center.y + r * 0.46;
            // Top path -> rightward arrow at top-right
            painter.line_segment([Pos2::new(lx, ty + r * 0.34), Pos2::new(lx, ty)], stroke);
            painter.line_segment([Pos2::new(lx, ty), Pos2::new(rx - r * 0.22, ty)], stroke);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(rx - r * 0.36, ty - r * 0.36),
                    Pos2::new(rx + r * 0.14, ty),
                    Pos2::new(rx - r * 0.36, ty + r * 0.36),
                ],
                color,
                Stroke::NONE,
            ));
            // Bottom path -> leftward arrow at bottom-left
            painter.line_segment([Pos2::new(rx, by - r * 0.34), Pos2::new(rx, by)], stroke);
            painter.line_segment([Pos2::new(rx, by), Pos2::new(lx + r * 0.22, by)], stroke);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(lx + r * 0.36, by - r * 0.36),
                    Pos2::new(lx - r * 0.14, by),
                    Pos2::new(lx + r * 0.36, by + r * 0.36),
                ],
                color,
                Stroke::NONE,
            ));
        }
        MediaIcon::MusicNote => {
            let stroke = Stroke::new((size * 0.15).max(1.5), color);
            let head_c = Pos2::new(center.x - r * 0.26, center.y + r * 0.46);
            painter.circle_filled(head_c, (r * 0.38).max(2.2), color);
            let stem_x = head_c.x + r * 0.26;
            let stem_top = center.y - r * 0.78;
            painter.line_segment([Pos2::new(stem_x, head_c.y - r * 0.1), Pos2::new(stem_x, stem_top)], stroke);
            painter.line_segment(
                [Pos2::new(stem_x, stem_top), Pos2::new(stem_x + r * 0.62, stem_top + r * 0.42)],
                stroke,
            );
        }
        MediaIcon::ClearX => {
            let stroke = Stroke::new((size * 0.16).max(1.6), color);
            let d = r * 0.72;
            painter.line_segment(
                [Pos2::new(center.x - d, center.y - d), Pos2::new(center.x + d, center.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x + d, center.y - d), Pos2::new(center.x - d, center.y + d)],
                stroke,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_media_button(
    ui: &mut egui::Ui,
    icon: MediaIcon,
    label: &str,
    icon_on_right: bool,
    primary: bool,
    enabled: bool,
    focus_outline: bool,
    min_w: f32,
    p: UiPalette,
) -> egui::Response {
    let font = semibold(if primary { 13.8 } else { 13.0 });
    let fg = if !enabled {
        p.ink_muted.gamma_multiply(0.55)
    } else if primary {
        p.on_accent
    } else {
        p.ink
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
    let icon_sz = 11.0;
    let gap = 7.0;
    let pad_x = 13.0;
    let content_w = icon_sz + gap + galley.size().x;
    let btn_w = (content_w + pad_x * 2.0).max(min_w);
    let btn_h = 32.0;

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(btn_w, btn_h), sense);
    if enabled {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    let bg = if !enabled {
        if primary { p.recessed } else { p.surface.gamma_multiply(0.6) }
    } else if primary {
        if resp.hovered() {
            p.accent.gamma_multiply(1.08)
        } else {
            p.accent
        }
    } else if resp.hovered() {
        p.surface_hi
    } else {
        p.surface
    };

    let stroke = if focus_outline && enabled {
        Stroke::new(1.8, p.ink)
    } else if primary || p.dark {
        Stroke::NONE
    } else {
        Stroke::new(1.0, p.border)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, bg);
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, 8.0, stroke, StrokeKind::Inside);
    }

    let start_x = rect.center().x - content_w * 0.5;
    let cy = rect.center().y;
    if icon_on_right {
        let text_pos = Pos2::new(start_x, cy - galley.size().y * 0.5);
        let icon_c = Pos2::new(start_x + galley.size().x + gap + icon_sz * 0.5, cy);
        painter.galley(text_pos, galley, fg);
        paint_media_icon(painter, icon_c, icon_sz, icon, fg);
    } else {
        let icon_c = Pos2::new(start_x + icon_sz * 0.5, cy);
        let text_pos = Pos2::new(start_x + icon_sz + gap, cy - galley.size().y * 0.5);
        paint_media_icon(painter, icon_c, icon_sz, icon, fg);
        painter.galley(text_pos, galley, fg);
    }
    resp
}

fn draw_mini_chip(ui: &mut egui::Ui, label: &str, color: Color32, p: UiPalette) {
    egui::Frame::NONE
        .fill(p.tint_fill(color))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).font(semibold(11.5)).color(color));
        });
}

fn paint_film_badge(
    painter: &egui::Painter,
    rect: Rect,
    index: usize,
    accent: Color32,
    p: UiPalette,
) {
    painter.rect_filled(rect, 9.0, p.tint_fill(accent));
    painter.rect_stroke(
        rect,
        9.0,
        Stroke::new(1.0, accent.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
    // Subtle sprocket dots on left & right edge
    let dot_col = accent.gamma_multiply(0.45);
    for dy in [-9.0, 0.0, 9.0] {
        painter.circle_filled(Pos2::new(rect.left() + 5.0, rect.center().y + dy), 1.4, dot_col);
        painter.circle_filled(Pos2::new(rect.right() - 5.0, rect.center().y + dy), 1.4, dot_col);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("{index:02}"),
        semibold(13.0),
        accent,
    );
}

fn paint_progress_bar(
    painter: &egui::Painter,
    rect: Rect,
    frac: f32,
    active_hover: bool,
    accent: Color32,
    p: UiPalette,
) {
    let track_h = if active_hover { 8.0 } else { 6.0 };
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), track_h));
    painter.rect_filled(track, track_h * 0.5, p.recessed);
    if !p.dark {
        painter.rect_stroke(
            track,
            track_h * 0.5,
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
    }
    let fill_w = (track.width() * frac.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 0.5 {
        let fill = Rect::from_min_size(track.min, Vec2::new(fill_w, track_h));
        painter.rect_filled(fill, track_h * 0.5, accent);
    }
    let thumb_x = track.left() + fill_w;
    let thumb_r = if active_hover { 7.0 } else { 5.0 };
    painter.circle_filled(Pos2::new(thumb_x, track.center().y), thumb_r, accent);
    painter.circle_filled(Pos2::new(thumb_x, track.center().y), thumb_r * 0.45, p.glow_core);
}

fn paint_equalizer(
    painter: &egui::Painter,
    rect: Rect,
    bands: &[f32; EQ_BANDS],
    peaks: &[f32; EQ_BANDS],
    world_accent: Color32,
    p: UiPalette,
) {
    // Recessed visualizer bay matching both Light & Dark palettes
    let bg = if p.dark {
        p.bg_deep
    } else {
        p.recessed
    };
    painter.rect_filled(rect, 9.0, bg);
    painter.rect_stroke(
        rect,
        9.0,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );

    let pad_x = 10.0;
    let pad_y = 8.0;
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
        Pos2::new(rect.right() - pad_x, rect.bottom() - pad_y),
    );
    if inner.width() <= 8.0 || inner.height() <= 8.0 {
        return;
    }

    // Subtle horizontal reference grid lines
    let grid_col = p.divider.gamma_multiply(if p.dark { 0.55 } else { 0.7 });
    for frac in [0.33, 0.66] {
        let y = inner.bottom() - inner.height() * frac;
        painter.line_segment(
            [Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)],
            Stroke::new(1.0, grid_col),
        );
    }

    let gap = 4.0;
    let bar_w = ((inner.width() - gap * (EQ_BANDS as f32 - 1.0)) / EQ_BANDS as f32).max(3.0);

    for i in 0..EQ_BANDS {
        let x0 = inner.left() + i as f32 * (bar_w + gap);
        let t_band = i as f32 / (EQ_BANDS - 1) as f32;
        let bar_col = blend_color(world_accent, p.cyan, t_band * 0.65);

        let level = bands[i].clamp(0.0, 1.0);
        let min_h = 3.0;
        let h = (inner.height() * level).max(min_h);
        let bar_rect = Rect::from_min_max(
            Pos2::new(x0, inner.bottom() - h),
            Pos2::new(x0 + bar_w, inner.bottom()),
        );
        painter.rect_filled(bar_rect, 2.5, bar_col.gamma_multiply(if level > 0.01 { 0.92 } else { 0.32 }));

        // Peak-hold cap floating above each frequency bar
        let peak = peaks[i].clamp(0.0, 1.0);
        if peak > 0.03 {
            let py = (inner.bottom() - inner.height() * peak).clamp(inner.top(), inner.bottom() - 3.0);
            let cap_rect = Rect::from_min_max(
                Pos2::new(x0, py),
                Pos2::new(x0 + bar_w, (py + 2.5).min(inner.bottom())),
            );
            painter.rect_filled(cap_rect, 1.0, p.accent);
        }
    }
}

fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

// ===========================================================================
// Ambient Main Menu Background Music (The Fairy Council)
// ===========================================================================

/// Ordered candidate list of iconic Rayman 3 Fairy Council music cues `(hxc_stem, event_name_lower)`
/// used for the Main Menu background theme. Prefers `Play_MIt_Con_01IntroA_00` (`INTRO_17.HXC`,
/// Fairy Council — Entrance) and falls back gracefully to neighboring Fairy Council cues if missing.
const FAIRY_COUNCIL_BGM_CANDIDATES: &[(&str, &str)] = &[
    ("intro_17", "play_mit_con_01introa_00"),
    ("intro_15", "play_mit_con_01explooua"),
    ("intro_17", "play_mit_con_01exploinav1"),
    ("intro_20", "play_mit_con_01exploinb"),
];

/// Gentle ambient music trim relative to the player's Master × Music volume so
/// the Main Menu theme feels warm and inviting without overpowering.
const MENU_BGM_GAIN: f32 = 0.80;

/// Smooth cubic ease-in duration (seconds) whenever Main Menu BGM starts or resumes.
const MENU_BGM_FADE_IN_SECS: f32 = 1.4;

/// Non-blocking, seamlessly looping Fairy Council background music controller
/// for the Main Menu. Decodes `INTRO_15.HXC` once off the UI thread, caches the
/// stereo PCM in memory for instant resume after gameplay/cutscenes/Jukebox,
/// and releases the OS audio stream immediately whenever another audio source
/// takes over.
pub struct MenuBgm {
    loaded_dir: Option<PathBuf>,
    decode_rx: Option<Receiver<Result<Arc<DecodedTrack>, String>>>,
    cached_track: Option<Arc<DecodedTrack>>,
    load_failed: bool,
    player: JukeboxPlayer,
    fade: f32,
}

impl Default for MenuBgm {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MenuBgm {
    fn drop(&mut self) {
        self.player.stop_and_release();
    }
}

impl MenuBgm {
    pub fn new() -> Self {
        Self {
            loaded_dir: None,
            decode_rx: None,
            cached_track: None,
            load_failed: false,
            player: JukeboxPlayer::new(),
            fade: 0.0,
        }
    }

    /// Synchronizes Main Menu background music with live game/menu state, audio
    /// volume sliders, mute toggles, and window focus.
    pub fn sync(
        &mut self,
        should_play: bool,
        data_dir: Option<&Path>,
        audio: AudioSettings,
        bg_muted: bool,
        dt: f32,
    ) {
        // Poll any background Fairy Council track decode without blocking the UI thread.
        if let Some(rx) = &self.decode_rx {
            match rx.try_recv() {
                Ok(Ok(track)) => {
                    self.decode_rx = None;
                    self.cached_track = Some(track);
                }
                Ok(Err(e)) => {
                    log::debug!("menu bgm: Fairy Council theme unavailable ({e})");
                    self.decode_rx = None;
                    self.load_failed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.decode_rx = None;
                    self.load_failed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        // If the Rayman 3 data folder changed, discard any stale decoded cache.
        if let Some(dir) = data_dir {
            if self.loaded_dir.as_deref() != Some(dir) {
                self.player.stop_and_release();
                self.loaded_dir = Some(dir.to_path_buf());
                self.decode_rx = None;
                self.cached_track = None;
                self.load_failed = false;
                self.fade = 0.0;
            }
        }

        if !should_play {
            if self.player.has_track() {
                self.player.stop_and_release();
            }
            self.fade = 0.0;
            return;
        }

        // Lazily decode the Fairy Council theme once on a lightweight worker thread.
        if self.cached_track.is_none() && self.decode_rx.is_none() && !self.load_failed {
            if let Some(dir) = data_dir {
                let dir_owned = dir.to_path_buf();
                let (tx, rx) = mpsc::channel();
                self.decode_rx = Some(rx);
                if thread::Builder::new()
                    .name("r3-menu-bgm".into())
                    .spawn(move || {
                        let res = load_fairy_council_menu_track(&dir_owned);
                        let _ = tx.send(res);
                    })
                    .is_err()
                {
                    self.decode_rx = None;
                    self.load_failed = true;
                }
            }
        }

        // Start or smoothly modulate the looping Fairy Council stream.
        if let Some(track) = self.cached_track.clone() {
            if !self.player.has_track() && self.player.device_error().is_none() {
                self.fade = 0.0;
                self.player.set_volume(0.0);
                self.player.set_looping(true);
                self.player.play_track(track);
            }
            if self.player.has_track() {
                self.fade = (self.fade + dt.clamp(0.0, 0.1) / MENU_BGM_FADE_IN_SECS).min(1.0);
                let vol = menu_bgm_target_volume(audio, bg_muted, self.fade);
                self.player.set_volume(vol);
            }
        }
    }

    /// Immediately drops menu BGM volume to zero when muted in background.
    pub fn set_background_muted(&mut self, muted: bool) {
        if muted {
            self.player.set_volume(0.0);
        }
    }

    /// Releases the OS audio stream while preserving the decoded track cache for
    /// instant resume upon returning to the Main Menu.
    pub fn stop(&mut self) {
        self.player.stop_and_release();
        self.fade = 0.0;
    }

    /// Clears all cached audio data after the user switches Rayman 3 folders.
    pub fn data_changed(&mut self) {
        self.player.stop_and_release();
        self.loaded_dir = None;
        self.decode_rx = None;
        self.cached_track = None;
        self.load_failed = false;
        self.fade = 0.0;
    }
}

fn menu_bgm_target_volume(audio: AudioSettings, bg_muted: bool, fade: f32) -> f32 {
    if bg_muted {
        return 0.0;
    }
    let t = fade.clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);
    effective_jukebox_volume(audio) * MENU_BGM_GAIN * smooth
}

/// Loads and decodes the iconic Fairy Council exploration music directly from
/// the player's Rayman 3 `.HXC` sound bank (`INTRO_15.HXC` → `Play_MIt_Con_01ExploOuA`,
/// with graceful fallbacks to neighboring Fairy Council cues).
fn load_fairy_council_menu_track(data_dir: &Path) -> Result<Arc<DecodedTrack>, String> {
    let sound_dir = find_sound_dir_ci(data_dir)
        .ok_or_else(|| format!("World/Sound directory not found under {}", data_dir.display()))?;

    let mut hxc_by_stem: HashMap<String, Vec<PathBuf>> = HashMap::new();
    collect_hxc_dir(&sound_dir, &mut hxc_by_stem);
    if let Some(trans) = find_ci_subdir(&sound_dir, "trans") {
        collect_hxc_dir(&trans, &mut hxc_by_stem);
    }

    let archives = AudioArchives::open(data_dir).map_err(|e| format!("Audio archives unavailable: {e}"))?;

    // Lazy FIXE.HXC wave table fallback (only parsed if a Fairy Council bank references shared waves).
    let mut fixe_bank: Option<SoundBank> = None;

    for &(stem, want_event_lower) in FAIRY_COUNCIL_BGM_CANDIDATES {
        let Some(paths) = hxc_by_stem.get(stem) else {
            continue;
        };
        let mut bank = SoundBank::default();
        for p in paths {
            let _ = bank.merge_hxc_file(p);
        }
        let Some((&event_id, _)) = bank.events.iter().find(|(_, ev)| {
            ev.action == EventAction::Play && ev.name.eq_ignore_ascii_case(want_event_lower)
        }) else {
            continue;
        };

        let resolved = bank.resolve(event_id, LANG_EN, 1).or_else(|| {
            let fixe = fixe_bank.get_or_insert_with(|| {
                let mut b = SoundBank::default();
                if let Some(fps) = hxc_by_stem.get("fixe") {
                    for p in fps {
                        let _ = b.merge_hxc_file(p);
                    }
                }
                b
            });
            if fixe.waves.is_empty() {
                return None;
            }
            let mut merged = bank.clone();
            for (k, v) in &fixe.waves {
                merged.waves.entry(*k).or_insert_with(|| v.clone());
            }
            merged.resolve(event_id, LANG_EN, 1)
        });

        if let Some(res) = resolved {
            if let Ok(track) = decode_track_segments(&archives, &res.segments, res.loop_start_idx) {
                log::info!(
                    "menu bgm: loaded Fairy Council theme ({stem}::{want_event_lower}, {:.1}s, loop_start={})",
                    track.total_frames as f32 / track.sample_rate.max(1) as f32,
                    track.loop_start_frame
                );
                return Ok(track);
            }
        }
    }

    Err("No Fairy Council music bank found in installation".into())
}

// ===========================================================================
// Asset-Free Unit Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutscene_titles_and_prettification_all_languages() {
        let known_stems = [
            "intro", "menu10", "swamp51", "menu20", "kna60", "menu30", "mount4x", "fact22",
            "outro", "trailer", "ubi", "balloon", "brkplier", "bulb", "crzplier", "hammer",
            "Harry", "james", "satyr", "toilet",
        ];
        for stem in known_stems {
            for lang in Language::ALL {
                let title = cutscene_title(stem, lang);
                assert!(!title.trim().is_empty(), "empty title for {stem} in {lang:?}");
            }
        }
        // Verify genuine per-language localization on story cutscenes.
        assert_ne!(
            cutscene_title("outro", Language::English),
            cutscene_title("outro", Language::French)
        );
        assert_ne!(
            cutscene_title("menu10", Language::English),
            cutscene_title("menu10", Language::German)
        );

        // Verify fallback prettification for arbitrary/modded `.bik` filenames.
        assert_eq!(prettify_cutscene_stem("my_custom_boss_02"), "My Custom Boss 02");
        assert_eq!(prettify_cutscene_stem("bonusTeaser01"), "Bonus Teaser 01");
        assert_eq!(prettify_cutscene_stem("demo-reel"), "Demo Reel");
        assert_eq!(
            cutscene_title("secret_outtake_03", Language::English),
            "Secret Outtake 03"
        );
    }

    #[test]
    fn cutscene_sorting_preserves_canonical_story_order() {
        let make = |stem: &str| {
            let lower = stem.to_ascii_lowercase();
            let (category, world_env, sort_order) = classify_cutscene(&lower);
            CutsceneEntry {
                path: PathBuf::from(format!("{stem}.bik")),
                filename: format!("{stem}.bik"),
                stem_lower: lower,
                category,
                world_env,
                sort_order,
                file_size_bytes: 1024,
            }
        };

        let mut list = vec![
            make("custom_mod"),
            make("toilet"),
            make("outro"),
            make("balloon"),
            make("menu20"),
            make("intro"),
            make("ubi"),
            make("menu10"),
            make("fact22"),
            make("trailer"),
            make("swamp51"),
            make("kna60"),
            make("menu30"),
            make("mount4x"),
        ];
        sort_cutscenes(&mut list);

        let ordered: Vec<&str> = list.iter().map(|e| e.stem_lower.as_str()).collect();
        assert_eq!(
            ordered,
            vec![
                "intro",
                "menu10",
                "swamp51",
                "menu20",
                "kna60",
                "menu30",
                "mount4x",
                "fact22",
                "outro",
                "trailer",
                "ubi",
                "balloon",
                "toilet",
                "custom_mod",
            ]
        );
    }

    #[test]
    fn jukebox_track_filtering_rejects_short_sfx_and_jingles() {
        // Genuine soundtrack tracks (>= 8s) pass.
        assert!(is_jukebox_track_candidate("Play_MWt_For_01ExploA", false, 72.0));
        assert!(is_jukebox_track_candidate("Play_MGt_Sk10_01Funk", false, 53.4));
        assert!(is_jukebox_track_candidate("Play_Play_M_Credits", false, 37.3));
        assert!(is_jukebox_track_candidate("Play_M_DiskoTeuf", false, 8.0));

        // Short clips (< 8s), NaN, and negative durations are filtered out.
        assert!(!is_jukebox_track_candidate("Play_MWt_ShortStinger", false, 7.99));
        assert!(!is_jukebox_track_candidate("Play_MWt_Click", false, 0.5));
        assert!(!is_jukebox_track_candidate("Play_MWt_Bad", false, f32::NAN));

        // Non-music SFX, voices, and ambiance beds are excluded.
        assert!(!is_jukebox_track_candidate("Play_RSb_Helico01", false, 20.0));
        assert!(!is_jukebox_track_candidate("Play_VO_Glo01", false, 15.0));
        assert!(!is_jukebox_track_candidate("Play_ALt_ForestD01", false, 32.0));

        // Jingles, suit fanfares, and outros are excluded even when >= 8s.
        assert!(!is_jukebox_track_candidate("Play_MJ_Rm_01PowerUp", false, 12.0));
        assert!(!is_jukebox_track_candidate("Play_MJt_Plum_01Win", false, 12.0));
        assert!(!is_jukebox_track_candidate("Play_MGr_Sk10_01Save", false, 12.0));
        assert!(!is_jukebox_track_candidate("Play_MVt_Rm_01PowerGlove", false, 11.1));
        assert!(!is_jukebox_track_candidate("Play_MSt_Bg_01Speech_Ou2", false, 10.0));
        assert!(!is_jukebox_track_candidate("Play_MGt_Sk10_01Out", false, 10.0));
        assert!(!is_jukebox_track_candidate("Play_MWt_For_01ExploA", true, 72.0));
    }

    #[test]
    fn duration_formatting_mmss() {
        assert_eq!(format_duration_mmss(0.0), "00:00");
        assert_eq!(format_duration_mmss(-5.0), "00:00");
        assert_eq!(format_duration_mmss(f32::NAN), "00:00");
        assert_eq!(format_duration_mmss(f32::INFINITY), "00:00");
        assert_eq!(format_duration_mmss(8.0), "00:08");
        assert_eq!(format_duration_mmss(59.9), "00:59");
        assert_eq!(format_duration_mmss(60.0), "01:00");
        assert_eq!(format_duration_mmss(125.4), "02:05");
        assert_eq!(format_duration_mmss(3661.0), "61:01");
    }

    #[test]
    fn jukebox_title_prettification_handles_curated_and_fallback() {
        assert_eq!(prettify_jukebox_track_title("Play_Play_M_Credits"), "End Credits Theme");
        assert_eq!(
            prettify_jukebox_track_title("Play_MGt_Sk10_01Funk"),
            "Teensie Highway — Funk"
        );
        assert_eq!(
            prettify_jukebox_track_title("Play_MCt_CagouSmalAmb"),
            "Hoodlum Skirmish Ambush"
        );
        assert_eq!(
            prettify_jukebox_track_title("Play_MIt_CustomZone_02Boss"),
            "Custom Zone 02 Boss"
        );
    }

    #[test]
    fn jukebox_mixer_core_renders_loops_seeks_and_drives_live_eq() {
        let sr = 44_100u32;
        let frames = 4410usize; // 0.1s synthetic stereo 440 Hz tone
        let mut samples = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (2.0 * PI * 440.0 * i as f32 / sr as f32).sin() * 0.7;
            samples.push(s);
            samples.push(s);
        }
        let track = Arc::new(DecodedTrack {
            sample_rate: sr,
            samples,
            total_frames: frames,
            loop_start_frame: 441,
        });

        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(JukeboxShared::new(0.5, true));
        let mut core = JukeboxAudioCore::new(sr as f32, shared.clone(), rx);
        tx.send(JukeboxOp::LoadTrack(track)).unwrap();

        let mut buf = vec![0.0f32; 2048 * 2];
        core.render_into(&mut buf, 2);
        assert!(shared.playing.load(Ordering::Relaxed));
        assert!(buf.iter().any(|&v| v.abs() > 0.05), "rendered audio must be non-silent");

        // Live 16-band EQ must register strongest energy near 450 Hz (band 6) vs 10.5 kHz (band 15).
        let b6 = f32::from_bits(shared.eq_bands[6].load(Ordering::Relaxed));
        let b15 = f32::from_bits(shared.eq_bands[15].load(Ordering::Relaxed));
        assert!(b6.is_finite() && b15.is_finite());
        assert!(b6 > 0.05 && b6 > b15 * 2.0, "440 Hz band ({b6}) should dominate 10.5 kHz ({b15})");

        // Wrapping in loop mode jumps to loop_start_frame without finishing.
        for _ in 0..4 {
            core.render_into(&mut buf, 2);
        }
        assert!(shared.playing.load(Ordering::Relaxed));
        assert!(!shared.finished.load(Ordering::Relaxed));

        // Disabling loop lets the track finish cleanly.
        shared.looping.store(false, Ordering::Relaxed);
        for _ in 0..4 {
            core.render_into(&mut buf, 2);
        }
        assert!(!shared.playing.load(Ordering::Relaxed));
        assert!(shared.finished.load(Ordering::Relaxed));

        // Seeking and pausing update shared cursor & state.
        tx.send(JukeboxOp::SeekFrame(1000)).unwrap();
        tx.send(JukeboxOp::SetPlaying(false)).unwrap();
        core.render_into(&mut buf, 2);
        assert_eq!(shared.cursor_frame.load(Ordering::Relaxed), 1000);
        assert!(!shared.playing.load(Ordering::Relaxed));
    }

    #[test]
    fn jukebox_world_filter_strip_stays_strictly_bounded_inside_panel_width() {
        let dir = std::env::temp_dir().join(format!("rh-jukebox-bounds-{}", std::process::id()));
        let set = crate::fonts::FontSet::load(&dir);
        let ctx = egui::Context::default();
        crate::ui::theme::install_fonts(&ctx, &set);
        crate::ui::theme::apply_theme(&ctx, true);

        let mut gallery = ExtrasGallery::new();
        gallery.open(GalleryTab::Jukebox);
        gallery.jukebox_dir = Some(dir.clone());
        let world_envs: Vec<u8> = (1..=BONUS_WORLD_ENV).collect();
        let tracks: Vec<JukeboxTrack> = world_envs
            .iter()
            .map(|&env| JukeboxTrack {
                title: format!("World {env} Theme"),
                event_name: format!("Play_Test_{env}"),
                world_env: env,
                stage_id: "intro_10".to_owned(),
                duration_secs: 95.0,
                loop_start_idx: 0,
                segments: Vec::new(),
            })
            .collect();
        gallery.jukebox_catalog = Some(Ok(JukeboxCatalog { tracks, world_envs }));

        let panel_w = 780.0f32;
        let mut used_max_x = 0.0f32;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let bounds = Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(panel_w, 640.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
                gallery.show_jukebox(
                    ui,
                    &dir,
                    panel_w,
                    Language::German,
                    AudioSettings::default(),
                    false,
                    false,
                    false,
                    false,
                );
                used_max_x = ui.min_rect().max.x;
            });
        });
        out.textures_delta.clear();
        assert!(
            used_max_x <= 40.0 + panel_w + 2.0,
            "Jukebox content max_x={used_max_x:.1} overflowed panel right edge {:.1}",
            40.0 + panel_w
        );
    }

    #[test]
    fn menu_bgm_fade_curve_and_candidate_order() {
        assert_eq!(FAIRY_COUNCIL_BGM_CANDIDATES[0], ("intro_17", "play_mit_con_01introa_00"));
        let mut s = AudioSettings::default();
        s.master = 1.0;
        s.music = 0.5;
        s.muted = false;
        assert_eq!(menu_bgm_target_volume(s, false, 0.0), 0.0);
        let mid = menu_bgm_target_volume(s, false, 0.5);
        let full = menu_bgm_target_volume(s, false, 1.0);
        assert!((mid - full * 0.5).abs() < 1e-5, "smoothstep at 0.5 should be 50%");
        assert!((full - 0.40).abs() < 1e-5);
        assert_eq!(menu_bgm_target_volume(s, true, 1.0), 0.0, "background mute must silence menu BGM");
        s.muted = true;
        assert_eq!(menu_bgm_target_volume(s, false, 1.0), 0.0, "global mute must silence menu BGM");
    }

    #[test]
    fn fairy_council_menu_bgm_decodes_cleanly_when_installed() {
        let Some(data_dir) = r3_data::install::guess() else {
            return;
        };
        let track = load_fairy_council_menu_track(&data_dir)
            .expect("Fairy Council theme should resolve & decode from installed Rayman 3 data");
        let dur_secs = track.total_frames as f32 / track.sample_rate.max(1) as f32;
        assert!(dur_secs >= 30.0, "expected full Fairy Council track >= 30s, got {dur_secs:.1}s");
        assert!(track.loop_start_frame < track.total_frames);
        let peak = track.samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(peak > 0.05 && peak <= 1.0, "expected audible normalized PCM, got peak={peak}");
    }

    #[test]
    fn effective_volume_respects_mute_and_master_music() {
        let mut s = AudioSettings::default();
        s.master = 0.5;
        s.music = 0.6;
        s.muted = false;
        assert!((effective_jukebox_volume(s) - 0.30).abs() < 1e-5);
        s.muted = true;
        assert_eq!(effective_jukebox_volume(s), 0.0);
    }
}
