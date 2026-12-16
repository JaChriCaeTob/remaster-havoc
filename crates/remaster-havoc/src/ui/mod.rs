//! Menus. Everything is drawn with egui over the game view.

mod levels;
mod textures;
pub mod theme;

use std::path::PathBuf;

use egui::{Align2, Key, Pos2, Rect, Vec2};
use theme::*;

use std::sync::Arc;

use crate::assets::Assets;
use crate::data::GameData;
use crate::fonts::{Role, Source};
use crate::settings::{LightShadows, Settings};

/// Things the menu asks the application to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Quit,
    /// Settings changed (already applied to the shared copy): apply and save.
    SettingsChanged,
    /// The game folder changed: reopen the data.
    ReloadData,
    /// Show a level in 3D (free camera).
    ViewLevel(String),
    /// Start playing a new campaign from the beginning (resets save).
    NewGame,
    /// Continue from the saved level & progress.
    ContinueGame,
    /// Jump straight into a level in play mode.
    PlayLevel(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Play,
    Levels,
    Textures,
    Fonts,
    Options,
    Quit,
}

const ENTRIES: [(&str, Page); 6] = [
    ("Play", Page::Play),
    ("Levels", Page::Levels),
    ("Textures", Page::Textures),
    ("Fonts", Page::Fonts),
    ("Options", Page::Options),
    ("Quit", Page::Quit),
];

impl Page {
    /// Pages that take the whole screen below the title.
    fn is_full_screen(self) -> bool {
        matches!(self, Page::Levels | Page::Textures)
    }
}

