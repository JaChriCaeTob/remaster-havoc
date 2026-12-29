//! Horizontal-scrolling 9-World Level Select & Progress Hub (`Page::LevelSelect`)
//! plus shared decoded world cover artwork (`menu/mnu_*.gf` from `tex32_1.cnt`).

use std::sync::Arc;

use egui::{Align2, Color32, ColorImage, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2};
use r3_sim::campaign::{self, CampaignStage, CampaignWorld, CAMPAIGN_WORLDS};
use r3_sim::{CollectibleCounts, SaveState};

use crate::assets::Assets;
use crate::data::GameData;
use crate::gamepad::{ControllerKind, GamepadFrame};
use crate::save::{self, SaveBank, SLOT_COUNT};

use super::theme::*;
use super::{bumper_badge, group_digits, paint_focus_ring, Action, PageNav};

/// Per-world color & desaturated grayscale textures decoded from `tex32_1.cnt`.
struct WorldCover {
    color: TextureHandle,
    grey: TextureHandle,
}

/// Lazily loads and caches the 9 official Rayman 3 world cover emblems
/// (`menu/mnu_jard.gf` .. `menu/mnu_donj.gf`) as both vibrant color and
/// desaturated grayscale textures (for unreached worlds).
#[derive(Default)]
pub(super) struct WorldCoverCache {
    assets_version: u64,
    loaded: bool,
    covers: [Option<WorldCover>; 9],
}

impl WorldCoverCache {
    pub fn clear(&mut self) {
        self.loaded = false;
        self.covers = Default::default();
    }

    pub fn ensure_loaded(&mut self, ctx: &egui::Context, data: &GameData, assets: &Arc<Assets>) {
        if self.loaded && self.assets_version == assets.version {
            return;
        }
        self.loaded = true;
        self.assets_version = assets.version;
        self.covers = Default::default();

        let Some((archive_name, archive)) = data
            .archives
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("tex32_1.cnt"))
        else {
            return;
        };

        for (slot, world) in CAMPAIGN_WORLDS.iter().enumerate() {
            let Some(entry_idx) = archive
                .entries()
                .iter()
                .position(|e| e.path.eq_ignore_ascii_case(world.cover_texture))
            else {
                continue;
            };
            let Ok(resolved) = assets.texture(archive_name, archive, entry_idx, false) else {
                continue;
            };
            let Some(top) = resolved.mips.first() else {
                continue;
            };
            let size = [top.width as usize, top.height as usize];
            let color_img = ColorImage::from_rgba_unmultiplied(size, &top.rgba);

            // Desaturated, slightly dimmed cool-grey variant for unreached worlds.
            let mut grey_rgba = Vec::with_capacity(top.rgba.len());
            for px in top.rgba.chunks_exact(4) {
                let lum = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
                let dim = (lum * 0.62).clamp(0.0, 255.0);
                grey_rgba.push((dim * 0.94) as u8);
                grey_rgba.push((dim * 0.97) as u8);
                grey_rgba.push((dim * 1.05).min(255.0) as u8);
                grey_rgba.push(px[3]);
            }
            let grey_img = ColorImage::from_rgba_unmultiplied(size, &grey_rgba);

            let color = ctx.load_texture(
                format!("world_cover_color_{}", world.env),
                color_img,
                TextureOptions::LINEAR,
            );
            let grey = ctx.load_texture(
                format!("world_cover_grey_{}", world.env),
                grey_img,
                TextureOptions::LINEAR,
            );
            self.covers[slot] = Some(WorldCover { color, grey });
        }
    }

    pub fn texture(&self, env: u8, reached: bool) -> Option<&TextureHandle> {
        let idx = usize::from(env.checked_sub(1)?);
        let cover = self.covers.get(idx)?.as_ref()?;
        Some(if reached { &cover.color } else { &cover.grey })
    }
}

/// Paints a framed world cover art tile (colored when reached, grayscale when locked).
pub(super) fn paint_world_cover(
    painter: &egui::Painter,
    rect: Rect,
    world: &CampaignWorld,
    tex: Option<&TextureHandle>,
    reached: bool,
    rounding: f32,
) {
    let [ar, ag, ab] = world.accent_rgb;
    let accent = if reached {
        Color32::from_rgb(ar, ag, ab)
    } else {
        Color32::from_rgb(0x4c, 0x4b, 0x5c)
    };
    let bg_top = if reached {
        Color32::from_rgb(
            (0x1e as f32 + ar as f32 * 0.16) as u8,
            (0x16 as f32 + ag as f32 * 0.14) as u8,
            (0x32 as f32 + ab as f32 * 0.18) as u8,
        )
    } else {
        Color32::from_rgb(0x1c, 0x1b, 0x24)
    };
    let bg_bot = if reached { NIGHT_DEEP } else { Color32::from_rgb(0x14, 0x13, 0x1a) };

    painter.rect_filled(rect, rounding, bg_top);
    // Subtle vertical depth veil at the bottom of the cover tile.
    let veil = Rect::from_min_max(Pos2::new(rect.min.x, rect.center().y), rect.max);
    painter.rect_filled(veil, CornerRadius { nw: 0, ne: 0, sw: rounding as u8, se: rounding as u8 }, bg_bot.gamma_multiply(0.52));

    if let Some(handle) = tex {
        let pad = (rect.width().min(rect.height()) * 0.08).clamp(3.0, 10.0);
        let side = (rect.width().min(rect.height()) - pad * 2.0).max(16.0);
        let img_rect = Rect::from_center_size(rect.center(), Vec2::splat(side));
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let tint = if reached { Color32::WHITE } else { Color32::from_rgba_unmultiplied(195, 200, 212, 215) };
        painter.image(handle.id(), img_rect, uv, tint);
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("W{}", world.env),
            display(26.0),
            accent.gamma_multiply(0.75),
        );
    }

    // Subtle accent border glow on reached worlds.
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0, accent.gamma_multiply(if reached { 0.42 } else { 0.25 })),
        StrokeKind::Inside,
    );
}

