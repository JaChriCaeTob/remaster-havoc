//! Localization helpers for Remaster Havoc menus, HUD, pause overlays, and
//! achievement displays across all 5 official Rayman 3 languages:
//! English, French, Spanish, Italian, and German.

use crate::settings::{
    BindAction, DlssMode, FpsCap, GraphicsQuality, HudSafeZone, HudStyle, Language, LightShadows,
    PromptStyle, ThemeMode,
};

/// Selects the localized string for `lang` across all 5 supported languages.
/// Zero allocation and compile-time exhaustive across every `Language` variant.
#[inline]
pub const fn t(
    lang: Language,
    en: &'static str,
    fr: &'static str,
    es: &'static str,
    it: &'static str,
    de: &'static str,
) -> &'static str {
    match lang {
        Language::English => en,
        Language::French => fr,
        Language::Spanish => es,
        Language::Italian => it,
        Language::German => de,
    }
}

#[inline]
pub const fn on_off(on: bool, lang: Language) -> &'static str {
    if on {
        t(lang, "On", "Activé", "Activado", "Attivo", "Ein")
    } else {
        t(lang, "Off", "Désactivé", "Desactivado", "Disattivo", "Aus")
    }
}

pub const fn theme_label(mode: ThemeMode, lang: Language) -> &'static str {
    match mode {
        ThemeMode::System => t(lang, "System", "Système", "Sistema", "Sistema", "System"),
        ThemeMode::Light => t(lang, "Light", "Clair", "Claro", "Chiaro", "Hell"),
        ThemeMode::Dark => t(lang, "Dark", "Sombre", "Oscuro", "Scuro", "Dunkel"),
    }
}

pub const fn hud_style_label(style: HudStyle, lang: Language) -> &'static str {
    match style {
        HudStyle::Auto => t(lang, "Auto", "Auto", "Auto", "Auto", "Auto"),
        HudStyle::Modern => t(lang, "Modern", "Moderne", "Moderno", "Moderno", "Modern"),
        HudStyle::Classic => t(lang, "Classic 2003", "Classique 2003", "Clásico 2003", "Classico 2003", "Klassisch 2003"),
    }
}

pub const fn hud_safe_zone_label(zone: HudSafeZone, lang: Language) -> &'static str {
    match zone {
        HudSafeZone::Edge => t(lang, "Edge", "Bords", "Bordes", "Bordi", "Rand"),
        HudSafeZone::Ultrawide21x9 => "21:9",
        HudSafeZone::Standard16x9 => "16:9",
    }
}

pub const fn prompt_style_label(style: PromptStyle, lang: Language) -> &'static str {
    match style {
        PromptStyle::Auto => t(lang, "Auto", "Auto", "Auto", "Auto", "Auto"),
        PromptStyle::Xbox => "Xbox",
        PromptStyle::PlayStation => "PlayStation",
        PromptStyle::Nintendo => "Nintendo",
    }
}

pub const fn fps_cap_label(cap: FpsCap, lang: Language) -> &'static str {
    match cap {
        FpsCap::Off => t(lang, "Unlimited", "Illimité", "Sin límite", "Illimitato", "Unbegrenzt"),
        FpsCap::Fps60 => "60",
        FpsCap::Fps120 => "120",
        FpsCap::Fps144 => "144",
        FpsCap::Fps240 => "240",
    }
}

pub const fn quality_label(q: GraphicsQuality, lang: Language) -> &'static str {
    match q {
        GraphicsQuality::Low => t(lang, "Low", "Bas", "Bajo", "Basso", "Niedrig"),
        GraphicsQuality::Medium => t(lang, "Medium", "Moyen", "Medio", "Medio", "Mittel"),
        GraphicsQuality::High => t(lang, "High", "Élevé", "Alto", "Alto", "Hoch"),
        GraphicsQuality::Ultra => t(lang, "Ultra", "Ultra", "Ultra", "Ultra", "Ultra"),
    }
}

