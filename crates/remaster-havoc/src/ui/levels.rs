//! Level browser: the game's levels in their order, what each one holds (its
//! scene graph: worlds, sectors, characters, static geometry), and the details
//! of any object in it. It grows into the debug menu's level select once
//! levels can be played.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{RichText, Vec2};
use r3_data::level::memory::FileId;
use r3_data::level::scene::{Node, NodeId, NodeKind};
use r3_data::level::Level;

use super::theme::*;
use crate::data::GameData;
use crate::i18n::t;
use crate::settings::Language;

struct Loaded {
    name: String,
    result: Result<Level, String>,
    took: Duration,
}

pub struct LevelBrowser {
    dir: PathBuf,
    levels: Vec<String>,
    filter: String,
    node_filter: String,
    loaded: Option<Loaded>,
    selected: Option<NodeId>,
    /// Scroll the tree to the selected node once.
    reveal: bool,
}

impl LevelBrowser {
    pub fn new(data: &GameData) -> Self {
        Self {
            dir: data.dir.clone(),
            levels: data.levels.clone(),
            filter: String::new(),
            node_filter: String::new(),
            loaded: None,
            selected: None,
            reveal: false,
        }
    }

    /// Loads a level by name (any case), and with `level/object` selects
    /// the first object of that name.
    pub fn select(&mut self, what: &str) {
        let (name, object) = what.split_once('/').map_or((what, None), |(l, o)| (l, Some(o)));
        if let Some(level) = self.levels.iter().find(|l| l.eq_ignore_ascii_case(name)).cloned() {
            self.load(&level);
        }
        if let (Some(object), Some(Loaded { result: Ok(level), .. })) = (object, &self.loaded) {
            self.selected = (0..level.scene.nodes.len()).find(|&id| node_title(level, id, Language::English).eq_ignore_ascii_case(object));
            self.reveal = true;
        }
    }

    fn load(&mut self, name: &str) {
        let start = Instant::now();
        let result = Level::load(&self.dir, name).map_err(|e| e.to_string());
        if let Err(e) = &result {
            log::warn!("{name}: {e}");
        }
        self.loaded = Some(Loaded { name: name.to_owned(), result, took: start.elapsed() });
        self.selected = None;
    }