/// Interactive state for the horizontal 9-world Progress Hub (`Page::LevelSelect`).
pub(super) struct LevelSelectHub {
    /// Currently focused/highlighted world index (`0..9`).
    pub focused_world: usize,
    /// Which world (`1..=9`) currently has its chapter dropdown expanded (`None` = collapsed).
    pub expanded_world: Option<u8>,
    /// Whether keyboard/controller focus is inside the expanded chapter list (`true`)
    /// or on the horizontal 9-world strip (`false`).
    pub in_chapters: bool,
    /// Focused chapter index within the currently expanded world's playable stages.
    pub chapter_focus: usize,
    /// Whether we need to scroll the focused world card into view on the next frame.
    scroll_to_world: bool,
    /// Horizontal scroll offset tracked for smooth `◀` / `▶` button & wheel scrolling.
    scroll_x: f32,
    /// Pending horizontal nudge delta from `◀` / `▶` buttons or mouse wheel.
    scroll_delta_req: f32,
    /// Whether initial default selection has synced to the active save slot.
    initialized: bool,
}

impl Default for LevelSelectHub {
    fn default() -> Self {
        Self {
            focused_world: 0,
            expanded_world: Some(1),
            in_chapters: false,
            chapter_focus: 0,
            scroll_to_world: false,
            scroll_x: 0.0,
            scroll_delta_req: 0.0,
            initialized: false,
        }
    }
}

impl LevelSelectHub {
    /// Opens the Progress Hub synced to the active save slot's current world.
    pub fn open_for_save(&mut self, active: Option<&SaveState>) {
        let env = active
            .and_then(|s| campaign::find_stage(&s.continue_level()).map(|(_, w, _)| w.env))
            .unwrap_or(1)
            .clamp(1, 9);
        self.focused_world = usize::from(env - 1);
        self.expanded_world = Some(env);
        self.in_chapters = false;
        self.chapter_focus = 0;
        self.scroll_to_world = true;
        self.initialized = true;
    }

    /// Selects and expands a specific world (`1..=9`), e.g. from `--select world-N`.
    pub fn select_world(&mut self, env: u8) {
        let env = env.clamp(1, 9);
        self.focused_world = usize::from(env - 1);
        self.expanded_world = Some(env);
        self.in_chapters = false;
        self.chapter_focus = 0;
        self.scroll_to_world = true;
        self.initialized = true;
    }

