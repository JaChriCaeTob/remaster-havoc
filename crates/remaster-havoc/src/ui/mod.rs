//! Main menu and front-end screens drawn with egui.

mod changelog_ui;
mod extras_gallery;
mod levels;
pub mod loading;
mod menu_bg;
mod progress;
mod textures;
pub mod theme;

use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use egui::{Align2, Key, Pos2, Rect, Vec2};
use theme::*;

use crate::assets::Assets;
use crate::data::GameData;
use crate::fonts::{Role, Source};
use crate::gamepad::{ControllerKind, GamepadFrame};
use crate::i18n::{self, t};
use crate::save::{self, SaveBank, SLOT_COUNT};
use crate::settings::{
    BindAction, BindKey, DlssMode, FpsCap, GraphicsQuality, HudSafeZone, HudStyle, KeyBindings,
    Language, LightShadows, PromptStyle, Settings, ThemeMode,
};
use crate::updater::{self, UpdateState, Updater};
use crate::video::{self, FfmpegInstallState, FfmpegInstaller};

/// Things the menu asks the application to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Quit,
    /// Settings changed (already applied to the shared copy): apply and save.
    SettingsChanged,
    /// The game folder changed: reopen the data.
    ReloadData,
    /// Show a level in 3D (free camera, sandboxed — never modifies campaign saves).
    ViewLevel(String),
    /// Launch the BeamNG-style Developer Model Showcase Playground test map.
    OpenDevTestMap,
    /// Select a save slot (`0..SLOT_COUNT`).
    SelectSlot(usize),
    /// Start playing a new campaign in `slot` from `intro_10`.
    NewCampaign { slot: usize },
    /// Continue the campaign in `slot` from its saved checkpoint.
    ContinueCampaign { slot: usize },
    /// Load the most recent full-state quicksave (`F5`) directly from its exact spot.
    LoadQuicksave,
    /// Play or replay an unlocked campaign stage in `slot`.
    PlayCampaignStage { slot: usize, level: String, revisit: bool },
    /// Restore one of the rolling automatic stage-entry checkpoints for `slot`.
    RestoreCheckpoint { slot: usize, index: usize },
    /// Play a fullscreen `.bik` video from Extras → Cutscene Theater.
    PlayCutscene { path: PathBuf, title: String },
    /// Delete the save slot on disk.
    DeleteSlot(usize),
    /// Relaunch the freshly updated executable and exit this instance cleanly.
    RestartAfterUpdate(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Play,
    LevelSelect,
    Options,
    Extras,
    Achievements,
    Cutscenes,
    Jukebox,
    Dev,
    Levels,
    Textures,
    Fonts,
    Changelog,
    Quit,
}

const ENTRY_PAGES: [Page; 6] = [
    Page::Play,
    Page::LevelSelect,
    Page::Options,
    Page::Extras,
    Page::Dev,
    Page::Quit,
];

fn entry_label(page: Page, lang: Language) -> &'static str {
    match page {
        Page::Play => t(lang, "Play", "Jouer", "Jugar", "Gioca", "Spielen"),
        Page::LevelSelect => t(lang, "Level Select", "Niveaux", "Niveles", "Livelli", "Levelauswahl"),
        Page::Options => t(lang, "Options", "Options", "Opciones", "Opzioni", "Optionen"),
        Page::Extras => t(lang, "Extras", "Bonus", "Extras", "Extra", "Extras"),
        Page::Dev => "Dev",
        Page::Quit => t(lang, "Quit", "Quitter", "Salir", "Esci", "Beenden"),
        _ => "",
    }
}

enum MeshExportNote {
    Exporting(&'static str),
    Done {
        written: usize,
        levels: usize,
        kept: usize,
        failed: usize,
    },
    Failed(String),
}

impl MeshExportNote {
    fn format(&self, lang: Language) -> String {
        match self {
            Self::Exporting(target) => match lang {
                Language::English => format!("Exporting meshes for {target}…"),
                Language::French => format!("Exportation des maillages pour {target}…"),
                Language::Spanish => format!("Exportando mallas para {target}…"),
                Language::Italian => format!("Esportazione mesh per {target}…"),
                Language::German => format!("Exportiere Meshes für {target}…"),
            },
            Self::Done { written, levels, kept, failed } => {
                let mut msg = match lang {
                    Language::English => format!("Exported {written} mesh(es) across {levels} level(s)"),
                    Language::French => format!("{written} maillage(s) exporté(s) sur {levels} niveau(x)"),
                    Language::Spanish => format!("{written} malla(s) exportada(s) de {levels} nivel(es)"),
                    Language::Italian => format!("{written} mesh esportate da {levels} livello/i"),
                    Language::German => format!("{written} Mesh(es) aus {levels} Level(n) exportiert"),
                };
                if *kept > 0 {
                    msg += &match lang {
                        Language::English => format!(" ({kept} already exported, kept)"),
                        Language::French => format!(" ({kept} déjà exporté(s), conservé(s))"),
                        Language::Spanish => format!(" ({kept} ya exportada(s), conservada(s))"),
                        Language::Italian => format!(" ({kept} già esportate, mantenute)"),
                        Language::German => format!(" ({kept} bereits vorhanden, belassen)"),
                    };
                }
                if *failed > 0 {
                    msg += &match lang {
                        Language::English => format!(" · {failed} failed"),
                        Language::French => format!(" · {failed} échec(s)"),
                        Language::Spanish => format!(" · {failed} error(es)"),
                        Language::Italian => format!(" · {failed} errore/i"),
                        Language::German => format!(" · {failed} fehlgeschlagen"),
                    };
                }
                msg
            }
            Self::Failed(e) => match lang {
                Language::English => format!("Mesh export failed: {e}"),
                Language::French => format!("Échec de l'exportation : {e}"),
                Language::Spanish => format!("Error al exportar mallas: {e}"),
                Language::Italian => format!("Esportazione mesh fallita: {e}"),
                Language::German => format!("Mesh-Export fehlgeschlagen: {e}"),
            },
        }
    }
}

impl Page {
    /// Pages that take the whole screen below the header.
    fn is_full_screen(self) -> bool {
        matches!(self, Page::Levels | Page::Textures)
    }

    /// Which primary left-hand entry owns this page.
    fn owner_entry(self) -> Option<Page> {
        match self {
            Page::Play => Some(Page::Play),
            Page::LevelSelect => Some(Page::LevelSelect),
            Page::Options => Some(Page::Options),
            Page::Extras | Page::Levels | Page::Achievements | Page::Cutscenes | Page::Jukebox => Some(Page::Extras),
            Page::Dev | Page::Textures | Page::Fonts => Some(Page::Dev),
            Page::Changelog => None,
            Page::Quit => Some(Page::Quit),
            Page::Home => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowseTarget {
    GameFolder,
    ReworkFolder,
}

pub struct Menu {
    page: Page,
    hover: usize,
    dot_y: Option<f32>,
    options_tab: usize,
    /// When on `Page::Home`, whether controller/keyboard focus is on the right hero panel
    /// (`true`) rather than the left sidebar (`false`).
    home_right_focused: bool,
    /// Focused interactive control index inside the `Page::Home` right panel.
    home_focus: usize,
    home_item_count: usize,
    /// Focused interactive row index inside `Page::Play`.
    play_focus: usize,
    play_item_count: usize,
    /// Focused interactive row index inside the active `Page::Options` tab.
    options_focus: usize,
    options_item_count: usize,
    /// Focused card index inside `Page::Extras` (`0..2`).
    extras_focus: usize,
    /// Focused interactive row index inside `Page::Dev`.
    dev_focus: usize,
    dev_item_count: usize,
    /// Background `.obj` mesh export status in `Page::Dev`.
    mesh_export_rx: Option<Receiver<Result<crate::rework_mesh::MeshExportReport, String>>>,
    mesh_export_note: Option<MeshExportNote>,
    /// Cached count of active external `.obj` overrides in `<rework>/meshes/`.
    mesh_override_count: Option<usize>,
    /// Focused button index inside `Page::Quit` (`0` = Quit, `1` = Stay).
    quit_focus: usize,
    /// True once controller or keyboard navigation has moved focus (shows crisp focus rings).
    focus_visible: bool,
    folder_edit: String,
    rework_edit: String,
    browse_rx: Option<(BrowseTarget, Receiver<Option<PathBuf>>)>,
    browse_dialog_unavailable: bool,
    textures: Option<textures::TextureViewer>,
    levels: Option<levels::LevelBrowser>,
    /// Inline confirmation state before deleting a save slot.
    confirm_delete_slot: Option<usize>,
    /// Inline confirmation state before overwriting an occupied save slot with a new campaign.
    confirm_overwrite_slot: Option<usize>,
    /// Decoded official Rayman 3 world cover emblems (`menu/mnu_*.gf`, color + greyscale).
    world_covers: progress::WorldCoverCache,
    /// Horizontal 9-world Progress Hub (`Page::LevelSelect`).
    level_select: progress::LevelSelectHub,
    /// Dedicated Version History & Patch Notes viewer (`Page::Changelog`).
    changelog: changelog_ui::ChangelogView,
    /// Page to return to when leaving `Page::Changelog`.
    changelog_return_page: Page,
    /// Active keybind rebind listener inside Options → Controls.
    rebinding_action: Option<BindAction>,
    /// Cached FFmpeg availability for `.bik` video cutscenes (`Options → Data & Updates`).
    ffmpeg_available: Option<bool>,
    /// Background 1-click FFmpeg installer for Windows / macOS.
    ffmpeg_installer: FfmpegInstaller,
    /// Background GitHub version check & automatic updater.
    updater: Updater,
    /// Cached embedded Remaster Havoc graphic logo (`assets/logo.png`).
    brand_logo: Option<egui::TextureHandle>,
    /// Reusable full-bleed branded animated loading screen for lazy shader waits.
    loading_screen: loading::BrandedLoadingScreen,
    /// Extras Cutscene Theater & Soundtrack Jukebox gallery state.
    gallery: extras_gallery::ExtrasGallery,
    /// Ambient looping Fairy Council music player for the Main Menu.
    menu_bgm: extras_gallery::MenuBgm,
    /// Animated blurred atmospheric background behind the Main Menu.
    menu_bg: menu_bg::AnimatedMenuBackground,
    /// Transient feedback note after clicking Clear Shader Cache in Options.
    shader_cache_note: Option<(String, std::time::Instant)>,
    /// True while the window is unfocused and `audio.mute_in_background` is active.
    gallery_bg_muted: bool,
}

/// Decodes the embedded Remaster Havoc graphic logo (`assets/logo.png`) once into
/// an `egui` texture for crisp display in the Main Menu and in-game Pause Menu.
pub fn load_brand_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    const LOGO_PNG: &[u8] = include_bytes!("../../assets/logo.png");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(LOGO_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        _ => return None,
    };
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &rgba,
    );
    Some(ctx.load_texture("remaster_havoc_brand_logo", image, egui::TextureOptions::LINEAR))
}

impl Menu {
    pub fn new(settings: &Settings) -> Self {
        Self {
            page: Page::Home,
            hover: 0,
            dot_y: None,
            options_tab: 0,
            home_right_focused: false,
            home_focus: 0,
            home_item_count: 1,
            play_focus: 0,
            play_item_count: 1,
            options_focus: 0,
            options_item_count: 1,
            extras_focus: 0,
            dev_focus: 0,
            dev_item_count: 1,
            mesh_export_rx: None,
            mesh_export_note: None,
            mesh_override_count: None,
            quit_focus: 0,
            focus_visible: false,
            folder_edit: settings.game_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            rework_edit: settings.rework().root().display().to_string(),
            browse_rx: None,
            browse_dialog_unavailable: false,
            textures: None,
            levels: None,
            confirm_delete_slot: None,
            confirm_overwrite_slot: None,
            world_covers: progress::WorldCoverCache::default(),
            level_select: progress::LevelSelectHub::default(),
            changelog: changelog_ui::ChangelogView::default(),
            changelog_return_page: Page::Home,
            rebinding_action: None,
            ffmpeg_available: None,
            ffmpeg_installer: FfmpegInstaller::new(),
            updater: Updater::new(),
            brand_logo: None,
            loading_screen: loading::BrandedLoadingScreen::new(),
            gallery: extras_gallery::ExtrasGallery::new(),
            menu_bgm: extras_gallery::MenuBgm::new(),
            menu_bg: menu_bg::AnimatedMenuBackground::new(),
            shader_cache_note: None,
            gallery_bg_muted: false,
        }
    }

    /// Stops any active Soundtrack Jukebox or Main Menu background music cleanly
    /// (e.g. when launching gameplay, watching a cutscene, or quitting).
    pub fn stop_gallery_playback(&mut self) {
        self.gallery.stop_playback();
        self.menu_bgm.stop();
    }

    /// Mutes or restores menu / Jukebox playback while the window is unfocused in the background.
    pub fn set_gallery_background_muted(&mut self, muted: bool) {
        self.gallery_bg_muted = muted;
        if muted {
            self.gallery.set_volume(0.0);
        }
        self.menu_bgm.set_background_muted(muted);
    }

    /// Synchronizes the ambient Fairy Council Main Menu background music with live
    /// menu state, audio volume sliders, mute toggles, and Soundtrack Jukebox ownership.
    pub fn sync_menu_audio(
        &mut self,
        active_in_menu: bool,
        data: &Result<GameData, String>,
        audio: crate::settings::AudioSettings,
        bg_muted: bool,
        dt: f32,
    ) {
        let should_play = active_in_menu && !self.gallery.owns_audio();
        let data_dir = data.as_ref().ok().map(|d| d.dir.as_path());
        self.menu_bgm.sync(should_play, data_dir, audio, bg_muted, dt);
    }

    /// Triggers the non-blocking startup version check against GitHub Releases.
    pub fn start_startup_update_check(&mut self) {
        if crate::launcher::is_managed() {
            return;
        }
        self.updater.start_check(false);
    }

    /// Simulates an available newer release for UI inspection (`--dev-update-banner`).
    pub fn simulate_update_banner(&mut self, version: &str) {
        self.updater.simulate_available(version);
    }

    /// Records a relaunch error if spawning the newly updated binary fails.
    pub fn note_relaunch_failed(&mut self, message: String) {
        self.updater.banner_dismissed = false;
        self.updater.state = UpdateState::Failed {
            message,
            manual: true,
            retry_info: None,
        };
    }

    /// Opens a page by name (CLI option `--page`).
    pub fn open(&mut self, page: &str, data: &Result<GameData, String>, assets: &Arc<Assets>) {
        self.home_right_focused = false;
        self.home_focus = 0;
        self.play_focus = 0;
        self.options_focus = 0;
        self.extras_focus = 0;
        self.quit_focus = 0;
        self.page = match page {
            "play" => Page::Play,
            "level-select" | "level_select" | "levelselect" | "progress" | "chapters" => Page::LevelSelect,
            "changelog" | "versions" | "version" | "patchnotes" | "patch-notes" => {
                self.changelog.reset(false);
                self.changelog_return_page = Page::Home;
                Page::Changelog
            }
            "extras" => Page::Extras,
            "achievements" | "trophies" | "badges" => Page::Achievements,
            "cutscenes" | "theater" | "movies" => {
                self.gallery.open(extras_gallery::GalleryTab::Cutscenes);
                Page::Cutscenes
            }
            "jukebox" | "soundtrack" | "music" => {
                self.gallery.open(extras_gallery::GalleryTab::Jukebox);
                Page::Jukebox
            }
            "dev" | "playground" | "rework" | "models" => Page::Dev,
            "levels" => Page::Levels,
            "textures" => Page::Textures,
            "fonts" => Page::Fonts,
            "options" | "display" => {
                self.options_tab = 0;
                Page::Options
            }
            "graphics" | "video" => {
                self.options_tab = 1;
                Page::Options
            }
            "audio" | "sound" => {
                self.options_tab = 2;
                Page::Options
            }
            "controls" => {
                self.options_tab = 3;
                Page::Options
            }
            "data" | "folder" | "updates" => {
                self.options_tab = 4;
                Page::Options
            }
            _ => Page::Home,
        };
        match (self.page, data) {
            (Page::Textures, Ok(d)) => {
                self.textures.get_or_insert_with(|| textures::TextureViewer::new(d, assets.clone()));
            }
            (Page::Levels, Ok(d)) => {
                self.levels.get_or_insert_with(|| levels::LevelBrowser::new(d));
            }
            _ => {}
        }
    }

    /// Selects something on the open page (CLI option `--select`): a
    /// texture folder or texture, or a level.
    pub fn select(&mut self, what: &str) {
        match self.page {
            Page::Textures => {
                if let Some(t) = &mut self.textures {
                    t.select(what);
                }
            }
            Page::Levels => {
                if let Some(l) = &mut self.levels {
                    l.select(what);
                }
            }
            Page::LevelSelect => {
                let trimmed = what.trim().trim_start_matches("world-").trim_start_matches('w');
                if let Ok(env) = trimmed.parse::<u8>() {
                    if (1..=9).contains(&env) {
                        self.level_select.select_world(env);
                    }
                }
            }
            Page::Changelog => {
                self.changelog.select_version(what);
            }
            _ => {}
        }
    }

    /// The game data was (re)opened.
    pub fn data_changed(&mut self) {
        self.textures = None;
        self.levels = None;
        self.world_covers.clear();
        self.mesh_override_count = None;
        self.gallery.data_changed();
        self.menu_bgm.data_changed();
    }

    fn start_folder_browse(&mut self, target: BrowseTarget, title: &'static str, initial: Option<PathBuf>) {
        if self.browse_rx.is_some() {
            return;
        }
        self.browse_dialog_unavailable = false;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("folder-picker".into())
            .spawn(move || {
                let picked = pick_folder_native(title, initial.as_deref());
                let _ = tx.send(picked);
            })
            .ok();
        self.browse_rx = Some((target, rx));
    }

    fn poll_folder_browse(&mut self, settings: &mut Settings, actions: &mut Vec<Action>) {
        let Some((target, rx)) = &self.browse_rx else { return };
        let target = *target;
        match rx.try_recv() {
            Ok(Some(path)) => {
                self.browse_rx = None;
                self.browse_dialog_unavailable = false;
                match target {
                    BrowseTarget::GameFolder => {
                        self.folder_edit = path.display().to_string();
                        settings.game_dir = Some(path);
                        actions.push(Action::ReloadData);
                    }
                    BrowseTarget::ReworkFolder => {
                        self.rework_edit = path.display().to_string();
                        settings.rework_dir = (path != crate::rework::Rework::default_root()).then_some(path);
                        actions.push(Action::ReloadData);
                    }
                }
            }
            Ok(None) => {
                self.browse_rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.browse_rx = None;
                self.browse_dialog_unavailable = true;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// Draws our full-bleed branded animated loading screen when the player starts
    /// gameplay while background shader compilation is still finishing. Returns
    /// `true` if the player pressed Esc / Back to return to the interactive Main Menu.
    pub fn show_startup_loading(
        &mut self,
        ui: &mut egui::Ui,
        lang: Language,
        gpu_name: &str,
        snap: crate::render::InitProgressSnapshot,
        elapsed_secs: f32,
        pad: GamepadFrame,
    ) -> bool {
        let cancel = ui.input(|i| i.key_pressed(Key::Escape)) || pad.east_pressed;
        let short_gpu = if gpu_name.len() > 38 { &gpu_name[..38] } else { gpu_name };
        let headline = t(
            lang,
            "Preparing Graphics Engine…",
            "Préparation du moteur graphique…",
            "Preparando el motor gráfico…",
            "Preparazione del motore grafico…",
            "Grafik-Engine wird vorbereitet…",
        );
        let subtitle = if snap.cache_warm {
            match lang {
                Language::English => format!("Loading cached shaders for {short_gpu}…"),
                Language::French => format!("Chargement du cache de shaders pour {short_gpu}…"),
                Language::Spanish => format!("Cargando caché de shaders para {short_gpu}…"),
                Language::Italian => format!("Caricamento cache shader per {short_gpu}…"),
                Language::German => format!("Lade gespeicherten Shader-Cache für {short_gpu}…"),
            }
        } else {
            match lang {
                Language::English => format!("First-time shader compile ({short_gpu}) · future launches will be instant"),
                Language::French => format!("Première compilation ({short_gpu}) · les prochains lancements seront instantanés"),
                Language::Spanish => format!("Primera compilación ({short_gpu}) · los próximos inicios serán instantáneos"),
                Language::Italian => format!("Prima compilazione ({short_gpu}) · i prossimi avvii saranno istantanei"),
                Language::German => format!("Erstmalige Shader-Kompilierung ({short_gpu}) · nächste Starts sind sofort bereit"),
            }
        };
        self.loading_screen.draw(
            ui,
            &loading::LoadingScreenParams {
                lang,
                headline,
                stage_label: snap.stage.label(lang),
                subtitle: &subtitle,
                progress: Some(snap.fraction()),
                elapsed_secs,
                show_cancel_hint: true,
            },
        );
        cancel
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        assets: &Arc<Assets>,
        saves: &SaveBank,
        achievements: &crate::achievements::Achievements,
        dlss_available: bool,
        pad: GamepadFrame,
        controller_name: Option<&str>,
        bg_shader_progress: Option<crate::render::InitProgressSnapshot>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        self.poll_folder_browse(settings, &mut actions);
        if self.updater.poll(settings.updates.auto_update) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        }
        if let Some(exe) = self.updater.take_auto_relaunch() {
            actions.push(Action::RestartAfterUpdate(exe));
        }
        let (ff_busy, ff_installed) = self.ffmpeg_installer.poll();
        if ff_busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        if ff_installed {
            self.ffmpeg_available = Some(true);
        }
        if let Some(rx) = &self.mesh_export_rx {
            match rx.try_recv() {
                Ok(Ok(rep)) => {
                    self.mesh_export_rx = None;
                    self.mesh_export_note = Some(MeshExportNote::Done {
                        written: rep.written,
                        levels: rep.levels,
                        kept: rep.kept,
                        failed: rep.failed.len(),
                    });
                    self.mesh_override_count = None;
                }
                Ok(Err(e)) => {
                    self.mesh_export_rx = None;
                    self.mesh_export_note = Some(MeshExportNote::Failed(e));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.mesh_export_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }

        let lang = settings.language;
        let p = current();
        let screen = ui.max_rect();
        let painter = ui.painter().clone();

        // Animated softly-blurred Fairy Council atmospheric background + drifting bokeh motes
        let bg_time = ui.input(|i| i.time) as f32;
        self.menu_bg.paint(ui, screen, p, bg_time);

        if self.brand_logo.is_none() {
            self.brand_logo = load_brand_logo(ui.ctx());
        }

        let left = screen.min.x + (screen.width() * 0.06).max(36.0);
        let top = screen.min.y + (screen.height() * 0.055).max(24.0);
        let right_x = (screen.min.x + screen.width() * 0.27).max(left + 266.0);
        let full_screen_tool = self.page.is_full_screen();
        let (nav_top_y, content_top_y) = if let Some(logo) = &self.brand_logo {
            let sz = logo.resolution_vec2();
            let aspect = (sz.x / sz.y.max(1.0)).max(0.5);
            if full_screen_tool {
                let lh = 72.0f32;
                let lw = lh * aspect;
                let rect = Rect::from_min_size(Pos2::new(left - 4.0, top), Vec2::new(lw, lh));
                painter.image(
                    logo.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                painter.text(
                    Pos2::new(rect.max.x + 16.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    t(
                        lang,
                        "Rayman 3: Hoodlum Havoc · Remastered",
                        "Rayman 3: Hoodlum Havoc · Remasterisé",
                        "Rayman 3: Hoodlum Havoc · Remasterizado",
                        "Rayman 3: Hoodlum Havoc · Rimasterizzato",
                        "Rayman 3: Hoodlum Havoc · Remastered",
                    ),
                    semibold(16.0),
                    p.accent,
                );
                (rect.max.y + 24.0, rect.max.y + 18.0)
            } else {
                let lh = (screen.height() * 0.175).clamp(96.0, 176.0);
                let max_w = (right_x - left - 34.0).clamp(210.0, 290.0);
                let lw = (lh * aspect).min(max_w);
                let lh = lw / aspect;
                let rect = Rect::from_min_size(Pos2::new(left - 6.0, top), Vec2::new(lw, lh));
                painter.image(
                    logo.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                let logo_resp = ui
                    .interact(rect, ui.scope_id().with("brand_logo_home"), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if logo_resp.clicked() && self.page != Page::Home {
                    if matches!(self.page, Page::Cutscenes | Page::Jukebox) {
                        self.gallery.stop_playback();
                    }
                    self.page = Page::Home;
                    self.home_right_focused = false;
                }
                painter.text(
                    Pos2::new(left, rect.max.y + 8.0),
                    Align2::LEFT_TOP,
                    t(
                        lang,
                        "Rayman 3 · Remastered",
                        "Rayman 3 · Remasterisé",
                        "Rayman 3 · Remasterizado",
                        "Rayman 3 · Rimasterizzato",
                        "Rayman 3 · Remastered",
                    ),
                    semibold(15.5),
                    p.accent,
                );
                (rect.max.y + 46.0, top + 40.0)
            }
        } else {
            painter.text(Pos2::new(left - 2.0, top), Align2::LEFT_TOP, "Remaster Havoc", display(62.0), p.ink);
            painter.text(
                Pos2::new(left, top + 70.0),
                Align2::LEFT_TOP,
                t(
                    lang,
                    "Rayman 3: Hoodlum Havoc · Remastered",
                    "Rayman 3: Hoodlum Havoc · Remasterisé",
                    "Rayman 3: Hoodlum Havoc · Remasterizado",
                    "Rayman 3: Hoodlum Havoc · Rimasterizzato",
                    "Rayman 3: Hoodlum Havoc · Remastered",
                ),
                semibold(17.0),
                p.accent,
            );
            (top + 144.0, top + 112.0)
        };

        // Keyboard + controller navigation (suppress arrow/enter nav while typing in a TextEdit or rebinding)
        let typing = ui.ctx().egui_wants_keyboard_input() || self.rebinding_action.is_some();
        let (kb_up, kb_down, kb_left, kb_right, kb_enter, kb_esc, mouse_moved) = ui.input(|i| {
            (
                !typing && i.key_pressed(Key::ArrowUp),
                !typing && i.key_pressed(Key::ArrowDown),
                !typing && i.key_pressed(Key::ArrowLeft),
                !typing && i.key_pressed(Key::ArrowRight),
                !typing && i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
                i.pointer.delta().length_sq() > 9.0,
            )
        });
        let up = kb_up || (!self.rebinding_action.is_some() && pad.nav_up);
        let down = kb_down || (!self.rebinding_action.is_some() && pad.nav_down);
        let nav_left = kb_left || (!self.rebinding_action.is_some() && pad.nav_left);
        let nav_right = kb_right || (!self.rebinding_action.is_some() && pad.nav_right);
        let enter = kb_enter || (!self.rebinding_action.is_some() && pad.south_pressed);
        let esc = kb_esc || (!self.rebinding_action.is_some() && pad.east_pressed);
        if up || down || nav_left || nav_right || pad.l1_pressed || pad.r1_pressed || pad.south_pressed {
            self.focus_visible = true;
        } else if mouse_moved && !pad.active_this_frame {
            self.focus_visible = false;
        }
        if pad.connected {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
        }
        let mut back_consumed = false;
        if esc {
            if self.rebinding_action.is_some() {
                self.rebinding_action = None;
                back_consumed = true;
            } else if self.page == Page::Home && self.home_right_focused {
                self.home_right_focused = false;
                back_consumed = true;
            } else if self.page == Page::Play && (self.confirm_delete_slot.is_some() || self.confirm_overwrite_slot.is_some()) {
                self.confirm_delete_slot = None;
                self.confirm_overwrite_slot = None;
                back_consumed = true;
            } else if self.page == Page::LevelSelect && self.level_select.handle_back() {
                back_consumed = true;
            } else if self.page == Page::Changelog {
                self.page = self.changelog_return_page;
                self.home_right_focused = false;
                back_consumed = true;
            } else if self.page != Page::Home {
                if matches!(self.page, Page::Cutscenes | Page::Jukebox) {
                    self.gallery.stop_playback();
                }
                self.page = match self.page {
                    Page::Levels | Page::Achievements | Page::Cutscenes | Page::Jukebox => Page::Extras,
                    Page::Textures | Page::Fonts => Page::Dev,
                    _ => Page::Home,
                };
                self.home_right_focused = false;
                back_consumed = true;
            }
        }
        let nav_open = self.page != Page::Home && !self.page.is_full_screen();
        let mut clicked = None;
        let mut page_nav = PageNav {
            up: false,
            down: false,
            left: false,
            right: false,
            activate: false,
            show_focus: self.focus_visible || pad.connected,
        };
        if !back_consumed {
            if self.page == Page::Home && !self.home_right_focused {
                if down {
                    self.hover = (self.hover + 1) % ENTRY_PAGES.len();
                }
                if up {
                    self.hover = (self.hover + ENTRY_PAGES.len() - 1) % ENTRY_PAGES.len();
                }
                if nav_right {
                    self.home_right_focused = true;
                    self.home_focus = 0;
                    self.focus_visible = true;
                } else if enter {
                    clicked = Some(self.hover);
                }
            } else {
                page_nav.up = up;
                page_nav.down = down;
                page_nav.left = nav_left;
                page_nav.right = nav_right;
                page_nav.activate = enter;
            }
        }

        // Full-screen Extras tools (Level Explorer & Texture Studio)
        if self.page.is_full_screen() {
            let area = Rect::from_min_max(
                Pos2::new(left, content_top_y),
                Pos2::new(screen.max.x - 36.0, screen.max.y - 54.0),
            );
            match data {
                Ok(d) if self.page == Page::Textures => {
                    let viewer = self.textures.get_or_insert_with(|| textures::TextureViewer::new(d, assets.clone()));
                    viewer.set_assets(assets.clone());
                    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| viewer.show(ui, lang));
                }
                Ok(d) => {
                    let browser = self.levels.get_or_insert_with(|| levels::LevelBrowser::new(d));
                    if let Some(name) = ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| browser.show(ui, lang)).inner {
                        actions.push(Action::ViewLevel(name));
                    }
                }
                Err(e) => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                        ui.colored_label(p.berry, e);
                    });
                }
            }
            let back_dest = if self.page == Page::Textures { Page::Dev } else { Page::Extras };
            let back_label = if back_dest == Page::Dev {
                t(lang, "Back to Dev (Esc)", "Retour à Dev (Esc)", "Volver a Dev (Esc)", "Torna a Dev (Esc)", "Zurück zu Dev (Esc)")
            } else {
                t(lang, "Back to Extras (Esc)", "Retour Bonus (Esc)", "Volver a Extras (Esc)", "Torna a Extra (Esc)", "Zurück zu Extras (Esc)")
            };
            let back_rect = Rect::from_min_size(Pos2::new(left, screen.max.y - 44.0), Vec2::new(260.0, 30.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(back_rect), |ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(back_label).font(semibold(13.5)).color(p.ink))
                            .fill(p.surface)
                            .stroke(if p.dark { egui::Stroke::NONE } else { egui::Stroke::new(1.0, p.border) }),
                    )
                    .clicked()
                {
                    self.page = back_dest;
                }
            });
            return actions;
        }

        // Left navigation column
        let y0 = nav_top_y;
        let step = 56.0;
        let x = left + 32.0;
        let mut mouse_hover = None;
        for (i, &page) in ENTRY_PAGES.iter().enumerate() {
            let label = entry_label(page, lang);
            let pos = Pos2::new(x, y0 + i as f32 * step);
            let galley = painter.layout_no_wrap(label.to_owned(), display(36.0), p.ink);
            let rect = Rect::from_min_size(pos, galley.size() + Vec2::new(34.0, 0.0));
            let resp = ui.interact(rect, ui.scope_id().with(("entry", i)), egui::Sense::click());
            if resp.hovered() {
                mouse_hover = Some(i);
            }
            if resp.clicked() {
                clicked = Some(i);
            }
            let active = if nav_open {
                self.page.owner_entry() == Some(page)
            } else {
                !self.home_right_focused && i == self.hover
            };
            painter.text(
                pos,
                Align2::LEFT_TOP,
                label,
                display(36.0),
                if active { p.ink } else { p.ink_muted.gamma_multiply(if p.dark { 0.88 } else { 0.92 }) },
            );
        }
        if let (Some(i), false) = (mouse_hover, nav_open) {
            self.hover = i;
            if mouse_moved {
                self.home_right_focused = false;
            }
        }
        if let Some(i) = clicked {
            let page = ENTRY_PAGES[i];
            if matches!(self.page, Page::Cutscenes | Page::Jukebox) && !matches!(page, Page::Cutscenes | Page::Jukebox) {
                self.gallery.stop_playback();
            }
            self.hover = i;
            self.home_right_focused = false;
            self.options_focus = 0;
            self.play_focus = 0;
            self.extras_focus = 0;
            self.quit_focus = 0;
            if page == Page::LevelSelect && self.page != Page::LevelSelect {
                self.level_select.open_for_save(saves.active());
            }
            self.page = if self.page == page { Page::Home } else { page };
        }
        let dot_index = if nav_open {
            self.page
                .owner_entry()
                .and_then(|owner| ENTRY_PAGES.iter().position(|&p| p == owner))
                .unwrap_or(0)
        } else {
            self.hover
        };
        let target = y0 + dot_index as f32 * step + 21.0;
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let y = self.dot_y.get_or_insert(target);
        *y += (target - *y) * (1.0 - (-dt * 14.0).exp());
        if (*y - target).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        let now = ui.input(|i| i.time) as f32;
        let dot_alpha: f32 = if self.page == Page::Home && self.home_right_focused { 0.35 } else { 1.0 };
        glow_dot(&painter, Pos2::new(left + 11.0, *y), 7.5 * dot_alpha.max(0.75), (1.0 + 0.12 * (now * 2.4).sin()) * dot_alpha);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));

        // Lazily decode the 9 official world covers once when game data is ready.
        if let Ok(d) = data {
            self.world_covers.ensure_loaded(ui.ctx(), d, assets);
        }

