//! Prints a level's header facts and its scene graph:
//! `cargo run -p r3-data --example level_info -- <data folder> <level> [depth]`

use std::path::PathBuf;

use r3_data::level::scene::{NodeId, Scene};
use r3_data::level::Level;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(dir), Some(name)) = (args.next(), args.next()) else {
        eprintln!("usage: level_info <data folder> <level> [depth]");
        std::process::exit(2);
    };
    let depth: usize = args.next().and_then(|d| d.parse().ok()).unwrap_or(3);
    let level = match Level::load(&PathBuf::from(dir), &name) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{name}: {e}");
            std::process::exit(1);
        }
    };
    let h = &level.header;
    println!("{} ({}), loading screen {:?}", level.name, h.timestamp, h.loading_screen);
    println!("fix: {} levels, first {:?}, {} languages, {} fix textures, {} fix characters", level.fix.levels.len(), level.fix.first_level, level.fix.languages.len(), level.fix.textures.len(), level.fix.characters.len());
    for l in &level.fix.languages {
        println!("  language {} / {}: {} texts", l.name, l.own_name, l.texts.entries.len());
    }
    println!("textures: {} in all; lightmap {:?}", level.textures().count(), h.lightmap.as_ref().map(|t| &t.name));
    for t in level.header.textures.iter().flatten().take(5) {
        println!("  {} {}x{} mips {} flags {:#x}/{:#x} -> {}", t.name, t.width, t.height, t.mipmaps, t.flags, t.flags_byte, t.archive_path());
    }
    println!("families: {}", level.families.len());
    for f in level.families.iter().take(8) {
        println!("  {:?} states {} lists {} bank {}", f.name, f.states, f.object_lists, f.animation_bank);
    }
    println!("object types: {} / {} / {}", level.object_types.tables[0].len(), level.object_types.tables[1].len(), level.object_types.tables[2].len());
    println!("fix character placements: {}", h.fix_character_placements.len());
    let r = level.scene.roots;
    println!("roots: {r:?}");
    let s = &level.scene;
    let mut shown = std::collections::HashSet::new();
    for root in [r.actual_world, r.dynamic_world, r.inactive_dynamic_world, r.transit_dynamic_world, r.father_sector].into_iter().flatten() {
        if s.nodes[root].parent.is_none() {
            print_tree(s, root, 0, depth, &mut shown);
        }
    }
}

fn print_tree(s: &Scene, id: NodeId, indent: usize, depth: usize, shown: &mut std::collections::HashSet<NodeId>) {
    if !shown.insert(id) {
        return;
    }
    let n = &s.nodes[id];
    let pos = n.transform.map(|t| format!(" at {:.1?}", t.position())).unwrap_or_default();
    println!("{:indent$}{} [{:?} {}] {} children{pos}", "", n.title(), n.kind, n.at, n.children.len(), indent = indent * 2);
    if indent >= depth {
        return;
    }
    for (i, &c) in n.children.iter().enumerate() {
        if i == 12 {
            println!("{:indent$}... {} more", "", n.children.len() - 12, indent = indent * 2 + 2);
            break;
        }
        print_tree(s, c, indent + 1, depth, shown);
    }
}