    /// Consumes Escape / Circle back action inside the hub; returns true if handled.
    pub fn handle_back(&mut self) -> bool {
        if self.in_chapters {
            self.in_chapters = false;
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        data: &GameData,
        saves: &SaveBank,
        covers: &WorldCoverCache,
        pad: GamepadFrame,
        page_nav: PageNav,
        actions: &mut Vec<Action>,
    ) {
        let slot = saves.active_slot;
        let active_save = saves.slot(slot);
        if !self.initialized {
            self.open_for_save(active_save);
        }

        // L1 / R1 switches active save slot directly inside Progress Hub.
        if pad.l1_pressed {
            let prev = (slot + SLOT_COUNT - 1) % SLOT_COUNT;
            actions.push(Action::SelectSlot(prev));
            self.open_for_save(saves.slot(prev));
        } else if pad.r1_pressed {
            let next = (slot + 1) % SLOT_COUNT;
            actions.push(Action::SelectSlot(next));
            self.open_for_save(saves.slot(next));
        }

        // Keyboard / controller navigation across the 9-world horizontal strip & chapter dropdown.
        let world_count = CAMPAIGN_WORLDS.len();
        self.focused_world = self.focused_world.min(world_count - 1);
        let mut chapter_moved = false;
        let mut activate_chapter = false;

        if !self.in_chapters {
            if page_nav.left {
                self.focused_world = if self.focused_world == 0 { world_count - 1 } else { self.focused_world - 1 };
                self.scroll_to_world = true;
                if self.expanded_world.is_some() {
                    self.expanded_world = Some(CAMPAIGN_WORLDS[self.focused_world].env);
                    self.chapter_focus = 0;
                }
            } else if page_nav.right {
                self.focused_world = (self.focused_world + 1) % world_count;
                self.scroll_to_world = true;
                if self.expanded_world.is_some() {
                    self.expanded_world = Some(CAMPAIGN_WORLDS[self.focused_world].env);
                    self.chapter_focus = 0;
                }
            } else if page_nav.down {
                let env = CAMPAIGN_WORLDS[self.focused_world].env;
                self.expanded_world = Some(env);
                self.in_chapters = true;
                self.chapter_focus = 0;
                chapter_moved = true;
            } else if page_nav.activate {
                let env = CAMPAIGN_WORLDS[self.focused_world].env;
                if self.expanded_world == Some(env) {
                    self.in_chapters = true;
                    self.chapter_focus = 0;
                    chapter_moved = true;
                } else {
                    self.expanded_world = Some(env);
                    self.chapter_focus = 0;
                }
            }
        } else {
            let expanded_env = self.expanded_world.unwrap_or(CAMPAIGN_WORLDS[self.focused_world].env);
            let ch_count = campaign::world_by_env(expanded_env)
                .map_or(1, CampaignWorld::playable_count)
                .max(1);
            self.chapter_focus = self.chapter_focus.min(ch_count - 1);

            if page_nav.up {
                if self.chapter_focus == 0 {
                    self.in_chapters = false;
                } else {
                    self.chapter_focus -= 1;
                    chapter_moved = true;
                }
            } else if page_nav.down {
                if self.chapter_focus + 1 < ch_count {
                    self.chapter_focus += 1;
                    chapter_moved = true;
                }
            } else if page_nav.left {
                self.focused_world = if self.focused_world == 0 { world_count - 1 } else { self.focused_world - 1 };
                self.expanded_world = Some(CAMPAIGN_WORLDS[self.focused_world].env);
                self.chapter_focus = 0;
                self.scroll_to_world = true;
                chapter_moved = true;
            } else if page_nav.right {
                self.focused_world = (self.focused_world + 1) % world_count;
                self.expanded_world = Some(CAMPAIGN_WORLDS[self.focused_world].env);
                self.chapter_focus = 0;
                self.scroll_to_world = true;
                chapter_moved = true;
            } else if page_nav.activate {
                activate_chapter = true;
            }
        }

        let p = current();
        let panel_w = ui.available_width().min(1320.0);
        ui.set_max_width(panel_w);

        // 1. Header bar: title + compact Save Slot switcher
        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 42.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new("Progress Hub").font(display(34.0)).color(p.ink));
                });
                ui.add_space(10.0);
                ui.label(
                    RichText::new("9 Worlds · Chapters, Collectibles & Secrets")
                        .font(body(13.5))
                        .color(p.ink_muted.gamma_multiply(0.92)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (lb, rb) = match pad.kind {
                        ControllerKind::PlayStation => ("L1", "R1"),
                        ControllerKind::Nintendo => ("L", "R"),
                        _ => ("LB", "RB"),
                    };
                    if pad.connected {
                        bumper_badge(ui, rb);
                    }
                    for idx in (0..SLOT_COUNT).rev() {
                        let selected = idx == slot;
                        let occupied = saves.slot(idx).is_some();
                        let label = format!("Slot {}", idx + 1);
                        let text_col = if selected {
                            p.on_accent
                        } else if occupied {
                            p.ink
                        } else {
                            p.ink_muted.gamma_multiply(0.76)
                        };
                        let resp = ui.add(
                            egui::Button::new(RichText::new(label).font(semibold(12.5)).color(text_col))
                                .fill(if selected { p.accent } else { p.surface })
                                .stroke(if selected {
                                    Stroke::NONE
                                } else {
                                    Stroke::new(1.0, p.border)
                                })
                                .corner_radius(7.0)
                                .min_size(Vec2::new(58.0, 26.0)),
                        );
                        if resp.clicked() && !selected {
                            actions.push(Action::SelectSlot(idx));
                            self.open_for_save(saves.slot(idx));
                        }
                    }
                    if pad.connected {
                        bumper_badge(ui, lb);
                    }
                });
            },
        );

        ui.add_space(6.0);

        // 2. Global campaign progress stats strip
        let total_stages = campaign::playable_stage_count();
        let done_stages = active_save.map_or(0, |s| {
            if s.end_of_game {
                total_stages
            } else {
                campaign::all_stages()
                    .filter(|st| st.playable && s.completed_levels.contains(st.id))
                    .count()
            }
        });
        let totals = active_save.map_or_else(
            || CollectibleCounts {
                cages_found: 0,
                cages_total: campaign::TOTAL_CAMPAIGN_CAGES as usize,
                matuvus_found: 0,
                matuvus_total: campaign::TOTAL_CAMPAIGN_MATUVUS,
                tribelles_found: 0,
                tribelles_total: campaign::TOTAL_CAMPAIGN_TRIBELLES,
                secrets_found: 0,
                secrets_total: campaign::TOTAL_CAMPAIGN_SECRETS,
            },
            SaveState::campaign_counts,
        );
        let total_score = active_save.map_or(0, SaveState::total_score);
        let playtime = active_save.map_or(0.0, |s| s.play_time_secs);

        egui::Frame::NONE
            .fill(if p.dark { p.recessed.gamma_multiply(0.84) } else { p.card })
            .stroke(Stroke::new(1.0, p.border.gamma_multiply(if p.dark { 0.8 } else { 1.0 })))
            .corner_radius(10.0)
            .inner_margin(Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width((panel_w - 28.0).max(260.0));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    stat_chip(ui, "Stages", done_stages, total_stages, p.accent);
                    stat_chip(ui, "Cages", totals.cages_found, totals.cages_total, p.amber);
                    stat_chip(ui, "Matuvus", totals.matuvus_found, totals.matuvus_total, p.mint);
                    stat_chip(ui, "Tribelles", totals.tribelles_found, totals.tribelles_total, p.violet);
                    stat_chip(ui, "Secrets", totals.secrets_found, totals.secrets_total, p.amber);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Score {} · {}",
                                group_digits(total_score.max(0) as usize),
                                save::format_play_time(playtime)
                            ))
                            .font(semibold(12.5))
                            .color(p.ink_muted),
                        );
                    });
                });
            });

        ui.add_space(10.0);

        // 3. Horizontal-scrolling 9-world cover strip with left/right scroll buttons
        let card_w = 186.0;
        let card_h = 212.0;
        let card_gap = 10.0;
        let arrow_w = 28.0;
        let strip_h = card_h + 18.0; // reserves room for the horizontal scrollbar without overlapping cards
        let strip_w = (panel_w - arrow_w * 2.0 - 12.0).max(260.0);
        let content_total_w = CAMPAIGN_WORLDS.len() as f32 * card_w + (CAMPAIGN_WORLDS.len() - 1) as f32 * card_gap;
        let max_scroll_x = (content_total_w - strip_w).max(0.0);

        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, strip_h),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Left scroll arrow button
                let can_left = self.scroll_x > 2.0;
                let (l_rect, l_resp) = ui.allocate_exact_size(Vec2::new(arrow_w, card_h), Sense::click());
                paint_scroll_chevron_btn(ui.painter(), l_rect, true, can_left, l_resp.hovered());
                if can_left && l_resp.clicked() {
                    self.scroll_delta_req -= card_w + card_gap;
                }

                // Horizontal ScrollArea containing all 9 world cards
                ui.allocate_ui_with_layout(
                    Vec2::new(strip_w, strip_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let mut scroll = egui::ScrollArea::horizontal()
                            .id_salt("progress_worlds_hscroll")
                            .max_width(strip_w)
                            .max_height(strip_h)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
                        if self.scroll_delta_req.abs() > 0.5 {
                            let target_x = (self.scroll_x + self.scroll_delta_req).clamp(0.0, max_scroll_x);
                            scroll = scroll.horizontal_scroll_offset(target_x);
                            self.scroll_delta_req = 0.0;
                        }

                        let out = scroll.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = card_gap;
                                for (idx, world) in CAMPAIGN_WORLDS.iter().enumerate() {
                                    let reached = active_save.map_or(world.env == 1, |s| s.is_world_unlocked(world.env));
                                    let (done, total) = active_save.map_or((0, world.playable_count()), |s| s.world_progress(world.env));
                                    let wc = active_save.map_or_else(
                                        || CollectibleCounts {
                                            cages_found: 0,
                                            cages_total: world.total_cages(),
                                            matuvus_found: 0,
                                            matuvus_total: world.total_matuvus(),
                                            tribelles_found: 0,
                                            tribelles_total: world.total_tribelles(),
                                            secrets_found: 0,
                                            secrets_total: world.total_secrets(),
                                        },
                                        |s| s.world_counts(world.env),
                                    );
                                    let is_expanded = self.expanded_world == Some(world.env);
                                    let is_focused = !self.in_chapters && page_nav.show_focus && self.focused_world == idx;

                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if self.scroll_to_world && self.focused_world == idx {
                                        ui.scroll_to_rect(rect.expand2(Vec2::new(18.0, 0.0)), Some(egui::Align::Center));
                                        self.scroll_to_world = false;
                                    }
                                    if resp.clicked() {
                                        self.focused_world = idx;
                                        self.in_chapters = false;
                                        self.chapter_focus = 0;
                                        if is_expanded {
                                            self.expanded_world = None;
                                        } else {
                                            self.expanded_world = Some(world.env);
                                        }
                                    }

                                    draw_world_card(
                                        ui,
                                        rect,
                                        world,
                                        covers.texture(world.env, reached),
                                        reached,
                                        done,
                                        total,
                                        wc,
                                        is_expanded,
                                        is_focused,
                                        resp.hovered(),
                                    );
                                }
                            });
                        });
                        self.scroll_x = out.state.clamped_offset().x;

                        // Translate vertical mouse wheel over the world strip into smooth horizontal scroll!
                        if out.inner_rect.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or(Pos2::new(-1.0, -1.0)))) {
                            let wheel_y = ui.input(|i| i.smooth_scroll_delta.y);
                            let wheel_x = ui.input(|i| i.smooth_scroll_delta.x);
                            if wheel_y.abs() > 0.5 && wheel_x.abs() < 0.5 {
                                self.scroll_delta_req -= wheel_y * 1.4;
                                ui.ctx().request_repaint();
                            }
                        }
                    },
                );

                // Right scroll arrow button
                let can_right = self.scroll_x < max_scroll_x - 2.0;
                let (r_rect, r_resp) = ui.allocate_exact_size(Vec2::new(arrow_w, card_h), Sense::click());
                paint_scroll_chevron_btn(ui.painter(), r_rect, false, can_right, r_resp.hovered());
                if can_right && r_resp.clicked() {
                    self.scroll_delta_req += card_w + card_gap;
                }
            },
        );

        ui.add_space(10.0);

        // 4. Expandable Chapter Dropdown Drawer for the selected world
        if let Some(env) = self.expanded_world {
            if let Some(world) = campaign::world_by_env(env) {
                self.draw_world_dropdown(
                    ui,
                    panel_w,
                    world,
                    data,
                    slot,
                    active_save,
                    covers,
                    page_nav.show_focus,
                    chapter_moved,
                    activate_chapter,
                    actions,
                );
            }
        } else {
            // Clean collapsed prompt bar
            egui::Frame::NONE
                .fill(if p.dark { p.card.gamma_multiply(0.55) } else { p.card })
                .stroke(Stroke::new(1.0, p.border.gamma_multiply(if p.dark { 0.65 } else { 1.0 })))
                .corner_radius(10.0)
                .inner_margin(Margin::symmetric(18, 12))
                .show(ui, |ui| {
                    ui.set_width((panel_w - 36.0).max(260.0));
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Select any world above to open its chapters, collectibles, and secret tracker.")
                                .font(body(13.5))
                                .color(p.ink_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Show Chapters").clicked() {
                                self.expanded_world = Some(CAMPAIGN_WORLDS[self.focused_world].env);
                            }
                        });
                    });
                });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_world_dropdown(
        &mut self,
        ui: &mut egui::Ui,
        panel_w: f32,
        world: &'static CampaignWorld,
        data: &GameData,
        slot: usize,
        active_save: Option<&SaveState>,
        covers: &WorldCoverCache,
        show_focus: bool,
        chapter_moved: bool,
        activate_chapter: bool,
        actions: &mut Vec<Action>,
    ) {
        let p = current();
        let reached = active_save.map_or(world.env == 1, |s| s.is_world_unlocked(world.env));
        let (done, total) = active_save.map_or((0, world.playable_count()), |s| s.world_progress(world.env));
        let is_revisit = active_save.is_some_and(|s| s.end_of_game || world.env < s.furthest_env());
        let w_score = active_save.map_or(0, |s| s.world_score(world.env));
        let wc = active_save.map_or_else(
            || CollectibleCounts {
                cages_found: 0,
                cages_total: world.total_cages(),
                matuvus_found: 0,
                matuvus_total: world.total_matuvus(),
                tribelles_found: 0,
                tribelles_total: world.total_tribelles(),
                secrets_found: 0,
                secrets_total: world.total_secrets(),
            },
            |s| s.world_counts(world.env),
        );
        let world_accent = if reached {
            p.adapt_accent(world.accent_rgb)
        } else {
            p.ink_muted.gamma_multiply(0.62)
        };

        let avail_h = (ui.available_height() - 6.0).max(165.0);
        egui::Frame::NONE
            .fill(p.card_fill())
            .stroke(Stroke::new(1.2, world_accent.gamma_multiply(if reached { 0.55 } else { 0.35 })))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                let inner_w = (panel_w - 32.0).max(260.0);
                ui.set_width(inner_w);

                // Dropdown header: emblem + world title + score + collapse toggle
                ui.horizontal(|ui| {
                    let (thumb_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    paint_world_cover(ui.painter(), thumb_rect, world, covers.texture(world.env, reached), reached, 8.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("World {} · {}", world.env, world.name))
                                    .font(semibold(17.5))
                                    .color(if reached { p.ink } else { p.ink_muted.gamma_multiply(0.8) }),
                            );
                            if !reached {
                                ui.add_space(4.0);
                                small_pill(ui, "Not Reached Yet", p.ink_muted);
                            } else if done >= total && total > 0 && wc.remaining_sum() == 0 {
                                ui.add_space(4.0);
                                small_pill(ui, "★ 100% Mastered", p.emerald);
                            } else if done >= total && total > 0 {
                                ui.add_space(4.0);
                                small_pill(ui, "World Cleared", p.emerald);
                            }
                        });
                        // Detailed collected vs. missing breakdown row
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            breakdown_pill(ui, "Stages", done, total, p.accent);
                            if wc.cages_total > 0 {
                                breakdown_pill(ui, "Cages", wc.cages_found, wc.cages_total, p.amber);
                            }
                            if wc.matuvus_total > 0 {
                                breakdown_pill(ui, "Matuvus", wc.matuvus_found, wc.matuvus_total, p.mint);
                            }
                            if wc.tribelles_total > 0 {
                                breakdown_pill(ui, "Tribelles", wc.tribelles_found, wc.tribelles_total, p.violet);
                            }
                            if wc.secrets_total > 0 {
                                breakdown_pill(ui, "Secrets", wc.secrets_found, wc.secrets_total, p.amber);
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let col_btn = ui.add(
                            egui::Button::new(RichText::new("Collapse").font(semibold(12.0)).color(p.ink_muted))
                                .fill(p.surface)
                                .stroke(if p.dark { Stroke::NONE } else { Stroke::new(1.0, p.border) })
                                .corner_radius(6.0)
                                .min_size(Vec2::new(68.0, 24.0)),
                        );
                        if col_btn.clicked() {
                            self.expanded_world = None;
                            self.in_chapters = false;
                        }
                        if w_score > 0 {
                            ui.label(
                                RichText::new(format!("{} pts", group_digits(w_score.max(0) as usize)))
                                    .font(semibold(13.0))
                                    .color(p.accent),
                            );
                        }
                    });
                });

                ui.add_space(8.0);
                let sep_rect = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover()).0;
                ui.painter().rect_filled(sep_rect, 0.0, p.divider);
                ui.add_space(6.0);

                // Vertical chapter list inside the dropdown (tight-fit height, scrolls when tall)
                let list_h = (avail_h - 86.0).max(90.0);
                let cont_level = active_save.map(SaveState::continue_level);
                egui::ScrollArea::vertical()
                    .id_salt(("progress_chapters", world.env))
                    .max_height(list_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let row_w = (inner_w - 10.0).max(240.0);
                        ui.set_width(row_w);
                        ui.spacing_mut().item_spacing.y = 5.0;

                        for (ch_idx, stage) in world.stages.iter().filter(|s| s.playable).enumerate() {
                            let st_unlocked = active_save.map_or(stage.id == campaign::CAMPAIGN_START_LEVEL, |s| s.is_stage_unlocked(stage.id));
                            let st_done = active_save.is_some_and(|s| s.end_of_game || s.completed_levels.contains(stage.id));
                            let st_current = cont_level.as_deref() == Some(stage.id);
                            let st_playable = st_unlocked
                                && data.levels.iter().any(|l| l.eq_ignore_ascii_case(stage.id));
                            let sc = active_save.map_or_else(
                                || CollectibleCounts {
                                    cages_found: 0,
                                    cages_total: usize::from(stage.cages),
                                    matuvus_found: 0,
                                    matuvus_total: usize::from(stage.matuvus),
                                    tribelles_found: 0,
                                    tribelles_total: usize::from(stage.tribelles),
                                    secrets_found: 0,
                                    secrets_total: usize::from(stage.secrets),
                                },
                                |s| s.stage_counts(stage.id),
                            );

                            let row_focused = self.in_chapters && show_focus && self.chapter_focus == ch_idx;
                            let row_bg = if row_focused {
                                p.surface_hi
                            } else if st_current {
                                p.current_row
                            } else if st_unlocked {
                                if p.dark { p.recessed.gamma_multiply(0.76) } else { p.surface.gamma_multiply(0.65) }
                            } else if p.dark {
                                p.recessed.gamma_multiply(0.45)
                            } else {
                                p.locked_card
                            };
                            let row_stroke = if row_focused {
                                Stroke::new(1.8, p.accent)
                            } else if st_current {
                                Stroke::new(1.0, p.accent.gamma_multiply(0.55))
                            } else {
                                Stroke::new(1.0, p.border.gamma_multiply(if p.dark { 0.45 } else { 0.75 }))
                            };

                            let row_frame = egui::Frame::NONE
                                .fill(row_bg)
                                .stroke(row_stroke)
                                .corner_radius(8.0)
                                .inner_margin(Margin::symmetric(12, 6))
                                .show(ui, |ui| {
                                    let content_w = (row_w - 24.0).max(200.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(content_w, 28.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            // Status dot / checkmark
                                            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                            let dc = dot_rect.center();
                                            if st_done {
                                                ui.painter().circle_filled(dc, 6.5, p.tint_fill(p.emerald));
                                                ui.painter().text(dc, Align2::CENTER_CENTER, "✓", semibold(11.0), p.emerald);
                                            } else if st_current {
                                                ui.painter().circle_filled(dc, 4.5, p.accent);
                                            } else if st_unlocked {
                                                ui.painter().circle_stroke(dc, 4.0, Stroke::new(1.4, p.ink_muted));
                                            } else {
                                                ui.painter().circle_filled(dc, 2.5, p.ink_muted.gamma_multiply(0.45));
                                            }

                                            // Stage number + title
                                            let name_col = if row_focused {
                                                p.accent
                                            } else if st_unlocked {
                                                p.ink
                                            } else {
                                                p.ink_muted.gamma_multiply(0.6)
                                            };
                                            ui.label(
                                                RichText::new(format!("{}. {}", ch_idx + 1, stage.title))
                                                    .font(semibold(13.8))
                                                    .color(name_col),
                                            );
                                            if st_current && !st_done {
                                                small_pill(ui, "Current", p.accent);
                                            }

                                            // Right-aligned Play button + per-stage collectible pills
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if st_playable {
                                                    let btn_label = if active_save.is_none() {
                                                        "Start"
                                                    } else if is_revisit || st_done {
                                                        "Replay"
                                                    } else {
                                                        "Play"
                                                    };
                                                    let primary_style = !is_revisit && !st_done;
                                                    let btn = ui.add(
                                                        egui::Button::new(
                                                            RichText::new(btn_label)
                                                                .font(semibold(12.5))
                                                                .color(if primary_style || row_focused { p.on_accent } else { p.ink }),
                                                        )
                                                        .fill(if primary_style || row_focused { p.accent } else { p.surface_hi })
                                                        .stroke(if primary_style || row_focused || p.dark { Stroke::NONE } else { Stroke::new(1.0, p.border) })
                                                        .corner_radius(6.0)
                                                        .min_size(Vec2::new(66.0, 24.0)),
                                                    );
                                                    if btn.clicked() || (activate_chapter && self.chapter_focus == ch_idx) {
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
                                                } else {
                                                    ui.label(
                                                        RichText::new("Locked")
                                                            .font(body(12.0))
                                                            .color(p.ink_muted.gamma_multiply(0.55)),
                                                    );
                                                }

                                                ui.add_space(6.0);
                                                draw_stage_collectible_pills(ui, stage, sc, st_unlocked);
                                            });
                                        },
                                    );
                                });
                            if row_focused && chapter_moved {
                                ui.scroll_to_rect(row_frame.response.rect.expand(12.0), None);
                            }
                        }
                    });
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_world_card(
    ui: &mut egui::Ui,
    rect: Rect,
    world: &CampaignWorld,
    tex: Option<&TextureHandle>,
    reached: bool,
    done: usize,
    total: usize,
    counts: CollectibleCounts,
    is_expanded: bool,
    is_focused: bool,
    hovered: bool,
) {
    let pal = current();
    let p = ui.painter();
    let [ar, ag, ab] = world.accent_rgb;
    let world_accent = if reached {
        pal.adapt_accent(world.accent_rgb)
    } else {
        pal.ink_muted.gamma_multiply(0.68)
    };
    let cover_badge_accent = if reached {
        Color32::from_rgb(ar, ag, ab)
    } else {
        LILAC.gamma_multiply(0.65)
    };

    let card_fill = if !reached {
        pal.locked_card
    } else if is_expanded {
        pal.card_hi
    } else if hovered {
        pal.card_hover
    } else {
        pal.card
    };
    let border_stroke = if is_focused {
        Stroke::new(2.4, pal.accent)
    } else if is_expanded {
        Stroke::new(2.0, world_accent)
    } else if hovered {
        Stroke::new(1.4, world_accent.gamma_multiply(0.75))
    } else {
        Stroke::new(1.0, pal.border.gamma_multiply(if reached { 0.9 } else { 0.55 }))
    };

    p.rect_filled(rect, 12.0, card_fill);
    p.rect_stroke(rect, 12.0, border_stroke, StrokeKind::Inside);
    if is_focused {
        paint_focus_ring(ui, rect, 12.0);
    }

    // Top cover art area (jewel-toned dark art tile so original cover art emblems & badges stay crisp)
    let cover_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 6.0, rect.min.y + 6.0),
        Pos2::new(rect.max.x - 6.0, rect.min.y + 104.0),
    );
    paint_world_cover(p, cover_rect, world, tex, reached, 8.0);

    // Top-left World index badge (over dark cover art tile -> dark pill + bright text)
    let w_badge = Rect::from_min_size(Pos2::new(cover_rect.min.x + 6.0, cover_rect.min.y + 6.0), Vec2::new(56.0, 18.0));
    p.rect_filled(w_badge, 5.0, NIGHT.gamma_multiply(0.84));
    p.text(
        w_badge.center(),
        Align2::CENTER_CENTER,
        format!("WORLD {}", world.env),
        semibold(10.0),
        cover_badge_accent,
    );

    // Top-right status pill (over dark cover art tile -> dark pill + bright text)
    let (status_text, status_col) = if !reached {
        ("Locked".to_owned(), Color32::from_rgb(0x9a, 0x98, 0xae))
    } else if done >= total && total > 0 && counts.remaining_sum() == 0 {
        ("★ 100%".to_owned(), EMERALD)
    } else if done >= total && total > 0 {
        ("✓ Done".to_owned(), EMERALD)
    } else {
        (format!("{done}/{total}"), ACCENT)
    };
    let s_galley = p.layout_no_wrap(status_text, semibold(10.5), status_col);
    let s_w = s_galley.size().x + 12.0;
    let s_badge = Rect::from_min_size(Pos2::new(cover_rect.max.x - s_w - 6.0, cover_rect.min.y + 6.0), Vec2::new(s_w, 18.0));
    p.rect_filled(s_badge, 5.0, NIGHT.gamma_multiply(0.84));
    p.galley(
        Pos2::new(s_badge.center().x - s_galley.size().x * 0.5, s_badge.center().y - s_galley.size().y * 0.5),
        s_galley,
        status_col,
    );

    // Thin progress bar tucked right under cover art
    let bar_rect = Rect::from_min_size(Pos2::new(cover_rect.min.x, cover_rect.max.y + 5.0), Vec2::new(cover_rect.width(), 4.0));
    p.rect_filled(bar_rect, 2.0, pal.recessed);
    if reached {
        let frac = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
        if frac > 0.0 {
            let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac.max(0.06), bar_rect.height()));
            p.rect_filled(fill, 2.0, if done >= total { pal.emerald } else { world_accent });
        }
    }

    // World name (wraps up to 2 lines cleanly)
    let title_pos = Pos2::new(rect.min.x + 10.0, bar_rect.max.y + 6.0);
    let title_col = if !reached {
        pal.ink_muted.gamma_multiply(0.65)
    } else if is_focused || is_expanded {
        pal.ink
    } else {
        pal.ink.gamma_multiply(0.95)
    };
    let title_galley = p.layout(world.name.to_owned(), semibold(13.0), title_col, rect.width() - 20.0);
    p.galley(title_pos, title_galley, title_col);

    // Compact collectible summary line
    let stats_y = rect.max.y - 42.0;
    let summary = if !reached {
        "Reach this world to unlock".to_owned()
    } else {
        let mut parts = Vec::new();
        if counts.cages_total > 0 {
            parts.push(format!("C:{}/{}", counts.cages_found, counts.cages_total));
        }
        if counts.matuvus_total > 0 {
            parts.push(format!("M:{}/{}", counts.matuvus_found, counts.matuvus_total));
        }
        if counts.tribelles_total > 0 {
            parts.push(format!("T:{}/{}", counts.tribelles_found, counts.tribelles_total));
        }
        if counts.secrets_total > 0 {
            parts.push(format!("S:{}/{}", counts.secrets_found, counts.secrets_total));
        }
        parts.join(" · ")
    };
    p.text(
        Pos2::new(rect.min.x + 10.0, stats_y),
        Align2::LEFT_CENTER,
        summary,
        body(11.0),
        if reached { pal.ink_muted } else { pal.ink_muted.gamma_multiply(0.62) },
    );

    // Bottom dropdown pill bar with vector chevron (`Chapters (N)`)
    let dd_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 6.0, rect.max.y - 28.0),
        Pos2::new(rect.max.x - 6.0, rect.max.y - 6.0),
    );
    let dd_bg = if is_expanded {
        pal.tint_fill(world_accent)
    } else if pal.dark {
        pal.recessed.gamma_multiply(0.75)
    } else {
        pal.surface
    };
    p.rect_filled(dd_rect, 6.0, dd_bg);
    let dd_col = if is_expanded {
        world_accent
    } else if reached {
        pal.ink_muted
    } else {
        pal.ink_muted.gamma_multiply(0.62)
    };
    let dd_label = format!("Chapters ({})", world.playable_count());
    let dd_galley = p.layout_no_wrap(dd_label, semibold(11.5), dd_col);
    let total_w = dd_galley.size().x + 14.0;
    let start_x = dd_rect.center().x - total_w * 0.5;
    p.galley(
        Pos2::new(start_x, dd_rect.center().y - dd_galley.size().y * 0.5),
        dd_galley,
        dd_col,
    );
    let cx = start_x + total_w - 5.0;
    let cy = dd_rect.center().y;
    let tri = if is_expanded {
        vec![Pos2::new(cx - 4.0, cy + 2.0), Pos2::new(cx + 4.0, cy + 2.0), Pos2::new(cx, cy - 3.0)]
    } else {
        vec![Pos2::new(cx - 4.0, cy - 2.0), Pos2::new(cx + 4.0, cy - 2.0), Pos2::new(cx, cy + 3.0)]
    };
    p.add(egui::Shape::convex_polygon(tri, dd_col, Stroke::NONE));
}