        // Right content column: starts cleanly alongside the left logo rail, with generous safezone margins
        let right = Rect::from_min_max(
            Pos2::new(right_x, content_top_y),
            Pos2::new(screen.max.x - (screen.width() * 0.045).max(32.0), screen.max.y - 58.0),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| match self.page {
            Page::Home => self.home_page(ui, settings, data, saves, page_nav, &mut actions),
            Page::Play => self.play_page(ui, data, saves, pad, page_nav, lang, &mut actions),
            Page::LevelSelect => self.level_select_page(ui, data, saves, pad, page_nav, lang, &mut actions),
            Page::Extras => self.extras_page(ui, data, achievements, page_nav, lang),
            Page::Achievements => self.achievements_page(ui, achievements, lang),
            Page::Cutscenes | Page::Jukebox => {
                let panel_w = ui.max_rect().width().min(960.0);
                ui.set_max_width(panel_w);
                ui.add_space(4.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(panel_w, 30.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if ui
                            .button(t(
                                lang,
                                "Back to Extras (Esc)",
                                "Retour Bonus (Esc)",
                                "Volver a Extras (Esc)",
                                "Torna a Extra (Esc)",
                                "Zurück zu Extras (Esc)",
                            ))
                            .clicked()
                        {
                            self.gallery.stop_playback();
                            self.page = Page::Extras;
                        }
                    },
                );
                let mut eff_audio = settings.audio;
                if self.gallery_bg_muted {
                    eff_audio.muted = true;
                }
                if let Some(extras_gallery::GalleryAction::PlayCutscene { path, title }) =
                    self.gallery.show(ui, data, lang, eff_audio, pad)
                {
                    actions.push(Action::PlayCutscene { path, title });
                }
                if self.gallery.owns_audio() {
                    self.menu_bgm.stop();
                }
            }
            Page::Dev => self.dev_page(ui, settings, data, assets, page_nav, &mut actions),
            Page::Fonts => self.fonts_page(ui, assets, lang),
            Page::Changelog => {
                if self.changelog.show(ui, &mut self.updater, page_nav, lang, &mut actions) {
                    self.page = self.changelog_return_page;
                    self.home_right_focused = false;
                }
            }
            Page::Options => {
                if self.rebinding_action.is_none() {
                    if pad.l1_pressed {
                        self.options_tab = (self.options_tab + 4) % 5;
                        self.options_focus = 0;
                    }
                    if pad.r1_pressed {
                        self.options_tab = (self.options_tab + 1) % 5;
                        self.options_focus = 0;
                    }
                } else if let Some(captured) = ui.input(BindKey::capture_from_egui) {
                    if let Some(act) = self.rebinding_action.take() {
                        act.set(&mut settings.keybinds, captured);
                        actions.push(Action::SettingsChanged);
                    }
                }
                if let Some(a) = self.options(ui, settings, data, dlss_available, pad, page_nav, controller_name) {
                    actions.push(a);
                }
            }
            Page::Quit => {
                if page_nav.left || page_nav.right || page_nav.up || page_nav.down {
                    self.quit_focus = 1 - self.quit_focus;
                }
                let show_f = page_nav.show_focus;
                ui.add_space(76.0);
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Quit Remaster Havoc?",
                                "Quitter Remaster Havoc ?",
                                "¿Salir de Remaster Havoc?",
                                "Uscire da Remaster Havoc?",
                                "Remaster Havoc beenden?",
                            ))
                            .font(display(34.0))
                            .color(p.ink),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Your settings and campaign progress are saved automatically.",
                                "Vos paramètres et votre progression sont sauvegardés automatiquement.",
                                "Tus ajustes y el progreso de la campaña se guardan automáticamente.",
                                "Le impostazioni e i progressi della campagna vengono salvati automaticamente.",
                                "Deine Einstellungen und dein Kampagnenfortschritt werden automatisch gespeichert.",
                            ))
                            .font(body(15.0))
                            .color(p.ink_muted),
                        );
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            let f_quit = show_f && self.quit_focus == 0;
                            let f_stay = show_f && self.quit_focus == 1;
                            let q_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(t(
                                        lang,
                                        "Quit to Desktop",
                                        "Quitter vers le bureau",
                                        "Salir al escritorio",
                                        "Esci al desktop",
                                        "Beenden",
                                    ))
                                    .color(p.on_berry)
                                    .font(semibold(15.5)),
                                )
                                .fill(p.berry)
                                .stroke(if f_quit { egui::Stroke::new(2.5, p.ink) } else { egui::Stroke::NONE }),
                            );
                            if q_resp.hovered() {
                                self.quit_focus = 0;
                            }
                            if q_resp.clicked() || (page_nav.activate && self.quit_focus == 0) {
                                actions.push(Action::Quit);
                            }
                            let s_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(t(lang, "Stay", "Rester", "Quedarse", "Resta", "Bleiben"))
                                        .color(p.ink)
                                        .font(semibold(15.0)),
                                )
                                .fill(if f_stay { p.surface_hi } else { p.surface })
                                .stroke(if f_stay {
                                    egui::Stroke::new(2.5, p.accent)
                                } else if p.dark {
                                    egui::Stroke::NONE
                                } else {
                                    egui::Stroke::new(1.0, p.border)
                                }),
                            );
                            if s_resp.hovered() {
                                self.quit_focus = 1;
                            }
                            if s_resp.clicked() || (page_nav.activate && self.quit_focus == 1) {
                                self.page = Page::Home;
                            }
                        });
                    });
            }
            Page::Levels | Page::Textures => {}
        });

        // Re-read language in case Options → Display → Language changed it this frame.
        let lang = settings.language;

        // Clean footer: context-aware navigation hint on left, GitHub link + version + interactive update status on right
        let nav_hint = if pad.connected {
            let ps = pad.kind == ControllerKind::PlayStation;
            let nin = pad.kind == ControllerKind::Nintendo;
            let (confirm, back, bumpers) = if ps {
                (
                    t(lang, "Cross", "Croix", "Equis", "Croce", "Kreuz"),
                    t(lang, "Circle", "Rond", "Círculo", "Cerchio", "Kreis"),
                    "L1/R1",
                )
            } else if nin {
                ("B", "A", "L/R")
            } else {
                ("A", "B", "LB/RB")
            };
            let dpad = t(lang, "D-Pad", "Croix", "Cruceta", "D-Pad", "Steuerkreuz");
            match self.page {
                Page::Home if !self.home_right_focused => match lang {
                    Language::English => format!("{dpad} ↑↓ Menu · → Quick Actions · {confirm} Open"),
                    Language::French => format!("{dpad} ↑↓ Menu · → Actions rapides · {confirm} Ouvrir"),
                    Language::Spanish => format!("{dpad} ↑↓ Menú · → Acciones rápidas · {confirm} Abrir"),
                    Language::Italian => format!("{dpad} ↑↓ Menu · → Azioni rapide · {confirm} Apri"),
                    Language::German => format!("{dpad} ↑↓ Menü · → Schnellaktionen · {confirm} Öffnen"),
                },
                Page::Home => match lang {
                    Language::English => format!("{dpad} ↑↓ Select · {confirm} Confirm · ← / {back} Menu"),
                    Language::French => format!("{dpad} ↑↓ Choisir · {confirm} Valider · ← / {back} Menu"),
                    Language::Spanish => format!("{dpad} ↑↓ Elegir · {confirm} Confirmar · ← / {back} Menú"),
                    Language::Italian => format!("{dpad} ↑↓ Seleziona · {confirm} Conferma · ← / {back} Menu"),
                    Language::German => format!("{dpad} ↑↓ Wählen · {confirm} Bestätigen · ← / {back} Menü"),
                },
                Page::Options => match lang {
                    Language::English => format!("{bumpers} Tab · {dpad} ↑↓ Row · ←→ Adjust · {confirm} Toggle · {back} Back"),
                    Language::French => format!("{bumpers} Onglet · {dpad} ↑↓ Ligne · ←→ Régler · {confirm} Basculer · {back} Retour"),
                    Language::Spanish => format!("{bumpers} Pestaña · {dpad} ↑↓ Fila · ←→ Ajustar · {confirm} Cambiar · {back} Volver"),
                    Language::Italian => format!("{bumpers} Scheda · {dpad} ↑↓ Riga · ←→ Regola · {confirm} Attiva · {back} Indietro"),
                    Language::German => format!("{bumpers} Tab · {dpad} ↑↓ Zeile · ←→ Anpassen · {confirm} Umschalten · {back} Zurück"),
                },
                Page::Play => match lang {
                    Language::English => format!("{bumpers} Save Slot · {dpad} ↑↓ Select · {confirm} Launch · {back} Back"),
                    Language::French => format!("{bumpers} Partie · {dpad} ↑↓ Choisir · {confirm} Lancer · {back} Retour"),
                    Language::Spanish => format!("{bumpers} Ranura · {dpad} ↑↓ Elegir · {confirm} Iniciar · {back} Volver"),
                    Language::Italian => format!("{bumpers} Slot · {dpad} ↑↓ Seleziona · {confirm} Avvia · {back} Indietro"),
                    Language::German => format!("{bumpers} Platz · {dpad} ↑↓ Wählen · {confirm} Starten · {back} Zurück"),
                },
                Page::LevelSelect => {
                    if self.level_select.in_chapters {
                        match lang {
                            Language::English => format!("{bumpers} Slot · {dpad} ↑↓ Chapter · ←→ World · {confirm} Play · {back} Worlds"),
                            Language::French => format!("{bumpers} Partie · {dpad} ↑↓ Chapitre · ←→ Monde · {confirm} Jouer · {back} Mondes"),
                            Language::Spanish => format!("{bumpers} Ranura · {dpad} ↑↓ Capítulo · ←→ Mundo · {confirm} Jugar · {back} Mundos"),
                            Language::Italian => format!("{bumpers} Slot · {dpad} ↑↓ Capitolo · ←→ Mondo · {confirm} Gioca · {back} Mondi"),
                            Language::German => format!("{bumpers} Platz · {dpad} ↑↓ Kapitel · ←→ Welt · {confirm} Spielen · {back} Welten"),
                        }
                    } else {
                        match lang {
                            Language::English => format!("{bumpers} Slot · {dpad} ←→ Worlds · ↓ / {confirm} Chapters · {back} Back"),
                            Language::French => format!("{bumpers} Partie · {dpad} ←→ Mondes · ↓ / {confirm} Chapitres · {back} Retour"),
                            Language::Spanish => format!("{bumpers} Ranura · {dpad} ←→ Mundos · ↓ / {confirm} Capítulos · {back} Volver"),
                            Language::Italian => format!("{bumpers} Slot · {dpad} ←→ Mondi · ↓ / {confirm} Capitoli · {back} Indietro"),
                            Language::German => format!("{bumpers} Platz · {dpad} ←→ Welten · ↓ / {confirm} Kapitel · {back} Zurück"),
                        }
                    }
                }
                Page::Changelog => match lang {
                    Language::English => format!("{dpad} ↑↓ Select Version · {back} Back"),
                    Language::French => format!("{dpad} ↑↓ Choisir version · {back} Retour"),
                    Language::Spanish => format!("{dpad} ↑↓ Elegir versión · {back} Volver"),
                    Language::Italian => format!("{dpad} ↑↓ Seleziona versione · {back} Indietro"),
                    Language::German => format!("{dpad} ↑↓ Version wählen · {back} Zurück"),
                },
                _ => match lang {
                    Language::English => format!("{dpad} / Stick Navigate · {confirm} Select · {back} Back"),
                    Language::French => format!("{dpad} / Stick Naviguer · {confirm} Choisir · {back} Retour"),
                    Language::Spanish => format!("{dpad} / Stick Navegar · {confirm} Elegir · {back} Volver"),
                    Language::Italian => format!("{dpad} / Stick Naviga · {confirm} Seleziona · {back} Indietro"),
                    Language::German => format!("{dpad} / Stick Navigieren · {confirm} Wählen · {back} Zurück"),
                },
            }
        } else {
            match self.page {
                Page::Home => t(
                    lang,
                    "↑↓ Menu · → Right Panel · Enter Select · Esc Back",
                    "↑↓ Menu · → Panneau droit · Entrée Valider · Esc Retour",
                    "↑↓ Menú · → Panel derecho · Intro Elegir · Esc Volver",
                    "↑↓ Menu · → Pannello destro · Invio Seleziona · Esc Indietro",
                    "↑↓ Menü · → Rechtes Feld · Enter Wählen · Esc Zurück",
                )
                .to_owned(),
                Page::Options => t(
                    lang,
                    "↑↓ Row · ←→ Adjust · Enter Toggle · Esc Back",
                    "↑↓ Ligne · ←→ Régler · Entrée Basculer · Esc Retour",
                    "↑↓ Fila · ←→ Ajustar · Intro Cambiar · Esc Volver",
                    "↑↓ Riga · ←→ Regola · Invio Attiva · Esc Indietro",
                    "↑↓ Zeile · ←→ Anpassen · Enter Umschalten · Esc Zurück",
                )
                .to_owned(),
                Page::LevelSelect => t(
                    lang,
                    "←→ Scroll Worlds · Mouse Wheel Scroll · ↓ Chapters · Enter Play · Esc Back",
                    "←→ Mondes · Molette défiler · ↓ Chapitres · Entrée Jouer · Esc Retour",
                    "←→ Mundos · Rueda desplaz. · ↓ Capítulos · Intro Jugar · Esc Volver",
                    "←→ Mondi · Rotella scorri · ↓ Capitoli · Invio Gioca · Esc Indietro",
                    "←→ Welten · Mausrad scrollen · ↓ Kapitel · Enter Spielen · Esc Zurück",
                )
                .to_owned(),
                Page::Changelog => t(
                    lang,
                    "↑↓ Select Version · Scroll Notes · Esc Back",
                    "↑↓ Choisir version · Faire défiler · Esc Retour",
                    "↑↓ Elegir versión · Desplazar notas · Esc Volver",
                    "↑↓ Seleziona versione · Scorri note · Esc Indietro",
                    "↑↓ Version wählen · Hinweise scrollen · Esc Zurück",
                )
                .to_owned(),
                _ => t(
                    lang,
                    "↑↓ Navigate · Enter Select · Esc Back",
                    "↑↓ Naviguer · Entrée Valider · Esc Retour",
                    "↑↓ Navegar · Intro Elegir · Esc Volver",
                    "↑↓ Naviga · Invio Seleziona · Esc Indietro",
                    "↑↓ Navigieren · Enter Wählen · Esc Zurück",
                )
                .to_owned(),
            }
        };
        painter.text(
            Pos2::new(left, screen.max.y - 26.0),
            Align2::LEFT_CENTER,
            nav_hint,
            body(13.0),
            p.ink_muted.gamma_multiply(if p.dark { 0.68 } else { 0.88 }),
        );

        let right_edge = screen.max.x - 36.0;
        let footer_y = screen.max.y - 26.0;

        // Interactive version/update status indicator on far right of footer
        let (status_label, status_col, status_tip, status_clickable) = if crate::launcher::is_managed() {
            (
                t(
                    lang,
                    "Managed by RecompLauncher",
                    "Géré par RecompLauncher",
                    "Gestionado por RecompLauncher",
                    "Gestito da RecompLauncher",
                    "Verwaltet von RecompLauncher",
                )
                .to_owned(),
                p.emerald.gamma_multiply(0.9),
                t(
                    lang,
                    "RecompLauncher keeps Remaster Havoc up to date.",
                    "RecompLauncher maintient Remaster Havoc à jour.",
                    "RecompLauncher mantiene Remaster Havoc actualizado.",
                    "RecompLauncher mantiene Remaster Havoc aggiornato.",
                    "RecompLauncher hält Remaster Havoc aktuell.",
                )
                .to_owned(),
                false,
            )
        } else {
            match &self.updater.state {
                UpdateState::Checking { .. } => (
                    t(lang, "Checking updates…", "Vérification…", "Comprobando…", "Verifica…", "Suche Updates…").to_owned(),
                    p.ink_muted.gamma_multiply(0.88),
                    t(
                        lang,
                        "Checking GitHub for newer releases…",
                        "Recherche de nouvelles versions sur GitHub…",
                        "Buscando nuevas versiones en GitHub…",
                        "Verifica nuove versioni su GitHub…",
                        "Suche auf GitHub nach neuen Versionen…",
                    )
                    .to_owned(),
                    false,
                ),
                UpdateState::Available(info) => (
                    match lang {
                        Language::English => format!("Update {} available", info.tag_name),
                        Language::French => format!("MAJ {} disponible", info.tag_name),
                        Language::Spanish => format!("Act. {} disponible", info.tag_name),
                        Language::Italian => format!("Agg. {} disponibile", info.tag_name),
                        Language::German => format!("Update {} verfügbar", info.tag_name),
                    },
                    p.accent,
                    match lang {
                        Language::English => format!("Update {} available — click to view or install automatically", info.tag_name),
                        Language::French => format!("Mise à jour {} disponible — cliquez pour voir ou installer", info.tag_name),
                        Language::Spanish => format!("Actualización {} disponible — pulsa para ver o instalar", info.tag_name),
                        Language::Italian => format!("Aggiornamento {} disponibile — clicca per vedere o installare", info.tag_name),
                        Language::German => format!("Update {} verfügbar — klicken zum Ansehen oder Installieren", info.tag_name),
                    },
                    true,
                ),
                UpdateState::Downloading { downloaded, total, .. } => {
                    let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                    (
                        match lang {
                            Language::English => format!("Updating… {pct}%"),
                            Language::French => format!("Mise à jour… {pct} %"),
                            Language::Spanish => format!("Actualizando… {pct}%"),
                            Language::Italian => format!("Aggiornamento… {pct}%"),
                            Language::German => format!("Aktualisiere… {pct} %"),
                        },
                        p.accent,
                        t(
                            lang,
                            "Downloading update in background…",
                            "Téléchargement de la mise à jour en arrière-plan…",
                            "Descargando actualización en segundo plano…",
                            "Download aggiornamento in background…",
                            "Lade Update im Hintergrund herunter…",
                        )
                        .to_owned(),
                        true,
                    )
                }
                UpdateState::Installing { .. } => (
                    t(lang, "Installing update…", "Installation…", "Instalando…", "Installazione…", "Installiere…").to_owned(),
                    p.accent,
                    t(
                        lang,
                        "Verifying and installing updated binary…",
                        "Vérification et installation de la mise à jour…",
                        "Verificando e instalando la actualización…",
                        "Verifica e installazione dell'aggiornamento…",
                        "Prüfe und installiere die neue Version…",
                    )
                    .to_owned(),
                    false,
                ),
                UpdateState::ReadyToRestart { version, .. } => (
                    match lang {
                        Language::English => format!("Restart to apply v{version}"),
                        Language::French => format!("Redémarrer (v{version})"),
                        Language::Spanish => format!("Reiniciar para v{version}"),
                        Language::Italian => format!("Riavvia per v{version}"),
                        Language::German => format!("Neustart für v{version}"),
                    },
                    p.emerald,
                    match lang {
                        Language::English => format!("Remaster Havoc v{version} is installed — click to restart now"),
                        Language::French => format!("Remaster Havoc v{version} est installé — cliquez pour redémarrer"),
                        Language::Spanish => format!("Remaster Havoc v{version} está instalado — pulsa para reiniciar"),
                        Language::Italian => format!("Remaster Havoc v{version} è installato — clicca per riavviare"),
                        Language::German => format!("Remaster Havoc v{version} ist installiert — klicken zum Neustarten"),
                    },
                    true,
                ),
                UpdateState::UpToDate { latest, .. } => {
                    let tip = match (lang, latest) {
                        (Language::English, Some(tag)) => format!("Up to date (latest on GitHub: {tag}) · Click to check again"),
                        (Language::English, None) => "Up to date · Click to check GitHub for updates".to_owned(),
                        (Language::French, Some(tag)) => format!("À jour (dernière sur GitHub : {tag}) · Cliquer pour revérifier"),
                        (Language::French, None) => "À jour · Cliquer pour vérifier sur GitHub".to_owned(),
                        (Language::Spanish, Some(tag)) => format!("Al día (última en GitHub: {tag}) · Pulsa para comprobar"),
                        (Language::Spanish, None) => "Al día · Pulsa para buscar actualizaciones".to_owned(),
                        (Language::Italian, Some(tag)) => format!("Aggiornato (ultima su GitHub: {tag}) · Clicca per ricontrollare"),
                        (Language::Italian, None) => "Aggiornato · Clicca per cercare aggiornamenti".to_owned(),
                        (Language::German, Some(tag)) => format!("Aktuell (neueste auf GitHub: {tag}) · Klicken zum Prüfen"),
                        (Language::German, None) => "Aktuell · Klicken, um auf GitHub nach Updates zu suchen".to_owned(),
                    };
                    (
                        t(lang, "Up to date", "À jour", "Al día", "Aggiornato", "Aktuell").to_owned(),
                        p.emerald.gamma_multiply(0.9),
                        tip,
                        true,
                    )
                }
                UpdateState::Failed { message, .. } => (
                    t(lang, "Check updates", "Vérifier MAJ", "Buscar act.", "Cerca agg.", "Updates prüfen").to_owned(),
                    p.ink_muted.gamma_multiply(0.9),
                    format!(
                        "{message} · {}",
                        t(lang, "Click to retry", "Cliquer pour réessayer", "Pulsa para reintentar", "Clicca per riprovare", "Klicken zum Wiederholen")
                    ),
                    true,
                ),
                UpdateState::Idle => (
                    t(lang, "Check updates", "Vérifier MAJ", "Buscar act.", "Cerca agg.", "Updates prüfen").to_owned(),
                    p.ink_muted.gamma_multiply(0.9),
                    t(
                        lang,
                        "Click to check GitHub for a newer release",
                        "Cliquer pour rechercher une nouvelle version sur GitHub",
                        "Pulsa para buscar una nueva versión en GitHub",
                        "Clicca per cercare una nuova release su GitHub",
                        "Klicken, um auf GitHub nach neuen Versionen zu suchen",
                    )
                    .to_owned(),
                    true,
                ),
            }
        };
        let status_size = painter
            .layout_no_wrap(status_label.clone(), semibold(13.0), status_col)
            .size();
        let status_pos = Pos2::new(right_edge - status_size.x, footer_y - status_size.y * 0.5);
        let status_rect = Rect::from_min_size(status_pos, status_size).expand2(Vec2::new(5.0, 3.0));
        let status_resp = ui
            .interact(
                status_rect,
                ui.scope_id().with("footer_update_status"),
                if status_clickable { egui::Sense::click() } else { egui::Sense::hover() },
            )
            .on_hover_text(status_tip);
        let status_resp = if status_clickable {
            status_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            status_resp
        };
        let draw_col = if status_clickable && status_resp.hovered() { p.ink } else { status_col };
        let status_galley = painter.layout_no_wrap(status_label, semibold(13.0), draw_col);
        painter.galley(status_pos, status_galley, draw_col);
        if status_clickable && status_resp.hovered() {
            let uy = status_pos.y + status_size.y + 1.0;
            painter.line_segment(
                [Pos2::new(status_pos.x, uy), Pos2::new(status_pos.x + status_size.x, uy)],
                egui::Stroke::new(1.0, draw_col.gamma_multiply(0.85)),
            );
        }
        if status_resp.clicked() {
            match &self.updater.state {
                UpdateState::Available(_) | UpdateState::Downloading { .. } => {
                    self.updater.banner_dismissed = false;
                    self.page = Page::Home;
                }
                UpdateState::ReadyToRestart { exe_path, .. } => {
                    actions.push(Action::RestartAfterUpdate(exe_path.clone()));
                }
                UpdateState::Idle | UpdateState::UpToDate { .. } | UpdateState::Failed { .. } => {
                    self.updater.start_check(true);
                }
                UpdateState::Checking { .. } | UpdateState::Installing { .. } => {}
            }
        }

        let sep_r = "  ·  ";
        let sep_r_galley = painter.layout_no_wrap(sep_r.to_owned(), body(13.0), p.ink_muted.gamma_multiply(0.65));
        let sep_r_pos = Pos2::new(status_pos.x - sep_r_galley.size().x, footer_y - sep_r_galley.size().y * 0.5);
        painter.galley(sep_r_pos, sep_r_galley, p.ink_muted.gamma_multiply(0.65));

        let ver_label = concat!("Remaster Havoc v", env!("CARGO_PKG_VERSION"));
        let ver_size = painter.layout_no_wrap(ver_label.to_owned(), semibold(13.0), p.ink).size();
        let ver_pos = Pos2::new(sep_r_pos.x - ver_size.x, footer_y - ver_size.y * 0.5);
        let ver_rect = Rect::from_min_size(ver_pos, ver_size).expand2(Vec2::new(4.0, 3.0));
        let ver_resp = ui
            .interact(ver_rect, ui.scope_id().with("footer_version_changelog"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t(
                lang,
                "Open Version History & Patch Notes",
                "Ouvrir l'historique des versions",
                "Abrir historial de versiones",
                "Apri cronologia versioni",
                "Versionsverlauf & Patchnotes öffnen",
            ));
        let ver_col = if ver_resp.hovered() || self.page == Page::Changelog {
            p.accent
        } else {
            p.ink_muted.gamma_multiply(0.9)
        };
        let ver_galley = painter.layout_no_wrap(ver_label.to_owned(), semibold(13.0), ver_col);
        painter.galley(ver_pos, ver_galley, ver_col);
        if ver_resp.hovered() {
            let uy = ver_pos.y + ver_size.y + 1.0;
            painter.line_segment(
                [Pos2::new(ver_pos.x, uy), Pos2::new(ver_pos.x + ver_size.x, uy)],
                egui::Stroke::new(1.0, p.accent.gamma_multiply(0.85)),
            );
        }
        if ver_resp.clicked() {
            if self.page != Page::Changelog {
                self.changelog_return_page = self.page;
                self.changelog.reset(false);
                self.page = Page::Changelog;
            }
        }

        let sep_l_galley = painter.layout_no_wrap(sep_r.to_owned(), body(13.0), p.ink_muted.gamma_multiply(0.65));
        let version_pos = Pos2::new(ver_pos.x - sep_l_galley.size().x, footer_y - sep_l_galley.size().y * 0.5);
        painter.galley(version_pos, sep_l_galley, p.ink_muted.gamma_multiply(0.65));

        const REPO_LABEL: &str = "github.com/JaChriCaeTob/remaster-havoc";
        const REPO_URL: &str = "https://github.com/JaChriCaeTob/remaster-havoc";
        let link_size = painter
            .layout_no_wrap(REPO_LABEL.to_owned(), semibold(13.0), p.ink)
            .size();
        let link_pos = Pos2::new(version_pos.x - link_size.x, footer_y - link_size.y * 0.5);
        let link_rect = Rect::from_min_size(link_pos, link_size).expand2(Vec2::new(4.0, 3.0));
        let link_resp = ui
            .interact(link_rect, ui.scope_id().with("github_credit"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(REPO_URL);
        let link_col = if link_resp.hovered() {
            p.accent
        } else {
            p.ink_muted.gamma_multiply(0.9)
        };
        let link_galley = painter.layout_no_wrap(REPO_LABEL.to_owned(), semibold(13.0), link_col);
        painter.galley(link_pos, link_galley, link_col);
        if link_resp.hovered() {
            let uy = link_pos.y + link_size.y + 1.0;
            painter.line_segment(
                [Pos2::new(link_pos.x, uy), Pos2::new(link_pos.x + link_size.x, uy)],
                egui::Stroke::new(1.0, p.accent.gamma_multiply(0.85)),
            );
        }
        if link_resp.clicked() {
            open_external_url(REPO_URL);
        }

        // Subtle, non-blocking background shader compilation pill while Main Menu is immediately usable.
        if let Some(snap) = bg_shader_progress {
            let pct = (snap.fraction() * 100.0).round() as u32;
            let pill_label = match lang {
                Language::English => format!("Preparing shaders · {pct}%"),
                Language::French => format!("Préparation shaders · {pct} %"),
                Language::Spanish => format!("Preparando shaders · {pct}%"),
                Language::Italian => format!("Preparazione shader · {pct}%"),
                Language::German => format!("Shader vorbereiten · {pct} %"),
            };
            let g = painter.layout_no_wrap(pill_label, semibold(11.5), p.ink_muted);
            let bar_w = 56.0f32;
            let pill_w = g.size().x + bar_w + 30.0;
            let pill_h = 24.0f32;
            let pill = Rect::from_min_size(
                Pos2::new(screen.max.x - 36.0 - pill_w, screen.max.y - 54.0 - pill_h),
                Vec2::new(pill_w, pill_h),
            );
            painter.rect_filled(pill, 12.0, p.card_fill().gamma_multiply(0.92));
            painter.rect_stroke(pill, 12.0, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
            painter.galley(
                Pos2::new(pill.min.x + 11.0, pill.center().y - g.size().y * 0.5),
                g,
                p.ink_muted,
            );
            let bar = Rect::from_min_size(
                Pos2::new(pill.max.x - 10.0 - bar_w, pill.center().y - 2.5),
                Vec2::new(bar_w, 5.0),
            );
            painter.rect_filled(bar, 2.5, p.recessed);
            let fill_w = (bar.width() * snap.fraction().max(0.05)).min(bar.width());
            painter.rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(fill_w, bar.height())),
                2.5,
                p.accent,
            );
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        actions
    }

    fn update_banner(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        panel_w: f32,
        nav: &mut RowNav,
        actions: &mut Vec<Action>,
    ) {
        if crate::launcher::is_managed() {
            return;
        }
        let lang = settings.language;
        let p = current();
        let mut start_download: Option<updater::UpdateInfo> = None;
        let mut cancel_download = false;
        let mut retry_check = false;
        let mut dismiss = false;
        let mut open_url: Option<String> = None;
        let mut restart_path: Option<PathBuf> = None;
        let mut auto_before = settings.updates.auto_update;

        match &self.updater.state {
            UpdateState::Available(info) if !self.updater.banner_dismissed => {
                let warn_amber = p.amber;
                egui::Frame::NONE
                    .fill(if p.dark { p.warn_bg.gamma_multiply(0.96) } else { p.warn_bg })
                    .stroke(egui::Stroke::new(1.5, warn_amber.gamma_multiply(0.85)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        ui.horizontal(|ui| {
                            status_pill(
                                ui,
                                t(
                                    lang,
                                    "Outdated Version Warning",
                                    "Version obsolète",
                                    "Versión desactualizada",
                                    "Versione obsoleta",
                                    "Veraltete Version",
                                ),
                                warn_amber,
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!("v{} → {}", updater::CURRENT_VERSION, info.tag_name))
                                        .font(semibold(13.5))
                                        .color(p.accent),
                                );
                            });
                        });
                        ui.add_space(7.0);
                        let avail_head = match lang {
                            Language::English => format!("Remaster Havoc {} is available", info.tag_name),
                            Language::French => format!("Remaster Havoc {} est disponible", info.tag_name),
                            Language::Spanish => format!("Remaster Havoc {} está disponible", info.tag_name),
                            Language::Italian => format!("Remaster Havoc {} è disponibile", info.tag_name),
                            Language::German => format!("Remaster Havoc {} ist verfügbar", info.tag_name),
                        };
                        ui.label(egui::RichText::new(avail_head).font(semibold(18.0)).color(p.ink));
                        let desc = if !info.summary.is_empty() {
                            info.summary.clone()
                        } else {
                            t(
                                lang,
                                "A newer release is available on GitHub. Your saves, settings, and Rayman 3 files are preserved.",
                                "Une nouvelle version est disponible sur GitHub. Vos sauvegardes, paramètres et fichiers Rayman 3 sont conservés.",
                                "Hay una nueva versión disponible en GitHub. Tus partidas, ajustes y archivos de Rayman 3 se conservan.",
                                "È disponibile una nuova release su GitHub. Salvataggi, impostazioni e file di Rayman 3 restano intatti.",
                                "Eine neuere Version ist auf GitHub verfügbar. Spielstände, Einstellungen und Rayman-3-Dateien bleiben erhalten.",
                            )
                            .to_owned()
                        };
                        ui.label(egui::RichText::new(desc).font(body(13.5)).color(p.ink_muted));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let f_upd = nav.slot();
                            if let Some(asset) = &info.asset {
                                let base = t(
                                    lang,
                                    "Update & Restart",
                                    "Mettre à jour & redémarrer",
                                    "Actualizar y reiniciar",
                                    "Aggiorna e riavvia",
                                    "Updaten & Neustarten",
                                );
                                let label = if asset.size > 0 {
                                    format!("{base} ({})", updater::format_bytes(asset.size))
                                } else {
                                    base.to_owned()
                                };
                                let resp = primary_button(ui, &label);
                                if f_upd.apply_ring(ui, &resp) || resp.clicked() {
                                    start_download = Some(info.clone());
                                }
                            } else {
                                let resp = primary_button(
                                    ui,
                                    t(lang, "Check Again", "Revérifier", "Comprobar de nuevo", "Ricontrolla", "Erneut prüfen"),
                                );
                                if f_upd.apply_ring(ui, &resp) || resp.clicked() {
                                    retry_check = true;
                                }
                            }
                            let f_rn = nav.slot();
                            let rn_resp = ui.button(t(
                                lang,
                                "Patch Notes",
                                "Notes de version",
                                "Notas del parche",
                                "Note di rilascio",
                                "Patchnotes",
                            ));
                            if f_rn.apply_ring(ui, &rn_resp) || rn_resp.clicked() {
                                self.changelog_return_page = self.page;
                                self.changelog.reset(true);
                                self.page = Page::Changelog;
                            }
                            let f_dis = nav.slot();
                            let dis_resp = ui.button(t(lang, "Dismiss", "Ignorer", "Ocultar", "Chiudi", "Ausblenden"));
                            if f_dis.apply_ring(ui, &dis_resp) || dis_resp.clicked() {
                                dismiss = true;
                            }
                        });
                        if info.asset.is_none() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Release package for this platform is still building — click Check Again in a moment.",
                                    "Le paquet pour cette plateforme est encore en cours de compilation — réessayez dans un instant.",
                                    "El paquete para esta plataforma aún se está compilando — vuelve a comprobar en un momento.",
                                    "Il pacchetto per questa piattaforma è ancora in compilazione — ricontrolla tra poco.",
                                    "Das Paket für diese Plattform wird noch erstellt — bitte gleich erneut prüfen.",
                                ))
                                .font(body(12.5))
                                .color(p.ink_muted.gamma_multiply(0.88)),
                            );
                        }
                        ui.add_space(8.0);
                        let f_auto = nav.slot();
                        if f_auto.activate {
                            auto_before = !auto_before;
                        }
                        let auto_row = ui.horizontal(|ui| {
                            toggle(ui, &mut auto_before);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Update automatically on startup for future releases",
                                    "Mettre à jour automatiquement au démarrage",
                                    "Actualizar automáticamente al iniciar en futuras versiones",
                                    "Aggiorna automaticamente all'avvio per le prossime release",
                                    "Zukünftige Versionen beim Start automatisch aktualisieren",
                                ))
                                .font(body(13.0))
                                .color(if f_auto.highlight { p.accent } else { p.ink_muted }),
                            );
                        });
                        if f_auto.highlight {
                            paint_focus_ring(ui, auto_row.response.rect.expand2(Vec2::new(4.0, 2.0)), 6.0);
                        }
                        if f_auto.should_scroll {
                            ui.scroll_to_rect(auto_row.response.rect.expand(14.0), None);
                        }
                    });
                ui.add_space(12.0);
            }
            UpdateState::Downloading { info, downloaded, total } => {
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.5, p.accent.gamma_multiply(0.75)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        let frac = if *total > 0 { (*downloaded as f32 / *total as f32).clamp(0.0, 1.0) } else { 0.0 };
                        let pct = (frac * 100.0).round() as u32;
                        ui.horizontal(|ui| {
                            let dl_head = match lang {
                                Language::English => format!("Downloading Remaster Havoc {}…", info.tag_name),
                                Language::French => format!("Téléchargement de Remaster Havoc {}…", info.tag_name),
                                Language::Spanish => format!("Descargando Remaster Havoc {}…", info.tag_name),
                                Language::Italian => format!("Download di Remaster Havoc {}…", info.tag_name),
                                Language::German => format!("Lade Remaster Havoc {} herunter…", info.tag_name),
                            };
                            ui.label(egui::RichText::new(dl_head).font(semibold(16.5)).color(p.ink));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let prog = if *total > 0 {
                                    format!("{} / {} ({pct}%)", updater::format_bytes(*downloaded), updater::format_bytes(*total))
                                } else {
                                    updater::format_bytes(*downloaded)
                                };
                                ui.label(egui::RichText::new(prog).font(semibold(13.5)).color(p.accent));
                            });
                        });
                        ui.add_space(8.0);
                        let bar_w = ui.available_width();
                        let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar_rect, 4.0, p.recessed);
                        let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac.max(0.02), bar_rect.height()));
                        ui.painter().rect_filled(fill, 4.0, p.accent);
                        ui.add_space(10.0);
                        let f_can = nav.slot();
                        let c_resp = ui.button(t(lang, "Cancel", "Annuler", "Cancelar", "Annulla", "Abbrechen"));
                        if f_can.apply_ring(ui, &c_resp) || c_resp.clicked() {
                            cancel_download = true;
                        }
                    });
                ui.add_space(12.0);
            }
            UpdateState::Installing { info } => {
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.5, p.accent.gamma_multiply(0.75)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        let inst_head = match lang {
                            Language::English => format!("Installing Remaster Havoc {}…", info.tag_name),
                            Language::French => format!("Installation de Remaster Havoc {}…", info.tag_name),
                            Language::Spanish => format!("Instalando Remaster Havoc {}…", info.tag_name),
                            Language::Italian => format!("Installazione di Remaster Havoc {}…", info.tag_name),
                            Language::German => format!("Installiere Remaster Havoc {}…", info.tag_name),
                        };
                        ui.label(egui::RichText::new(inst_head).font(semibold(16.5)).color(p.ink));
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Verifying archive integrity and replacing executable…",
                                "Vérification de l'archive et remplacement de l'exécutable…",
                                "Verificando integridad del archivo y reemplazando el ejecutable…",
                                "Verifica integrità dell'archivio e sostituzione dell'eseguibile…",
                                "Prüfe Archivintegrität und ersetze die ausführbare Datei…",
                            ))
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                    });
                ui.add_space(12.0);
            }
            UpdateState::ReadyToRestart { version, exe_path } if !self.updater.banner_dismissed => {
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.5, p.emerald.gamma_multiply(0.85)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        let pill_s = match lang {
                            Language::English => format!("Updated to v{version}"),
                            Language::French => format!("Mis à jour vers v{version}"),
                            Language::Spanish => format!("Actualizado a v{version}"),
                            Language::Italian => format!("Aggiornato a v{version}"),
                            Language::German => format!("Auf v{version} aktualisiert"),
                        };
                        status_pill(ui, &pill_s, p.emerald);
                        ui.add_space(6.0);
                        let ready_msg = match lang {
                            Language::English => format!("Remaster Havoc v{version} is installed and ready. Restart now to launch the updated version."),
                            Language::French => format!("Remaster Havoc v{version} est installé. Redémarrez maintenant pour lancer la nouvelle version."),
                            Language::Spanish => format!("Remaster Havoc v{version} está instalado. Reinicia ahora para iniciar la versión actualizada."),
                            Language::Italian => format!("Remaster Havoc v{version} è installato. Riavvia ora per avviare la versione aggiornata."),
                            Language::German => format!("Remaster Havoc v{version} ist installiert. Starte jetzt neu, um die neue Version zu laden."),
                        };
                        ui.label(egui::RichText::new(ready_msg).font(body(14.0)).color(p.ink));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let f_res = nav.slot();
                            let r_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(t(
                                        lang,
                                        "Restart Now",
                                        "Redémarrer",
                                        "Reiniciar ahora",
                                        "Riavvia ora",
                                        "Jetzt neu starten",
                                    ))
                                    .color(p.on_emerald)
                                    .font(semibold(15.5)),
                                )
                                .fill(p.emerald)
                                .stroke(egui::Stroke::NONE),
                            );
                            if f_res.apply_ring(ui, &r_resp) || r_resp.clicked() {
                                restart_path = Some(exe_path.clone());
                            }
                            let f_lat = nav.slot();
                            let l_resp = ui.button(t(lang, "Later", "Plus tard", "Más tarde", "Più tardi", "Später"));
                            if f_lat.apply_ring(ui, &l_resp) || l_resp.clicked() {
                                dismiss = true;
                            }
                        });
                    });
                ui.add_space(12.0);
            }
            UpdateState::Failed { message, manual: true, retry_info } if !self.updater.banner_dismissed => {
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.2, p.berry.gamma_multiply(0.75)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Update Check / Install Issue",
                                "Problème de mise à jour",
                                "Error al actualizar",
                                "Problema aggiornamento",
                                "Update-Fehler",
                            ))
                            .font(semibold(16.0))
                            .color(p.berry),
                        );
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(message).font(body(13.5)).color(p.ink_muted));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let f_ret = nav.slot();
                            let r_resp = ui.button(t(lang, "Retry", "Réessayer", "Reintentar", "Riprova", "Wiederholen"));
                            if f_ret.apply_ring(ui, &r_resp) || r_resp.clicked() {
                                if let Some(info) = retry_info {
                                    start_download = Some(info.clone());
                                } else {
                                    retry_check = true;
                                }
                            }
                            let f_gh = nav.slot();
                            let gh_resp = ui.button(t(
                                lang,
                                "Open GitHub Releases",
                                "Ouvrir GitHub Releases",
                                "Abrir versiones GitHub",
                                "Apri Release GitHub",
                                "GitHub-Releases öffnen",
                            ));
                            if f_gh.apply_ring(ui, &gh_resp) || gh_resp.clicked() {
                                let url = retry_info
                                    .as_ref()
                                    .map(|i| i.html_url.clone())
                                    .unwrap_or_else(|| updater::RELEASES_PAGE_URL.to_owned());
                                open_url = Some(url);
                            }
                            let f_dis = nav.slot();
                            let d_resp = ui.button(t(lang, "Dismiss", "Ignorer", "Ocultar", "Chiudi", "Ausblenden"));
                            if f_dis.apply_ring(ui, &d_resp) || d_resp.clicked() {
                                dismiss = true;
                            }
                        });
                    });
                ui.add_space(12.0);
            }
            UpdateState::Checking { manual: true } => {
                status_pill(
                    ui,
                    t(
                        lang,
                        "Checking GitHub for updates…",
                        "Recherche de mises à jour sur GitHub…",
                        "Buscando actualizaciones en GitHub…",
                        "Ricerca aggiornamenti su GitHub…",
                        "Suche auf GitHub nach Updates…",
                    ),
                    p.accent,
                );
                ui.add_space(10.0);
            }
            UpdateState::UpToDate { latest, manual: true } if !self.updater.banner_dismissed => {
                let text = match (lang, latest) {
                    (Language::English, Some(tag)) => format!("Up to date · Remaster Havoc v{} (latest release {tag})", updater::CURRENT_VERSION),
                    (Language::English, None) => format!("Up to date · Remaster Havoc v{}", updater::CURRENT_VERSION),
                    (Language::French, Some(tag)) => format!("À jour · Remaster Havoc v{} (dernière version {tag})", updater::CURRENT_VERSION),
                    (Language::French, None) => format!("À jour · Remaster Havoc v{}", updater::CURRENT_VERSION),
                    (Language::Spanish, Some(tag)) => format!("Al día · Remaster Havoc v{} (última versión {tag})", updater::CURRENT_VERSION),
                    (Language::Spanish, None) => format!("Al día · Remaster Havoc v{}", updater::CURRENT_VERSION),
                    (Language::Italian, Some(tag)) => format!("Aggiornato · Remaster Havoc v{} (ultima release {tag})", updater::CURRENT_VERSION),
                    (Language::Italian, None) => format!("Aggiornato · Remaster Havoc v{}", updater::CURRENT_VERSION),
                    (Language::German, Some(tag)) => format!("Aktuell · Remaster Havoc v{} (neuestes Release {tag})", updater::CURRENT_VERSION),
                    (Language::German, None) => format!("Aktuell · Remaster Havoc v{}", updater::CURRENT_VERSION),
                };
                ui.horizontal(|ui| {
                    status_pill(ui, &text, p.emerald);
                    if ui.add(egui::Button::new(egui::RichText::new("×").color(p.ink_muted)).frame(false)).clicked() {
                        dismiss = true;
                    }
                });
                ui.add_space(10.0);
            }
            _ => {}
        }

        if auto_before != settings.updates.auto_update {
            settings.updates.auto_update = auto_before;
            actions.push(Action::SettingsChanged);
        }
        if let Some(info) = start_download {
            self.updater.start_update(info);
        }
        if cancel_download {
            self.updater.cancel_download();
        }
        if retry_check {
            self.updater.start_check(true);
        }
        if dismiss {
            self.updater.banner_dismissed = true;
        }
        if let Some(url) = open_url {
            open_external_url(&url);
        }
        if let Some(exe) = restart_path {
            actions.push(Action::RestartAfterUpdate(exe));
        }
    }

    fn home_page(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        page_nav: PageNav,
        actions: &mut Vec<Action>,
    ) {
        let count = self.home_item_count.max(1);
        if self.home_focus >= count {
            self.home_focus = count - 1;
        }
        let mut moved = false;
        if self.home_right_focused {
            if page_nav.left {
                if self.home_focus == 0 {
                    self.home_right_focused = false;
                } else {
                    self.home_focus -= 1;
                    moved = true;
                }
            } else if page_nav.right || page_nav.down {
                self.home_focus = (self.home_focus + 1) % count;
                moved = true;
            } else if page_nav.up {
                self.home_focus = (self.home_focus + count - 1) % count;
                moved = true;
            }
        }
        let mut nav = RowNav::new(
            self.home_focus,
            self.home_right_focused && page_nav.show_focus,
            moved,
            self.home_right_focused && page_nav.left,
            self.home_right_focused && page_nav.right,
            self.home_right_focused && page_nav.activate,
        );
        let panel_w = ui.max_rect().width().min(720.0);
        egui::ScrollArea::vertical()
            .id_salt("home_page_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                scroll_safe_frame().show(ui, |ui| {
                    let inner_w = (panel_w - 28.0).max(260.0);
                    ui.set_max_width(inner_w);
                    self.update_banner(ui, settings, inner_w, &mut nav, actions);
                    self.home_page_body(ui, settings, data, saves, inner_w, &mut nav, actions);
                });
            });
        self.home_item_count = nav.count.max(1);
        if self.home_focus >= self.home_item_count {
            self.home_focus = self.home_item_count - 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn home_page_body(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        panel_w: f32,
        nav: &mut RowNav,
        actions: &mut Vec<Action>,
    ) {
        let lang = settings.language;
        let p = current();

        match data {
            Ok(_) => {
                status_pill(
                    ui,
                    t(
                        lang,
                        "Rayman 3 Ready",
                        "Rayman 3 prêt",
                        "Rayman 3 listo",
                        "Rayman 3 pronto",
                        "Rayman 3 bereit",
                    ),
                    p.emerald,
                );
                ui.add_space(12.0);

                // Primary hero card: Continue Adventure or Start New Campaign
                let card_stroke = if self.home_right_focused && nav.show_focus() {
                    egui::Stroke::new(2.0, p.accent.gamma_multiply(0.90))
                } else {
                    egui::Stroke::new(1.5, p.accent.gamma_multiply(if p.dark { 0.45 } else { 0.55 }))
                };
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(card_stroke)
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(24, 22))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 48.0).max(260.0));
                        if let Some(s) = saves.active() {
                            let slot = saves.active_slot;
                            let cont = s.continue_level();
                            let (world_name, stage_title) = r3_sim::campaign::find_stage(&cont)
                                .map(|(_, w, st)| (i18n::world_name(w.env, lang), i18n::stage_title(st.id, st.title, lang)))
                                .unwrap_or(("Rayman 3", cont.as_str()));
                            let pct = (s.completion_fraction() * 100.0).round() as u32;
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{} {}", slot_word_upper(lang), slot + 1))
                                        .font(semibold(12.5))
                                        .color(p.ink_muted),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let badge = if s.end_of_game {
                                        (
                                            t(
                                                lang,
                                                "★ Campaign Complete",
                                                "★ Campagne terminée",
                                                "★ Campaña completada",
                                                "★ Campagna completata",
                                                "★ Kampagne abgeschlossen",
                                            )
                                            .to_owned(),
                                            p.emerald,
                                        )
                                    } else {
                                        let pct_label = match lang {
                                            Language::English => format!("{pct}% complete"),
                                            Language::French => format!("{pct} % terminé"),
                                            Language::Spanish => format!("{pct}% completado"),
                                            Language::Italian => format!("{pct}% completato"),
                                            Language::German => format!("{pct} % abgeschlossen"),
                                        };
                                        (pct_label, p.accent)
                                    };
                                    ui.label(egui::RichText::new(badge.0).font(semibold(13.5)).color(badge.1));
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(world_name).font(display(32.0)).color(p.ink));
                            ui.label(egui::RichText::new(stage_title).font(semibold(16.5)).color(p.accent));
                            ui.add_space(10.0);

                            // Progress bar
                            let bar_w = ui.available_width();
                            let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 6.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_rect, 3.0, p.recessed);
                            let frac = s.completion_fraction().max(0.03);
                            let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac, bar_rect.height()));
                            ui.painter().rect_filled(fill, 3.0, if s.end_of_game { p.emerald } else { p.accent });
                            ui.add_space(10.0);

                            let age = format_saved_age_in(s.updated_epoch_secs, lang);
                            let age_part = if age.is_empty() {
                                String::new()
                            } else {
                                format!(" · {} {age}", t(lang, "Saved", "Sauvegardé", "Guardado", "Salvato", "Gespeichert"))
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} {} · {} {}/{} · {} {}{age_part}",
                                    t(lang, "Score", "Score", "Puntos", "Punti", "Punkte"),
                                    group_digits(s.total_score().max(0) as usize),
                                    t(lang, "Cages", "Cages", "Jaulas", "Gabbie", "Käfige"),
                                    s.total_cages(),
                                    r3_sim::campaign::TOTAL_CAMPAIGN_CAGES,
                                    t(lang, "Playtime", "Temps", "Tiempo", "Tempo", "Spielzeit"),
                                    save::format_play_time(s.play_time_secs)
                                ))
                                .font(body(13.5))
                                .color(p.ink_muted),
                            );
                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                let f_cont = nav.slot();
                                let cont_resp = primary_button(
                                    ui,
                                    t(
                                        lang,
                                        "Continue Campaign",
                                        "Continuer la campagne",
                                        "Continuar campaña",
                                        "Continua campagna",
                                        "Kampagne fortsetzen",
                                    ),
                                );
                                if f_cont.apply_ring(ui, &cont_resp) || cont_resp.clicked() {
                                    actions.push(Action::ContinueCampaign { slot });
                                }
                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let f_qs = nav.slot();
                                    let qs_accent = p.cyan;
                                    let qs_stage = quicksave_stage_title_in(qs, lang);
                                    let qs_ws = quicksave_world_and_stage_in(qs, lang);
                                    let qs_time = format_quicksave_time_in(qs, lang);
                                    let qs_label = format!(
                                        "{} · {qs_stage}",
                                        t(
                                            lang,
                                            "Load Last Quicksave",
                                            "Charger sauv. rapide",
                                            "Cargar guardado rápido",
                                            "Carica salvataggio rapido",
                                            "Schnellspeicherung laden",
                                        )
                                    );
                                    let qs_tip = match lang {
                                        Language::English => format!("Resume exact spot in {qs_ws} · Saved {qs_time}"),
                                        Language::French => format!("Reprendre à l'endroit exact dans {qs_ws} · {qs_time}"),
                                        Language::Spanish => format!("Reanudar punto exacto en {qs_ws} · {qs_time}"),
                                        Language::Italian => format!("Riprendi dal punto esatto in {qs_ws} · {qs_time}"),
                                        Language::German => format!("Exakte Stelle in {qs_ws} fortsetzen · {qs_time}"),
                                    };
                                    let qs_resp = ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(qs_label).font(semibold(15.5)).color(qs_accent),
                                            )
                                            .fill(if p.dark { p.recessed } else { p.surface })
                                            .stroke(egui::Stroke::new(1.4, qs_accent.gamma_multiply(0.75)))
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(0.0, 38.0)),
                                        )
                                        .on_hover_text(qs_tip);
                                    if f_qs.apply_ring(ui, &qs_resp) || qs_resp.clicked() {
                                        actions.push(Action::LoadQuicksave);
                                    }
                                }
                                let f_slots = nav.slot();
                                let slots_resp = ui.button(t(
                                    lang,
                                    "Level Select & Progress",
                                    "Niveaux & progression",
                                    "Niveles y progreso",
                                    "Livelli e progressi",
                                    "Levelauswahl & Fortschritt",
                                ));
                                if f_slots.apply_ring(ui, &slots_resp) || slots_resp.clicked() {
                                    self.home_right_focused = false;
                                    self.level_select.open_for_save(saves.active());
                                    self.page = Page::LevelSelect;
                                }
                            });
                            if let Some(qs) = saves.quicksave.as_ref() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} (F9): {} · {}",
                                        t(
                                            lang,
                                            "Last Quicksave",
                                            "Dernière sauvegarde rapide",
                                            "Último guardado rápido",
                                            "Ultimo salvataggio rapido",
                                            "Letzte Schnellspeicherung",
                                        ),
                                        quicksave_world_and_stage_in(qs, lang),
                                        format_quicksave_time_in(qs, lang)
                                    ))
                                    .font(body(13.0))
                                    .color(p.cyan.gamma_multiply(0.92)),
                                );
                            }
                        } else {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Begin Your Adventure",
                                    "Commencez l'aventure",
                                    "Comienza tu aventura",
                                    "Inizia la tua avventura",
                                    "Beginne dein Abenteuer",
                                ))
                                .font(display(32.0))
                                .color(p.ink),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Play Rayman 3: Hoodlum Havoc natively in modern widescreen with real-time lighting, modern materials, 3D audio, and full controller or keyboard and mouse support.",
                                    "Jouez à Rayman 3: Hoodlum Havoc nativement en écran large avec éclairage temps réel, matériaux modernes, audio 3D et prise en charge complète manette et clavier/souris.",
                                    "Juega a Rayman 3: Hoodlum Havoc de forma nativa en pantalla panorámica con iluminación en tiempo real, materiales modernos, audio 3D y soporte completo de mando o teclado y ratón.",
                                    "Gioca a Rayman 3: Hoodlum Havoc nativamente in widescreen con illuminazione in tempo reale, materiali moderni, audio 3D e supporto completo per controller o tastiera e mouse.",
                                    "Spiele Rayman 3: Hoodlum Havoc nativ im modernen Breitbild mit Echtzeitbeleuchtung, modernen Materialien, 3D-Audio sowie voller Controller- und Maus/Tastatur-Unterstützung.",
                                ))
                                .font(body(14.5))
                                .color(p.ink_muted),
                            );
                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                let f_new = nav.slot();
                                let new_resp = primary_button(
                                    ui,
                                    t(
                                        lang,
                                        "Start New Campaign",
                                        "Nouvelle campagne",
                                        "Nueva campaña",
                                        "Nuova campagna",
                                        "Neue Kampagne starten",
                                    ),
                                );
                                if f_new.apply_ring(ui, &new_resp) || new_resp.clicked() {
                                    actions.push(Action::NewCampaign { slot: saves.active_slot });
                                }
                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let f_qs = nav.slot();
                                    let qs_accent = p.cyan;
                                    let qs_label = format!(
                                        "{} · {}",
                                        t(
                                            lang,
                                            "Load Last Quicksave",
                                            "Charger sauv. rapide",
                                            "Cargar guardado rápido",
                                            "Carica salvataggio rapido",
                                            "Schnellspeicherung laden",
                                        ),
                                        quicksave_stage_title_in(qs, lang)
                                    );
                                    let qs_resp = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(qs_label).font(semibold(15.5)).color(qs_accent),
                                        )
                                        .fill(if p.dark { p.recessed } else { p.surface })
                                        .stroke(egui::Stroke::new(1.4, qs_accent.gamma_multiply(0.75)))
                                        .corner_radius(8.0)
                                        .min_size(egui::vec2(0.0, 38.0)),
                                    );
                                    if f_qs.apply_ring(ui, &qs_resp) || qs_resp.clicked() {
                                        actions.push(Action::LoadQuicksave);
                                    }
                                }
                                let f_slots = nav.slot();
                                let slots_resp = ui.button(t(
                                    lang,
                                    "Choose Save Slot",
                                    "Choisir une partie",
                                    "Elegir ranura",
                                    "Scegli slot",
                                    "Spielstand wählen",
                                ));
                                if f_slots.apply_ring(ui, &slots_resp) || slots_resp.clicked() {
                                    self.home_right_focused = false;
                                    self.play_focus = 0;
                                    self.page = Page::Play;
                                }
                            });
                            if let Some(qs) = saves.quicksave.as_ref() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} (F9): {} · {}",
                                        t(
                                            lang,
                                            "Last Quicksave",
                                            "Dernière sauvegarde rapide",
                                            "Último guardado rápido",
                                            "Ultimo salvataggio rapido",
                                            "Letzte Schnellspeicherung",
                                        ),
                                        quicksave_world_and_stage_in(qs, lang),
                                        format_quicksave_time_in(qs, lang)
                                    ))
                                    .font(body(13.0))
                                    .color(p.cyan.gamma_multiply(0.92)),
                                );
                            }
                        }
                    });

                ui.add_space(12.0);
                // Current Update Changelog card ("What's New") + 1-click jump to full Version History
                if changelog_ui::draw_home_changelog_card(ui, panel_w, lang, nav) {
                    self.home_right_focused = false;
                    self.changelog_return_page = Page::Home;
                    self.changelog.reset(false);
                    self.page = Page::Changelog;
                }

                ui.add_space(12.0);
                // Quick tips strip
                egui::Frame::NONE
                    .fill(if p.dark { p.recessed.gamma_multiply(0.65) } else { p.card })
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 36.0).max(260.0));
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let tips = [
                            (
                                t(lang, "F1 / D-Pad →", "F1 / Croix →", "F1 / Cruceta →", "F1 / D-Pad →", "F1 / Steuerkreuz →"),
                                t(
                                    lang,
                                    "Switch between Remastered and Classic 2003 graphics anytime in-game",
                                    "Basculer entre les graphismes Remasterisé et Classique 2003 en jeu",
                                    "Cambiar entre gráficos Remasterizado y Clásico 2003 en cualquier momento",
                                    "Passa tra grafica Rimasterizzata e Classica 2003 in qualsiasi momento",
                                    "Jederzeit im Spiel zwischen Remastered- und Klassisch-2003-Grafik wechseln",
                                ),
                            ),
                            (
                                "F2",
                                t(
                                    lang,
                                    "Toggle between Classic 2003 Rayman 3 UI and Remastered UI anytime",
                                    "Basculer entre l'interface Classique 2003 et l'interface Remasterisée",
                                    "Cambiar entre interfaz Clásica 2003 e interfaz Remasterizada",
                                    "Passa tra interfaccia Classica 2003 e Rimasterizzata in gioco",
                                    "Jederzeit zwischen Klassisch-2003-HUD und Remastered-HUD umschalten",
                                ),
                            ),
                            (
                                "F6 / Select",
                                t(
                                    lang,
                                    "Open Photo Mode with free camera, Depth of Field, and custom sun angle",
                                    "Ouvrir le Mode Photo avec caméra libre, profondeur de champ et soleil",
                                    "Abrir Modo Foto con cámara libre, profundidad de campo y ángulo solar",
                                    "Apri Modalità Foto con telecamera libera, profondità di campo e sole",
                                    "Fotomodus mit freier Kamera, Tiefenschärfe und Sonnenwinkel öffnen",
                                ),
                            ),
                            (
                                "F5 / F9",
                                t(
                                    lang,
                                    "Quicksave & Quickload your exact spot while grounded on foot",
                                    "Sauvegarde et chargement rapides à votre position exacte au sol",
                                    "Guardado y carga rápidos en tu posición exacta sobre el suelo",
                                    "Salvataggio e caricamento rapidi nella tua posizione esatta a terra",
                                    "Schnellspeichern & Schnellladen an deiner exakten Position am Boden",
                                ),
                            ),
                            (
                                "Esc / Start",
                                t(
                                    lang,
                                    "Pause menu with live Settings, Controls, and Cheats",
                                    "Menu pause avec paramètres, commandes et codes de triche en direct",
                                    "Menú de pausa con ajustes, controles y trucos en vivo",
                                    "Menu pausa con impostazioni, comandi e trucchi dal vivo",
                                    "Pausenmenü mit Live-Einstellungen, Steuerung und Cheats",
                                ),
                            ),
                        ];
                        for (key, desc) in tips {
                            ui.horizontal(|ui| {
                                egui::Frame::NONE
                                    .fill(p.surface)
                                    .stroke(if p.dark { egui::Stroke::NONE } else { egui::Stroke::new(1.0, p.border) })
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.label(egui::RichText::new(key).font(semibold(12.5)).color(p.accent));
                                    });
                                ui.label(egui::RichText::new(desc).font(body(13.5)).color(p.ink_muted));
                            });
                        }
                    });
            }
            Err(e) => {
                status_pill(
                    ui,
                    t(
                        lang,
                        "Rayman 3 Installation Required",
                        "Installation de Rayman 3 requise",
                        "Se requiere Rayman 3 instalado",
                        "Installazione di Rayman 3 richiesta",
                        "Rayman-3-Installation erforderlich",
                    ),
                    p.berry,
                );
                ui.add_space(16.0);
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.5, p.berry.gamma_multiply(0.65)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(24, 22))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 48.0).max(260.0));
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Locate Your Rayman 3 Folder",
                                "Localisez votre dossier Rayman 3",
                                "Ubica tu carpeta de Rayman 3",
                                "Individua la cartella di Rayman 3",
                                "Rayman-3-Ordner auswählen",
                            ))
                            .font(display(30.0))
                            .color(p.ink),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Remaster Havoc requires a pre-installed copy of Rayman 3: Hoodlum Havoc (GOG, Ubisoft Connect, Steam, or Retail). Original game files are read-only and never modified.",
                                "Remaster Havoc nécessite une copie installée de Rayman 3: Hoodlum Havoc (GOG, Ubisoft Connect, Steam ou CD). Les fichiers originaux ne sont jamais modifiés.",
                                "Remaster Havoc requiere una copia instalada de Rayman 3: Hoodlum Havoc (GOG, Ubisoft Connect, Steam o disco). Los archivos originales nunca se modifican.",
                                "Remaster Havoc richiede una copia installata di Rayman 3: Hoodlum Havoc (GOG, Ubisoft Connect, Steam o disco). I file originali sono in sola lettura e non vengono mai modificati.",
                                "Remaster Havoc benötigt eine installierte Kopie von Rayman 3: Hoodlum Havoc (GOG, Ubisoft Connect, Steam oder Retail). Originaldateien werden nur gelesen und nie verändert.",
                            ))
                            .font(body(14.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new(e).font(body(13.5)).color(p.berry));
                        if self.browse_dialog_unavailable {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "No system folder dialog available — paste the folder path above.",
                                    "Aucun sélecteur de dossier système disponible — collez le chemin ci-dessus.",
                                    "No hay selector de carpetas del sistema — pega la ruta arriba.",
                                    "Nessuna finestra di selezione cartella disponibile — incolla il percorso sopra.",
                                    "Kein System-Ordnerdialog verfügbar — bitte den Pfad oben einfügen.",
                                ))
                                .font(body(13.0))
                                .color(p.accent),
                            );
                        }
                        ui.add_space(16.0);
                        ui.horizontal_wrapped(|ui| {
                            let picking = self.browse_rx.is_some();
                            let f_br = nav.slot();
                            let br_label = if picking {
                                t(lang, "Waiting for dialog…", "En attente…", "Esperando diálogo…", "In attesa…", "Warte auf Dialog…")
                            } else {
                                t(
                                    lang,
                                    "Browse for Game Folder…",
                                    "Parcourir le dossier du jeu…",
                                    "Buscar carpeta del juego…",
                                    "Sfoglia cartella di gioco…",
                                    "Spielordner suchen…",
                                )
                            };
                            let br_resp = ui.add_enabled(
                                !picking,
                                egui::Button::new(egui::RichText::new(br_label).color(p.on_accent).font(semibold(15.5)))
                                    .fill(p.accent)
                                    .stroke(egui::Stroke::NONE),
                            );
                            if (f_br.apply_ring(ui, &br_resp) && !picking) || br_resp.clicked() {
                                self.start_folder_browse(
                                    BrowseTarget::GameFolder,
                                    t(
                                        lang,
                                        "Select your Rayman 3 installation folder",
                                        "Sélectionnez votre dossier d'installation Rayman 3",
                                        "Selecciona tu carpeta de instalación de Rayman 3",
                                        "Seleziona la cartella di installazione di Rayman 3",
                                        "Rayman-3-Installationsordner auswählen",
                                    ),
                                    None,
                                );
                            }
                            let f_ad = nav.slot();
                            let ad_resp = ui.button(t(
                                lang,
                                "Auto-Detect",
                                "Détection auto",
                                "Detectar automáticamente",
                                "Rileva automaticamente",
                                "Automatisch erkennen",
                            ));
                            if f_ad.apply_ring(ui, &ad_resp) || ad_resp.clicked() {
                                if let Some(found) = r3_data::install::guess() {
                                    self.folder_edit = found.display().to_string();
                                    settings.game_dir = Some(found);
                                }
                                actions.push(Action::ReloadData);
                            }
                            let f_fs = nav.slot();
                            let fs_resp = ui.button(t(
                                lang,
                                "Folder Settings",
                                "Paramètres des dossiers",
                                "Ajustes de carpeta",
                                "Impostazioni cartelle",
                                "Ordnereinstellungen",
                            ));
                            if f_fs.apply_ring(ui, &fs_resp) || fs_resp.clicked() {
                                self.home_right_focused = false;
                                self.options_tab = 4;
                                self.options_focus = 0;
                                self.page = Page::Options;
                            }
                        });
                    });
            }
        }
    }

    fn extras_page(
        &mut self,
        ui: &mut egui::Ui,
        data: &Result<GameData, String>,
        achievements: &crate::achievements::Achievements,
        page_nav: PageNav,
        lang: Language,
    ) {
        let p = current();
        const EXTRAS_COUNT: usize = 5;
        if page_nav.down {
            self.extras_focus = (self.extras_focus + 1) % EXTRAS_COUNT;
        }
        if page_nav.up {
            self.extras_focus = (self.extras_focus + EXTRAS_COUNT - 1) % EXTRAS_COUNT;
        }
        if self.extras_focus >= EXTRAS_COUNT {
            self.extras_focus = 0;
        }
        let panel_w = ui.max_rect().width().min(780.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(t(lang, "Extras", "Bonus", "Extras", "Extra", "Extras"))
                .font(display(38.0))
                .color(p.ink),
        );
        ui.label(
            egui::RichText::new(t(
                lang,
                "Track achievements, rewatch story cutscenes, listen to the Rayman 3 soundtrack, explore stages freely, or browse release notes.",
                "Suivez vos succès, revoyez les cinématiques, écoutez la bande-son de Rayman 3, explorez chaque niveau ou consultez les notes de version.",
                "Sigue tus logros, vuelve a ver cinemáticas, escucha la banda sonora de Rayman 3, explora niveles o consulta las notas de versión.",
                "Monitora gli obiettivi, rivedi i filmati, ascolta la colonna sonora di Rayman 3, esplora i livelli o leggi le note di rilascio.",
                "Verfolge Erfolge, schaue Zwischensequenzen, höre den Rayman-3-Soundtrack, erkunde Level frei oder lies die Patchnotes.",
            ))
            .font(body(14.5))
            .color(p.ink_muted),
        );
        ui.add_space(12.0);

        let ready = data.is_ok();
        let (pts_earned, pts_total) = achievements.points_summary();
        let total_ach = crate::achievements::ACHIEVEMENTS.len();
        let unlocked_ach = achievements.unlocked_count();
        let ach_desc = match lang {
            Language::English => format!("Track all {total_ach} Remaster Havoc achievements locally (and synced live when launched via RecompLauncher) — {unlocked_ach}/{total_ach} unlocked · {pts_earned}/{pts_total} pts."),
            Language::French => format!("Suivez les {total_ach} succès de Remaster Havoc en local (synchronisés en direct via RecompLauncher) — {unlocked_ach}/{total_ach} débloqués · {pts_earned}/{pts_total} pts."),
            Language::Spanish => format!("Sigue los {total_ach} logros de Remaster Havoc localmente (y sincronizados en vivo con RecompLauncher) — {unlocked_ach}/{total_ach} desbloqueados · {pts_earned}/{pts_total} pts."),
            Language::Italian => format!("Monitora tutti i {total_ach} obiettivi di Remaster Havoc in locale (e sincronizzati dal vivo via RecompLauncher) — {unlocked_ach}/{total_ach} sbloccati · {pts_earned}/{pts_total} pt."),
            Language::German => format!("Verfolge alle {total_ach} Erfolge von Remaster Havoc lokal (und live synchronisiert über RecompLauncher) — {unlocked_ach}/{total_ach} freigeschaltet · {pts_earned}/{pts_total} Pkt."),
        };
        let cards: [(&str, String, &str, bool, Page); EXTRAS_COUNT] = [
            (
                t(lang, "Achievements", "Succès", "Logros", "Obiettivi", "Erfolge"),
                ach_desc,
                t(lang, "View Trophies", "Voir les succès", "Ver logros", "Vedi obiettivi", "Erfolge ansehen"),
                true,
                Page::Achievements,
            ),
            (
                t(lang, "Cutscene Theater", "Cinéma", "Cine de escenas", "Sala filmati", "Videothek"),
                t(
                    lang,
                    "Watch every Rayman 3 story FMV, Doctor interlude, and Wanna Kick Rayman? bonus short directly from your installation.",
                    "Regardez chaque cinématique de l'histoire, interlude des docteurs et court-métrage bonus directement depuis votre installation.",
                    "Mira todas las cinemáticas de la historia, interludios de los doctores y cortos extra directamente desde tu instalación.",
                    "Guarda tutti i filmati della storia, gli intermezzi dei dottori e i corti bonus direttamente dalla tua installazione.",
                    "Schaue alle Rayman-3-Story-Videos, Doktor-Sequenzen und Bonus-Kurzfilme direkt aus deiner Installation.",
                )
                .to_owned(),
                t(lang, "Open Theater", "Ouvrir", "Abrir", "Apri", "Öffnen"),
                ready,
                Page::Cutscenes,
            ),
            (
                t(lang, "Soundtrack Jukebox", "Jukebox musical", "Jukebox musical", "Jukebox colonna sonora", "Soundtrack-Jukebox"),
                t(
                    lang,
                    "Stream original Rayman 3 world soundtracks from the game's audio banks with seamless looping, seeking, and a live 16-band equalizer.",
                    "Écoutez les musiques originales des mondes de Rayman 3 avec boucle fluide, recherche et égaliseur 16 bandes en direct.",
                    "Escucha la música original de los mundos de Rayman 3 con bucle fluido, barra de progreso y ecualizador de 16 bandas.",
                    "Ascolta le musiche originali dei mondi di Rayman 3 con loop fluido, ricerca e equalizzatore live a 16 bande.",
                    "Höre die Original-Soundtracks der Rayman-3-Welten mit nahtlosem Loop, Zeitleiste und 16-Band-Live-Equalizer.",
                )
                .to_owned(),
                t(lang, "Open Jukebox", "Ouvrir", "Abrir", "Apri", "Öffnen"),
                ready,
                Page::Jukebox,
            ),
            (
                t(lang, "Level Explorer", "Explorateur de niveaux", "Explorador de niveles", "Esplora livelli", "Level-Explorer"),
                t(
                    lang,
                    "Browse all 61 stages, inspect their scene graphs, or jump into 3D free camera and sandbox play without touching campaign saves.",
                    "Parcourez les 61 niveaux, inspectez leurs graphes de scène ou explorez en caméra libre 3D sans toucher à vos sauvegardes.",
                    "Explora las 61 fases, inspecciona sus grafos de escena o entra en cámara libre 3D sin afectar tus partidas.",
                    "Sfoglia tutti i 61 livelli, ispeziona i grafi di scena o entra in telecamera libera 3D senza toccare i salvataggi.",
                    "Durchstöbere alle 61 Abschnitte, prüfe Szenengraphen oder starte die freie 3D-Kamera im Sandbox-Modus ohne Spielstände zu verändern.",
                )
                .to_owned(),
                t(lang, "Open Explorer", "Ouvrir", "Abrir", "Apri", "Öffnen"),
                ready,
                Page::Levels,
            ),
            (
                t(
                    lang,
                    "Version History & Patch Notes",
                    "Historique & notes de version",
                    "Historial y notas de versión",
                    "Cronologia e note di rilascio",
                    "Versionsverlauf & Patchnotes",
                ),
                t(
                    lang,
                    "View what changed in the current release and browse full patch notes across all previous versions.",
                    "Découvrez les nouveautés de la version actuelle et parcourez les notes de toutes les versions précédentes.",
                    "Consulta las novedades de la versión actual y las notas completas de versiones anteriores.",
                    "Scopri cosa è cambiato nella versione attuale e sfoglia tutte le note delle versioni precedenti.",
                    "Sieh dir Neuerungen der aktuellen Version und vollständige Patchnotes früherer Versionen an.",
                )
                .to_owned(),
                t(lang, "Open Changelog", "Historique", "Historial", "Cronologia", "Verlauf öffnen"),
                true,
                Page::Changelog,
            ),
        ];

        egui::ScrollArea::vertical()
            .id_salt("extras_cards_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_safe_frame().show(ui, |ui| {
                let row_w = (panel_w - 30.0).max(260.0);
                ui.set_width(row_w);
                for (idx, (title, desc, btn, enabled, dest)) in cards.into_iter().enumerate() {
                    let focused = page_nav.show_focus && self.extras_focus == idx;
                    egui::Frame::NONE
                        .fill(if focused { p.card_hi } else { p.card_fill() })
                        .stroke(egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { p.accent } else { p.border }))
                        .corner_radius(12.0)
                        .inner_margin(egui::Margin::symmetric(20, 14))
                        .show(ui, |ui| {
                            ui.set_width((row_w - 40.0).max(240.0));
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_max_width((row_w - 200.0).max(160.0));
                                    ui.label(egui::RichText::new(title).font(semibold(18.5)).color(p.ink));
                                    ui.add_space(3.0);
                                    ui.label(egui::RichText::new(&desc).font(body(13.0)).color(p.ink_muted));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let resp = ui.add_enabled(
                                        enabled,
                                        egui::Button::new(
                                            egui::RichText::new(btn)
                                                .font(semibold(14.5))
                                                .color(if enabled { p.on_accent } else { p.ink_muted }),
                                        )
                                        .fill(if enabled { p.accent } else { p.recessed })
                                        .stroke(if focused && enabled { egui::Stroke::new(2.0, p.ink) } else { egui::Stroke::NONE })
                                        .min_size(egui::vec2(134.0, 34.0)),
                                    );
                                    if resp.hovered() {
                                        self.extras_focus = idx;
                                    }
                                    if resp.clicked() || (page_nav.activate && self.extras_focus == idx && enabled) {
                                        if let Ok(d) = data {
                                            if dest == Page::Levels {
                                                self.levels.get_or_insert_with(|| levels::LevelBrowser::new(d));
                                            }
                                        }
                                        if dest == Page::Cutscenes {
                                            self.gallery.open(extras_gallery::GalleryTab::Cutscenes);
                                        } else if dest == Page::Jukebox {
                                            self.gallery.open(extras_gallery::GalleryTab::Jukebox);
                                        } else if dest == Page::Changelog {
                                            self.changelog_return_page = Page::Extras;
                                            self.changelog.reset(false);
                                        }
                                        self.page = dest;
                                    }
                                });
                            });
                        });
                    ui.add_space(10.0);
                }
                if !ready {
                    ui.label(
                        egui::RichText::new(t(
                            lang,
                            "Locate your Rayman 3 installation in Options → Data & Updates to unlock Cutscene Theater, Jukebox, and Level Explorer.",
                            "Indiquez votre installation de Rayman 3 dans Options → Données & MAJ pour débloquer le Cinéma, le Jukebox et l'Explorateur.",
                            "Indica tu instalación de Rayman 3 en Opciones → Datos y act. para desbloquear el Cine, Jukebox y Explorador.",
                            "Indica la cartella di Rayman 3 in Opzioni → Dati e agg. per sbloccare Sala filmati, Jukebox ed Esplora livelli.",
                            "Wähle deinen Rayman-3-Ordner unter Optionen → Daten & Updates, um Videothek, Jukebox und Level-Explorer freizuschalten.",
                        ))
                        .font(body(13.5))
                        .color(p.berry),
                    );
                }
                });
            });
    }

    fn achievements_page(&mut self, ui: &mut egui::Ui, achievements: &crate::achievements::Achievements, lang: Language) {
        let p = current();
        let panel_w = ui.max_rect().width().min(920.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);

        let total_count = crate::achievements::ACHIEVEMENTS.len();
        let unlocked_count = achievements.unlocked_count();
        let (pts_earned, pts_total) = achievements.points_summary();
        let beaten = achievements.is_beaten();
        let mastered = achievements.is_mastered();
        let gold = p.amber;
        let cyan = p.cyan;
        let pts_unit = t(lang, "pts", "pts", "pts", "pt", "Pkt.");

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(t(lang, "Achievements", "Succès", "Logros", "Obiettivi", "Erfolge"))
                    .font(display(36.0))
                    .color(p.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t(lang, "Back", "Retour", "Volver", "Indietro", "Zurück")).clicked() {
                    self.page = Page::Extras;
                }
                if achievements.is_connected_to_launcher() {
                    status_pill(
                        ui,
                        t(
                            lang,
                            "RecompLauncher Sync",
                            "Synchro RecompLauncher",
                            "Sinc. RecompLauncher",
                            "Sync RecompLauncher",
                            "RecompLauncher-Sync",
                        ),
                        p.emerald,
                    );
                } else {
                    status_pill(
                        ui,
                        t(lang, "Local Profile", "Profil local", "Perfil local", "Profilo locale", "Lokales Profil"),
                        p.ink_muted,
                    );
                }
            });
        });
        ui.add_space(6.0);

        // Summary header card with progress bar, Beaten/Mastered pills, and gem/suit sub-trackers.
        egui::Frame::NONE
            .fill(p.card_fill())
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(12.0)
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                let inner_w = (panel_w - 36.0).max(260.0);
                ui.set_width(inner_w);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{unlocked_count} / {total_count} {}",
                            t(lang, "Unlocked", "débloqués", "desbloqueados", "sbloccati", "freigeschaltet")
                        ))
                        .font(semibold(17.0))
                        .color(p.ink),
                    );
                    ui.add_space(8.0);
                    status_pill(ui, &format!("{pts_earned} / {pts_total} {pts_unit}"), gold);
                    ui.add_space(4.0);
                    status_pill(
                        ui,
                        if beaten {
                            t(lang, "Beaten", "Terminé", "Completado", "Completato", "Durchgespielt")
                        } else {
                            t(lang, "Story In Progress", "Histoire en cours", "Historia en curso", "Storia in corso", "Story läuft")
                        },
                        if beaten { p.emerald } else { p.ink_muted.gamma_multiply(0.7) },
                    );
                    ui.add_space(4.0);
                    status_pill(
                        ui,
                        if mastered {
                            t(lang, "Mastered!", "Maîtrisé !", "¡Dominado!", "Completato al 100%!", "Gemeistert!")
                        } else {
                            t(lang, "Not Yet Mastered", "Pas encore maîtrisé", "Sin completar al 100%", "Non ancora al 100%", "Noch nicht gemeistert")
                        },
                        if mastered { gold } else { p.ink_muted.gamma_multiply(0.7) },
                    );
                });
                ui.add_space(8.0);
                let frac = if total_count > 0 { unlocked_count as f32 / total_count as f32 } else { 0.0 };
                let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(inner_w, 8.0), egui::Sense::hover());
                ui.painter().rect_filled(bar_rect, 4.0, p.recessed);
                if frac > 0.001 {
                    let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac, bar_rect.height()));
                    ui.painter().rect_filled(fill, 4.0, gold);
                }
                ui.add_space(10.0);
                let gmask = achievements.gems_mask();
                let pmask = achievements.powerups_mask();
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(t(lang, "Gem Tiers:", "Joyaux :", "Gemas:", "Gemme:", "Edelsteine:"))
                            .font(semibold(12.5))
                            .color(p.ink_muted),
                    );
                    for (bit, name, col) in [
                        (0u8, t(lang, "Yellow", "Jaune", "Amarilla", "Gialla", "Gelb"), gold),
                        (1u8, t(lang, "Red", "Rouge", "Roja", "Rossa", "Rot"), p.berry),
                        (2u8, t(lang, "Green", "Vert", "Verde", "Verde", "Grün"), p.emerald),
                    ] {
                        let have = (gmask & (1 << bit)) != 0;
                        status_pill(ui, name, if have { col } else { p.ink_muted.gamma_multiply(0.55) });
                    }
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(t(
                            lang,
                            "Combat Fatigues:",
                            "Pouvoirs :",
                            "Poderes:",
                            "Poteri:",
                            "Kräfte:",
                        ))
                        .font(semibold(12.5))
                        .color(p.ink_muted),
                    );
                    for (bit, name) in [
                        (0u8, t(lang, "Vortex", "Tourbillon", "Torbellino", "Vortice", "Wirbelwind")),
                        (1u8, t(lang, "Throttle", "Hélice", "Helicóptero", "Elicottero", "Helikopter")),
                        (2u8, t(lang, "LockJaw", "Grappin", "Garra", "Chela", "Klammerfaust")),
                        (3u8, t(lang, "Shock Rocket", "Roquette", "Cohete", "Razzo", "Schockrakete")),
                        (4u8, t(lang, "Heavy Metal", "Poing de Fer", "Puño de Hierro", "Pugno di Ferro", "Eisenfaust")),
                    ] {
                        let have = (pmask & (1 << bit)) != 0;
                        status_pill(ui, name, if have { cyan } else { p.ink_muted.gamma_multiply(0.55) });
                    }
                });
            });

        ui.add_space(12.0);

        egui::ScrollArea::vertical()
            .id_salt("achievements_list_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_safe_frame().show(ui, |ui| {
                let row_w = (panel_w - 30.0).max(260.0);
                ui.set_width(row_w);
                for def in crate::achievements::ACHIEVEMENTS {
                    let unlocked = achievements.is_unlocked(def.event);
                    let accent = if def.bonus { cyan } else { gold };
                    let fill = if unlocked {
                        p.card_fill()
                    } else if p.dark {
                        p.recessed.gamma_multiply(0.84)
                    } else {
                        p.locked_card
                    };
                    let stroke_col = if unlocked { accent.gamma_multiply(0.75) } else { p.border.gamma_multiply(0.8) };

                    egui::Frame::NONE
                        .fill(fill)
                        .stroke(egui::Stroke::new(if unlocked { 1.3 } else { 1.0 }, stroke_col))
                        .corner_radius(11.0)
                        .inner_margin(egui::Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_width((row_w - 32.0).max(240.0));
                            ui.horizontal(|ui| {
                                // Left trophy/star emblem
                                let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
                                let tile_col = if unlocked { accent } else { p.ink_muted.gamma_multiply(0.55) };
                                ui.painter().rect_filled(icon_rect, 9.0, p.tint_fill(tile_col));
                                ui.painter().rect_stroke(
                                    icon_rect,
                                    9.0,
                                    egui::Stroke::new(1.0, tile_col.gamma_multiply(0.55)),
                                    egui::StrokeKind::Inside,
                                );
                                let c = icon_rect.center();
                                let mut pts = Vec::with_capacity(10);
                                for i in 0..10 {
                                    let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                                    let r = if i % 2 == 0 { 11.0 } else { 4.8 };
                                    pts.push(Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r));
                                }
                                for i in 0..5 {
                                    let a = pts[i * 2];
                                    let b = pts[(i * 2 + 1) % 10];
                                    let prev = pts[(i * 2 + 9) % 10];
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        vec![c, prev, a, b],
                                        tile_col,
                                        egui::Stroke::NONE,
                                    ));
                                }
                                ui.add_space(10.0);

                                ui.vertical(|ui| {
                                    ui.set_max_width((row_w - 230.0).max(150.0));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(def.title_in(lang))
                                                .font(semibold(16.0))
                                                .color(if unlocked { p.ink } else { p.ink_muted.gamma_multiply(0.9) }),
                                        );
                                        if let Some(kind) = def.kind {
                                            let tag = if kind == "win" {
                                                t(lang, "Clear", "Fin", "Final", "Finale", "Abschluss")
                                            } else {
                                                t(lang, "Story", "Histoire", "Historia", "Storia", "Story")
                                            };
                                            status_pill(ui, tag, if unlocked { p.emerald } else { p.ink_muted.gamma_multiply(0.65) });
                                        } else if def.bonus {
                                            status_pill(
                                                ui,
                                                t(lang, "Bonus", "Bonus", "Extra", "Bonus", "Bonus"),
                                                if unlocked { cyan } else { p.ink_muted.gamma_multiply(0.65) },
                                            );
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(def.description_in(lang))
                                            .font(body(13.0))
                                            .color(if unlocked { p.ink_muted } else { p.ink_muted.gamma_multiply(0.76) }),
                                    );
                                });

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    status_pill(
                                        ui,
                                        if unlocked {
                                            t(lang, "Unlocked", "Débloqué", "Desbloqueado", "Sbloccato", "Freigeschaltet")
                                        } else {
                                            t(lang, "Locked", "Verrouillé", "Bloqueado", "Bloccato", "Gesperrt")
                                        },
                                        if unlocked { p.emerald } else { p.ink_muted.gamma_multiply(0.62) },
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(format!("+{} {pts_unit}", def.points))
                                            .font(semibold(13.0))
                                            .color(if unlocked { accent } else { p.ink_muted.gamma_multiply(0.68) }),
                                    );
                                });
                            });
                        });
                    ui.add_space(8.0);
                }
                });
            });
    }

    fn dev_page(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        assets: &Arc<Assets>,
        page_nav: PageNav,
        actions: &mut Vec<Action>,
    ) {
        let lang = settings.language;
        let p = current();
        let count = self.dev_item_count.max(1);
        if self.dev_focus >= count {
            self.dev_focus = count - 1;
        }
        let mut moved = false;
        if page_nav.down {
            self.dev_focus = (self.dev_focus + 1) % count;
            moved = true;
        }
        if page_nav.up {
            self.dev_focus = (self.dev_focus + count - 1) % count;
            moved = true;
        }
        let mut nav = RowNav::new(
            self.dev_focus,
            page_nav.show_focus,
            moved,
            page_nav.left,
            page_nav.right,
            page_nav.activate,
        );

        let panel_w = ui.max_rect().width().min(820.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(t(
                lang,
                "Dev · Asset & Model Pipeline",
                "Dev · Pipeline d'actifs et modèles",
                "Dev · Pipeline de recursos y modelos",
                "Dev · Pipeline asset e modelli",
                "Dev · Asset- & Modell-Pipeline",
            ))
            .font(display(38.0))
            .color(p.ink),
        );
        ui.label(
            egui::RichText::new(t(
                lang,
                "Inspect every updated 3D model in the measurement playground and manage the mesh, texture, and font replacement pipeline.",
                "Inspectez chaque modèle 3D modernisé sur la carte de test et gérez le remplacement des maillages, textures et polices.",
                "Inspecciona cada modelo 3D actualizado en el patio de pruebas y gestiona la sustitución de mallas, texturas y fuentes.",
                "Ispeziona ogni modello 3D aggiornato nel campo prova e gestisci la sostituzione di mesh, texture e font.",
                "Prüfe jedes aktualisierte 3D-Modell auf der Testkarte und verwalte die Mesh-, Textur- und Schrift-Pipeline.",
            ))
            .font(body(14.5))
            .color(p.ink_muted),
        );
        ui.add_space(12.0);

        let ready = data.is_ok();
        let override_count = *self
            .mesh_override_count
            .get_or_insert_with(|| crate::rework_mesh::MeshReworkIndex::scan(&settings.rework().meshes_dir()).len());

        egui::ScrollArea::vertical()
            .id_salt("dev_hub_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                scroll_safe_frame().show(ui, |ui| {
                let row_w = (panel_w - 32.0).max(300.0);
                ui.set_width(row_w);
                ui.spacing_mut().item_spacing.y = 12.0;

                // 1. Featured Hero Card: BeamNG-Style Dev Model Showcase Playground
                let f_play = if ready { nav.slot() } else { SlotFocus::disabled() };
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(if f_play.highlight {
                        egui::Stroke::new(2.2, p.accent)
                    } else {
                        egui::Stroke::new(1.5, p.accent.gamma_multiply(0.55))
                    })
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        let inner_w = (row_w - 40.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "MODEL SHOWCASE PLAYGROUND",
                                    "GALERIE DES MODÈLES 3D",
                                    "PATIO DE MODELOS 3D",
                                    "AREA PROVA MODELLI 3D",
                                    "3D-MODELL-TESTKARTE",
                                ))
                                .font(semibold(11.5))
                                .color(p.accent),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let eff = settings.display.effective_updated_models();
                                let pill_label = format!(
                                    "{}: {}",
                                    t(lang, "Modern Models", "Modèles modernes", "Modelos modernos", "Modelli moderni", "Moderne Modelle"),
                                    i18n::on_off(eff, lang)
                                );
                                status_pill(ui, &pill_label, if eff { p.emerald } else { p.ink_muted });
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Dev Test Map — Inspect All Updated Models",
                                "Carte de test Dev — Inspecter tous les modèles",
                                "Mapa de pruebas Dev — Inspeccionar modelos",
                                "Mappa di test Dev — Ispeziona i modelli",
                                "Dev-Testkarte — Alle neuen Modelle ansehen",
                            ))
                            .font(semibold(21.0))
                            .color(p.ink),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Here you can take a close look at all the updated models alongside the game's most frequently used props (crates, barrels, cages, gems, powerup cans, Shock Rocket, and characters) lined up on a BeamNG-style 1 m measurement grid with a 4 m height ruler wall. Toggle Updated Models (M) or Classic 2003 (F1) live to compare.",
                                "Examinez de près tous les modèles modernisés ainsi que les objets clés du jeu (caisses, tonneaux, cages, joyaux, bidons de pouvoir, Roquette et personnages) sur une grille de mesure 1 m avec règle murale de 4 m. Basculez Modèles modernisés (M) ou Classique 2003 (F1) en direct pour comparer.",
                                "Observa de cerca todos los modelos actualizados junto con los objetos más comunes del juego (cajas, barriles, jaulas, gemas, latas de poder, Cohete y personajes) sobre una cuadrícula de 1 m con muro medidor de 4 m. Alterna Modelos actualizados (M) o Clásico 2003 (F1) en vivo.",
                                "Esamina da vicino tutti i modelli aggiornati insieme agli oggetti principali del gioco (casse, barili, gabbie, gemme, lattine potenziamento, Razzo e personaggi) su una griglia da 1 m con parete metrica da 4 m. Attiva/disattiva Modelli aggiornati (M) o Classico 2003 (F1) dal vivo.",
                                "Betrachte alle aktualisierten Modelle samt wichtiger Spielobjekte (Kisten, Fässer, Käfige, Edelsteine, Powerup-Dosen, Schockrakete und Charaktere) auf einem 1-m-Messraster mit 4-m-Messwand. Schalte Neue Modelle (M) oder Klassisch 2003 (F1) live zum Vergleich um.",
                            ))
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(8.0);
                        let built_in_line = match lang {
                            Language::English => format!("Built-in upgraded: Shock Rocket · Cutscene Rocket (6-part) · 5× Conserve Powerup Cans · 3× Faceted Gems · Roundflask Crate  ·  Custom .obj overrides: {override_count}"),
                            Language::French => format!("Améliorés intégrés : Roquette · Roquette cinématique (6 pièces) · 5× Bidons de pouvoir · 3× Joyaux facettés · Caisse flacon  ·  Remplacements .obj : {override_count}"),
                            Language::Spanish => format!("Mejoras integradas: Cohete · Cohete cinemática (6 piezas) · 5× Latas de poder · 3× Gemas facetadas · Caja frasco  ·  Archivos .obj propios: {override_count}"),
                            Language::Italian => format!("Migliorati inclusi: Razzo · Razzo filmato (6 parti) · 5× Lattine potenziamento · 3× Gemme sfaccettate · Cassa fiasca  ·  Sostituzioni .obj: {override_count}"),
                            Language::German => format!("Integriert überarbeitet: Schockrakete · Film-Rakete (6-teilig) · 5× Powerup-Dosen · 3× Facettierte Edelsteine · Rundflaschen-Kiste  ·  Eigene .obj-Dateien: {override_count}"),
                        };
                        ui.label(egui::RichText::new(built_in_line).font(semibold(12.5)).color(p.emerald));
                        ui.add_space(12.0);
                        let launch_resp = ui.add_enabled(
                            ready,
                            egui::Button::new(
                                egui::RichText::new(t(
                                    lang,
                                    "Launch Dev Test Map",
                                    "Lancer la carte de test Dev",
                                    "Abrir mapa de pruebas Dev",
                                    "Avvia mappa di test Dev",
                                    "Dev-Testkarte starten",
                                ))
                                .font(semibold(15.5))
                                .color(if ready { p.on_accent } else { p.ink_muted }),
                            )
                            .fill(if ready { p.accent } else { p.recessed })
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(8.0)
                            .min_size(egui::vec2(220.0, 38.0)),
                        );
                        if (f_play.apply_ring(ui, &launch_resp) && ready) || launch_resp.clicked() {
                            actions.push(Action::OpenDevTestMap);
                        }
                    });

                // 2. Model Replacement Pipeline (`rework/meshes/`)
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        let inner_w = (row_w - 40.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "3D Model Replacement Pipeline (.obj)",
                                    "Remplacement de modèles 3D (.obj)",
                                    "Sustitución de modelos 3D (.obj)",
                                    "Sostituzione modelli 3D (.obj)",
                                    "3D-Modell-Ersatzpipeline (.obj)",
                                ))
                                .font(semibold(18.5))
                                .color(p.ink),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let ov_text = match lang {
                                    Language::English => format!("{override_count} active override(s)"),
                                    Language::French => format!("{override_count} remplacement(s) actif(s)"),
                                    Language::Spanish => format!("{override_count} reemplazo(s) activo(s)"),
                                    Language::Italian => format!("{override_count} sostituzioni attive"),
                                    Language::German => format!("{override_count} aktive Ersetzung(en)"),
                                };
                                ui.label(
                                    egui::RichText::new(ov_text)
                                        .font(semibold(12.5))
                                        .color(if override_count > 0 { p.emerald } else { p.ink_muted }),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Export original meshes by deterministic content hash into rework/meshes/exported/, edit them in Blender/Sculta, and place finished <name>_<hash8>.obj files inside rework/meshes/ to upgrade every instance across all levels automatically (with K-NN skin-weight & vertex-lighting transfer).",
                                "Exportez les maillages originaux par hachage dans rework/meshes/exported/, modifiez-les dans Blender et placez les fichiers <nom>_<hash8>.obj dans rework/meshes/ pour mettre à jour chaque instance automatiquement (avec transfert de skinning et d'éclairage).",
                                "Exporta mallas originales por hash en rework/meshes/exported/, edítalas en Blender y coloca los archivos <nombre>_<hash8>.obj en rework/meshes/ para mejorar cada instancia en todos los niveles automáticamente.",
                                "Esporta le mesh originali tramite hash in rework/meshes/exported/, modificale in Blender e inserisci i file <nome>_<hash8>.obj in rework/meshes/ per aggiornare automaticamente ogni istanza in tutti i livelli.",
                                "Exportiere Original-Meshes per Hash nach rework/meshes/exported/, bearbeite sie in Blender und lege fertige <name>_<hash8>.obj-Dateien in rework/meshes/ ab, um alle Instanzen levelübergreifend automatisch zu ersetzen.",
                            ))
                            .font(body(13.0))
                            .color(p.ink_muted),
                        );
                        ui.add_space(10.0);
                        let exporting = self.mesh_export_rx.is_some();
                        ui.horizontal_wrapped(|ui| {
                            let f_ew = if ready && !exporting { nav.slot() } else { SlotFocus::disabled() };
                            nav.horizontal_step(f_ew, false, true);
                            let r_ew = ui.add_enabled(
                                ready && !exporting,
                                egui::Button::new(if exporting {
                                    t(lang, "Exporting…", "Exportation…", "Exportando…", "Esportazione…", "Exportiere…")
                                } else {
                                    t(lang, "Export Wood_10 Meshes", "Exporter Wood_10", "Exportar Wood_10", "Esporta Wood_10", "Wood_10 exportieren")
                                }),
                            );
                            if (f_ew.apply_ring(ui, &r_ew) && ready && !exporting) || r_ew.clicked() {
                                if let Ok(d) = data {
                                    self.start_mesh_export(d, settings.rework(), "Wood_10");
                                }
                            }
                            let f_ea = if ready && !exporting { nav.slot() } else { SlotFocus::disabled() };
                            nav.horizontal_step(f_ea, true, true);
                            let r_ea = ui.add_enabled(
                                ready && !exporting,
                                egui::Button::new(t(
                                    lang,
                                    "Export All 61 Levels",
                                    "Exporter les 61 niveaux",
                                    "Exportar los 61 niveles",
                                    "Esporta tutti i 61 livelli",
                                    "Alle 61 Level exportieren",
                                )),
                            );
                            if (f_ea.apply_ring(ui, &r_ea) && ready && !exporting) || r_ea.clicked() {
                                if let Ok(d) = data {
                                    self.start_mesh_export(d, settings.rework(), "all");
                                }
                            }
                            let f_om = nav.slot();
                            nav.horizontal_step(f_om, true, true);
                            let r_om = ui.button(t(
                                lang,
                                "Open Meshes Folder",
                                "Ouvrir le dossier Meshes",
                                "Abrir carpeta Meshes",
                                "Apri cartella Meshes",
                                "Meshes-Ordner öffnen",
                            ));
                            if f_om.apply_ring(ui, &r_om) || r_om.clicked() {
                                let dir = settings.rework().meshes_dir();
                                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| textures::open_path(&dir)) {
                                    log::warn!("could not open {}: {e}", dir.display());
                                }
                            }
                            let f_rf = nav.slot();
                            nav.horizontal_step(f_rf, true, false);
                            let r_rf = ui.button(t(lang, "Rescan", "Actualiser", "Reescanear", "Riscansiona", "Neu scannen"));
                            if f_rf.apply_ring(ui, &r_rf) || r_rf.clicked() {
                                self.mesh_override_count = None;
                            }
                        });
                        if let Some(note) = &self.mesh_export_note {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(note.format(lang)).font(body(13.0)).color(p.accent));
                        }
                    });

                // 3. Texture & Font Replacement Pipeline
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        let inner_w = (row_w - 40.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Texture & Font Replacement Pipeline",
                                "Remplacement des textures et polices",
                                "Sustitución de texturas y fuentes",
                                "Sostituzione texture e font",
                                "Textur- & Schrift-Ersatzpipeline",
                            ))
                            .font(semibold(18.5))
                            .color(p.ink),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Browse every game texture archive, export PNG templates for painting/upscaling, preview live hot-reloaded texture packs, and customize UI/HUD typography via TrueType or OpenType files.",
                                "Parcourez toutes les archives de textures, exportez des modèles PNG pour retouche/upscaling, prévisualisez vos packs en direct et personnalisez les polices TrueType/OpenType.",
                                "Explora todos los archivos de texturas, exporta plantillas PNG para editar o escalar, previsualiza packs en vivo y personaliza las fuentes TrueType u OpenType.",
                                "Sfoglia tutti gli archivi texture, esporta modelli PNG per modifica o upscaling, visualizza pacchetti in tempo reale e personalizza i font TrueType o OpenType.",
                                "Durchsuche alle Texturarchive, exportiere PNG-Vorlagen, betrachte Texturpakete mit Live-Reload und passe UI-/HUD-Schriften via TrueType oder OpenType an.",
                            ))
                            .font(body(13.0))
                            .color(p.ink_muted),
                        );
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let f_tx = if ready { nav.slot() } else { SlotFocus::disabled() };
                            nav.horizontal_step(f_tx, false, true);
                            let r_tx = ui.add_enabled(
                                ready,
                                egui::Button::new(
                                    egui::RichText::new(t(
                                        lang,
                                        "Open Texture Studio",
                                        "Ouvrir le studio textures",
                                        "Abrir estudio de texturas",
                                        "Apri studio texture",
                                        "Textur-Studio öffnen",
                                    ))
                                    .font(semibold(14.0))
                                    .color(if ready { p.on_accent } else { p.ink_muted }),
                                )
                                .fill(if ready { p.accent } else { p.recessed })
                                .stroke(egui::Stroke::NONE),
                            );
                            if (f_tx.apply_ring(ui, &r_tx) && ready) || r_tx.clicked() {
                                if let Ok(d) = data {
                                    self.textures.get_or_insert_with(|| textures::TextureViewer::new(d, assets.clone()));
                                }
                                self.page = Page::Textures;
                            }
                            let f_fn = nav.slot();
                            nav.horizontal_step(f_fn, true, false);
                            let r_fn = ui.button(t(
                                lang,
                                "Open Custom Fonts",
                                "Polices personnalisées",
                                "Fuentes personalizadas",
                                "Font personalizzati",
                                "Eigene Schriften öffnen",
                            ));
                            if f_fn.apply_ring(ui, &r_fn) || r_fn.clicked() {
                                self.page = Page::Fonts;
                            }
                        });
                    });

                // 4. Shared Mods & Rework Folder Configuration
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        let inner_w = (row_w - 40.0).max(260.0);
                        ui.set_width(inner_w);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Rework & Mods Root Folder",
                                "Dossier racine Rework & Mods",
                                "Carpeta raíz de Rework y Mods",
                                "Cartella principale Rework e Mod",
                                "Rework- & Mods-Hauptordner",
                            ))
                            .font(semibold(17.5))
                            .color(p.ink),
                        );
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Holds custom HD textures, meshes/, materials.toml, and fonts/. Automatically uses a rework/ folder next to the game if present.",
                                "Contient vos textures HD, meshes/, materials.toml et fonts/. Utilise automatiquement un dossier rework/ à côté du jeu s'il existe.",
                                "Contiene texturas HD, meshes/, materials.toml y fonts/. Usa automáticamente una carpeta rework/ junto al juego si existe.",
                                "Contiene texture HD, meshes/, materials.toml e fonts/. Usa automaticamente una cartella rework/ accanto al gioco se presente.",
                                "Enthält HD-Texturen, meshes/, materials.toml und fonts/. Nutzt automatisch einen rework/-Ordner neben dem Spiel, falls vorhanden.",
                            ))
                            .font(body(13.0))
                            .color(p.ink_muted),
                        );
                        ui.add_space(8.0);
                        ui.add(egui::TextEdit::singleline(&mut self.rework_edit).desired_width(inner_w - 8.0));
                        ui.add_space(8.0);
                        let picking = self.browse_rx.is_some();
                        ui.horizontal_wrapped(|ui| {
                            let has_reset = settings.rework_dir.is_some();
                            let edit = self.rework_edit.trim();
                            let f_ra = nav.slot();
                            nav.horizontal_step(f_ra, false, true);
                            let r_ra = ui.button(t(
                                lang,
                                "Apply Folder",
                                "Appliquer",
                                "Aplicar carpeta",
                                "Applica cartella",
                                "Ordner übernehmen",
                            ));
                            if (f_ra.apply_ring(ui, &r_ra) || r_ra.clicked()) && !edit.is_empty() {
                                let p = PathBuf::from(edit);
                                settings.rework_dir = (p != crate::rework::Rework::default_root()).then_some(p);
                                self.mesh_override_count = None;
                                actions.push(Action::ReloadData);
                            }
                            let f_rb = nav.slot();
                            nav.horizontal_step(f_rb, true, true);
                            let r_rb = ui.add_enabled(
                                !picking,
                                egui::Button::new(t(lang, "Browse…", "Parcourir…", "Examinar…", "Sfoglia…", "Durchsuchen…")),
                            );
                            if (f_rb.apply_ring(ui, &r_rb) && !picking) || r_rb.clicked() {
                                let initial = (!self.rework_edit.trim().is_empty()).then(|| PathBuf::from(self.rework_edit.trim()));
                                self.start_folder_browse(
                                    BrowseTarget::ReworkFolder,
                                    t(
                                        lang,
                                        "Select Mods & Rework folder",
                                        "Sélectionnez le dossier Mods & Rework",
                                        "Selecciona la carpeta Mods y Rework",
                                        "Seleziona la cartella Mod e Rework",
                                        "Mods- & Rework-Ordner auswählen",
                                    ),
                                    initial,
                                );
                            }
                            let f_ro = nav.slot();
                            nav.horizontal_step(f_ro, true, has_reset);
                            let r_ro = ui.button(t(
                                lang,
                                "Open Folder",
                                "Ouvrir le dossier",
                                "Abrir carpeta",
                                "Apri cartella",
                                "Ordner öffnen",
                            ));
                            if f_ro.apply_ring(ui, &r_ro) || r_ro.clicked() {
                                let root = settings.rework().root().to_path_buf();
                                if let Err(e) = std::fs::create_dir_all(&root).and_then(|_| textures::open_path(&root)) {
                                    log::warn!("could not open {}: {e}", root.display());
                                }
                            }
                            if has_reset {
                                let f_rr = nav.slot();
                                nav.horizontal_step(f_rr, true, false);
                                let r_rr = ui.button(t(
                                    lang,
                                    "Reset Default",
                                    "Réinitialiser",
                                    "Restablecer",
                                    "Ripristina",
                                    "Zurücksetzen",
                                ));
                                if f_rr.apply_ring(ui, &r_rr) || r_rr.clicked() {
                                    settings.rework_dir = None;
                                    self.rework_edit = settings.rework().root().display().to_string();
                                    self.mesh_override_count = None;
                                    actions.push(Action::ReloadData);
                                }
                            }
                        });
                    });
                });
            });

        self.dev_item_count = nav.count.max(1);
        if nav.apply_horizontal_jump(&mut self.dev_focus, self.dev_item_count) {
            ui.ctx().request_repaint();
        }
        if self.dev_focus >= self.dev_item_count {
            self.dev_focus = self.dev_item_count - 1;
        }
    }

    fn start_mesh_export(&mut self, data: &GameData, rework: crate::rework::Rework, target: &'static str) {
        if self.mesh_export_rx.is_some() {
            return;
        }
        let gd = data.clone();
        let (tx, rx) = mpsc::channel();
        self.mesh_export_note = Some(MeshExportNote::Exporting(target));
        std::thread::Builder::new()
            .name("mesh-exporter".into())
            .spawn(move || {
                let res = crate::rework_mesh::export_level_meshes(&gd, &rework, target);
                let _ = tx.send(res);
            })
            .ok();
        self.mesh_export_rx = Some(rx);
    }

    fn fonts_page(&mut self, ui: &mut egui::Ui, assets: &Assets, lang: Language) {
        let p = current();
        let dir = assets.rework.fonts_dir();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(t(
                    lang,
                    "Custom Fonts",
                    "Polices personnalisées",
                    "Fuentes personalizadas",
                    "Font personalizzati",
                    "Eigene Schriften",
                ))
                .font(display(36.0))
                .color(p.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(t(lang, "Back to Dev", "Retour à Dev", "Volver a Dev", "Torna a Dev", "Zurück zu Dev"))
                    .clicked()
                {
                    self.page = Page::Dev;
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(t(
                lang,
                "Drop a TrueType (.ttf) or OpenType (.otf) file named after any role into the fonts folder to replace it live.",
                "Déposez un fichier TrueType (.ttf) ou OpenType (.otf) nommé d'après un rôle dans le dossier fonts pour le remplacer en direct.",
                "Coloca un archivo TrueType (.ttf) u OpenType (.otf) con el nombre del rol en la carpeta fonts para reemplazarlo en vivo.",
                "Inserisci un file TrueType (.ttf) o OpenType (.otf) con il nome del ruolo nella cartella fonts per sostituirlo dal vivo.",
                "Lege eine TrueType- (.ttf) oder OpenType-Datei (.otf) mit dem Namen einer Rolle im Ordner fonts ab, um sie live zu ersetzen.",
            ))
            .font(body(14.0))
            .color(p.ink_muted),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .button(t(
                    lang,
                    "Open Fonts Folder",
                    "Ouvrir le dossier Polices",
                    "Abrir carpeta Fuentes",
                    "Apri cartella Font",
                    "Schriften-Ordner öffnen",
                ))
                .clicked()
            {
                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| textures::open_path(&dir)) {
                    log::warn!("could not open {}: {e}", dir.display());
                }
            }
            ui.add(egui::Label::new(egui::RichText::new(textures::pretty_path(&dir)).color(p.ink_muted).font(body(13.5))).truncate());
        });
        for e in &assets.fonts.errors {
            let err_msg = match lang {
                Language::English => format!("Could not load font (using built-in): {e}"),
                Language::French => format!("Impossible de charger la police (police intégrée utilisée) : {e}"),
                Language::Spanish => format!("No se pudo cargar la fuente (usando la integrada): {e}"),
                Language::Italian => format!("Impossibile caricare il font (in uso quello integrato): {e}"),
                Language::German => format!("Schrift konnte nicht geladen werden (Standard verwendet): {e}"),
            };
            ui.colored_label(p.berry, err_msg);
        }
        ui.add_space(10.0);
        egui::ScrollArea::vertical().id_salt("fonts").auto_shrink([false, false]).show(ui, |ui| {
            scroll_safe_frame().show(ui, |ui| {
            ui.set_width((ui.available_width() - 16.0).max(240.0));
            ui.spacing_mut().item_spacing.y = 3.0;
            for role in Role::ALL {
                let font = assets.fonts.get(role);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(font_role_label(role, lang)).font(semibold(17.0)).color(p.ink));
                    let (source, color) = match &font.source {
                        Source::BuiltIn(name) => (
                            format!(
                                "{name} ({}) · fonts/{}.ttf {} .otf",
                                t(lang, "built-in", "intégrée", "integrada", "integrato", "integriert"),
                                role.key(),
                                t(lang, "or", "ou", "o", "o", "oder"),
                            ),
                            p.ink_muted,
                        ),
                        Source::File(path) => (format!("fonts/{}", path.file_name().unwrap_or_default().to_string_lossy()), p.accent),
                    };
                    ui.add(egui::Label::new(egui::RichText::new(source).color(color).font(body(13.5))).truncate());
                });
                ui.label(egui::RichText::new(font_role_about(role, lang)).color(p.ink_muted).font(body(13.5)));
                ui.add(egui::Label::new(egui::RichText::new(font_role_sample(role, lang)).font(role_font(role, 24.0)).color(p.ink)).truncate());
                ui.add_space(12.0);
            }
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn options(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        dlss_available: bool,
        pad: GamepadFrame,
        page_nav: PageNav,
        controller_name: Option<&str>,
    ) -> Option<Action> {
        let lang = settings.language;
        let p = current();
        let mut action = None;
        let panel_w = ui.max_rect().width().min(860.0);
        ui.set_max_width(panel_w);
        ui.add_space(8.0);

        let pad_kind = pad.kind;
        let count = self.options_item_count.max(1);
        if self.options_focus >= count {
            self.options_focus = count - 1;
        }
        let mut moved = false;
        if self.rebinding_action.is_none() {
            if page_nav.down {
                self.options_focus = (self.options_focus + 1) % count;
                moved = true;
            }
            if page_nav.up {
                self.options_focus = (self.options_focus + count - 1) % count;
                moved = true;
            }
        }
        let mut nav = RowNav::new(
            self.options_focus,
            page_nav.show_focus && self.rebinding_action.is_none(),
            moved,
            self.rebinding_action.is_none() && page_nav.left,
            self.rebinding_action.is_none() && page_nav.right,
            self.rebinding_action.is_none() && page_nav.activate,
        );

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if pad.connected {
                let lb = match pad_kind {
                    ControllerKind::PlayStation => "L1",
                    ControllerKind::Nintendo => "L",
                    _ => "LB",
                };
                bumper_badge(ui, lb);
                ui.add_space(6.0);
            }
            for i in 0..5 {
                let name = i18n::options_tab_label(i, lang);
                let sel = self.options_tab == i;
                let text = egui::RichText::new(name).font(display(24.0)).color(if sel { p.ink } else { p.ink_muted });
                let resp = ui.add(egui::Button::new(text).frame(false));
                if sel {
                    let r = resp.rect;
                    ui.painter().rect_filled(
                        Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.max.y), Pos2::new(r.max.x - 2.0, r.max.y + 3.0)),
                        2.0,
                        p.accent,
                    );
                }
                if resp.clicked() {
                    self.options_tab = i;
                    self.options_focus = 0;
                }
                ui.add_space(10.0);
            }
            if pad.connected {
                let rb = match pad_kind {
                    ControllerKind::PlayStation => "R1",
                    ControllerKind::Nintendo => "R",
                    _ => "RB",
                };
                bumper_badge(ui, rb);
            }
        });
        ui.add_space(14.0);

        let before = settings.clone();
        match self.options_tab {
            0 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_display_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        scroll_safe_frame().show(ui, |ui| {
                        let row_w = (panel_w - 32.0).max(300.0);
                        ui.set_width(row_w);
                        let lang_note = match settings.language {
                            Language::English => format!("Subtitles, menus, and spoken voices ({}).", settings.language.label()),
                            Language::French => format!("Sous-titres, menus et voix ({}).", settings.language.label()),
                            Language::Spanish => format!("Subtítulos, menús y voces ({}).", settings.language.label()),
                            Language::Italian => format!("Sottotitoli, menu e voci ({}).", settings.language.label()),
                            Language::German => format!("Untertitel, Menüs und Sprachausgabe ({}).", settings.language.label()),
                        };
                        let f = nav.slot();
                        let langs = [
                            ("EN", Language::English),
                            ("FR", Language::French),
                            ("ES", Language::Spanish),
                            ("IT", Language::Italian),
                            ("DE", Language::German),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = langs.map(|(_, v)| v);
                            cycle_option(&mut settings.language, &vals, d);
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(settings.language, "Language", "Langue", "Idioma", "Lingua", "Sprache"),
                            &lang_note,
                            f,
                            |ui| {
                                segmented(ui, &mut settings.language, &langs);
                            },
                        );

                        // Live-refresh `lang` immediately if the player just clicked a new language pill.
                        let lang = settings.language;

                        let f = nav.slot();
                        let themes = [
                            (i18n::theme_label(ThemeMode::System, lang), ThemeMode::System),
                            (i18n::theme_label(ThemeMode::Light, lang), ThemeMode::Light),
                            (i18n::theme_label(ThemeMode::Dark, lang), ThemeMode::Dark),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = themes.map(|(_, v)| v);
                            cycle_option(&mut settings.display.theme, &vals, d);
                        }
                        let theme_note = match settings.display.theme {
                            ThemeMode::System => {
                                if is_dark() {
                                    t(
                                        lang,
                                        "Follows system preference (currently Dark).",
                                        "Suit le thème du système (actuellement Sombre).",
                                        "Sigue la preferencia del sistema (actual: Oscuro).",
                                        "Segue il tema di sistema (attuale: Scuro).",
                                        "Folgt dem Systemdesign (aktuell: Dunkel).",
                                    )
                                } else {
                                    t(
                                        lang,
                                        "Follows system preference (currently Light).",
                                        "Suit le thème du système (actuellement Clair).",
                                        "Sigue la preferencia del sistema (actual: Claro).",
                                        "Segue il tema di sistema (attuale: Chiaro).",
                                        "Folgt dem Systemdesign (aktuell: Hell).",
                                    )
                                }
                            }
                            ThemeMode::Light => t(
                                lang,
                                "Light theme for menus and dialogs.",
                                "Thème clair pour les menus et fenêtres.",
                                "Tema claro para menús y diálogos.",
                                "Tema chiaro per menu e finestre.",
                                "Helles Design für Menüs und Dialoge.",
                            ),
                            ThemeMode::Dark => t(
                                lang,
                                "Dark theme for menus and dialogs.",
                                "Thème sombre pour les menus et fenêtres.",
                                "Tema oscuro para menús y diálogos.",
                                "Tema scuro per menu e finestre.",
                                "Dunkles Design für Menüs und Dialoge.",
                            ),
                        };
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "UI theme", "Thème de l'interface", "Tema de interfaz", "Tema interfaccia", "Menü-Design"),
                            theme_note,
                            f,
                            |ui| {
                                segmented(ui, &mut settings.display.theme, &themes);
                            },
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.fullscreen = !settings.display.fullscreen;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Fullscreen", "Plein écran", "Pantalla completa", "Schermo intero", "Vollbild"),
                            t(
                                lang,
                                "Borderless fullscreen at your desktop resolution.",
                                "Plein écran sans bordure à la résolution du bureau.",
                                "Pantalla completa sin bordes a la resolución del escritorio.",
                                "Schermo intero senza bordi alla risoluzione del desktop.",
                                "Randloses Vollbild in Desktop-Auflösung.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.fullscreen, lang);
                            },
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.vsync = !settings.display.vsync;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Vertical sync", "Synchronisation verticale", "Sincronización vertical", "Sincronia verticale", "Vertikale Synchronisation"),
                            t(
                                lang,
                                "Match frame rate to your display to prevent tearing.",
                                "Adapte la fréquence à l'écran pour éviter le déchirement.",
                                "Ajusta los FPS al monitor para evitar tearing.",
                                "Sincronizza gli FPS al monitor per evitare il tearing.",
                                "Synchronisiert die Bildrate mit dem Monitor gegen Tearing.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.vsync, lang);
                            },
                        );

                        let fps_enabled = !settings.display.vsync;
                        let f = if fps_enabled { nav.slot() } else { SlotFocus::disabled() };
                        let fps_opts = [
                            (i18n::fps_cap_label(FpsCap::Off, lang), FpsCap::Off),
                            (i18n::fps_cap_label(FpsCap::Fps60, lang), FpsCap::Fps60),
                            (i18n::fps_cap_label(FpsCap::Fps120, lang), FpsCap::Fps120),
                            (i18n::fps_cap_label(FpsCap::Fps144, lang), FpsCap::Fps144),
                            (i18n::fps_cap_label(FpsCap::Fps240, lang), FpsCap::Fps240),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = fps_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.fps_cap, &vals, d);
                        }
                        ui.add_enabled_ui(fps_enabled, |ui| {
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "FPS limit", "Limite d'IPS", "Límite de FPS", "Limite FPS", "FPS-Limit"),
                                t(
                                    lang,
                                    "Frame-rate cap when VSync is off (menu caps at 120).",
                                    "Plafond d'images sans VSync (menus limités à 120).",
                                    "Tope de FPS con VSync desactivado (menús a 120).",
                                    "Limite FPS senza VSync (menu limitati a 120).",
                                    "Bildratenlimit ohne VSync (Menü maximal 120).",
                                ),
                                f,
                                |ui| {
                                    segmented(ui, &mut settings.display.fps_cap, &fps_opts);
                                },
                            );
                        });

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.display.fov_deg, d * 5.0, 50.0, 105.0);
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Field of view", "Champ de vision", "Campo de visión", "Campo visivo", "Sichtfeld (FOV)"),
                            t(
                                lang,
                                "Gameplay vertical camera FOV (default 65°).",
                                "Champ de vision vertical en jeu (65° par défaut).",
                                "Campo de visión vertical de la cámara (65° por defecto).",
                                "Campo visivo verticale della telecamera (predefinito 65°).",
                                "Vertikales Kamera-Sichtfeld im Spiel (Standard 65°).",
                            ),
                            f,
                            |ui| {
                                ui.add(egui::Slider::new(&mut settings.display.fov_deg, 50.0..=105.0).show_value(false));
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(format!("{:>3}°", settings.display.fov_deg.round() as i32))
                                        .font(semibold(13.5))
                                        .color(if f.highlight { p.accent } else { p.ink_muted }),
                                );
                            },
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.show_fps = !settings.display.show_fps;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Framerate counter", "Compteur d'IPS", "Contador de FPS", "Contatore FPS", "FPS-Anzeige"),
                            t(
                                lang,
                                "Show FPS and frame time in the top-right (F3).",
                                "Afficher les IPS et le temps d'image en haut à droite (F3).",
                                "Muestra FPS y tiempo de fotograma arriba a la derecha (F3).",
                                "Mostra FPS e frame time in alto a destra (F3).",
                                "Zeigt FPS und Framezeit oben rechts an (F3).",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.show_fps, lang);
                            },
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.show_perf_graph = !settings.display.show_perf_graph;
                            if settings.display.show_perf_graph {
                                settings.display.show_fps = true;
                            }
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Performance graph", "Graphe de performances", "Gráfico de rendimiento", "Grafico prestazioni", "Leistungsgraph"),
                            t(
                                lang,
                                "Rolling 64-frame frametime graph, 1% low, and GPU/DLSS info (Shift+F3).",
                                "Graphe sur 64 images, 1 % bas et infos GPU/DLSS (Maj+F3).",
                                "Gráfico de 64 fotogramas, 1% bajo e info GPU/DLSS (Mayús+F3).",
                                "Grafico 64 frame, 1% low e info GPU/DLSS (Maiusc+F3).",
                                "64-Frame-Frametimegraph, 1%-Low und GPU-/DLSS-Infos (Shift+F3).",
                            ),
                            f,
                            |ui| {
                                if toggle_with_label(ui, &mut settings.display.show_perf_graph, lang).changed()
                                    && settings.display.show_perf_graph
                                {
                                    settings.display.show_fps = true;
                                }
                            },
                        );

                        let f = nav.slot();
                        let sz_opts = [
                            (i18n::hud_safe_zone_label(HudSafeZone::Edge, lang), HudSafeZone::Edge),
                            (i18n::hud_safe_zone_label(HudSafeZone::Ultrawide21x9, lang), HudSafeZone::Ultrawide21x9),
                            (i18n::hud_safe_zone_label(HudSafeZone::Standard16x9, lang), HudSafeZone::Standard16x9),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = sz_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.hud_safe_zone, &vals, d);
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "HUD safe zone", "Zone sûre du HUD", "Zona segura del HUD", "Area sicura HUD", "HUD-Randzone"),
                            t(
                                lang,
                                "Keep HUD elements centered inside 21:9 or 16:9 on ultrawide monitors.",
                                "Centre le HUD dans un cadre 21:9 ou 16:9 sur écrans ultra-larges.",
                                "Centra el HUD en un marco 21:9 o 16:9 en monitores ultrapanorámicos.",
                                "Centra l'HUD in un riquadro 21:9 o 16:9 su monitor ultrawide.",
                                "Hält HUD-Elemente auf Ultrawide-Monitoren innerhalb von 21:9 oder 16:9.",
                            ),
                            f,
                            |ui| {
                                segmented(ui, &mut settings.display.hud_safe_zone, &sz_opts);
                            },
                        );

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.display.brightness, d * 0.05, 0.60, 1.50);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Brightness", "Luminosité", "Brillo", "Luminosità", "Helligkeit"),
                            t(
                                lang,
                                "Display gamma calibration (default 100%).",
                                "Calibrage gamma de l'affichage (100 % par défaut).",
                                "Calibración gamma de la pantalla (100% por defecto).",
                                "Calibrazione gamma dello schermo (predefinito 100%).",
                                "Gamma-Kalibrierung der Anzeige (Standard 100%).",
                            ),
                            &mut settings.display.brightness,
                            0.60..=1.50,
                            f,
                        );

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.display.contrast, d * 0.05, 0.75, 1.35);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Contrast", "Contraste", "Contraste", "Contrasto", "Kontrast"),
                            t(
                                lang,
                                "Display contrast calibration (default 100%).",
                                "Calibrage du contraste de l'image (100 % par défaut).",
                                "Calibración del contraste de imagen (100% por defecto).",
                                "Calibrazione del contrasto immagine (predefinito 100%).",
                                "Kontrastkalibrierung des Bildes (Standard 100%).",
                            ),
                            &mut settings.display.contrast,
                            0.75..=1.35,
                            f,
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.pause_on_focus_loss = !settings.display.pause_on_focus_loss;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Auto-pause on focus loss", "Pause hors fenêtre", "Pausar al cambiar ventana", "Pausa fuori focus", "Auto-Pause bei Fokusverlust"),
                            t(
                                lang,
                                "Automatically pause gameplay when Alt-Tabbing to another window.",
                                "Met le jeu en pause automatiquement lorsque la fenêtre perd le focus.",
                                "Pausa la partida automáticamente al cambiar a otra ventana.",
                                "Mette automaticamente in pausa quando la finestra perde il focus.",
                                "Pausiert das Spiel automatisch beim Wechseln zu einem anderen Fenster.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.pause_on_focus_loss, lang);
                            },
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.speedrun_hud = !settings.display.speedrun_hud;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Speedrun / Score-Attack HUD", "HUD Speedrun / Score", "HUD Speedrun / Puntos", "HUD Speedrun / Punti", "Speedrun- / Punkte-HUD"),
                            t(
                                lang,
                                "Show live Stage & Campaign IGT timers and Combo Timer decay bar.",
                                "Affiche les chronos niveau/campagne et la barre de combo en direct.",
                                "Muestra cronómetros de fase/campaña y barra de combo en vivo.",
                                "Mostra timer livello/campagna e barra combo dal vivo.",
                                "Zeigt Live-Level-/Kampagnenzeit sowie die Kombo-Timer-Leiste an.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.speedrun_hud, lang);
                            },
                        );

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.display.camera_distance, d * 0.05, 0.75, 1.45);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Camera distance", "Distance caméra", "Distancia de cámara", "Distanza telecamera", "Kameraabstand"),
                            t(
                                lang,
                                "Third-person follow camera pullback multiplier (default 100%).",
                                "Recul de la caméra à la 3e personne (100 % par défaut).",
                                "Distancia de la cámara en 3.ª persona (100% por defecto).",
                                "Distanza della telecamera in 3ª persona (predefinito 100%).",
                                "Abstand der Third-Person-Kamera (Standard 100%).",
                            ),
                            &mut settings.display.camera_distance,
                            0.75..=1.45,
                            f,
                        );

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.camera_auto_center = !settings.display.camera_auto_center;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Camera auto-center", "Recentrage auto caméra", "Autocentrado de cámara", "Centratura auto camera", "Kamera-Autozentrierung"),
                            t(
                                lang,
                                "Gently swing the follow camera behind Rayman while running.",
                                "Replace doucement la caméra derrière Rayman pendant la course.",
                                "Gira suavemente la cámara detrás de Rayman al correr.",
                                "Ruota dolcemente la telecamera dietro Rayman mentre corri.",
                                "Schwenkt die Kamera beim Laufen sanft hinter Rayman.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.camera_auto_center, lang);
                            },
                        );

                        let f = nav.slot();
                        let sizes = menu_size_options(lang);
                        let mut size = sizes
                            .iter()
                            .map(|(_, v)| *v)
                            .min_by(|a, b| (a - settings.display.ui_scale).abs().total_cmp(&(b - settings.display.ui_scale).abs()))
                            .unwrap_or(1.0);
                        if let Some(d) = f.cycle_delta() {
                            let vals = sizes.map(|(_, v)| v);
                            if cycle_option(&mut size, &vals, d) {
                                settings.display.ui_scale = size;
                            }
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Interface scale", "Échelle de l'interface", "Escala de interfaz", "Scala interfaccia", "UI-Skalierung"),
                            t(
                                lang,
                                "Overall size of menus and text.",
                                "Taille globale des menus et du texte.",
                                "Tamaño general de menús y textos.",
                                "Dimensione generale di menu e testi.",
                                "Allgemeine Größe von Menüs und Text.",
                            ),
                            f,
                            |ui| {
                                if segmented(ui, &mut size, &sizes).changed() {
                                    settings.display.ui_scale = size;
                                }
                            },
                        );
                        });
                    });
            }
            1 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_graphics_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        scroll_safe_frame().show(ui, |ui| {
                        let row_w = (panel_w - 32.0).max(300.0);
                        ui.set_width(row_w);

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.classic_graphics = !settings.display.classic_graphics;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(
                                lang,
                                "Classic 2003 graphics",
                                "Graphismes Classique 2003",
                                "Gráficos Clásico 2003",
                                "Grafica Classico 2003",
                                "Klassisch-2003-Grafik",
                            ),
                            t(
                                lang,
                                "Authentic 2003 rendering. Toggle anytime in-game with F1.",
                                "Rendu authentique de 2003. Basculez en jeu avec F1.",
                                "Renderizado original de 2003. Alterna en juego con F1.",
                                "Rendering autentico del 2003. Alterna in gioco con F1.",
                                "Authentische 2003-Optik. Im Spiel jederzeit mit F1 umschaltbar.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.display.classic_graphics, lang);
                            },
                        );

                        let f = nav.slot();
                        let hud_opts = [
                            (i18n::hud_style_label(HudStyle::Auto, lang), HudStyle::Auto),
                            (i18n::hud_style_label(HudStyle::Modern, lang), HudStyle::Modern),
                            (i18n::hud_style_label(HudStyle::Classic, lang), HudStyle::Classic),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = hud_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.hud_style, &vals, d);
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "HUD style", "Style du HUD", "Estilo del HUD", "Stile HUD", "HUD-Stil"),
                            t(
                                lang,
                                "Classic 2003 or Remastered UI (toggle live in-game with F2).",
                                "Interface Classique 2003 ou Remasterisée (F2 en jeu).",
                                "Interfaz Clásico 2003 o Remasterizado (F2 en juego).",
                                "Interfaccia Classico 2003 o Rimasterizzato (F2 in gioco).",
                                "Klassisch-2003- oder Remastered-HUD (im Spiel mit F2).",
                            ),
                            f,
                            |ui| {
                                segmented(ui, &mut settings.display.hud_style, &hud_opts);
                            },
                        );

                        let dlss_note = if dlss_available {
                            t(
                                lang,
                                "AI upscaling and DLAA anti-aliasing. Off uses 4× MSAA.",
                                "Mise à l'échelle IA et DLAA. Désactivé utilise 4× MSAA.",
                                "Reescalado IA y DLAA. Desactivado usa 4× MSAA.",
                                "Upscaling IA e DLAA. Disattivo usa 4× MSAA.",
                                "KI-Upscaling und DLAA. Aus nutzt natives 4× MSAA.",
                            )
                        } else {
                            t(
                                lang,
                                "Not supported on this GPU — using native 4× MSAA.",
                                "Non pris en charge sur ce GPU — 4× MSAA natif utilisé.",
                                "No compatible con esta GPU — usando 4× MSAA nativo.",
                                "Non supportato da questa GPU — 4× MSAA nativo in uso.",
                                "Auf dieser GPU nicht unterstützt — natives 4× MSAA aktiv.",
                            )
                        };
                        let dlss_enabled = dlss_available && !settings.display.classic_graphics;
                        let f = if dlss_enabled { nav.slot() } else { SlotFocus::disabled() };
                        let dlss_opts = [
                            (dlss_pill_label(DlssMode::Off, lang), DlssMode::Off),
                            (dlss_pill_label(DlssMode::Dlaa, lang), DlssMode::Dlaa),
                            (dlss_pill_label(DlssMode::Quality, lang), DlssMode::Quality),
                            (dlss_pill_label(DlssMode::Balanced, lang), DlssMode::Balanced),
                            (dlss_pill_label(DlssMode::Performance, lang), DlssMode::Performance),
                            (dlss_pill_label(DlssMode::UltraPerformance, lang), DlssMode::UltraPerformance),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = dlss_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.dlss, &vals, d);
                        }
                        ui.add_enabled_ui(dlss_enabled, |ui| {
                            setting_row(ui, row_w, "NVIDIA DLSS", dlss_note, f, |ui| {
                                let resp = segmented(ui, &mut settings.display.dlss, &dlss_opts);
                                resp.on_hover_text(i18n::dlss_label(settings.display.dlss, lang));
                            });
                        });

                        let dlss_using = dlss_available && !settings.display.classic_graphics && settings.display.dlss.is_enabled();
                        let rs_enabled = !dlss_using;
                        let f = if rs_enabled { nav.slot() } else { SlotFocus::disabled() };
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.display.render_scale, d * 0.05, 0.50, 1.00);
                        }
                        ui.add_enabled_ui(rs_enabled, |ui| {
                            slider_setting_row(
                                ui,
                                row_w,
                                t(lang, "Render scale", "Échelle de rendu", "Escala de renderizado", "Scala di rendering", "Render-Skalierung"),
                                t(
                                    lang,
                                    "Internal 3D resolution when DLSS is off (lower boosts FPS).",
                                    "Résolution 3D interne sans DLSS (plus bas = plus d'IPS).",
                                    "Resolución 3D interna sin DLSS (menor mejora los FPS).",
                                    "Risoluzione 3D interna senza DLSS (più bassa = più FPS).",
                                    "Interne 3D-Auflösung ohne DLSS (niedriger erhöht FPS).",
                                ),
                                &mut settings.display.render_scale,
                                0.50..=1.00,
                                f,
                            );
                        });

                        let modern_enabled = !settings.display.classic_graphics;
                        ui.add_enabled_ui(modern_enabled, |ui| {
                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            let q_opts = [
                                (i18n::quality_label(GraphicsQuality::Low, lang), GraphicsQuality::Low),
                                (i18n::quality_label(GraphicsQuality::Medium, lang), GraphicsQuality::Medium),
                                (i18n::quality_label(GraphicsQuality::High, lang), GraphicsQuality::High),
                                (i18n::quality_label(GraphicsQuality::Ultra, lang), GraphicsQuality::Ultra),
                            ];
                            let mut q = settings.display.quality;
                            if let Some(d) = f.cycle_delta() {
                                let vals = q_opts.map(|(_, v)| v);
                                if cycle_option(&mut q, &vals, d) {
                                    q.apply_to(&mut settings.display);
                                }
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Graphics quality", "Qualité graphique", "Calidad gráfica", "Qualità grafica", "Grafikqualität"),
                                t(
                                    lang,
                                    "Scales AO, reflections, god rays, foliage density, and shadows.",
                                    "Ajuste l'AO, reflets, rayons lumineux, végétation et ombres.",
                                    "Ajusta AO, reflejos, rayos de luz, follaje y sombras.",
                                    "Regola AO, riflessi, raggi di luce, fogliame e ombre.",
                                    "Skaliert AO, Reflexionen, Lichtstrahlen, Vegetation und Schatten.",
                                ),
                                f,
                                |ui| {
                                    if segmented(ui, &mut q, &q_opts).changed() {
                                        q.apply_to(&mut settings.display);
                                    }
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.updated_models = !settings.display.updated_models;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Modern models", "Modèles modernes", "Modelos modernos", "Modelli moderni", "Moderne Modelle"),
                                t(
                                    lang,
                                    "Adds some reworked models, characters stay the same.",
                                    "Ajoute des modèles retravaillés, les personnages restent identiques.",
                                    "Añade modelos rehechos; los personajes se mantienen iguales.",
                                    "Aggiunge modelli rifatti, i personaggi restano invariati.",
                                    "Fügt überarbeitete Modelle hinzu, Charaktere bleiben unverändert.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.updated_models, lang);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.updated_textures = !settings.display.updated_textures;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Updated textures", "Textures améliorées", "Texturas actualizadas", "Texture aggiornate", "Aktualisierte Texturen"),
                                t(
                                    lang,
                                    "Changes some textures completely, updates others with more detail, bump, etc.",
                                    "Remplace certaines textures et ajoute relief, détails et bump aux autres.",
                                    "Cambia algunas texturas por completo y mejora otras con detalle y relieve.",
                                    "Sostituisce alcune texture e aggiorna le altre con dettagli e rilievo.",
                                    "Ersetzt einige Texturen komplett und ergänzt andere um Details, Bump usw.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.updated_textures, lang);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.modern_water_glass = !settings.display.modern_water_glass;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Modern water & glass", "Eau et verre modernes", "Agua y cristal modernos", "Acqua e vetro moderni", "Modernes Wasser & Glas"),
                                t(
                                    lang,
                                    "Refractive animated water, mirrors, glass, and crystals.",
                                    "Eau animée réfractive, miroirs, verre et cristaux.",
                                    "Agua animada con refracción, espejos, cristal y gemas.",
                                    "Acqua animata rifrattiva, specchi, vetro e cristalli.",
                                    "Animiertes Wasser mit Brechung, Spiegel, Glas und Kristalle.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.modern_water_glass, lang);
                                },
                            );

                            if settings.display.modern_water_glass {
                                let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                                if f.toggled() {
                                    settings.display.ambient_ripples = !settings.display.ambient_ripples;
                                }
                                setting_row(
                                    ui,
                                    row_w,
                                    t(lang, "Water ripples", "Ondulations de l'eau", "Ondas en el agua", "Increspature acqua", "Wasserwellen"),
                                    t(
                                        lang,
                                        "Gentle ambient ripples across modern water surfaces.",
                                        "Légères ondulations ambiantes sur l'eau moderne.",
                                        "Suaves ondas ambientales sobre el agua moderna.",
                                        "Leggere increspature ambientali sull'acqua moderna.",
                                        "Sanfte Umgebungs-Wellen auf modernen Wasserflächen.",
                                    ),
                                    f,
                                    |ui| {
                                        toggle_with_label(ui, &mut settings.display.ambient_ripples, lang);
                                    },
                                );
                            }

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.modern_foliage_cloth = !settings.display.modern_foliage_cloth;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Modern foliage & cloth", "Végétation et tissu modernes", "Follaje y tela modernos", "Fogliame e tessuti moderni", "Moderne Vegetation & Stoff"),
                                t(
                                    lang,
                                    "3D grass, scattered plants, wind sway, cloth physics, and footprints.",
                                    "Herbe 3D, plantes, vent, physique des tissus et empreintes.",
                                    "Hierba 3D, plantas, viento, física de tela y huellas.",
                                    "Erba 3D, piante, vento, fisica dei tessuti e impronte.",
                                    "3D-Gras, Pflanzen, Windbewegung, Stoffphysik und Fußspuren.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.modern_foliage_cloth, lang);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.modern_vfx = !settings.display.modern_vfx;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Modern effects & atmosphere", "Effets et atmosphère modernes", "Efectos y atmósfera modernos", "Effetti e atmosfera moderni", "Moderne Effekte & Atmosphäre"),
                                t(
                                    lang,
                                    "Volumetric flames, god rays, lens flares, shockwaves, rain, and bloom.",
                                    "Flammes volumétriques, rayons lumineux, reflets, pluie et bloom.",
                                    "Llamas volumétricas, rayos de luz, destellos, ondas, lluvia y bloom.",
                                    "Fiamme volumetriche, raggi di luce, riflessi, onde, pioggia e bloom.",
                                    "Volumetrisches Feuer, Lichtstrahlen, Blendenflecke, Regen und Bloom.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.modern_vfx, lang);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.character_shadows = !settings.display.character_shadows;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Character shadows", "Ombres des personnages", "Sombras de personajes", "Ombre personaggi", "Charakterschatten"),
                                t(
                                    lang,
                                    "Soft real-time shadows cast by characters.",
                                    "Ombres douces en temps réel projetées par les personnages.",
                                    "Sombras suaves en tiempo real proyectadas por personajes.",
                                    "Ombre morbide in tempo reale proiettate dai personaggi.",
                                    "Weiche Echtzeitschatten von Charakteren.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.character_shadows, lang);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.dynamic_lights = !settings.display.dynamic_lights;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Dynamic level lighting", "Éclairage dynamique", "Iluminación dinámica", "Luci dinamiche", "Dynamische Lichter"),
                                t(
                                    lang,
                                    "Real-time per-pixel lighting from torches, lamps, and glows.",
                                    "Éclairage temps réel des torches, lampes et lueurs.",
                                    "Iluminación por píxel de antorchas, lámparas y brillos.",
                                    "Illuminazione in tempo reale di torce, lampade e bagliori.",
                                    "Echtzeit-Beleuchtung durch Fackeln, Lampen und Leuchtquellen.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.display.dynamic_lights, lang);
                                },
                            );

                            if settings.display.dynamic_lights {
                                let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                                let ls_opts = [
                                    (i18n::light_shadows_label(LightShadows::Off, lang), LightShadows::Off),
                                    (i18n::light_shadows_label(LightShadows::Few, lang), LightShadows::Few),
                                    (i18n::light_shadows_label(LightShadows::Many, lang), LightShadows::Many),
                                ];
                                if let Some(d) = f.cycle_delta() {
                                    let vals = ls_opts.map(|(_, v)| v);
                                    cycle_option(&mut settings.display.light_shadows, &vals, d);
                                }
                                setting_row(
                                    ui,
                                    row_w,
                                    t(lang, "Light shadows", "Ombres des lumières", "Sombras de luces", "Ombre delle luci", "Lichtschatten"),
                                    t(
                                        lang,
                                        "How many nearby lights cast real-time shadows.",
                                        "Nombre de sources lumineuses projetant des ombres.",
                                        "Cuántas luces cercanas proyectan sombras reales.",
                                        "Quante luci vicine proiettano ombre in tempo reale.",
                                        "Wie viele nahe Lichtquellen Echtzeitschatten werfen.",
                                    ),
                                    f,
                                    |ui| {
                                        segmented(ui, &mut settings.display.light_shadows, &ls_opts);
                                    },
                                );
                            }

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "MODERN LIGHTING",
                                    "ÉCLAIRAGE MODERNE",
                                    "ILUMINACIÓN MODERNA",
                                    "ILLUMINAZIONE MODERNA",
                                    "MODERNE BELEUCHTUNG",
                                ))
                                .font(semibold(11.5))
                                .color(p.ink),
                            );
                            ui.add_space(2.0);
                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            let mut ml = settings.display.modern_lighting;
                            if f.toggled() {
                                ml = !ml;
                                settings.display.set_modern_lighting(ml);
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(lang, "Modern lighting", "Éclairage moderne", "Iluminación moderna", "Illuminazione moderna", "Moderne Beleuchtung"),
                                t(
                                    lang,
                                    "Real-time ray-traced lighting, shadows, and reflections. Heavy on performance.",
                                    "Éclairage, ombres et reflets ray-tracés en temps réel. Très gourmand en performances.",
                                    "Iluminación, sombras y reflejos con ray tracing en tiempo real. Alto impacto en rendimiento.",
                                    "Illuminazione, ombre e riflessi ray-traced in tempo reale. Molto pesante sulle prestazioni.",
                                    "Echtzeit-Raytracing für Licht, Schatten und Reflexionen. Sehr leistungsintensiv.",
                                ),
                                f,
                                |ui| {
                                    let prev = ml;
                                    toggle_with_label(ui, &mut ml, lang);
                                    if ml != prev {
                                        settings.display.set_modern_lighting(ml);
                                    }
                                },
                            );

                            if settings.display.modern_lighting {
                                let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                                if f.toggled() {
                                    settings.display.rt_gi = !settings.display.rt_gi;
                                }
                                setting_row(
                                    ui,
                                    row_w,
                                    t(
                                        lang,
                                        "RT Global Illumination",
                                        "Illumination globale RT",
                                        "Iluminación global RT",
                                        "Illuminazione globale RT",
                                        "RT-Global-Illumination",
                                    ),
                                    t(
                                        lang,
                                        "Real-time ray-traced multi-bounce lighting (F4 live toggle).",
                                        "Éclairage indirect ray-tracé en temps réel (F4 en jeu).",
                                        "Iluminación indirecta por ray tracing en vivo (F4).",
                                        "Illuminazione indiretta ray-traced dal vivo (F4).",
                                        "Echtzeit-Raytracing-Umgebungslicht (F4 im Spiel).",
                                    ),
                                    f,
                                    |ui| {
                                        toggle_with_label(ui, &mut settings.display.rt_gi, lang);
                                    },
                                );

                                let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                                if f.toggled() {
                                    settings.display.rt_shadows = !settings.display.rt_shadows;
                                }
                                setting_row(
                                    ui,
                                    row_w,
                                    t(lang, "RT Shadows", "Ombres RT", "Sombras RT", "Ombre RT", "RT-Schatten"),
                                    t(
                                        lang,
                                        "Ray-traced soft sun & torch shadows on world and characters.",
                                        "Ombres ray-tracées douces du soleil et des torches.",
                                        "Sombras suaves por ray tracing de sol y antorchas.",
                                        "Ombre morbide ray-traced di sole e torce.",
                                        "Weiche Raytracing-Sonnen- und Fackelschatten.",
                                    ),
                                    f,
                                    |ui| {
                                        toggle_with_label(ui, &mut settings.display.rt_shadows, lang);
                                    },
                                );

                                let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                                if f.toggled() {
                                    settings.display.rt_reflections = !settings.display.rt_reflections;
                                }
                                setting_row(
                                    ui,
                                    row_w,
                                    t(lang, "RT Reflections", "Reflets RT", "Reflejos RT", "Riflessi RT", "RT-Reflexionen"),
                                    t(
                                        lang,
                                        "Hybrid ray-traced reflections on wet, icy & metallic surfaces.",
                                        "Reflets ray-tracés hybrides sur eau, glace et métaux.",
                                        "Reflejos híbridos ray tracing en agua, hielo y metales.",
                                        "Riflessi ray-traced ibridi su superfici bagnate e metalli.",
                                        "Hybride Raytracing-Reflexionen auf Wasser, Eis & Metall.",
                                    ),
                                    f,
                                    |ui| {
                                        toggle_with_label(ui, &mut settings.display.rt_reflections, lang);
                                    },
                                );

                                if !settings.display.rt_gi && !settings.display.rt_shadows && !settings.display.rt_reflections {
                                    settings.display.modern_lighting = false;
                                }
                            }
                        });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let f = nav.slot();
                        let clear_note = self
                            .shader_cache_note
                            .as_ref()
                            .filter(|(_, at)| at.elapsed().as_secs_f32() < 5.0)
                            .map(|(m, _)| m.as_str())
                            .unwrap_or_else(|| {
                                t(
                                    lang,
                                    "Remove cached GPU shaders to force a clean rebuild on next launch.",
                                    "Supprime le cache de shaders GPU pour le reconstruire au prochain lancement.",
                                    "Elimina la caché de shaders GPU para reconstruirla al próximo inicio.",
                                    "Elimina la cache shader GPU per ricostruirla al prossimo avvio.",
                                    "Löscht gespeicherte GPU-Shader für einen sauberen Neuaufbau beim nächsten Start.",
                                )
                            });
                        let mut clear_clicked = f.activate;
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Shader cache", "Cache de shaders", "Caché de shaders", "Cache shader", "Shader-Cache"),
                            clear_note,
                            f,
                            |ui| {
                                if ui
                                    .button(t(
                                        lang,
                                        "Clear Shader Cache",
                                        "Vider le cache",
                                        "Limpiar caché",
                                        "Svuota cache",
                                        "Shader-Cache leeren",
                                    ))
                                    .clicked()
                                {
                                    clear_clicked = true;
                                }
                            },
                        );
                        if clear_clicked {
                            let msg = match crate::render::pipeline_cache::clear_shader_cache() {
                                Ok(0) => t(
                                    lang,
                                    "Shader cache is already empty.",
                                    "Le cache de shaders est déjà vide.",
                                    "La caché de shaders ya está vacía.",
                                    "La cache shader è già vuota.",
                                    "Shader-Cache ist bereits leer.",
                                )
                                .to_owned(),
                                Ok(n) => match lang {
                                    Language::English => format!("Cleared {n} shader cache file(s)."),
                                    Language::French => format!("{n} fichier(s) de cache supprimé(s)."),
                                    Language::Spanish => format!("{n} archivo(s) de caché eliminados."),
                                    Language::Italian => format!("{n} file di cache eliminati."),
                                    Language::German => format!("{n} Shader-Cache-Datei(en) gelöscht."),
                                },
                                Err(e) => e,
                            };
                            self.shader_cache_note = Some((msg, std::time::Instant::now()));
                        }
                        });
                    });
            }
            2 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_audio_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        scroll_safe_frame().show(ui, |ui| {
                        let row_w = (panel_w - 32.0).max(300.0);
                        ui.set_width(row_w);
                        let f = nav.slot();
                        if f.toggled() {
                            settings.audio.muted = !settings.audio.muted;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Mute all", "Tout couper", "Silenciar todo", "Muto", "Stummschalten"),
                            t(
                                lang,
                                "Silence music, voices, and sound effects.",
                                "Coupe musique, voix et effets sonores.",
                                "Silencia música, voces y efectos de sonido.",
                                "Silenzia musica, voci ed effetti sonori.",
                                "Schaltet Musik, Stimmen und Effekte stumm.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.audio.muted, lang);
                            },
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.audio.mute_in_background = !settings.audio.mute_in_background;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Mute in background", "Muet en arrière-plan", "Silenciar en segundo plano", "Muto in background", "Im Hintergrund stumm"),
                            t(
                                lang,
                                "Automatically silence game audio while the window is unfocused.",
                                "Coupe automatiquement le son lorsque la fenêtre est en arrière-plan.",
                                "Silencia automáticamente el audio cuando la ventana no está enfocada.",
                                "Silenzia automaticamente l'audio quando la finestra perde il focus.",
                                "Schaltet den Ton automatisch stumm, wenn das Fenster im Hintergrund ist.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.audio.mute_in_background, lang);
                            },
                        );
                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.master, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Master volume", "Volume général", "Volumen general", "Volume principale", "Gesamtlautstärke"),
                            t(lang, "Overall loudness.", "Volume sonore global.", "Volumen global del juego.", "Volume complessivo.", "Allgemeine Lautstärke."),
                            &mut settings.audio.master,
                            0.0..=1.0,
                            f,
                        );

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.music, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Music & ambiance", "Musique et ambiance", "Música y ambiente", "Musica e ambiente", "Musik & Atmosphäre"),
                            t(
                                lang,
                                "Background music and level atmosphere.",
                                "Musique de fond et ambiance des niveaux.",
                                "Música de fondo y ambiente de los niveles.",
                                "Musica di sottofondo e atmosfera dei livelli.",
                                "Hintergrundmusik und Level-Atmosphäre.",
                            ),
                            &mut settings.audio.music,
                            0.0..=1.0,
                            f,
                        );

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.sfx, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Sound effects", "Effets sonores", "Efectos de sonido", "Effetti sonori", "Soundeffekte"),
                            t(
                                lang,
                                "Footsteps, punches, jumps, and impacts.",
                                "Pas, coups de poing, sauts et impacts.",
                                "Pasos, puñetazos, saltos e impactos.",
                                "Passi, pugni, salti e impatti.",
                                "Schritte, Schläge, Sprünge und Treffer.",
                            ),
                            &mut settings.audio.sfx,
                            0.0..=1.0,
                            f,
                        );

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.voice, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Voices", "Voix", "Voces", "Voci", "Stimmen"),
                            t(
                                lang,
                                "Character dialogue and Murfy's tips.",
                                "Dialogues des personnages et conseils de Murfy.",
                                "Diálogos de personajes y consejos de Murfy.",
                                "Dialoghi dei personaggi e consigli di Murfy.",
                                "Charakterdialoge und Murfys Tipps.",
                            ),
                            &mut settings.audio.voice,
                            0.0..=1.0,
                            f,
                        );
                        });
                    });
            }
            3 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_controls_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        scroll_safe_frame().show(ui, |ui| {
                        let row_w = (panel_w - 32.0).max(300.0);
                        ui.set_width(row_w);
                        let detected_kind = controller_name
                            .map(ControllerKind::from_name)
                            .filter(|&k| k != ControllerKind::Generic)
                            .unwrap_or(pad_kind);
                        if controller_name.is_some() {
                            let layout_label = match detected_kind {
                                ControllerKind::PlayStation => t(
                                    lang,
                                    "Controller connected · PlayStation prompts",
                                    "Manette connectée · Icônes PlayStation",
                                    "Mando conectado · Iconos PlayStation",
                                    "Controller connesso · Icone PlayStation",
                                    "Controller verbunden · PlayStation-Symbole",
                                ),
                                ControllerKind::Xbox => t(
                                    lang,
                                    "Controller connected · Xbox prompts",
                                    "Manette connectée · Icônes Xbox",
                                    "Mando conectado · Iconos Xbox",
                                    "Controller connesso · Icone Xbox",
                                    "Controller verbunden · Xbox-Symbole",
                                ),
                                ControllerKind::Nintendo => t(
                                    lang,
                                    "Controller connected · Nintendo prompts",
                                    "Manette connectée · Icônes Nintendo",
                                    "Mando conectado · Iconos Nintendo",
                                    "Controller connesso · Icone Nintendo",
                                    "Controller verbunden · Nintendo-Symbole",
                                ),
                                ControllerKind::Generic => t(
                                    lang,
                                    "Controller connected",
                                    "Manette connectée",
                                    "Mando conectado",
                                    "Controller connesso",
                                    "Controller verbunden",
                                ),
                            };
                            status_pill(ui, layout_label, p.emerald);
                        } else {
                            status_pill(
                                ui,
                                t(
                                    lang,
                                    "No controller detected — plug in USB or Bluetooth anytime",
                                    "Aucune manette détectée — branchez en USB ou Bluetooth à tout moment",
                                    "Sin mando detectado — conecta por USB o Bluetooth cuando quieras",
                                    "Nessun controller rilevato — collega via USB o Bluetooth quando vuoi",
                                    "Kein Controller erkannt — jederzeit per USB oder Bluetooth verbinden",
                                ),
                                p.ink_muted,
                            );
                        }
                        ui.add_space(10.0);

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.mouse.sensitivity, d * 0.10, 0.2, 3.0);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Mouse sensitivity", "Sensibilité souris", "Sensibilidad del ratón", "Sensibilità mouse", "Mausempfindlichkeit"),
                            t(
                                lang,
                                "Orbit camera, Look Mode, and Shock Rocket mouse speed.",
                                "Caméra, vue libre et pilotage souris de la Roquette.",
                                "Cámara, modo vista y control de Cohete con ratón.",
                                "Telecamera, visuale libera e guida Razzo col mouse.",
                                "Kamera, Ego-Sicht und Schockraketen-Mausgeschwindigkeit.",
                            ),
                            &mut settings.mouse.sensitivity,
                            0.2..=3.0,
                            f,
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.mouse.invert_y = !settings.mouse.invert_y;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Invert mouse Y", "Inverser souris Y", "Invertir ratón Y", "Inverti mouse Y", "Maus Y umkehren"),
                            t(
                                lang,
                                "Invert vertical mouse look and Shock Rocket pitch.",
                                "Inverse l'axe vertical de la souris et de la Roquette.",
                                "Invierte el eje vertical del ratón y del Cohete.",
                                "Inverte l'asse verticale di mouse e Razzo.",
                                "Kehrt vertikale Mausblick- und Raketensteuerung um.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.mouse.invert_y, lang);
                            },
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.mouse.invert_x = !settings.mouse.invert_x;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Invert mouse X", "Inverser souris X", "Invertir ratón X", "Inverti mouse X", "Maus X umkehren"),
                            t(
                                lang,
                                "Invert horizontal mouse camera orbit.",
                                "Inverse la rotation horizontale de la caméra à la souris.",
                                "Invierte la órbita horizontal de la cámara.",
                                "Inverte la rotazione orizzontale della telecamera.",
                                "Kehrt die horizontale Maus-Kameradrehung um.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.mouse.invert_x, lang);
                            },
                        );
                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.controller.camera_sensitivity, d * 0.10, 0.4, 2.2);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Controller look speed", "Vitesse caméra manette", "Velocidad cámara mando", "Velocità camera pad", "Controller-Kameratempo"),
                            t(
                                lang,
                                "Right Stick orbit, Look Mode, and Shock Rocket steering.",
                                "Stick droit, vue libre et pilotage de la Roquette.",
                                "Stick derecho, modo vista y control del Cohete.",
                                "Levetta destra, visuale libera e guida del Razzo.",
                                "Rechter Stick für Kamera, Ego-Sicht und Schockrakete.",
                            ),
                            &mut settings.controller.camera_sensitivity,
                            0.4..=2.2,
                            f,
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.controller.invert_y = !settings.controller.invert_y;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Invert controller Y", "Inverser manette Y", "Invertir mando Y", "Inverti pad Y", "Controller Y umkehren"),
                            t(
                                lang,
                                "Invert vertical Right Stick pitch.",
                                "Inverse l'axe vertical du stick droit.",
                                "Invierte el eje vertical del stick derecho.",
                                "Inverte l'asse verticale della levetta destra.",
                                "Kehrt die vertikale Achse des rechten Sticks um.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.controller.invert_y, lang);
                            },
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.controller.invert_x = !settings.controller.invert_x;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Invert controller X", "Inverser manette X", "Invertir mando X", "Inverti pad X", "Controller X umkehren"),
                            t(
                                lang,
                                "Invert horizontal Right Stick camera orbit.",
                                "Inverse la rotation horizontale du stick droit.",
                                "Invierte la órbita horizontal del stick derecho.",
                                "Inverte la rotazione orizzontale della levetta destra.",
                                "Kehrt die horizontale Achse des rechten Sticks um.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.controller.invert_x, lang);
                            },
                        );
                        let f = nav.slot();
                        let prompt_opts = [
                            (i18n::prompt_style_label(PromptStyle::Auto, lang), PromptStyle::Auto),
                            (i18n::prompt_style_label(PromptStyle::Xbox, lang), PromptStyle::Xbox),
                            ("PS", PromptStyle::PlayStation),
                            ("Switch", PromptStyle::Nintendo),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = prompt_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.controller.prompt_style, &vals, d);
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Button prompt style", "Icônes de boutons", "Iconos de botones", "Stile icone pulsanti", "Controller-Symbole"),
                            t(
                                lang,
                                "Override auto-detected Xbox, PlayStation, or Nintendo prompts.",
                                "Remplace la détection auto des icônes Xbox, PlayStation ou Nintendo.",
                                "Anula la detección automática de iconos Xbox, PlayStation o Nintendo.",
                                "Forza lo stile dei pulsanti Xbox, PlayStation o Nintendo.",
                                "Überschreibt automatisch erkannte Xbox-, PlayStation- oder Nintendo-Symbole.",
                            ),
                            f,
                            |ui| {
                                segmented(ui, &mut settings.controller.prompt_style, &prompt_opts);
                            },
                        );
                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.controller.deadzone, d * 0.02, 0.05, 0.35);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            t(lang, "Stick deadzone", "Zone morte des sticks", "Zona muerta sticks", "Zona morta levette", "Stick-Totzone"),
                            t(
                                lang,
                                "Radial deadzone for Left and Right Sticks.",
                                "Zone morte radiale des sticks gauche et droit.",
                                "Zona muerta radial para sticks izquierdo y derecho.",
                                "Zona morta radiale per levette sinistra e destra.",
                                "Radiale Totzone für linken und rechten Stick.",
                            ),
                            &mut settings.controller.deadzone,
                            0.05..=0.35,
                            f,
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.controller.rumble = !settings.controller.rumble;
                        }
                        setting_row(
                            ui,
                            row_w,
                            t(lang, "Controller rumble", "Vibrations manette", "Vibración del mando", "Vibrazione controller", "Controller-Vibration"),
                            t(
                                lang,
                                "Dual-motor haptics for punches, hits, landings, and boosts.",
                                "Vibrations pour les coups, impacts, réceptions et boosts.",
                                "Vibración para golpes, impactos, aterrizajes e impulsos.",
                                "Vibrazione per pugni, colpi, atterraggi e boost.",
                                "Haptik für Schläge, Treffer, Landungen und Boosts.",
                            ),
                            f,
                            |ui| {
                                toggle_with_label(ui, &mut settings.controller.rumble, lang);
                            },
                        );
                        if settings.controller.rumble {
                            let f = nav.slot();
                            if let Some(d) = f.slider_delta() {
                                step_f32(&mut settings.controller.rumble_strength, d * 0.05, 0.0, 1.0);
                            }
                            slider_setting_row(
                                ui,
                                row_w,
                                t(lang, "Rumble strength", "Intensité vibrations", "Intensidad vibración", "Intensità vibrazione", "Vibrationsstärke"),
                                t(
                                    lang,
                                    "Overall controller vibration intensity.",
                                    "Intensité globale des vibrations de la manette.",
                                    "Intensidad general de la vibración del mando.",
                                    "Intensità generale della vibrazione del controller.",
                                    "Allgemeine Stärke der Controller-Vibration.",
                                ),
                                &mut settings.controller.rumble_strength,
                                0.0..=1.0,
                                f,
                            );
                        }

                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Keyboard Bindings",
                                    "Touches clavier",
                                    "Teclas de teclado",
                                    "Tasti tastiera",
                                    "Tastaturbelegung",
                                ))
                                .font(semibold(17.5))
                                .color(p.ink),
                            );
                            ui.add_space(10.0);
                            let f_wasd = nav.slot();
                            nav.horizontal_step(f_wasd, false, true);
                            let r_wasd = ui.button("WASD");
                            if f_wasd.apply_ring(ui, &r_wasd) || r_wasd.clicked() {
                                settings.keybinds = KeyBindings::wasd();
                                self.rebinding_action = None;
                            }
                            let f_az = nav.slot();
                            nav.horizontal_step(f_az, true, true);
                            let r_az = ui.button("ZQSD (AZERTY)");
                            if f_az.apply_ring(ui, &r_az) || r_az.clicked() {
                                settings.keybinds = KeyBindings::azerty();
                                self.rebinding_action = None;
                            }
                            let f_def = nav.slot();
                            nav.horizontal_step(f_def, true, false);
                            let r_def = ui.button(t(
                                lang,
                                "Reset Defaults",
                                "Réinitialiser",
                                "Restablecer",
                                "Ripristina",
                                "Zurücksetzen",
                            ));
                            if f_def.apply_ring(ui, &r_def) || r_def.clicked() {
                                settings.keybinds = KeyBindings::default();
                                self.rebinding_action = None;
                            }
                        });
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Click any binding to reassign it (Arrow keys also work for movement).",
                                "Cliquez sur une touche pour la modifier (les flèches déplacent aussi Rayman).",
                                "Pulsa cualquier tecla para reasignarla (las flechas también sirven para moverse).",
                                "Clicca su un tasto per riassegnarlo (anche le frecce muovono Rayman).",
                                "Klicke auf eine Taste zum Ändern (Pfeiltasten funktionieren ebenfalls zum Bewegen).",
                            ))
                            .font(body(13.0))
                            .color(p.ink_muted),
                        );
                        ui.add_space(6.0);

                        for act in BindAction::ALL {
                            let f = nav.slot();
                            let listening = self.rebinding_action == Some(act);
                            let key_text = if listening {
                                t(
                                    lang,
                                    "Press a key… (Esc cancel)",
                                    "Appuyez sur une touche… (Esc)",
                                    "Pulsa una tecla… (Esc)",
                                    "Premi un tasto… (Esc)",
                                    "Taste drücken… (Esc)",
                                )
                                .to_owned()
                            } else {
                                format!(
                                    "{}{}",
                                    bind_key_label(act.get(&settings.keybinds), lang),
                                    i18n::bind_action_mouse_note(act, lang)
                                )
                            };
                            let label_w = (row_w * 0.50 - 16.0).max(110.0);
                            let label_col = if f.highlight { p.accent } else { p.ink };
                            let label_galley = ui.painter().layout(
                                i18n::bind_action_label(act, lang).to_owned(),
                                body(14.0),
                                label_col,
                                label_w,
                            );
                            let row_h = (label_galley.size().y + 16.0).max(38.0);
                            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, row_h));
                            f.paint_row_bg(ui, row);
                            ui.painter().line_segment(
                                [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                                egui::Stroke::new(1.0, p.divider.gamma_multiply(0.85)),
                            );
                            ui.painter().galley(
                                Pos2::new(row.min.x + 10.0, row.center().y - label_galley.size().y * 0.5),
                                label_galley,
                                label_col,
                            );
                            let split = row.min.x + row.width() * 0.50;
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(Pos2::new(split, row.min.y), Pos2::new(row.max.x - 6.0, row.max.y)))
                                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                                |ui| {
                                    let btn = egui::Button::new(
                                        egui::RichText::new(key_text)
                                            .font(semibold(13.0))
                                            .color(if listening { p.on_accent } else { p.accent }),
                                    )
                                    .fill(if listening { p.accent } else if p.dark { p.recessed } else { p.surface })
                                    .stroke(egui::Stroke::new(if f.highlight { 2.0 } else { 1.0 }, if listening || f.highlight { p.accent } else { p.border }))
                                    .corner_radius(6.0)
                                    .min_size(egui::vec2(160.0, 26.0));
                                    if ui.add(btn).clicked() || f.activate {
                                        self.rebinding_action = if listening { None } else { Some(act) };
                                    }
                                },
                            );
                            ui.advance_cursor_after_rect(row);
                        }

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Controller & System Shortcuts",
                                "Raccourcis manette et système",
                                "Atajos de mando y sistema",
                                "Scorciatoie controller e sistema",
                                "Controller- & Systemkürzel",
                            ))
                            .font(semibold(15.5))
                            .color(p.ink),
                        );
                        ui.add_space(4.0);
                        let ps = detected_kind == ControllerKind::PlayStation;
                        let custom_keys = t(lang, "Custom keys", "Touches perso", "Teclas propias", "Tasti pers.", "Eigene Tasten");
                        let hold_lclick = t(lang, "Hold Left Click", "Maintenir clic G", "Mantener clic izq.", "Tieni clic sx", "Linksklick halten");
                        let enter_tab = t(lang, "Enter / Tab", "Entrée / Tab", "Intro / Tab", "Invio / Tab", "Enter / Tab");
                        let binds: [(&str, &str, &str); 10] = if ps {
                            [
                                (
                                    t(lang, "Camera & Distance", "Caméra et distance", "Cámara y distancia", "Camera e distanza", "Kamera & Abstand"),
                                    t(lang, "R-Stick · R3 recenter · D-Pad ↑↓", "Stick D · R3 centrer · Croix ↑↓", "Stick D · R3 centrar · Cruceta ↑↓", "Stick D · R3 centra · D-Pad ↑↓", "R-Stick · R3 zentrieren · Kreuz ↑↓"),
                                    t(lang, "Mouse · Scroll zoom", "Souris · Molette zoom", "Ratón · Rueda zoom", "Mouse · Rotella zoom", "Maus · Mausrad Zoom"),
                                ),
                                (
                                    t(lang, "Jump / Shoot / Grimace", "Saut / Tir / Grimace", "Salto / Disparo / Mueca", "Salto / Sparo / Smorfia", "Sprung / Schuss / Grimasse"),
                                    t(lang, "Cross / Square / Circle", "Croix / Carré / Rond", "Equis / Cuadrado / Círculo", "Croce / Quadrato / Cerchio", "Kreuz / Viereck / Kreis"),
                                    custom_keys,
                                ),
                                (
                                    t(lang, "Strafe / Crouch / Look", "Latéral / Baisser / Vue", "Esquivar / Agachar / Vista", "Sposta / Abbassa / Vista", "Seitwärts / Ducken / Blick"),
                                    t(lang, "R1·R2 / L1·L2 / Triangle", "R1·R2 / L1·L2 / Triangle", "R1·R2 / L1·L2 / Triángulo", "R1·R2 / L1·L2 / Triangolo", "R1·R2 / L1·L2 / Dreieck"),
                                    custom_keys,
                                ),
                                (
                                    t(lang, "Rocket Boost", "Boost Roquette", "Impulso Cohete", "Boost Razzo", "Raketen-Boost"),
                                    t(lang, "Hold Square in flight", "Maintenir Carré en vol", "Mantener Cuadrado en vuelo", "Tieni Quadrato in volo", "Viereck im Flug halten"),
                                    hold_lclick,
                                ),
                                (
                                    t(lang, "Free Camera", "Caméra libre", "Cámara libre", "Telecamera libera", "Freie Kamera"),
                                    t(lang, "D-Pad ←", "Croix ←", "Cruceta ←", "D-Pad ←", "Steuerkreuz ←"),
                                    "P",
                                ),
                                (
                                    t(lang, "Classic / Remastered", "Classique / Remasterisé", "Clásico / Remasterizado", "Classico / Rimasterizzato", "Klassisch / Remastered"),
                                    t(lang, "D-Pad →", "Croix →", "Cruceta →", "D-Pad →", "Steuerkreuz →"),
                                    "F1",
                                ),
                                (
                                    t(lang, "Classic / Modern UI", "UI Classique / Moderne", "UI Clásica / Moderna", "UI Classica / Moderna", "Klassisch- / Modern-HUD"),
                                    "—",
                                    "F2",
                                ),
                                (
                                    t(lang, "Skip Cutscene", "Passer cinématique", "Saltar cinemática", "Salta filmato", "Sequenz überspringen"),
                                    t(lang, "Cross", "Croix", "Equis", "Croce", "Kreuz"),
                                    enter_tab,
                                ),
                                (
                                    t(lang, "Photo Mode", "Mode Photo", "Modo Foto", "Modalità Foto", "Fotomodus"),
                                    "Create / Select",
                                    "F6",
                                ),
                                (
                                    t(lang, "Pause Menu", "Menu Pause", "Menú de pausa", "Menu Pausa", "Pausenmenü"),
                                    "Options / Start",
                                    "Esc",
                                ),
                            ]
                        } else {
                            [
                                (
                                    t(lang, "Camera & Distance", "Caméra et distance", "Cámara y distancia", "Camera e distanza", "Kamera & Abstand"),
                                    t(lang, "R-Stick · R3 recenter · D-Pad ↑↓", "Stick D · R3 centrer · Croix ↑↓", "Stick D · R3 centrar · Cruceta ↑↓", "Stick D · R3 centra · D-Pad ↑↓", "R-Stick · R3 zentrieren · Kreuz ↑↓"),
                                    t(lang, "Mouse · Scroll zoom", "Souris · Molette zoom", "Ratón · Rueda zoom", "Mouse · Rotella zoom", "Maus · Mausrad Zoom"),
                                ),
                                (
                                    t(lang, "Jump / Shoot / Grimace", "Saut / Tir / Grimace", "Salto / Disparo / Mueca", "Salto / Sparo / Smorfia", "Sprung / Schuss / Grimasse"),
                                    "A / X / B",
                                    custom_keys,
                                ),
                                (
                                    t(lang, "Strafe / Crouch / Look", "Latéral / Baisser / Vue", "Esquivar / Agachar / Vista", "Sposta / Abbassa / Vista", "Seitwärts / Ducken / Blick"),
                                    "RB·RT / LB·LT / Y",
                                    custom_keys,
                                ),
                                (
                                    t(lang, "Rocket Boost", "Boost Roquette", "Impulso Cohete", "Boost Razzo", "Raketen-Boost"),
                                    t(lang, "Hold X in flight", "Maintenir X en vol", "Mantener X en vuelo", "Tieni X in volo", "X im Flug halten"),
                                    hold_lclick,
                                ),
                                (
                                    t(lang, "Free Camera", "Caméra libre", "Cámara libre", "Telecamera libera", "Freie Kamera"),
                                    t(lang, "D-Pad ←", "Croix ←", "Cruceta ←", "D-Pad ←", "Steuerkreuz ←"),
                                    "P",
                                ),
                                (
                                    t(lang, "Classic / Remastered", "Classique / Remasterisé", "Clásico / Remasterizado", "Classico / Rimasterizzato", "Klassisch / Remastered"),
                                    t(lang, "D-Pad →", "Croix →", "Cruceta →", "D-Pad →", "Steuerkreuz →"),
                                    "F1",
                                ),
                                (
                                    t(lang, "Classic / Modern UI", "UI Classique / Moderne", "UI Clásica / Moderna", "UI Classica / Moderna", "Klassisch- / Modern-HUD"),
                                    "—",
                                    "F2",
                                ),
                                (
                                    t(lang, "Skip Cutscene", "Passer cinématique", "Saltar cinemática", "Salta filmato", "Sequenz überspringen"),
                                    t(lang, "A / Cross", "A / Croix", "A / Equis", "A / Croce", "A / Kreuz"),
                                    enter_tab,
                                ),
                                (
                                    t(lang, "Photo Mode", "Mode Photo", "Modo Foto", "Modalità Foto", "Fotomodus"),
                                    "View / Select",
                                    "F6",
                                ),
                                (
                                    t(lang, "Pause Menu", "Menu Pause", "Menú de pausa", "Menu Pausa", "Pausenmenü"),
                                    "Menu / Start",
                                    "Esc",
                                ),
                            ]
                        };
                        for (label, pad_bind, kb_bind) in binds {
                            let c1_w = (row_w * 0.34 - 12.0).max(90.0);
                            let c2_w = (row_w * 0.38 - 24.0).max(100.0);
                            let c3_w = (row_w * 0.28 - 20.0).max(70.0);
                            let g_lbl = ui.painter().layout(label.to_owned(), body(13.5), p.ink, c1_w);
                            let g_pad = ui.painter().layout(pad_bind.to_owned(), semibold(12.5), p.accent, c2_w);
                            let g_kb = ui.painter().layout(kb_bind.to_owned(), semibold(12.5), p.ink_muted, c3_w);
                            let row_h = g_lbl.size().y
                                .max(g_pad.size().y + 8.0)
                                .max(g_kb.size().y + 8.0)
                                .max(22.0)
                                + 12.0;
                            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, row_h));
                            ui.painter().line_segment(
                                [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                                egui::Stroke::new(1.0, p.divider.gamma_multiply(0.75)),
                            );
                            let c1 = row.min.x + row.width() * 0.34;
                            let c2 = row.min.x + row.width() * 0.72;
                            ui.painter().galley(
                                Pos2::new(row.min.x + 4.0, row.center().y - g_lbl.size().y * 0.5),
                                g_lbl,
                                p.ink,
                            );
                            if pad_bind == "—" {
                                ui.painter().text(
                                    Pos2::new(c1, row.center().y),
                                    Align2::LEFT_CENTER,
                                    "—",
                                    body(13.0),
                                    p.ink_muted.gamma_multiply(0.55),
                                );
                            } else {
                                let pill_sz = g_pad.size() + Vec2::new(16.0, 6.0);
                                let pill_r = Rect::from_min_size(
                                    Pos2::new(c1, row.center().y - pill_sz.y * 0.5),
                                    pill_sz,
                                );
                                ui.painter().rect_filled(pill_r, 6.0, p.surface);
                                if !p.dark {
                                    ui.painter().rect_stroke(pill_r, 6.0, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
                                }
                                ui.painter().galley(pill_r.min + Vec2::new(8.0, 3.0), g_pad, p.accent);
                            }
                            let kb_sz = g_kb.size() + Vec2::new(16.0, 6.0);
                            let kb_r = Rect::from_min_size(
                                Pos2::new((row.max.x - 4.0 - kb_sz.x).max(c2), row.center().y - kb_sz.y * 0.5),
                                kb_sz,
                            );
                            ui.painter().rect_filled(kb_r, 6.0, if p.dark { p.recessed } else { p.card });
                            ui.painter().rect_stroke(kb_r, 6.0, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
                            ui.painter().galley(kb_r.min + Vec2::new(8.0, 3.0), g_kb, p.ink_muted);
                            ui.advance_cursor_after_rect(row);
                        }
                        });
                    });
            }
            _ => {
                egui::ScrollArea::vertical()
                    .id_salt("options_folder_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        scroll_safe_frame().show(ui, |ui| {
                        let row_w = (panel_w - 32.0).max(300.0);
                        ui.set_width(row_w);

                        match data {
                            Ok(d) => {
                                let verified = match lang {
                                    Language::English => format!("Verified Rayman 3 installation · {} levels · {} textures", d.levels.len(), group_digits(d.texture_count())),
                                    Language::French => format!("Installation Rayman 3 vérifiée · {} niveaux · {} textures", d.levels.len(), group_digits(d.texture_count())),
                                    Language::Spanish => format!("Instalación de Rayman 3 verificada · {} niveles · {} texturas", d.levels.len(), group_digits(d.texture_count())),
                                    Language::Italian => format!("Installazione di Rayman 3 verificata · {} livelli · {} texture", d.levels.len(), group_digits(d.texture_count())),
                                    Language::German => format!("Rayman-3-Installation geprüft · {} Level · {} Texturen", d.levels.len(), group_digits(d.texture_count())),
                                };
                                status_pill(ui, &verified, p.emerald);
                            }
                            Err(_) => status_pill(
                                ui,
                                t(
                                    lang,
                                    "Rayman 3 installation required",
                                    "Installation de Rayman 3 requise",
                                    "Se requiere Rayman 3 instalado",
                                    "Installazione di Rayman 3 richiesta",
                                    "Rayman-3-Installation erforderlich",
                                ),
                                p.berry,
                            ),
                        }
                        ui.add_space(12.0);

                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Rayman 3 Installation Folder",
                                "Dossier d'installation de Rayman 3",
                                "Carpeta de instalación de Rayman 3",
                                "Cartella di installazione di Rayman 3",
                                "Rayman-3-Installationsordner",
                            ))
                            .font(semibold(17.5))
                            .color(p.ink),
                        );
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Point to your pre-installed Rayman 3 folder (or its Gamedatabin subfolder). Original game files are read-only and never modified.",
                                "Indiquez votre dossier Rayman 3 installé (ou son sous-dossier Gamedatabin). Les fichiers originaux ne sont jamais modifiés.",
                                "Indica tu carpeta de Rayman 3 instalada (o su subcarpeta Gamedatabin). Los archivos originales nunca se modifican.",
                                "Seleziona la cartella di Rayman 3 installata (o la sottocartella Gamedatabin). I file originali non vengono mai modificati.",
                                "Wähle deinen Rayman-3-Ordner (oder den Unterordner Gamedatabin). Originaldateien werden nur gelesen und nie verändert.",
                            ))
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(8.0);
                        ui.add(egui::TextEdit::singleline(&mut self.folder_edit).desired_width(row_w - 8.0));
                        ui.add_space(8.0);
                        let picking = self.browse_rx.is_some();
                        ui.horizontal_wrapped(|ui| {
                            let f_ap = nav.slot();
                            nav.horizontal_step(f_ap, false, true);
                            let r_ap = primary_button(
                                ui,
                                t(lang, "Apply Folder", "Appliquer", "Aplicar carpeta", "Applica cartella", "Ordner übernehmen"),
                            );
                            if f_ap.apply_ring(ui, &r_ap) || r_ap.clicked() {
                                let p_buf = PathBuf::from(self.folder_edit.trim());
                                settings.game_dir = (!self.folder_edit.trim().is_empty()).then_some(p_buf);
                                action = Some(Action::ReloadData);
                            }
                            let f_br = nav.slot();
                            nav.horizontal_step(f_br, true, true);
                            let r_br = ui.add_enabled(
                                !picking,
                                egui::Button::new(if picking {
                                    t(lang, "Waiting…", "En attente…", "Esperando…", "Attesa…", "Warte…")
                                } else {
                                    t(lang, "Browse…", "Parcourir…", "Examinar…", "Sfoglia…", "Durchsuchen…")
                                }),
                            );
                            if (f_br.apply_ring(ui, &r_br) && !picking) || r_br.clicked() {
                                let initial = (!self.folder_edit.trim().is_empty()).then(|| PathBuf::from(self.folder_edit.trim()));
                                self.start_folder_browse(
                                    BrowseTarget::GameFolder,
                                    t(
                                        lang,
                                        "Select your Rayman 3 installation folder",
                                        "Sélectionnez votre dossier d'installation Rayman 3",
                                        "Selecciona tu carpeta de instalación de Rayman 3",
                                        "Seleziona la cartella di installazione di Rayman 3",
                                        "Rayman-3-Installationsordner auswählen",
                                    ),
                                    initial,
                                );
                            }
                            let f_ad = nav.slot();
                            nav.horizontal_step(f_ad, true, false);
                            let r_ad = ui.button(t(
                                lang,
                                "Auto-Detect",
                                "Détection auto",
                                "Detectar",
                                "Rileva",
                                "Automatisch erkennen",
                            ));
                            if f_ad.apply_ring(ui, &r_ad) || r_ad.clicked() {
                                if let Some(found) = r3_data::install::guess() {
                                    self.folder_edit = found.display().to_string();
                                    settings.game_dir = Some(found);
                                }
                                action = Some(Action::ReloadData);
                            }
                        });
                        if let Err(e) = data {
                            ui.add_space(6.0);
                            ui.colored_label(p.berry, e);
                        }
                        if self.browse_dialog_unavailable {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "No system folder dialog available — paste the folder path above.",
                                    "Aucun sélecteur de dossier système disponible — collez le chemin ci-dessus.",
                                    "No hay selector de carpetas del sistema — pega la ruta arriba.",
                                    "Nessuna finestra di selezione cartella disponibile — incolla il percorso sopra.",
                                    "Kein System-Ordnerdialog verfügbar — bitte den Pfad oben einfügen.",
                                ))
                                .font(body(13.0))
                                .color(p.accent),
                            );
                        }

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Model & Texture Replacement Pipeline",
                                "Pipeline de modèles et textures",
                                "Pipeline de modelos y texturas",
                                "Pipeline modelli e texture",
                                "Modell- & Textur-Ersatzpipeline",
                            ))
                            .font(semibold(17.5))
                            .color(p.ink),
                        );
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Manage your rework folder, export/replace 3D models & textures, and launch the Dev Model Showcase Playground under Dev.",
                                "Gérez votre dossier rework, exportez/remplacez modèles 3D et textures, et lancez la carte de test dans l'onglet Dev.",
                                "Gestiona tu carpeta rework, exporta o reemplaza modelos 3D y texturas, y abre el patio de pruebas en Dev.",
                                "Gestisci la cartella rework, esporta/sostituisci modelli 3D e texture e avvia la mappa di test nella sezione Dev.",
                                "Verwalte deinen Rework-Ordner, exportiere/ersetze 3D-Modelle & Texturen und starte die Testkarte unter Dev.",
                            ))
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(6.0);
                        let f_dev = nav.slot();
                        let r_dev = ui.button(t(
                            lang,
                            "Open Dev Hub",
                            "Ouvrir l'espace Dev",
                            "Abrir sección Dev",
                            "Apri sezione Dev",
                            "Dev-Bereich öffnen",
                        ));
                        if f_dev.apply_ring(ui, &r_dev) || r_dev.clicked() {
                            self.page = Page::Dev;
                            self.dev_focus = 0;
                        }

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Video Cutscenes (Bink .bik)",
                                "Cinématiques vidéo (Bink .bik)",
                                "Cinemáticas de vídeo (Bink .bik)",
                                "Filmati video (Bink .bik)",
                                "Video-Zwischensequenzen (Bink .bik)",
                            ))
                            .font(semibold(17.5))
                            .color(p.ink),
                        );
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "Doctor Otto, Roméo, and story FMVs decode using FFmpeg (detected automatically or stored locally).",
                                "Les cinématiques du docteur Otto, de Roméo et de l'histoire utilisent FFmpeg (détecté automatiquement ou installé localement).",
                                "Las cinemáticas de Otto, Roméo y la historia usan FFmpeg (detectado automáticamente o guardado en local).",
                                "I filmati di Otto, Roméo e della storia usano FFmpeg (rilevato automaticamente o salvato in locale).",
                                "Videos von Doktor Otto, Roméo und der Story nutzen FFmpeg (automatisch erkannt oder lokal gespeichert).",
                            ))
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(6.0);
                        let ff_ok = *self.ffmpeg_available.get_or_insert_with(video::is_ffmpeg_available);
                        match &self.ffmpeg_installer.state {
                            FfmpegInstallState::Working(msg) => {
                                status_pill(ui, msg, p.accent);
                            }
                            FfmpegInstallState::Failed(err) => {
                                status_pill(ui, err, p.berry);
                            }
                            _ if ff_ok => {
                                status_pill(
                                    ui,
                                    t(
                                        lang,
                                        "FFmpeg ready — Bink (.bik) cutscenes enabled",
                                        "FFmpeg prêt — cinématiques Bink (.bik) activées",
                                        "FFmpeg listo — cinemáticas Bink (.bik) activadas",
                                        "FFmpeg pronto — filmati Bink (.bik) attivi",
                                        "FFmpeg bereit — Bink-Zwischensequenzen (.bik) aktiv",
                                    ),
                                    p.emerald,
                                );
                            }
                            _ => {
                                status_pill(
                                    ui,
                                    t(
                                        lang,
                                        "FFmpeg not found — story FMVs will skip",
                                        "FFmpeg introuvable — les cinématiques seront ignorées",
                                        "FFmpeg no encontrado — se omitirán las cinemáticas",
                                        "FFmpeg non trovato — i filmati verranno saltati",
                                        "FFmpeg nicht gefunden — Videos werden übersprungen",
                                    ),
                                    p.accent,
                                );
                            }
                        }
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            let has_install = !ff_ok && FfmpegInstaller::can_auto_install();
                            if has_install {
                                let busy = self.ffmpeg_installer.is_busy();
                                let f_fi = nav.slot();
                                nav.horizontal_step(f_fi, false, true);
                                let r_fi = ui.add_enabled(
                                    !busy,
                                    egui::Button::new(
                                        egui::RichText::new(if busy {
                                            t(lang, "Installing…", "Installation…", "Instalando…", "Installazione…", "Installiere…")
                                        } else {
                                            t(
                                                lang,
                                                "Install FFmpeg Automatically",
                                                "Installer FFmpeg automatiquement",
                                                "Instalar FFmpeg automáticamente",
                                                "Installa FFmpeg automaticamente",
                                                "FFmpeg automatisch installieren",
                                            )
                                        })
                                        .color(p.on_accent)
                                        .font(semibold(14.5)),
                                    )
                                    .fill(p.accent)
                                    .stroke(egui::Stroke::NONE),
                                );
                                if (f_fi.apply_ring(ui, &r_fi) && !busy) || r_fi.clicked() {
                                    self.ffmpeg_installer.start();
                                }
                            }
                            let f_fc = nav.slot();
                            nav.horizontal_step(f_fc, has_install, !ff_ok);
                            let r_fc = ui.button(t(
                                lang,
                                "Re-check FFmpeg",
                                "Revérifier FFmpeg",
                                "Comprobar FFmpeg",
                                "Ricontrolla FFmpeg",
                                "FFmpeg erneut prüfen",
                            ));
                            if f_fc.apply_ring(ui, &r_fc) || r_fc.clicked() {
                                self.ffmpeg_available = Some(video::is_ffmpeg_available());
                            }
                            if !ff_ok {
                                let f_fd = nav.slot();
                                nav.horizontal_step(f_fd, true, false);
                                let r_fd = ui.button(t(
                                    lang,
                                    "FFmpeg Download Page",
                                    "Télécharger FFmpeg",
                                    "Descargar FFmpeg",
                                    "Scarica FFmpeg",
                                    "FFmpeg-Downloadseite",
                                ));
                                if f_fd.apply_ring(ui, &r_fd) || r_fd.clicked() {
                                    open_external_url("https://ffmpeg.org/download.html");
                                }
                            }
                        });

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(
                            egui::RichText::new(format!(
                                "{} · Remaster Havoc v{}",
                                t(lang, "Updates", "Mises à jour", "Actualizaciones", "Aggiornamenti", "Updates"),
                                updater::CURRENT_VERSION
                            ))
                            .font(semibold(17.5))
                            .color(p.ink),
                        );
                        ui.add_space(6.0);
                        if crate::launcher::is_managed() {
                            status_pill(
                                ui,
                                t(
                                    lang,
                                    "Managed by RecompLauncher",
                                    "Géré par RecompLauncher",
                                    "Gestionado por RecompLauncher",
                                    "Gestito da RecompLauncher",
                                    "Verwaltet von RecompLauncher",
                                ),
                                p.emerald,
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "RecompLauncher keeps Remaster Havoc up to date.",
                                    "RecompLauncher maintient Remaster Havoc à jour.",
                                    "RecompLauncher mantiene Remaster Havoc actualizado.",
                                    "RecompLauncher mantiene Remaster Havoc aggiornato.",
                                    "RecompLauncher hält Remaster Havoc aktuell.",
                                ))
                                .font(body(13.5))
                                .color(p.ink_muted),
                            );
                            ui.add_space(10.0);
                            let mut opt_open_url: Option<String> = None;
                            ui.horizontal_wrapped(|ui| {
                                let f_cl = nav.slot();
                                nav.horizontal_step(f_cl, false, true);
                                let r_cl = ui.button(t(
                                    lang,
                                    "Version History & Patch Notes",
                                    "Historique & notes de version",
                                    "Historial y notas de versión",
                                    "Cronologia e note di rilascio",
                                    "Versionsverlauf & Patchnotes",
                                ));
                                if f_cl.apply_ring(ui, &r_cl) || r_cl.clicked() {
                                    self.changelog_return_page = Page::Options;
                                    self.changelog.reset(false);
                                    self.page = Page::Changelog;
                                }
                                let f_gh = nav.slot();
                                nav.horizontal_step(f_gh, true, false);
                                let r_gh = ui.button(t(
                                    lang,
                                    "GitHub Releases",
                                    "Releases GitHub",
                                    "Versiones GitHub",
                                    "Release GitHub",
                                    "GitHub-Releases",
                                ));
                                if f_gh.apply_ring(ui, &r_gh) || r_gh.clicked() {
                                    opt_open_url = Some(updater::RELEASES_PAGE_URL.to_owned());
                                }
                            });
                            if let Some(url) = opt_open_url {
                                open_external_url(&url);
                            }
                        } else {
                            let mut opt_check = false;
                            let mut opt_install: Option<updater::UpdateInfo> = None;
                            let mut opt_restart: Option<PathBuf> = None;
                            let mut opt_open_url: Option<String> = None;
                            match &self.updater.state {
                                UpdateState::Checking { .. } => {
                                    status_pill(
                                        ui,
                                        t(
                                            lang,
                                            "Checking GitHub for updates…",
                                            "Recherche de mises à jour sur GitHub…",
                                            "Buscando actualizaciones en GitHub…",
                                            "Ricerca aggiornamenti su GitHub…",
                                            "Suche auf GitHub nach Updates…",
                                        ),
                                        p.accent,
                                    );
                                }
                                UpdateState::Available(info) => {
                                    let msg = match lang {
                                        Language::English => format!("Update available: {}", info.tag_name),
                                        Language::French => format!("Mise à jour disponible : {}", info.tag_name),
                                        Language::Spanish => format!("Actualización disponible: {}", info.tag_name),
                                        Language::Italian => format!("Aggiornamento disponibile: {}", info.tag_name),
                                        Language::German => format!("Update verfügbar: {}", info.tag_name),
                                    };
                                    status_pill(ui, &msg, p.accent);
                                }
                                UpdateState::Downloading { downloaded, total, .. } => {
                                    let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                                    let msg = match lang {
                                        Language::English => format!("Downloading update… {pct}%"),
                                        Language::French => format!("Téléchargement… {pct} %"),
                                        Language::Spanish => format!("Descargando actualización… {pct}%"),
                                        Language::Italian => format!("Download aggiornamento… {pct}%"),
                                        Language::German => format!("Lade Update herunter… {pct} %"),
                                    };
                                    status_pill(ui, &msg, p.accent);
                                }
                                UpdateState::Installing { .. } => {
                                    status_pill(
                                        ui,
                                        t(
                                            lang,
                                            "Installing update…",
                                            "Installation de la mise à jour…",
                                            "Instalando actualización…",
                                            "Installazione aggiornamento…",
                                            "Installiere Update…",
                                        ),
                                        p.accent,
                                    );
                                }
                                UpdateState::ReadyToRestart { version, .. } => {
                                    let msg = match lang {
                                        Language::English => format!("v{version} installed — restart required"),
                                        Language::French => format!("v{version} installée — redémarrage requis"),
                                        Language::Spanish => format!("v{version} instalada — requiere reinicio"),
                                        Language::Italian => format!("v{version} installata — riavvio richiesto"),
                                        Language::German => format!("v{version} installiert — Neustart erforderlich"),
                                    };
                                    status_pill(ui, &msg, p.emerald);
                                }
                                UpdateState::UpToDate { latest, .. } => {
                                    let label = match (lang, latest) {
                                        (Language::English, Some(tag)) => format!("Up to date (latest on GitHub: {tag})"),
                                        (Language::English, None) => "Up to date".to_owned(),
                                        (Language::French, Some(tag)) => format!("À jour (dernière sur GitHub : {tag})"),
                                        (Language::French, None) => "À jour".to_owned(),
                                        (Language::Spanish, Some(tag)) => format!("Al día (última en GitHub: {tag})"),
                                        (Language::Spanish, None) => "Al día".to_owned(),
                                        (Language::Italian, Some(tag)) => format!("Aggiornato (ultima su GitHub: {tag})"),
                                        (Language::Italian, None) => "Aggiornato".to_owned(),
                                        (Language::German, Some(tag)) => format!("Aktuell (neueste auf GitHub: {tag})"),
                                        (Language::German, None) => "Aktuell".to_owned(),
                                    };
                                    status_pill(ui, &label, p.emerald);
                                }
                                UpdateState::Failed { message, .. } => {
                                    status_pill(ui, message, p.berry);
                                }
                                UpdateState::Idle => {
                                    status_pill(
                                        ui,
                                        t(
                                            lang,
                                            "Not checked yet",
                                            "Pas encore vérifié",
                                            "Aún no comprobado",
                                            "Non ancora verificato",
                                            "Noch nicht geprüft",
                                        ),
                                        p.ink_muted,
                                    );
                                }
                            }
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                let busy = self.updater.is_busy();
                                let f_chk = nav.slot();
                                nav.horizontal_step(f_chk, false, true);
                                let r_chk = ui.add_enabled(
                                    !busy,
                                    egui::Button::new(if busy {
                                        t(lang, "Working…", "En cours…", "Trabajando…", "In corso…", "Läuft…")
                                    } else {
                                        t(lang, "Check for Updates", "Vérifier les MAJ", "Buscar actualizaciones", "Cerca aggiornamenti", "Nach Updates suchen")
                                    }),
                                );
                                if (f_chk.apply_ring(ui, &r_chk) && !busy) || r_chk.clicked() {
                                    opt_check = true;
                                }
                                if let UpdateState::Available(info) = &self.updater.state {
                                    if info.asset.is_some() {
                                        let f_up = nav.slot();
                                        nav.horizontal_step(f_up, true, true);
                                        let base = t(
                                            lang,
                                            "Update & Restart",
                                            "Mettre à jour & redémarrer",
                                            "Actualizar y reiniciar",
                                            "Aggiorna e riavvia",
                                            "Updaten & Neustarten",
                                        );
                                        let r_up = primary_button(ui, &format!("{base} ({})", info.tag_name));
                                        if f_up.apply_ring(ui, &r_up) || r_up.clicked() {
                                            opt_install = Some(info.clone());
                                        }
                                    }
                                }
                                if let UpdateState::ReadyToRestart { exe_path, .. } = &self.updater.state {
                                    let f_rs = nav.slot();
                                    nav.horizontal_step(f_rs, true, true);
                                    let r_rs = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(t(
                                                lang,
                                                "Restart Now",
                                                "Redémarrer",
                                                "Reiniciar ahora",
                                                "Riavvia ora",
                                                "Jetzt neu starten",
                                            ))
                                            .color(p.on_emerald)
                                            .font(semibold(15.0)),
                                        )
                                        .fill(p.emerald)
                                        .stroke(egui::Stroke::NONE),
                                    );
                                    if f_rs.apply_ring(ui, &r_rs) || r_rs.clicked() {
                                        opt_restart = Some(exe_path.clone());
                                    }
                                }
                                let f_cl = nav.slot();
                                nav.horizontal_step(f_cl, true, true);
                                let r_cl = ui.button(t(
                                    lang,
                                    "Version History & Patch Notes",
                                    "Historique & notes de version",
                                    "Historial y notas de versión",
                                    "Cronologia e note di rilascio",
                                    "Versionsverlauf & Patchnotes",
                                ));
                                if f_cl.apply_ring(ui, &r_cl) || r_cl.clicked() {
                                    self.changelog_return_page = Page::Options;
                                    self.changelog.reset(false);
                                    self.page = Page::Changelog;
                                }
                                let f_gh = nav.slot();
                                nav.horizontal_step(f_gh, true, false);
                                let r_gh = ui.button(t(
                                    lang,
                                    "GitHub Releases",
                                    "Releases GitHub",
                                    "Versiones GitHub",
                                    "Release GitHub",
                                    "GitHub-Releases",
                                ));
                                if f_gh.apply_ring(ui, &r_gh) || r_gh.clicked() {
                                    opt_open_url = Some(updater::RELEASES_PAGE_URL.to_owned());
                                }
                            });
                            if opt_check {
                                self.updater.start_check(true);
                            }
                            if let Some(info) = opt_install {
                                self.updater.start_update(info);
                            }
                            if let Some(exe) = opt_restart {
                                action = Some(Action::RestartAfterUpdate(exe));
                            }
                            if let Some(url) = opt_open_url {
                                open_external_url(&url);
                            }
                            ui.add_space(10.0);
                            let f = nav.slot();
                            if f.toggled() {
                                settings.updates.check_on_startup = !settings.updates.check_on_startup;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(
                                    lang,
                                    "Check for updates on startup",
                                    "Vérifier les MAJ au démarrage",
                                    "Buscar actualizaciones al iniciar",
                                    "Cerca aggiornamenti all'avvio",
                                    "Beim Start nach Updates suchen",
                                ),
                                t(
                                    lang,
                                    "Check GitHub in the background when opening the main menu.",
                                    "Vérifie GitHub en arrière-plan à l'ouverture du menu.",
                                    "Comprueba GitHub en segundo plano al abrir el menú.",
                                    "Controlla GitHub in background all'apertura del menu.",
                                    "Prüft GitHub im Hintergrund beim Öffnen des Hauptmenüs.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.updates.check_on_startup, lang);
                                },
                            );
                            let f = nav.slot();
                            if f.toggled() {
                                settings.updates.auto_update = !settings.updates.auto_update;
                            }
                            setting_row(
                                ui,
                                row_w,
                                t(
                                    lang,
                                    "Auto-update automatically",
                                    "Mise à jour automatique",
                                    "Actualización automática",
                                    "Aggiornamento automatico",
                                    "Automatische Updates",
                                ),
                                t(
                                    lang,
                                    "Download and install new releases automatically when found.",
                                    "Télécharge et installe automatiquement les nouvelles versions.",
                                    "Descarga e instala nuevas versiones automáticamente.",
                                    "Scarica e installa automaticamente le nuove release.",
                                    "Lädt und installiert neue Versionen automatisch.",
                                ),
                                f,
                                |ui| {
                                    toggle_with_label(ui, &mut settings.updates.auto_update, lang);
                                },
                            );
                        }
                        });
                    });
            }
        }
        self.options_item_count = nav.count.max(1);
        if nav.apply_horizontal_jump(&mut self.options_focus, self.options_item_count) {
            ui.ctx().request_repaint();
        }
        if self.options_focus >= self.options_item_count {
            self.options_focus = self.options_item_count - 1;
        }
        if settings.language != before.language {
            ui.ctx().request_repaint();
        }
        if *settings != before && action.is_none() {
            action = Some(Action::SettingsChanged);
        }
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn level_select_page(
        &mut self,
        ui: &mut egui::Ui,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        pad: GamepadFrame,
        page_nav: PageNav,
        lang: Language,
        actions: &mut Vec<Action>,
    ) {
        let p = current();
        let Ok(game_data) = data else {
            if let Err(e) = data {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(t(
                        lang,
                        "Progress Hub",
                        "Hub de progression",
                        "Centro de progreso",
                        "Hub progressi",
                        "Fortschritts-Hub",
                    ))
                    .font(display(36.0))
                    .color(p.ink),
                );
                ui.add_space(10.0);
                status_pill(
                    ui,
                    t(
                        lang,
                        "Rayman 3 Installation Required",
                        "Installation de Rayman 3 requise",
                        "Se requiere Rayman 3 instalado",
                        "Installazione di Rayman 3 richiesta",
                        "Rayman-3-Installation erforderlich",
                    ),
                    p.berry,
                );
                ui.add_space(10.0);
                ui.colored_label(p.berry, e);
                ui.add_space(10.0);
                let resp = primary_button(
                    ui,
                    t(
                        lang,
                        "Set Rayman 3 Folder",
                        "Choisir le dossier Rayman 3",
                        "Elegir carpeta de Rayman 3",
                        "Imposta cartella Rayman 3",
                        "Rayman-3-Ordner festlegen",
                    ),
                );
                if page_nav.show_focus {
                    paint_focus_ring(ui, resp.rect, 8.0);
                }
                if resp.clicked() || page_nav.activate {
                    self.options_tab = 4;
                    self.options_focus = 0;
                    self.page = Page::Options;
                }
            }
            return;
        };
        self.level_select
            .show(ui, game_data, saves, &self.world_covers, pad, page_nav, lang, actions);
    }

    #[allow(clippy::too_many_arguments)]
    fn play_page(
        &mut self,
        ui: &mut egui::Ui,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        pad: GamepadFrame,
        page_nav: PageNav,
        lang: Language,
        actions: &mut Vec<Action>,
    ) {
        let pal = current();
        let panel_w = ui.max_rect().width().min(860.0);
        ui.set_max_width(panel_w);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(t(lang, "Play", "Jouer", "Jugar", "Gioca", "Spielen"))
                    .font(display(36.0))
                    .color(pal.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pad.connected {
                    let (lb, rb) = match pad.kind {
                        ControllerKind::PlayStation => ("L1", "R1"),
                        ControllerKind::Nintendo => ("L", "R"),
                        _ => ("LB", "RB"),
                    };
                    bumper_badge(ui, rb);
                    ui.label(
                        egui::RichText::new(t(lang, "Save Slot", "Partie", "Ranura", "Slot", "Spielstand"))
                            .font(body(12.5))
                            .color(pal.ink_muted),
                    );
                    bumper_badge(ui, lb);
                }
            });
        });
        ui.add_space(6.0);
        if let Err(e) = data {
            status_pill(
                ui,
                t(
                    lang,
                    "Rayman 3 Installation Required",
                    "Installation de Rayman 3 requise",
                    "Se requiere Rayman 3 instalado",
                    "Installazione di Rayman 3 richiesta",
                    "Rayman-3-Installation erforderlich",
                ),
                pal.berry,
            );
            ui.add_space(10.0);
            ui.colored_label(pal.berry, e);
            ui.add_space(10.0);
            let resp = primary_button(
                ui,
                t(
                    lang,
                    "Set Rayman 3 Folder",
                    "Choisir le dossier Rayman 3",
                    "Elegir carpeta de Rayman 3",
                    "Imposta cartella Rayman 3",
                    "Rayman-3-Ordner festlegen",
                ),
            );
            if page_nav.show_focus {
                paint_focus_ring(ui, resp.rect, 8.0);
            }
            if resp.clicked() || page_nav.activate {
                self.options_tab = 4;
                self.options_focus = 0;
                self.page = Page::Options;
            }
            return;
        }

        // L1 / R1 switches active save slot from anywhere on Page::Play
        if pad.l1_pressed {
            let prev = (saves.active_slot + SLOT_COUNT - 1) % SLOT_COUNT;
            self.confirm_delete_slot = None;
            self.confirm_overwrite_slot = None;
            actions.push(Action::SelectSlot(prev));
        } else if pad.r1_pressed {
            let next = (saves.active_slot + 1) % SLOT_COUNT;
            self.confirm_delete_slot = None;
            self.confirm_overwrite_slot = None;
            actions.push(Action::SelectSlot(next));
        }

        let count = self.play_item_count.max(1);
        if self.play_focus >= count {
            self.play_focus = count - 1;
        }
        let mut moved = false;
        if page_nav.down {
            self.play_focus = (self.play_focus + 1) % count;
            moved = true;
        } else if page_nav.up {
            self.play_focus = (self.play_focus + count - 1) % count;
            moved = true;
        } else if self.play_focus >= 1 && page_nav.right && self.play_focus + 1 < count {
            self.play_focus += 1;
            moved = true;
        } else if self.play_focus >= 2 && page_nav.left {
            self.play_focus -= 1;
            moved = true;
        }
        let mut nav = RowNav::new(
            self.play_focus,
            page_nav.show_focus,
            moved,
            self.play_focus == 0 && page_nav.left,
            self.play_focus == 0 && page_nav.right,
            page_nav.activate,
        );

        let scroll_inner_w = (panel_w - 30.0).max(300.0);
        egui::ScrollArea::vertical()
            .id_salt("play_page_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                scroll_safe_frame().show(ui, |ui| {
                let panel_w = scroll_inner_w;
                ui.set_width(panel_w);
        // Row 0: Compact 3 Campaign Save Slot Cards (Left / Right selects slot when focused)
        let f_slots = nav.slot();
        if f_slots.left {
            let prev = (saves.active_slot + SLOT_COUNT - 1) % SLOT_COUNT;
            self.confirm_delete_slot = None;
            self.confirm_overwrite_slot = None;
            actions.push(Action::SelectSlot(prev));
        } else if f_slots.right {
            let next = (saves.active_slot + 1) % SLOT_COUNT;
            self.confirm_delete_slot = None;
            self.confirm_overwrite_slot = None;
            actions.push(Action::SelectSlot(next));
        }

        let gap = 10.0;
        let card_w = ((panel_w - gap * (SLOT_COUNT as f32 - 1.0)) / SLOT_COUNT as f32)
            .floor()
            .max(160.0);
        let card_h = 98.0;
        let slot_label = slot_word(lang);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for idx in 0..SLOT_COUNT {
                let selected = saves.active_slot == idx;
                let slot_state = saves.slot(idx);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::click());
                if resp.clicked() && !selected {
                    self.confirm_delete_slot = None;
                    self.confirm_overwrite_slot = None;
                    actions.push(Action::SelectSlot(idx));
                }
                let fill = if selected {
                    pal.card_hi
                } else if resp.hovered() {
                    pal.card_hover
                } else {
                    pal.card
                };
                let stroke = if selected && f_slots.highlight {
                    egui::Stroke::new(2.6, pal.ink)
                } else if selected {
                    egui::Stroke::new(2.0, pal.accent)
                } else {
                    egui::Stroke::new(1.0, pal.border)
                };
                let p = ui.painter();
                p.rect_filled(rect, 10.0, fill);
                p.rect_stroke(rect, 10.0, stroke, egui::StrokeKind::Inside);
                if selected && f_slots.highlight {
                    paint_focus_ring(ui, rect, 10.0);
                }

                let inner = rect.shrink2(egui::vec2(12.0, 8.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_width(inner.width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(inner.width(), 18.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(format!("{slot_label} {}", idx + 1))
                                        .font(semibold(13.5))
                                        .color(if selected { pal.ink } else { pal.ink_muted }),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if let Some(s) = slot_state {
                                        if s.end_of_game {
                                            ui.label(egui::RichText::new("★ 100%").font(semibold(12.5)).color(pal.emerald));
                                        } else {
                                            let pct = (s.completion_fraction() * 100.0).round() as u32;
                                            ui.label(egui::RichText::new(format!("{pct}%")).font(semibold(12.5)).color(pal.accent));
                                        }
                                    } else {
                                        ui.label(
                                            egui::RichText::new(t(lang, "Empty", "Vide", "Vacía", "Vuoto", "Leer"))
                                                .font(body(11.5))
                                                .color(pal.ink_muted.gamma_multiply(0.75)),
                                        );
                                    }
                                });
                            },
                        );
                        if let Some(s) = slot_state {
                            let cont = s.continue_level();
                            let (world_name, stage_title) = r3_sim::campaign::find_stage(&cont)
                                .map(|(_, w, st)| (i18n::world_name(w.env, lang), i18n::stage_title(st.id, st.title, lang)))
                                .unwrap_or(("Rayman 3", cont.as_str()));
                            ui.add(egui::Label::new(egui::RichText::new(world_name).font(semibold(13.0)).color(pal.ink)).truncate());
                            ui.add(egui::Label::new(egui::RichText::new(stage_title).font(body(11.5)).color(pal.ink_muted)).truncate());
                            ui.add_space(3.0);
                            let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(inner.width(), 4.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_rect, 2.0, pal.recessed);
                            let frac = s.completion_fraction().max(0.03);
                            let fill_rect = egui::Rect::from_min_size(
                                bar_rect.min,
                                egui::vec2(bar_rect.width() * frac, bar_rect.height()),
                            );
                            ui.painter().rect_filled(fill_rect, 2.0, if s.end_of_game { pal.emerald } else { pal.accent });
                            ui.add_space(2.0);
                            let footer = format!(
                                "{} {} · {}",
                                t(lang, "Score", "Score", "Puntos", "Punti", "Punkte"),
                                group_digits(s.total_score().max(0) as usize),
                                save::format_play_time(s.play_time_secs)
                            );
                            ui.add(egui::Label::new(egui::RichText::new(footer).font(body(11.0)).color(pal.ink_muted)).truncate());
                        } else {
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "No saved progress",
                                    "Aucune sauvegarde",
                                    "Sin progreso guardado",
                                    "Nessun salvataggio",
                                    "Kein Spielstand",
                                ))
                                .font(body(12.5))
                                .color(pal.ink_muted),
                            );
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Select to start here",
                                    "Choisir pour débuter ici",
                                    "Elige para empezar aquí",
                                    "Seleziona per iniziare qui",
                                    "Zum Starten auswählen",
                                ))
                                .font(body(11.0))
                                .color(pal.ink_muted.gamma_multiply(0.75)),
                            );
                        }
                    },
                );
                ui.advance_cursor_after_rect(rect);
            }
        });

        ui.add_space(16.0);
        let slot = saves.active_slot;
        let active_save = saves.slot(slot);

        // Two primary launch options: 1) Start / Continue Current Chapter, 2) Quick Load (F9)
        let option_gap = 14.0;
        let opt_w = ((panel_w - option_gap) * 0.5).floor().max(240.0);
        let opt_min_h = 216.0;
        ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = option_gap;

                // Option 1: Start / Continue Current Chapter
                let f_cont = nav.slot();
                ui.allocate_ui_with_layout(
                    egui::vec2(opt_w, opt_min_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::NONE
                            .fill(pal.card_fill())
                            .stroke(if f_cont.highlight {
                                egui::Stroke::new(2.2, pal.accent)
                            } else {
                                egui::Stroke::new(1.4, pal.accent.gamma_multiply(0.5))
                            })
                            .corner_radius(14.0)
                            .inner_margin(egui::Margin::symmetric(20, 18))
                            .show(ui, |ui| {
                                let inner_w = (opt_w - 40.0).max(180.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(opt_min_h - 36.0);
                                let (world_opt, stage_title, pct, summary_line, btn_label) = if let Some(s) = active_save {
                                    let cont = s.continue_level();
                                    let found = r3_sim::campaign::find_stage(&cont);
                                    let world = found.map(|(_, w, _)| w);
                                    let st_title = found.map_or(cont.as_str(), |(_, _, st)| i18n::stage_title(st.id, st.title, lang));
                                    let pct = (s.completion_fraction() * 100.0).round() as u32;
                                    let counts = s.campaign_counts();
                                    let line = format!(
                                        "{} {}/{} · {} {}/{} · {}",
                                        t(lang, "Cages", "Cages", "Jaulas", "Gabbie", "Käfige"),
                                        counts.cages_found,
                                        counts.cages_total,
                                        t(lang, "Secrets", "Secrets", "Secretos", "Segreti", "Geheimnisse"),
                                        counts.secrets_found,
                                        counts.secrets_total,
                                        save::format_play_time(s.play_time_secs)
                                    );
                                    let play_word = t(lang, "Play", "Jouer", "Jugar", "Gioca", "Spielen");
                                    (world, st_title.to_owned(), Some(pct), line, format!("{play_word} · {st_title}"))
                                } else {
                                    (
                                        r3_sim::campaign::world_by_env(1),
                                        i18n::stage_title("intro_10", "Glade of Dreams", lang).to_owned(),
                                        None,
                                        t(
                                            lang,
                                            "Starts a fresh campaign from World 1 with auto-save.",
                                            "Lance une nouvelle campagne dès le Monde 1 avec sauvegarde auto.",
                                            "Inicia una campaña nueva desde el Mundo 1 con autoguardado.",
                                            "Avvia una nuova campagna dal Mondo 1 con salvataggio automatico.",
                                            "Startet eine neue Kampagne ab Welt 1 mit Auto-Speichern.",
                                        )
                                        .to_owned(),
                                        format!(
                                            "{} ({slot_label} {})",
                                            t(
                                                lang,
                                                "Start New Campaign",
                                                "Nouvelle campagne",
                                                "Nueva campaña",
                                                "Nuova campagna",
                                                "Neue Kampagne",
                                            ),
                                            slot + 1
                                        ),
                                    )
                                };

                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(t(
                                            lang,
                                            "CURRENT CHAPTER",
                                            "CHAPITRE ACTUEL",
                                            "CAPÍTULO ACTUAL",
                                            "CAPITOLO ATTUALE",
                                            "AKTUELLES KAPITEL",
                                        ))
                                        .font(semibold(11.5))
                                        .color(pal.accent),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let Some(s) = active_save {
                                            if s.end_of_game {
                                                ui.label(
                                                    egui::RichText::new(t(
                                                        lang,
                                                        "★ Complete",
                                                        "★ Terminé",
                                                        "★ Completado",
                                                        "★ Completato",
                                                        "★ Fertig",
                                                    ))
                                                    .font(semibold(12.0))
                                                    .color(pal.emerald),
                                                );
                                            } else if let Some(p) = pct {
                                                ui.label(egui::RichText::new(format!("{p}%")).font(semibold(12.0)).color(pal.accent));
                                            }
                                        } else {
                                            ui.label(
                                                egui::RichText::new(t(
                                                    lang,
                                                    "New Slot",
                                                    "Nouvelle partie",
                                                    "Ranura nueva",
                                                    "Nuovo slot",
                                                    "Neuer Platz",
                                                ))
                                                .font(semibold(12.0))
                                                .color(pal.ink_muted),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(10.0);

                                ui.horizontal(|ui| {
                                    if let Some(w) = world_opt {
                                        let (art_r, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
                                        progress::paint_world_cover(
                                            ui.painter(),
                                            art_r,
                                            w,
                                            self.world_covers.texture(w.env, true),
                                            true,
                                            10.0,
                                        );
                                        ui.add_space(8.0);
                                    }
                                    ui.vertical(|ui| {
                                        ui.set_width((inner_w - 80.0).max(120.0));
                                        ui.spacing_mut().item_spacing.y = 3.0;
                                        let w_name = world_opt.map_or("Rayman 3", |w| i18n::world_name(w.env, lang));
                                        ui.label(egui::RichText::new(w_name).font(semibold(18.0)).color(pal.ink));
                                        ui.label(egui::RichText::new(&stage_title).font(semibold(14.5)).color(pal.accent));
                                    });
                                });

                                ui.add_space(10.0);
                                ui.label(egui::RichText::new(summary_line).font(body(12.5)).color(pal.ink_muted));
                                ui.add_space(14.0);

                                let r_cont = ui.add(
                                    egui::Button::new(egui::RichText::new(btn_label).color(pal.on_accent).font(semibold(15.0)))
                                        .fill(pal.accent)
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(8.0)
                                        .min_size(egui::vec2(inner_w, 40.0)),
                                );
                                if f_cont.apply_ring(ui, &r_cont) || r_cont.clicked() {
                                    self.confirm_delete_slot = None;
                                    self.confirm_overwrite_slot = None;
                                    if active_save.is_some() {
                                        actions.push(Action::ContinueCampaign { slot });
                                    } else {
                                        actions.push(Action::NewCampaign { slot });
                                    }
                                }
                            });
                    },
                );

                // Option 2: Quick Load (F9)
                let qs_accent = pal.cyan;
                let has_qs = saves.quicksave.is_some();
                let f_qs = if has_qs { nav.slot() } else { SlotFocus::disabled() };
                ui.allocate_ui_with_layout(
                    egui::vec2(opt_w, opt_min_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::NONE
                            .fill(if has_qs { pal.card_fill() } else { pal.locked_card })
                            .stroke(if f_qs.highlight {
                                egui::Stroke::new(2.2, qs_accent)
                            } else if has_qs {
                                egui::Stroke::new(1.4, qs_accent.gamma_multiply(0.55))
                            } else {
                                egui::Stroke::new(1.0, pal.border.gamma_multiply(0.75))
                            })
                            .corner_radius(14.0)
                            .inner_margin(egui::Margin::symmetric(20, 18))
                            .show(ui, |ui| {
                                let inner_w = (opt_w - 40.0).max(180.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(opt_min_h - 36.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(t(
                                            lang,
                                            "QUICK LOAD (F9)",
                                            "CHARGEMENT RAPIDE (F9)",
                                            "CARGA RÁPIDA (F9)",
                                            "CARICAMENTO RAPIDO (F9)",
                                            "SCHNELLLADEN (F9)",
                                        ))
                                        .font(semibold(11.5))
                                        .color(if has_qs { qs_accent } else { pal.ink_muted.gamma_multiply(0.7) }),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let Some(qs) = saves.quicksave.as_ref() {
                                            if let Some(qs_slot) = qs.slot {
                                                ui.label(
                                                    egui::RichText::new(format!("{slot_label} {}", qs_slot + 1))
                                                        .font(semibold(12.0))
                                                        .color(pal.ink_muted),
                                                );
                                            }
                                        }
                                    });
                                });
                                ui.add_space(10.0);

                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let qs_found = r3_sim::campaign::find_stage(&qs.level);
                                    let qs_world = qs_found.map(|(_, w, _)| w);
                                    ui.horizontal(|ui| {
                                        if let Some(w) = qs_world {
                                            let (art_r, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
                                            progress::paint_world_cover(
                                                ui.painter(),
                                                art_r,
                                                w,
                                                self.world_covers.texture(w.env, true),
                                                true,
                                                10.0,
                                            );
                                            ui.add_space(8.0);
                                        }
                                        ui.vertical(|ui| {
                                            ui.set_width((inner_w - 80.0).max(120.0));
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            let w_name = qs_world.map_or(
                                                t(
                                                    lang,
                                                    "Saved Position",
                                                    "Position enregistrée",
                                                    "Posición guardada",
                                                    "Posizione salvata",
                                                    "Gespeicherte Position",
                                                ),
                                                |w| i18n::world_name(w.env, lang),
                                            );
                                            ui.label(egui::RichText::new(w_name).font(semibold(18.0)).color(pal.ink));
                                            ui.label(
                                                egui::RichText::new(quicksave_stage_title_in(qs, lang))
                                                    .font(semibold(14.5))
                                                    .color(qs_accent),
                                            );
                                        });
                                    });
                                    ui.add_space(10.0);
                                    let qs_time = format_quicksave_time_in(qs, lang);
                                    let qs_desc = match lang {
                                        Language::English => format!("Saved {qs_time} · Exact spot on foot"),
                                        Language::French => format!("Sauvegardé {qs_time} · Position exacte"),
                                        Language::Spanish => format!("Guardado {qs_time} · Punto exacto a pie"),
                                        Language::Italian => format!("Salvato {qs_time} · Punto esatto a piedi"),
                                        Language::German => format!("Gespeichert {qs_time} · Exakte Stelle zu Fuß"),
                                    };
                                    ui.label(egui::RichText::new(qs_desc).font(body(12.5)).color(pal.ink_muted));
                                    ui.add_space(14.0);
                                    let r_qs = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(t(
                                                lang,
                                                "Load Quicksave",
                                                "Charger sauvegarde rapide",
                                                "Cargar guardado rápido",
                                                "Carica salvataggio rapido",
                                                "Schnellspeicherung laden",
                                            ))
                                            .font(semibold(15.0))
                                            .color(pal.on_cyan),
                                        )
                                        .fill(qs_accent)
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(8.0)
                                        .min_size(egui::vec2(inner_w, 40.0)),
                                    );
                                    if f_qs.apply_ring(ui, &r_qs) || r_qs.clicked() {
                                        self.confirm_delete_slot = None;
                                        self.confirm_overwrite_slot = None;
                                        actions.push(Action::LoadQuicksave);
                                    }
                                } else {
                                    ui.add_space(12.0);
                                    ui.label(
                                        egui::RichText::new(t(
                                            lang,
                                            "No Quicksave Yet",
                                            "Aucune sauvegarde rapide",
                                            "Sin guardado rápido",
                                            "Nessun salvataggio rapido",
                                            "Keine Schnellspeicherung",
                                        ))
                                        .font(semibold(18.0))
                                        .color(pal.ink_muted.gamma_multiply(0.85)),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(t(
                                            lang,
                                            "Press F5 while grounded on foot in-game to capture an instant snapshot of your exact position.",
                                            "Appuyez sur F5 au sol en jeu pour enregistrer instantanément votre position exacte.",
                                            "Pulsa F5 en tierra durante la partida para guardar tu posición exacta al instante.",
                                            "Premi F5 a terra durante la partita per salvare istantaneamente la tua posizione esatta.",
                                            "Drücke F5 am Boden im Spiel, um deine exakte Position sofort zu sichern.",
                                        ))
                                        .font(body(13.0))
                                        .color(pal.ink_muted.gamma_multiply(0.78)),
                                    );
                                    ui.add_space(24.0);
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new(
                                            egui::RichText::new(t(
                                                lang,
                                                "No Quicksave Available",
                                                "Aucune sauvegarde rapide",
                                                "No disponible",
                                                "Non disponibile",
                                                "Nicht verfügbar",
                                            ))
                                            .font(semibold(14.0))
                                            .color(pal.ink_muted.gamma_multiply(0.65)),
                                        )
                                        .fill(pal.recessed)
                                        .corner_radius(8.0)
                                        .min_size(egui::vec2(inner_w, 40.0)),
                                    );
                                }
                            });
                    },
                );
            },
        );

        ui.add_space(14.0);

        // Secondary bar: shortcut to Progress Hub (Level Select) + Slot management
        ui.horizontal_wrapped(|ui| {
            let f_ls = nav.slot();
            let r_ls = ui.add(
                egui::Button::new(
                    egui::RichText::new(t(
                        lang,
                        "Open Level Select & Progress Hub →",
                        "Ouvrir Niveaux & Progression →",
                        "Abrir Niveles y Progreso →",
                        "Apri Livelli e Progressi →",
                        "Levelauswahl & Fortschritt öffnen →",
                    ))
                    .font(semibold(14.0))
                    .color(pal.ink),
                )
                .fill(pal.surface_hi)
                .stroke(egui::Stroke::new(1.0, pal.accent.gamma_multiply(0.45)))
                .corner_radius(8.0)
                .min_size(egui::vec2(0.0, 34.0)),
            );
            if f_ls.apply_ring(ui, &r_ls) || r_ls.clicked() {
                self.confirm_delete_slot = None;
                self.confirm_overwrite_slot = None;
                self.level_select.open_for_save(active_save);
                self.page = Page::LevelSelect;
            }

            if active_save.is_some() {
                if self.confirm_overwrite_slot == Some(slot) {
                    let q_reset = match lang {
                        Language::English => format!("Reset Slot {}?", slot + 1),
                        Language::French => format!("Réinitialiser Partie {} ?", slot + 1),
                        Language::Spanish => format!("¿Reiniciar Ranura {}?", slot + 1),
                        Language::Italian => format!("Azzerare Slot {}?", slot + 1),
                        Language::German => format!("Platz {} zurücksetzen?", slot + 1),
                    };
                    ui.label(egui::RichText::new(q_reset).color(pal.accent).font(semibold(13.5)));
                    let f_cr = nav.slot();
                    let r_cr = ui.add(
                        egui::Button::new(
                            egui::RichText::new(t(
                                lang,
                                "Confirm Reset",
                                "Confirmer",
                                "Confirmar reinicio",
                                "Conferma",
                                "Zurücksetzen",
                            ))
                            .color(pal.on_berry)
                            .font(semibold(13.5)),
                        )
                        .fill(pal.berry)
                        .stroke(egui::Stroke::NONE),
                    );
                    if f_cr.apply_ring(ui, &r_cr) || r_cr.clicked() {
                        self.confirm_overwrite_slot = None;
                        actions.push(Action::NewCampaign { slot });
                    }
                    let f_cc = nav.slot();
                    let r_cc = ui.button(t(lang, "Cancel", "Annuler", "Cancelar", "Annulla", "Abbrechen"));
                    if f_cc.apply_ring(ui, &r_cc) || r_cc.clicked() {
                        self.confirm_overwrite_slot = None;
                    }
                } else {
                    let f_nc = nav.slot();
                    let r_nc = ui.button(t(
                        lang,
                        "New Campaign",
                        "Nouvelle campagne",
                        "Nueva campaña",
                        "Nuova campagna",
                        "Neue Kampagne",
                    ));
                    if f_nc.apply_ring(ui, &r_nc) || r_nc.clicked() {
                        self.confirm_delete_slot = None;
                        self.confirm_overwrite_slot = Some(slot);
                    }
                }

                if self.confirm_delete_slot == Some(slot) {
                    let q_del = match lang {
                        Language::English => format!("Delete Slot {}?", slot + 1),
                        Language::French => format!("Supprimer Partie {} ?", slot + 1),
                        Language::Spanish => format!("¿Eliminar Ranura {}?", slot + 1),
                        Language::Italian => format!("Eliminare Slot {}?", slot + 1),
                        Language::German => format!("Platz {} löschen?", slot + 1),
                    };
                    ui.label(egui::RichText::new(q_del).color(pal.berry).font(semibold(13.5)));
                    let f_cd = nav.slot();
                    let r_cd = ui.add(
                        egui::Button::new(
                            egui::RichText::new(t(
                                lang,
                                "Confirm Delete",
                                "Supprimer",
                                "Confirmar borrado",
                                "Conferma",
                                "Endgültig löschen",
                            ))
                            .color(pal.on_berry)
                            .font(semibold(13.5)),
                        )
                        .fill(pal.berry)
                        .stroke(egui::Stroke::NONE),
                    );
                    if f_cd.apply_ring(ui, &r_cd) || r_cd.clicked() {
                        self.confirm_delete_slot = None;
                        actions.push(Action::DeleteSlot(slot));
                    }
                    let f_cc = nav.slot();
                    let r_cc = ui.button(t(lang, "Cancel", "Annuler", "Cancelar", "Annulla", "Abbrechen"));
                    if f_cc.apply_ring(ui, &r_cc) || r_cc.clicked() {
                        self.confirm_delete_slot = None;
                    }
                } else {
                    let f_ds = nav.slot();
                    let r_ds = ui.add(egui::Button::new(
                        egui::RichText::new(t(
                            lang,
                            "Delete Slot",
                            "Supprimer la partie",
                            "Eliminar ranura",
                            "Elimina slot",
                            "Spielstand löschen",
                        ))
                        .color(pal.berry),
                    ));
                    if f_ds.apply_ring(ui, &r_ds) || r_ds.clicked() {
                        self.confirm_overwrite_slot = None;
                        self.confirm_delete_slot = Some(slot);
                    }
                }
            }
        });

        // Rolling 3-slot automatic stage-entry checkpoint backups for this slot.
        let checkpoints = saves.checkpoints(slot);
        if !checkpoints.is_empty() {
            ui.add_space(12.0);
            egui::Frame::NONE
                .fill(pal.card_fill())
                .stroke(egui::Stroke::new(1.0, pal.border))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 32.0).max(260.0));
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(t(
                                lang,
                                "STAGE CHECKPOINT BACKUPS",
                                "SAUVEGARDES DE POINTS DE CONTRÔLE",
                                "COPIAS DE PUNTOS DE CONTROL",
                                "BACKUP CHECKPOINT LIVELLI",
                                "LEVEL-CHECKPOINT-BACKUPS",
                            ))
                            .font(semibold(11.5))
                            .color(pal.ink_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(t(
                                    lang,
                                    "Auto-saved on stage entry (last 3)",
                                    "Auto-sauvegardés à l'entrée (3 derniers)",
                                    "Autoguardados al entrar (últimos 3)",
                                    "Salvati automaticamente (ultimi 3)",
                                    "Automatisch beim Betreten (letzte 3)",
                                ))
                                .font(body(11.5))
                                .color(pal.ink_muted.gamma_multiply(0.8)),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    for cp in &checkpoints {
                        let f_cp = nav.slot();
                        let stage_label = r3_sim::campaign::find_stage(&cp.level)
                            .map(|(_, w, st)| {
                                format!(
                                    "{} · {}",
                                    i18n::world_name(w.env, lang),
                                    i18n::stage_title(st.id, st.title, lang)
                                )
                            })
                            .unwrap_or_else(|| cp.level.clone());
                        let age = format_saved_age_in(cp.updated_epoch_secs, lang);
                        let meta_line = if age.is_empty() {
                            format!(
                                "{} {} · {} {}",
                                t(lang, "Score", "Score", "Puntos", "Punti", "Punkte"),
                                group_digits(cp.score.max(0) as usize),
                                t(lang, "Cages", "Cages", "Jaulas", "Gabbie", "Käfige"),
                                cp.cages.max(0),
                            )
                        } else {
                            format!(
                                "{} {} · {} {} · {age}",
                                t(lang, "Score", "Score", "Puntos", "Punti", "Punkte"),
                                group_digits(cp.score.max(0) as usize),
                                t(lang, "Cages", "Cages", "Jaulas", "Gabbie", "Käfige"),
                                cp.cages.max(0),
                            )
                        };
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(egui::RichText::new(&stage_label).font(semibold(13.5)).color(pal.ink));
                                ui.label(egui::RichText::new(&meta_line).font(body(11.5)).color(pal.ink_muted));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let r_cp = ui.button(t(
                                    lang,
                                    "Restore",
                                    "Restaurer",
                                    "Restaurar",
                                    "Ripristina",
                                    "Laden",
                                ));
                                if f_cp.apply_ring(ui, &r_cp) || r_cp.clicked() {
                                    self.confirm_delete_slot = None;
                                    self.confirm_overwrite_slot = None;
                                    actions.push(Action::RestoreCheckpoint { slot, index: cp.index });
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
        }
                });
            });

        self.play_item_count = nav.count.max(1);
        if self.play_focus >= self.play_item_count {
            self.play_focus = self.play_item_count - 1;
        }
    }
}

