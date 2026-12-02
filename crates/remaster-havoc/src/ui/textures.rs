//! Texture viewer: browses the game's textures and is where they get reworked.
//! Any texture, or a whole folder, can be exported as PNG into the rework
//! folder; edited PNGs replace the originals (see `crate::rework`) and show up
//! here as soon as they are saved.
//!
//! Decoding runs on a worker thread; finished images are uploaded a few per frame.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

use egui::{Color32, ColorImage, TextureHandle, TextureOptions, Vec2};
use r3_data::cnt::CntArchive;
use r3_data::gf;

use super::theme::*;
use crate::data::GameData;
use crate::rework::{ExportReport, Rework};

/// A texture: (archive index, entry index).
type Item = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    item: Item,
    /// Full size for the detail pane, or a thumbnail.
    full: bool,
    /// The original even when there is a reworked version.
    original: bool,
}

struct Decoded {
    key: Key,
    result: Result<(ColorImage, Info), String>,
}

#[derive(Clone)]
struct Info {
    reworked: bool,
    width: u32,
    height: u32,
    original_format: gf::GfFormat,
    original_size: (u32, u32),
    original_levels: u32,
}

/// A list of textures in the side bar.
struct Collection {
    group: String,
    name: String,
    items: Vec<Item>,
}

/// The interface textures, listed first: (name, archive, folder; `None` = all).
const INTERFACE: [(&str, &str, Option<&str>); 5] = [
    ("menu", "tex32_1.cnt", Some("menu")),
    ("menupc", "tex32_1.cnt", Some("menupc")),
    ("texts", "tex32_1.cnt", Some("texts")),
    ("(root)", "tex32_1.cnt", Some("")),
    ("loading screens", "vignette.cnt", None),
];

struct Status {
    text: String,
    error: bool,
}

pub struct TextureViewer {
    archives: Vec<(String, Arc<CntArchive>)>,
    rework: Rework,
    collections: Vec<Collection>,
    current: usize,
    selected: Option<Item>,
    show_original: bool,
    filter: String,
    requests: Sender<Key>,
    results: Receiver<Decoded>,
    requested: HashSet<Key>,
    images: HashMap<Key, (TextureHandle, Info)>,
    errors: HashMap<Key, String>,
    /// Reworked files and their modification times, rescanned every second.
    reworked: HashMap<PathBuf, SystemTime>,
    next_scan: f64,
    export_tx: Sender<Status>,
    export_rx: Receiver<Status>,
    exporting: bool,
    status: Option<Status>,
}

