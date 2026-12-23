//! Main menu and front-end screens drawn with egui.

mod levels;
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
    BindAction, BindKey, DlssMode, FpsCap, GraphicsQuality, KeyBindings, LightShadows, Settings,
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
    Options,
    Extras,
    Levels,
    Textures,
    Fonts,
    Quit,
}

const ENTRIES: [(&str, Page); 4] = [
    ("Play", Page::Play),
    ("Options", Page::Options),
    ("Extras", Page::Extras),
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
            Page::Options => Some(Page::Options),
            Page::Extras | Page::Levels | Page::Textures | Page::Fonts => Some(Page::Extras),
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
    /// Expanded world (`1..=9`) in the Play page campaign progression list.
    expanded_world: Option<u8>,
    /// Active keybind rebind listener inside Options → Controls.
    rebinding_action: Option<BindAction>,
    /// Cached FFmpeg availability for `.bik` video cutscenes (`Options → Data & Updates`).
    ffmpeg_available: Option<bool>,
    /// Background 1-click FFmpeg installer for Windows / macOS.
    ffmpeg_installer: FfmpegInstaller,
    /// Background GitHub version check & automatic updater.
    updater: Updater,
}

impl Menu {
    pub fn new(settings: &Settings) -> Self {
        Self {
            page: Page::Home,
            hover: 0,
            dot_y: None,
            options_tab: 0,
            folder_edit: settings.game_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            rework_edit: settings.rework().root().display().to_string(),
            browse_rx: None,
            browse_note: None,
            textures: None,
            levels: None,
            confirm_delete_slot: None,
            confirm_overwrite_slot: None,
            expanded_world: None,
            rebinding_action: None,
            ffmpeg_available: None,
            ffmpeg_installer: FfmpegInstaller::new(),
            updater: Updater::new(),
        }
    }

    /// Triggers the non-blocking startup version check against GitHub Releases.
    pub fn start_startup_update_check(&mut self) {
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
        self.page = match page {
            "play" => Page::Play,
            "extras" => Page::Extras,
            "levels" => Page::Levels,
            "textures" => Page::Textures,
            "fonts" => Page::Fonts,
            "options" => {
                self.options_tab = 0;
                Page::Options
            }
            "audio" | "sound" => {
                self.options_tab = 1;
                Page::Options
            }
            "controls" => {
                self.options_tab = 2;
                Page::Options
            }
            "data" | "folder" | "updates" => {
                self.options_tab = 3;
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
            _ => {}
        }
    }

    /// The game data was (re)opened.
    pub fn data_changed(&mut self) {
        self.textures = None;
        self.levels = None;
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

        let screen = ui.max_rect();
        let painter = ui.painter().clone();

        // Background: rich night gradient with a warm violet top-right glow
        painter.rect_filled(screen, 0.0, NIGHT);
        let mesh = {
            let mut m = egui::Mesh::default();
            let i = m.vertices.len() as u32;
            m.colored_vertex(screen.left_top(), NIGHT);
            m.colored_vertex(screen.right_top(), NIGHT);
            m.colored_vertex(screen.right_bottom(), NIGHT_DEEP);
            m.colored_vertex(screen.left_bottom(), NIGHT_DEEP);
            m.add_triangle(i, i + 1, i + 2);
            m.add_triangle(i, i + 2, i + 3);
            m
        };
        painter.add(egui::Shape::mesh(mesh));
        let glow = Pos2::new(screen.min.x + screen.width() * 0.82, screen.min.y + screen.height() * 0.14);
        for k in (1..=36).rev() {
            painter.circle_filled(glow, 16.0 * k as f32, egui::Color32::from_rgba_unmultiplied(0x6b, 0x4f, 0xa8, 3));
        }

        let left = screen.min.x + (screen.width() * 0.06).max(36.0);
        let top = screen.min.y + (screen.height() * 0.075).max(32.0);
        painter.text(Pos2::new(left - 2.0, top), Align2::LEFT_TOP, "Remaster Havoc", display(62.0), MIST);
        painter.text(
            Pos2::new(left, top + 70.0),
            Align2::LEFT_TOP,
            "Rayman 3: Hoodlum Havoc · Remastered",
            semibold(17.0),
            ACCENT,
        );

        // Keyboard + controller navigation
        let (kb_up, kb_down, kb_enter, kb_esc) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        let up = kb_up || pad.nav_up;
        let down = kb_down || pad.nav_down;
        let enter = kb_enter || pad.south_pressed;
        let esc = kb_esc || pad.east_pressed;
        if pad.connected {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
        }
        if esc && self.page != Page::Home {
            if self.rebinding_action.is_some() {
                self.rebinding_action = None;
            } else {
                self.page = match self.page {
                    Page::Levels | Page::Textures | Page::Fonts => Page::Extras,
                    _ => Page::Home,
                };
            }
        }
        let nav_open = self.page != Page::Home && !self.page.is_full_screen();
        let mut clicked = None;
        if self.page == Page::Home {
            if down {
                self.hover = (self.hover + 1) % ENTRIES.len();
            }
            if up {
                self.hover = (self.hover + ENTRIES.len() - 1) % ENTRIES.len();
            }
            if enter {
                clicked = Some(self.hover);
            }
        }

        // Full-screen Extras tools (Level Explorer & Texture Studio)
        if self.page.is_full_screen() {
            let area = Rect::from_min_max(
                Pos2::new(left, top + 114.0),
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
                        ui.colored_label(BERRY, e);
                    });
                }
            }
            let back_rect = Rect::from_min_size(Pos2::new(left, screen.max.y - 44.0), Vec2::new(176.0, 30.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(back_rect), |ui| {
                if ui
                    .add(egui::Button::new(egui::RichText::new("Back to Extras (Esc)").font(semibold(13.5)).color(MIST)).fill(DUSK))
                    .clicked()
                {
                    self.page = Page::Extras;
                }
            });
            return actions;
        }