fn slot_word(lang: Language) -> &'static str {
    t(lang, "Slot", "Partie", "Ranura", "Slot", "Platz")
}

fn slot_word_upper(lang: Language) -> &'static str {
    t(lang, "SLOT", "PARTIE", "RANURA", "SLOT", "PLATZ")
}

fn menu_size_options(lang: Language) -> [(&'static str, f32); 4] {
    [
        (t(lang, "Small", "Petit", "Pequeño", "Piccolo", "Klein"), 0.85),
        (t(lang, "Normal", "Normal", "Normal", "Normale", "Normal"), 1.0),
        (t(lang, "Large", "Grand", "Grande", "Grande", "Groß"), 1.2),
        (t(lang, "Larger", "Très grand", "Enorme", "Enorme", "Sehr groß"), 1.4),
    ]
}

/// Concise DLSS pill labels sized to fit all 6 options inside the Graphics row without overflow.
fn dlss_pill_label(mode: DlssMode, lang: Language) -> &'static str {
    match mode {
        DlssMode::Off => t(lang, "Off", "Non", "No", "No", "Aus"),
        DlssMode::Dlaa => "DLAA",
        DlssMode::Quality => t(lang, "Quality", "Qualité", "Calidad", "Qualità", "Qualität"),
        DlssMode::Balanced => t(lang, "Bal", "Équil.", "Equil.", "Bil.", "Ausg."),
        DlssMode::Performance => t(lang, "Perf", "Perf.", "Rend.", "Prest.", "Leist."),
        DlssMode::UltraPerformance => "Ultra",
    }
}