impl TextureViewer {
    pub fn new(data: &GameData, rework: Rework) -> Self {
        let archives = data.archives.clone();
        let collections = collections(&archives);
        let (requests, worker_rx) = channel::<Key>();
        let (worker_tx, results) = channel::<Decoded>();
        let (worker_archives, worker_rework) = (archives.clone(), rework.clone());
        std::thread::Builder::new()
            .name("texture-decoder".into())
            .spawn(move || {
                for key in worker_rx {
                    let result = load(&worker_archives, &worker_rework, key);
                    if worker_tx.send(Decoded { key, result }).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn texture decoder");
        let (export_tx, export_rx) = channel();
        Self {
            archives,
            rework,
            collections,
            current: 0,
            selected: None,
            show_original: false,
            filter: String::new(),
            requests,
            results,
            requested: HashSet::new(),
            images: HashMap::new(),
            errors: HashMap::new(),
            reworked: HashMap::new(),
            next_scan: 0.0,
            export_tx,
            export_rx,
            exporting: false,
            status: None,
        }
    }

    /// Selects a folder by name, or a texture by its archive path (`menu/mnu_opti.gf`).
    pub fn select(&mut self, path: &str) {
        if let Some(ci) = self.collections.iter().position(|c| c.name == path) {
            self.current = ci;
            self.selected = None;
            return;
        }
        for (ci, c) in self.collections.iter().enumerate() {
            if let Some(&item) = c.items.iter().find(|&&(a, e)| self.archives[a].1.entries()[e].path.eq_ignore_ascii_case(path)) {
                self.current = ci;
                self.selected = Some(item);
                return;
            }
        }
    }

    fn rework_path(&self, (a, e): Item) -> PathBuf {
        self.rework.path_for(&self.archives[a].0, &self.archives[a].1.entries()[e].path)
    }

    fn is_reworked(&self, item: Item) -> bool {
        self.reworked.contains_key(&self.rework_path(item))
    }

    fn request(&mut self, key: Key) {
        if self.requested.insert(key) {
            let _ = self.requests.send(key);
        }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for _ in 0..24 {
            let Ok(d) = self.results.try_recv() else { break };
            match d.result {
                Ok((image, info)) => {
                    let name = format!("tex-{:?}", d.key);
                    let handle = ctx.load_texture(name, image, TextureOptions::LINEAR);
                    self.errors.remove(&d.key);
                    self.images.insert(d.key, (handle, info));
                }
                Err(e) => {
                    self.images.remove(&d.key);
                    self.errors.insert(d.key, e);
                }
            }
        }
        if self.requested.len() > self.images.len() + self.errors.len() {
            ctx.request_repaint();
        }
        while let Ok(status) = self.export_rx.try_recv() {
            self.exporting = false;
            self.status = Some(status);
            self.next_scan = 0.0;
        }
    }

    /// Picks up reworked files that were added, changed or removed.
    fn rescan(&mut self) {
        let scan = self.rework.scan();
        if scan == self.reworked {
            return;
        }
        let changed: HashSet<PathBuf> = scan
            .iter()
            .filter(|(p, t)| self.reworked.get(*p) != Some(t))
            .map(|(p, _)| p.clone())
            .chain(self.reworked.keys().filter(|p| !scan.contains_key(*p)).cloned())
            .collect();
        let stale: Vec<Key> = self
            .requested
            .iter()
            .filter(|k| !k.original && changed.contains(&self.rework_path(k.item)))
            .copied()
            .collect();
        for key in stale {
            // dropped from `requested` so it is decoded again; the old image
            // stays on screen until the new one arrives
            self.requested.remove(&key);
        }
        self.reworked = scan;
    }

    fn export(&mut self, items: Vec<Item>) {
        let (archives, rework, tx) = (self.archives.clone(), self.rework.clone(), self.export_tx.clone());
        let target = match items.as_slice() {
            [one] => self.rework_path(*one).parent().map(Path::to_path_buf).unwrap_or_default(),
            _ => self.rework.root().to_path_buf(),
        };
        self.exporting = true;
        self.status = Some(Status { text: format!("Exporting {} textures…", items.len()), error: false });
        std::thread::spawn(move || {
            let mut report = ExportReport::default();
            for (a, e) in items {
                rework.export_originals(&archives[a].0, &archives[a].1, [e], &mut report);
            }
            let mut text = match report.written {
                0 => "Nothing new to export.".to_owned(),
                1 => format!("Exported 1 texture to {}.", pretty_path(&target)),
                n => format!("Exported {n} textures to {}.", pretty_path(&target)),
            };
            if report.kept > 0 {
                text += &format!(" {} already in the rework folder, left as they are.", report.kept);
            }
            if let Some(first) = report.failed.first() {
                text += &format!(" {} failed: {first}", report.failed.len());
            }
            let _ = tx.send(Status { text, error: !report.failed.is_empty() });
        });
    }

    fn open_folder(&mut self, dir: &Path) {
        if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| open_in_file_manager(dir)) {
            self.status = Some(Status { text: format!("Could not open {}: {e}", pretty_path(dir)), error: true });
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        let now = ui.input(|i| i.time);
        if now >= self.next_scan {
            self.rescan();
            self.next_scan = now + 1.0;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        let visible = self.visible_items();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Textures").font(display(40.0)));
            ui.add_space(24.0);
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter by name").desired_width(260.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Open rework folder").clicked() {
                    let root = self.rework.root().to_path_buf();
                    self.open_folder(&root);
                }
                let count = if visible.len() == 1 { "1 texture".to_owned() } else { format!("{} textures", visible.len()) };
                let button = egui::Button::new(format!("Export {count} for rework"));
                if ui.add_enabled(!self.exporting && !visible.is_empty(), button).clicked() {
                    self.export(visible.clone());
                }
            });
        });
        let (text, color) = match &self.status {
            Some(s) => (s.text.clone(), if s.error { BERRY } else { ACCENT }),
            None => (format!("Reworked textures replace the originals. Rework folder: {}", pretty_path(self.rework.root())), LILAC),
        };
        ui.label(egui::RichText::new(text).color(color).font(body(14.0)));
        ui.add_space(8.0);