    /// Returns a level to show in 3D, when asked for.
    pub fn show(&mut self, ui: &mut egui::Ui, lang: Language) -> Option<String> {
        let p = current();
        let mut view = None;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t(lang, "Levels", "Niveaux", "Niveles", "Livelli", "Level"))
                    .font(display(40.0))
                    .color(p.ink),
            );
            ui.add_space(24.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(t(lang, "Filter levels", "Filtrer les niveaux", "Filtrar niveles", "Filtra livelli", "Level filtern"))
                    .desired_width(200.0),
            );
            if let Some(Loaded { name, result: Ok(_), .. }) = &self.loaded {
                ui.add_space(16.0);
                if primary_button(ui, t(lang, "View in 3D", "Voir en 3D", "Ver en 3D", "Apri in 3D", "In 3D ansehen")).clicked() {
                    view = Some(name.clone());
                }
            }
        });
        let note = match &self.loaded {
            Some(Loaded { name, result: Ok(_), took }) => {
                let ms = took.as_millis();
                let msg = match lang {
                    Language::English => format!("{name} loaded in {ms} ms — open in 3D to fly around freely, or press P inside to play in sandbox mode (campaign saves untouched)."),
                    Language::French => format!("{name} chargé en {ms} ms — ouvrez en 3D pour voler librement, ou appuyez sur P en mode bac à sable (sauvegardes intactes)."),
                    Language::Spanish => format!("{name} cargado en {ms} ms — ábrelo en 3D para volar libremente o pulsa P para jugar en modo libre (tus partidas no se modifican)."),
                    Language::Italian => format!("{name} caricato in {ms} ms — apri in 3D per volare liberamente o premi P per giocare in modalità sandbox (salvataggi intatti)."),
                    Language::German => format!("{name} in {ms} ms geladen — in 3D öffnen zum freien Fliegen oder P drücken für den Sandbox-Modus (Spielstände bleiben unberührt)."),
                };
                (msg, p.ink_muted)
            }
            Some(Loaded { name, result: Err(e), .. }) => {
                let msg = match lang {
                    Language::English => format!("{name} could not be loaded: {e}"),
                    Language::French => format!("Impossible de charger {name} : {e}"),
                    Language::Spanish => format!("No se pudo cargar {name}: {e}"),
                    Language::Italian => format!("Impossibile caricare {name}: {e}"),
                    Language::German => format!("{name} konnte nicht geladen werden: {e}"),
                };
                (msg, p.berry)
            }
            None => (
                t(
                    lang,
                    "Select any stage to inspect its scene graph or open it in 3D sandbox mode.",
                    "Sélectionnez un niveau pour inspecter son graphe de scène ou l'ouvrir en mode bac à sable 3D.",
                    "Selecciona cualquier fase para inspeccionar su grafo de escena o abrirla en modo libre 3D.",
                    "Seleziona un livello per ispezionare il grafo della scena o aprirlo in modalità sandbox 3D.",
                    "Wähle einen Abschnitt, um seinen Szenengraphen zu untersuchen oder ihn im 3D-Sandbox-Modus zu öffnen.",
                )
                .to_owned(),
                p.ink_muted,
            ),
        };
        ui.label(RichText::new(note.0).color(note.1).font(body(14.0)));
        ui.add_space(8.0);

        // three columns: levels | scene graph | details
        let area = ui.available_rect_before_wrap();
        let (list_w, detail_w, gap) = (200.0, 400.0, 24.0);
        let list = egui::Rect::from_min_size(area.min, Vec2::new(list_w, area.height()));
        let tree = egui::Rect::from_min_max(egui::pos2(list.max.x + gap, area.min.y), egui::pos2(area.max.x - detail_w - gap, area.max.y));
        let detail = egui::Rect::from_min_max(egui::pos2(tree.max.x + gap, area.min.y), area.max);
        let column = |r: egui::Rect| egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min));

        ui.scope_builder(column(list), |ui| self.level_list(ui, list_w, lang));
        ui.scope_builder(column(tree), |ui| self.tree(ui, lang));
        ui.scope_builder(column(detail), |ui| self.detail(ui, lang));
        ui.advance_cursor_after_rect(area);
        view
    }

    fn level_list(&mut self, ui: &mut egui::Ui, width: f32, lang: Language) {
        let p = current();
        let filter = self.filter.to_lowercase();
        let current_name = self.loaded.as_ref().map(|l| l.name.clone());
        let mut clicked = None;
        egui::ScrollArea::vertical().id_salt("levels").show(ui, |ui| {
            ui.set_width(width - 12.0);
            compact(ui);
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    t(lang, "In the game's order", "Ordre du jeu", "Orden del juego", "Ordine di gioco", "Spielreihenfolge"),
                    self.levels.len()
                ))
                .font(semibold(15.0))
                .color(p.ink_muted),
            );
            for name in self.levels.iter().filter(|n| filter.is_empty() || n.to_lowercase().contains(&filter)) {
                let active = current_name.as_deref() == Some(name.as_str());
                let text = RichText::new(name).color(if active { p.accent } else { p.ink });
                if ui.add(egui::Button::new(text).frame(false)).clicked() && !active {
                    clicked = Some(name.clone());
                }
            }
        });
        if let Some(name) = clicked {
            self.load(&name);
        }
    }

    fn tree(&mut self, ui: &mut egui::Ui, lang: Language) {
        let p = current();
        let Some(Loaded { result: Ok(level), .. }) = &self.loaded else { return };
        let scene = &level.scene;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t(lang, "Scene", "Scène", "Escena", "Scena", "Szene"))
                    .font(semibold(22.0))
                    .color(p.ink),
            );
            ui.add_space(12.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.node_filter)
                    .hint_text(t(lang, "Find objects", "Rechercher des objets", "Buscar objetos", "Cerca oggetti", "Objekte suchen"))
                    .desired_width(220.0),
            );
        });
        ui.add_space(6.0);
        let mut select = None;
        let filter = self.node_filter.to_lowercase();
        let reveal = std::mem::take(&mut self.reveal);
        let path_to_selected: Vec<NodeId> = self.selected.map(|s| ancestors(scene, s)).unwrap_or_default();
        egui::ScrollArea::both().id_salt(("scene", &level.name)).auto_shrink([false, false]).show(ui, |ui| {
            compact(ui);
            if !filter.is_empty() {
                // a flat list of matches
                let mut any = false;
                for (id, node) in scene.nodes.iter().enumerate() {
                    if node.title().to_lowercase().contains(&filter) {
                        any = true;
                        if node_row(ui, level, id, self.selected == Some(id), reveal, lang) {
                            select = Some(id);
                        }
                    }
                }
                if !any {
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Nothing by that name.",
                            "Aucun objet de ce nom.",
                            "Nada con ese nombre.",
                            "Nessun risultato.",
                            "Nichts unter diesem Namen.",
                        ))
                        .color(p.ink_muted),
                    );
                }
                return;
            }
            let r = scene.roots;
            let tops = [r.actual_world, r.transit_dynamic_world, r.dynamic_world, r.inactive_dynamic_world, r.father_sector];
            let mut shown = Vec::new();
            for root in tops.into_iter().flatten() {
                if scene.nodes[root].parent.is_none() && !shown.contains(&root) {
                    shown.push(root);
                    subtree(ui, level, root, 0, self.selected, &path_to_selected, reveal, lang, &mut select);
                }
            }
        });
        if let Some(id) = select {
            self.selected = Some(id);
        }
    }

    fn detail(&mut self, ui: &mut egui::Ui, lang: Language) {
        let Some(Loaded { result: Ok(level), .. }) = &self.loaded else { return };
        egui::ScrollArea::vertical().id_salt("level detail").show(ui, |ui| {
            ui.set_width(ui.available_width());
            match self.selected {
                Some(id) => {
                    if let Some(parent) = node_detail(ui, level, id, lang) {
                        self.selected = Some(parent);
                        self.reveal = true;
                    }
                }
                None => level_summary(ui, level, lang),
            }
        });
    }
}