pub const fn dlss_label(m: DlssMode, lang: Language) -> &'static str {
    match m {
        DlssMode::Off => t(lang, "Off", "Non", "No", "No", "Aus"),
        DlssMode::Dlaa => "DLAA",
        DlssMode::Quality => t(lang, "Quality", "Qualité", "Calidad", "Qualità", "Qualität"),
        DlssMode::Balanced => t(lang, "Balanced", "Équilibré", "Equilibrado", "Bilanciato", "Ausgewogen"),
        DlssMode::Performance => t(lang, "Performance", "Perf.", "Rend.", "Prestaz.", "Leistung"),
        DlssMode::UltraPerformance => t(lang, "Ultra Perf", "Ultra Perf", "Ultra Rend.", "Ultra Prest.", "Ultra Leist."),
    }
}

pub const fn light_shadows_label(s: LightShadows, lang: Language) -> &'static str {
    match s {
        LightShadows::Off => t(lang, "Off", "Désactivé", "No", "No", "Aus"),
        LightShadows::Few => t(lang, "Few", "Quelques-unes", "Pocas", "Poche", "Wenige"),
        LightShadows::Many => t(lang, "Many", "Nombreuses", "Muchas", "Molte", "Viele"),
    }
}

pub const fn options_tab_label(tab: usize, lang: Language) -> &'static str {
    match tab {
        0 => t(lang, "Display", "Affichage", "Pantalla", "Schermo", "Anzeige"),
        1 => t(lang, "Graphics", "Graphismes", "Gráficos", "Grafica", "Grafik"),
        2 => t(lang, "Audio", "Audio", "Audio", "Audio", "Audio"),
        3 => t(lang, "Controls", "Commandes", "Controles", "Comandi", "Steuerung"),
        _ => t(lang, "Data & Updates", "Données & MAJ", "Datos y act.", "Dati e agg.", "Daten & Updates"),
    }
}

pub const fn bind_action_label(action: BindAction, lang: Language) -> &'static str {
    match action {
        BindAction::MoveForward => t(lang, "Move Forward", "Avancer", "Avanzar", "Avanti", "Vorwärts"),
        BindAction::MoveBack => t(lang, "Move Back", "Reculer", "Retroceder", "Indietro", "Rückwärts"),
        BindAction::MoveLeft => t(lang, "Move Left", "Aller à gauche", "Izquierda", "Sinistra", "Links"),
        BindAction::MoveRight => t(lang, "Move Right", "Aller à droite", "Derecha", "Destra", "Rechts"),
        BindAction::Jump => t(lang, "Jump / Helicopter", "Sauter / Hélicoptère", "Saltar / Helicóptero", "Salta / Elicottero", "Springen / Helikopter"),
        BindAction::Shoot => t(lang, "Shoot / Charge Fist", "Tirer / Charger le poing", "Disparar / Cargar puño", "Spara / Carica pugno", "Schießen / Faust aufladen"),
        BindAction::Strafe => t(lang, "Strafe / Lock-on", "Pas latéral / Verrouiller", "Esquivar / Fijar blanco", "Spostamento / Aggancia", "Seitwärts / Anvisieren"),
        BindAction::Crouch => t(lang, "Crouch / Roll / Dive", "S'accroupir / Rouler / Plonger", "Agacharse / Rodar / Bucear", "Accovacciati / Rotola / Immergiti", "Ducken / Rollen / Tauchen"),
        BindAction::Sneak => t(lang, "Sneak / Tiptoe", "Marcher doucement", "Sigilo / De puntillas", "Furtivo / In punta di piedi", "Schleichen"),
        BindAction::Grimace => t(lang, "Grimace (Black Lums)", "Grimace (Lums noirs)", "Mueca (Lums negros)", "Smorfia (Lum neri)", "Grimasse (Schwarze Lums)"),
        BindAction::Look => t(lang, "First-Person Look", "Vue à la 1re personne", "Vista en 1.ª persona", "Visuale in 1ª persona", "Ego-Perspektive"),
        BindAction::Quicksave => t(lang, "Quicksave", "Sauvegarde rapide", "Guardado rápido", "Salvataggio rapido", "Schnellspeichern"),
        BindAction::Quickload => t(lang, "Quickload", "Chargement rapide", "Carga rápida", "Caricamento rapido", "Schnellladen"),
    }
}

pub const fn bind_action_mouse_note(action: BindAction, lang: Language) -> &'static str {
    match action {
        BindAction::Shoot => t(lang, " + Left Click", " + Clic gauche", " + Clic izq.", " + Clic sx", " + Linksklick"),
        BindAction::Strafe => t(lang, " + Right Click", " + Clic droit", " + Clic der.", " + Clic dx", " + Rechtsklick"),
        BindAction::Look => t(lang, " + Middle Click", " + Clic milieu", " + Clic central", " + Clic centrale", " + Mittelklick"),
        _ => "",
    }
}

