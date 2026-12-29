//! Canonical Rayman 3 campaign progression manifest (all 9 worlds and their
//! exact ordered stage chain, cover textures, and verified collectible/secret
//! totals extracted directly from `Gamedatabin` level scripts).

/// A single level/stage in the Rayman 3 main campaign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CampaignStage {
    /// Canonical lowercase level name in `Gamedatabin` (e.g. `"intro_10"`).
    pub id: &'static str,
    /// Human-readable stage title for UI and pause menus.
    pub title: &'static str,
    /// World / environment number (`1..=9`, matching `"global".Int_123`).
    pub env: u8,
    /// False for non-gameplay epilogue maps (`staff` credits and `endgame`).
    pub playable: bool,
    /// Verified number of breakable Teensie cages in this stage (60 total).
    pub cages: u8,
    /// Verified number of hidden Matuvus (`NIK_mChameleon`) in this stage (40 total).
    pub matuvus: u8,
    /// Verified number of hidden Tribelles (`NIK_mTribelle`) in this stage (13 total).
    pub tribelles: u8,
    /// Verified number of optional secrets / secret-jingle rooms in this stage (16 total).
    pub secrets: u8,
}

impl CampaignStage {
    /// Total collectible/secret count tracked in this stage.
    pub fn total_collectibles(&self) -> u32 {
        u32::from(self.cages) + u32::from(self.matuvus) + u32::from(self.tribelles) + u32::from(self.secrets)
    }
}

/// One of the 9 main worlds of Rayman 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CampaignWorld {
    /// World / environment number (`1..=9`).
    pub env: u8,
    /// Official English world name.
    pub name: &'static str,
    /// Path inside `tex32_1.cnt` to this world's official Rayman 3 cover emblem.
    pub cover_texture: &'static str,
    /// Atmospheric RGB accent color for the world's Progress Hub card.
    pub accent_rgb: [u8; 3],
    /// Ordered stages belonging to this world.
    pub stages: &'static [CampaignStage],
}

impl CampaignWorld {
    /// First stage of this world.
    pub fn first_stage(&self) -> &'static CampaignStage {
        &self.stages[0]
    }

    /// Number of playable gameplay stages in this world (excluding `staff`/`endgame`).
    pub fn playable_count(&self) -> usize {
        self.stages.iter().filter(|s| s.playable).count()
    }

    pub fn total_cages(&self) -> usize {
        self.stages.iter().filter(|s| s.playable).map(|s| usize::from(s.cages)).sum()
    }

    pub fn total_matuvus(&self) -> usize {
        self.stages.iter().filter(|s| s.playable).map(|s| usize::from(s.matuvus)).sum()
    }

    pub fn total_tribelles(&self) -> usize {
        self.stages.iter().filter(|s| s.playable).map(|s| usize::from(s.tribelles)).sum()
    }

    pub fn total_secrets(&self) -> usize {
        self.stages.iter().filter(|s| s.playable).map(|s| usize::from(s.secrets)).sum()
    }
}

/// First stage of a brand-new Rayman 3 campaign.
pub const CAMPAIGN_START_LEVEL: &str = "intro_10";

/// Total number of Teensie cages across all 9 worlds of Rayman 3.
pub const TOTAL_CAMPAIGN_CAGES: i32 = 60;

/// Total number of hidden Matuvus (`NIK_mChameleon`) across all 9 worlds.
pub const TOTAL_CAMPAIGN_MATUVUS: usize = 40;

/// Total number of hidden Tribelles (`NIK_mTribelle`) across all 9 worlds.
pub const TOTAL_CAMPAIGN_TRIBELLES: usize = 13;

/// Total number of tracked optional secret rooms / secret-jingle puzzles across all 9 worlds.
pub const TOTAL_CAMPAIGN_SECRETS: usize = 15;