fn toggle_with_label(ui: &mut egui::Ui, on: &mut bool, lang: Language) -> egui::Response {
    let p = current();
    let resp = toggle(ui, on);
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(i18n::on_off(*on, lang))
            .font(semibold(13.0))
            .color(if *on { p.accent } else { p.ink_muted }),
    );
    resp
}

fn bind_key_label(key: BindKey, lang: Language) -> &'static str {
    match key {
        BindKey::Space => t(lang, "Space", "Espace", "Espacio", "Spazio", "Leertaste"),
        BindKey::Enter => t(lang, "Enter", "Entrée", "Intro", "Invio", "Enter"),
        BindKey::Backspace => t(lang, "Backspace", "Retour arr.", "Retroceso", "Backspace", "Rücktaste"),
        BindKey::Shift => t(lang, "Shift", "Maj", "Mayús", "Maiusc", "Umschalt"),
        BindKey::Ctrl => t(lang, "Ctrl", "Ctrl", "Ctrl", "Ctrl", "Strg"),
        BindKey::ArrowUp => t(lang, "Up", "Haut", "Arriba", "Su", "Hoch"),
        BindKey::ArrowDown => t(lang, "Down", "Bas", "Abajo", "Giù", "Runter"),
        BindKey::ArrowLeft => t(lang, "Left", "Gauche", "Izq.", "Sinistra", "Links"),
        BindKey::ArrowRight => t(lang, "Right", "Droite", "Der.", "Destra", "Rechts"),
        other => other.label(),
    }
}

