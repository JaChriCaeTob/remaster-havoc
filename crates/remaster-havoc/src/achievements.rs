//! Recomp Achievements v1 protocol client + local achievement tracker.
//!
//! Implements the exact line-delimited JSON IPC specification from
//! <https://github.com/elripalda/RecompAchievements/blob/main/docs/SPEC.md>
//! (`RL_SESSION` Unix domain socket on Linux/macOS, Windows named pipe
//! `\\.\pipe\...` on Windows, `tcp:<port>:<key>` for local TCP testing,
//! plus `RL_ACH_TEST` Test Mode) without extra dependencies.
//!
//! - When launched under RecompLauncher with `RL_SESSION`, events, leaderboards,
//!   rich presence, `save_loaded`, and `casual` signals stream live to the
//!   launcher, and RecompLauncher's `{"t":"quiet"}` automatically silences our
//!   built-in toast so players never see duplicate popups.
//! - When launched standalone (no `RL_SESSION`), unlocks persist locally under
//!   `saves/achievements.toml` and display crisp native in-game toasts.

use std::collections::{BTreeSet, VecDeque};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use r3_sim::SaveState;
use serde::{Deserialize, Serialize};

pub const SDK_VERSION: u32 = 1;
pub const GAME_ID: &str = "remaster-havoc";
const QUEUE_MAX: usize = 4096;
const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const PRESENCE_MIN_INTERVAL: Duration = Duration::from_secs(5);
const MAX_INBUF: usize = 256 * 1024;
pub const TOAST_LIFETIME_SECS: f32 = 4.6;

/// Definition of one Remaster Havoc achievement, matching root `achievements.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AchievementDef {
    pub id: u32,
    pub event: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub points: u32,
    pub kind: Option<&'static str>,
    pub bonus: bool,
    pub icon: &'static str,
}

/// Complete canonical achievement catalog (kept in 1:1 sync with `achievements.json`).
pub const ACHIEVEMENTS: &[AchievementDef] = &[
    AchievementDef {
        id: 1,
        event: "first_gem",
        title: "Shiny Beginnings",
        description: "Collect your first gem.",
        points: 5,
        kind: None,
        bonus: false,
        icon: "gem:gold",
    },
    AchievementDef {
        id: 2,
        event: "gem_rainbow",
        title: "Glade Jeweler",
        description: "Collect one of each gem tier: Yellow, Red, and Green.",
        points: 10,
        kind: None,
        bonus: false,
        icon: "sparkles:green",
    },
    AchievementDef {
        id: 3,
        event: "first_cage",
        title: "Jailbreak in Clearleaf",
        description: "Free your first Teensie from a Hoodlum cage.",
        points: 5,
        kind: Some("progression"),
        bonus: false,
        icon: "unlock:blue",
    },
    AchievementDef {
        id: 4,
        event: "half_cages",
        title: "Teensie Liberator",
        description: "Free 30 Teensies across the Glade of Dreams.",
        points: 25,
        kind: None,
        bonus: false,
        icon: "key:cyan",
    },
    AchievementDef {
        id: 5,
        event: "all_cages",
        title: "Grand Minimus's Hero",
        description: "Free all 60 Teensies across every world.",
        points: 50,
        kind: None,
        bonus: false,
        icon: "crown:gold",
    },
    AchievementDef {
        id: 6,
        event: "first_secret",
        title: "Off the Beaten Glade",
        description: "Discover your first hidden secret.",
        points: 5,
        kind: None,
        bonus: false,
        icon: "secret:purple",
    },
    AchievementDef {
        id: 7,
        event: "all_secrets",
        title: "Master of Mysteries",
        description: "Discover all 17 hidden secrets across every world.",
        points: 50,
        kind: None,
        bonus: false,
        icon: "compass:purple",
    },
    AchievementDef {
        id: 8,
        event: "first_matuvu",
        title: "I Spy a Matuvu",
        description: "Spot your first hidden Matuvu in First-Person Look Mode.",
        points: 5,
        kind: None,
        bonus: false,
        icon: "target:green",
    },
    AchievementDef {
        id: 9,
        event: "all_matuvus",
        title: "Eagle-Eyed Glade Watcher",
        description: "Spot all 40 hidden Matuvus across every world.",
        points: 50,
        kind: None,
        bonus: false,
        icon: "crosshair:green",
    },
    AchievementDef {
        id: 10,
        event: "first_tribelle",
        title: "Tiptoe Through the Tulips",
        description: "Sneak up on and catch your first shy Tribelle.",
        points: 5,
        kind: None,
        bonus: false,
        icon: "leaf:pink",
    },
    AchievementDef {
        id: 11,
        event: "all_tribelles",
        title: "Whispering Footsteps",
        description: "Catch all 13 shy Tribelles across every world.",
        points: 25,
        kind: None,
        bonus: false,
        icon: "sparkles:pink",
    },
    AchievementDef {
        id: 12,
        event: "highway_clear",
        title: "Funky Fresh Cruiser",
        description: "Complete a Teensie Highway.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "music:cyan",
    },
    AchievementDef {
        id: 13,
        event: "all_highways",
        title: "Disco Highway Legend",
        description: "Complete all three Teensie Highways.",
        points: 25,
        kind: None,
        bonus: false,
        icon: "fast:cyan",
    },
    AchievementDef {
        id: 14,
        event: "skip_cutscene",
        title: "No Time for Murfy",
        description: "Skip a cutscene.",
        points: 5,
        kind: None,
        bonus: false,
        icon: "fast:orange",
    },
    AchievementDef {
        id: 15,
        event: "all_powerups",
        title: "Laser-Washing Connoisseur",
        description: "Equip all five Laser-Washing Powder combat fatigues.",
        points: 10,
        kind: None,
        bonus: false,
        icon: "bolt:orange",
    },
    AchievementDef {
        id: 16,
        event: "world_fairy_council",
        title: "Council Adjourned",
        description: "Complete The Fairy Council.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "star:blue",
    },
    AchievementDef {
        id: 17,
        event: "world_clearleaf",
        title: "Timber Toppler",
        description: "Defeat Master Kaag and complete Clearleaf Forest.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "shield:green",
    },
    AchievementDef {
        id: 18,
        event: "world_bog",
        title: "Hunter Becomes the Hunted",
        description: "Defeat Count Razoff and complete The Bog of Murk.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "crosshair:purple",
    },
    AchievementDef {
        id: 19,
        event: "world_livid",
        title: "Sunk the Sub",
        description: "Defeat Céloche and complete The Land of the Livid Dead.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "anchor:blue",
    },
    AchievementDef {
        id: 20,
        event: "world_knaaren",
        title: "Champion of the Arena",
        description: "Defeat Reflux in the Knaaren Arena and claim the Power of the Leptys.",
        points: 25,
        kind: Some("progression"),
        bonus: false,
        icon: "swords:orange",
    },
    AchievementDef {
        id: 21,
        event: "world_shortcut",
        title: "No Longer a Shortcut",
        description: "Complete The Longest Shortcut.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "map:gold",
    },
    AchievementDef {
        id: 22,
        event: "world_summit",
        title: "Peak Performance",
        description: "Complete The Summit Beyond the Clouds.",
        points: 10,
        kind: Some("progression"),
        bonus: false,
        icon: "mountain:cyan",
    },
    AchievementDef {
        id: 23,
        event: "world_hq",
        title: "Shutting Down the Factory",
        description: "Destroy the Horrible Machine and complete Hoodlum Headquarters.",
        points: 25,
        kind: Some("progression"),
        bonus: false,
        icon: "bomb:red",
    },
    AchievementDef {
        id: 24,
        event: "beat_game",
        title: "Savior of the Glade",
        description: "Defeat Reflux atop the Tower of the Leptys and beat Rayman 3.",
        points: 50,
        kind: Some("win"),
        bonus: false,
        icon: "trophy:gold",
    },
    AchievementDef {
        id: 25,
        event: "photo_snap",
        title: "Postcard from the Glade",
        description: "Capture a snapshot in Photo Mode.",
        points: 5,
        kind: None,
        bonus: true,
        icon: "sun:gold",
    },
    AchievementDef {
        id: 26,
        event: "classic_toggle",
        title: "Time Traveler (2003)",
        description: "Switch live between Remastered and Classic 2003 visuals.",
        points: 5,
        kind: None,
        bonus: true,
        icon: "hourglass:blue",
    },
];