fn paint_scroll_chevron_btn(painter: &egui::Painter, rect: Rect, left: bool, enabled: bool, hovered: bool) {
    let p = current();
    let fill = if !enabled {
        p.recessed.gamma_multiply(if p.dark { 0.35 } else { 0.65 })
    } else if hovered {
        p.surface_hi
    } else if p.dark {
        p.surface.gamma_multiply(0.85)
    } else {
        p.card
    };
    let stroke = if enabled && hovered {
        Stroke::new(1.4, p.accent)
    } else {
        Stroke::new(1.0, p.border.gamma_multiply(if enabled { 0.9 } else { 0.45 }))
    };
    painter.rect_filled(rect, 8.0, fill);
    painter.rect_stroke(rect, 8.0, stroke, StrokeKind::Inside);
    let col = if !enabled {
        p.ink_muted.gamma_multiply(0.35)
    } else if hovered {
        p.accent
    } else {
        p.ink
    };
    let c = rect.center();
    let pts = if left {
        vec![Pos2::new(c.x + 3.5, c.y - 6.0), Pos2::new(c.x - 4.5, c.y), Pos2::new(c.x + 3.5, c.y + 6.0)]
    } else {
        vec![Pos2::new(c.x - 3.5, c.y - 6.0), Pos2::new(c.x + 4.5, c.y), Pos2::new(c.x - 3.5, c.y + 6.0)]
    };
    painter.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

fn stat_chip(ui: &mut egui::Ui, label: &str, found: usize, total: usize, color: Color32) {
    let p = current();
    let complete = total > 0 && found >= total;
    let val_col = if complete { p.emerald } else if found > 0 { color } else { p.ink_muted };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
        ui.painter().circle_filled(dot_r.center(), 3.2, if complete { p.emerald } else { color });
        ui.label(RichText::new(label).font(body(12.5)).color(p.ink_muted));
        ui.label(RichText::new(format!("{found}/{total}")).font(semibold(13.0)).color(val_col));
    });
}