fn font_role_label(role: Role, lang: Language) -> &'static str {
    match role {
        Role::MenuTitle => t(lang, "Menu titles", "Titres des menus", "Títulos de menú", "Titoli menu", "Menütitel"),
        Role::MenuText => t(lang, "Menu text", "Texte des menus", "Texto de menú", "Testo menu", "Menütext"),
        Role::MenuTextBold => t(lang, "Menu text, bold", "Texte des menus (gras)", "Texto de menú (negrita)", "Testo menu (grassetto)", "Menütext (fett)"),
        Role::GameText => t(lang, "Game text", "Texte en jeu", "Texto del juego", "Testo di gioco", "Spieltext"),
        Role::SmallText => t(lang, "Small text", "Petit texte", "Texto pequeño", "Testo piccolo", "Kleiner Text"),
        Role::Titles => t(lang, "Title images", "Titres en images", "Imágenes de título", "Immagini titolo", "Titelgrafiken"),
    }
}

fn font_role_about(role: Role, lang: Language) -> &'static str {
    match role {
        Role::MenuTitle => t(
            lang,
            "Headings and entries of the menus.",
            "Titres et entrées principales des menus.",
            "Encabezados y entradas de los menús.",
            "Intestazioni e voci dei menu.",
            "Überschriften und Einträge in den Menüs.",
        ),
        Role::MenuText => t(
            lang,
            "Body text of the menus.",
            "Texte courant des menus.",
            "Texto principal de los menús.",
            "Testo principale dei menu.",
            "Fließtext in den Menüs.",
        ),
        Role::MenuTextBold => t(
            lang,
            "Buttons and labels in the menus.",
            "Boutons et libellés dans les menus.",
            "Botones y etiquetas en los menús.",
            "Pulsanti ed etichette nei menu.",
            "Schaltflächen und Beschriftungen in den Menüs.",
        ),
        Role::GameText => t(
            lang,
            "Dialogue, messages and the HUD. Replaces the game's font sheet texts/typoray3.",
            "Dialogues, messages et HUD. Remplace la feuille bitmap texts/typoray3.",
            "Diálogos, mensajes y HUD. Sustituye la hoja bitmap texts/typoray3.",
            "Dialoghi, messaggi e HUD. Sostituisce il foglio bitmap texts/typoray3.",
            "Dialoge, Meldungen und HUD. Ersetzt die Bitmap-Schrift texts/typoray3.",
        ),
        Role::SmallText => t(
            lang,
            "Small print. Replaces the game's font sheet polices.",
            "Petits caractères. Remplace la feuille bitmap polices.",
            "Letra pequeña. Sustituye la hoja bitmap polices.",
            "Testo piccolo. Sostituisce il foglio bitmap polices.",
            "Kleingedrucktes. Ersetzt die Bitmap-Schrift polices.",
        ),
        Role::Titles => t(
            lang,
            "Text that the game draws as images: \"Stage clear\", the mini-game names.",
            "Texte affiché en image par le jeu : « Niveau terminé », noms des mini-jeux.",
            "Texto que el juego muestra como imagen: «Fase completada», minijuegos.",
            "Testo mostrato come immagine: «Livello completato», nomi dei minigiochi.",
            "Als Bild gezeichnete Texte: „Level geschafft“, Minispiel-Titel.",
        ),
    }
}