        // three columns in fixed rects: collections | thumbnails | details
        let area = ui.available_rect_before_wrap();
        let list_w = 250.0;
        let detail_w = if self.selected.is_some() { 420.0 } else { 0.0 };
        let gap = 24.0;
        let list = egui::Rect::from_min_size(area.min, Vec2::new(list_w, area.height()));
        let grid_right = area.max.x - if detail_w > 0.0 { detail_w + gap } else { 0.0 };
        let grid = egui::Rect::from_min_max(egui::pos2(list.max.x + gap, area.min.y), egui::pos2(grid_right, area.max.y));
        let detail = egui::Rect::from_min_max(egui::pos2(grid_right + gap, area.min.y), area.max);
        let column = |r: egui::Rect| egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min));

        ui.scope_builder(column(list), |ui| self.collection_list(ui, list_w));
        ui.scope_builder(column(grid), |ui| self.grid(ui, &visible));
        if let Some(sel) = self.selected {
            ui.scope_builder(column(detail), |ui| self.detail(ui, sel));
        }
        ui.advance_cursor_after_rect(area);
    }

    /// Items of the current collection that match the filter.
    fn visible_items(&self) -> Vec<Item> {
        let filter = self.filter.to_lowercase();
        self.collections[self.current]
            .items
            .iter()
            .copied()
            .filter(|&(a, e)| filter.is_empty() || self.archives[a].1.entries()[e].name().to_lowercase().contains(&filter))
            .collect()
    }

    fn collection_list(&mut self, ui: &mut egui::Ui, width: f32) {
        let mut clicked = None;
        egui::ScrollArea::vertical().id_salt("collections").show(ui, |ui| {
            ui.set_width(width - 12.0);
            let mut group = None;
            for (ci, c) in self.collections.iter().enumerate() {
                if group != Some(&c.group) {
                    if group.is_some() {
                        ui.add_space(10.0);
                    }
                    ui.label(egui::RichText::new(&c.group).font(semibold(15.0)).color(LILAC));
                    group = Some(&c.group);
                }
                let text = egui::RichText::new(format!("{}  {}", c.name, c.items.len()))
                    .color(if ci == self.current { ACCENT } else { MIST });
                if ui.add(egui::Button::new(text).frame(false)).clicked() {
                    clicked = Some(ci);
                }
            }
        });
        if let Some(ci) = clicked {
            self.current = ci;
            self.selected = None;
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, items: &[Item]) {
        let cell = 132.0;
        let cols = ((ui.available_width() / (cell + 12.0)) as usize).max(1);
        let rows = items.len().div_ceil(cols);
        egui::ScrollArea::vertical().id_salt("grid").show_rows(ui, cell + 34.0, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for &item in items.iter().skip(row * cols).take(cols) {
                        self.tile(ui, item, cell);
                    }
                });
                ui.add_space(4.0);
            }
        });
    }

    fn tile(&mut self, ui: &mut egui::Ui, item: Item, cell: f32) {
        let key = Key { item, full: false, original: false };
        self.request(key);
        let selected = self.selected == Some(item);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(cell, cell + 22.0), egui::Sense::click());
        let img_rect = egui::Rect::from_min_size(rect.min, Vec2::splat(cell));
        let bg = if selected { ACCENT } else if resp.hovered() { DUSK_HI } else { DUSK };
        let painter = ui.painter();
        painter.rect_filled(img_rect, 10.0, bg);
        if let Some((tex, info)) = self.images.get(&key) {
            let r = fit(img_rect.shrink(6.0), info.width, info.height);
            checker(painter, r);
            painter.image(tex.id(), r, full_uv(), Color32::WHITE);
        } else if self.errors.contains_key(&key) {
            painter.text(img_rect.center(), egui::Align2::CENTER_CENTER, "!", display(30.0), BERRY);
        }
        if self.is_reworked(item) {
            let badge = egui::Rect::from_min_size(img_rect.min + Vec2::new(8.0, 8.0), Vec2::new(66.0, 20.0));
            painter.rect_filled(badge, 10.0, ACCENT);
            painter.text(badge.center(), egui::Align2::CENTER_CENTER, "reworked", semibold(12.0), NIGHT);
        }
        let name = self.archives[item.0].1.entries()[item.1].name();
        painter.text(
            egui::pos2(rect.min.x + 2.0, img_rect.max.y + 4.0),
            egui::Align2::LEFT_TOP,
            truncate(name.strip_suffix(".gf").unwrap_or(name), 17),
            body(13.0),
            if selected { ACCENT } else { LILAC },
        );
        if resp.clicked() {
            self.selected = if selected { None } else { Some(item) };
        }
    }

    fn detail(&mut self, ui: &mut egui::Ui, item: Item) {
        let entry = self.archives[item.0].1.entries()[item.1].clone();
        let reworked = self.is_reworked(item);
        let rework_path = self.rework_path(item);
        ui.label(egui::RichText::new(entry.name()).font(display(28.0)));
        ui.label(egui::RichText::new(&entry.path).color(LILAC).font(body(14.0)));
        ui.add_space(6.0);
        if reworked {
            let mut original = self.show_original;
            segmented(ui, &mut original, &[("Reworked", false), ("Original", true)]);
            self.show_original = original;
            ui.add_space(6.0);
        }
        let key = Key { item, full: true, original: reworked && self.show_original };
        self.request(key);
        match (self.images.get(&key), self.errors.get(&key)) {
            (Some((tex, info)), _) => {
                // fit the image into the pane, leaving room for the facts below it
                let top_left = ui.cursor().min;
                let bounds = egui::Rect::from_min_size(
                    top_left,
                    Vec2::new(ui.available_width(), (ui.available_height() - 150.0).max(120.0)),
                );
                let r = fit(bounds, info.width, info.height);
                let r = r.translate(top_left - r.min);
                ui.allocate_rect(r, egui::Sense::hover());
                checker(ui.painter(), r);
                ui.painter().image(tex.id(), r, full_uv(), Color32::WHITE);
                ui.add_space(8.0);
                let (ow, oh) = info.original_size;
                if info.reworked {
                    ui.label(format!("{} × {}, reworked", info.width, info.height));
                    ui.label(egui::RichText::new(format!("Original {ow} × {oh}")).color(LILAC));
                } else {
                    ui.label(format!("{ow} × {oh}"));
                    let format = match info.original_format {
                        gf::GfFormat::Rgb888 => "24-bit colour",
                        gf::GfFormat::Argb8888 => "32-bit colour with alpha",
                        gf::GfFormat::Rgb565 => "16-bit colour",
                        gf::GfFormat::Argb4444 => "16-bit colour with alpha",
                    };
                    ui.label(egui::RichText::new(format!("{format}, {} mip levels", info.original_levels)).color(LILAC));
                }
            }
            (None, Some(e)) => {
                ui.colored_label(BERRY, e);
            }
            _ => {
                ui.label(egui::RichText::new("Decoding…").color(LILAC));
            }
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if !reworked && ui.add_enabled(!self.exporting, egui::Button::new("Export for rework")).clicked() {
                self.export(vec![item]);
            }
            if ui.button("Open folder").clicked() {
                let dir = rework_path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.open_folder(&dir);
            }
        });
        let shown = rework_path.strip_prefix(self.rework.root()).unwrap_or(&rework_path);
        ui.label(egui::RichText::new(format!("Rework file: {}", shown.display())).color(LILAC).font(body(13.0)));
    }
}