/// Official localized Rayman 3 world name (`env` in `1..=9`).
pub const fn world_name(env: u8, lang: Language) -> &'static str {
    match env {
        1 => t(
            lang,
            "The Fairy Council",
            "Le Concile des Fées",
            "El Concilio de las Hadas",
            "Il Concilio delle Fate",
            "Der Feenrat",
        ),
        2 => t(
            lang,
            "Clearleaf Forest",
            "La Forêt de Clairefeuille",
            "El Bosque de Claro de Hoja",
            "La Foresta di Chiarafoglia",
            "Der Wald der Klaren Blätter",
        ),
        3 => t(
            lang,
            "The Bog of Murk",
            "Les Marais Crapoteux",
            "La Ciénaga del Fango",
            "La Palude della Morte",
            "Das Moor der Finsternis",
        ),
        4 => t(
            lang,
            "The Land of the Livid Dead",
            "La Lande aux Esprits Frappés",
            "La Tierra de los Muertos Lívidos",
            "La Terra dei Morti Lividi",
            "Das Land der wandelnden Seelen",
        ),
        5 => t(
            lang,
            "The Desert of the Knaaren",
            "Le Désert des Knaarens",
            "El Desierto de los Knaaren",
            "Il Deserto dei Knaaren",
            "Die Wüste der Knaaren",
        ),
        6 => t(
            lang,
            "The Longest Shortcut",
            "Le Grand Raccourci",
            "El Atajo Más Largo",
            "La Scorciatoia Più Lunga",
            "Die längste Abkürzung",
        ),
        7 => t(
            lang,
            "The Summit Beyond the Clouds",
            "Le Sommet d'Outre-Nuées",
            "La Cumbre Más Allá de las Nubes",
            "La Cima Oltre le Nuvole",
            "Der Gipfel jenseits der Wolken",
        ),
        8 => t(
            lang,
            "Hoodlum Headquarters",
            "Le Quartier Général Hoodlum",
            "El Cuartel General de los Hoodlums",
            "Il Quartier Generale degli Hoodlum",
            "Das Hauptquartier der Hoodlums",
        ),
        9 => t(
            lang,
            "The Tower of the Leptys",
            "La Tour du Leptys",
            "La Torre del Leptys",
            "La Torre del Leptys",
            "Der Turm des Leptys",
        ),
        _ => "",
    }
}