pub struct Menu {
    page: Page,
    hover: usize,
    dot_y: Option<f32>,
    options_tab: usize,
    folder_edit: String,
    rework_edit: String,
    textures: Option<textures::TextureViewer>,
    levels: Option<levels::LevelBrowser>,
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
            textures: None,
            levels: None,
        }
    }

    /// Opens a page by name (developer option `--page`).
    pub fn open(&mut self, page: &str, data: &Result<GameData, String>, assets: &Arc<Assets>) {
        self.page = match page {
            "play" => Page::Play,
            "levels" => Page::Levels,
            "textures" => Page::Textures,
            "fonts" => Page::Fonts,
            "options" => Page::Options,
            "data" => {
                self.options_tab = 2;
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

    /// Selects something on the open page (developer option `--select`): a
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

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        assets: &Arc<Assets>,
        save: &r3_sim::SaveState,
        gpu_name: &str,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let screen = ui.max_rect();
        let painter = ui.painter().clone();
        // background: night gradient with a soft glow in the upper right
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
        let glow = Pos2::new(screen.min.x + screen.width() * 0.82, screen.min.y + screen.height() * 0.12);
        for k in (1..=40).rev() {
            painter.circle_filled(glow, 16.0 * k as f32, egui::Color32::from_rgba_unmultiplied(0x6b, 0x4f, 0xa8, 3));
        }

        let left = screen.min.x + screen.width() * 0.07;
        let top = screen.min.y + screen.height() * 0.11;
        painter.text(Pos2::new(left - 4.0, top), Align2::LEFT_TOP, "Remaster Havoc", display(84.0), MIST);
        painter.text(
            Pos2::new(left, top + 92.0),
            Align2::LEFT_TOP,
            "A new engine for Rayman 3, in Rust",
            semibold(20.0),
            ACCENT,
        );

        // keyboard: arrows move, Enter opens, Esc goes back
        let (up, down, enter, esc) = ui.input(|i| {
            (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape))
        });
        if esc && self.page != Page::Home {
            self.page = Page::Home;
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

        // the level browser and the texture viewer take the whole screen below the title
        if self.page.is_full_screen() {
            let area = Rect::from_min_max(Pos2::new(left, top + 150.0), Pos2::new(screen.max.x - 40.0, screen.max.y - 50.0));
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
                    painter.text(area.min, Align2::LEFT_TOP, e, body(18.0), BERRY);
                }
            }
            painter.text(
                Pos2::new(left, screen.max.y - 30.0),
                Align2::LEFT_CENTER,
                "Esc returns to the menu",
                body(14.0),
                LILAC,
            );
            return actions;
        }

        // entries on the left
        let y0 = top + 230.0;
        let step = 64.0;
        let x = left + 38.0;
        let mut mouse_hover = None;
        for (i, (label, page)) in ENTRIES.iter().enumerate() {
            let pos = Pos2::new(x, y0 + i as f32 * step);
            let galley = painter.layout_no_wrap(label.to_string(), display(44.0), MIST);
            let rect = Rect::from_min_size(pos, galley.size() + Vec2::new(40.0, 0.0));
            let resp = ui.interact(rect, ui.scope_id().with(("entry", i)), egui::Sense::click());
            if resp.hovered() {
                mouse_hover = Some(i);
            }
            if resp.clicked() {
                clicked = Some(i);
            }
            let active = if nav_open { *page == self.page } else { i == self.hover };
            painter.text(pos, Align2::LEFT_TOP, label, display(44.0), if active { MIST } else { LILAC.gamma_multiply(0.9) });
        }
        if let (Some(i), false) = (mouse_hover, nav_open) {
            self.hover = i;
        }
        if let Some(i) = clicked {
            let page = ENTRIES[i].1;
            self.hover = i;
            self.page = if self.page == page { Page::Home } else { page };
        }
        let dot_index = if nav_open { ENTRIES.iter().position(|(_, p)| *p == self.page).unwrap_or(0) } else { self.hover };
        let target = y0 + dot_index as f32 * step + 26.0;
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let y = self.dot_y.get_or_insert(target);
        *y += (target - *y) * (1.0 - (-dt * 14.0).exp());
        if (*y - target).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        let t = ui.input(|i| i.time) as f32;
        glow_dot(&painter, Pos2::new(left + 12.0, *y), 8.0, 1.0 + 0.12 * (t * 2.4).sin());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));

        // right side
        let right = Rect::from_min_max(
            Pos2::new(screen.min.x + screen.width() * 0.44, top + 60.0),
            Pos2::new(screen.max.x - screen.width() * 0.06, screen.max.y - 80.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| match self.page {
            Page::Home => home(ui, data, save, gpu_name),
            Page::Play => {
                if let Some(a) = play_page(ui, data, save) {
                    actions.push(a);
                }
            }
            Page::Fonts => fonts_page(ui, assets),
            Page::Options => {
                if let Some(a) = self.options(ui, settings, data) {
                    actions.push(a);
                }
            }
            Page::Quit => {
                ui.add_space(140.0);
                ui.label(egui::RichText::new("Quit?").font(display(46.0)));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(egui::RichText::new("Quit").color(NIGHT)).fill(BERRY)).clicked() || enter
                    {
                        actions.push(Action::Quit);
                    }
                    if ui.button("Stay").clicked() {
                        self.page = Page::Home;
                    }
                });
            }
            Page::Levels | Page::Textures => {}
        });

        painter.text(
            Pos2::new(screen.max.x - 40.0, screen.max.y - 30.0),
            Align2::RIGHT_CENTER,
            concat!("Remaster Havoc ", env!("CARGO_PKG_VERSION")),
            body(14.0),
            LILAC.gamma_multiply(0.7),
        );
        actions
    }

    fn options(&mut self, ui: &mut egui::Ui, settings: &mut Settings, data: &Result<GameData, String>) -> Option<Action> {
        let mut action = None;
        ui.add_space(100.0);
        ui.horizontal(|ui| {
            for (i, name) in ["Display", "Sound", "Game data"].iter().enumerate() {
                let sel = self.options_tab == i;
                let text = egui::RichText::new(*name).font(display(32.0)).color(if sel { MIST } else { LILAC });
                let resp = ui.add(egui::Button::new(text).frame(false));
                if sel {
                    let r = resp.rect;
                    ui.painter().rect_filled(
                        Rect::from_min_max(Pos2::new(r.min.x + 4.0, r.max.y - 2.0), Pos2::new(r.max.x - 4.0, r.max.y + 2.0)),
                        2.0,
                        ACCENT,
                    );
                }
                if resp.clicked() {
                    self.options_tab = i;
                }
                ui.add_space(16.0);
            }
        });
        ui.add_space(18.0);
        let before = settings.clone();
        match self.options_tab {
            0 => {
                let lang_note = format!("Subtitles, texts and spoken voices ({}).", settings.language.label());
                setting(ui, "Language", &lang_note, |ui| {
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
                setting(ui, "Fullscreen", "Borderless, at the desktop resolution.", |ui| {
                    toggle(ui, &mut settings.display.fullscreen);
                });
                setting(ui, "Vertical sync", "Matches the frame rate to the display. Off can tear.", |ui| {
                    toggle(ui, &mut settings.display.vsync);
                });
                setting(ui, "Menu size", "Scale of menus and text.", |ui| {
                    // snap older free-form values to the nearest choice
                    let mut size = MENU_SIZES
                        .iter()
                        .map(|(_, v)| *v)
                        .min_by(|a, b| (a - settings.display.ui_scale).abs().total_cmp(&(b - settings.display.ui_scale).abs()))
                        .unwrap_or(1.0);
                    if segmented(ui, &mut size, &MENU_SIZES).changed() {
                        settings.display.ui_scale = size;
                    }
                });
                setting(ui, "Classic 2003 graphics", "Original 2003 rendering: baked vertex lighting, original meshes, textures, and effects. Toggle anytime in-game with F1.", |ui| {
                    toggle(ui, &mut settings.display.classic_graphics);
                });
                ui.add_enabled_ui(!settings.display.classic_graphics, |ui| {
                    setting(ui, "Modern materials", "Water with real reflections, depth and ripples; plants and cloth that move in the wind. Off shows the original textures.", |ui| {
                        toggle(ui, &mut settings.display.modern_materials);
                    });
                    setting(ui, "Character shadows", "Characters cast soft shadows on the level, from the level's own light.", |ui| {
                        toggle(ui, &mut settings.display.character_shadows);
                    });
                    setting(ui, "Level lights", "The lights of the level shine on it for real, in every pixel, instead of only what is baked into the level.", |ui| {
                        toggle(ui, &mut settings.display.dynamic_lights);
                    });
                    if settings.display.dynamic_lights {
                        setting(ui, "Light shadows", "How many of the lights nearest to you cast shadows.", |ui| {
                            segmented(ui, &mut settings.display.light_shadows, &[("Off", LightShadows::Off), ("Few", LightShadows::Few), ("Many", LightShadows::Many)]);
                        });
                    }
                    setting(ui, "Ambient ripples", "Small ripples now and then on modern water.", |ui| {
                        toggle(ui, &mut settings.display.ambient_ripples);
                    });
                });
                setting(ui, "Character scripts", "Characters follow the scripts of the game: they pick behaviours and animations by themselves. Off plays each one's starting animation and the ones that follow it.", |ui| {
                    toggle(ui, &mut settings.display.character_ai);
                });
            }
            1 => {
                setting(ui, "Mute all", "Silence music, voices and sound effects.", |ui| {
                    toggle(ui, &mut settings.audio.muted);
                });
                setting(ui, "Master volume", "Overall loudness.", |ui| {
                    ui.add(egui::Slider::new(&mut settings.audio.master, 0.0..=1.0).show_value(false));
                });
                setting(ui, "Music & ambiance", "Background music and level ambiance.", |ui| {
                    ui.add(egui::Slider::new(&mut settings.audio.music, 0.0..=1.0).show_value(false));
                });
                setting(ui, "Sound effects", "Footsteps, punches, jumps and world sounds.", |ui| {
                    ui.add(egui::Slider::new(&mut settings.audio.sfx, 0.0..=1.0).show_value(false));
                });
                setting(ui, "Voices", "Character dialogue and Murfy's tips.", |ui| {
                    ui.add(egui::Slider::new(&mut settings.audio.voice, 0.0..=1.0).show_value(false));
                });
            }
            _ => {
                ui.label(egui::RichText::new("Folder of your installed copy").font(semibold(18.0)));
                ui.label(
                    egui::RichText::new("The game folder, or the Gamedatabin folder inside it. Nothing is copied from it.")
                        .color(LILAC),
                );
                ui.add_space(6.0);
                ui.add(egui::TextEdit::singleline(&mut self.folder_edit).desired_width(ui.available_width() - 20.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Use this folder").clicked() {
                        let p = PathBuf::from(self.folder_edit.trim());
                        settings.game_dir = (!self.folder_edit.trim().is_empty()).then_some(p);
                        action = Some(Action::ReloadData);
                    }
                    if ui.button("Find automatically").clicked() {
                        if let Some(found) = r3_data::install::guess() {
                            self.folder_edit = found.display().to_string();
                            settings.game_dir = Some(found);
                        }
                        action = Some(Action::ReloadData);
                    }
                });
                ui.add_space(10.0);
                match data {
                    Ok(d) => ui.label(
                        egui::RichText::new(format!("Found: {} levels, {} textures", d.levels.len(), d.texture_count()))
                            .color(ACCENT),
                    ),
                    Err(e) => ui.colored_label(BERRY, e),
                };

                ui.add_space(36.0);
                ui.label(egui::RichText::new("Reworked textures").font(semibold(18.0)));
                ui.label(
                    egui::RichText::new(
                        "Your edited PNG versions of the game's textures, used in place of the originals. \
                         Export textures from the texture viewer to start.",
                    )
                    .color(LILAC),
                );
                ui.add_space(6.0);
                ui.add(egui::TextEdit::singleline(&mut self.rework_edit).desired_width(ui.available_width() - 20.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let edit = self.rework_edit.trim();
                    if ui.button("Use this folder").clicked() && !edit.is_empty() {
                        let p = PathBuf::from(edit);
                        settings.rework_dir = (p != crate::rework::Rework::default_root()).then_some(p);
                        action = Some(Action::ReloadData);
                    }
                    if ui.button("Open folder").clicked() {
                        let root = settings.rework().root().to_path_buf();
                        if let Err(e) = std::fs::create_dir_all(&root).and_then(|_| textures::open_path(&root)) {
                            log::warn!("could not open {}: {e}", root.display());
                        }
                    }
                    if settings.rework_dir.is_some() && ui.button("Default folder").clicked() {
                        settings.rework_dir = None;
                        self.rework_edit = settings.rework().root().display().to_string();
                        action = Some(Action::ReloadData);
                    }
                });
            }
        }
        if *settings != before && action.is_none() {
            action = Some(Action::SettingsChanged);
        }
        action
    }
}