        // Left navigation column
        let y0 = top + 152.0;
        let step = 62.0;
        let x = left + 34.0;
        let mut mouse_hover = None;
        for (i, (label, page)) in ENTRIES.iter().enumerate() {
            let pos = Pos2::new(x, y0 + i as f32 * step);
            let galley = painter.layout_no_wrap(label.to_string(), display(40.0), MIST);
            let rect = Rect::from_min_size(pos, galley.size() + Vec2::new(40.0, 0.0));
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
                i == self.hover
            };
            painter.text(
                pos,
                Align2::LEFT_TOP,
                label,
                display(40.0),
                if active { MIST } else { LILAC.gamma_multiply(0.88) },
            );
        }
        if let (Some(i), false) = (mouse_hover, nav_open) {
            self.hover = i;
        }
        if let Some(i) = clicked {
            let page = ENTRIES[i].1;
            self.hover = i;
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
        let target = y0 + dot_index as f32 * step + 23.0;
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let y = self.dot_y.get_or_insert(target);
        *y += (target - *y) * (1.0 - (-dt * 14.0).exp());
        if (*y - target).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        let t = ui.input(|i| i.time) as f32;
        glow_dot(&painter, Pos2::new(left + 11.0, *y), 7.5, 1.0 + 0.12 * (t * 2.4).sin());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));

        // Right content column: starts cleanly below the header, with generous horizontal room
        let right_x = (screen.min.x + screen.width() * 0.31).max(left + 230.0);
        let right = Rect::from_min_max(
            Pos2::new(right_x, top + 116.0),
            Pos2::new(screen.max.x - (screen.width() * 0.05).max(32.0), screen.max.y - 54.0),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| match self.page {
            Page::Home => self.home_page(ui, settings, data, saves, &mut actions),
            Page::Play => self.play_page(ui, data, saves, &mut actions),
            Page::Extras => self.extras_page(ui, data, assets),
            Page::Fonts => self.fonts_page(ui, assets),
            Page::Options => {
                if self.rebinding_action.is_none() {
                    if pad.l1_pressed || pad.nav_left {
                        self.options_tab = (self.options_tab + 3) % 4;
                    }
                    if pad.r1_pressed || pad.nav_right {
                        self.options_tab = (self.options_tab + 1) % 4;
                    }
                } else if let Some(captured) = ui.input(BindKey::capture_from_egui) {
                    if let Some(act) = self.rebinding_action.take() {
                        act.set(&mut settings.keybinds, captured);
                        actions.push(Action::SettingsChanged);
                    }
                }
                if let Some(a) = self.options(ui, settings, data, dlss_available, pad.kind, controller_name) {
                    actions.push(a);
                }
            }
            Page::Quit => {
                ui.add_space(76.0);
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.85))
                    .stroke(egui::Stroke::new(1.0, DUSK_HI))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.label(egui::RichText::new("Quit Remaster Havoc?").font(display(34.0)).color(MIST));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Your settings and campaign progress are saved automatically.").font(body(15.0)).color(LILAC));
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::Button::new(egui::RichText::new("Quit to Desktop").color(NIGHT).font(semibold(15.5))).fill(BERRY))
                                .clicked()
                                || enter
                            {
                                actions.push(Action::Quit);
                            }
                            if ui.button("Stay").clicked() {
                                self.page = Page::Home;
                            }
                        });
                    });
            }
            Page::Levels | Page::Textures => {}
        });

        // Clean footer: subtle navigation hint on left, GitHub link + version + interactive update status on right
        let nav_hint = if pad.connected {
            match pad.kind {
                ControllerKind::PlayStation => "D-Pad / Stick Navigate · Cross Select · Circle Back",
                ControllerKind::Nintendo => "D-Pad / Stick Navigate · B Select · A Back",
                _ => "D-Pad / Stick Navigate · A Select · B Back",
            }
        } else {
            "↑↓ Navigate · Enter Select · Esc Back"
        };
        painter.text(
            Pos2::new(left, screen.max.y - 26.0),
            Align2::LEFT_CENTER,
            nav_hint,
            body(13.0),
            LILAC.gamma_multiply(0.68),
        );

        let right_edge = screen.max.x - 36.0;
        let footer_y = screen.max.y - 26.0;

        // Interactive version/update status indicator on far right of footer
        let (status_label, status_col, status_tip, status_clickable) = match &self.updater.state {
            UpdateState::Checking { .. } => (
                "Checking updates…".to_owned(),
                LILAC.gamma_multiply(0.82),
                "Checking GitHub for newer releases…".to_owned(),
                false,
            ),
            UpdateState::Available(info) => (
                format!("Update {} available", info.tag_name),
                ACCENT,
                format!("Update {} available — click to view or install automatically", info.tag_name),
                true,
            ),
            UpdateState::Downloading { downloaded, total, .. } => {
                let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                (
                    format!("Updating… {pct}%"),
                    ACCENT,
                    "Downloading update in background…".to_owned(),
                    true,
                )
            }
            UpdateState::Installing { .. } => (
                "Installing update…".to_owned(),
                ACCENT,
                "Verifying and installing updated binary…".to_owned(),
                false,
            ),
            UpdateState::ReadyToRestart { version, .. } => (
                format!("Restart to apply v{version}"),
                EMERALD,
                format!("Remaster Havoc v{version} is installed — click to restart now"),
                true,
            ),
            UpdateState::UpToDate { latest, .. } => {
                let tip = match latest {
                    Some(tag) => format!("Up to date (latest on GitHub: {tag}) · Click to check again"),
                    None => "Up to date · Click to check GitHub for updates".to_owned(),
                };
                ("Up to date".to_owned(), EMERALD.gamma_multiply(0.85), tip, true)
            }
            UpdateState::Failed { message, .. } => (
                "Check updates".to_owned(),
                LILAC.gamma_multiply(0.84),
                format!("{message} · Click to retry"),
                true,
            ),
            UpdateState::Idle => (
                "Check updates".to_owned(),
                LILAC.gamma_multiply(0.84),
                "Click to check GitHub for a newer release".to_owned(),
                true,
            ),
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
        let draw_col = if status_clickable && status_resp.hovered() { MIST } else { status_col };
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

        let version_text = concat!("  ·  Remaster Havoc v", env!("CARGO_PKG_VERSION"), "  ·  ");
        let version_galley = painter.layout_no_wrap(
            version_text.to_owned(),
            body(13.0),
            LILAC.gamma_multiply(0.68),
        );
        let version_pos = Pos2::new(status_pos.x - version_galley.size().x, footer_y - version_galley.size().y * 0.5);
        painter.galley(version_pos, version_galley, LILAC.gamma_multiply(0.68));

        const REPO_LABEL: &str = "github.com/JaChriCaeTob/remaster-havoc";
        const REPO_URL: &str = "https://github.com/JaChriCaeTob/remaster-havoc";
        let link_size = painter
            .layout_no_wrap(REPO_LABEL.to_owned(), semibold(13.0), MIST)
            .size();
        let link_pos = Pos2::new(version_pos.x - link_size.x, footer_y - link_size.y * 0.5);
        let link_rect = Rect::from_min_size(link_pos, link_size).expand2(Vec2::new(4.0, 3.0));
        let link_resp = ui
            .interact(link_rect, ui.scope_id().with("github_credit"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(REPO_URL);
        let link_col = if link_resp.hovered() {
            ACCENT
        } else {
            LILAC.gamma_multiply(0.84)
        };
        let link_galley = painter.layout_no_wrap(REPO_LABEL.to_owned(), semibold(13.0), link_col);
        painter.galley(link_pos, link_galley, link_col);
        if link_resp.hovered() {
            let uy = link_pos.y + link_size.y + 1.0;
            painter.line_segment(
                [Pos2::new(link_pos.x, uy), Pos2::new(link_pos.x + link_size.x, uy)],
                egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.85)),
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
        actions: &mut Vec<Action>,
    ) {
        let mut start_download: Option<updater::UpdateInfo> = None;
        let mut cancel_download = false;
        let mut retry_check = false;
        let mut dismiss = false;
        let mut open_url: Option<String> = None;
        let mut restart_path: Option<PathBuf> = None;
        let mut auto_before = settings.updates.auto_update;

        match &self.updater.state {
            UpdateState::Available(info) if !self.updater.banner_dismissed => {
                let warn_amber = egui::Color32::from_rgb(0xff, 0xa8, 0x38);
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(0x3a, 0x25, 0x45).gamma_multiply(0.96))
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
                                        .color(ACCENT),
                                );
                            });
                        });
                        ui.add_space(7.0);
                        ui.label(
                            egui::RichText::new(format!("Remaster Havoc {} is available", info.tag_name))
                                .font(semibold(18.0))
                                .color(MIST),
                        );
                        let desc = if !info.summary.is_empty() {
                            info.summary.clone()
                        } else {
                            "A newer release is available on GitHub. Your saves, settings, and Rayman 3 files are preserved.".to_owned()
                        };
                        ui.label(egui::RichText::new(desc).font(body(13.5)).color(LILAC));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if let Some(asset) = &info.asset {
                                let label = if asset.size > 0 {
                                    format!("Update & Restart ({})", updater::format_bytes(asset.size))
                                } else {
                                    "Update & Restart".to_owned()
                                };
                                if primary_button(ui, &label).clicked() {
                                    start_download = Some(info.clone());
                                }
                            } else if primary_button(ui, "Check Again").clicked() {
                                retry_check = true;
                            }
                            if ui.button("Release Notes").clicked() {
                                open_url = Some(info.html_url.clone());
                            }
                            if ui.button("Dismiss").clicked() {
                                dismiss = true;
                            }
                        });
                        if info.asset.is_none() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Release package for this platform is still building — click Check Again in a moment.")
                                    .font(body(12.5))
                                    .color(LILAC.gamma_multiply(0.82)),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            toggle(ui, &mut auto_before);
                            ui.label(
                                egui::RichText::new("Update automatically on startup for future releases")
                                    .font(body(13.0))
                                    .color(LILAC),
                            );
                        });
                    });
                ui.add_space(12.0);
            }
            UpdateState::Downloading { info, downloaded, total } => {
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.95))
                    .stroke(egui::Stroke::new(1.5, ACCENT.gamma_multiply(0.75)))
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
                                    .color(MIST),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let prog = if *total > 0 {
                                    format!("{} / {} ({pct}%)", updater::format_bytes(*downloaded), updater::format_bytes(*total))
                                } else {
                                    updater::format_bytes(*downloaded)
                                };
                                ui.label(egui::RichText::new(prog).font(semibold(13.5)).color(ACCENT));
                            });
                        });
                        ui.add_space(8.0);
                        let bar_w = ui.available_width();
                        let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar_rect, 4.0, NIGHT_DEEP);
                        let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac.max(0.02), bar_rect.height()));
                        ui.painter().rect_filled(fill, 4.0, ACCENT);
                        ui.add_space(10.0);
                        if ui.button("Cancel").clicked() {
                            cancel_download = true;
                        }
                    });
                ui.add_space(12.0);
            }
            UpdateState::Installing { info } => {
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.95))
                    .stroke(egui::Stroke::new(1.5, ACCENT.gamma_multiply(0.75)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        ui.label(
                            egui::RichText::new(format!("Installing Remaster Havoc {}…", info.tag_name))
                                .font(semibold(16.5))
                                .color(MIST),
                        );
                        ui.label(
                            egui::RichText::new("Verifying archive integrity and replacing executable…")
                                .font(body(13.5))
                                .color(LILAC),
                        );
                    });
                ui.add_space(12.0);
            }
            UpdateState::ReadyToRestart { version, exe_path } if !self.updater.banner_dismissed => {
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.95))
                    .stroke(egui::Stroke::new(1.5, EMERALD.gamma_multiply(0.85)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        status_pill(ui, &format!("Updated to v{version}"), EMERALD);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Remaster Havoc v{version} is installed and ready. Restart now to launch the updated version."
                            ))
                            .font(body(14.0))
                            .color(MIST),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new("Restart Now").color(NIGHT).font(semibold(15.5)))
                                        .fill(EMERALD),
                                )
                                .clicked()
                            {
                                restart_path = Some(exe_path.clone());
                            }
                            if ui.button("Later").clicked() {
                                dismiss = true;
                            }
                        });
                    });
                ui.add_space(12.0);
            }
            UpdateState::Failed { message, manual: true, retry_info } if !self.updater.banner_dismissed => {
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.92))
                    .stroke(egui::Stroke::new(1.2, BERRY.gamma_multiply(0.75)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 40.0).max(260.0));
                        ui.label(egui::RichText::new("Update Check / Install Issue").font(semibold(16.0)).color(BERRY));
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(message).font(body(13.5)).color(LILAC));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Retry").clicked() {
                                if let Some(info) = retry_info {
                                    start_download = Some(info.clone());
                                } else {
                                    retry_check = true;
                                }
                            }
                            if ui.button("Open GitHub Releases").clicked() {
                                let url = retry_info
                                    .as_ref()
                                    .map(|i| i.html_url.clone())
                                    .unwrap_or_else(|| updater::RELEASES_PAGE_URL.to_owned());
                                open_url = Some(url);
                            }
                            if ui.button("Dismiss").clicked() {
                                dismiss = true;
                            }
                        });
                    });
                ui.add_space(12.0);
            }
            UpdateState::Checking { manual: true } => {
                status_pill(ui, "Checking GitHub for updates…", ACCENT);
                ui.add_space(10.0);
            }
            UpdateState::UpToDate { latest, manual: true } if !self.updater.banner_dismissed => {
                let text = match latest {
                    Some(tag) => format!("Up to date · Remaster Havoc v{} (latest release {tag})", updater::CURRENT_VERSION),
                    None => format!("Up to date · Remaster Havoc v{}", updater::CURRENT_VERSION),
                };
                ui.horizontal(|ui| {
                    status_pill(ui, &text, EMERALD);
                    if ui.add(egui::Button::new(egui::RichText::new("×").color(LILAC)).frame(false)).clicked() {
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
        actions: &mut Vec<Action>,
    ) {
        let panel_w = ui.max_rect().width().min(720.0);
        egui::ScrollArea::vertical()
            .id_salt("home_page_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let inner_w = (panel_w - 8.0).max(280.0);
                ui.set_max_width(inner_w);
                ui.add_space(4.0);
                self.update_banner(ui, settings, inner_w, actions);
                self.home_page_body(ui, settings, data, saves, inner_w, actions);
            });
    }

    fn home_page_body(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        saves: &SaveBank,
        panel_w: f32,
        actions: &mut Vec<Action>,
    ) {

        match data {
            Ok(_) => {
                status_pill(ui, "Rayman 3 Ready", EMERALD);
                ui.add_space(12.0);

                // Primary hero card: Continue Adventure or Start New Campaign
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.92))
                    .stroke(egui::Stroke::new(1.5, ACCENT.gamma_multiply(0.45)))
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
                                ui.label(egui::RichText::new(format!("SLOT {}", slot + 1)).font(semibold(12.5)).color(LILAC));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let badge = if s.end_of_game {
                                        ("★ Campaign Complete".to_owned(), EMERALD)
                                    } else {
                                        (format!("{pct}% complete"), ACCENT)
                                    };
                                    ui.label(egui::RichText::new(badge.0).font(semibold(13.5)).color(badge.1));
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(world_name).font(display(32.0)).color(MIST));
                            ui.label(egui::RichText::new(stage_title).font(semibold(16.5)).color(ACCENT));
                            ui.add_space(10.0);

                            // Progress bar
                            let bar_w = ui.available_width();
                            let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 6.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_rect, 3.0, NIGHT_DEEP);
                            let frac = s.completion_fraction().max(0.03);
                            let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac, bar_rect.height()));
                            ui.painter().rect_filled(fill, 3.0, if s.end_of_game { EMERALD } else { ACCENT });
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
                                .color(LILAC),
                            );
                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                if primary_button(ui, "Continue Campaign").clicked() {
                                    actions.push(Action::ContinueCampaign { slot });
                                }
                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let qs_accent = egui::Color32::from_rgb(132, 228, 255);
                                    let qs_label = format!("Load Last Quicksave · {}", qs.stage_title());
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(qs_label).font(semibold(15.5)).color(qs_accent),
                                            )
                                            .fill(NIGHT_DEEP)
                                            .stroke(egui::Stroke::new(1.4, qs_accent.gamma_multiply(0.75)))
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(0.0, 38.0)),
                                        )
                                        .on_hover_text(format!(
                                            "Resume exact spot in {} · Saved {}",
                                            qs.world_and_stage(),
                                            qs.time_label()
                                        ))
                                        .clicked()
                                    {
                                        actions.push(Action::LoadQuicksave);
                                    }
                                }
                                if ui.button("Save Slots & Chapters").clicked() {
                                    self.page = Page::Play;
                                }
                            });
                            if let Some(qs) = saves.quicksave.as_ref() {
                                ui.add_space(8.0);
                                let qs_accent = egui::Color32::from_rgb(132, 228, 255);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Last Quicksave (F9): {} · {}",
                                        qs.world_and_stage(),
                                        qs.time_label()
                                    ))
                                    .font(body(13.0))
                                    .color(qs_accent.gamma_multiply(0.90)),
                                );
                            }
                        } else {
                            ui.label(egui::RichText::new("Begin Your Adventure").font(display(32.0)).color(MIST));
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(
                                    "Play Rayman 3: Hoodlum Havoc natively in modern widescreen with real-time lighting, \
                                     modern materials, 3D audio, and full controller or keyboard and mouse support.",
                                )
                                .font(body(14.5))
                                .color(LILAC),
                            );
                            ui.add_space(16.0);
                            ui.horizontal_wrapped(|ui| {
                                if primary_button(ui, "Start New Campaign").clicked() {
                                    actions.push(Action::NewCampaign { slot: saves.active_slot });
                                }
                                if let Some(qs) = saves.quicksave.as_ref() {
                                    let qs_accent = egui::Color32::from_rgb(132, 228, 255);
                                    let qs_label = format!("Load Last Quicksave · {}", qs.stage_title());
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(qs_label).font(semibold(15.5)).color(qs_accent),
                                            )
                                            .fill(NIGHT_DEEP)
                                            .stroke(egui::Stroke::new(1.4, qs_accent.gamma_multiply(0.75)))
                                            .corner_radius(8.0)
                                            .min_size(egui::vec2(0.0, 38.0)),
                                        )
                                        .clicked()
                                    {
                                        actions.push(Action::LoadQuicksave);
                                    }
                                }
                                if ui.button("Choose Save Slot").clicked() {
                                    self.page = Page::Play;
                                }
                            });
                            if let Some(qs) = saves.quicksave.as_ref() {
                                ui.add_space(8.0);
                                let qs_accent = egui::Color32::from_rgb(132, 228, 255);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Last Quicksave (F9): {} · {}",
                                        qs.world_and_stage(),
                                        qs.time_label()
                                    ))
                                    .font(body(13.0))
                                    .color(qs_accent.gamma_multiply(0.90)),
                                );
                            }
                        }
                    });

                ui.add_space(12.0);
                // Quick tips strip
                egui::Frame::NONE
                    .fill(NIGHT_DEEP.gamma_multiply(0.65))
                    .stroke(egui::Stroke::new(1.0, DUSK))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 36.0).max(260.0));
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (key, desc) in [
                            ("F1", "Switch between Remastered and Classic 2003 graphics anytime in-game"),
                            ("F2", "Open Photo Mode with free camera, Depth of Field, and custom sun angle"),
                            ("F5 / F9", "Quicksave & Quickload your exact spot while grounded on foot"),
                            ("Esc / Start", "Pause menu with live Settings, Controls, and Cheats"),
                        ] {
                            ui.horizontal(|ui| {
                                egui::Frame::NONE
                                    .fill(DUSK)
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.label(egui::RichText::new(key).font(semibold(12.5)).color(ACCENT));
                                    });
                                ui.label(egui::RichText::new(desc).font(body(13.5)).color(LILAC));
                            });
                        }
                    });
            }
            Err(e) => {
                status_pill(ui, "Rayman 3 Installation Required", BERRY);
                ui.add_space(16.0);
                egui::Frame::NONE
                    .fill(DUSK.gamma_multiply(0.92))
                    .stroke(egui::Stroke::new(1.5, BERRY.gamma_multiply(0.65)))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(24, 22))
                    .show(ui, |ui| {
                        ui.set_width((panel_w - 48.0).max(260.0));
                        ui.label(egui::RichText::new("Locate Your Rayman 3 Folder").font(display(30.0)).color(MIST));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Remaster Havoc requires a pre-installed copy of Rayman 3: Hoodlum Havoc \
                                 (GOG, Ubisoft Connect, Steam, or Retail). Original game files are read-only and never modified.",
                            )
                            .font(body(14.5))
                            .color(LILAC),
                        );
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new(e).font(body(13.5)).color(BERRY));
                        if let Some(note) = &self.browse_note {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(note).font(body(13.0)).color(ACCENT));
                        }
                        ui.add_space(16.0);
                        ui.horizontal_wrapped(|ui| {
                            let picking = self.browse_rx.is_some();
                            if ui
                                .add_enabled(
                                    !picking,
                                    egui::Button::new(
                                        egui::RichText::new(if picking { "Waiting for dialog…" } else { "Browse for Game Folder…" })
                                            .color(NIGHT)
                                            .font(semibold(15.5)),
                                    )
                                    .fill(ACCENT),
                                )
                                .clicked()
                            {
                                self.start_folder_browse(BrowseTarget::GameFolder, "Select your Rayman 3 installation folder", None);
                            }
                            if ui.button("Auto-Detect").clicked() {
                                if let Some(found) = r3_data::install::guess() {
                                    self.folder_edit = found.display().to_string();
                                    settings.game_dir = Some(found);
                                }
                                actions.push(Action::ReloadData);
                            }
                            if ui.button("Folder Settings").clicked() {
                                self.options_tab = 3;
                                self.page = Page::Options;
                            }
                        });
                    });
            }
        }
    }

    fn extras_page(&mut self, ui: &mut egui::Ui, data: &Result<GameData, String>, assets: &Arc<Assets>) {
        let panel_w = ui.max_rect().width().min(760.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Extras & Modding").font(display(38.0)).color(MIST));
        ui.label(
            egui::RichText::new("Explore any level freely, customize textures, or swap UI and in-game fonts.")
                .font(body(14.5))
                .color(LILAC),
        );
        ui.add_space(16.0);

        let ready = data.is_ok();
        let cards: [(&str, &str, &str, bool, Page); 3] = [
            (
                "Level Explorer",
                "Browse all 61 stages, inspect their scene graphs, or jump into 3D free camera and sandbox play without touching campaign saves.",
                "Open Explorer",
                ready,
                Page::Levels,
            ),
            (
                "Texture Studio",
                "Inspect original and reworked textures side by side, export PNG templates, and preview custom texture packs live.",
                "Open Studio",
                ready,
                Page::Textures,
            ),
            (
                "Custom Fonts",
                "Preview every text role and drop TrueType or OpenType files into your rework folder to customize typography.",
                "View Fonts",
                true,
                Page::Fonts,
            ),
        ];

        for (title, desc, btn, enabled, dest) in cards {
            egui::Frame::NONE
                .fill(DUSK.gamma_multiply(0.9))
                .stroke(egui::Stroke::new(1.0, DUSK_HI))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 40.0).max(260.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width((panel_w - 200.0).max(180.0));
                            ui.label(egui::RichText::new(title).font(semibold(19.0)).color(MIST));
                            ui.add_space(3.0);
                            ui.label(egui::RichText::new(desc).font(body(13.5)).color(LILAC));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let resp = ui.add_enabled(
                                enabled,
                                egui::Button::new(
                                    egui::RichText::new(btn)
                                        .font(semibold(14.5))
                                        .color(if enabled { NIGHT } else { LILAC }),
                                )
                                .fill(if enabled { ACCENT } else { NIGHT_DEEP })
                                .min_size(egui::vec2(126.0, 34.0)),
                            );
                            if resp.clicked() {
                                if let Ok(d) = data {
                                    match dest {
                                        Page::Textures => {
                                            self.textures.get_or_insert_with(|| textures::TextureViewer::new(d, assets.clone()));
                                        }
                                        Page::Levels => {
                                            self.levels.get_or_insert_with(|| levels::LevelBrowser::new(d));
                                        }
                                        _ => {}
                                    }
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
                egui::RichText::new("Locate your Rayman 3 installation in Options → Data & Updates to unlock Level Explorer and Texture Studio.")
                    .font(body(13.5))
                    .color(BERRY),
            );
        }
    }

    fn fonts_page(&mut self, ui: &mut egui::Ui, assets: &Assets) {
        let dir = assets.rework.fonts_dir();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Custom Fonts").font(display(36.0)).color(MIST));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Back to Extras").clicked() {
                    self.page = Page::Extras;
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Drop a TrueType (.ttf) or OpenType (.otf) file named after any role into the fonts folder to replace it live.",
            )
            .font(body(14.0))
            .color(LILAC),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Open Fonts Folder").clicked() {
                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| textures::open_path(&dir)) {
                    log::warn!("could not open {}: {e}", dir.display());
                }
            }
            ui.add(egui::Label::new(egui::RichText::new(textures::pretty_path(&dir)).color(LILAC).font(body(13.5))).truncate());
        });
        for e in &assets.fonts.errors {
            ui.colored_label(BERRY, format!("Could not load font (using built-in): {e}"));
        }
        ui.add_space(10.0);
        egui::ScrollArea::vertical().id_salt("fonts").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            for role in Role::ALL {
                let font = assets.fonts.get(role);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(role.label()).font(semibold(17.0)));
                    let (source, color) = match &font.source {
                        Source::BuiltIn(name) => {
                            (format!("{name} (built-in) · fonts/{}.ttf or .otf", role.key()), LILAC)
                        }
                        Source::File(path) => (format!("fonts/{}", path.file_name().unwrap_or_default().to_string_lossy()), ACCENT),
                    };
                    ui.add(egui::Label::new(egui::RichText::new(source).color(color).font(body(13.5))).truncate());
                });
                ui.label(egui::RichText::new(role.about()).color(LILAC).font(body(13.5)));
                ui.add(egui::Label::new(egui::RichText::new(role.sample()).font(role_font(role, 24.0))).truncate());
                ui.add_space(12.0);
            }
        });
    }

    fn options(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        dlss_available: bool,
        pad_kind: ControllerKind,
        controller_name: Option<&str>,
    ) -> Option<Action> {
        let mut action = None;
        let panel_w = ui.max_rect().width().min(820.0);
        ui.set_max_width(panel_w);
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            for (i, name) in ["Display", "Audio", "Controls", "Data & Updates"].iter().enumerate() {
                let sel = self.options_tab == i;
                let text = egui::RichText::new(*name).font(display(28.0)).color(if sel { MIST } else { LILAC });
                let resp = ui.add(egui::Button::new(text).frame(false));
                if sel {
                    let r = resp.rect;
                    ui.painter().rect_filled(
                        Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.max.y), Pos2::new(r.max.x - 2.0, r.max.y + 3.0)),
                        2.0,
                        ACCENT,
                    );
                }
                if resp.clicked() {
                    self.options_tab = i;
                }
                ui.add_space(14.0);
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
                        setting(ui, row_w, "Language", &lang_note, |ui| {
                            segmented(
                                ui,
                                &mut settings.language,
                                &[
                                    ("EN", crate::settings::Language::English),
                                    ("FR", crate::settings::Language::French),
                                    ("ES", crate::settings::Language::Spanish),
                                    ("IT", crate::settings::Language::Italian),
                                    ("DE", crate::settings::Language::German),
                                ],
                            );
                        });
                        setting(ui, row_w, "Fullscreen", "Borderless fullscreen at your desktop resolution.", |ui| {
                            toggle(ui, &mut settings.display.fullscreen);
                        });
                        setting(ui, row_w, "Vertical sync", "Match frame rate to your display to prevent tearing.", |ui| {
                            toggle(ui, &mut settings.display.vsync);
                        });
                        ui.add_enabled_ui(!settings.display.vsync, |ui| {
                            setting(
                                ui,
                                row_w,
                                "FPS limit",
                                "Frame-rate cap when VSync is off (Main Menu caps at 120).",
                                |ui| {
                                    segmented(
                                        ui,
                                        &mut settings.display.fps_cap,
                                        &[
                                            ("Off", FpsCap::Off),
                                            ("60", FpsCap::Fps60),
                                            ("120", FpsCap::Fps120),
                                            ("144", FpsCap::Fps144),
                                            ("240", FpsCap::Fps240),
                                        ],
                                    );
                                },
                            );
                        });
                        setting(ui, row_w, "Field of view", "Gameplay vertical camera FOV (default 65°).", |ui| {
                            ui.add(egui::Slider::new(&mut settings.display.fov_deg, 50.0..=105.0).show_value(false));
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(format!("{:>3}°", settings.display.fov_deg.round() as i32))
                                    .font(semibold(13.5))
                                    .color(LILAC),
                            );
                        });
                        setting(ui, row_w, "Framerate counter", "Show FPS and frame time in the top-right (F3).", |ui| {
                            toggle(ui, &mut settings.display.show_fps);
                        });
                        let dlss_note = if dlss_available {
                            "AI upscaling and DLAA anti-aliasing. Off uses 4× MSAA."
                        } else {
                            "Not supported on this GPU — using native 4× MSAA."
                        };
                        ui.add_enabled_ui(dlss_available && !settings.display.classic_graphics, |ui| {
                            setting(ui, row_w, "NVIDIA DLSS", dlss_note, |ui| {
                                segmented(
                                    ui,
                                    &mut settings.display.dlss,
                                    &[
                                        ("Off", DlssMode::Off),
                                        ("DLAA", DlssMode::Dlaa),
                                        ("Quality", DlssMode::Quality),
                                        ("Bal", DlssMode::Balanced),
                                        ("Perf", DlssMode::Performance),
                                        ("Ultra", DlssMode::UltraPerformance),
                                    ],
                                );
                            });
                        });
                        let dlss_using = dlss_available && !settings.display.classic_graphics && settings.display.dlss.is_enabled();
                        ui.add_enabled_ui(!dlss_using, |ui| {
                            slider_setting(
                                ui,
                                row_w,
                                "Render scale",
                                "Internal 3D resolution when DLSS is off (lower boosts FPS).",
                                &mut settings.display.render_scale,
                                0.50..=1.00,
                            );
                        });
                        setting(ui, row_w, "Interface scale", "Overall size of menus and text.", |ui| {
                            let mut size = MENU_SIZES
                                .iter()
                                .map(|(_, v)| *v)
                                .min_by(|a, b| (a - settings.display.ui_scale).abs().total_cmp(&(b - settings.display.ui_scale).abs()))
                                .unwrap_or(1.0);
                            if segmented(ui, &mut size, &MENU_SIZES).changed() {
                                settings.display.ui_scale = size;
                            }
                        });
                        setting(
                            ui,
                            row_w,
                            "Classic 2003 graphics",
                            "Authentic 2003 rendering. Toggle anytime in-game with F1.",
                            |ui| {
                                toggle(ui, &mut settings.display.classic_graphics);
                            },
                        );
                        ui.add_enabled_ui(!settings.display.classic_graphics, |ui| {
                            setting(
                                ui,
                                row_w,
                                "Graphics quality",
                                "Scales AO, reflections, god rays, foliage density, and shadows.",
                                |ui| {
                                    let mut q = settings.display.quality;
                                    if segmented(
                                        ui,
                                        &mut q,
                                        &[
                                            ("Low", GraphicsQuality::Low),
                                            ("Med", GraphicsQuality::Medium),
                                            ("High", GraphicsQuality::High),
                                            ("Ultra", GraphicsQuality::Ultra),
                                        ],
                                    )
                                    .changed()
                                    {
                                        q.apply_to(&mut settings.display);
                                    }
                                },
                            );
                            setting(
                                ui,
                                row_w,
                                "Remastered materials",
                                "Refractive water, wind-swept foliage, cloth, parallax depth, and PBR surfaces.",
                                |ui| {
                                    toggle(ui, &mut settings.display.modern_materials);
                                },
                            );
                            setting(ui, row_w, "Character shadows", "Soft real-time shadows cast by characters.", |ui| {
                                toggle(ui, &mut settings.display.character_shadows);
                            });
                            setting(
                                ui,
                                row_w,
                                "Dynamic level lighting",
                                "Real-time per-pixel lighting from torches, lamps, and glows.",
                                |ui| {
                                    toggle(ui, &mut settings.display.dynamic_lights);
                                },
                            );
                            if settings.display.dynamic_lights {
                                setting(ui, row_w, "Light shadows", "How many nearby lights cast real-time shadows.", |ui| {
                                    segmented(
                                        ui,
                                        &mut settings.display.light_shadows,
                                        &[("Off", LightShadows::Off), ("Few", LightShadows::Few), ("Many", LightShadows::Many)],
                                    );
                                });
                            }
                            setting(ui, row_w, "Water ripples", "Gentle ambient ripples across modern water surfaces.", |ui| {
                                toggle(ui, &mut settings.display.ambient_ripples);
                            });
                        });
                    });
            }
            1 => {
                egui::ScrollArea::vertical()
                    .id_salt("options_audio_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let row_w = (panel_w - 16.0).max(320.0);
                        ui.set_width(row_w);
                        setting(ui, row_w, "Mute all", "Silence music, voices, and sound effects.", |ui| {
                            toggle(ui, &mut settings.audio.muted);
                        });
                        slider_setting(ui, row_w, "Master volume", "Overall loudness.", &mut settings.audio.master, 0.0..=1.0);
                        slider_setting(ui, row_w, "Music & ambiance", "Background music and level atmosphere.", &mut settings.audio.music, 0.0..=1.0);
                        slider_setting(ui, row_w, "Sound effects", "Footsteps, punches, jumps, and impacts.", &mut settings.audio.sfx, 0.0..=1.0);
                        slider_setting(ui, row_w, "Voices", "Character dialogue and Murfy's tips.", &mut settings.audio.voice, 0.0..=1.0);
                    });
            }
            2 => {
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
                            status_pill(ui, layout_label, EMERALD);
                        } else {
                            status_pill(ui, "No controller detected — plug in USB or Bluetooth anytime", LILAC);
                        }
                        ui.add_space(10.0);

                        slider_setting(
                            ui,
                            row_w,
                            "Mouse sensitivity",
                            "Orbit camera, Look Mode, and Shock Rocket mouse speed.",
                            &mut settings.mouse.sensitivity,
                            0.2..=3.0,
                        );
                        setting(ui, row_w, "Invert mouse Y", "Invert vertical mouse look and Shock Rocket pitch.", |ui| {
                            toggle(ui, &mut settings.mouse.invert_y);
                        });
                        setting(ui, row_w, "Invert mouse X", "Invert horizontal mouse camera orbit.", |ui| {
                            toggle(ui, &mut settings.mouse.invert_x);
                        });
                        slider_setting(
                            ui,
                            row_w,
                            "Controller look speed",
                            "Right Stick orbit, Look Mode, and Shock Rocket steering.",
                            &mut settings.controller.camera_sensitivity,
                            0.4..=2.2,
                        );
                        setting(ui, row_w, "Invert controller Y", "Invert vertical Right Stick pitch.", |ui| {
                            toggle(ui, &mut settings.controller.invert_y);
                        });
                        slider_setting(
                            ui,
                            row_w,
                            "Stick deadzone",
                            "Radial deadzone for Left and Right Sticks.",
                            &mut settings.controller.deadzone,
                            0.05..=0.35,
                        );
                        setting(
                            ui,
                            row_w,
                            "Controller rumble",
                            "Dual-motor haptics for punches, hits, landings, and boosts.",
                            |ui| {
                                toggle(ui, &mut settings.controller.rumble);
                            },
                        );
                        if settings.controller.rumble {
                            slider_setting(
                                ui,
                                row_w,
                                "Rumble strength",
                                "Overall controller vibration intensity.",
                                &mut settings.controller.rumble_strength,
                                0.0..=1.0,
                            );
                        }

                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new("Keyboard Bindings").font(semibold(17.5)).color(MIST));
                            ui.add_space(10.0);
                            if ui.button("WASD").clicked() {
                                settings.keybinds = KeyBindings::wasd();
                                self.rebinding_action = None;
                            }
                            if ui.button("ZQSD (AZERTY)").clicked() {
                                settings.keybinds = KeyBindings::azerty();
                                self.rebinding_action = None;
                            }
                            if ui.button("Reset Defaults").clicked() {
                                settings.keybinds = KeyBindings::default();
                                self.rebinding_action = None;
                            }
                        });
                        ui.label(
                            egui::RichText::new("Click any binding to reassign it (Arrow keys also work for movement).")
                                .font(body(13.0))
                                .color(LILAC),
                        );
                        ui.add_space(6.0);

                        for act in BindAction::ALL {
                            let listening = self.rebinding_action == Some(act);
                            let key_text = if listening {
                                "Press a key… (Esc cancel)".to_owned()
                            } else {
                                format!("{}{}", act.get(&settings.keybinds).label(), act.mouse_note())
                            };
                            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, 36.0));
                            ui.painter().line_segment(
                                [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                                egui::Stroke::new(1.0, DUSK.gamma_multiply(0.75)),
                            );
                            let split = row.min.x + row.width() * 0.52;
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(row.min, Pos2::new(split - 8.0, row.max.y)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    ui.label(egui::RichText::new(act.label()).font(body(14.0)).color(MIST));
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
                                            .color(if listening { NIGHT } else { ACCENT }),
                                    )
                                    .fill(if listening { ACCENT } else { NIGHT_DEEP })
                                    .stroke(egui::Stroke::new(1.0, if listening { ACCENT } else { DUSK }))
                                    .corner_radius(6.0)
                                    .min_size(egui::vec2(160.0, 26.0));
                                    if ui.add(btn).clicked() {
                                        self.rebinding_action = if listening { None } else { Some(act) };
                                    }
                                },
                            );
                            ui.advance_cursor_after_rect(row);
                        }

                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Controller & System Shortcuts").font(semibold(15.5)).color(MIST));
                        ui.add_space(4.0);
                        let ps = detected_kind == ControllerKind::PlayStation;
                        let binds: [(&str, &str, &str); 9] = if ps {
                            [
                                ("Camera & Distance", "R-Stick · R3 recenter · D-Pad ↑↓", "Mouse · Scroll zoom"),
                                ("Jump / Shoot / Grimace", "Cross / Square / Circle", "Custom keys"),
                                ("Strafe / Crouch / Look", "R1·R2 / L1·L2 / Triangle", "Custom keys"),
                                ("Rocket Boost", "Hold Square in flight", "Hold Left Click"),
                                ("Free Camera", "D-Pad ←", "P"),
                                ("Classic / Remastered", "D-Pad →", "F1"),
                                ("Skip Cutscene", "Cross", "Enter / Tab"),
                                ("Photo Mode", "Create / Select", "F2"),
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
                                ("Skip Cutscene", "A / Cross", "Enter / Tab"),
                                ("Photo Mode", "View / Select", "F2"),
                                ("Pause Menu", "Menu / Start", "Esc"),
                            ]
                        };
                        for (label, pad_bind, kb_bind) in binds {
                            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, 32.0));
                            ui.painter().line_segment(
                                [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                                egui::Stroke::new(1.0, DUSK.gamma_multiply(0.65)),
                            );
                            let c1 = row.min.x + row.width() * 0.36;
                            let c2 = row.min.x + row.width() * 0.70;
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(row.min, Pos2::new(c1 - 8.0, row.max.y)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    ui.label(egui::RichText::new(label).font(body(13.5)).color(MIST));
                                },
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(Rect::from_min_max(Pos2::new(c1, row.min.y), Pos2::new(c2 - 8.0, row.max.y)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    if pad_bind == "—" {
                                        ui.label(egui::RichText::new("—").font(body(13.0)).color(LILAC.gamma_multiply(0.5)));
                                    } else {
                                        egui::Frame::NONE
                                            .fill(DUSK)
                                            .corner_radius(6.0)
                                            .inner_margin(egui::Margin::symmetric(8, 2))
                                            .show(ui, |ui| {
                                                ui.label(egui::RichText::new(pad_bind).font(semibold(12.5)).color(ACCENT));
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
                                        .fill(NIGHT_DEEP)
                                        .stroke(egui::Stroke::new(1.0, DUSK))
                                        .corner_radius(6.0)
                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                        .show(ui, |ui| {
                                            ui.label(egui::RichText::new(kb_bind).font(semibold(12.5)).color(LILAC));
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
                                EMERALD,
                            ),
                            Err(_) => status_pill(ui, "Rayman 3 installation required", BERRY),
                        }
                        ui.add_space(12.0);

                        ui.label(egui::RichText::new("Rayman 3 Installation Folder").font(semibold(17.5)).color(MIST));
                        ui.label(
                            egui::RichText::new(
                                "Point to your pre-installed Rayman 3 folder (or its Gamedatabin subfolder). \
                                 Original game files are read-only and never modified.",
                            )
                            .font(body(13.5))
                            .color(LILAC),
                        );
                        ui.add_space(8.0);
                        ui.add(egui::TextEdit::singleline(&mut self.folder_edit).desired_width(row_w - 8.0));
                        ui.add_space(8.0);
                        let picking = self.browse_rx.is_some();
                        ui.horizontal_wrapped(|ui| {
                            if primary_button(ui, "Apply Folder").clicked() {
                                let p = PathBuf::from(self.folder_edit.trim());
                                settings.game_dir = (!self.folder_edit.trim().is_empty()).then_some(p);
                                action = Some(Action::ReloadData);
                            }
                            if ui
                                .add_enabled(!picking, egui::Button::new(if picking { "Waiting…" } else { "Browse…" }))
                                .clicked()
                            {
                                let initial = (!self.folder_edit.trim().is_empty()).then(|| PathBuf::from(self.folder_edit.trim()));
                                self.start_folder_browse(BrowseTarget::GameFolder, "Select your Rayman 3 installation folder", initial);
                            }
                            if ui.button("Auto-Detect").clicked() {
                                if let Some(found) = r3_data::install::guess() {
                                    self.folder_edit = found.display().to_string();
                                    settings.game_dir = Some(found);
                                }
                                action = Some(Action::ReloadData);
                            }
                        });
                        if let Err(e) = data {
                            ui.add_space(6.0);
                            ui.colored_label(BERRY, e);
                        }
                        if let Some(note) = &self.browse_note {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(note).font(body(13.0)).color(ACCENT));
                        }

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(egui::RichText::new("Mods & Rework Folder").font(semibold(17.5)).color(MIST));
                        ui.label(
                            egui::RichText::new(
                                "Optional folder for custom HD textures, meshes, materials, and fonts. \
                                 Automatically uses a rework/ folder next to the game if present.",
                            )
                            .font(body(13.5))
                            .color(LILAC),
                        );
                        ui.add_space(8.0);
                        ui.add(egui::TextEdit::singleline(&mut self.rework_edit).desired_width(row_w - 8.0));
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            let edit = self.rework_edit.trim();
                            if ui.button("Apply Folder").clicked() && !edit.is_empty() {
                                let p = PathBuf::from(edit);
                                settings.rework_dir = (p != crate::rework::Rework::default_root()).then_some(p);
                                action = Some(Action::ReloadData);
                            }
                            if ui
                                .add_enabled(!picking, egui::Button::new("Browse…"))
                                .clicked()
                            {
                                let initial = (!self.rework_edit.trim().is_empty()).then(|| PathBuf::from(self.rework_edit.trim()));
                                self.start_folder_browse(BrowseTarget::ReworkFolder, "Select Mods & Rework folder", initial);
                            }
                            if ui.button("Open Folder").clicked() {
                                let root = settings.rework().root().to_path_buf();
                                if let Err(e) = std::fs::create_dir_all(&root).and_then(|_| textures::open_path(&root)) {
                                    log::warn!("could not open {}: {e}", root.display());
                                }
                            }
                            if settings.rework_dir.is_some() && ui.button("Reset Default").clicked() {
                                settings.rework_dir = None;
                                self.rework_edit = settings.rework().root().display().to_string();
                                action = Some(Action::ReloadData);
                            }
                        });

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(egui::RichText::new("Video Cutscenes (Bink .bik)").font(semibold(17.5)).color(MIST));
                        ui.label(
                            egui::RichText::new(
                                "Doctor Otto, Roméo, and story FMVs decode using FFmpeg (detected automatically or stored locally).",
                            )
                            .font(body(13.5))
                            .color(LILAC),
                        );
                        ui.add_space(6.0);
                        let ff_ok = *self.ffmpeg_available.get_or_insert_with(video::is_ffmpeg_available);
                        match &self.ffmpeg_installer.state {
                            FfmpegInstallState::Working(msg) => {
                                status_pill(ui, msg, ACCENT);
                            }
                            FfmpegInstallState::Failed(err) => {
                                status_pill(ui, err, BERRY);
                            }
                            _ if ff_ok => {
                                status_pill(ui, "FFmpeg ready — Bink (.bik) cutscenes enabled", EMERALD);
                            }
                            _ => {
                                status_pill(ui, "FFmpeg not found — story FMVs will skip", ACCENT);
                            }
                        }
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            if !ff_ok && FfmpegInstaller::can_auto_install() {
                                let busy = self.ffmpeg_installer.is_busy();
                                if ui
                                    .add_enabled(
                                        !busy,
                                        egui::Button::new(
                                            egui::RichText::new(if busy { "Installing…" } else { "Install FFmpeg Automatically" })
                                                .color(NIGHT)
                                                .font(semibold(14.5)),
                                        )
                                        .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    self.ffmpeg_installer.start();
                                }
                            }
                            if ui.button("Re-check FFmpeg").clicked() {
                                self.ffmpeg_available = Some(video::is_ffmpeg_available());
                            }
                            if !ff_ok && ui.button("FFmpeg Download Page").clicked() {
                                open_external_url("https://ffmpeg.org/download.html");
                            }
                        });

                        ui.add_space(24.0);
                        ui.separator();
                        ui.add_space(16.0);

                        ui.label(
                            egui::RichText::new(format!("Updates · Remaster Havoc v{}", updater::CURRENT_VERSION))
                                .font(semibold(17.5))
                                .color(MIST),
                        );
                        ui.add_space(6.0);
                        let mut opt_check = false;
                        let mut opt_install: Option<updater::UpdateInfo> = None;
                        let mut opt_restart: Option<PathBuf> = None;
                        let mut opt_open_url: Option<String> = None;
                        match &self.updater.state {
                            UpdateState::Checking { .. } => {
                                status_pill(ui, "Checking GitHub for updates…", ACCENT);
                            }
                            UpdateState::Available(info) => {
                                status_pill(ui, &format!("Update available: {}", info.tag_name), ACCENT);
                            }
                            UpdateState::Downloading { downloaded, total, .. } => {
                                let pct = if *total > 0 { ((*downloaded as f64 / *total as f64) * 100.0).min(100.0) as u32 } else { 0 };
                                status_pill(ui, &format!("Downloading update… {pct}%"), ACCENT);
                            }
                            UpdateState::Installing { .. } => {
                                status_pill(ui, "Installing update…", ACCENT);
                            }
                            UpdateState::ReadyToRestart { version, .. } => {
                                status_pill(ui, &format!("v{version} installed — restart required"), EMERALD);
                            }
                            UpdateState::UpToDate { latest, .. } => {
                                let label = match latest {
                                    Some(tag) => format!("Up to date (latest on GitHub: {tag})"),
                                    None => "Up to date".to_owned(),
                                };
                                status_pill(ui, &label, EMERALD);
                            }
                            UpdateState::Failed { message, .. } => {
                                status_pill(ui, message, BERRY);
                            }
                            UpdateState::Idle => {
                                status_pill(ui, "Not checked yet", LILAC);
                            }
                        }
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let busy = self.updater.is_busy();
                            if ui
                                .add_enabled(!busy, egui::Button::new(if busy { "Working…" } else { "Check for Updates" }))
                                .clicked()
                            {
                                opt_check = true;
                            }
                            if let UpdateState::Available(info) = &self.updater.state {
                                if info.asset.is_some() && primary_button(ui, &format!("Update to {}", info.tag_name)).clicked() {
                                    opt_install = Some(info.clone());
                                }
                            }
                            if let UpdateState::ReadyToRestart { exe_path, .. } = &self.updater.state {
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new("Restart Now").color(NIGHT).font(semibold(15.0)))
                                            .fill(EMERALD),
                                    )
                                    .clicked()
                                {
                                    opt_restart = Some(exe_path.clone());
                                }
                            }
                            if ui.button("GitHub Releases").clicked() {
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
                        setting(
                            ui,
                            row_w,
                            "Check for updates on startup",
                            "Check GitHub in the background when opening the main menu.",
                            |ui| {
                                toggle(ui, &mut settings.updates.check_on_startup);
                            },
                        );
                        setting(
                            ui,
                            row_w,
                            "Auto-update automatically",
                            "Download and install new releases automatically when found.",
                            |ui| {
                                toggle(ui, &mut settings.updates.auto_update);
                            },
                        );
                    });
            }
        }
        if *settings != before && action.is_none() {
            action = Some(Action::SettingsChanged);
        }
        action
    }

    fn play_page(&mut self, ui: &mut egui::Ui, data: &Result<GameData, String>, saves: &SaveBank, actions: &mut Vec<Action>) {
        let panel_w = ui.max_rect().width().min(820.0);
        ui.set_max_width(panel_w);
        ui.add_space(2.0);
        ui.label(egui::RichText::new("Campaign").font(display(36.0)).color(MIST));
        ui.add_space(8.0);
        let Ok(game_data) = data else {
            if let Err(e) = data {
                status_pill(ui, "Rayman 3 Installation Required", BERRY);
                ui.add_space(10.0);
                ui.colored_label(BERRY, e);
                ui.add_space(10.0);
                if primary_button(ui, "Set Rayman 3 Folder").clicked() {
                    self.options_tab = 3;
                    self.page = Page::Options;
                }
            }
            return;
        };

        // 3 Campaign Save Slot Cards side-by-side
        let gap = 10.0;
        let card_w = ((panel_w - gap * (SLOT_COUNT as f32 - 1.0)) / SLOT_COUNT as f32).floor().max(160.0);
        let card_h = 114.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for idx in 0..SLOT_COUNT {
                let selected = saves.active_slot == idx;
                let slot_state = saves.slot(idx);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::click());
                if resp.clicked() && !selected {
                    self.confirm_delete_slot = None;
                    self.confirm_overwrite_slot = None;
                    self.expanded_world = None;
                    actions.push(Action::SelectSlot(idx));
                }
                let fill = if selected {
                    DUSK_HI
                } else if resp.hovered() {
                    DUSK_HI.gamma_multiply(0.85)
                } else {
                    DUSK
                };
                let stroke = if selected {
                    egui::Stroke::new(2.0, ACCENT)
                } else {
                    egui::Stroke::new(1.0, DUSK_HI)
                };
                let p = ui.painter();
                p.rect_filled(rect, 10.0, fill);
                p.rect_stroke(rect, 10.0, stroke, egui::StrokeKind::Inside);

                let inner = rect.shrink2(egui::vec2(12.0, 8.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_width(inner.width());
                        ui.spacing_mut().item_spacing.y = 2.5;
                        ui.allocate_ui_with_layout(
                            egui::vec2(inner.width(), 19.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(format!("Slot {}", idx + 1))
                                        .font(semibold(14.5))
                                        .color(if selected { MIST } else { LILAC }),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if let Some(s) = slot_state {
                                        if s.end_of_game {
                                            ui.label(egui::RichText::new("★ 100%").font(semibold(13.0)).color(EMERALD));
                                        } else {
                                            let pct = (s.completion_fraction() * 100.0).round() as u32;
                                            ui.label(egui::RichText::new(format!("{pct}%")).font(semibold(13.0)).color(ACCENT));
                                        }
                                    } else {
                                        ui.label(egui::RichText::new("Empty").font(body(12.0)).color(LILAC.gamma_multiply(0.75)));
                                    }
                                });
                            },
                        );
                        if let Some(s) = slot_state {
                            let cont = s.continue_level();
                            let (world_name, stage_title) = r3_sim::campaign::find_stage(&cont)
                                .map(|(_, w, st)| (w.name, st.title))
                                .unwrap_or(("Rayman 3", cont.as_str()));
                            ui.add(egui::Label::new(egui::RichText::new(world_name).font(semibold(13.5)).color(MIST)).truncate());
                            ui.add(egui::Label::new(egui::RichText::new(stage_title).font(body(12.0)).color(LILAC)).truncate());
                            ui.add_space(4.0);
                            let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(inner.width(), 5.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_rect, 2.5, NIGHT_DEEP);
                            let frac = s.completion_fraction().max(0.03);
                            let fill_rect = egui::Rect::from_min_size(
                                bar_rect.min,
                                egui::vec2(bar_rect.width() * frac, bar_rect.height()),
                            );
                            ui.painter().rect_filled(fill_rect, 2.5, if s.end_of_game { EMERALD } else { ACCENT });
                            ui.add_space(3.0);
                            let time = save::format_play_time(s.play_time_secs);
                            let footer = format!(
                                "Score {} · Cages {} · {time}",
                                group_digits(s.total_score().max(0) as usize),
                                s.total_cages()
                            );
                            ui.add(egui::Label::new(egui::RichText::new(footer).font(body(11.5)).color(LILAC)).truncate());
                        } else {
                            ui.add_space(14.0);
                            ui.label(egui::RichText::new("No saved progress").font(body(13.0)).color(LILAC));
                            ui.label(egui::RichText::new("Select to start here").font(body(11.5)).color(LILAC.gamma_multiply(0.7)));
                        }
                    },
                );
                ui.advance_cursor_after_rect(rect);
            }
        });

        ui.add_space(10.0);
        let slot = saves.active_slot;
        let active_save = saves.slot(slot);

        // Primary action bar for the active save slot
        ui.horizontal_wrapped(|ui| {
            if let Some(s) = active_save {
                let cont = s.continue_level();
                let cont_title = r3_sim::campaign::find_stage(&cont)
                    .map(|(_, _, st)| st.title)
                    .unwrap_or(cont.as_str());
                if primary_button(ui, &format!("Continue · {cont_title}")).clicked() {
                    self.confirm_delete_slot = None;
                    self.confirm_overwrite_slot = None;
                    actions.push(Action::ContinueCampaign { slot });
                }

                if let Some(qs) = saves.quicksave.as_ref() {
                    let qs_accent = egui::Color32::from_rgb(132, 228, 255);
                    let qs_btn = format!("Load Last Quicksave · {} ({})", qs.stage_title(), qs.time_label());
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(qs_btn).font(semibold(14.5)).color(qs_accent))
                                .fill(NIGHT_DEEP)
                                .stroke(egui::Stroke::new(1.4, qs_accent.gamma_multiply(0.75)))
                                .corner_radius(8.0)
                                .min_size(egui::vec2(0.0, 38.0)),
                        )
                        .on_hover_text(format!("Exact spot in {} · Saved {}", qs.world_and_stage(), qs.time_label()))
                        .clicked()
                    {
                        self.confirm_delete_slot = None;
                        self.confirm_overwrite_slot = None;
                        actions.push(Action::LoadQuicksave);
                    }
                }

                if self.confirm_overwrite_slot == Some(slot) {
                    ui.label(egui::RichText::new(format!("Reset Slot {}?", slot + 1)).color(ACCENT).font(semibold(14.0)));
                    if ui
                        .add(egui::Button::new(egui::RichText::new("Confirm Reset").color(NIGHT).font(semibold(14.0))).fill(BERRY))
                        .clicked()
                    {
                        self.confirm_overwrite_slot = None;
                        actions.push(Action::NewCampaign { slot });
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_overwrite_slot = None;
                    }
                } else if ui.button("New Campaign").clicked() {
                    self.confirm_delete_slot = None;
                    self.confirm_overwrite_slot = Some(slot);
                }

                if self.confirm_delete_slot == Some(slot) {
                    ui.label(egui::RichText::new(format!("Delete Slot {}?", slot + 1)).color(BERRY).font(semibold(14.0)));
                    if ui
                        .add(egui::Button::new(egui::RichText::new("Confirm Delete").color(NIGHT).font(semibold(14.0))).fill(BERRY))
                        .clicked()
                    {
                        self.confirm_delete_slot = None;
                        actions.push(Action::DeleteSlot(slot));
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_delete_slot = None;
                    }
                } else if ui.add(egui::Button::new(egui::RichText::new("Delete Slot").color(BERRY))).clicked() {
                    self.confirm_overwrite_slot = None;
                    self.confirm_delete_slot = Some(slot);
                }
            } else {
                if primary_button(ui, &format!("Start New Campaign (Slot {})", slot + 1)).clicked() {
                    actions.push(Action::NewCampaign { slot });
                }
                ui.label(
                    egui::RichText::new("Begins at The Fairy Council. Auto-saves at every stage.")
                        .color(LILAC)
                        .font(body(13.0)),
                );
            }
        });

        ui.add_space(12.0);
        let total_stages = r3_sim::campaign::playable_stage_count();
        let done_stages = active_save.map_or(0, |s| {
            if s.end_of_game {
                total_stages
            } else {
                r3_sim::campaign::all_stages()
                    .filter(|st| st.playable && s.completed_levels.contains(st.id))
                    .count()
            }
        });
        let total_cages = active_save.map_or(0, |s| s.total_cages());
        ui.allocate_ui_with_layout(
            egui::vec2(panel_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new("Chapters · 9 Worlds").font(semibold(17.5)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{done_stages}/{total_stages} stages · {total_cages}/{} cages",
                            r3_sim::campaign::TOTAL_CAMPAIGN_CAGES
                        ))
                        .font(body(13.0))
                        .color(LILAC),
                    );
                });
            },
        );
        ui.add_space(4.0);

        let list_h = (ui.available_height() - 24.0).max(160.0);
        let row_w = (panel_w - 14.0).max(300.0);
        egui::ScrollArea::vertical()
            .id_salt("campaign_worlds")
            .max_height(list_h)
            .max_width(panel_w)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(row_w);
                ui.spacing_mut().item_spacing.y = 6.0;

                for world in r3_sim::campaign::CAMPAIGN_WORLDS {
                    let unlocked = active_save.map_or(world.env == 1, |s| s.is_world_unlocked(world.env));
                    let (done, total) = active_save.map_or((0, world.playable_count()), |s| s.world_progress(world.env));
                    let completed = active_save.is_some() && total > 0 && done >= total;
                    let is_revisit = active_save.is_some_and(|s| s.end_of_game || world.env < s.furthest_env());
                    let is_expanded = unlocked && self.expanded_world == Some(world.env);
                    let w_score = active_save.map_or(0, |s| s.world_score(world.env));
                    let w_cages = active_save.map_or(0, |s| s.world_cages(world.env));

                    let bg = if unlocked { DUSK } else { NIGHT_DEEP.gamma_multiply(0.85) };
                    egui::Frame::NONE
                        .fill(bg)
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            let inner_w = (row_w - 24.0).max(200.0);
                            ui.set_width(inner_w);
                            ui.allocate_ui_with_layout(
                                egui::vec2(inner_w, 28.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    let (chev_rect, chev_resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                                    let c = chev_rect.center();
                                    let chev_col = if unlocked { LILAC } else { LILAC.gamma_multiply(0.4) };
                                    if unlocked {
                                        let pts = if is_expanded {
                                            vec![
                                                Pos2::new(c.x - 4.0, c.y - 2.5),
                                                Pos2::new(c.x + 4.0, c.y - 2.5),
                                                Pos2::new(c.x, c.y + 3.5),
                                            ]
                                        } else {
                                            vec![
                                                Pos2::new(c.x - 2.5, c.y - 4.0),
                                                Pos2::new(c.x + 3.5, c.y),
                                                Pos2::new(c.x - 2.5, c.y + 4.0),
                                            ]
                                        };
                                        ui.painter().add(egui::Shape::convex_polygon(pts, chev_col, egui::Stroke::NONE));
                                    } else {
                                        ui.painter().circle_filled(c, 2.2, chev_col);
                                    }

                                    let title_text = format!("{}. {}", world.env, world.name);
                                    let title_color = if unlocked { MIST } else { LILAC.gamma_multiply(0.55) };
                                    let header_resp = ui.add(
                                        egui::Button::new(egui::RichText::new(title_text).font(semibold(14.5)).color(title_color))
                                            .frame(false),
                                    );
                                    if unlocked && (header_resp.clicked() || chev_resp.clicked()) {
                                        self.expanded_world = if is_expanded { None } else { Some(world.env) };
                                    }

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if unlocked {
                                            let has_first = game_data
                                                .levels
                                                .iter()
                                                .any(|l| l.eq_ignore_ascii_case(world.first_stage().id));
                                            if has_first {
                                                let btn_label = if active_save.is_none() {
                                                    "Start"
                                                } else if is_revisit {
                                                    "Replay"
                                                } else {
                                                    "Play"
                                                };
                                                let btn = egui::Button::new(
                                                    egui::RichText::new(btn_label)
                                                        .font(semibold(13.0))
                                                        .color(if is_revisit { MIST } else { NIGHT }),
                                                )
                                                .fill(if is_revisit { DUSK_HI } else { ACCENT })
                                                .min_size(egui::vec2(64.0, 25.0));
                                                if ui.add(btn).clicked() {
                                                    if active_save.is_none() {
                                                        actions.push(Action::NewCampaign { slot });
                                                    } else {
                                                        let level = if !is_revisit {
                                                            active_save
                                                                .and_then(|s| {
                                                                    let cont = s.continue_level();
                                                                    r3_sim::campaign::find_stage(&cont)
                                                                        .filter(|(_, w, _)| w.env == world.env)
                                                                        .map(|_| cont)
                                                                })
                                                                .unwrap_or_else(|| world.first_stage().id.to_owned())
                                                        } else {
                                                            world.first_stage().id.to_owned()
                                                        };
                                                        actions.push(Action::PlayCampaignStage { slot, level, revisit: is_revisit });
                                                    }
                                                }
                                            }
                                            let (badge, badge_col) = if completed {
                                                ("Complete".to_owned(), EMERALD)
                                            } else if active_save.is_some() {
                                                (format!("{done}/{total}"), ACCENT)
                                            } else {
                                                ("Ready".to_owned(), LILAC)
                                            };
                                            ui.label(egui::RichText::new(badge).font(semibold(12.5)).color(badge_col));
                                            if w_score > 0 || w_cages > 0 {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} pts · {} cages",
                                                        group_digits(w_score.max(0) as usize),
                                                        w_cages
                                                    ))
                                                    .font(body(12.0))
                                                    .color(LILAC),
                                                );
                                            }
                                        } else {
                                            ui.label(
                                                egui::RichText::new("Locked")
                                                    .font(body(12.5))
                                                    .color(LILAC.gamma_multiply(0.55)),
                                            );
                                        }
                                    });
                                },
                            );

                            if is_expanded {
                                ui.add_space(4.0);
                                let cont_level = active_save.map(r3_sim::SaveState::continue_level);
                                for stage in world.stages.iter().filter(|st| st.playable) {
                                    let st_unlocked = active_save.map_or(stage.id == "intro_10", |s| s.is_stage_unlocked(stage.id));
                                    let st_done = active_save.is_some_and(|s| s.end_of_game || s.completed_levels.contains(stage.id));
                                    let st_current = cont_level.as_deref() == Some(stage.id);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(inner_w, 25.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add_space(18.0);
                                            let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                            let dc = dot_rect.center();
                                            if st_done {
                                                ui.painter().circle_filled(dc, 4.0, EMERALD);
                                            } else if st_current {
                                                ui.painter().circle_filled(dc, 4.0, ACCENT);
                                            } else if st_unlocked {
                                                ui.painter().circle_stroke(dc, 3.5, egui::Stroke::new(1.4, LILAC));
                                            } else {
                                                ui.painter().circle_filled(dc, 2.0, LILAC.gamma_multiply(0.45));
                                            }
                                            ui.label(
                                                egui::RichText::new(stage.title)
                                                    .font(body(13.5))
                                                    .color(if st_unlocked { MIST } else { LILAC.gamma_multiply(0.5) }),
                                            );
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if st_unlocked
                                                    && game_data.levels.iter().any(|l| l.eq_ignore_ascii_case(stage.id))
                                                    && ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new(if is_revisit { "Replay" } else { "Play" })
                                                                    .font(body(12.0))
                                                                    .color(MIST),
                                                            )
                                                            .fill(DUSK_HI)
                                                            .min_size(egui::vec2(56.0, 22.0)),
                                                        )
                                                        .clicked()
                                                {
                                                    if active_save.is_none() {
                                                        actions.push(Action::NewCampaign { slot });
                                                    } else {
                                                        actions.push(Action::PlayCampaignStage {
                                                            slot,
                                                            level: stage.id.to_owned(),
                                                            revisit: is_revisit,
                                                        });
                                                    }
                                                }
                                            });
                                        },
                                    );
                                }
                            }
                        });
                }
            });

        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Looking to explore any stage freely without affecting saves? Open Extras → Level Explorer.")
                .font(body(12.5))
                .color(LILAC.gamma_multiply(0.8)),
        );
    }
}