fn font_role_sample(role: Role, lang: Language) -> &'static str {
    match role {
        Role::MenuTitle => t(lang, "Options", "Options", "Opciones", "Opzioni", "Optionen"),
        Role::MenuText | Role::MenuTextBold => t(
            lang,
            "Fullscreen, vertical sync, menu size",
            "Plein écran, synchro verticale, taille du menu",
            "Pantalla completa, sincronización vertical, escala",
            "Schermo intero, sincronia verticale, scala menu",
            "Vollbild, vertikale Synchronisation, Menügröße",
        ),
        Role::GameText => t(
            lang,
            "The quick brown fox jumps over the lazy dog. 0123456789 ÀÉÎÕÜ ß!?",
            "Portez ce vieux whisky au juge blond qui fume. 0123456789 ÀÉÈÊÇŒ!?",
            "El veloz murciélago hindú comía feliz cardillo y kiwi. 0123456789 ÑÁÉÍÓÚ!?",
            "Ma la volpe col suo balzo ha raggiunto il quieto Fido. 0123456789 ÀÈÉÌÒÙ!?",
            "Zwölf Boxkämpfer jagen Viktor quer über den großen Sylter Deich. 0123456789 ÄÖÜß!?",
        ),
        Role::SmallText => "ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789",
        Role::Titles => t(
            lang,
            "STAGE CLEAR",
            "NIVEAU TERMINÉ",
            "FASE COMPLETADA",
            "LIVELLO COMPLETATO",
            "LEVEL GESCHAFFT",
        ),
    }
}