/// Side bar: the interface textures first, then every folder of each tex32 archive.
fn collections(archives: &[(String, Arc<CntArchive>)]) -> Vec<Collection> {
    let mut out = Vec::new();
    for (name, archive, folder) in INTERFACE {
        let Some(a) = archives.iter().position(|(n, _)| n == archive) else { continue };
        let items: Vec<Item> = archives[a]
            .1
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| folder.is_none_or(|f| e.dir() == f))
            .map(|(i, _)| (a, i))
            .collect();
        if !items.is_empty() {
            out.push(Collection { group: "Interface".into(), name: name.into(), items });
        }
    }
    for (a, (name, archive)) in archives.iter().enumerate() {
        if !name.starts_with("tex32") {
            continue;
        }
        let mut folders: BTreeMap<&str, Vec<Item>> = BTreeMap::new();
        for (i, e) in archive.entries().iter().enumerate() {
            folders.entry(e.dir()).or_default().push((a, i));
        }
        for (folder, items) in folders {
            let folder = if folder.is_empty() { "(root)" } else { folder };
            out.push(Collection { group: name.clone(), name: folder.into(), items });
        }
    }
    out
}

/// Loads a texture for display: the reworked version when there is one (unless
/// the original is asked for), else the original. Thumbnails are at most 128 px.
fn load(archives: &[(String, Arc<CntArchive>)], rework: &Rework, key: Key) -> Result<(ColorImage, Info), String> {
    let (name, archive) = &archives[key.item.0];
    let entry = &archive.entries()[key.item.1];
    let raw = archive.read(entry).map_err(|e| e.to_string())?;
    if !key.original {
        if let Some(image) = rework.load(name, &entry.path) {
            let image = image?;
            let (format, w, h, levels) = gf::peek(&raw).map_err(|e| e.to_string())?;
            let info = Info {
                reworked: true,
                width: image.width,
                height: image.height,
                original_format: format,
                original_size: (w, h),
                original_levels: levels,
            };
            return Ok((shrink_to(&image, if key.full { 2048 } else { 128 }), info));
        }
    }
    let tex = gf::decode(&raw).map_err(|e| e.to_string())?;
    let info = Info {
        reworked: false,
        width: tex.width(),
        height: tex.height(),
        original_format: tex.format,
        original_size: (tex.width(), tex.height()),
        original_levels: tex.mips.len() as u32,
    };
    let image = if key.full {
        shrink_to(&tex.mips[0], 2048)
    } else {
        let mip = tex.mips.iter().find(|m| m.width <= 128 && m.height <= 128).unwrap_or(&tex.mips[0]);
        shrink_to(mip, 128)
    };
    Ok((image, info))
}