const MENU_SIZES: [(&str, f32); 4] = [("Small", 0.85), ("Normal", 1.0), ("Large", 1.2), ("Larger", 1.4)];

/// One settings row: label and description on the left, control aligned on the right.
fn setting(ui: &mut egui::Ui, row_w: f32, label: &str, note: &str, control: impl FnOnce(&mut egui::Ui)) {
    let row = Rect::from_min_size(ui.cursor().min, Vec2::new(row_w, 60.0));
    let split = row.min.x + row.width() * 0.48;
    ui.painter().line_segment(
        [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, DUSK),
    );
    let text = Rect::from_min_max(row.min, Pos2::new(split - 14.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(label).font(semibold(16.0)).color(MIST));
        ui.label(egui::RichText::new(note).color(LILAC).font(body(13.0)));
    });
    let control_rect = Rect::from_min_max(Pos2::new(split, row.min.y), row.max);
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(control_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        control,
    );
    ui.advance_cursor_after_rect(row);
    ui.add_space(6.0);
}

fn slider_setting(
    ui: &mut egui::Ui,
    row_w: f32,
    label: &str,
    note: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) {
    setting(ui, row_w, label, note, |ui| {
        ui.add(egui::Slider::new(value, range).show_value(false));
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!("{:>3}%", (*value * 100.0).round() as i32))
                .font(semibold(13.5))
                .color(LILAC),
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