const MENU_SIZES: [(&str, f32); 4] = [("Small", 0.85), ("Normal", 1.0), ("Large", 1.2), ("Larger", 1.4)];

/// One settings row: label and note on the left, the control in a column on
/// the right, so controls line up from row to row.
fn setting(ui: &mut egui::Ui, label: &str, note: &str, control: impl FnOnce(&mut egui::Ui)) {
    let row = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width().min(820.0), 64.0));
    let split = row.min.x + row.width() * 0.5;
    ui.painter().line_segment(
        [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
        egui::Stroke::new(1.0, DUSK),
    );
    let text = Rect::from_min_max(row.min, Pos2::new(split - 16.0, row.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(label).font(semibold(18.0)));
        ui.label(egui::RichText::new(note).color(LILAC).font(body(14.0)));
    });
    let control_rect = Rect::from_min_max(Pos2::new(split, row.min.y), row.max);
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(control_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        control,
    );
    ui.advance_cursor_after_rect(row);
    ui.add_space(10.0);
}

/// The font of each role, with a sample, and how to replace it.
fn fonts_page(ui: &mut egui::Ui, assets: &Assets) {
    let dir = assets.rework.fonts_dir();
    ui.add_space(60.0);
    ui.label(
        egui::RichText::new(
            "All text is drawn from fonts. To use another font for a role, put a TrueType or OpenType file named \
             after the role in the fonts folder. Changes show up right away.",
        )
        .color(LILAC),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Open fonts folder").clicked() {
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| textures::open_path(&dir)) {
                log::warn!("could not open {}: {e}", dir.display());
            }
        }
        ui.add(egui::Label::new(egui::RichText::new(textures::pretty_path(&dir)).color(LILAC).font(body(14.0))).truncate());
    });
    for e in &assets.fonts.errors {
        ui.colored_label(BERRY, format!("Not a usable font, the built-in one is used: {e}"));
    }
    ui.add_space(12.0);
    egui::ScrollArea::vertical().id_salt("fonts").show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.0;
        for role in Role::ALL {
            let font = assets.fonts.get(role);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(role.label()).font(semibold(18.0)));
                let (source, color) = match &font.source {
                    Source::BuiltIn(name) => {
                        (format!("{name}, built in · replace with fonts/{}.ttf or .otf", role.key()), LILAC)
                    }
                    Source::File(path) => (format!("fonts/{}", path.file_name().unwrap_or_default().to_string_lossy()), ACCENT),
                };
                ui.add(egui::Label::new(egui::RichText::new(source).color(color).font(body(14.0))).truncate());
            });
            ui.label(egui::RichText::new(role.about()).color(LILAC).font(body(14.0)));
            ui.add(egui::Label::new(egui::RichText::new(role.sample()).font(role_font(role, 26.0))).truncate());
            ui.add_space(14.0);
        }
    });
}