/// The image as an egui image, box-filtered down by a whole factor if it is
/// larger than `max` pixels on a side.
fn shrink_to(img: &gf::Image, max: u32) -> ColorImage {
    let f = img.width.max(img.height).div_ceil(max).max(1);
    if f == 1 {
        return ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba);
    }
    let (w, h) = ((img.width / f).max(1), (img.height / f).max(1));
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            let mut n = 0;
            for sy in (y * f)..((y + 1) * f).min(img.height) {
                for sx in (x * f)..((x + 1) * f).min(img.width) {
                    let p = ((sy * img.width + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += img.rgba[p + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &out)
}

/// The largest rect with the image's aspect ratio inside `bounds`, centred.
fn fit(bounds: egui::Rect, width: u32, height: u32) -> egui::Rect {
    let aspect = width as f32 / height.max(1) as f32;
    let size = if bounds.width() / aspect <= bounds.height() {
        Vec2::new(bounds.width(), bounds.width() / aspect)
    } else {
        Vec2::new(bounds.height() * aspect, bounds.height())
    };
    egui::Rect::from_center_size(bounds.center(), size)
}

fn full_uv() -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
}

/// Checkerboard behind transparent images.
fn checker(painter: &egui::Painter, rect: egui::Rect) {
    let n = 8.0;
    let step = (rect.width().max(rect.height()) / n).max(6.0);
    painter.rect_filled(rect, 0.0, Color32::from_gray(70));
    let mut y = rect.min.y;
    let mut row = 0;
    while y < rect.max.y {
        let mut x = rect.min.x + if row % 2 == 0 { 0.0 } else { step };
        while x < rect.max.x {
            let r = egui::Rect::from_min_max(egui::pos2(x, y), egui::pos2((x + step).min(rect.max.x), (y + step).min(rect.max.y)));
            painter.rect_filled(r, 0.0, Color32::from_gray(95));
            x += step * 2.0;
        }
        y += step;
        row += 1;
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_owned() } else { s.chars().take(n - 1).chain(['…']).collect() }
}

/// A path for display, with the home folder shortened to `~`.
pub fn pretty_path(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// Opens a folder in the desktop's file manager.
pub fn open_in_file_manager(dir: &Path) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(dir).spawn()?;
    // reap it when it exits
    std::thread::spawn(move || child.wait());
    Ok(())
}