/// Localized campaign stage title by canonical level ID.
pub fn stage_title(id: &str, fallback: &'static str, lang: Language) -> &'static str {
    if lang == Language::English {
        return fallback;
    }
    match id {
        "intro_10" => t(lang, "Glade of Dreams", "Croisée des Rêves", "Claro de los Sueños", "Radura dei Sogni", "Lichtung der Träume"),
        "intro_15" => t(lang, "Outer Council", "Abords du Concile", "Exterior del Concilio", "Esterno del Concilio", "Vorhof des Feenrats"),
        "intro_17" => t(lang, "Council Chambers", "Salles du Concile", "Salas del Concilio", "Sale del Concilio", "Kammern des Feenrats"),
        "intro_20" => t(lang, "Heart of the World", "Cœur du Monde", "Corazón del Mundo", "Cuore del Mondo", "Herz der Welt"),
        "menu_00" => t(lang, "Teensie Hall — Portal", "Hall des Ptizêtres — Portail", "Salón de los Diminutos — Portal", "Sala dei Teens — Portale", "Halle der Kleinlinge — Portal"),
        "sk8_00" => t(lang, "Teensie Highway I", "Route des Ptizêtres I", "Autopista Diminuta I", "Autostrada dei Teens I", "Kleinling-Highway I"),
        "wood_11" => t(lang, "Forest Clearing", "Clairière forestière", "Claro del bosque", "Radura della foresta", "Waldlichtung"),
        "wood_10" => t(lang, "Hoodlum Outpost", "Avant-poste Hoodlum", "Puesto Hoodlum", "Avamposto Hoodlum", "Hoodlum-Außenposten"),
        "wood_19" => t(lang, "Doctor's Trail", "Sentier du docteur", "Sendero del doctor", "Sentiero del dottore", "Pfad des Doktors"),
        "wood_50" => t(lang, "Master Kaag", "Maître Kaag", "Maestro Kaag", "Maestro Kaag", "Meister Kaag"),
        "menu_10" => t(lang, "Otto Psi's Office", "Cabinet d'Otto Psi", "Consulta de Otto Psi", "Studio di Otto Psi", "Otto Psis Praxis"),
        "sk8_10" => t(lang, "Teensie Highway II", "Route des Ptizêtres II", "Autopista Diminuta II", "Autostrada dei Teens II", "Kleinling-Highway II"),
        "swamp_60" => t(lang, "Misty Marsh", "Marais brumeux", "Pantano brumoso", "Palude nebbiosa", "Nebelsumpf"),
        "swamp_82" => t(lang, "Bégoniax's Bayou", "Bayou de Bégoniax", "Pantano de Bégoniax", "Palude di Bégoniax", "Bégoniax' Sumpf"),
        "swamp_81" => t(lang, "Swamp Rapids", "Rapides du marais", "Rápidos del pantano", "Rapide della palude", "Sumpf-Stromschnellen"),
        "swamp_83" => t(lang, "Count Razoff's Grounds", "Domaine du Comte Razoff", "Tierras del Conde Razoff", "Tenuta del Conte Razoff", "Graf Razoffs Anwesen"),
        "swamp_50" => t(lang, "Razoff's Mansion", "Manoir de Razoff", "Mansión de Razoff", "Villa di Razoff", "Razoffs Herrenhaus"),
        "swamp_51" => t(lang, "Razoff's Dungeon", "Donjon de Razoff", "Mazmorra de Razoff", "Segrete di Razoff", "Razoffs Kerker"),
        "moor_00" => t(lang, "Livid Shores", "Rivages livides", "Costas lívidas", "Rive livide", "Seelenufer"),
        "moor_30" => t(lang, "Tower of the Dead", "Tour des Esprits", "Torre de los Muertos", "Torre dei Morti", "Turm der Seelen"),
        "moor_60" => t(lang, "Céloche's Lake", "Lac de Céloche", "Lago de Céloche", "Lago di Céloche", "Céloches See"),
        "moor_19" => t(lang, "Roméo's Courtyard", "Cour de Roméo", "Patio de Roméo", "Cortile di Roméo", "Roméos Innenhof"),
        "menu_20" => t(lang, "Roméo Patti's Office", "Cabinet de Roméo Patti", "Consulta de Roméo Patti", "Studio di Roméo Patti", "Roméo Pattis Praxis"),
        "sk8_20" => t(lang, "Teensie Highway III", "Route des Ptizêtres III", "Autopista Diminuta III", "Autostrada dei Teens III", "Kleinling-Highway III"),
        "knaar_10" => t(lang, "Knaaren Caverns", "Cavernes des Knaarens", "Cavernas Knaaren", "Caverne dei Knaaren", "Knaaren-Höhlen"),
        "knaar_20" => t(lang, "Underground Tunnels", "Tunnels souterrains", "Túneles subterráneos", "Tunnel sotterranei", "Unterirdische Tunnel"),
        "knaar_30" => t(lang, "Halls of Trials", "Salles des épreuves", "Salas de pruebas", "Sale delle prove", "Hallen der Prüfungen"),
        "knaar_45" => t(lang, "Arena Antechamber", "Antichambre de l'arène", "Antecámara de la arena", "Anticamera dell'arena", "Vorhalle der Arena"),
        "knaar_60" => t(lang, "Reflux the Knaaren", "Reflux le Knaaren", "Reflux el Knaaren", "Reflux il Knaaren", "Reflux der Knaaren"),
        "knaar_69" => t(lang, "Path to the Leptys", "Chemin vers le Leptys", "Camino al Leptys", "Sentiero verso il Leptys", "Pfad zum Leptys"),
        "knaar_70" => t(lang, "Temple of the Leptys", "Temple du Leptys", "Templo del Leptys", "Tempio del Leptys", "Tempel des Leptys"),
        "menu_30" => t(lang, "Gonzo's Office", "Cabinet de Gonzo", "Consulta de Gonzo", "Studio di Gonzo", "Gonzos Praxis"),
        "flash_20" => t(lang, "Hall of Doors", "Salle des portes", "Salón de las puertas", "Sala delle porte", "Halle der Türen"),
        "flash_30" => t(lang, "Crystal Mirrors", "Miroirs de cristal", "Espejos de cristal", "Specchi di cristallo", "Kristallspiegel"),
        "flash_10" => t(lang, "Teensie Shipyard", "Chantier des Ptizêtres", "Astillero Diminuto", "Cantiere dei Teens", "Kleinling-Werft"),
        "sea_10" => t(lang, "The Looming Sea", "La Mer menaçante", "El Mar amenazante", "Il Mare minaccioso", "Die drohende See"),
        "mount_50" => t(lang, "Snowy Slopes", "Pentes enneigées", "Laderas nevadas", "Pendii innevati", "Schneehänge"),
        "mount_4x" => t(lang, "Avalanche Run", "Descente d'avalanche", "Carrera de avalancha", "Corsa della valanga", "Lawinenabfahrt"),
        "fact_40" => t(lang, "Outer Refinery", "Raffinerie extérieure", "Refinería exterior", "Raffineria esterna", "Äußere Raffinerie"),
        "fact_50" => t(lang, "Plum Juice Factory", "Usine de jus de prune", "Fábrica de zumo de ciruela", "Fabbrica di succo di prugna", "Pflaumensaftfabrik"),
        "fact_55" => t(lang, "Lava Foundry", "Fonderie de lave", "Fundición de lava", "Fonderia di lava", "Lavagießerei"),
        "fact_34" => t(lang, "Boiler Room", "Chaufferie", "Sala de calderas", "Sala caldaie", "Kesselraum"),
        "fact_22" => t(lang, "Horrible Machine", "L'Horrible Machine", "La Máquina Horrible", "La Macchina Orribile", "Die schreckliche Maschine"),
        "tower_10" => t(lang, "Tower Ascent", "Ascension de la tour", "Ascenso a la torre", "Ascesa alla torre", "Turmaufstieg"),
        "tower_20" => t(lang, "Hoodlum Bastion", "Bastion Hoodlum", "Bastión Hoodlum", "Bastione Hoodlum", "Hoodlum-Bastion"),
        "tower_30" => t(lang, "Upper Spire", "Flèche supérieure", "Aguja superior", "Guglia superiore", "Obere Turmspitze"),
        "tower_40" => t(lang, "Reflux's Awakening", "L'Éveil de Reflux", "El Despertar de Reflux", "Il Risveglio di Reflux", "Reflux' Erwachen"),
        "lept_15" => t(lang, "Final Battle", "Combat final", "Batalla final", "Battaglia finale", "Endkampf"),
        "staff" => t(lang, "End Credits", "Crédits de fin", "Créditos finales", "Titoli di coda", "Abspann"),
        "endgame" => t(lang, "Campaign Complete", "Campagne terminée", "Campaña completada", "Campagna completata", "Kampagne abgeschlossen"),
        _ => fallback,
    }
}

/// Official localized Rayman 3 power-up / suit names for Cheats & HUD.
pub const fn suit_name(suit_code: u8, lang: Language) -> &'static str {
    match suit_code {
        0 => t(lang, "None (Classic Rayman)", "Aucun (Rayman classique)", "Ninguno (Rayman clásico)", "Nessuno (Rayman classico)", "Keiner (Klassischer Rayman)"),
        1 => t(lang, "Vortex (Green)", "Tourbillon (Vert)", "Torbellino (Verde)", "Vortice (Verde)", "Wirbelwind (Grün)"),
        2 => t(lang, "Heavy Metal Fist (Red)", "Poing de Fer (Rouge)", "Puño de Hierro (Rojo)", "Pugno di Ferro (Rosso)", "Eisenfaust (Rot)"),
        3 => t(lang, "LockJaw (Blue)", "Grappin (Bleu)", "Garra (Azul)", "Chela (Blu)", "Klammerfaust (Blau)"),
        4 => t(lang, "Shock Rocket (Orange)", "Roquette (Orange)", "Cohete (Naranja)", "Razzo (Arancione)", "Schockrakete (Orange)"),
        5 => t(lang, "Throttle Copter (Yellow)", "Hélice (Jaune)", "Helicóptero (Amarillo)", "Elicottero (Giallo)", "Helikopter (Gelb)"),
        _ => t(lang, "Unknown", "Inconnu", "Desconocido", "Sconosciuto", "Unbekannt"),
    }
}