/// Tighter rows for long lists.
fn compact(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.spacing_mut().button_padding.y = 1.0;
    ui.spacing_mut().interact_size.y = 22.0;
}

fn node_kind_label(kind: NodeKind, lang: Language) -> &'static str {
    match kind {
        NodeKind::World => t(lang, "World", "Monde", "Mundo", "Mondo", "Welt"),
        NodeKind::Character => t(lang, "Character", "Personnage", "Personaje", "Personaggio", "Charakter"),
        NodeKind::Sector => t(lang, "Sector", "Secteur", "Sector", "Settore", "Sektor"),
        NodeKind::PhysicalObject => t(lang, "Physical object", "Objet physique", "Objeto físico", "Oggetto fisico", "Physisches Objekt"),
        NodeKind::Ipo | NodeKind::Ipo2 => t(lang, "Static geometry", "Géométrie statique", "Geometría estática", "Geometria statica", "Statische Geometrie"),
        NodeKind::GeometricObject => t(lang, "Geometric object", "Objet géométrique", "Objeto geométrico", "Oggetto geometrico", "Geometrisches Objekt"),
        NodeKind::Shadow => t(lang, "Shadow", "Ombre", "Sombra", "Ombra", "Schatten"),
        NodeKind::Unknown(_) => t(lang, "Unknown", "Inconnu", "Desconocido", "Sconosciuto", "Unbekannt"),
    }
}