impl AchievementDef {
    /// Localized achievement title for the active display language.
    pub fn title_in(self, lang: crate::settings::Language) -> &'static str {
        use crate::i18n::t;
        if lang == crate::settings::Language::English {
            return self.title;
        }
        match self.event {
            "first_gem" => t(
                lang,
                self.title,
                "Débuts étincelants",
                "Comienzos brillantes",
                "Inizi scintillanti",
                "Glänzender Anfang",
            ),
            "gem_rainbow" => t(
                lang,
                self.title,
                "Joaillier de la Croisée",
                "Joyero del Claro",
                "Gioielliere della Radura",
                "Juwelier der Lichtung",
            ),
            "first_cage" => t(
                lang,
                self.title,
                "Évasion à Clairefeuille",
                "Fuga en Claro de Hoja",
                "Evasione a Chiarafoglia",
                "Ausbruch im Blätterwald",
            ),
            "half_cages" => t(
                lang,
                self.title,
                "Libérateur des Ptizêtres",
                "Libertador de Diminutos",
                "Liberatore dei Teens",
                "Kleinling-Befreier",
            ),
            "all_cages" => t(
                lang,
                self.title,
                "Héros du Grand Minimus",
                "Héroe del Gran Mínimo",
                "Eroe del Gran Minimus",
                "Held des Großen Minimus",
            ),
            "first_secret" => t(
                lang,
                self.title,
                "Hors des sentiers battus",
                "Fuera del camino",
                "Fuori dai sentieri battuti",
                "Abseits der Pfade",
            ),
            "all_secrets" => t(
                lang,
                self.title,
                "Maître des mystères",
                "Maestro de los misterios",
                "Maestro dei misteri",
                "Meister der Geheimnisse",
            ),
            "first_matuvu" => t(
                lang,
                self.title,
                "Œil de Matuvu",
                "Veo, veo un Matuvu",
                "Occhio al Matuvu",
                "Matuvu im Visier",
            ),
            "all_matuvus" => t(
                lang,
                self.title,
                "Œil de lynx de la Croisée",
                "Vista de águila del Claro",
                "Occhio d'aquila della Radura",
                "Adlerauge der Lichtung",
            ),
            "first_tribelle" => t(
                lang,
                self.title,
                "À pas de velours",
                "De puntillas",
                "In punta di piedi",
                "Auf leisen Sohlen",
            ),
            "all_tribelles" => t(
                lang,
                self.title,
                "Pas de souris",
                "Pasos silenciosos",
                "Passi sussurrati",
                "Flüsternde Schritte",
            ),
            "highway_clear" => t(
                lang,
                self.title,
                "As de la glisse funky",
                "Piloto funky",
                "Pilota funky",
                "Funky Highway-Surfer",
            ),
            "all_highways" => t(
                lang,
                self.title,
                "Légende de la route disco",
                "Leyenda de la autopista disco",
                "Leggenda dell'autostrada disco",
                "Disco-Highway-Legende",
            ),
            "skip_cutscene" => t(
                lang,
                self.title,
                "Pas le temps pour Murfy",
                "Sin tiempo para Murfy",
                "Niente tempo per Murfy",
                "Keine Zeit für Murfy",
            ),
            "all_powerups" => t(
                lang,
                self.title,
                "Expert en Lessive Laser",
                "Experto en Detergente Láser",
                "Esperto di Detersivo Laser",
                "Laser-Waschpulver-Kenner",
            ),
            "world_fairy_council" => t(
                lang,
                self.title,
                "Séance levée",
                "Se levanta la sesión",
                "Seduta tolta",
                "Rat vertagt",
            ),
            "world_clearleaf" => t(
                lang,
                self.title,
                "Bûcheron de Clairefeuille",
                "Derribador del bosque",
                "Abbatti-foreste",
                "Holzfäller",
            ),
            "world_bog" => t(
                lang,
                self.title,
                "Chasseur chassé",
                "Cazador cazado",
                "Il cacciatore diventa preda",
                "Vom Jäger zum Gejagten",
            ),
            "world_livid" => t(
                lang,
                self.title,
                "Sous-marin coulé",
                "Submarino hundido",
                "Sottomarino affondato",
                "U-Boot versenkt",
            ),
            "world_knaaren" => t(
                lang,
                self.title,
                "Champion de l'arène",
                "Campeón de la arena",
                "Campione dell'arena",
                "Champion der Arena",
            ),
            "world_shortcut" => t(
                lang,
                self.title,
                "Fin du raccourci",
                "Ya no es un atajo",
                "Non più una scorciatoia",
                "Keine Abkürzung mehr",
            ),
            "world_summit" => t(
                lang,
                self.title,
                "Au sommet de sa forme",
                "Rendimiento en la cumbre",
                "Prestazione al vertice",
                "Gipfelleistung",
            ),
            "world_hq" => t(
                lang,
                self.title,
                "Fermeture de l'usine",
                "Cierre de la fábrica",
                "Chiusura della fabbrica",
                "Fabrik stillgelegt",
            ),
            "beat_game" => t(
                lang,
                self.title,
                "Sauveur de la Croisée",
                "Salvador del Claro",
                "Salvatore della Radura",
                "Retter der Lichtung",
            ),
            "photo_snap" => t(
                lang,
                self.title,
                "Carte postale de la Croisée",
                "Postal desde el Claro",
                "Cartolina dalla Radura",
                "Postkarte aus der Lichtung",
            ),
            "classic_toggle" => t(
                lang,
                self.title,
                "Voyageur temporel (2003)",
                "Viajero en el tiempo (2003)",
                "Viaggiatore nel tempo (2003)",
                "Zeitreisender (2003)",
            ),
            _ => self.title,
        }
    }

    /// Localized achievement description for the active display language.
    pub fn description_in(self, lang: crate::settings::Language) -> &'static str {
        use crate::i18n::t;
        if lang == crate::settings::Language::English {
            return self.description;
        }
        match self.event {
            "first_gem" => t(
                lang,
                self.description,
                "Ramassez votre premier joyau.",
                "Recoge tu primera gema.",
                "Raccogli la tua prima gemma.",
                "Sammle deinen ersten Edelstein ein.",
            ),
            "gem_rainbow" => t(
                lang,
                self.description,
                "Ramassez un joyau de chaque couleur : jaune, rouge et vert.",
                "Recoge una gema de cada color: amarilla, roja y verde.",
                "Raccogli una gemma di ogni colore: gialla, rossa e verde.",
                "Sammle jeden Edelsteintyp: Gelb, Rot und Grün.",
            ),
            "first_cage" => t(
                lang,
                self.description,
                "Libérez votre premier Ptizêtre d'une cage Hoodlum.",
                "Libera a tu primer Diminuto de una jaula Hoodlum.",
                "Libera il tuo primo Teens da una gabbia Hoodlum.",
                "Befreie deinen ersten Kleinling aus einem Hoodlum-Käfig.",
            ),
            "half_cages" => t(
                lang,
                self.description,
                "Libérez 30 Ptizêtres à travers la Croisée des Rêves.",
                "Libera a 30 Diminutos por el Claro de los Sueños.",
                "Libera 30 Teens nella Radura dei Sogni.",
                "Befreie 30 Kleinlinge in der Lichtung der Träume.",
            ),
            "all_cages" => t(
                lang,
                self.description,
                "Libérez les 60 Ptizêtres dans tous les mondes.",
                "Libera a los 60 Diminutos en todos los mundos.",
                "Libera tutti i 60 Teens in ogni mondo.",
                "Befreie alle 60 Kleinlinge in allen Welten.",
            ),
            "first_secret" => t(
                lang,
                self.description,
                "Découvrez votre premier secret caché.",
                "Descubre tu primer secreto oculto.",
                "Scopri il tuo primo segreto nascosto.",
                "Entdecke dein erstes verstecktes Geheimnis.",
            ),
            "all_secrets" => t(
                lang,
                self.description,
                "Découvrez les 17 secrets cachés dans tous les mondes.",
                "Descubre los 17 secretos ocultos en todos los mundos.",
                "Scopri tutti i 17 segreti nascosti in ogni mondo.",
                "Entdecke alle 17 Geheimnisse in allen Welten.",
            ),
            "first_matuvu" => t(
                lang,
                self.description,
                "Repérez votre premier Matuvu caché en vue à la 1re personne.",
                "Encuentra tu primer Matuvu oculto en vista en 1.ª persona.",
                "Avvista il tuo primo Matuvu nascosto in 1ª persona.",
                "Entdecke deinen ersten Matuvu in der Ego-Perspektive.",
            ),
            "all_matuvus" => t(
                lang,
                self.description,
                "Repérez les 40 Matuvus cachés dans tous les mondes.",
                "Encuentra los 40 Matuvus ocultos en todos los mundos.",
                "Avvista tutti i 40 Matuvu nascosti in ogni mondo.",
                "Entdecke alle 40 versteckten Matuvus in allen Welten.",
            ),
            "first_tribelle" => t(
                lang,
                self.description,
                "Approchez-vous doucement et attrapez votre première Tribelle.",
                "Acércate con sigilo y atrapa tu primera Tribelle tímida.",
                "Avvicinati furtivamente e cattura la tua prima Tribelle.",
                "Schleiche dich an deine erste scheue Tribelle heran.",
            ),
            "all_tribelles" => t(
                lang,
                self.description,
                "Attrapez les 13 Tribelles timides dans tous les mondes.",
                "Atrapa las 13 Tribelles tímidas en todos los mundos.",
                "Cattura tutte le 13 Tribelle timide in ogni mondo.",
                "Fange alle 13 scheuen Tribelles in allen Welten.",
            ),
            "highway_clear" => t(
                lang,
                self.description,
                "Terminez une Route des Ptizêtres.",
                "Completa una Autopista Diminuta.",
                "Completa un'Autostrada dei Teens.",
                "Schließe einen Kleinling-Highway ab.",
            ),
            "all_highways" => t(
                lang,
                self.description,
                "Terminez les trois Routes des Ptizêtres.",
                "Completa las tres Autopistas Diminutas.",
                "Completa tutte e tre le Autostrade dei Teens.",
                "Schließe alle drei Kleinling-Highways ab.",
            ),
            "skip_cutscene" => t(
                lang,
                self.description,
                "Passez une cinématique.",
                "Salta una cinemática.",
                "Salta un filmato.",
                "Überspringe eine Zwischensequenz.",
            ),
            "all_powerups" => t(
                lang,
                self.description,
                "Équipez les cinq tenues de combat Lessive Laser.",
                "Equipa los cinco trajes de combate de Detergente Láser.",
                "Equipaggia tutti e cinque i costumi di Detersivo Laser.",
                "Rüste alle fünf Laser-Waschpulver-Anzüge aus.",
            ),
            "world_fairy_council" => t(
                lang,
                self.description,
                "Terminez Le Concile des Fées.",
                "Completa El Concilio de las Hadas.",
                "Completa Il Concilio delle Fate.",
                "Schließe Der Feenrat ab.",
            ),
            "world_clearleaf" => t(
                lang,
                self.description,
                "Vainquez Maître Kaag et terminez La Forêt de Clairefeuille.",
                "Derrota al Maestro Kaag y completa El Bosque de Claro de Hoja.",
                "Sconfiggi il Maestro Kaag e completa La Foresta di Chiarafoglia.",
                "Besiege Meister Kaag und schließe den Wald der Klaren Blätter ab.",
            ),
            "world_bog" => t(
                lang,
                self.description,
                "Vainquez le Comte Razoff et terminez Les Marais Crapoteux.",
                "Derrota al Conde Razoff y completa La Ciénaga del Fango.",
                "Sconfiggi il Conte Razoff e completa La Palude della Morte.",
                "Besiege Graf Razoff und schließe Das Moor der Finsternis ab.",
            ),
            "world_livid" => t(
                lang,
                self.description,
                "Vainquez Céloche et terminez La Lande aux Esprits Frappés.",
                "Derrota a Céloche y completa La Tierra de los Muertos Lívidos.",
                "Sconfiggi Céloche e completa La Terra dei Morti Lividi.",
                "Besiege Céloche und schließe Das Land der wandelnden Seelen ab.",
            ),
            "world_knaaren" => t(
                lang,
                self.description,
                "Vainquez Reflux dans l'arène Knaaren et obtenez le pouvoir du Leptys.",
                "Derrota a Reflux en la arena Knaaren y obtén el poder del Leptys.",
                "Sconfiggi Reflux nell'arena Knaaren e ottieni il potere del Leptys.",
                "Besiege Reflux in der Knaaren-Arena und erlange die Macht des Leptys.",
            ),
            "world_shortcut" => t(
                lang,
                self.description,
                "Terminez Le Grand Raccourci.",
                "Completa El Atajo Más Largo.",
                "Completa La Scorciatoia Più Lunga.",
                "Schließe Die längste Abkürzung ab.",
            ),
            "world_summit" => t(
                lang,
                self.description,
                "Terminez Le Sommet d'Outre-Nuées.",
                "Completa La Cumbre Más Allá de las Nubes.",
                "Completa La Cima Oltre le Nuvole.",
                "Schließe Der Gipfel jenseits der Wolken ab.",
            ),
            "world_hq" => t(
                lang,
                self.description,
                "Détruisez l'Horrible Machine et terminez Le Quartier Général Hoodlum.",
                "Destruye la Máquina Horrible y completa El Cuartel General de los Hoodlums.",
                "Distruggi la Macchina Orribile e completa Il Quartier Generale degli Hoodlum.",
                "Zerstöre die schreckliche Maschine und schließe Das Hauptquartier der Hoodlums ab.",
            ),
            "beat_game" => t(
                lang,
                self.description,
                "Vainquez Reflux au sommet de la Tour du Leptys et terminez Rayman 3.",
                "Derrota a Reflux en la cima de la Torre del Leptys y completa Rayman 3.",
                "Sconfiggi Reflux in cima alla Torre del Leptys e completa Rayman 3.",
                "Besiege Reflux auf dem Turm des Leptys und schließe Rayman 3 ab.",
            ),
            "photo_snap" => t(
                lang,
                self.description,
                "Prenez une photo en Mode Photo.",
                "Toma una foto en el Modo Foto.",
                "Scatta una foto in Modalità Foto.",
                "Mache einen Schnappschuss im Fotomodus.",
            ),
            "classic_toggle" => t(
                lang,
                self.description,
                "Basculez en direct entre les graphismes Remastered et Classique 2003.",
                "Alterna en vivo entre los gráficos Remastered y Clásico 2003.",
                "Passa in tempo reale dalla grafica Remastered a Classica 2003.",
                "Wechsle live zwischen Remastered- und Klassisch-2003-Grafik.",
            ),
            _ => self.description,
        }
    }
}