fn format_saved_age_in(epoch_secs: u64, lang: Language) -> String {
    if epoch_secs == 0 {
        return String::new();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let delta = now.saturating_sub(epoch_secs);
    if delta < 60 {
        t(lang, "Just now", "À l'instant", "Ahora mismo", "Proprio ora", "Gerade eben").to_owned()
    } else if delta < 3600 {
        let m = delta / 60;
        match lang {
            Language::English => format!("{m}m ago"),
            Language::French => format!("il y a {m} min"),
            Language::Spanish => format!("hace {m} min"),
            Language::Italian => format!("{m} min fa"),
            Language::German => format!("vor {m} Min."),
        }
    } else if delta < 86400 {
        let h = delta / 3600;
        match lang {
            Language::English => format!("{h}h ago"),
            Language::French => format!("il y a {h} h"),
            Language::Spanish => format!("hace {h} h"),
            Language::Italian => format!("{h} h fa"),
            Language::German => format!("vor {h} Std."),
        }
    } else {
        let d = delta / 86400;
        match lang {
            Language::English => format!("{d}d ago"),
            Language::French => format!("il y a {d} j"),
            Language::Spanish => format!("hace {d} d"),
            Language::Italian => format!("{d} g fa"),
            Language::German => format!("vor {d} T."),
        }
    }
}

fn format_quicksave_time_in(qs: &save::QuicksaveMeta, lang: Language) -> String {
    let base = if !qs.saved_time_display.is_empty() {
        qs.saved_time_display.clone()
    } else if qs.saved_epoch_secs > 0 {
        save::format_local_datetime(qs.saved_epoch_secs)
    } else {
        String::new()
    };
    let age = format_saved_age_in(qs.saved_epoch_secs, lang);
    match (base.is_empty(), age.is_empty()) {
        (false, false) => format!("{base} ({age})"),
        (false, true) => base,
        (true, false) => age,
        (true, true) => t(lang, "Saved", "Sauvegardé", "Guardado", "Salvato", "Gespeichert").to_owned(),
    }
}

fn quicksave_stage_title_in(qs: &save::QuicksaveMeta, lang: Language) -> String {
    r3_sim::campaign::find_stage(&qs.level)
        .map(|(_, _, st)| i18n::stage_title(st.id, st.title, lang).to_owned())
        .unwrap_or_else(|| qs.level.clone())
}

fn quicksave_world_and_stage_in(qs: &save::QuicksaveMeta, lang: Language) -> String {
    r3_sim::campaign::find_stage(&qs.level)
        .map(|(_, w, st)| format!("{} · {}", i18n::world_name(w.env, lang), i18n::stage_title(st.id, st.title, lang)))
        .unwrap_or_else(|| qs.level.clone())
}

/// Per-frame directional + confirm navigation snapshot passed into menu sub-pages.
#[derive(Debug, Clone, Copy, Default)]
struct PageNav {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    activate: bool,
    show_focus: bool,
}

/// Linear focus cursor over the enabled interactive rows/buttons of a menu page or settings tab.
pub(crate) struct RowNav {
    focus: usize,
    show_focus: bool,
    moved: bool,
    left: bool,
    right: bool,
    activate: bool,
    pub(crate) count: usize,
    horizontal_jump: i32,
}

impl RowNav {
    pub(crate) fn new(focus: usize, show_focus: bool, moved: bool, left: bool, right: bool, activate: bool) -> Self {
        Self { focus, show_focus, moved, left, right, activate, count: 0, horizontal_jump: 0 }
    }

    pub(crate) fn show_focus(&self) -> bool {
        self.show_focus
    }

    pub(crate) fn slot(&mut self) -> SlotFocus {
        let idx = self.count;
        self.count += 1;
        let is_focus = idx == self.focus;
        SlotFocus {
            highlight: is_focus && self.show_focus,
            should_scroll: is_focus && self.moved,
            left: is_focus && self.left,
            right: is_focus && self.right,
            activate: is_focus && self.activate,
        }
    }

    /// Allows D-Pad/Arrow Left & Right to move between adjacent buttons inside a horizontal button strip.
    pub(crate) fn horizontal_step(&mut self, slot: SlotFocus, can_left: bool, can_right: bool) {
        if slot.left && can_left {
            self.horizontal_jump = -1;
        } else if slot.right && can_right {
            self.horizontal_jump = 1;
        }
    }

    /// Applies any queued horizontal button-strip focus jump and returns `true` when focus changed.
    pub(crate) fn apply_horizontal_jump(&self, focus: &mut usize, count: usize) -> bool {
        if self.horizontal_jump == 0 || count == 0 {
            return false;
        }
        let next = (*focus as isize + self.horizontal_jump as isize).clamp(0, (count - 1) as isize) as usize;
        if next != *focus {
            *focus = next;
            true
        } else {
            false
        }
    }
}

/// Focus and controller/keyboard action state for a single interactive row or button.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SlotFocus {
    pub(crate) highlight: bool,
    pub(crate) should_scroll: bool,
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) activate: bool,
}