fn play_page(ui: &mut egui::Ui, data: &Result<GameData, String>, save: &r3_sim::SaveState) -> Option<Action> {
    let mut action = None;
    ui.add_space(100.0);
    ui.label(egui::RichText::new("Play Rayman 3").font(display(46.0)));
    ui.add_space(12.0);
    match data {
        Ok(_) => {
            if crate::save::has_progress(save) {
                let lvl = save.last_level.as_deref().unwrap_or("intro_10");
                ui.label(
                    egui::RichText::new(format!(
                        "Saved progress · {lvl} · Score {} · Cages {}",
                        save.total_score(),
                        save.total_cages()
                    ))
                    .color(ACCENT)
                    .font(semibold(16.0)),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, &format!("Continue ({lvl})")).clicked() {
                        action = Some(Action::ContinueGame);
                    }
                    if ui.button("New game").clicked() {
                        action = Some(Action::NewGame);
                    }
                });
            } else {
                ui.label(
                    egui::RichText::new("Starts at the Fairy Council (intro_10). Progress saves automatically as you play.")
                        .color(LILAC),
                );
                ui.add_space(12.0);
                if primary_button(ui, "New game").clicked() {
                    action = Some(Action::NewGame);
                }
            }
            ui.add_space(26.0);
            ui.label(egui::RichText::new("Quick start").font(semibold(18.0)));
            ui.label(egui::RichText::new("Jump straight into a chapter in play mode.").color(LILAC).font(body(14.0)));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for &(label, level) in &[
                    ("Fairy Council", "intro_10"),
                    ("Clearleaf Forest", "wood_10"),
                    ("Bog of Murk", "swamp_60"),
                    ("Land of the Livid Dead", "moor_00"),
                    ("Desert of the Knaaren", "knaar_10"),
                ] {
                    if ui.button(label).clicked() {
                        action = Some(Action::PlayLevel(level.to_owned()));
                    }
                }
            });
        }
        Err(e) => {
            ui.colored_label(BERRY, e);
            ui.label(egui::RichText::new("Set the folder of your installed copy in Options → Game data.").color(LILAC));
        }
    }
    action
}