/// Names for the roots the level header points at.
fn root_label(level: &Level, id: NodeId, lang: Language) -> Option<&'static str> {
    let r = level.scene.roots;
    [
        (r.actual_world, t(lang, "Actual world", "Monde actif", "Mundo actual", "Mondo attuale", "Aktuelle Welt")),
        (
            r.dynamic_world,
            t(
                lang,
                "Dynamic world · active characters",
                "Monde dynamique · personnages actifs",
                "Mundo dinámico · personajes activos",
                "Mondo dinamico · personaggi attivi",
                "Dynamische Welt · aktive Charaktere",
            ),
        ),
        (
            r.inactive_dynamic_world,
            t(
                lang,
                "Inactive dynamic world",
                "Monde dynamique inactif",
                "Mundo dinámico inactivo",
                "Mondo dinamico inattivo",
                "Inaktive dynamische Welt",
            ),
        ),
        (
            r.transit_dynamic_world,
            t(
                lang,
                "Characters from the fix",
                "Personnages du fix",
                "Personajes del fix",
                "Personaggi dal fix",
                "Charaktere aus fix.lvl",
            ),
        ),
        (
            r.father_sector,
            t(
                lang,
                "Father sector · static geometry by sector",
                "Secteur père · géométrie statique par secteur",
                "Sector padre · geometría estática por sector",
                "Settore padre · geometria statica per settore",
                "Hauptsektor · statische Geometrie pro Sektor",
            ),
        ),
    ]
    .into_iter()
    .find(|(n, _)| *n == Some(id))
    .map(|(_, label)| label)
}

fn node_title(level: &Level, id: NodeId, lang: Language) -> String {
    if let Some(label) = root_label(level, id, lang) {
        return label.to_owned();
    }
    let node = &level.scene.nodes[id];
    let title = node.title();
    // unnamed nodes (sectors, most worlds) are numbered within their parent
    match node.parent {
        Some(p) if title == node.kind.label() => {
            let n = level.scene.nodes[p].children.iter().position(|&c| c == id).map_or(0, |i| i + 1);
            format!("{} {n}", node_kind_label(node.kind, lang))
        }
        _ => title,
    }
}

/// A short tag after the title: the type, and the family for characters.
fn node_tag(node: &Node, lang: Language) -> String {
    match (&node.kind, &node.character) {
        (NodeKind::Character, Some(c)) => {
            let ch = t(lang, "character", "personnage", "personaje", "personaggio", "Charakter");
            match &c.family {
                Some(f) => format!("{ch} · {f}"),
                None => ch.to_owned(),
            }
        }
        (NodeKind::World | NodeKind::Sector, _) => String::new(),
        (kind, _) => node_kind_label(*kind, lang).to_lowercase(),
    }
}

/// One selectable row; returns whether it was clicked.
fn node_row(ui: &mut egui::Ui, level: &Level, id: NodeId, selected: bool, reveal: bool, lang: Language) -> bool {
    let p = current();
    let node = &level.scene.nodes[id];
    let title = node_title(level, id, lang);
    let color = if selected {
        p.accent
    } else if node.is_hidden() {
        p.ink_muted
    } else {
        p.ink
    };
    let mut clicked = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::Button::new(RichText::new(title).color(color)).frame(false));
        if selected && reveal {
            r.scroll_to_me(Some(egui::Align::Center));
        }
        clicked = r.clicked();
        let tag = node_tag(node, lang);
        if !tag.is_empty() {
            ui.label(RichText::new(tag).color(p.ink_muted).font(body(13.0)));
        }
    });
    clicked
}

#[allow(clippy::too_many_arguments)]
fn subtree(
    ui: &mut egui::Ui,
    level: &Level,
    id: NodeId,
    depth: usize,
    selected: Option<NodeId>,
    path: &[NodeId],
    reveal: bool,
    lang: Language,
    select: &mut Option<NodeId>,
) {
    let node = &level.scene.nodes[id];
    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
            if node_row(ui, level, id, selected == Some(id), reveal, lang) {
                *select = Some(id);
            }
        });
        return;
    }
    let key = ui.make_persistent_id(("node", &level.name, id));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), key, depth < 2);
    if reveal && path.contains(&id) {
        state.set_open(true);
    }
    state
        .show_header(ui, |ui| {
            let p = current();
            if node_row(ui, level, id, selected == Some(id), reveal, lang) {
                *select = Some(id);
            }
            ui.label(RichText::new(node.children.len().to_string()).color(p.ink_muted.gamma_multiply(0.8)).font(body(13.0)));
        })
        .body(|ui| {
            for &child in &node.children {
                subtree(ui, level, child, depth + 1, selected, path, reveal, lang, select);
            }
        });
}