impl SlotFocus {
    pub(crate) fn disabled() -> Self {
        Self::default()
    }

    /// True if a boolean toggle on this focused row was flipped via Confirm or Left/Right.
    pub(crate) fn toggled(self) -> bool {
        self.activate || self.left || self.right
    }

    /// Direction (`-1` or `+1`) to step a segmented selector (`Left`/`Right` or `Confirm` cycles forward).
    pub(crate) fn cycle_delta(self) -> Option<i32> {
        if self.left {
            Some(-1)
        } else if self.right || self.activate {
            Some(1)
        } else {
            None
        }
    }

    /// Direction (`-1.0` or `+1.0`) to step a numeric slider via `Left`/`Right`.
    pub(crate) fn slider_delta(self) -> Option<f32> {
        if self.left {
            Some(-1.0)
        } else if self.right {
            Some(1.0)
        } else {
            None
        }
    }

    /// Draws an unmistakable accent highlight ring around a focused button, scrolls it into view
    /// if focus just moved to it, and returns `true` when activated by controller/keyboard.
    pub(crate) fn apply_ring(self, ui: &mut egui::Ui, resp: &egui::Response) -> bool {
        if self.highlight {
            paint_focus_ring(ui, resp.rect, 8.0);
        }
        if self.should_scroll {
            ui.scroll_to_rect(resp.rect.expand(14.0), None);
        }
        self.activate
    }

    /// Paints a subtle glowing highlight backdrop and left accent bar for a focused settings row.
    pub(crate) fn paint_row_bg(self, ui: &mut egui::Ui, row: Rect) {
        let p = current();
        if self.highlight {
            let bg = row.shrink2(Vec2::new(0.0, 2.0));
            ui.painter().rect_filled(bg, 8.0, p.surface_hi.gamma_multiply(if p.dark { 0.55 } else { 0.85 }));
            ui.painter().rect_stroke(bg, 8.0, egui::Stroke::new(1.2, p.accent.gamma_multiply(0.85)), egui::StrokeKind::Inside);
            let bar = Rect::from_min_size(Pos2::new(bg.min.x + 1.0, bg.min.y + 6.0), Vec2::new(3.5, (bg.height() - 12.0).max(4.0)));
            ui.painter().rect_filled(bar, 2.0, p.accent);
        }
        if self.should_scroll {
            ui.scroll_to_rect(row.expand(14.0), None);
        }
    }
}

pub(crate) fn paint_focus_ring(ui: &egui::Ui, rect: Rect, rounding: f32) {
    let p = current();
    ui.painter().rect_stroke(
        rect.expand(2.5),
        rounding + 2.0,
        egui::Stroke::new(2.5, p.ink),
        egui::StrokeKind::Outside,
    );
    ui.painter().rect_stroke(
        rect.expand(1.0),
        rounding + 1.0,
        egui::Stroke::new(1.5, p.accent),
        egui::StrokeKind::Outside,
    );
}

pub(crate) fn bumper_badge(ui: &mut egui::Ui, text: &str) {
    let p = current();
    egui::Frame::NONE
        .fill(p.surface_hi)
        .stroke(egui::Stroke::new(1.0, p.accent.gamma_multiply(0.65)))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).font(semibold(12.0)).color(p.accent));
        });
}

pub(crate) fn cycle_option<T: Copy + PartialEq>(value: &mut T, choices: &[T], delta: i32) -> bool {
    let len = choices.len();
    if len == 0 || delta == 0 {
        return false;
    }
    let cur = choices.iter().position(|c| c == value).unwrap_or(0);
    let next = if delta > 0 { (cur + 1) % len } else { (cur + len - 1) % len };
    if choices[next] != *value {
        *value = choices[next];
        true
    } else {
        false
    }
}

pub(crate) fn step_f32(value: &mut f32, delta: f32, min: f32, max: f32) {
    let next = (*value + delta).clamp(min, max);
    // Snap cleanly to 2 decimal places so repeated ±5% / ±2% steps never accumulate float drift.
    *value = (next * 100.0).round() / 100.0;
}

/// Shared dynamic two-column settings row layout used by both Options and Pause
/// Settings. Automatically measures wrapped title + description galleys AND any
/// wrapped/tall right-column control so localized text (EN/FR/ES/IT/DE) or
/// scaled UIs never overflow or clip against row borders or dividers.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dynamic_setting_row(
    ui: &mut egui::Ui,
    row_w: f32,
    split_ratio: f32,
    label: &str,
    label_size: f32,
    note: &str,
    note_size: f32,
    min_h: f32,
    focus: SlotFocus,
    control: impl FnOnce(&mut egui::Ui),
) -> Rect {
    let p = current();
    let enabled = ui.is_enabled();
    let dim = if enabled { 1.0 } else { 0.48 };
    let pad_x = 12.0;
    let pad_y = 10.0;
    let text_gap = 4.0;
    let mid_gap = 16.0;
    let split_x = row_w * split_ratio;
    let text_col_w = (split_x - pad_x - mid_gap).max(110.0);

    let label_col = (if focus.highlight { p.accent } else { p.ink }).gamma_multiply(dim);
    let note_col = p.ink_muted.gamma_multiply(dim);
    let label_galley = ui
        .painter()
        .layout(label.to_owned(), semibold(label_size), label_col, text_col_w);
    let note_galley = if note.is_empty() {
        None
    } else {
        Some(ui.painter().layout(note.to_owned(), body(note_size), note_col, text_col_w))
    };
    let text_h = label_galley.size().y
        + note_galley.as_ref().map_or(0.0, |g| text_gap + g.size().y);
    let est_row_h = (text_h + pad_y * 2.0).max(min_h);

    // Reserve painter slots behind text & controls so background/focus/divider
    // fit the final actual bounding rect with zero 1-frame lag.
    let bg_fill_idx = ui.painter().add(egui::Shape::Noop);
    let bg_stroke_idx = ui.painter().add(egui::Shape::Noop);
    let bg_bar_idx = ui.painter().add(egui::Shape::Noop);
    let divider_idx = ui.painter().add(egui::Shape::Noop);

    let start = ui.cursor().min;
    let ctrl_max = Rect::from_min_max(
        Pos2::new(start.x + split_x, start.y + 6.0),
        Pos2::new((start.x + row_w - 8.0).max(start.x + split_x + 60.0), start.y + est_row_h - 6.0),
    );
    let ctrl_resp = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(ctrl_max)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            control,
        )
        .response;

    let ctrl_bottom = (ctrl_resp.rect.max.y - start.y) + 8.0;
    let final_h = est_row_h
        .max(ctrl_bottom)
        .max(ctrl_resp.rect.height() + pad_y * 2.0);
    let row = Rect::from_min_size(start, Vec2::new(row_w, final_h));

    // Vertically center the wrapped title + subtitle inside the final row rect.
    let text_top = (row.center().y - text_h * 0.5).max(row.min.y + pad_y);
    let label_pos = Pos2::new(row.min.x + pad_x, text_top);
    let label_h = label_galley.size().y;
    ui.painter().galley(label_pos, label_galley, label_col);
    if let Some(ng) = note_galley {
        let note_pos = Pos2::new(row.min.x + pad_x, text_top + label_h + text_gap);
        ui.painter().galley(note_pos, ng, note_col);
    }

    if focus.highlight {
        let bg = row.shrink2(Vec2::new(0.0, 2.0));
        ui.painter().set(
            bg_fill_idx,
            egui::Shape::rect_filled(bg, 8.0, p.surface_hi.gamma_multiply(if p.dark { 0.55 } else { 0.85 })),
        );
        ui.painter().set(
            bg_stroke_idx,
            egui::Shape::rect_stroke(
                bg,
                8.0,
                egui::Stroke::new(1.2, p.accent.gamma_multiply(0.85)),
                egui::StrokeKind::Inside,
            ),
        );
        let bar = Rect::from_min_size(
            Pos2::new(bg.min.x + 1.0, bg.min.y + 6.0),
            Vec2::new(3.5, (bg.height() - 12.0).max(4.0)),
        );
        ui.painter().set(bg_bar_idx, egui::Shape::rect_filled(bar, 2.0, p.accent));
    }
    ui.painter().set(
        divider_idx,
        egui::Shape::line_segment(
            [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
            egui::Stroke::new(1.0, p.divider),
        ),
    );
    if focus.should_scroll {
        ui.scroll_to_rect(row.expand(14.0), None);
    }

    ui.advance_cursor_after_rect(row);
    ui.add_space(6.0);
    row
}

/// One settings row: label and description on the left, control aligned on the right,
/// with dynamic height expansion and controller/keyboard focus highlight.
fn setting_row(ui: &mut egui::Ui, row_w: f32, label: &str, note: &str, focus: SlotFocus, control: impl FnOnce(&mut egui::Ui)) {
    dynamic_setting_row(ui, row_w, 0.48, label, 16.0, note, 13.0, 60.0, focus, control);
}

fn slider_setting_row(
    ui: &mut egui::Ui,
    row_w: f32,
    label: &str,
    note: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    focus: SlotFocus,
) {
    let p = current();
    setting_row(ui, row_w, label, note, focus, |ui| {
        ui.add(egui::Slider::new(value, range).show_value(false));
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!("{:>3}%", (*value * 100.0).round() as i32))
                .font(semibold(13.5))
                .color(if focus.highlight { p.accent } else { p.ink_muted }),
        );
    });
}

/// Opens a native OS folder selection dialog without extra crate dependencies.
fn pick_folder_native(title: &str, initial: Option<&std::path::Path>) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let init_line = initial
            .and_then(|p| p.to_str())
            .map(|s| format!("$dlg.SelectedPath = '{}';", s.replace('\'', "''")))
            .unwrap_or_default();
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $dlg = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $dlg.Description = '{}'; \
             {init_line} \
             if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $dlg.SelectedPath }}",
            title.replace('\'', "''")
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        return (!s.is_empty()).then(|| PathBuf::from(s));
    }

    #[cfg(target_os = "macos")]
    {
        let script = format!("POSIX path of (choose folder with prompt \"{}\")", title.replace('"', "\\\""));
        let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        return (!s.is_empty()).then(|| PathBuf::from(s));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Try `zenity` (GNOME / GTK) first, then `kdialog` (KDE / Plasma).
        let mut zenity = Command::new("zenity");
        zenity.args(["--file-selection", "--directory", "--title", title]);
        if let Some(dir) = initial.filter(|d| d.is_dir()) {
            zenity.arg(format!("--filename={}/", dir.display()));
        }
        if let Ok(out) = zenity.output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                return (!s.is_empty()).then(|| PathBuf::from(s));
            }
            return None;
        }

        let mut kdialog = Command::new("kdialog");
        kdialog.arg("--getexistingdirectory");
        if let Some(dir) = initial.filter(|d| d.is_dir()) {
            kdialog.arg(dir);
        } else {
            kdialog.arg(".");
        }
        kdialog.args(["--title", title]);
        if let Ok(out) = kdialog.output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                return (!s.is_empty()).then(|| PathBuf::from(s));
            }
            return None;
        }
        None
    }
}

fn open_external_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_nav_tracks_focus_actions_and_horizontal_group_steps() {
        let mut nav = RowNav::new(1, true, true, false, true, true);
        let s0 = nav.slot();
        let s1 = nav.slot();
        let s2 = nav.slot();
        assert_eq!(nav.count, 3);
        assert!(!s0.highlight && !s0.activate && !s0.right);
        assert!(s1.highlight && s1.should_scroll && s1.activate && s1.right);
        assert!(!s2.highlight);

        nav.horizontal_step(s0, false, true);
        nav.horizontal_step(s1, true, true);
        nav.horizontal_step(s2, true, false);
        let mut focus = 1usize;
        assert!(nav.apply_horizontal_jump(&mut focus, nav.count));
        assert_eq!(focus, 2);
    }

    #[test]
    fn cycle_option_wraps_both_directions() {
        let choices = [0u8, 1, 2, 3];
        let mut val = 0u8;
        assert!(cycle_option(&mut val, &choices, -1));
        assert_eq!(val, 3);
        assert!(cycle_option(&mut val, &choices, 1));
        assert_eq!(val, 0);
        assert!(!cycle_option(&mut val, &choices, 0));
    }

    #[test]
    fn dynamic_setting_row_expands_for_long_localized_descriptions() {
        let dir = std::env::temp_dir().join(format!("rh-ui-dynrow-{}", std::process::id()));
        let set = crate::fonts::FontSet::load(&dir);
        let ctx = egui::Context::default();
        install_fonts(&ctx, &set);
        apply_theme(&ctx, true);

        let mut short_h = 0.0f32;
        let mut long_h = 0.0f32;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let r_short = dynamic_setting_row(
                    ui,
                    640.0,
                    0.48,
                    "Fullscreen",
                    16.0,
                    "Short note.",
                    13.0,
                    60.0,
                    SlotFocus::default(),
                    |ui| {
                        let mut b = false;
                        toggle(ui, &mut b);
                    },
                );
                short_h = r_short.height();

                let r_long = dynamic_setting_row(
                    ui,
                    640.0,
                    0.48,
                    "Klassisch-2003-Grafik & erweiterte Nachbearbeitung",
                    16.0,
                    "Authentische 2003-Optik. Im Spiel jederzeit mit F1 umschaltbar. Diese sehr lange mehrzeilige deutsche Beschreibung darf niemals aus dem Rahmen herausragen.",
                    13.0,
                    60.0,
                    SlotFocus { highlight: true, ..SlotFocus::default() },
                    |ui| {
                        let mut b = true;
                        toggle(ui, &mut b);
                    },
                );
                long_h = r_long.height();
            });
        });
        out.textures_delta.clear();
        assert!(short_h >= 60.0, "short row should keep min height 60px, got {short_h}");
        assert!(
            long_h > short_h + 20.0,
            "multi-line German row ({long_h:.1}px) must expand well beyond short row ({short_h:.1}px)"
        );
    }

    #[test]
    fn step_f32_clamps_and_avoids_float_drift() {
        let mut v = 0.90f32;
        step_f32(&mut v, 0.05, 0.50, 1.00);
        assert_eq!(v, 0.95);
        step_f32(&mut v, 0.05, 0.50, 1.00);
        assert_eq!(v, 1.00);
        step_f32(&mut v, 0.05, 0.50, 1.00);
        assert_eq!(v, 1.00);
        step_f32(&mut v, -1.00, 0.50, 1.00);
        assert_eq!(v, 0.50);
    }
}
