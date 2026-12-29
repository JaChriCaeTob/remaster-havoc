//! Main menu and front-end screens drawn with egui.

mod changelog_ui;
mod levels;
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
use crate::save::{self, SaveBank, SLOT_COUNT};
use crate::settings::{
    BindAction, BindKey, DlssMode, FpsCap, GraphicsQuality, KeyBindings, LightShadows, Settings, ThemeMode,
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
    Dev,
    Levels,
    Textures,
    Fonts,
    Changelog,
    Quit,
}

const ENTRIES: [(&str, Page); 6] = [
    ("Play", Page::Play),
    ("Level Select", Page::LevelSelect),
    ("Options", Page::Options),
    ("Extras", Page::Extras),
    ("Dev", Page::Dev),
    ("Quit", Page::Quit),
];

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
            Page::Extras | Page::Levels | Page::Achievements => Some(Page::Extras),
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
    mesh_export_note: Option<String>,
    /// Cached count of active external `.obj` overrides in `<rework>/meshes/`.
    mesh_override_count: Option<usize>,
    /// Focused button index inside `Page::Quit` (`0` = Quit, `1` = Stay).
    quit_focus: usize,
    /// True once controller or keyboard navigation has moved focus (shows crisp focus rings).
    focus_visible: bool,
    folder_edit: String,
    rework_edit: String,
    browse_rx: Option<(BrowseTarget, Receiver<Option<PathBuf>>)>,
    browse_note: Option<String>,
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
            browse_note: None,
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
        }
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
    }

    fn start_folder_browse(&mut self, target: BrowseTarget, title: &'static str, initial: Option<PathBuf>) {
        if self.browse_rx.is_some() {
            return;
        }
        self.browse_note = None;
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
                self.browse_note = None;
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
                self.browse_note = Some("No system folder dialog available — paste the folder path above.".to_owned());
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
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
                    let mut msg = format!(
                        "Exported {} mesh(es) across {} level(s)",
                        rep.written, rep.levels
                    );
                    if rep.kept > 0 {
                        msg += &format!(" ({} already exported, kept)", rep.kept);
                    }
                    if !rep.failed.is_empty() {
                        msg += &format!(" · {} failed", rep.failed.len());
                    }
                    self.mesh_export_note = Some(msg);
                    self.mesh_override_count = None;
                }
                Ok(Err(e)) => {
                    self.mesh_export_rx = None;
                    self.mesh_export_note = Some(format!("Mesh export failed: {e}"));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.mesh_export_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }

        let p = current();
        let screen = ui.max_rect();
        let painter = ui.painter().clone();

        // Background: adaptive light/dark gradient with a subtle ambient top-right glow
        painter.rect_filled(screen, 0.0, p.bg);
        let mesh = {
            let mut m = egui::Mesh::default();
            let i = m.vertices.len() as u32;
            m.colored_vertex(screen.left_top(), p.bg);
            m.colored_vertex(screen.right_top(), p.bg);
            m.colored_vertex(screen.right_bottom(), p.bg_deep);
            m.colored_vertex(screen.left_bottom(), p.bg_deep);
            m.add_triangle(i, i + 1, i + 2);
            m.add_triangle(i, i + 2, i + 3);
            m
        };
        painter.add(egui::Shape::mesh(mesh));
        let glow = Pos2::new(screen.min.x + screen.width() * 0.82, screen.min.y + screen.height() * 0.14);
        for k in (1..=36).rev() {
            painter.circle_filled(glow, 16.0 * k as f32, p.glow_color());
        }

        if self.brand_logo.is_none() {
            self.brand_logo = load_brand_logo(ui.ctx());
        }

        let left = screen.min.x + (screen.width() * 0.06).max(36.0);
        let top = screen.min.y + (screen.height() * 0.055).max(20.0);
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
                    "Rayman 3: Hoodlum Havoc · Remastered",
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
                    self.page = Page::Home;
                    self.home_right_focused = false;
                }
                painter.text(
                    Pos2::new(left, rect.max.y + 8.0),
                    Align2::LEFT_TOP,
                    "Rayman 3 · Remastered",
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
                "Rayman 3: Hoodlum Havoc · Remastered",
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
                self.page = match self.page {
                    Page::Levels | Page::Achievements => Page::Extras,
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
                    self.hover = (self.hover + 1) % ENTRIES.len();
                }
                if up {
                    self.hover = (self.hover + ENTRIES.len() - 1) % ENTRIES.len();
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
                    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| viewer.show(ui));
                }
                Ok(d) => {
                    let browser = self.levels.get_or_insert_with(|| levels::LevelBrowser::new(d));
                    if let Some(name) = ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| browser.show(ui)).inner {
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
            let back_label = if back_dest == Page::Dev { "Back to Dev (Esc)" } else { "Back to Extras (Esc)" };
            let back_rect = Rect::from_min_size(Pos2::new(left, screen.max.y - 44.0), Vec2::new(176.0, 30.0));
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
        for (i, (label, page)) in ENTRIES.iter().enumerate() {
            let pos = Pos2::new(x, y0 + i as f32 * step);
            let galley = painter.layout_no_wrap(label.to_string(), display(36.0), p.ink);
            let rect = Rect::from_min_size(pos, galley.size() + Vec2::new(34.0, 0.0));
            let resp = ui.interact(rect, ui.scope_id().with(("entry", i)), egui::Sense::click());
            if resp.hovered() {
                mouse_hover = Some(i);
            }
            if resp.clicked() {
                clicked = Some(i);
            }
            let active = if nav_open {
                self.page.owner_entry() == Some(*page)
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
            let page = ENTRIES[i].1;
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
                .and_then(|owner| ENTRIES.iter().position(|(_, p)| *p == owner))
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
        let t = ui.input(|i| i.time) as f32;
        let dot_alpha: f32 = if self.page == Page::Home && self.home_right_focused { 0.35 } else { 1.0 };
        glow_dot(&painter, Pos2::new(left + 11.0, *y), 7.5 * dot_alpha.max(0.75), (1.0 + 0.12 * (t * 2.4).sin()) * dot_alpha);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));

        // Lazily decode the 9 official world covers once when game data is ready.
        if let Ok(d) = data {
            self.world_covers.ensure_loaded(ui.ctx(), d, assets);
        }

        // Right content column: starts cleanly alongside the left logo rail, with generous room
        let right = Rect::from_min_max(
            Pos2::new(right_x, content_top_y),
            Pos2::new(screen.max.x - (screen.width() * 0.045).max(30.0), screen.max.y - 54.0),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| match self.page {
            Page::Home => self.home_page(ui, settings, data, saves, page_nav, &mut actions),
            Page::Play => self.play_page(ui, data, saves, pad, page_nav, &mut actions),
            Page::LevelSelect => self.level_select_page(ui, data, saves, pad, page_nav, &mut actions),
            Page::Extras => self.extras_page(ui, data, achievements, page_nav),
            Page::Achievements => self.achievements_page(ui, achievements),
            Page::Dev => self.dev_page(ui, settings, data, assets, page_nav, &mut actions),
            Page::Fonts => self.fonts_page(ui, assets),
            Page::Changelog => {
                if self.changelog.show(ui, &mut self.updater, page_nav, &mut actions) {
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
                        ui.label(egui::RichText::new("Quit Remaster Havoc?").font(display(34.0)).color(p.ink));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Your settings and campaign progress are saved automatically.").font(body(15.0)).color(p.ink_muted));
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            let f_quit = show_f && self.quit_focus == 0;
                            let f_stay = show_f && self.quit_focus == 1;
                            let q_resp = ui.add(
                                egui::Button::new(egui::RichText::new("Quit to Desktop").color(p.on_berry).font(semibold(15.5)))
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
                                egui::Button::new(egui::RichText::new("Stay").color(p.ink).font(semibold(15.0)))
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

        // Clean footer: context-aware navigation hint on left, GitHub link + version + interactive update status on right
        let nav_hint = if pad.connected {
            let ps = pad.kind == ControllerKind::PlayStation;
            let nin = pad.kind == ControllerKind::Nintendo;
            let (confirm, back, bumpers) = if ps {
                ("Cross", "Circle", "L1/R1")
            } else if nin {
                ("B", "A", "L/R")
            } else {
                ("A", "B", "LB/RB")
            };
            match self.page {
                Page::Home if !self.home_right_focused => {
                    format!("D-Pad ↑↓ Menu · → Quick Actions · {confirm} Open")
                }
                Page::Home => format!("D-Pad ↑↓ Select · {confirm} Confirm · ← / {back} Menu"),
                Page::Options => format!("{bumpers} Tab · D-Pad ↑↓ Row · ←→ Adjust · {confirm} Toggle · {back} Back"),
                Page::Play => format!("{bumpers} Save Slot · D-Pad ↑↓ Select · {confirm} Launch · {back} Back"),
                Page::LevelSelect => {
                    if self.level_select.in_chapters {
                        format!("{bumpers} Slot · D-Pad ↑↓ Chapter · ←→ World · {confirm} Play · {back} Worlds")
                    } else {
                        format!("{bumpers} Slot · D-Pad ←→ Worlds · ↓ / {confirm} Chapters · {back} Back")
                    }
                }
                Page::Changelog => format!("D-Pad ↑↓ Select Version · {back} Back"),
                _ => format!("D-Pad / Stick Navigate · {confirm} Select · {back} Back"),
            }
        } else {
            match self.page {
                Page::Home => "↑↓ Menu · → Right Panel · Enter Select · Esc Back".to_owned(),
                Page::Options => "↑↓ Row · ←→ Adjust · Enter Toggle · Esc Back".to_owned(),
                Page::LevelSelect => "←→ Scroll Worlds · Mouse Wheel Scroll · ↓ Chapters · Enter Play · Esc Back".to_owned(),
                Page::Changelog => "↑↓ Select Version · Scroll Notes · Esc Back".to_owned(),
                _ => "↑↓ Navigate · Enter Select · Esc Back".to_owned(),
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
                "Managed by RecompLauncher".to_owned(),
                p.emerald.gamma_multiply(0.9),
                "RecompLauncher keeps Remaster Havoc up to date.".to_owned(),
                false,
            )
        } else {
            match &self.updater.state {
                UpdateState::Checking { .. } => (
                    "Checking updates…".to_owned(),
                    p.ink_muted.gamma_multiply(0.88),
                    "Checking GitHub for newer releases…".to_owned(),
                    false,
                ),
                UpdateState::Available(info) => (
                    format!("Update {} available", info.tag_name),
                    p.accent,
                    format!("Update {} available — click to view or install automatically", info.tag_name),
                    true,
                ),
                UpdateState::Downloading { downloaded, total, .. } => {
                    let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                    (
                        format!("Updating… {pct}%"),
                        p.accent,
                        "Downloading update in background…".to_owned(),
                        true,
                    )
                }
                UpdateState::Installing { .. } => (
                    "Installing update…".to_owned(),
                    p.accent,
                    "Verifying and installing updated binary…".to_owned(),
                    false,
                ),
                UpdateState::ReadyToRestart { version, .. } => (
                    format!("Restart to apply v{version}"),
                    p.emerald,
                    format!("Remaster Havoc v{version} is installed — click to restart now"),
                    true,
                ),
                UpdateState::UpToDate { latest, .. } => {
                    let tip = match latest {
                        Some(tag) => format!("Up to date (latest on GitHub: {tag}) · Click to check again"),
                        None => "Up to date · Click to check GitHub for updates".to_owned(),
                    };
                    ("Up to date".to_owned(), p.emerald.gamma_multiply(0.9), tip, true)
                }
                UpdateState::Failed { message, .. } => (
                    "Check updates".to_owned(),
                    p.ink_muted.gamma_multiply(0.9),
                    format!("{message} · Click to retry"),
                    true,
                ),
                UpdateState::Idle => (
                    "Check updates".to_owned(),
                    p.ink_muted.gamma_multiply(0.9),
                    "Click to check GitHub for a newer release".to_owned(),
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
            .on_hover_text("Open Version History & Patch Notes");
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
                            status_pill(ui, "Outdated Version Warning", warn_amber);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!("v{} → {}", updater::CURRENT_VERSION, info.tag_name))
                                        .font(semibold(13.5))
                                        .color(p.accent),
                                );
                            });
                        });
                        ui.add_space(7.0);
                        ui.label(
                            egui::RichText::new(format!("Remaster Havoc {} is available", info.tag_name))
                                .font(semibold(18.0))
                                .color(p.ink),
                        );
                        let desc = if !info.summary.is_empty() {
                            info.summary.clone()
                        } else {
                            "A newer release is available on GitHub. Your saves, settings, and Rayman 3 files are preserved.".to_owned()
                        };
                        ui.label(egui::RichText::new(desc).font(body(13.5)).color(p.ink_muted));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let f_upd = nav.slot();
                            if let Some(asset) = &info.asset {
                                let label = if asset.size > 0 {
                                    format!("Update & Restart ({})", updater::format_bytes(asset.size))
                                } else {
                                    "Update & Restart".to_owned()
                                };
                                let resp = primary_button(ui, &label);
                                if f_upd.apply_ring(ui, &resp) || resp.clicked() {
                                    start_download = Some(info.clone());
                                }
                            } else {
                                let resp = primary_button(ui, "Check Again");
                                if f_upd.apply_ring(ui, &resp) || resp.clicked() {
                                    retry_check = true;
                                }
                            }
                            let f_rn = nav.slot();
                            let rn_resp = ui.button("Patch Notes");
                            if f_rn.apply_ring(ui, &rn_resp) || rn_resp.clicked() {
                                self.changelog_return_page = self.page;
                                self.changelog.reset(true);
                                self.page = Page::Changelog;
                            }
                            let f_dis = nav.slot();
                            let dis_resp = ui.button("Dismiss");
                            if f_dis.apply_ring(ui, &dis_resp) || dis_resp.clicked() {
                                dismiss = true;
                            }
                        });
                        if info.asset.is_none() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Release package for this platform is still building — click Check Again in a moment.")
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
                                egui::RichText::new("Update automatically on startup for future releases")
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
                            ui.label(
                                egui::RichText::new(format!("Downloading Remaster Havoc {}…", info.tag_name))
                                    .font(semibold(16.5))
                                    .color(p.ink),
                            );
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
                        let c_resp = ui.button("Cancel");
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
                        ui.label(
                            egui::RichText::new(format!("Installing Remaster Havoc {}…", info.tag_name))
                                .font(semibold(16.5))
                                .color(p.ink),
                        );
                        ui.label(
                            egui::RichText::new("Verifying archive integrity and replacing executable…")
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
                        status_pill(ui, &format!("Updated to v{version}"), p.emerald);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Remaster Havoc v{version} is installed and ready. Restart now to launch the updated version."
                            ))
                            .font(body(14.0))
                            .color(p.ink),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let f_res = nav.slot();
                            let r_resp = ui.add(
                                egui::Button::new(egui::RichText::new("Restart Now").color(p.on_emerald).font(semibold(15.5)))
                                    .fill(p.emerald)
                                    .stroke(egui::Stroke::NONE),
                            );
                            if f_res.apply_ring(ui, &r_resp) || r_resp.clicked() {
                                restart_path = Some(exe_path.clone());
                            }
                            let f_lat = nav.slot();
                            let l_resp = ui.button("Later");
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
                        ui.label(egui::RichText::new("Update Check / Install Issue").font(semibold(16.0)).color(p.berry));
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(message).font(body(13.5)).color(p.ink_muted));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let f_ret = nav.slot();
                            let r_resp = ui.button("Retry");
                            if f_ret.apply_ring(ui, &r_resp) || r_resp.clicked() {
                                if let Some(info) = retry_info {
                                    start_download = Some(info.clone());
                                } else {
                                    retry_check = true;
                                }
                            }
                            let f_gh = nav.slot();
                            let gh_resp = ui.button("Open GitHub Releases");
                            if f_gh.apply_ring(ui, &gh_resp) || gh_resp.clicked() {
                                let url = retry_info
                                    .as_ref()
                                    .map(|i| i.html_url.clone())
                                    .unwrap_or_else(|| updater::RELEASES_PAGE_URL.to_owned());
                                open_url = Some(url);
                            }
                            let f_dis = nav.slot();
                            let d_resp = ui.button("Dismiss");
                            if f_dis.apply_ring(ui, &d_resp) || d_resp.clicked() {
                                dismiss = true;
                            }
                        });
                    });
                ui.add_space(12.0);
            }
            UpdateState::Checking { manual: true } => {
                status_pill(ui, "Checking GitHub for updates…", p.accent);
                ui.add_space(10.0);
            }
            UpdateState::UpToDate { latest, manual: true } if !self.updater.banner_dismissed => {
                let text = match latest {
                    Some(tag) => format!("Up to date · Remaster Havoc v{} (latest release {tag})", updater::CURRENT_VERSION),
                    None => format!("Up to date · Remaster Havoc v{}", updater::CURRENT_VERSION),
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
                let inner_w = (panel_w - 8.0).max(280.0);
                ui.set_max_width(inner_w);
                ui.add_space(4.0);
                self.update_banner(ui, settings, inner_w, &mut nav, actions);
                self.home_page_body(ui, settings, data, saves, inner_w, &mut nav, actions);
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
        let p = current();

        match data {
            Ok(_) => {
                status_pill(ui, "Rayman 3 Ready", p.emerald);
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
                                .map(|(_, w, st)| (w.name, st.title))
                                .unwrap_or(("Rayman 3", cont.as_str()));
                            let pct = (s.completion_fraction() * 100.0).round() as u32;
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("SLOT {}", slot + 1)).font(semibold(12.5)).color(p.ink_muted));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let badge = if s.end_of_game {
                                        ("★ Campaign Complete".to_owned(), p.emerald)
                                    } else {
                                        (format!("{pct}% complete"), p.accent)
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

                            let age = save::format_saved_age(s.updated_epoch_secs);
                            let age_part = if age.is_empty() { String::new() } else { format!(" · Saved {age}") };
                            ui.label(
                                egui::RichText::new(format!(
                                    "Score {} · Cages {}/{} · Playtime {}{age_part}",
                                    group_digits(s.total_score().max(0) as usize),
                                    s.total_cages(),
                                    r3_sim::campaign::TOTAL_CAMPAIGN_CAGES,
                                    save::format_play_time(s.play_time_secs)
                                ))
                                .font(body(13.5))
                                .color(p.ink_muted),
                            );
                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                let f_cont = nav.slot();
                                let cont_resp = primary_button(ui, "Continue Campaign");
                                if f_cont.apply_ring(ui, &cont_resp) || cont_resp.clicked() {
                                    actions.push(Action::ContinueCampaign { slot });
                                }
                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let f_qs = nav.slot();
                                    let qs_accent = p.cyan;
                                    let qs_label = format!("Load Last Quicksave · {}", qs.stage_title());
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
                                        .on_hover_text(format!(
                                            "Resume exact spot in {} · Saved {}",
                                            qs.world_and_stage(),
                                            qs.time_label()
                                        ));
                                    if f_qs.apply_ring(ui, &qs_resp) || qs_resp.clicked() {
                                        actions.push(Action::LoadQuicksave);
                                    }
                                }
                                let f_slots = nav.slot();
                                let slots_resp = ui.button("Level Select & Progress");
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
                                        "Last Quicksave (F9): {} · {}",
                                        qs.world_and_stage(),
                                        qs.time_label()
                                    ))
                                    .font(body(13.0))
                                    .color(p.cyan.gamma_multiply(0.92)),
                                );
                            }
                        } else {
                            ui.label(egui::RichText::new("Begin Your Adventure").font(display(32.0)).color(p.ink));
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(
                                    "Play Rayman 3: Hoodlum Havoc natively in modern widescreen with real-time lighting, \
                                     modern materials, 3D audio, and full controller or keyboard and mouse support.",
                                )
                                .font(body(14.5))
                                .color(p.ink_muted),
                            );
                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                let f_new = nav.slot();
                                let new_resp = primary_button(ui, "Start New Campaign");
                                if f_new.apply_ring(ui, &new_resp) || new_resp.clicked() {
                                    actions.push(Action::NewCampaign { slot: saves.active_slot });
                                }
                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let f_qs = nav.slot();
                                    let qs_accent = p.cyan;
                                    let qs_label = format!("Load Last Quicksave · {}", qs.stage_title());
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
                                let slots_resp = ui.button("Choose Save Slot");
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
                                        "Last Quicksave (F9): {} · {}",
                                        qs.world_and_stage(),
                                        qs.time_label()
                                    ))
                                    .font(body(13.0))
                                    .color(p.cyan.gamma_multiply(0.92)),
                                );
                            }
                        }
                    });

                ui.add_space(12.0);
                // Current Update Changelog card ("What's New") + 1-click jump to full Version History
                if changelog_ui::draw_home_changelog_card(ui, panel_w, nav) {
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
                        for (key, desc) in [
                            ("F1 / D-Pad →", "Switch between Remastered and Classic 2003 graphics anytime in-game"),
                            ("F2", "Toggle between Classic 2003 Rayman 3 UI and Remastered UI anytime"),
                            ("F6 / Select", "Open Photo Mode with free camera, Depth of Field, and custom sun angle"),
                            ("F5 / F9", "Quicksave & Quickload your exact spot while grounded on foot"),
                            ("Esc / Start", "Pause menu with live Settings, Controls, and Cheats"),
                        ] {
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
                status_pill(ui, "Rayman 3 Installation Required", p.berry);
                ui.add_space(16.0);
                egui::Frame::NONE
                    .fill(p.card_fill())
                    .stroke(egui::Stroke::new(1.5, p.berry.gamma_multiply(0.65)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(24, 22))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 48.0).max(260.0));
                        ui.label(egui::RichText::new("Locate Your Rayman 3 Folder").font(display(30.0)).color(p.ink));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Remaster Havoc requires a pre-installed copy of Rayman 3: Hoodlum Havoc \
                                 (GOG, Ubisoft Connect, Steam, or Retail). Original game files are read-only and never modified.",
                            )
                            .font(body(14.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new(e).font(body(13.5)).color(p.berry));
                        if let Some(note) = &self.browse_note {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(note).font(body(13.0)).color(p.accent));
                        }
                        ui.add_space(16.0);
                        ui.horizontal_wrapped(|ui| {
                            let picking = self.browse_rx.is_some();
                            let f_br = nav.slot();
                            let br_resp = ui.add_enabled(
                                !picking,
                                egui::Button::new(
                                    egui::RichText::new(if picking { "Waiting for dialog…" } else { "Browse for Game Folder…" })
                                        .color(p.on_accent)
                                        .font(semibold(15.5)),
                                )
                                .fill(p.accent)
                                .stroke(egui::Stroke::NONE),
                            );
                            if (f_br.apply_ring(ui, &br_resp) && !picking) || br_resp.clicked() {
                                self.start_folder_browse(BrowseTarget::GameFolder, "Select your Rayman 3 installation folder", None);
                            }
                            let f_ad = nav.slot();
                            let ad_resp = ui.button("Auto-Detect");
                            if f_ad.apply_ring(ui, &ad_resp) || ad_resp.clicked() {
                                if let Some(found) = r3_data::install::guess() {
                                    self.folder_edit = found.display().to_string();
                                    settings.game_dir = Some(found);
                                }
                                actions.push(Action::ReloadData);
                            }
                            let f_fs = nav.slot();
                            let fs_resp = ui.button("Folder Settings");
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
    ) {
        let p = current();
        if page_nav.down {
            self.extras_focus = (self.extras_focus + 1) % 3;
        }
        if page_nav.up {
            self.extras_focus = (self.extras_focus + 2) % 3;
        }
        if self.extras_focus >= 3 {
            self.extras_focus = 0;
        }
        let panel_w = ui.max_rect().width().min(760.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Extras").font(display(38.0)).color(p.ink));
        ui.label(
            egui::RichText::new("Track your achievements, explore any stage freely in 3D sandbox mode, or browse full release patch notes.")
                .font(body(14.5))
                .color(p.ink_muted),
        );
        ui.add_space(16.0);

        let ready = data.is_ok();
        let (pts_earned, pts_total) = achievements.points_summary();
        let ach_desc = format!(
            "Track all {} Remaster Havoc achievements locally (and synced live when launched via RecompLauncher) — {}/{} unlocked · {}/{} pts.",
            crate::achievements::ACHIEVEMENTS.len(),
            achievements.unlocked_count(),
            crate::achievements::ACHIEVEMENTS.len(),
            pts_earned,
            pts_total,
        );
        let cards: [(&str, String, &str, bool, Page); 3] = [
            (
                "Achievements",
                ach_desc,
                "View Trophies",
                true,
                Page::Achievements,
            ),
            (
                "Level Explorer",
                "Browse all 61 stages, inspect their scene graphs, or jump into 3D free camera and sandbox play without touching campaign saves.".to_owned(),
                "Open Explorer",
                ready,
                Page::Levels,
            ),
            (
                "Version History & Patch Notes",
                "View what changed in the current release and browse full patch notes across all previous versions.".to_owned(),
                "Open Changelog",
                true,
                Page::Changelog,
            ),
        ];

        for (idx, (title, desc, btn, enabled, dest)) in cards.into_iter().enumerate() {
            let focused = page_nav.show_focus && self.extras_focus == idx;
            egui::Frame::NONE
                .fill(if focused { p.card_hi } else { p.card_fill() })
                .stroke(egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { p.accent } else { p.border }))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 40.0).max(260.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width((panel_w - 200.0).max(180.0));
                            ui.label(egui::RichText::new(title).font(semibold(19.0)).color(p.ink));
                            ui.add_space(3.0);
                            ui.label(egui::RichText::new(&desc).font(body(13.5)).color(p.ink_muted));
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
                                if dest == Page::Changelog {
                                    self.changelog_return_page = Page::Extras;
                                    self.changelog.reset(false);
                                }
                                self.page = dest;
                            }
                        });
                    });
                });
            ui.add_space(12.0);
        }
        if !ready {
            ui.label(
                egui::RichText::new("Locate your Rayman 3 installation in Options → Data & Updates to unlock Level Explorer.")
                    .font(body(13.5))
                    .color(p.berry),
            );
        }
    }

    fn achievements_page(&mut self, ui: &mut egui::Ui, achievements: &crate::achievements::Achievements) {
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

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Achievements").font(display(36.0)).color(p.ink));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Back").clicked() {
                    self.page = Page::Extras;
                }
                if achievements.is_connected_to_launcher() {
                    status_pill(ui, "RecompLauncher Sync", p.emerald);
                } else {
                    status_pill(ui, "Local Profile", p.ink_muted);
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
                        egui::RichText::new(format!("{unlocked_count} / {total_count} Unlocked"))
                            .font(semibold(17.0))
                            .color(p.ink),
                    );
                    ui.add_space(8.0);
                    status_pill(ui, &format!("{pts_earned} / {pts_total} pts"), gold);
                    ui.add_space(4.0);
                    status_pill(
                        ui,
                        if beaten { "Beaten" } else { "Story In Progress" },
                        if beaten { p.emerald } else { p.ink_muted.gamma_multiply(0.7) },
                    );
                    ui.add_space(4.0);
                    status_pill(
                        ui,
                        if mastered { "Mastered!" } else { "Not Yet Mastered" },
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
                    ui.label(egui::RichText::new("Gem Tiers:").font(semibold(12.5)).color(p.ink_muted));
                    for (bit, name, col) in [
                        (0u8, "Yellow", gold),
                        (1u8, "Red", p.berry),
                        (2u8, "Green", p.emerald),
                    ] {
                        let have = (gmask & (1 << bit)) != 0;
                        status_pill(ui, name, if have { col } else { p.ink_muted.gamma_multiply(0.55) });
                    }
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Combat Fatigues:").font(semibold(12.5)).color(p.ink_muted));
                    for (bit, name) in [
                        (0u8, "Vortex"),
                        (1u8, "Throttle"),
                        (2u8, "LockJaw"),
                        (3u8, "Shock Rocket"),
                        (4u8, "Heavy Metal"),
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
                let row_w = (panel_w - 14.0).max(280.0);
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
                                            egui::RichText::new(def.title)
                                                .font(semibold(16.0))
                                                .color(if unlocked { p.ink } else { p.ink_muted.gamma_multiply(0.9) }),
                                        );
                                        if let Some(kind) = def.kind {
                                            let tag = if kind == "win" { "Clear" } else { "Story" };
                                            status_pill(ui, tag, if unlocked { p.emerald } else { p.ink_muted.gamma_multiply(0.65) });
                                        } else if def.bonus {
                                            status_pill(ui, "Bonus", if unlocked { cyan } else { p.ink_muted.gamma_multiply(0.65) });
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(def.description)
                                            .font(body(13.0))
                                            .color(if unlocked { p.ink_muted } else { p.ink_muted.gamma_multiply(0.76) }),
                                    );
                                });

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    status_pill(
                                        ui,
                                        if unlocked { "Unlocked" } else { "Locked" },
                                        if unlocked { p.emerald } else { p.ink_muted.gamma_multiply(0.62) },
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(format!("+{} pts", def.points))
                                            .font(semibold(13.0))
                                            .color(if unlocked { accent } else { p.ink_muted.gamma_multiply(0.68) }),
                                    );
                                });
                            });
                        });
                    ui.add_space(8.0);
                }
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
        ui.label(egui::RichText::new("Dev · Asset & Model Pipeline").font(display(38.0)).color(p.ink));
        ui.label(
            egui::RichText::new(
                "Inspect every updated 3D model in the measurement playground and manage the mesh, texture, and font replacement pipeline.",
            )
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
                let row_w = (panel_w - 16.0).max(320.0);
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
                            ui.label(egui::RichText::new("MODEL SHOWCASE PLAYGROUND").font(semibold(11.5)).color(p.accent));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                status_pill(
                                    ui,
                                    if settings.display.effective_updated_models() {
                                        "Updated Models: ON"
                                    } else {
                                        "Updated Models: OFF"
                                    },
                                    if settings.display.effective_updated_models() { p.emerald } else { p.ink_muted },
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Dev Test Map — Inspect All Updated Models").font(semibold(21.0)).color(p.ink));
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Here you can take a close look at all the updated models alongside the game's most frequently used props \
                                 (crates, barrels, cages, gems, powerup cans, Shock Rocket, and characters) lined up on a BeamNG-style \
                                 1 m measurement grid with a 4 m height ruler wall. Toggle Updated Models (M) or Classic 2003 (F1) live to compare.",
                            )
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Built-in upgraded: Shock Rocket · Cutscene Rocket (6-part) · 5× Conserve Powerup Cans · 3× Faceted Gems · Roundflask Crate  ·  Custom .obj overrides: {override_count}"
                            ))
                            .font(semibold(12.5))
                            .color(p.emerald),
                        );
                        ui.add_space(12.0);
                        let launch_resp = ui.add_enabled(
                            ready,
                            egui::Button::new(
                                egui::RichText::new("Launch Dev Test Map")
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
                            ui.label(egui::RichText::new("3D Model Replacement Pipeline (.obj)").font(semibold(18.5)).color(p.ink));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!("{override_count} active override(s)"))
                                        .font(semibold(12.5))
                                        .color(if override_count > 0 { p.emerald } else { p.ink_muted }),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Export original meshes by deterministic content hash into rework/meshes/exported/, edit them in Blender/Sculta, \
                                 and place finished <name>_<hash8>.obj files inside rework/meshes/ to upgrade every instance across all levels automatically \
                                 (with K-NN skin-weight & vertex-lighting transfer).",
                            )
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
                                egui::Button::new(if exporting { "Exporting…" } else { "Export Wood_10 Meshes" }),
                            );
                            if (f_ew.apply_ring(ui, &r_ew) && ready && !exporting) || r_ew.clicked() {
                                if let Ok(d) = data {
                                    self.start_mesh_export(d, settings.rework(), "Wood_10");
                                }
                            }
                            let f_ea = if ready && !exporting { nav.slot() } else { SlotFocus::disabled() };
                            nav.horizontal_step(f_ea, true, true);
                            let r_ea = ui.add_enabled(ready && !exporting, egui::Button::new("Export All 61 Levels"));
                            if (f_ea.apply_ring(ui, &r_ea) && ready && !exporting) || r_ea.clicked() {
                                if let Ok(d) = data {
                                    self.start_mesh_export(d, settings.rework(), "all");
                                }
                            }
                            let f_om = nav.slot();
                            nav.horizontal_step(f_om, true, true);
                            let r_om = ui.button("Open Meshes Folder");
                            if f_om.apply_ring(ui, &r_om) || r_om.clicked() {
                                let dir = settings.rework().meshes_dir();
                                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| textures::open_path(&dir)) {
                                    log::warn!("could not open {}: {e}", dir.display());
                                }
                            }
                            let f_rf = nav.slot();
                            nav.horizontal_step(f_rf, true, false);
                            let r_rf = ui.button("Rescan");
                            if f_rf.apply_ring(ui, &r_rf) || r_rf.clicked() {
                                self.mesh_override_count = None;
                            }
                        });
                        if let Some(note) = &self.mesh_export_note {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(note).font(body(13.0)).color(p.accent));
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
                        ui.label(egui::RichText::new("Texture & Font Replacement Pipeline").font(semibold(18.5)).color(p.ink));
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Browse every game texture archive, export PNG templates for painting/upscaling, preview live hot-reloaded texture packs, \
                                 and customize UI/HUD typography via TrueType or OpenType files.",
                            )
                            .font(body(13.0))
                            .color(p.ink_muted),
                        );
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let f_tx = if ready { nav.slot() } else { SlotFocus::disabled() };
                            nav.horizontal_step(f_tx, false, true);
                            let r_tx = ui.add_enabled(
                                ready,
                                egui::Button::new(egui::RichText::new("Open Texture Studio").font(semibold(14.0)).color(if ready { p.on_accent } else { p.ink_muted }))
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
                            let r_fn = ui.button("Open Custom Fonts");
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
                        ui.label(egui::RichText::new("Rework & Mods Root Folder").font(semibold(17.5)).color(p.ink));
                        ui.label(
                            egui::RichText::new(
                                "Holds custom HD textures, meshes/, materials.toml, and fonts/. Automatically uses a rework/ folder next to the game if present.",
                            )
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
                            let r_ra = ui.button("Apply Folder");
                            if (f_ra.apply_ring(ui, &r_ra) || r_ra.clicked()) && !edit.is_empty() {
                                let p = PathBuf::from(edit);
                                settings.rework_dir = (p != crate::rework::Rework::default_root()).then_some(p);
                                self.mesh_override_count = None;
                                actions.push(Action::ReloadData);
                            }
                            let f_rb = nav.slot();
                            nav.horizontal_step(f_rb, true, true);
                            let r_rb = ui.add_enabled(!picking, egui::Button::new("Browse…"));
                            if (f_rb.apply_ring(ui, &r_rb) && !picking) || r_rb.clicked() {
                                let initial = (!self.rework_edit.trim().is_empty()).then(|| PathBuf::from(self.rework_edit.trim()));
                                self.start_folder_browse(BrowseTarget::ReworkFolder, "Select Mods & Rework folder", initial);
                            }
                            let f_ro = nav.slot();
                            nav.horizontal_step(f_ro, true, has_reset);
                            let r_ro = ui.button("Open Folder");
                            if f_ro.apply_ring(ui, &r_ro) || r_ro.clicked() {
                                let root = settings.rework().root().to_path_buf();
                                if let Err(e) = std::fs::create_dir_all(&root).and_then(|_| textures::open_path(&root)) {
                                    log::warn!("could not open {}: {e}", root.display());
                                }
                            }
                            if has_reset {
                                let f_rr = nav.slot();
                                nav.horizontal_step(f_rr, true, false);
                                let r_rr = ui.button("Reset Default");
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
        let dir = data.dir.clone();
        let levels = data.levels.clone();
        let archives = data.archives.clone();
        let (tx, rx) = mpsc::channel();
        self.mesh_export_note = Some(format!("Exporting meshes for {target}…"));
        std::thread::Builder::new()
            .name("mesh-exporter".into())
            .spawn(move || {
                let gd = GameData { dir, levels, archives };
                let res = crate::rework_mesh::export_level_meshes(&gd, &rework, target);
                let _ = tx.send(res);
            })
            .ok();
        self.mesh_export_rx = Some(rx);
    }

    fn fonts_page(&mut self, ui: &mut egui::Ui, assets: &Assets) {
        let p = current();
        let dir = assets.rework.fonts_dir();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Custom Fonts").font(display(36.0)).color(p.ink));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Back to Dev").clicked() {
                    self.page = Page::Dev;
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Drop a TrueType (.ttf) or OpenType (.otf) file named after any role into the fonts folder to replace it live.",
            )
            .font(body(14.0))
            .color(p.ink_muted),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Open Fonts Folder").clicked() {
                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| textures::open_path(&dir)) {
                    log::warn!("could not open {}: {e}", dir.display());
                }
            }
            ui.add(egui::Label::new(egui::RichText::new(textures::pretty_path(&dir)).color(p.ink_muted).font(body(13.5))).truncate());
        });
        for e in &assets.fonts.errors {
            ui.colored_label(p.berry, format!("Could not load font (using built-in): {e}"));
        }
        ui.add_space(10.0);
        egui::ScrollArea::vertical().id_salt("fonts").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            for role in Role::ALL {
                let font = assets.fonts.get(role);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(role.label()).font(semibold(17.0)).color(p.ink));
                    let (source, color) = match &font.source {
                        Source::BuiltIn(name) => {
                            (format!("{name} (built-in) · fonts/{}.ttf or .otf", role.key()), p.ink_muted)
                        }
                        Source::File(path) => (format!("fonts/{}", path.file_name().unwrap_or_default().to_string_lossy()), p.accent),
                    };
                    ui.add(egui::Label::new(egui::RichText::new(source).color(color).font(body(13.5))).truncate());
                });
                ui.label(egui::RichText::new(role.about()).color(p.ink_muted).font(body(13.5)));
                ui.add(egui::Label::new(egui::RichText::new(role.sample()).font(role_font(role, 24.0)).color(p.ink)).truncate());
                ui.add_space(12.0);
            }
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
        let p = current();
        let mut action = None;
        let panel_w = ui.max_rect().width().min(820.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);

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

        ui.horizontal(|ui| {
            if pad.connected {
                let lb = match pad_kind {
                    ControllerKind::PlayStation => "L1",
                    ControllerKind::Nintendo => "L",
                    _ => "LB",
                };
                bumper_badge(ui, lb);
                ui.add_space(6.0);
            }
            for (i, name) in ["Display", "Graphics", "Audio", "Controls", "Data & Updates"].iter().enumerate() {
                let sel = self.options_tab == i;
                let text = egui::RichText::new(*name).font(display(24.0)).color(if sel { p.ink } else { p.ink_muted });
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
                        let row_w = (panel_w - 16.0).max(320.0);
                        ui.set_width(row_w);
                        let lang_note = format!("Subtitles, menus, and spoken voices ({}).", settings.language.label());
                        let f = nav.slot();
                        let langs = [
                            ("EN", crate::settings::Language::English),
                            ("FR", crate::settings::Language::French),
                            ("ES", crate::settings::Language::Spanish),
                            ("IT", crate::settings::Language::Italian),
                            ("DE", crate::settings::Language::German),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = langs.map(|(_, v)| v);
                            cycle_option(&mut settings.language, &vals, d);
                        }
                        setting_row(ui, row_w, "Language", &lang_note, f, |ui| {
                            segmented(ui, &mut settings.language, &langs);
                        });

                        let f = nav.slot();
                        let themes = [
                            (ThemeMode::System.label(), ThemeMode::System),
                            (ThemeMode::Light.label(), ThemeMode::Light),
                            (ThemeMode::Dark.label(), ThemeMode::Dark),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = themes.map(|(_, v)| v);
                            cycle_option(&mut settings.display.theme, &vals, d);
                        }
                        let theme_note = match settings.display.theme {
                            ThemeMode::System => {
                                if is_dark() {
                                    "Follows system preference (currently Dark)."
                                } else {
                                    "Follows system preference (currently Light)."
                                }
                            }
                            ThemeMode::Light => "Light theme for menus and dialogs.",
                            ThemeMode::Dark => "Dark theme for menus and dialogs.",
                        };
                        setting_row(ui, row_w, "UI theme", theme_note, f, |ui| {
                            segmented(ui, &mut settings.display.theme, &themes);
                        });

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.fullscreen = !settings.display.fullscreen;
                        }
                        setting_row(ui, row_w, "Fullscreen", "Borderless fullscreen at your desktop resolution.", f, |ui| {
                            toggle(ui, &mut settings.display.fullscreen);
                        });

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.vsync = !settings.display.vsync;
                        }
                        setting_row(ui, row_w, "Vertical sync", "Match frame rate to your display to prevent tearing.", f, |ui| {
                            toggle(ui, &mut settings.display.vsync);
                        });

                        let fps_enabled = !settings.display.vsync;
                        let f = if fps_enabled { nav.slot() } else { SlotFocus::disabled() };
                        let fps_opts = [
                            ("Off", FpsCap::Off),
                            ("60", FpsCap::Fps60),
                            ("120", FpsCap::Fps120),
                            ("144", FpsCap::Fps144),
                            ("240", FpsCap::Fps240),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = fps_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.fps_cap, &vals, d);
                        }
                        ui.add_enabled_ui(fps_enabled, |ui| {
                            setting_row(
                                ui,
                                row_w,
                                "FPS limit",
                                "Frame-rate cap when VSync is off (menu caps at 120).",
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
                        setting_row(ui, row_w, "Field of view", "Gameplay vertical camera FOV (default 65°).", f, |ui| {
                            ui.add(egui::Slider::new(&mut settings.display.fov_deg, 50.0..=105.0).show_value(false));
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(format!("{:>3}°", settings.display.fov_deg.round() as i32))
                                    .font(semibold(13.5))
                                    .color(if f.highlight { p.accent } else { p.ink_muted }),
                            );
                        });

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.show_fps = !settings.display.show_fps;
                        }
                        setting_row(ui, row_w, "Framerate counter", "Show FPS and frame time in the top-right (F3).", f, |ui| {
                            toggle(ui, &mut settings.display.show_fps);
                        });

                        let f = nav.slot();
                        let mut size = MENU_SIZES
                            .iter()
                            .map(|(_, v)| *v)
                            .min_by(|a, b| (a - settings.display.ui_scale).abs().total_cmp(&(b - settings.display.ui_scale).abs()))
                            .unwrap_or(1.0);
                        if let Some(d) = f.cycle_delta() {
                            let vals = MENU_SIZES.map(|(_, v)| v);
                            if cycle_option(&mut size, &vals, d) {
                                settings.display.ui_scale = size;
                            }
                        }
                        setting_row(ui, row_w, "Interface scale", "Overall size of menus and text.", f, |ui| {
                            if segmented(ui, &mut size, &MENU_SIZES).changed() {
                                settings.display.ui_scale = size;
                            }
                        });
                    });
            }
            1 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_graphics_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let row_w = (panel_w - 16.0).max(320.0);
                        ui.set_width(row_w);

                        let f = nav.slot();
                        if f.toggled() {
                            settings.display.classic_graphics = !settings.display.classic_graphics;
                        }
                        setting_row(
                            ui,
                            row_w,
                            "Classic 2003 graphics",
                            "Authentic 2003 rendering. Toggle anytime in-game with F1.",
                            f,
                            |ui| {
                                toggle(ui, &mut settings.display.classic_graphics);
                            },
                        );

                        let f = nav.slot();
                        let hud_opts = [
                            ("Auto", crate::settings::HudStyle::Auto),
                            ("Modern", crate::settings::HudStyle::Modern),
                            ("Classic", crate::settings::HudStyle::Classic),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = hud_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.hud_style, &vals, d);
                        }
                        setting_row(
                            ui,
                            row_w,
                            "HUD style",
                            "Classic 2003 or Remastered UI (toggle live in-game with F2).",
                            f,
                            |ui| {
                                segmented(ui, &mut settings.display.hud_style, &hud_opts);
                            },
                        );

                        let dlss_note = if dlss_available {
                            "AI upscaling and DLAA anti-aliasing. Off uses 4× MSAA."
                        } else {
                            "Not supported on this GPU — using native 4× MSAA."
                        };
                        let dlss_enabled = dlss_available && !settings.display.classic_graphics;
                        let f = if dlss_enabled { nav.slot() } else { SlotFocus::disabled() };
                        let dlss_opts = [
                            ("Off", DlssMode::Off),
                            ("DLAA", DlssMode::Dlaa),
                            ("Quality", DlssMode::Quality),
                            ("Bal", DlssMode::Balanced),
                            ("Perf", DlssMode::Performance),
                            ("Ultra", DlssMode::UltraPerformance),
                        ];
                        if let Some(d) = f.cycle_delta() {
                            let vals = dlss_opts.map(|(_, v)| v);
                            cycle_option(&mut settings.display.dlss, &vals, d);
                        }
                        ui.add_enabled_ui(dlss_enabled, |ui| {
                            setting_row(ui, row_w, "NVIDIA DLSS", dlss_note, f, |ui| {
                                segmented(ui, &mut settings.display.dlss, &dlss_opts);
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
                                "Render scale",
                                "Internal 3D resolution when DLSS is off (lower boosts FPS).",
                                &mut settings.display.render_scale,
                                0.50..=1.00,
                                f,
                            );
                        });

                        let modern_enabled = !settings.display.classic_graphics;
                        ui.add_enabled_ui(modern_enabled, |ui| {
                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            let q_opts = [
                                ("Low", GraphicsQuality::Low),
                                ("Med", GraphicsQuality::Medium),
                                ("High", GraphicsQuality::High),
                                ("Ultra", GraphicsQuality::Ultra),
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
                                "Graphics quality",
                                "Scales AO, reflections, god rays, foliage density, and shadows.",
                                f,
                                |ui| {
                                    if segmented(ui, &mut q, &q_opts).changed() {
                                        q.apply_to(&mut settings.display);
                                    }
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.modern_materials = !settings.display.modern_materials;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "Remastered materials",
                                "Refractive water, wind-swept foliage, cloth, parallax depth, and PBR surfaces.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.display.modern_materials);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.updated_models = !settings.display.updated_models;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "Updated models",
                                "Redesigned 3D props, powerup cans, Shock Rocket, gems, and custom rework meshes.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.display.updated_models);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.character_shadows = !settings.display.character_shadows;
                            }
                            setting_row(ui, row_w, "Character shadows", "Soft real-time shadows cast by characters.", f, |ui| {
                                toggle(ui, &mut settings.display.character_shadows);
                            });

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.dynamic_lights = !settings.display.dynamic_lights;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "Dynamic level lighting",
                                "Real-time per-pixel lighting from torches, lamps, and glows.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.display.dynamic_lights);
                                },
                            );

                            if settings.display.dynamic_lights {
                                let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                                let ls_opts = [("Off", LightShadows::Off), ("Few", LightShadows::Few), ("Many", LightShadows::Many)];
                                if let Some(d) = f.cycle_delta() {
                                    let vals = ls_opts.map(|(_, v)| v);
                                    cycle_option(&mut settings.display.light_shadows, &vals, d);
                                }
                                setting_row(ui, row_w, "Light shadows", "How many nearby lights cast real-time shadows.", f, |ui| {
                                    segmented(ui, &mut settings.display.light_shadows, &ls_opts);
                                });
                            }

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.ambient_ripples = !settings.display.ambient_ripples;
                            }
                            setting_row(ui, row_w, "Water ripples", "Gentle ambient ripples across modern water surfaces.", f, |ui| {
                                toggle(ui, &mut settings.display.ambient_ripples);
                            });

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("RAY TRACING")
                                        .font(semibold(11.5))
                                        .color(p.ink),
                                );
                                ui.label(
                                    egui::RichText::new("EXPERIMENTAL")
                                        .font(semibold(10.5))
                                        .color(p.accent),
                                );
                            });
                            ui.add_space(2.0);
                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.rt_gi = !settings.display.rt_gi;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "RT Global Illumination",
                                "Replaces baked ambient with real-time ray-traced multi-bounce lighting (F4 live toggle).",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.display.rt_gi);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.rt_shadows = !settings.display.rt_shadows;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "RT Shadows",
                                "Real-time ray-traced soft sun & local torch shadows across geometry and characters.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.display.rt_shadows);
                                },
                            );

                            let f = if modern_enabled { nav.slot() } else { SlotFocus::disabled() };
                            if f.toggled() {
                                settings.display.rt_reflections = !settings.display.rt_reflections;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "RT Reflections",
                                "Hybrid screen-space + world-space ray-traced reflections on wet, icy, polished & metallic surfaces.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.display.rt_reflections);
                                },
                            );
                        });
                    });
            }
            2 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_audio_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let row_w = (panel_w - 16.0).max(320.0);
                        ui.set_width(row_w);
                        let f = nav.slot();
                        if f.toggled() {
                            settings.audio.muted = !settings.audio.muted;
                        }
                        setting_row(ui, row_w, "Mute all", "Silence music, voices, and sound effects.", f, |ui| {
                            toggle(ui, &mut settings.audio.muted);
                        });
                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.master, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(ui, row_w, "Master volume", "Overall loudness.", &mut settings.audio.master, 0.0..=1.0, f);

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.music, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(ui, row_w, "Music & ambiance", "Background music and level atmosphere.", &mut settings.audio.music, 0.0..=1.0, f);

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.sfx, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(ui, row_w, "Sound effects", "Footsteps, punches, jumps, and impacts.", &mut settings.audio.sfx, 0.0..=1.0, f);

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.audio.voice, d * 0.05, 0.0, 1.0);
                        }
                        slider_setting_row(ui, row_w, "Voices", "Character dialogue and Murfy's tips.", &mut settings.audio.voice, 0.0..=1.0, f);
                    });
            }
            3 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_controls_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let row_w = (panel_w - 16.0).max(320.0);
                        ui.set_width(row_w);
                        let detected_kind = controller_name
                            .map(ControllerKind::from_name)
                            .filter(|&k| k != ControllerKind::Generic)
                            .unwrap_or(pad_kind);
                        if controller_name.is_some() {
                            let layout_label = match detected_kind {
                                ControllerKind::PlayStation => "Controller connected · PlayStation prompts",
                                ControllerKind::Xbox => "Controller connected · Xbox prompts",
                                ControllerKind::Nintendo => "Controller connected · Nintendo prompts",
                                ControllerKind::Generic => "Controller connected",
                            };
                            status_pill(ui, layout_label, p.emerald);
                        } else {
                            status_pill(ui, "No controller detected — plug in USB or Bluetooth anytime", p.ink_muted);
                        }
                        ui.add_space(10.0);

                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.mouse.sensitivity, d * 0.10, 0.2, 3.0);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            "Mouse sensitivity",
                            "Orbit camera, Look Mode, and Shock Rocket mouse speed.",
                            &mut settings.mouse.sensitivity,
                            0.2..=3.0,
                            f,
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.mouse.invert_y = !settings.mouse.invert_y;
                        }
                        setting_row(ui, row_w, "Invert mouse Y", "Invert vertical mouse look and Shock Rocket pitch.", f, |ui| {
                            toggle(ui, &mut settings.mouse.invert_y);
                        });
                        let f = nav.slot();
                        if f.toggled() {
                            settings.mouse.invert_x = !settings.mouse.invert_x;
                        }
                        setting_row(ui, row_w, "Invert mouse X", "Invert horizontal mouse camera orbit.", f, |ui| {
                            toggle(ui, &mut settings.mouse.invert_x);
                        });
                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.controller.camera_sensitivity, d * 0.10, 0.4, 2.2);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            "Controller look speed",
                            "Right Stick orbit, Look Mode, and Shock Rocket steering.",
                            &mut settings.controller.camera_sensitivity,
                            0.4..=2.2,
                            f,
                        );
                        let f = nav.slot();
                        if f.toggled() {
                            settings.controller.invert_y = !settings.controller.invert_y;
                        }
                        setting_row(ui, row_w, "Invert controller Y", "Invert vertical Right Stick pitch.", f, |ui| {
                            toggle(ui, &mut settings.controller.invert_y);
                        });
                        let f = nav.slot();
                        if let Some(d) = f.slider_delta() {
                            step_f32(&mut settings.controller.deadzone, d * 0.02, 0.05, 0.35);
                        }
                        slider_setting_row(
                            ui,
                            row_w,
                            "Stick deadzone",
                            "Radial deadzone for Left and Right Sticks.",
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
                            "Controller rumble",
                            "Dual-motor haptics for punches, hits, landings, and boosts.",
                            f,
                            |ui| {
                                toggle(ui, &mut settings.controller.rumble);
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
                                "Rumble strength",
                                "Overall controller vibration intensity.",
                                &mut settings.controller.rumble_strength,
                                0.0..=1.0,
                                f,
                            );
                        }

                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new("Keyboard Bindings").font(semibold(17.5)).color(p.ink));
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
                            let r_def = ui.button("Reset Defaults");
                            if f_def.apply_ring(ui, &r_def) || r_def.clicked() {
                                settings.keybinds = KeyBindings::default();
                                self.rebinding_action = None;
                            }
                        });
                        ui.label(
                            egui::RichText::new("Click any binding to reassign it (Arrow keys also work for movement).")
                                .font(body(13.0))
                                .color(p.ink_muted),
                        );
                        ui.add_space(6.0);

                        for act in BindAction::ALL {
                            let f = nav.slot();
                            let listening = self.rebinding_action == Some(act);
                            let key_text = if listening {
                                "Press a key… (Esc cancel)".to_owned()
                            } else {
                                format!("{}{}", act.get(&settings.keybinds).label(), act.mouse_note())
                            };
                            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, 36.0));
                            f.paint_row_bg(ui, row);
                            ui.painter().line_segment(
                                [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                                egui::Stroke::new(1.0, p.divider.gamma_multiply(0.85)),
                            );
                            let split = row.min.x + row.width() * 0.52;
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(row.min + Vec2::new(8.0, 0.0), Pos2::new(split - 8.0, row.max.y)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    ui.label(egui::RichText::new(act.label()).font(body(14.0)).color(if f.highlight { p.accent } else { p.ink }));
                                },
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(Pos2::new(split, row.min.y), row.max))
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
                        ui.label(egui::RichText::new("Controller & System Shortcuts").font(semibold(15.5)).color(p.ink));
                        ui.add_space(4.0);
                        let ps = detected_kind == ControllerKind::PlayStation;
                        let binds: [(&str, &str, &str); 10] = if ps {
                            [
                                ("Camera & Distance", "R-Stick · R3 recenter · D-Pad ↑↓", "Mouse · Scroll zoom"),
                                ("Jump / Shoot / Grimace", "Cross / Square / Circle", "Custom keys"),
                                ("Strafe / Crouch / Look", "R1·R2 / L1·L2 / Triangle", "Custom keys"),
                                ("Rocket Boost", "Hold Square in flight", "Hold Left Click"),
                                ("Free Camera", "D-Pad ←", "P"),
                                ("Classic / Remastered", "D-Pad →", "F1"),
                                ("Classic / Modern UI", "—", "F2"),
                                ("Skip Cutscene", "Cross", "Enter / Tab"),
                                ("Photo Mode", "Create / Select", "F6"),
                                ("Pause Menu", "Options / Start", "Esc"),
                            ]
                        } else {
                            [
                                ("Camera & Distance", "R-Stick · R3 recenter · D-Pad ↑↓", "Mouse · Scroll zoom"),
                                ("Jump / Shoot / Grimace", "A / X / B", "Custom keys"),
                                ("Strafe / Crouch / Look", "RB·RT / LB·LT / Y", "Custom keys"),
                                ("Rocket Boost", "Hold X in flight", "Hold Left Click"),
                                ("Free Camera", "D-Pad ←", "P"),
                                ("Classic / Remastered", "D-Pad →", "F1"),
                                ("Classic / Modern UI", "—", "F2"),
                                ("Skip Cutscene", "A / Cross", "Enter / Tab"),
                                ("Photo Mode", "View / Select", "F6"),
                                ("Pause Menu", "Menu / Start", "Esc"),
                            ]
                        };
                        for (label, pad_bind, kb_bind) in binds {
                            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, 32.0));
                            ui.painter().line_segment(
                                [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                                egui::Stroke::new(1.0, p.divider.gamma_multiply(0.75)),
                            );
                            let c1 = row.min.x + row.width() * 0.36;
                            let c2 = row.min.x + row.width() * 0.70;
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(row.min, Pos2::new(c1 - 8.0, row.max.y)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    ui.label(egui::RichText::new(label).font(body(13.5)).color(p.ink));
                                },
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(Pos2::new(c1, row.min.y), Pos2::new(c2 - 8.0, row.max.y)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    if pad_bind == "—" {
                                        ui.label(egui::RichText::new("—").font(body(13.0)).color(p.ink_muted.gamma_multiply(0.55)));
                                    } else {
                                        egui::Frame::NONE
                                            .fill(p.surface)
                                            .stroke(if p.dark { egui::Stroke::NONE } else { egui::Stroke::new(1.0, p.border) })
                                            .corner_radius(6.0)
                                            .inner_margin(egui::Margin::symmetric(8, 2))
                                            .show(ui, |ui| {
                                                ui.label(egui::RichText::new(pad_bind).font(semibold(12.5)).color(p.accent));
                                            });
                                    }
                                },
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(Pos2::new(c2, row.min.y), row.max))
                                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                                |ui| {
                                    egui::Frame::NONE
                                        .fill(if p.dark { p.recessed } else { p.card })
                                        .stroke(egui::Stroke::new(1.0, p.border))
                                        .corner_radius(6.0)
                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                        .show(ui, |ui| {
                                            ui.label(egui::RichText::new(kb_bind).font(semibold(12.5)).color(p.ink_muted));
                                        });
                                },
                            );
                            ui.advance_cursor_after_rect(row);
                        }
                    });
            }
            _ => {
                egui::ScrollArea::vertical()
                    .id_salt("options_folder_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let row_w = (panel_w - 16.0).max(320.0);
                        ui.set_width(row_w);

                        match data {
                            Ok(d) => status_pill(
                                ui,
                                &format!(
                                    "Verified Rayman 3 installation · {} levels · {} textures",
                                    d.levels.len(),
                                    group_digits(d.texture_count())
                                ),
                                p.emerald,
                            ),
                            Err(_) => status_pill(ui, "Rayman 3 installation required", p.berry),
                        }
                        ui.add_space(12.0);

                        ui.label(egui::RichText::new("Rayman 3 Installation Folder").font(semibold(17.5)).color(p.ink));
                        ui.label(
                            egui::RichText::new(
                                "Point to your pre-installed Rayman 3 folder (or its Gamedatabin subfolder). \
                                 Original game files are read-only and never modified.",
                            )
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
                            let r_ap = primary_button(ui, "Apply Folder");
                            if f_ap.apply_ring(ui, &r_ap) || r_ap.clicked() {
                                let p_buf = PathBuf::from(self.folder_edit.trim());
                                settings.game_dir = (!self.folder_edit.trim().is_empty()).then_some(p_buf);
                                action = Some(Action::ReloadData);
                            }
                            let f_br = nav.slot();
                            nav.horizontal_step(f_br, true, true);
                            let r_br = ui.add_enabled(!picking, egui::Button::new(if picking { "Waiting…" } else { "Browse…" }));
                            if (f_br.apply_ring(ui, &r_br) && !picking) || r_br.clicked() {
                                let initial = (!self.folder_edit.trim().is_empty()).then(|| PathBuf::from(self.folder_edit.trim()));
                                self.start_folder_browse(BrowseTarget::GameFolder, "Select your Rayman 3 installation folder", initial);
                            }
                            let f_ad = nav.slot();
                            nav.horizontal_step(f_ad, true, false);
                            let r_ad = ui.button("Auto-Detect");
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
                        if let Some(note) = &self.browse_note {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(note).font(body(13.0)).color(p.accent));
                        }

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(egui::RichText::new("Model & Texture Replacement Pipeline").font(semibold(17.5)).color(p.ink));
                        ui.label(
                            egui::RichText::new(
                                "Manage your rework folder, export/replace 3D models & textures, and launch the Dev Model Showcase Playground under Dev.",
                            )
                            .font(body(13.5))
                            .color(p.ink_muted),
                        );
                        ui.add_space(6.0);
                        let f_dev = nav.slot();
                        let r_dev = ui.button("Open Dev Hub");
                        if f_dev.apply_ring(ui, &r_dev) || r_dev.clicked() {
                            self.page = Page::Dev;
                            self.dev_focus = 0;
                        }

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(egui::RichText::new("Video Cutscenes (Bink .bik)").font(semibold(17.5)).color(p.ink));
                        ui.label(
                            egui::RichText::new(
                                "Doctor Otto, Roméo, and story FMVs decode using FFmpeg (detected automatically or stored locally).",
                            )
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
                                status_pill(ui, "FFmpeg ready — Bink (.bik) cutscenes enabled", p.emerald);
                            }
                            _ => {
                                status_pill(ui, "FFmpeg not found — story FMVs will skip", p.accent);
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
                                        egui::RichText::new(if busy { "Installing…" } else { "Install FFmpeg Automatically" })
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
                            let r_fc = ui.button("Re-check FFmpeg");
                            if f_fc.apply_ring(ui, &r_fc) || r_fc.clicked() {
                                self.ffmpeg_available = Some(video::is_ffmpeg_available());
                            }
                            if !ff_ok {
                                let f_fd = nav.slot();
                                nav.horizontal_step(f_fd, true, false);
                                let r_fd = ui.button("FFmpeg Download Page");
                                if f_fd.apply_ring(ui, &r_fd) || r_fd.clicked() {
                                    open_external_url("https://ffmpeg.org/download.html");
                                }
                            }
                        });

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(
                            egui::RichText::new(format!("Updates · Remaster Havoc v{}", updater::CURRENT_VERSION))
                                .font(semibold(17.5))
                                .color(p.ink),
                        );
                        ui.add_space(6.0);
                        if crate::launcher::is_managed() {
                            status_pill(ui, "Managed by RecompLauncher", p.emerald);
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("RecompLauncher keeps Remaster Havoc up to date.")
                                    .font(body(13.5))
                                    .color(p.ink_muted),
                            );
                            ui.add_space(10.0);
                            let mut opt_open_url: Option<String> = None;
                            ui.horizontal_wrapped(|ui| {
                                let f_cl = nav.slot();
                                nav.horizontal_step(f_cl, false, true);
                                let r_cl = ui.button("Version History & Patch Notes");
                                if f_cl.apply_ring(ui, &r_cl) || r_cl.clicked() {
                                    self.changelog_return_page = Page::Options;
                                    self.changelog.reset(false);
                                    self.page = Page::Changelog;
                                }
                                let f_gh = nav.slot();
                                nav.horizontal_step(f_gh, true, false);
                                let r_gh = ui.button("GitHub Releases");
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
                                    status_pill(ui, "Checking GitHub for updates…", p.accent);
                                }
                                UpdateState::Available(info) => {
                                    status_pill(ui, &format!("Update available: {}", info.tag_name), p.accent);
                                }
                                UpdateState::Downloading { downloaded, total, .. } => {
                                    let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                                    status_pill(ui, &format!("Downloading update… {pct}%"), p.accent);
                                }
                                UpdateState::Installing { .. } => {
                                    status_pill(ui, "Installing update…", p.accent);
                                }
                                UpdateState::ReadyToRestart { version, .. } => {
                                    status_pill(ui, &format!("v{version} installed — restart required"), p.emerald);
                                }
                                UpdateState::UpToDate { latest, .. } => {
                                    let label = match latest {
                                        Some(tag) => format!("Up to date (latest on GitHub: {tag})"),
                                        None => "Up to date".to_owned(),
                                    };
                                    status_pill(ui, &label, p.emerald);
                                }
                                UpdateState::Failed { message, .. } => {
                                    status_pill(ui, message, p.berry);
                                }
                                UpdateState::Idle => {
                                    status_pill(ui, "Not checked yet", p.ink_muted);
                                }
                            }
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                let busy = self.updater.is_busy();
                                let f_chk = nav.slot();
                                nav.horizontal_step(f_chk, false, true);
                                let r_chk = ui.add_enabled(!busy, egui::Button::new(if busy { "Working…" } else { "Check for Updates" }));
                                if (f_chk.apply_ring(ui, &r_chk) && !busy) || r_chk.clicked() {
                                    opt_check = true;
                                }
                                if let UpdateState::Available(info) = &self.updater.state {
                                    if info.asset.is_some() {
                                        let f_up = nav.slot();
                                        nav.horizontal_step(f_up, true, true);
                                        let r_up = primary_button(ui, &format!("Update & Restart ({})", info.tag_name));
                                        if f_up.apply_ring(ui, &r_up) || r_up.clicked() {
                                            opt_install = Some(info.clone());
                                        }
                                    }
                                }
                                if let UpdateState::ReadyToRestart { exe_path, .. } = &self.updater.state {
                                    let f_rs = nav.slot();
                                    nav.horizontal_step(f_rs, true, true);
                                    let r_rs = ui.add(
                                        egui::Button::new(egui::RichText::new("Restart Now").color(p.on_emerald).font(semibold(15.0)))
                                            .fill(p.emerald)
                                            .stroke(egui::Stroke::NONE),
                                    );
                                    if f_rs.apply_ring(ui, &r_rs) || r_rs.clicked() {
                                        opt_restart = Some(exe_path.clone());
                                    }
                                }
                                let f_cl = nav.slot();
                                nav.horizontal_step(f_cl, true, true);
                                let r_cl = ui.button("Version History & Patch Notes");
                                if f_cl.apply_ring(ui, &r_cl) || r_cl.clicked() {
                                    self.changelog_return_page = Page::Options;
                                    self.changelog.reset(false);
                                    self.page = Page::Changelog;
                                }
                                let f_gh = nav.slot();
                                nav.horizontal_step(f_gh, true, false);
                                let r_gh = ui.button("GitHub Releases");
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
                                "Check for updates on startup",
                                "Check GitHub in the background when opening the main menu.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.updates.check_on_startup);
                                },
                            );
                            let f = nav.slot();
                            if f.toggled() {
                                settings.updates.auto_update = !settings.updates.auto_update;
                            }
                            setting_row(
                                ui,
                                row_w,
                                "Auto-update automatically",
                                "Download and install new releases automatically when found.",
                                f,
                                |ui| {
                                    toggle(ui, &mut settings.updates.auto_update);
                                },
                            );
                        }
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
        if *settings != before && action.is_none() {
            action = Some(Action::SettingsChanged);
        }
        action
    }

    fn level_select_page(
        &mut self,
        ui: &mut egui::Ui,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        pad: GamepadFrame,
        page_nav: PageNav,
        actions: &mut Vec<Action>,
    ) {
        let p = current();
        let Ok(game_data) = data else {
            if let Err(e) = data {
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Progress Hub").font(display(36.0)).color(p.ink));
                ui.add_space(10.0);
                status_pill(ui, "Rayman 3 Installation Required", p.berry);
                ui.add_space(10.0);
                ui.colored_label(p.berry, e);
                ui.add_space(10.0);
                let resp = primary_button(ui, "Set Rayman 3 Folder");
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
            .show(ui, game_data, saves, &self.world_covers, pad, page_nav, actions);
    }

    fn play_page(
        &mut self,
        ui: &mut egui::Ui,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        pad: GamepadFrame,
        page_nav: PageNav,
        actions: &mut Vec<Action>,
    ) {
        let pal = current();
        let panel_w = ui.max_rect().width().min(860.0);
        ui.set_max_width(panel_w);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Play").font(display(36.0)).color(pal.ink));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pad.connected {
                    let (lb, rb) = match pad.kind {
                        ControllerKind::PlayStation => ("L1", "R1"),
                        ControllerKind::Nintendo => ("L", "R"),
                        _ => ("LB", "RB"),
                    };
                    bumper_badge(ui, rb);
                    ui.label(egui::RichText::new("Save Slot").font(body(12.5)).color(pal.ink_muted));
                    bumper_badge(ui, lb);
                }
            });
        });
        ui.add_space(6.0);
        if let Err(e) = data {
            status_pill(ui, "Rayman 3 Installation Required", pal.berry);
            ui.add_space(10.0);
            ui.colored_label(pal.berry, e);
            ui.add_space(10.0);
            let resp = primary_button(ui, "Set Rayman 3 Folder");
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
                                    egui::RichText::new(format!("Slot {}", idx + 1))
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
                                        ui.label(egui::RichText::new("Empty").font(body(11.5)).color(pal.ink_muted.gamma_multiply(0.75)));
                                    }
                                });
                            },
                        );
                        if let Some(s) = slot_state {
                            let cont = s.continue_level();
                            let (world_name, stage_title) = r3_sim::campaign::find_stage(&cont)
                                .map(|(_, w, st)| (w.name, st.title))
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
                                "Score {} · {}",
                                group_digits(s.total_score().max(0) as usize),
                                save::format_play_time(s.play_time_secs)
                            );
                            ui.add(egui::Label::new(egui::RichText::new(footer).font(body(11.0)).color(pal.ink_muted)).truncate());
                        } else {
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new("No saved progress").font(body(12.5)).color(pal.ink_muted));
                            ui.label(egui::RichText::new("Select to start here").font(body(11.0)).color(pal.ink_muted.gamma_multiply(0.75)));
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
        let opt_w = ((panel_w - option_gap) * 0.5).floor().max(260.0);
        let opt_h = 222.0;
        ui.allocate_ui_with_layout(
            egui::vec2(panel_w, opt_h),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = option_gap;

                // Option 1: Start / Continue Current Chapter
                let f_cont = nav.slot();
                ui.allocate_ui_with_layout(
                    egui::vec2(opt_w, opt_h),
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
                                let inner_w = (opt_w - 40.0).max(200.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(opt_h - 36.0);
                                let (world_opt, stage_title, pct, summary_line, btn_label) = if let Some(s) = active_save {
                                    let cont = s.continue_level();
                                    let found = r3_sim::campaign::find_stage(&cont);
                                    let world = found.map(|(_, w, _)| w);
                                    let st_title = found.map_or(cont.as_str(), |(_, _, st)| st.title);
                                    let pct = (s.completion_fraction() * 100.0).round() as u32;
                                    let counts = s.campaign_counts();
                                    let line = format!(
                                        "Cages {}/{} · Secrets {}/{} · {}",
                                        counts.cages_found,
                                        counts.cages_total,
                                        counts.secrets_found,
                                        counts.secrets_total,
                                        save::format_play_time(s.play_time_secs)
                                    );
                                    (world, st_title.to_owned(), Some(pct), line, format!("Play · {st_title}"))
                                } else {
                                    (
                                        r3_sim::campaign::world_by_env(1),
                                        "Glade of Dreams".to_owned(),
                                        None,
                                        "Starts a fresh campaign from World 1 with auto-save.".to_owned(),
                                        format!("Start New Campaign (Slot {})", slot + 1),
                                    )
                                };

                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("CURRENT CHAPTER")
                                            .font(semibold(11.5))
                                            .color(pal.accent),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let Some(s) = active_save {
                                            if s.end_of_game {
                                                ui.label(egui::RichText::new("★ Complete").font(semibold(12.0)).color(pal.emerald));
                                            } else if let Some(p) = pct {
                                                ui.label(egui::RichText::new(format!("{p}%")).font(semibold(12.0)).color(pal.accent));
                                            }
                                        } else {
                                            ui.label(egui::RichText::new("New Slot").font(semibold(12.0)).color(pal.ink_muted));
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
                                        let w_name = world_opt.map_or("Rayman 3", |w| w.name);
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
                    egui::vec2(opt_w, opt_h),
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
                                let inner_w = (opt_w - 40.0).max(200.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(opt_h - 36.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("QUICK LOAD (F9)")
                                            .font(semibold(11.5))
                                            .color(if has_qs { qs_accent } else { pal.ink_muted.gamma_multiply(0.7) }),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let Some(qs) = saves.quicksave.as_ref() {
                                            if let Some(qs_slot) = qs.slot {
                                                ui.label(
                                                    egui::RichText::new(format!("Slot {}", qs_slot + 1))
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
                                            let w_name = qs_world.map_or("Saved Position", |w| w.name);
                                            ui.label(egui::RichText::new(w_name).font(semibold(18.0)).color(pal.ink));
                                            ui.label(egui::RichText::new(qs.stage_title()).font(semibold(14.5)).color(qs_accent));
                                        });
                                    });
                                    ui.add_space(10.0);
                                    ui.label(
                                        egui::RichText::new(format!("Saved {} · Exact spot on foot", qs.time_label()))
                                            .font(body(12.5))
                                            .color(pal.ink_muted),
                                    );
                                    ui.add_space(14.0);
                                    let r_qs = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("Load Quicksave").font(semibold(15.0)).color(pal.on_cyan),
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
                                        egui::RichText::new("No Quicksave Yet")
                                            .font(semibold(18.0))
                                            .color(pal.ink_muted.gamma_multiply(0.85)),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Press F5 while grounded on foot in-game to capture an instant snapshot of your exact position.",
                                        )
                                        .font(body(13.0))
                                        .color(pal.ink_muted.gamma_multiply(0.78)),
                                    );
                                    ui.add_space(24.0);
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new(
                                            egui::RichText::new("No Quicksave Available")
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
                egui::Button::new(egui::RichText::new("Open Level Select & Progress Hub →").font(semibold(14.0)).color(pal.ink))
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
                    ui.label(egui::RichText::new(format!("Reset Slot {}?", slot + 1)).color(pal.accent).font(semibold(13.5)));
                    let f_cr = nav.slot();
                    let r_cr = ui.add(
                        egui::Button::new(egui::RichText::new("Confirm Reset").color(pal.on_berry).font(semibold(13.5)))
                            .fill(pal.berry)
                            .stroke(egui::Stroke::NONE),
                    );
                    if f_cr.apply_ring(ui, &r_cr) || r_cr.clicked() {
                        self.confirm_overwrite_slot = None;
                        actions.push(Action::NewCampaign { slot });
                    }
                    let f_cc = nav.slot();
                    let r_cc = ui.button("Cancel");
                    if f_cc.apply_ring(ui, &r_cc) || r_cc.clicked() {
                        self.confirm_overwrite_slot = None;
                    }
                } else {
                    let f_nc = nav.slot();
                    let r_nc = ui.button("New Campaign");
                    if f_nc.apply_ring(ui, &r_nc) || r_nc.clicked() {
                        self.confirm_delete_slot = None;
                        self.confirm_overwrite_slot = Some(slot);
                    }
                }

                if self.confirm_delete_slot == Some(slot) {
                    ui.label(egui::RichText::new(format!("Delete Slot {}?", slot + 1)).color(pal.berry).font(semibold(13.5)));
                    let f_cd = nav.slot();
                    let r_cd = ui.add(
                        egui::Button::new(egui::RichText::new("Confirm Delete").color(pal.on_berry).font(semibold(13.5)))
                            .fill(pal.berry)
                            .stroke(egui::Stroke::NONE),
                    );
                    if f_cd.apply_ring(ui, &r_cd) || r_cd.clicked() {
                        self.confirm_delete_slot = None;
                        actions.push(Action::DeleteSlot(slot));
                    }
                    let f_cc = nav.slot();
                    let r_cc = ui.button("Cancel");
                    if f_cc.apply_ring(ui, &r_cc) || r_cc.clicked() {
                        self.confirm_delete_slot = None;
                    }
                } else {
                    let f_ds = nav.slot();
                    let r_ds = ui.add(egui::Button::new(egui::RichText::new("Delete Slot").color(pal.berry)));
                    if f_ds.apply_ring(ui, &r_ds) || r_ds.clicked() {
                        self.confirm_overwrite_slot = None;
                        self.confirm_delete_slot = Some(slot);
                    }
                }
            }
        });

        self.play_item_count = nav.count.max(1);
        if self.play_focus >= self.play_item_count {
            self.play_focus = self.play_item_count - 1;
        }
    }
}

const MENU_SIZES: [(&str, f32); 4] = [("Small", 0.85), ("Normal", 1.0), ("Large", 1.2), ("Larger", 1.4)];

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

/// One settings row: label and description on the left, control aligned on the right,
/// with controller/keyboard focus highlight and auto-scroll.
fn setting_row(ui: &mut egui::Ui, row_w: f32, label: &str, note: &str, focus: SlotFocus, control: impl FnOnce(&mut egui::Ui)) {
    let p = current();
    let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, 60.0));
    focus.paint_row_bg(ui, row);
    ui.painter().line_segment(
        [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, p.divider),
    );
    let text = Rect::from_min_max(row.min + Vec2::new(10.0, 0.0), Pos2::new(row.min.x + row.width() * 0.48 - 14.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(label).font(semibold(16.0)).color(if focus.highlight { p.accent } else { p.ink }));
        ui.label(egui::RichText::new(note).color(p.ink_muted).font(body(13.0)));
    });
    let split = row.min.x + row.width() * 0.48;
    let control_rect = Rect::from_min_max(Pos2::new(split, row.min.y), row.max);
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(control_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        control,
    );
    ui.advance_cursor_after_rect(row);
    ui.add_space(6.0);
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