fn home(ui: &mut egui::Ui, data: &Result<GameData, String>, save: &r3_sim::SaveState, gpu_name: &str) {
    ui.add_space(110.0);
    match data {
        Ok(d) => {
            ui.label(egui::RichText::new("Game data").color(LILAC));
            ui.label(egui::RichText::new(format!("{} levels", d.levels.len())).font(display(56.0)));
            ui.label(egui::RichText::new(format!("{} textures in {} archives", d.texture_count(), d.archives.len())));
            ui.label(egui::RichText::new(d.dir.display().to_string()).color(LILAC).font(body(14.0)));
            ui.add_space(20.0);
            if crate::save::has_progress(save) {
                let lvl = save.last_level.as_deref().unwrap_or("intro_10");
                ui.label(
                    egui::RichText::new(format!("Last played: {lvl} · Score {} · Cages {}", save.total_score(), save.total_cages()))
                        .color(ACCENT),
                );
            } else {
                ui.label(
                    egui::RichText::new(
                        "Pick Play to start Rayman 3, or browse any level in Levels (press P inside a level to play).",
                    )
                    .color(LILAC),
                );
            }
        }
        Err(e) => {
            ui.label(egui::RichText::new("Game data not found").font(display(46.0)));
            ui.colored_label(BERRY, e);
            ui.label(egui::RichText::new("Set the folder of your installed copy in Options → Game data.").color(LILAC));
        }
    }
    ui.add_space(24.0);
    ui.label(egui::RichText::new(format!("Running natively on {gpu_name}")).color(LILAC).font(body(14.0)));
}