pub fn find_by_event(event: &str) -> Option<&'static AchievementDef> {
    ACHIEVEMENTS.iter().find(|a| a.event == event)
}

/// Active on-screen achievement banner for standalone mode (hidden when RecompLauncher sends `quiet`).
#[derive(Debug, Clone)]
pub struct AchievementToast {
    pub def: &'static AchievementDef,
    pub spawned: Instant,
}

impl AchievementToast {
    pub fn is_expired(&self) -> bool {
        self.spawned.elapsed().as_secs_f32() >= TOAST_LIFETIME_SECS
    }
}

/// Persistent local achievement unlock & multi-step tracker (`saves/achievements.toml`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct LocalStore {
    unlocked: BTreeSet<String>,
    /// Collected gem tier bitmask: bit 0 = Yellow, bit 1 = Red, bit 2 = Green.
    gems_mask: u8,
    /// Equipped Laser-Washing Powder bitmask: bits 0..=4.
    powerups_mask: u8,
    best_total_score: i32,
    best_world_score: i32,
}

fn local_store_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RH_SAVE_FILE") {
        if !p.is_empty() {
            let base = PathBuf::from(p);
            let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("save");
            return Some(base.with_file_name(format!("{stem}_achievements.toml")));
        }
    }
    if let Some(dir) = crate::launcher::saves_dir() {
        return Some(dir.join("achievements.toml"));
    }
    dirs::data_local_dir().map(|d| d.join("remaster-havoc").join("saves").join("achievements.toml"))
}

fn load_local_store() -> LocalStore {
    let Some(path) = local_store_path() else { return LocalStore::default() };
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|txt| toml::from_str(&txt).ok())
        .unwrap_or_default()
}

fn save_local_store(store: &LocalStore) {
    let Some(path) = local_store_path() else { return };
    if let Ok(text) = toml::to_string_pretty(store) {
        let _ = crate::save::write_atomic(&path, &text);
    }
}

/// Escapes a Rust string as a JSON string literal (including quotes).
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Platform transport for the Recomp Achievements IPC channel.
enum Transport {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    Tcp(std::net::TcpStream),
    #[cfg(windows)]
    Pipe(win_pipe::PipeHandle),
}

#[cfg(windows)]
mod win_pipe {
    use std::ffi::CString;
    use std::io;

    type Handle = *mut std::ffi::c_void;
    const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const ERROR_PIPE_BUSY: u32 = 231;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_NOWAIT: u32 = 0x0000_0001;

