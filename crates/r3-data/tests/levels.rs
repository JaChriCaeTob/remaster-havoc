//! Loads every level of an installed copy of the game. Skipped when none is
//! found (set R3_DATA to the data folder to point at one).

use std::path::PathBuf;

use std::collections::HashSet;

use r3_data::cnt::CntArchive;
use r3_data::install;
use r3_data::level::memory::FileId;
use r3_data::level::scene::NodeKind;
use r3_data::level::{self, Level};

fn data() -> Option<PathBuf> {
    std::env::var_os("R3_DATA").map(PathBuf::from).or_else(install::guess)
}

#[test]
fn every_level_loads() {
    let Some(dir) = data() else {
        eprintln!("no installed game found, skipping");
        return;
    };
    let names = level::level_names(&dir).unwrap();
    // every texture a level names is in one of the texture archives
    let mut archived = HashSet::new();
    for archive in ["tex32_1.cnt", "tex32_2.cnt"] {
        let a = CntArchive::open(dir.join(archive)).unwrap();
        archived.extend(a.entries().iter().map(|e| e.path.to_ascii_lowercase()));
    }
    let mut missing = HashSet::new();
    assert!(names.len() > 40, "level list: {names:?}");
    for name in &names {
        let level = Level::load(&dir, name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let scene = &level.scene;
        let world = scene.roots.actual_world.unwrap_or_else(|| panic!("{name}: no actual world"));
        assert_eq!(scene.nodes[world].kind, NodeKind::World, "{name}");
        // the father sector is a world node; the level's sectors are its children
        let father = scene.roots.father_sector.unwrap_or_else(|| panic!("{name}: no father sector"));
        assert!(!scene.nodes[father].children.is_empty(), "{name}: no sectors");
        for &s in &scene.nodes[father].children {
            assert_eq!(scene.nodes[s].kind, NodeKind::Sector, "{name}: child of the father sector");
        }
        // the other roots hang under the actual world
        for root in [scene.roots.dynamic_world, scene.roots.father_sector].into_iter().flatten() {
            assert_eq!(scene.nodes[root].parent, Some(world), "{name}: root not under the actual world");
        }
        for n in &scene.nodes {
            assert!(!matches!(n.kind, NodeKind::Unknown(_)), "{name}: node {} of unknown type {:?}", n.at, n.kind);
        }
        for f in &level.families {
            assert!(f.name.is_some(), "{name}: family {} has no name", f.index);
        }
        let characters = scene.count(NodeKind::Character);
        for t in level.textures() {
            if !archived.contains(&t.archive_path().to_ascii_lowercase()) {
                missing.insert(t.name.clone());
            }
        }
        eprintln!(
            "{name:10} {:>8} B lvl, transit {:5}, {:4} nodes ({characters:3} characters, {:4} geometry), {:3} families, {:4} textures, screen {:?}",
            level.memory.len(FileId::Lvl),
            level.memory.has(FileId::Transit),
            scene.nodes.len(),
            scene.count(NodeKind::Ipo) + scene.count(NodeKind::Ipo2),
            level.families.len(),
            level.textures().count(),
            level.header.loading_screen,
        );
    }
    let mut missing: Vec<_> = missing.into_iter().collect();
    missing.sort();
    assert!(missing.is_empty(), "textures not in the archives: {missing:?}");
}