/// Complete, ordered Rayman 3 campaign graph from `intro_10` to `endgame`.
pub const CAMPAIGN_WORLDS: &[CampaignWorld] = &[
    CampaignWorld {
        env: 1,
        name: "The Fairy Council",
        cover_texture: "menu/mnu_jard.gf",
        accent_rgb: [0x82, 0xd8, 0xff],
        stages: &[
            CampaignStage { id: "intro_10", title: "Glade of Dreams", env: 1, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "intro_15", title: "Outer Council", env: 1, playable: true, cages: 0, matuvus: 1, tribelles: 0, secrets: 0 },
            CampaignStage { id: "intro_17", title: "Council Chambers", env: 1, playable: true, cages: 0, matuvus: 4, tribelles: 0, secrets: 1 },
            CampaignStage { id: "intro_20", title: "Heart of the World", env: 1, playable: true, cages: 0, matuvus: 2, tribelles: 2, secrets: 0 },
            CampaignStage { id: "menu_00", title: "Teensie Hall — Portal", env: 1, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 1 },
            CampaignStage { id: "sk8_00", title: "Teensie Highway I", env: 1, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
    CampaignWorld {
        env: 2,
        name: "Clearleaf Forest",
        cover_texture: "menu/mnu_fore.gf",
        accent_rgb: [0x5d, 0xd8, 0x7e],
        stages: &[
            CampaignStage { id: "wood_11", title: "Forest Clearing", env: 2, playable: true, cages: 2, matuvus: 2, tribelles: 0, secrets: 1 },
            CampaignStage { id: "wood_10", title: "Hoodlum Outpost", env: 2, playable: true, cages: 3, matuvus: 2, tribelles: 2, secrets: 0 },
            CampaignStage { id: "wood_19", title: "Doctor's Trail", env: 2, playable: true, cages: 4, matuvus: 2, tribelles: 2, secrets: 2 },
            CampaignStage { id: "wood_50", title: "Master Kaag", env: 2, playable: true, cages: 1, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "menu_10", title: "Otto Psi's Office", env: 2, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 1 },
            CampaignStage { id: "sk8_10", title: "Teensie Highway II", env: 2, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
    CampaignWorld {
        env: 3,
        name: "The Bog of Murk",
        cover_texture: "menu/mnu_mara.gf",
        accent_rgb: [0xa6, 0xd6, 0x4b],
        stages: &[
            CampaignStage { id: "swamp_60", title: "Misty Marsh", env: 3, playable: true, cages: 2, matuvus: 1, tribelles: 0, secrets: 0 },
            CampaignStage { id: "swamp_82", title: "Bégoniax's Bayou", env: 3, playable: true, cages: 2, matuvus: 1, tribelles: 0, secrets: 0 },
            CampaignStage { id: "swamp_81", title: "Swamp Rapids", env: 3, playable: true, cages: 1, matuvus: 1, tribelles: 0, secrets: 1 },
            CampaignStage { id: "swamp_83", title: "Count Razoff's Grounds", env: 3, playable: true, cages: 2, matuvus: 1, tribelles: 0, secrets: 0 },
            CampaignStage { id: "swamp_50", title: "Razoff's Mansion", env: 3, playable: true, cages: 1, matuvus: 1, tribelles: 0, secrets: 0 },
            CampaignStage { id: "swamp_51", title: "Razoff's Dungeon", env: 3, playable: true, cages: 1, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
    CampaignWorld {
        env: 4,
        name: "The Land of the Livid Dead",
        cover_texture: "menu/mnu_land.gf",
        accent_rgb: [0x92, 0xb8, 0xf2],
        stages: &[
            CampaignStage { id: "moor_00", title: "Livid Shores", env: 4, playable: true, cages: 4, matuvus: 1, tribelles: 0, secrets: 0 },
            CampaignStage { id: "moor_30", title: "Tower of the Dead", env: 4, playable: true, cages: 2, matuvus: 1, tribelles: 1, secrets: 0 },
            CampaignStage { id: "moor_60", title: "Céloche's Lake", env: 4, playable: true, cages: 3, matuvus: 2, tribelles: 0, secrets: 0 },
            CampaignStage { id: "moor_19", title: "Roméo's Courtyard", env: 4, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "menu_20", title: "Roméo Patti's Office", env: 4, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 1 },
            CampaignStage { id: "sk8_20", title: "Teensie Highway III", env: 4, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
    CampaignWorld {
        env: 5,
        name: "The Desert of the Knaaren",
        cover_texture: "menu/mnu_dese.gf",
        accent_rgb: [0xe6, 0x9b, 0x5c],
        stages: &[
            CampaignStage { id: "knaar_10", title: "Knaaren Caverns", env: 5, playable: true, cages: 2, matuvus: 0, tribelles: 0, secrets: 1 },
            CampaignStage { id: "knaar_20", title: "Underground Tunnels", env: 5, playable: true, cages: 2, matuvus: 3, tribelles: 0, secrets: 1 },
            CampaignStage { id: "knaar_30", title: "Halls of Trials", env: 5, playable: true, cages: 5, matuvus: 2, tribelles: 0, secrets: 0 },
            CampaignStage { id: "knaar_45", title: "Arena Antechamber", env: 5, playable: true, cages: 1, matuvus: 2, tribelles: 0, secrets: 0 },
            CampaignStage { id: "knaar_60", title: "Reflux the Knaaren", env: 5, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "knaar_69", title: "Path to the Leptys", env: 5, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "knaar_70", title: "Temple of the Leptys", env: 5, playable: true, cages: 2, matuvus: 0, tribelles: 0, secrets: 1 },
            CampaignStage { id: "menu_30", title: "Gonzo's Office", env: 5, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 1 },
        ],
    },
    CampaignWorld {
        env: 6,
        name: "The Longest Shortcut",
        cover_texture: "menu/mnu_abra.gf",
        accent_rgb: [0xff, 0xc8, 0x3d],
        stages: &[
            CampaignStage { id: "flash_20", title: "Hall of Doors", env: 6, playable: true, cages: 0, matuvus: 1, tribelles: 1, secrets: 0 },
            CampaignStage { id: "flash_30", title: "Crystal Mirrors", env: 6, playable: true, cages: 0, matuvus: 1, tribelles: 1, secrets: 0 },
            CampaignStage { id: "flash_10", title: "Teensie Shipyard", env: 6, playable: true, cages: 0, matuvus: 1, tribelles: 1, secrets: 1 },
        ],
    },
    CampaignWorld {
        env: 7,
        name: "The Summit Beyond the Clouds",
        cover_texture: "menu/mnu_mont.gf",
        accent_rgb: [0x9c, 0xe8, 0xff],
        stages: &[
            CampaignStage { id: "sea_10", title: "The Looming Sea", env: 7, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "mount_50", title: "Snowy Slopes", env: 7, playable: true, cages: 2, matuvus: 2, tribelles: 0, secrets: 0 },
            CampaignStage { id: "mount_4x", title: "Avalanche Run", env: 7, playable: true, cages: 1, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
    CampaignWorld {
        env: 8,
        name: "Hoodlum Headquarters",
        cover_texture: "menu/mnu_blac.gf",
        accent_rgb: [0xff, 0x7c, 0x45],
        stages: &[
            CampaignStage { id: "fact_40", title: "Outer Refinery", env: 8, playable: true, cages: 3, matuvus: 2, tribelles: 1, secrets: 0 },
            CampaignStage { id: "fact_50", title: "Plum Juice Factory", env: 8, playable: true, cages: 2, matuvus: 2, tribelles: 1, secrets: 0 },
            CampaignStage { id: "fact_55", title: "Lava Foundry", env: 8, playable: true, cages: 2, matuvus: 1, tribelles: 1, secrets: 0 },
            CampaignStage { id: "fact_34", title: "Boiler Room", env: 8, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "fact_22", title: "Horrible Machine", env: 8, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
    CampaignWorld {
        env: 9,
        name: "The Tower of the Leptys",
        cover_texture: "menu/mnu_donj.gf",
        accent_rgb: [0xc0, 0x86, 0xff],
        stages: &[
            CampaignStage { id: "tower_10", title: "Tower Ascent", env: 9, playable: true, cages: 4, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "tower_20", title: "Hoodlum Bastion", env: 9, playable: true, cages: 6, matuvus: 0, tribelles: 0, secrets: 1 },
            CampaignStage { id: "tower_30", title: "Upper Spire", env: 9, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "tower_40", title: "Reflux's Awakening", env: 9, playable: true, cages: 0, matuvus: 1, tribelles: 0, secrets: 1 },
            CampaignStage { id: "lept_15", title: "Final Battle", env: 9, playable: true, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "staff", title: "End Credits", env: 9, playable: false, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
            CampaignStage { id: "endgame", title: "Campaign Complete", env: 9, playable: false, cages: 0, matuvus: 0, tribelles: 0, secrets: 0 },
        ],
    },
];

/// Sound event IDs for Rayman 3's secret / riddle solved jingles
/// (`Play_MJ_Rm_01TrickA`, `Play_MJ_Rm_01TrickB`, `Play_MJ_Rm_01TrickC`).
pub fn is_trick_jingle_event(event_id: u32) -> bool {
    matches!(event_id, 0x003b_002c | 0x003b_002d | 0x003b_002e)
}

/// Maps a secret-jingle or secret-room actor trigger in `stage_id` to its
/// canonical deduplicated secret key (one key per tracked secret in
/// [`CampaignStage::secrets`]).
pub fn secret_key_for_trigger(stage_id: &str, actor_name: &str) -> Option<&'static str> {
    let stage = stage_id.trim();
    match (stage.to_ascii_lowercase().as_str(), actor_name) {
        ("intro_17", "MAN_mGenSoundJingle_MagicDoor_sctBiblio") => Some("intro_17_library"),
        ("menu_00", "FRG_GenGratPonctuel" | "FRG_SecreteDoor") => Some("menu_00_statue"),
        ("wood_11", "MAN_mGenSoundJingle_BreakDoor_Bonus") => Some("wood_11_bonus_door"),
        // Note: `wood_10`'s `MAN_mGenSoundJingle_Breakable_DoorGrotte` (`BEN_Gen_break_door_grotte`)
        // is a mandatory main-path Heavy Metal Fist progression cave door, and
        // `BEN_Gen_grat_superpick` is an unused self-referencing actor (no secret room).
        (
            "wood_19",
            "MAN_mGenSoundJingle_BonusTrappouille"
            | "DS1_Gen_levier_bonus_snipe"
            | "BEN_Gen_trapouille"
            | "BEN_superpicksnipe",
        ) => Some("wood_19_trapdoor"),
        ("wood_19", "MAN_mGenSoundJingle_BreakDoor_Bonus") => Some("wood_19_bonus_door"),
        (
            "menu_10",
            "FHF_NIK_SECRET"
            | "FRG_Pickup_Green"
            | "FRG_Pickup_Red_01"
            | "FRG_Pickup_Red_02"
            | "FRG_Pickup_Yellow_01"
            | "FRG_Pickup_Yellow_02"
            | "NIK_CamSecret",
        ) => Some("menu_10_secret"),
        (
            "swamp_81",
            "FRG_Barque_Secrete"
            | "FRG_Pickup_Secret_Green"
            | "FRG_Pickup_Secret_Red_01"
            | "FRG_Pickup_Secret_Red_02",
        ) => Some("swamp_81_secret_barge"),
        // Note: `moor_60`'s `MAN_NIK_mGenSoundJingle_BreakableDebut` (`XAP_SpoBreakDoor_Debut`)
        // and `IDA_mGenSoundJingle_SnipePower01` (`XAP_GenBoutonPoussoir_02`, opening the
        // mandatory 2nd-floor stone-tower doors & spawning the Throttle Copter sniper needed
        // to climb the tower) are mandatory main-path progression triggers, NOT secret rooms.
        ("menu_20", "FRG_GenGratPonctuel_Secret" | "FRG_SpoAutomaticDoor_Secret_Door") => {
            Some("menu_20_secret")
        }
        // Note: `knaar_10`'s `OLP_SwitchDalle_DoorSnipe`, `GST_SwitchDalle_PorteFin`,
        // and `IDA_mGenSoundJingle_JingleBreakDoor01` are mandatory main-path progression
        // puzzles/doors, NOT optional secrets. The stage's secret is the hidden
        // `SalleBonus` stone alcove containing the big Green Gem (`OLP_BigGreenPickup`).
        ("knaar_10", "OLP_BigGreenPickup") => Some("knaar_10_green_gem"),
        ("knaar_20", "OLP_GenDalleKnaaren") => Some("knaar_20_floor_riddle"),
        // Note: `knaar_70`'s `AHO_mGenSoundJingle_01BreakDoor` (`XAP_Porte_01`) is a
        // mandatory progression breakable door, NOT the secret chamber (`FRG_GenGratPonctuel_Secret`).
        (
            "knaar_70",
            "FRG_GenGratPonctuel_Secret"
            | "FRG_CamSecret"
            | "FRG_Pickup_Red_A"
            | "FRG_Pickup_Red_B"
            | "FRG_Pickup_Yellow_A"
            | "FRG_Pickup_Yellow_B"
            | "FRG_Pickup_Yellow_C"
            | "FRG_Pickup_Yellow_D"
            | "FRG_Pickup_Yellow_E",
        ) => Some("knaar_70_secret"),
        ("menu_30", "FRG_GenGratPonctuel_Secret") => Some("menu_30_secret"),
        (
            "flash_10",
            "FRG_SwitchPafAccu" | "FRG_GratPonctuel_Secret" | "FRG_SecretDoor" | "FRG_SecretFound",
        ) => Some("flash_10_secret"),
        // Note: `mount_50` (`PSY_NIK_mSpoBreakDoor_GI` / `PSY_NIK_mSpoBreakDoor_sorcier`),
        // `fact_40` (`OLP_BreakDoor_PONT` / `OLP_GenSpoBreakDoor`), `fact_50` (`OLP_SpoBreakDoor`),
        // and `tower_10` (`PSY_NIK_mSpoBreakDoor_firstdoor` / `PSY_NIK_mSpoBreakDoor_ForceEND`)
        // are mandatory main-path Heavy Metal Fist progression doors, NOT optional secret rooms.
        ("tower_20", "AHO_mGenSoundJingle_BreakDoorBonus") => Some("tower_20_secret"),
        (
            "tower_40",
            "YAM_mSecretDoor_I1"
            | "OLI_NIK_mSpoAutomaticDoor_Secret"
            | "OLI_pikupVert_Secret1"
            | "OLI_pikupVert_Secret2"
            | "OLI_pikupVert_Secret3"
            | "OLI_pikupVert_Secret4",
        ) => Some("tower_40_secret"),
        _ => None,
    }
}

/// Returns true if `model` is one of the 5 Teensie Cage AI models in Rayman 3.
pub fn is_cage_model(model: &str) -> bool {
    matches!(
        model,
        "ODA_mTeenWoodCage"
            | "ODA_mTeenMOutCage"
            | "ODA_mTeenMInCage"
            | "SET_mTeensy"
            | "SET_mTeensyGhost"
    )
}

/// Returns true ONLY for Rayman 3's menu-return sentinel maps (`menumap`, `menu_40`).
///
/// Crucially, `menu_00`, `menu_10`, `menu_20`, and `menu_30` are playable
/// Teensie Doctor intermission levels and MUST NOT be treated as menu exits!
pub fn is_return_to_menu_map(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(lower.as_str(), "menumap" | "menu_40")
}

/// Iterates over every stage in the campaign in canonical play order.
pub fn all_stages() -> impl Iterator<Item = &'static CampaignStage> {
    CAMPAIGN_WORLDS.iter().flat_map(|w| w.stages.iter())
}

/// Total number of playable gameplay stages across all 9 worlds (excluding `staff`/`endgame`).
pub fn playable_stage_count() -> usize {
    all_stages().filter(|s| s.playable).count()
}

/// Looks up a stage by level name (case-insensitive), returning its global
/// campaign index (`0..`), its parent world, and the stage descriptor.
pub fn find_stage(name: &str) -> Option<(usize, &'static CampaignWorld, &'static CampaignStage)> {
    let lower = name.trim().to_ascii_lowercase();
    let mut idx = 0usize;
    for world in CAMPAIGN_WORLDS {
        for stage in world.stages {
            if stage.id == lower {
                return Some((idx, world, stage));
            }
            idx += 1;
        }
    }
    None
}

/// Looks up a campaign world by environment number (`1..=9`).
pub fn world_by_env(env: u8) -> Option<&'static CampaignWorld> {
    CAMPAIGN_WORLDS.iter().find(|w| w.env == env)
}

/// Returns the next stage in the canonical campaign sequence, if any.
pub fn next_stage(name: &str) -> Option<&'static CampaignStage> {
    let (idx, _, _) = find_stage(name)?;
    all_stages().nth(idx + 1)
}

/// Human-readable label for any level name (campaign title or raw level ID).
pub fn display_stage_label(name: &str) -> String {
    if let Some((_, world, stage)) = find_stage(name) {
        format!("{} · {}", world.name, stage.title)
    } else {
        name.to_owned()
    }
}