    extern "system" {
        fn CreateFileA(
            name: *const i8,
            access: u32,
            share: u32,
            sec: *mut std::ffi::c_void,
            disp: u32,
            flags: u32,
            tmpl: Handle,
        ) -> Handle;
        fn WaitNamedPipeA(name: *const i8, timeout: u32) -> i32;
        fn SetNamedPipeHandleState(
            pipe: Handle,
            mode: *const u32,
            max_count: *const u32,
            collect_data_timeout: *const u32,
        ) -> i32;
        fn PeekNamedPipe(
            pipe: Handle,
            buf: *mut u8,
            size: u32,
            bytes_read: *mut u32,
            avail: *mut u32,
            left: *mut u32,
        ) -> i32;
        fn ReadFile(
            file: Handle,
            buf: *mut u8,
            to_read: u32,
            read: *mut u32,
            overlapped: *mut std::ffi::c_void,
        ) -> i32;
        fn WriteFile(
            file: Handle,
            buf: *const u8,
            to_write: u32,
            written: *mut u32,
            overlapped: *mut std::ffi::c_void,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    pub struct PipeHandle(Handle);

    impl PipeHandle {
        pub fn connect(name: &str, wait: bool) -> Option<Self> {
            let full = if name.starts_with(r"\\.\pipe\") {
                name.to_owned()
            } else {
                format!(r"\\.\pipe\{name}")
            };
            let c_name = CString::new(full).ok()?;
            let tries = if wait { 4 } else { 1 };
            for _ in 0..tries {
                let h = unsafe {
                    CreateFileA(
                        c_name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        0,
                        std::ptr::null_mut(),
                        OPEN_EXISTING,
                        0,
                        std::ptr::null_mut(),
                    )
                };
                if h != INVALID_HANDLE_VALUE {
                    let mode = PIPE_READMODE_BYTE | PIPE_NOWAIT;
                    unsafe {
                        SetNamedPipeHandleState(h, &mode, std::ptr::null(), std::ptr::null());
                    }
                    return Some(Self(h));
                }
                if !wait || unsafe { GetLastError() } != ERROR_PIPE_BUSY {
                    break;
                }
                if unsafe { WaitNamedPipeA(c_name.as_ptr(), 1000) } == 0 {
                    break;
                }
            }
            None
        }

        pub fn write_nonblocking(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut written: u32 = 0;
            let ok = unsafe {
                WriteFile(
                    self.0,
                    buf.as_ptr(),
                    buf.len().min(u32::MAX as usize) as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 {
                Ok(written as usize)
            } else {
                Err(io::Error::last_os_error())
            }
        }

        pub fn read_nonblocking(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut avail: u32 = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    self.0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            if avail == 0 {
                return Err(io::Error::from(io::ErrorKind::WouldBlock));
            }
            let want = (avail as usize).min(buf.len()) as u32;
            let mut got: u32 = 0;
            let rok = unsafe { ReadFile(self.0, buf.as_mut_ptr(), want, &mut got, std::ptr::null_mut()) };
            if rok != 0 {
                Ok(got as usize)
            } else {
                Err(io::Error::last_os_error())
            }
        }
    }

    impl Drop for PipeHandle {
        fn drop(&mut self) {
            if self.0 != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

impl Transport {
    fn connect(addr: &str, wait: bool) -> Option<Self> {
        if let Some(rest) = addr.strip_prefix("tcp:") {
            let (port_str, key) = rest.split_once(':')?;
            let port: u16 = port_str.parse().ok()?;
            if port == 0 || key.is_empty() || key.len() > 128 || key.contains('\n') {
                return None;
            }
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
            stream.write_all(key.as_bytes()).ok()?;
            stream.write_all(b"\n").ok()?;
            stream.flush().ok()?;
            stream.set_nonblocking(true).ok()?;
            return Some(Self::Tcp(stream));
        }
        #[cfg(windows)]
        {
            win_pipe::PipeHandle::connect(addr, wait).map(Self::Pipe)
        }
        #[cfg(unix)]
        {
            let _ = wait;
            let stream = std::os::unix::net::UnixStream::connect(addr).ok()?;
            stream.set_nonblocking(true).ok()?;
            Some(Self::Unix(stream))
        }
    }

    fn write_some(&mut self, buf: &[u8]) -> Result<usize, ()> {
        let res = match self {
            #[cfg(unix)]
            Self::Unix(s) => s.write(buf),
            Self::Tcp(s) => s.write(buf),
            #[cfg(windows)]
            Self::Pipe(p) => p.write_nonblocking(buf),
        };
        match res {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => Ok(0),
            Err(_) => Err(()),
        }
    }

    fn read_some(&mut self, buf: &mut [u8]) -> Result<usize, ()> {
        let res = match self {
            #[cfg(unix)]
            Self::Unix(s) => s.read(buf),
            Self::Tcp(s) => s.read(buf),
            #[cfg(windows)]
            Self::Pipe(p) => p.read_nonblocking(buf),
        };
        match res {
            Ok(0) => Err(()),
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => Ok(0),
            Err(_) => Err(()),
        }
    }
}

struct TestMode {
    log_file: Option<std::fs::File>,
    known_events: Option<BTreeSet<String>>,
}

impl TestMode {
    fn from_env() -> Option<Self> {
        let spec = std::env::var("RL_ACH_TEST").ok()?;
        let spec = spec.trim();
        if spec.is_empty() || spec == "0" {
            return None;
        }
        let log_path = std::env::var("RL_ACH_TEST_LOG")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "rl_achievements_test.log".to_owned());
        let log_file = std::fs::File::create(&log_path).ok();
        let known_events = if spec != "1" {
            parse_test_list_events(Path::new(spec))
        } else {
            None
        };
        let mut tm = Self { log_file, known_events };
        tm.say("Test Mode: no launcher, every unlock is written here (events only)");
        if spec != "1" {
            match &tm.known_events {
                Some(set) => tm.say(&format!("List: {} event achievements loaded from {spec}", set.len())),
                None => tm.say(&format!("PROBLEM: couldn't read the list at {spec} (missing or invalid JSON)")),
            }
        }
        Some(tm)
    }

    fn say(&mut self, msg: &str) {
        eprintln!("[Recomp Achievements] {msg}");
        if let Some(f) = &mut self.log_file {
            let _ = writeln!(f, "{msg}");
            let _ = f.flush();
        }
    }
}

/// Minimal dependency-free extractor for `"event": "..."` entries in a Recomp Achievements JSON list.
fn parse_test_list_events(path: &Path) -> Option<BTreeSet<String>> {
    let text = std::fs::read_to_string(path).ok()?;
    if !text.contains("\"achievements\"") {
        return None;
    }
    let mut set = BTreeSet::new();
    let mut rest = text.as_str();
    while let Some(idx) = rest.find("\"event\"") {
        rest = &rest[idx + "\"event\"".len()..];
        let after_colon = rest.trim_start().strip_prefix(':')?.trim_start();
        if let Some(q) = after_colon.strip_prefix('"') {
            if let Some(end) = q.find('"') {
                set.insert(q[..end].to_owned());
                rest = &q[end + 1..];
            }
        }
    }
    Some(set)
}

/// Session-scoped Recomp Achievements client + local unlock persistence + HUD toasts.
pub struct Achievements {
    addr: Option<String>,
    conn: Option<Transport>,
    retry_at: Instant,
    queue: VecDeque<String>,
    qoff: usize,
    inbuf: Vec<u8>,
    frame: u64,
    quiet: bool,
    quiet_at_frame: Option<u64>,
    handshake_synced: bool,
    test: Option<TestMode>,
    last_presence: String,
    last_presence_at: Option<Instant>,
    sent_live_events: BTreeSet<String>,
    sent_earlier_events: BTreeSet<String>,
    sent_casual_reasons: BTreeSet<String>,
    store: LocalStore,
    persist_disk: bool,
    toasts: Vec<AchievementToast>,
}

impl Achievements {
    /// Initializes Recomp Achievements from `RL_SESSION` (or `RL_ACH_TEST` when
    /// running outside RecompLauncher) and loads local standalone progress.
    pub fn new() -> Self {
        let session = std::env::var("RL_SESSION").ok().filter(|s| !s.trim().is_empty());
        Self::with_session(session, true)
    }

    /// Creates a client bound to an explicit session address (used by tests).
    pub fn with_session(session: Option<String>, load_disk: bool) -> Self {
        let test = if session.is_none() { TestMode::from_env() } else { None };
        let store = if load_disk { load_local_store() } else { LocalStore::default() };
        let mut ach = Self {
            addr: session,
            conn: None,
            retry_at: Instant::now(),
            queue: VecDeque::new(),
            qoff: 0,
            inbuf: Vec::new(),
            frame: 0,
            quiet: false,
            quiet_at_frame: None,
            handshake_synced: false,
            test,
            last_presence: String::new(),
            last_presence_at: None,
            sent_live_events: BTreeSet::new(),
            sent_earlier_events: BTreeSet::new(),
            sent_casual_reasons: BTreeSet::new(),
            store,
            persist_disk: load_disk,
            toasts: Vec::new(),
        };
        if let Some(addr) = ach.addr.clone() {
            if let Some(conn) = Transport::connect(&addr, true) {
                ach.conn = Some(conn);
                ach.push_front(ach.hello_line());
                ach.flush();
            } else {
                ach.retry_at = Instant::now() + RETRY_INTERVAL;
            }
        }
        ach
    }

    fn save_store(&self) {
        if self.persist_disk {
            save_local_store(&self.store);
        }
    }

    fn hello_line(&self) -> String {
        format!(
            "{{\"t\":\"hello\",\"sdk\":{},\"console\":\"\",\"memory\":false,\"game\":{},\"version\":{}}}\n",
            SDK_VERSION,
            json_str(GAME_ID),
            json_str(env!("CARGO_PKG_VERSION")),
        )
    }

    fn push_front(&mut self, line: String) {
        if self.queue.len() >= QUEUE_MAX {
            self.queue.pop_back();
        }
        self.queue.push_front(line);
        self.qoff = 0;
    }

    fn send_line(&mut self, line: String, keep_offline: bool) {
        if self.addr.is_none() {
            return;
        }
        if keep_offline || self.conn.is_some() {
            if self.queue.len() < QUEUE_MAX {
                self.queue.push_back(line);
            }
        }
        self.flush();
    }

    fn close_conn(&mut self) {
        self.conn = None;
        self.qoff = 0;
        self.inbuf.clear();
    }

    fn try_reconnect(&mut self) {
        let Some(addr) = self.addr.as_deref() else { return };
        if self.conn.is_some() || Instant::now() < self.retry_at {
            return;
        }
        self.retry_at = Instant::now() + RETRY_INTERVAL;
        if let Some(conn) = Transport::connect(addr, false) {
            self.conn = Some(conn);
            self.qoff = 0;
            self.inbuf.clear();
            self.quiet_at_frame = None;
            self.handshake_synced = false;
            self.last_presence.clear();
            self.push_front(self.hello_line());
        }
    }

    fn flush(&mut self) {
        self.try_reconnect();
        while let Some(front) = self.queue.front() {
            let Some(conn) = self.conn.as_mut() else { break };
            let bytes = front.as_bytes();
            let slice = &bytes[self.qoff..];
            match conn.write_some(slice) {
                Ok(0) => break,
                Ok(n) => {
                    self.qoff += n;
                    if self.qoff >= bytes.len() {
                        self.queue.pop_front();
                        self.qoff = 0;
                    }
                }
                Err(()) => {
                    self.close_conn();
                    break;
                }
            }
        }
    }

    fn pump_incoming(&mut self) {
        if self.conn.is_none() {
            return;
        }
        let mut chunk = [0u8; 4096];
        loop {
            let Some(conn) = self.conn.as_mut() else { break };
            match conn.read_some(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if self.inbuf.len() + n > MAX_INBUF {
                        self.inbuf.clear();
                        continue;
                    }
                    self.inbuf.extend_from_slice(&chunk[..n]);
                }
                Err(()) => {
                    self.close_conn();
                    break;
                }
            }
        }
        while let Some(pos) = self.inbuf.iter().position(|&b| b == b'\n') {
            let raw = self.inbuf.drain(..=pos).collect::<Vec<u8>>();
            if let Ok(line) = std::str::from_utf8(&raw[..raw.len().saturating_sub(1)]) {
                self.handle_incoming_line(line.trim());
            }
        }
    }

    fn handle_incoming_line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        match val.get("t").and_then(serde_json::Value::as_str) {
            Some("quiet") => {
                self.quiet = true;
                self.toasts.clear();
                if self.quiet_at_frame.is_none() {
                    self.quiet_at_frame = Some(self.frame);
                }
            }
            Some("list") => {
                if let Some(unlocked) = val.get("unlocked").and_then(serde_json::Value::as_array) {
                    let mut store_changed = false;
                    for item in unlocked {
                        if let Some(id) = item.as_u64().and_then(|n| u32::try_from(n).ok()) {
                            if let Some(def) = ACHIEVEMENTS.iter().find(|a| a.id == id) {
                                // Launcher already has this achievement Ranked; skip redundant
                                // `earlier: true` replay and mirror it locally for the menu UI.
                                self.sent_earlier_events.insert(def.event.to_owned());
                                if self.store.unlocked.insert(def.event.to_owned()) {
                                    store_changed = true;
                                }
                            }
                        }
                    }
                    if store_changed {
                        self.save_store();
                    }
                }
                self.send_line(
                    "{\"t\":\"list_ok\",\"rules\":0,\"boards\":0,\"presence\":false}\n".to_owned(),
                    false,
                );
                if !self.handshake_synced {
                    self.handshake_synced = true;
                    self.replay_local_unlocked_earlier();
                }
            }
            _ => {}
        }
    }

    /// Replays every known achievement already persisted in `LocalStore` to
    /// RecompLauncher with `"earlier": true` (deduplicated per session).
    fn replay_local_unlocked_earlier(&mut self) {
        if self.store.gems_mask != 0 {
            self.unlock_earlier("first_gem");
        }
        if (self.store.gems_mask & 0x07) == 0x07 {
            self.unlock_earlier("gem_rainbow");
        }
        if (self.store.powerups_mask & 0x1f) == 0x1f {
            self.unlock_earlier("all_powerups");
        }
        let events: Vec<&'static str> = ACHIEVEMENTS
            .iter()
            .filter(|def| self.store.unlocked.contains(def.event))
            .map(|def| def.event)
            .collect();
        for event in events {
            self.unlock_earlier(event);
        }
    }

    /// True when RecompLauncher asked the game to hide its own achievement toasts.
    pub fn quiet_toasts(&self) -> bool {
        self.quiet
    }

    /// Active standalone achievement unlock toasts for HUD rendering.
    pub fn active_toasts(&self) -> &[AchievementToast] {
        &self.toasts
    }

    /// True if the achievement identified by `event` has been unlocked locally.
    pub fn is_unlocked(&self, event: &str) -> bool {
        self.store.unlocked.contains(event)
    }

    /// Number of unlocked achievements (`0..=ACHIEVEMENTS.len()`).
    pub fn unlocked_count(&self) -> usize {
        ACHIEVEMENTS.iter().filter(|a| self.store.unlocked.contains(a.event)).count()
    }

    /// Earned achievement points and total available points.
    pub fn points_summary(&self) -> (u32, u32) {
        let mut earned = 0;
        let mut total = 0;
        for a in ACHIEVEMENTS {
            total += a.points;
            if self.store.unlocked.contains(a.event) {
                earned += a.points;
            }
        }
        (earned, total)
    }

    /// True when every `progression` achievement and at least one `win` achievement are unlocked.
    pub fn is_beaten(&self) -> bool {
        let all_prog = ACHIEVEMENTS
            .iter()
            .filter(|a| a.kind == Some("progression"))
            .all(|a| self.store.unlocked.contains(a.event));
        let any_win = ACHIEVEMENTS
            .iter()
            .filter(|a| a.kind == Some("win"))
            .any(|a| self.store.unlocked.contains(a.event));
        all_prog && any_win
    }

    /// True when every non-bonus achievement has been unlocked.
    pub fn is_mastered(&self) -> bool {
        ACHIEVEMENTS
            .iter()
            .filter(|a| !a.bonus)
            .all(|a| self.store.unlocked.contains(a.event))
    }

    /// Collected gem tier bitmask (`bit 0` Yellow, `bit 1` Red, `bit 2` Green).
    pub fn gems_mask(&self) -> u8 {
        self.store.gems_mask
    }

    /// Equipped Laser-Washing Powder suit bitmask (`bits 0..=4`).
    pub fn powerups_mask(&self) -> u8 {
        self.store.powerups_mask
    }

    /// True when connected live to a RecompLauncher achievement session.
    pub fn is_connected_to_launcher(&self) -> bool {
        self.conn.is_some()
    }

    /// Advances the frame counter, reads launcher messages, flushes queued lines,
    /// and expires finished HUD toasts. Call once per rendered frame.
    pub fn tick(&mut self) {
        self.frame = self.frame.saturating_add(1);
        self.pump_incoming();
        // Events-only lists without leaderboards only receive `quiet` (never `list`);
        // after a short grace window for `list`, replay local unlocks automatically.
        if !self.handshake_synced
            && self
                .quiet_at_frame
                .is_some_and(|f| self.frame.saturating_sub(f) >= 15)
        {
            self.handshake_synced = true;
            self.replay_local_unlocked_earlier();
        }
        self.flush();
        self.toasts.retain(|t| !t.is_expired());
    }

    /// Notifies RecompLauncher that a save was loaded, then reports any
    /// achievements already satisfied by `save` or `saves/achievements.toml`
    /// with `earlier: true` (Casual).
    pub fn on_save_loaded(&mut self, save: &SaveState) {
        let line = format!("{{\"t\":\"save_loaded\",\"frame\":{}}}\n", self.frame);
        if let Some(tm) = &mut self.test {
            tm.say("Save loaded: unlocks in the next few seconds count as Casual");
        }
        self.send_line(line, true);
        self.sync_save_milestones(save, false);
        self.replay_local_unlocked_earlier();
    }

    /// Marks the current session as Casual (cheats, quicksave/save-state, sandbox).
    pub fn on_casual(&mut self, reason: &str) {
        if !self.sent_casual_reasons.insert(reason.to_owned()) {
            return;
        }
        if let Some(tm) = &mut self.test {
            tm.say(&format!("From now on unlocks count as Casual ({reason})"));
        }
        let line = format!("{{\"t\":\"casual\",\"reason\":{}}}\n", json_str(reason));
        self.send_line(line, true);
    }

    /// Fires a live achievement event (and shows an in-game toast if standalone).
    pub fn unlock(&mut self, event: &str) {
        if self.sent_live_events.insert(event.to_owned()) {
            if let Some(tm) = &mut self.test {
                let def = find_by_event(event);
                match (&tm.known_events, def) {
                    (Some(set), _) if !set.contains(event) => {
                        tm.say(&format!(
                            "PROBLEM: event \"{event}\" isn't on your list, so it unlocks nothing."
                        ));
                    }
                    (_, Some(d)) => {
                        tm.say(&format!(
                            "Unlocked #{} \"{}\" from event \"{event}\"",
                            d.id, d.title
                        ));
                    }
                    _ => tm.say(&format!("Event \"{event}\"")),
                }
            }
            let line = format!(
                "{{\"t\":\"event\",\"name\":{},\"frame\":{}}}\n",
                json_str(event),
                self.frame
            );
            self.send_line(line, true);
        }

        if self.store.unlocked.insert(event.to_owned()) {
            self.save_store();
            if !self.quiet {
                if let Some(def) = find_by_event(event) {
                    if self.toasts.len() >= 3 {
                        self.toasts.remove(0);
                    }
                    self.toasts.push(AchievementToast { def, spawned: Instant::now() });
                }
            }
        }
    }

    /// Reports an achievement the loaded save or local tracker already satisfied (`earlier: true`).
    /// Deduplicated per session separately from `sent_live_events`, so earning it live later
    /// still emits a live event that RecompLauncher can upgrade from Casual to Ranked.
    pub fn unlock_earlier(&mut self, event: &str) {
        if find_by_event(event).is_none() {
            return;
        }
        if self.store.unlocked.insert(event.to_owned()) {
            self.save_store();
        }
        if self.sent_live_events.contains(event)
            || !self.sent_earlier_events.insert(event.to_owned())
        {
            return;
        }
        if let Some(tm) = &mut self.test {
            if let Some(d) = find_by_event(event) {
                tm.say(&format!(
                    "Unlocked #{} \"{}\" from event \"{event}\" (already had it: kept, never Ranked)",
                    d.id, d.title
                ));
            }
        }
        let line = format!(
            "{{\"t\":\"event\",\"name\":{},\"earlier\":true,\"frame\":{}}}\n",
            json_str(event),
            self.frame
        );
        self.send_line(line, true);
    }

    /// Submits a leaderboard score (board 1 = Total Campaign Score, board 2 = Best World Score).
    pub fn submit_leaderboard(&mut self, board_id: u32, value: i32) {
        if value <= 0 {
            return;
        }
        if let Some(tm) = &mut self.test {
            tm.say(&format!("Leaderboard #{board_id}: {value}"));
        }
        let line = format!(
            "{{\"t\":\"lboard\",\"id\":{board_id},\"value\":{value},\"frame\":{}}}\n",
            self.frame
        );
        self.send_line(line, true);
    }

    /// Updates RecompLauncher's rich presence line (throttled to every 5s when changed).
    pub fn set_presence(&mut self, text: &str) {
        if text.is_empty() || text == self.last_presence {
            return;
        }
        if self
            .last_presence_at
            .is_some_and(|t| t.elapsed() < PRESENCE_MIN_INTERVAL)
        {
            return;
        }
        self.last_presence = text.to_owned();
        self.last_presence_at = Some(Instant::now());
        if let Some(tm) = &mut self.test {
            tm.say(&format!("Now playing: {text}"));
        }
        let line = format!("{{\"t\":\"presence\",\"text\":{}}}\n", json_str(text));
        self.send_line(line, false);
    }

    /// Records newly collected gem tier bits (bit 0 = Yellow, bit 1 = Red, bit 2 = Green).
    pub fn record_gems(&mut self, mask: u8) {
        let relevant = mask & 0x07;
        if relevant == 0 {
            return;
        }
        let prev = self.store.gems_mask;
        self.store.gems_mask |= relevant;
        if self.store.gems_mask != prev {
            self.save_store();
        }
        self.unlock("first_gem");
        if (self.store.gems_mask & 0x07) == 0x07 {
            self.unlock("gem_rainbow");
        }
    }

    /// Records equipping a Laser-Washing Powder combat fatigue (`0..=4`).
    pub fn record_powerup(&mut self, kind: u8) {
        if kind >= 5 {
            return;
        }
        let bit = 1u8 << kind;
        let prev = self.store.powerups_mask;
        self.store.powerups_mask |= bit;
        if self.store.powerups_mask != prev {
            self.save_store();
        }
        if (self.store.powerups_mask & 0x1f) == 0x1f {
            self.unlock("all_powerups");
        }
    }

    fn unlock_milestone(&mut self, event: &str, live: bool) {
        if live {
            self.unlock(event);
        } else {
            self.unlock_earlier(event);
        }
    }

    /// Evaluates collectible, highway, world completion, endgame, and score milestones
    /// from `save`. When `live` is `false` (save-load sync), sends `earlier: true`.
    pub fn sync_save_milestones(&mut self, save: &SaveState, live: bool) {
        let has_stage = |id: &str| save.completed_levels.contains(id);

        if !live {
            // Backfill gem and mandatory campaign combat-fatigue masks for saves created
            // before `achievements.toml` existed or transferred without it.
            let mut store_changed = false;
            if save.total_score() > 0
                && save
                    .stage_progress
                    .get("knaar_10")
                    .is_some_and(|p| p.secrets.contains("knaar_10_green_gem"))
                && (self.store.gems_mask & 0x07) != 0x07
            {
                self.store.gems_mask |= 0x07;
                store_changed = true;
            }
            let mut inferred_pw = 0u8;
            if has_stage("wood_11")
                || has_stage("wood_10")
                || has_stage("wood_50")
                || has_stage("sk8_10")
                || save.furthest_env() >= 3
            {
                inferred_pw |= 1 << 0; // Vortex
            }
            if has_stage("wood_19")
                || has_stage("wood_50")
                || has_stage("sk8_10")
                || save.furthest_env() >= 3
            {
                inferred_pw |= 1 << 4; // Heavy Metal Fist
            }
            if has_stage("swamp_50") || has_stage("swamp_51") || save.furthest_env() >= 4 {
                inferred_pw |= 1 << 2; // LockJaw
            }
            if has_stage("moor_30")
                || has_stage("moor_60")
                || has_stage("mount_50")
                || has_stage("sk8_20")
                || save.furthest_env() >= 5
            {
                inferred_pw |= (1 << 1) | (1 << 3); // Throttle Copter + Shock Rocket
            }
            if save.end_of_game {
                inferred_pw = 0x1f;
            }
            if (self.store.powerups_mask | inferred_pw) != self.store.powerups_mask {
                self.store.powerups_mask |= inferred_pw;
                store_changed = true;
            }
            if store_changed {
                self.save_store();
            }
        }

        if save.total_score() > 0 || self.store.gems_mask != 0 {
            self.unlock_milestone("first_gem", live);
        }
        if (self.store.gems_mask & 0x07) == 0x07 {
            self.unlock_milestone("gem_rainbow", live);
        }
        if (self.store.powerups_mask & 0x1f) == 0x1f {
            self.unlock_milestone("all_powerups", live);
        }

        let counts = save.campaign_counts();
        let cages = counts.cages_found.max(save.total_cages().max(0) as usize);
        if cages >= 1 {
            self.unlock_milestone("first_cage", live);
        }
        if cages >= 30 {
            self.unlock_milestone("half_cages", live);
        }
        if cages >= r3_sim::campaign::TOTAL_CAMPAIGN_CAGES as usize {
            self.unlock_milestone("all_cages", live);
        }
        if counts.secrets_found >= 1 {
            self.unlock_milestone("first_secret", live);
        }
        if counts.secrets_found >= r3_sim::campaign::TOTAL_CAMPAIGN_SECRETS {
            self.unlock_milestone("all_secrets", live);
        }
        if counts.matuvus_found >= 1 {
            self.unlock_milestone("first_matuvu", live);
        }
        if counts.matuvus_found >= r3_sim::campaign::TOTAL_CAMPAIGN_MATUVUS {
            self.unlock_milestone("all_matuvus", live);
        }
        if counts.tribelles_found >= 1 {
            self.unlock_milestone("first_tribelle", live);
        }
        if counts.tribelles_found >= r3_sim::campaign::TOTAL_CAMPAIGN_TRIBELLES {
            self.unlock_milestone("all_tribelles", live);
        }

        let sk8_count = ["sk8_00", "sk8_10", "sk8_20"]
            .into_iter()
            .filter(|id| has_stage(id))
            .count();
        if sk8_count >= 1 {
            self.unlock_milestone("highway_clear", live);
        }
        if sk8_count >= 3 {
            self.unlock_milestone("all_highways", live);
        }

        if has_stage("sk8_00") || has_stage("menu_00") || save.furthest_env() >= 2 {
            self.unlock_milestone("world_fairy_council", live);
        }
        if has_stage("wood_50") || has_stage("sk8_10") || save.furthest_env() >= 3 {
            self.unlock_milestone("world_clearleaf", live);
        }
        if has_stage("swamp_51") || save.furthest_env() >= 4 {
            self.unlock_milestone("world_bog", live);
        }
        if has_stage("moor_60") || has_stage("sk8_20") || save.furthest_env() >= 5 {
            self.unlock_milestone("world_livid", live);
        }
        if has_stage("knaar_60") || has_stage("knaar_70") || save.furthest_env() >= 6 {
            self.unlock_milestone("world_knaaren", live);
        }
        if has_stage("flash_10") || save.furthest_env() >= 7 {
            self.unlock_milestone("world_shortcut", live);
        }
        if has_stage("mount_4x") || save.furthest_env() >= 8 {
            self.unlock_milestone("world_summit", live);
        }
        if has_stage("fact_22") || save.furthest_env() >= 9 {
            self.unlock_milestone("world_hq", live);
        }
        if save.end_of_game || has_stage("lept_15") {
            self.unlock_milestone("beat_game", live);
        }

        if live {
            let total_score = save.total_score();
            if total_score > self.store.best_total_score {
                self.store.best_total_score = total_score;
                self.save_store();
                self.submit_leaderboard(1, total_score);
            }
            let best_world = (1u8..=9)
                .map(|env| save.world_score(env))
                .max()
                .unwrap_or(0);
            if best_world > self.store.best_world_score {
                self.store.best_world_score = best_world;
                self.save_store();
                self.submit_leaderboard(2, best_world);
            }
        }
    }

    /// Flushes queued messages for up to 250ms and closes the launcher channel.
    pub fn shutdown(&mut self) {
        let deadline = Instant::now() + Duration::from_millis(250);
        while !self.queue.is_empty() && self.conn.is_some() && Instant::now() < deadline {
            self.flush();
            if !self.queue.is_empty() && self.conn.is_some() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.close_conn();
        self.addr = None;
        if let Some(tm) = &mut self.test {
            tm.say("Test Mode: game closed");
        }
    }
}

impl Drop for Achievements {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn achievements_catalog_matches_root_achievements_json() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("achievements.json");
        let text = std::fs::read_to_string(&manifest_path)
            .expect("root achievements.json must exist");
        let root: serde_json::Value =
            serde_json::from_str(&text).expect("root achievements.json must be valid JSON");
        assert_eq!(root.get("format").and_then(serde_json::Value::as_u64), Some(1));
        assert_eq!(root.get("game").and_then(serde_json::Value::as_str), Some(GAME_ID));
        assert_eq!(root.get("source").and_then(serde_json::Value::as_str), Some("events"));
        assert_eq!(root.get("console").and_then(serde_json::Value::as_str), Some("pc"));
        assert_eq!(root.get("versions").and_then(serde_json::Value::as_str), Some(">=1.9.0"));

        const VALID_ICONS: &[&str] = &[
            "anchor", "award", "bolt", "bomb", "book", "bug", "build", "car", "castle", "coins",
            "compass", "controller", "crosshair", "crown", "dice", "done", "endless", "fast",
            "fish", "flag", "flame", "gem", "ghost", "gift", "heart", "hourglass", "key", "leaf",
            "magic", "map", "medal", "moon", "mountain", "music", "puzzle", "rocket", "secret",
            "shield", "skull", "slow", "sparkles", "star", "steps", "sun", "sword", "swords",
            "target", "timer", "together", "trophy", "unlock",
        ];
        const VALID_COLORS: &[&str] = &[
            "gold", "orange", "red", "pink", "purple", "blue", "cyan", "green", "gray",
        ];
        const VALID_POINTS: &[u32] = &[5, 10, 25, 50];
        const VALID_TYPES: &[&str] = &["progression", "win", "missable"];
        const VALID_LB_FORMATS: &[&str] = &[
            "score", "time", "frames", "millisecs", "seconds", "minutes", "value",
        ];

        let json_entries = root
            .get("achievements")
            .and_then(serde_json::Value::as_array)
            .expect("achievements.json must contain an achievements array");
        assert_eq!(json_entries.len(), ACHIEVEMENTS.len());

        let mut ids = BTreeSet::new();
        let mut events = BTreeSet::new();
        for (def, entry) in ACHIEVEMENTS.iter().zip(json_entries.iter()) {
            assert!(VALID_POINTS.contains(&def.points), "invalid points on {}", def.event);
            assert!(ids.insert(def.id), "duplicate id {}", def.id);
            assert!(events.insert(def.event), "duplicate event {}", def.event);
            assert!(def.title.chars().count() <= 80, "title too long on {}", def.event);
            assert!(def.description.chars().count() <= 240, "description too long on {}", def.event);
            assert!(def.event.len() <= 80, "event too long: {}", def.event);
            assert!(
                def.event
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-')),
                "invalid event characters in {}",
                def.event
            );
            if let Some(kind) = def.kind {
                assert!(VALID_TYPES.contains(&kind), "invalid type {kind} on {}", def.event);
            }

            let (icon_name, icon_color) = def.icon.split_once(':').unwrap_or((def.icon, ""));
            assert!(
                VALID_ICONS.contains(&icon_name),
                "invalid RecompLauncher icon name `{icon_name}` on {}",
                def.event
            );
            if !icon_color.is_empty() {
                assert!(
                    VALID_COLORS.contains(&icon_color),
                    "invalid RecompLauncher icon color `{icon_color}` on {}",
                    def.event
                );
            }

            assert_eq!(entry.get("id").and_then(serde_json::Value::as_u64), Some(u64::from(def.id)));
            assert_eq!(entry.get("event").and_then(serde_json::Value::as_str), Some(def.event));
            assert_eq!(entry.get("title").and_then(serde_json::Value::as_str), Some(def.title));
            assert_eq!(
                entry.get("description").and_then(serde_json::Value::as_str),
                Some(def.description)
            );
            assert_eq!(
                entry.get("points").and_then(serde_json::Value::as_u64),
                Some(u64::from(def.points))
            );
            assert_eq!(entry.get("type").and_then(serde_json::Value::as_str), def.kind);
            assert_eq!(
                entry.get("bonus").and_then(serde_json::Value::as_bool).unwrap_or(false),
                def.bonus
            );
            assert_eq!(entry.get("icon").and_then(serde_json::Value::as_str), Some(def.icon));

            for lang in crate::settings::Language::ALL {
                let title = def.title_in(lang);
                let desc = def.description_in(lang);
                assert!(!title.is_empty(), "empty localized title for {} in {lang:?}", def.event);
                assert!(!desc.is_empty(), "empty localized description for {} in {lang:?}", def.event);
                if lang == crate::settings::Language::English {
                    assert_eq!(title, def.title);
                    assert_eq!(desc, def.description);
                }
            }
        }
        assert_eq!(ids.len(), 26);

        let boards = root
            .get("leaderboards")
            .and_then(serde_json::Value::as_array)
            .expect("achievements.json must contain a leaderboards array");
        assert_eq!(boards.len(), 2);
        let mut board_ids = BTreeSet::new();
        for b in boards {
            let bid = b.get("id").and_then(serde_json::Value::as_u64).expect("board id");
            assert!(board_ids.insert(bid), "duplicate leaderboard id {bid}");
            let title = b.get("title").and_then(serde_json::Value::as_str).expect("board title");
            let desc = b.get("description").and_then(serde_json::Value::as_str).unwrap_or("");
            let fmt = b.get("format").and_then(serde_json::Value::as_str).expect("board format");
            assert!(!title.is_empty() && title.chars().count() <= 60);
            assert!(desc.chars().count() <= 160);
            assert!(VALID_LB_FORMATS.contains(&fmt), "invalid leaderboard format {fmt}");
            assert!(b.get("lower_is_better").and_then(serde_json::Value::as_bool).is_some());
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_channel_replays_local_store_and_save_milestones_without_duplicates() {
        use std::io::{BufRead, BufReader};
        use std::os::unix::net::UnixListener;

        let dir = std::env::temp_dir().join(format!("rh-ach-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("rl.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut lines = Vec::new();
            let mut buf = String::new();
            while reader.read_line(&mut buf).unwrap_or(0) > 0 {
                let trimmed = buf.trim().to_owned();
                if trimmed.contains("\"t\":\"hello\"") {
                    let _ = stream.write_all(b"{\"t\":\"quiet\"}\n");
                    // Simulate launcher already holding #1 (`first_gem`) as Ranked.
                    let _ = stream.write_all(
                        b"{\"t\":\"list\",\"achievements\":[],\"unlocked\":[1],\"leaderboards\":[]}\n",
                    );
                    let _ = stream.flush();
                }
                lines.push(trimmed);
                buf.clear();
            }
            lines
        });

        let mut ach = Achievements::with_session(Some(sock.to_string_lossy().into_owned()), false);
        ach.store.unlocked.insert("first_gem".to_owned());
        ach.store.unlocked.insert("gem_rainbow".to_owned());
        ach.store.unlocked.insert("skip_cutscene".to_owned());
        ach.store.unlocked.insert("classic_toggle".to_owned());
        ach.store.gems_mask = 0x07;
        ach.store.powerups_mask = 22; // 0b10110 (3 of 5 before campaign backfill)

        for _ in 0..30 {
            ach.tick();
            if ach.handshake_synced {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ach.handshake_synced, "handshake must replay LocalStore unlocks on list/quiet");

        // Build a complete 100% campaign save matching a finished playthrough.
        let mut save = SaveState::default();
        save.end_of_game = true;
        save.current_env = 9;
        save.scores[0] = 850_736;
        save.scores[2] = 153_679;
        save.cages[0] = r3_sim::campaign::TOTAL_CAMPAIGN_CAGES;
        for st in r3_sim::campaign::all_stages() {
            save.completed_levels.insert(st.id.to_owned());
            save.unlocked_levels.insert(st.id.to_owned());
            let mut prog = r3_sim::StageProgress::default();
            for i in 0..st.cages {
                prog.cages.insert(format!("cage_{i}"));
            }
            for i in 0..st.matuvus {
                prog.matuvus.insert(format!("matuvu_{i}"));
            }
            for i in 0..st.tribelles {
                prog.tribelles.insert(format!("tribelle_{i}"));
            }
            for i in 0..st.secrets {
                prog.secrets.insert(format!("secret_{i}"));
            }
            if !prog.is_empty() {
                save.stage_progress.insert(st.id.to_owned(), prog);
            }
        }

        // Loading the save twice must emit each earlier event at most once.
        ach.on_save_loaded(&save);
        ach.on_save_loaded(&save);
        // Earning an earlier-synced achievement live must still emit a live event (no `earlier`).
        ach.unlock("skip_cutscene");
        ach.shutdown();

        let got = server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        let parsed: Vec<serde_json::Value> = got
            .iter()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        let earlier_events: Vec<&str> = parsed
            .iter()
            .filter(|v| {
                v.get("t").and_then(serde_json::Value::as_str) == Some("event")
                    && v.get("earlier").and_then(serde_json::Value::as_bool) == Some(true)
            })
            .filter_map(|v| v.get("name").and_then(serde_json::Value::as_str))
            .collect();
        let unique_earlier: BTreeSet<&str> = earlier_events.iter().copied().collect();
        assert_eq!(
            earlier_events.len(),
            unique_earlier.len(),
            "earlier events must never be sent twice in one session: {earlier_events:?}"
        );
        // #1 (`first_gem`) was already reported in `list.unlocked`, and #25 (`photo_snap`)
        // was never earned, so exactly 24 unique earlier events should be emitted.
        assert!(!unique_earlier.contains("first_gem"));
        assert!(!unique_earlier.contains("photo_snap"));
        assert!(unique_earlier.contains("gem_rainbow"));
        assert!(unique_earlier.contains("skip_cutscene"));
        assert!(unique_earlier.contains("classic_toggle"));
        assert!(unique_earlier.contains("all_powerups"));
        assert!(unique_earlier.contains("all_cages"));
        assert!(unique_earlier.contains("all_secrets"));
        assert!(unique_earlier.contains("all_matuvus"));
        assert!(unique_earlier.contains("all_tribelles"));
        assert!(unique_earlier.contains("all_highways"));
        assert!(unique_earlier.contains("beat_game"));
        assert_eq!(unique_earlier.len(), 24);

        // Live upgrade after earlier replay must emit without `"earlier": true`.
        assert!(parsed.iter().any(|v| {
            v.get("t").and_then(serde_json::Value::as_str) == Some("event")
                && v.get("name").and_then(serde_json::Value::as_str) == Some("skip_cutscene")
                && v.get("earlier").is_none()
        }));

        // Local state should show all 24 main achievements (Mastered + Beaten) + classic_toggle.
        assert_eq!(ach.powerups_mask(), 0x1f);
        assert_eq!(ach.unlocked_count(), 25);
        assert!(ach.is_beaten());
        assert!(ach.is_mastered());
        assert!(!ach.is_unlocked("photo_snap"));
    }

    #[cfg(unix)]
    #[test]
    fn unix_channel_sends_hello_events_presence_lboard_and_honors_quiet() {
        use std::io::{BufRead, BufReader};
        use std::os::unix::net::UnixListener;

        let dir = std::env::temp_dir().join(format!("rh-ach-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("rl.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut lines = Vec::new();
            let mut buf = String::new();
            while reader.read_line(&mut buf).unwrap_or(0) > 0 {
                let trimmed = buf.trim().to_owned();
                if trimmed.contains("\"t\":\"hello\"") {
                    let _ = stream.write_all(b"{\"t\":\"quiet\"}\n");
                    let _ = stream.write_all(b"{\"t\":\"list\",\"achievements\":[]}\n");
                    let _ = stream.flush();
                }
                lines.push(trimmed);
                buf.clear();
            }
            lines
        });

        let mut ach = Achievements::with_session(Some(sock.to_string_lossy().into_owned()), false);
        for _ in 0..20 {
            ach.tick();
            if ach.quiet_toasts() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ach.quiet_toasts(), "launcher quiet message must silence local toasts");
        ach.record_gems(0b111);
        ach.unlock("skip_cutscene");
        ach.submit_leaderboard(1, 42_000);
        ach.set_presence("Clearleaf Forest — Hoodlum Outpost (12/60 Cages)");
        ach.on_casual("cheats");
        ach.shutdown();

        let got = server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(got.iter().any(|l| l.contains("\"t\":\"hello\"") && l.contains("\"sdk\":1")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"list_ok\"")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"event\"") && l.contains("\"name\":\"first_gem\"")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"event\"") && l.contains("\"name\":\"gem_rainbow\"")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"event\"") && l.contains("\"name\":\"skip_cutscene\"")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"lboard\"") && l.contains("\"value\":42000")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"presence\"") && l.contains("Clearleaf Forest")));
        assert!(got.iter().any(|l| l.contains("\"t\":\"casual\"") && l.contains("\"reason\":\"cheats\"")));
        assert!(ach.active_toasts().is_empty(), "quiet mode must not enqueue local toasts");
    }
}
