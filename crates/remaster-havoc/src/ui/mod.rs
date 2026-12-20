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
use crate::gamepad::{ControllerKind, GamepadFrame};
use crate::save::{self, SaveBank, SLOT_COUNT};
use crate::settings::{DlssMode, LightShadows, Settings};

const EMERALD: egui::Color32 = egui::Color32::from_rgb(0x63, 0xd4, 0x9b);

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
    /// Play or replay an unlocked campaign stage in `slot`.
    PlayCampaignStage { slot: usize, level: String, revisit: bool },
    /// Delete the save slot on disk.
    DeleteSlot(usize),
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
    /// Inline confirmation state before deleting a save slot.
    confirm_delete_slot: Option<usize>,
    /// Inline confirmation state before overwriting an occupied save slot with a new campaign.
    confirm_overwrite_slot: Option<usize>,
    /// Expanded world (`1..=9`) in the Play page campaign progression list.
    expanded_world: Option<u8>,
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
            confirm_delete_slot: None,
            confirm_overwrite_slot: None,
            expanded_world: None,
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
            "controls" => {
                self.options_tab = 2;
                Page::Options
            }
            "data" => {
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

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        data: &Result<GameData, String>,
        assets: &Arc<Assets>,
        saves: &SaveBank,
        gpu_name: &str,
        dlss_available: bool,
        pad: GamepadFrame,
        controller_name: Option<&str>,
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

        // keyboard + controller: arrows/D-Pad/stick move, Enter/Cross/A opens, Esc/Circle/B goes back
        let (kb_up, kb_down, kb_enter, kb_esc) = ui.input(|i| {
            (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape))
        });
        let up = kb_up || pad.nav_up;
        let down = kb_down || pad.nav_down;
        let enter = kb_enter || pad.south_pressed;
        let esc = kb_esc || pad.east_pressed;
        if pad.connected {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
        }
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
            Page::Home => home(ui, data, saves, gpu_name),
            Page::Play => {
                self.play_page(ui, data, saves, &mut actions);
            }
            Page::Fonts => fonts_page(ui, assets),
            Page::Options => {
                if pad.l1_pressed || pad.nav_left {
                    self.options_tab = (self.options_tab + 3) % 4;
                }
                if pad.r1_pressed || pad.nav_right {
                    self.options_tab = (self.options_tab + 1) % 4;
                }
                if let Some(a) = self.options(ui, settings, data, dlss_available, pad.kind, controller_name) {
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
        ui.add_space(48.0);
        ui.horizontal(|ui| {
            for (i, name) in ["Display", "Sound", "Controls", "Game data"].iter().enumerate() {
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
                egui::ScrollArea::vertical()
                    .id_salt("options_display_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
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
                        setting(ui, "Framerate counter", "Lightweight top-right FPS & frame-time display (F3 anytime).", |ui| {
                            toggle(ui, &mut settings.display.show_fps);
                        });
                        let dlss_note = if dlss_available {
                            "NVIDIA DLSS 4 AI super resolution & DLAA anti-aliasing. Off uses native 4× MSAA + FXAA."
                        } else {
                            "Unavailable on this GPU or driver — using native 4× MSAA + FXAA."
                        };
                        ui.add_enabled_ui(dlss_available && !settings.display.classic_graphics, |ui| {
                            setting(ui, "NVIDIA DLSS", dlss_note, |ui| {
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
                        setting(ui, "Classic 2003 graphics", "Authentic 2003 rendering: original meshes & textures, baked RLI + dynamic character shadows & Overlight glow. Toggle anytime in-game with F1.", |ui| {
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
            2 => {
                let status = match controller_name {
                    Some(name) => format!("Connected: {name}"),
                    None => "No controller detected — plug in via USB or Bluetooth anytime.".to_owned(),
                };
                ui.label(
                    egui::RichText::new(status)
                        .font(semibold(16.0))
                        .color(if controller_name.is_some() { ACCENT } else { LILAC }),
                );
                ui.add_space(10.0);
                setting(
                    ui,
                    "Camera & rocket speed",
                    "Right Stick orbit, First-Person Look, and Shock Rocket steering (no inversion).",
                    |ui| {
                        ui.add(egui::Slider::new(&mut settings.controller.camera_sensitivity, 0.4..=2.2).show_value(false));
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", settings.controller.camera_sensitivity * 100.0))
                                .font(semibold(14.0))
                                .color(LILAC),
                        );
                    },
                );
                setting(ui, "Stick deadzone", "Radial deadzone for Left and Right Sticks.", |ui| {
                    ui.add(egui::Slider::new(&mut settings.controller.deadzone, 0.05..=0.35).show_value(false));
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(format!("{:.0}%", settings.controller.deadzone * 100.0))
                            .font(semibold(14.0))
                            .color(LILAC),
                    );
                });
                ui.add_space(12.0);
                let ps = pad_kind == ControllerKind::PlayStation
                    || controller_name.is_some_and(|n| ControllerKind::from_name(n) == ControllerKind::PlayStation);
                let binds: [(&str, &str, &str); 13] = if ps {
                    [
                        ("Move / Sneak", "Left Stick (tilt lightly to sneak)", "W A S D · Alt sneak"),
                        ("Camera (no invert)", "Right Stick · R3 recenter", "Mouse · Scroll zoom"),
                        ("Shock Rocket (no invert)", "Left or Right Stick", "Mouse / W A S D"),
                        ("Shock Rocket Boost", "Square (Hold in flight)", "Left Click (Hold in flight)"),
                        ("Jump / Helicopter", "Cross", "Space"),
                        ("Shoot / Charge Fist", "Square", "Left Click / K"),
                        ("Strafe / Lock-on / Align", "R1 / R2", "Right Click / Shift"),
                        ("Crouch / Roll / Dive", "L1 / L2", "C / Ctrl"),
                        ("Grimace (Black Lums)", "Circle", "G / V"),
                        ("Look Mode & Zoom", "Triangle · L1/L2 & R1/R2", "Middle Click + Scroll"),
                        ("Skip Cutscene", "Cross", "Enter / Tab"),
                        ("Photo / Freeze Mode", "Create / Select", "F2"),
                        ("Pause Menu", "Options / Start", "Esc"),
                    ]
                } else {
                    [
                        ("Move / Sneak", "Left Stick (tilt lightly to sneak)", "W A S D · Alt sneak"),
                        ("Camera (no invert)", "Right Stick · R3 recenter", "Mouse · Scroll zoom"),
                        ("Shock Rocket (no invert)", "Left or Right Stick", "Mouse / W A S D"),
                        ("Shock Rocket Boost", "X / Square (Hold in flight)", "Left Click (Hold in flight)"),
                        ("Jump / Helicopter", "A / Cross", "Space"),
                        ("Shoot / Charge Fist", "X / Square", "Left Click / K"),
                        ("Strafe / Lock-on / Align", "RB / RT (R1 / R2)", "Right Click / Shift"),
                        ("Crouch / Roll / Dive", "LB / LT (L1 / L2)", "C / Ctrl"),
                        ("Grimace (Black Lums)", "B / Circle", "G / V"),
                        ("Look Mode & Zoom", "Y / Triangle · LB/LT & RB/RT", "Middle Click + Scroll"),
                        ("Skip Cutscene", "A / Cross", "Enter / Tab"),
                        ("Photo / Freeze Mode", "View / Select", "F2"),
                        ("Pause Menu", "Menu / Start", "Esc"),
                    ]
                };
                egui::ScrollArea::vertical()
                    .id_salt("options_controls_scroll")
                    .max_height(310.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let full_w = ui.available_width().min(820.0);
                        ui.set_width(full_w);
                        let w = (full_w - 18.0).max(300.0);
                    for (label, pad_bind, kb_bind) in binds {
                        let row = Rect::from_min_size(ui.cursor().min, Vec2::new(w, 34.0));
                        ui.painter().line_segment(
                            [Pos2::new(row.min.x, row.max.y), Pos2::new(row.max.x, row.max.y)],
                            egui::Stroke::new(1.0, DUSK.gamma_multiply(0.75)),
                        );
                        let c1 = row.min.x + row.width() * 0.36;
                        let c2 = row.min.x + row.width() * 0.72;
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(Rect::from_min_max(row.min, Pos2::new(c1 - 8.0, row.max.y)))
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            |ui| {
                                ui.label(egui::RichText::new(label).font(body(14.5)).color(MIST));
                            },
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(Rect::from_min_max(Pos2::new(c1, row.min.y), Pos2::new(c2 - 8.0, row.max.y)))
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            |ui| {
                                ui.label(egui::RichText::new(pad_bind).font(semibold(14.0)).color(ACCENT));
                            },
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(Rect::from_min_max(Pos2::new(c2, row.min.y), row.max))
                                .layout(egui::Layout::right_to_left(egui::Align::Center)),
                            |ui| {
                                ui.label(egui::RichText::new(kb_bind).font(body(13.5)).color(LILAC));
                            },
                        );
                        ui.advance_cursor_after_rect(row);
                    }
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

impl Menu {
    fn play_page(&mut self, ui: &mut egui::Ui, data: &Result<GameData, String>, saves: &SaveBank, actions: &mut Vec<Action>) {
        let panel_w = ui.max_rect().width();
        ui.set_max_width(panel_w);
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Campaign").font(display(44.0)));
        ui.add_space(6.0);
        let Ok(game_data) = data else {
            if let Err(e) = data {
                ui.colored_label(BERRY, e);
                ui.label(egui::RichText::new("Set the folder of your installed copy in Options → Game data.").color(LILAC));
            }
            return;
        };

        // 3 Campaign Save Slot Cards side-by-side
        let gap = 10.0;
        let card_w = ((panel_w - gap * (SLOT_COUNT as f32 - 1.0)) / SLOT_COUNT as f32).floor().max(150.0);
        let card_h = 122.0;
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

                let inner = rect.shrink2(egui::vec2(12.0, 9.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_width(inner.width());
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(inner.width(), 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(format!("Slot {}", idx + 1))
                                        .font(semibold(15.0))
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
                            // Thin progress bar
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
                            ui.add_space(16.0);
                            ui.label(egui::RichText::new("No saved progress").font(body(13.0)).color(LILAC));
                            ui.label(egui::RichText::new("Click to start here").font(body(11.5)).color(LILAC.gamma_multiply(0.7)));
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

                if self.confirm_overwrite_slot == Some(slot) {
                    ui.label(egui::RichText::new(format!("Reset Slot {}?", slot + 1)).color(ACCENT).font(semibold(14.0)));
                    if ui.add(egui::Button::new(egui::RichText::new("Confirm Reset").color(NIGHT).font(semibold(14.0))).fill(BERRY)).clicked() {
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
                    if ui.add(egui::Button::new(egui::RichText::new("Confirm Delete").color(NIGHT).font(semibold(14.0))).fill(BERRY)).clicked() {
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
                    egui::RichText::new("Begins at The Fairy Council (intro_10). Auto-saves at every transition.")
                        .color(LILAC)
                        .font(body(13.0)),
                );
            }
        });

        ui.add_space(12.0);
        // Header for the 9-world campaign path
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
            egui::vec2(panel_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new("Campaign Path · 9 Worlds").font(semibold(18.0)));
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

        let list_h = (ui.available_height() - 26.0).max(160.0);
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
                                egui::vec2(inner_w, 30.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    // Crisp vector chevron (avoids missing unicode glyph boxes)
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
                                        egui::Button::new(egui::RichText::new(title_text).font(semibold(15.0)).color(title_color))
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
                                                .min_size(egui::vec2(64.0, 26.0));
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
                                        egui::vec2(inner_w, 26.0),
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
                                            ui.label(
                                                egui::RichText::new(format!("({})", stage.id))
                                                    .font(body(11.5))
                                                    .color(LILAC.gamma_multiply(0.65)),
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
            egui::RichText::new("Want to browse or test any level freely without touching your save? Open Levels on the left.")
                .font(body(12.5))
                .color(LILAC.gamma_multiply(0.8)),
        );
    }
}

fn home(ui: &mut egui::Ui, data: &Result<GameData, String>, saves: &SaveBank, gpu_name: &str) {
    ui.add_space(110.0);
    match data {
        Ok(d) => {
            ui.label(egui::RichText::new("Game data").color(LILAC));
            ui.label(egui::RichText::new(format!("{} levels", d.levels.len())).font(display(56.0)));
            ui.label(egui::RichText::new(format!("{} textures in {} archives", d.texture_count(), d.archives.len())));
            ui.label(egui::RichText::new(d.dir.display().to_string()).color(LILAC).font(body(14.0)));
            ui.add_space(20.0);
            if let Some(s) = saves.active() {
                let cont = s.continue_level();
                let label = r3_sim::campaign::display_stage_label(&cont);
                let pct = (s.completion_fraction() * 100.0).round() as u32;
                let badge = if s.end_of_game {
                    "Campaign Complete".to_owned()
                } else {
                    format!("{pct}% complete")
                };
                ui.label(
                    egui::RichText::new(format!(
                        "Slot {} · {label} ({badge})",
                        saves.active_slot + 1
                    ))
                    .color(if s.end_of_game { EMERALD } else { ACCENT })
                    .font(semibold(16.0)),
                );
                let age = save::format_saved_age(s.updated_epoch_secs);
                let saved_suffix = if age.is_empty() { String::new() } else { format!(" · Saved {age}") };
                ui.label(
                    egui::RichText::new(format!(
                        "Score {} · Cages {}/{} · Playtime {}{saved_suffix}",
                        group_digits(s.total_score().max(0) as usize),
                        s.total_cages(),
                        r3_sim::campaign::TOTAL_CAMPAIGN_CAGES,
                        save::format_play_time(s.play_time_secs)
                    ))
                    .color(LILAC)
                    .font(body(14.0)),
                );
            } else {
                ui.label(
                    egui::RichText::new(
                        "Pick Play to start a Rayman 3 campaign, or explore any level freely in Levels (press P inside a level to play).",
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