fn ancestors(scene: &r3_data::level::scene::Scene, id: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut at = scene.nodes[id].parent;
    while let Some(p) = at {
        if out.contains(&p) {
            break;
        }
        out.push(p);
        at = scene.nodes[p].parent;
    }
    out
}

fn fact(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
    let p = current();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).color(p.ink_muted));
        ui.label(RichText::new(value.into()).color(p.ink));
    });
}

/// Details of one object; returns the parent when its link was clicked.
fn node_detail(ui: &mut egui::Ui, level: &Level, id: NodeId, lang: Language) -> Option<NodeId> {
    let p = current();
    let node = &level.scene.nodes[id];
    let mut go_parent = None;
    ui.label(RichText::new(node_title(level, id, lang)).font(display(30.0)).color(p.ink));
    ui.label(RichText::new(node_kind_label(node.kind, lang)).color(p.accent).font(semibold(16.0)));
    ui.add_space(10.0);
    let yes_s = t(lang, "yes", "oui", "sí", "sì", "ja");
    let none_s = t(lang, "none", "aucun", "ninguno", "nessuno", "keine");
    if let Some(c) = &node.character {
        let name = |n: &Option<String>| n.clone().unwrap_or_else(|| "—".to_owned());
        fact(ui, t(lang, "Family", "Famille", "Familia", "Famiglia", "Familie"), name(&c.family));
        fact(ui, t(lang, "Model", "Modèle", "Modelo", "Modello", "Modell"), name(&c.model));
        fact(ui, t(lang, "Instance", "Instance", "Instancia", "Istanza", "Instanz"), name(&c.instance));
        if let Some(f) = level.families.iter().find(|f| f.index == c.family_index) {
            fact(ui, t(lang, "Family states", "États de famille", "Estados de familia", "Stati famiglia", "Familienzustände"), f.states.to_string());
            fact(ui, t(lang, "Animation bank", "Banque d'animations", "Banco de animaciones", "Banca animazioni", "Animationsbank"), f.animation_bank.to_string());
        }
        fact(ui, t(lang, "Behaviour (AI)", "Comportement (IA)", "Comportamiento (IA)", "Comportamento (IA)", "Verhalten (KI)"), if c.brain.is_some() { yes_s } else { none_s });
        fact(ui, t(lang, "Physics", "Physique", "Física", "Fisica", "Physik"), if c.dynamics.is_some() { yes_s } else { none_s });
    }
    if let Some(name) = node.name.as_ref().filter(|n| !n.is_empty()) {
        fact(ui, t(lang, "Name", "Nom", "Nombre", "Nome", "Name"), name.clone());
    }
    if let Some(tr) = node.transform {
        let [x, y, z] = tr.position();
        fact(ui, t(lang, "Position", "Position", "Posición", "Posizione", "Position"), format!("{x:.2}, {y:.2}, {z:.2}"));
    }
    // characters from the fix get their place from the level
    if let Some((_, tr)) = level.header.fix_character_placements.iter().find(|(p, _)| *p == node.at) {
        let [x, y, z] = tr.position();
        fact(
            ui,
            t(lang, "Placed in this level at", "Placé dans ce niveau en", "Ubicado en este nivel en", "Posizionato in questo livello a", "In diesem Level platziert bei"),
            format!("{x:.2}, {y:.2}, {z:.2}"),
        );
    }
    if node.is_hidden() {
        fact(
            ui,
            t(lang, "Visibility", "Visibilité", "Visibilidad", "Visibilità", "Sichtbarkeit"),
            t(lang, "hidden", "masqué", "oculto", "nascosto", "versteckt"),
        );
    }
    fact(ui, t(lang, "Children", "Enfants", "Hijos", "Figli", "Unterobjekte"), node.children.len().to_string());
    ui.add_space(10.0);
    if let Some(parent_id) = node.parent {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t(lang, "In", "Dans", "En", "In", "In")).color(p.ink_muted));
            if ui.link(node_title(level, parent_id, lang)).clicked() {
                go_parent = Some(parent_id);
            }
        });
    }
    ui.add_space(14.0);
    ui.label(
        RichText::new(t(lang, "For engine work", "Données moteur", "Datos del motor", "Dati motore", "Engine-Daten"))
            .font(semibold(15.0))
            .color(p.ink_muted),
    );
    fact(ui, t(lang, "Node", "Nœud", "Nodo", "Nodo", "Knoten"), node.at.to_string());
    if let Some(d) = node.data {
        fact(ui, t(lang, "Data", "Données", "Datos", "Dati", "Daten"), d.to_string());
    }
    fact(ui, t(lang, "Flags", "Drapeaux", "Indicadores", "Flag", "Flags"), format!("{:#010x}", node.flags));
    go_parent
}