fn small_pill(ui: &mut egui::Ui, label: &str, color: Color32) {
    let p = current();
    egui::Frame::NONE
        .fill(p.tint_fill(color))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(label).font(semibold(11.0)).color(color));
        });
}

fn breakdown_pill(ui: &mut egui::Ui, label: &str, found: usize, total: usize, accent: Color32) {
    let p = current();
    let missing = total.saturating_sub(found);
    let (text, col) = if missing == 0 {
        (format!("{label} {found}/{total} ✓"), p.emerald)
    } else if found > 0 {
        (format!("{label} {found}/{total} ({missing} left)"), accent)
    } else {
        (format!("{label} 0/{total} ({missing} missing)"), p.ink_muted.gamma_multiply(0.85))
    };
    egui::Frame::NONE
        .fill(p.tint_fill(col))
        .stroke(Stroke::new(1.0, col.gamma_multiply(0.38)))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(semibold(11.0)).color(col));
        });
}

fn draw_stage_collectible_pills(
    ui: &mut egui::Ui,
    stage: &CampaignStage,
    sc: CollectibleCounts,
    unlocked: bool,
) {
    let p = current();
    // Remember: drawn inside a right_to_left layout, so emit in reverse order (Secrets, Tribelles, Matuvus, Cages).
    let mut drew_any = false;
    let categories: [(&str, usize, usize, Color32); 4] = [
        ("Secret", sc.secrets_found, sc.secrets_total, p.amber),
        ("Tribelle", sc.tribelles_found, sc.tribelles_total, p.violet),
        ("Matuvu", sc.matuvus_found, sc.matuvus_total, p.mint),
        ("Cage", sc.cages_found, sc.cages_total, p.amber),
    ];
    for (name, found, total, accent) in categories {
        if total == 0 {
            continue;
        }
        drew_any = true;
        let missing = total.saturating_sub(found);
        let col = if !unlocked {
            p.ink_muted.gamma_multiply(0.5)
        } else if missing == 0 {
            p.emerald
        } else if found > 0 {
            accent
        } else {
            p.ink_muted.gamma_multiply(0.82)
        };
        let plural = if total == 1 { name } else {
            match name {
                "Cage" => "Cages",
                "Matuvu" => "Matuvus",
                "Tribelle" => "Tribelles",
                "Secret" => "Secrets",
                _ => name,
            }
        };
        let label = if missing == 0 {
            format!("{plural} {found}/{total} ✓")
        } else {
            format!("{plural} {found}/{total}")
        };
        let tip = if missing == 0 {
            format!("All {total} {plural} collected in {}!", stage.title)
        } else {
            format!("{found} of {total} {plural} found ({missing} still missing in {})", stage.title)
        };
        let frame = egui::Frame::NONE
            .fill(if unlocked { p.tint_fill(col) } else { col.gamma_multiply(0.06) })
            .stroke(Stroke::new(1.0, col.gamma_multiply(if unlocked { 0.38 } else { 0.2 })))
            .corner_radius(5.0)
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(RichText::new(label).font(semibold(11.0)).color(col));
            });
        frame.response.on_hover_text(tip);
    }

    if !drew_any {
        let tag = if stage.id.starts_with("sk8_") {
            "Teensie Highway"
        } else if matches!(stage.id, "knaar_60" | "lept_15") {
            "Boss Stage"
        } else if stage.id == "sea_10" {
            "Ship Sequence"
        } else {
            "Story Stage"
        };
        ui.label(RichText::new(tag).font(body(11.5)).color(p.ink_muted.gamma_multiply(0.7)));
    }
}
