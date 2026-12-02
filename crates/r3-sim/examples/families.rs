//! Scratch: the family names by index.
use std::collections::BTreeMap;
use r3_data::level::{Level, level_names};
fn main() {
    let dir = r3_data::install::guess().unwrap();
    for name in ["wood_10", "knaar_20"] {
        let level = Level::load(&dir, name).unwrap();
        let mut f: BTreeMap<u32, String> = BTreeMap::new();
        for n in &level.scene.nodes { if let Some(c) = &n.character { if let Some(fam) = &c.family { f.insert(c.family_index, fam.clone()); } } }
        println!("{name}: {f:?}");
    }
    let _ = level_names;
}