fn level_summary(ui: &mut egui::Ui, level: &Level, lang: Language) {
    let p = current();
    let scene = &level.scene;
    ui.label(RichText::new(&level.name).font(display(34.0)).color(p.ink));
    ui.label(
        RichText::new(format!(
            "{} {}",
            t(lang, "Built", "Compilé le", "Compilado", "Compilato", "Erstellt"),
            level.header.timestamp
        ))
        .color(p.ink_muted)
        .font(body(14.0)),
    );
    ui.add_space(12.0);
    let geometry = scene.count(NodeKind::Ipo) + scene.count(NodeKind::Ipo2);
    let sectors = scene.roots.father_sector.map_or(0, |f| scene.nodes[f].children.len());
    fact(ui, t(lang, "Sectors", "Secteurs", "Sectores", "Settori", "Sektoren"), sectors.to_string());
    fact(ui, t(lang, "Characters", "Personnages", "Personajes", "Personaggi", "Charaktere"), scene.count(NodeKind::Character).to_string());
    fact(ui, t(lang, "Static geometry", "Géométrie statique", "Geometría estática", "Geometria statica", "Statische Geometrie"), geometry.to_string());
    fact(ui, t(lang, "Families", "Familles", "Familias", "Famiglie", "Familien"), level.families.len().to_string());
    fact(
        ui,
        t(lang, "Textures", "Textures", "Texturas", "Texture", "Texturen"),
        format!(
            "{} ({} {})",
            level.textures().count(),
            level.fix.textures.iter().flatten().count(),
            t(lang, "from the fix", "du fix", "del fix", "dal fix", "aus fix.lvl")
        ),
    );
    let transit = if level.memory.has(FileId::Transit) {
        t(lang, "yes", "oui", "sí", "sì", "ja")
    } else {
        t(
            lang,
            "no (a level of its own)",
            "non (niveau autonome)",
            "no (nivel independiente)",
            "no (livello autonomo)",
            "nein (eigenständiges Level)",
        )
    };
    fact(
        ui,
        t(
            lang,
            "Carries over from the previous level",
            "Repris du niveau précédent",
            "Continúa desde el nivel anterior",
            "Continua dal livello precedente",
            "Übernommen vom vorigen Level",
        ),
        transit,
    );
    ui.add_space(16.0);
    ui.label(
        RichText::new(t(lang, "Families", "Familles", "Familias", "Famiglie", "Familien"))
            .font(semibold(18.0))
            .color(p.ink),
    );
    ui.label(
        RichText::new(t(
            lang,
            "The kinds of character in this level, with their number of states.",
            "Types de personnages dans ce niveau, avec leur nombre d'états.",
            "Tipos de personajes en este nivel y su número de estados.",
            "Tipi di personaggi in questo livello con il loro numero di stati.",
            "Charaktertypen in diesem Level mit ihrer Anzahl an Zuständen.",
        ))
        .color(p.ink_muted)
        .font(body(14.0)),
    );
    ui.add_space(4.0);
    let states_word = t(lang, "states", "états", "estados", "stati", "Zustände");
    for f in &level.families {
        ui.horizontal(|ui| {
            ui.label(RichText::new(f.name.clone().unwrap_or_else(|| format!("#{}", f.index))).color(p.ink));
            ui.label(RichText::new(format!("{} {states_word}", f.states)).color(p.ink_muted).font(body(13.0)));
        });
    }
}
