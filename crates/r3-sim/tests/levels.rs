//! Runs the scripts of every level of an installed copy of the game for a
//! while. Skipped when none is found (set R3_DATA to the data folder).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use r3_data::install;
use r3_data::level::ai::Ai;
use r3_data::level::character::Characters;
use r3_data::level::{self, Level};
use r3_sim::World;

fn data() -> Option<PathBuf> {
    std::env::var_os("R3_DATA").map(PathBuf::from).or_else(install::guess)
}

#[test]
fn every_levels_scripts_run() {
    let Some(dir) = data() else {
        eprintln!("no installed game found, skipping");
        return;
    };
    let mut missing: HashMap<String, u64> = HashMap::new();
    let mut changed_rule = 0;
    let mut minds = 0;
    for name in level::level_names(&dir).unwrap() {
        let level = Level::load(&dir, &name).unwrap();
        let ai = Arc::new(Ai::read(&level).unwrap());
        let characters = Characters::read(&level).unwrap();
        let mut world = World::new(&level, ai, &characters);
        let before: Vec<_> = world.actors.iter().map(|a| a.mind.as_ref().and_then(|m| m.rule)).collect();
        for _ in 0..300 {
            world.step(1.0 / 60.0);
        }
        for (a, b) in world.actors.iter().zip(&before) {
            if let Some(m) = &a.mind {
                minds += 1;
                changed_rule += (m.rule != *b) as usize;
            }
        }
        for ((kind, what), n) in &world.unimplemented {
            *missing.entry(format!("{kind} {what}")).or_default() += n;
        }
    }
    let mut missing: Vec<_> = missing.into_iter().collect();
    missing.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!("{minds} minds, {changed_rule} of them changed their rule within 5 seconds");
    for (what, n) in missing.iter().take(25) {
        eprintln!("  {n:9} {what}");
    }
    assert!(minds > 1000, "{minds} minds");
    // scripts do get somewhere: a good share of the characters move on from their first rule
    assert!(changed_rule > minds / 10, "only {changed_rule} of {minds} minds changed their rule");
}
