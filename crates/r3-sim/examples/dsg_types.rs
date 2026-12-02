//! Scratch: how often each DSG variable type occurs across the game.
use std::collections::BTreeMap;
use r3_data::level::ai::Ai;
use r3_data::level::{Level, level_names};
fn main() {
    let dir = r3_data::install::guess().unwrap();
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    for name in level_names(&dir).unwrap() {
        let level = Level::load(&dir, &name).unwrap();
        let ai = Ai::read(&level).unwrap();
        for model in ai.models.values() {
            for e in &model.dsg.entries { *n.entry(format!("{:?}", e.ty)).or_default() += 1; }
        }
    }
    println!("{n:?}");
}
