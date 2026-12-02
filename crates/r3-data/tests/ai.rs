//! Reads the AI of every level of an installed copy of the game. Skipped when
//! none is found (set R3_DATA to the data folder to point at one).

use std::collections::HashSet;
use std::path::PathBuf;

use r3_data::install;
use r3_data::level::ai::{Ai, NodeKind, Script};
use r3_data::level::ai_text::{Names, Printer};
use r3_data::level::{self, Level};

fn data() -> Option<PathBuf> {
    std::env::var_os("R3_DATA").map(PathBuf::from).or_else(install::guess)
}

#[test]
fn every_script_of_every_level_parses_and_prints() {
    let Some(dir) = data() else {
        eprintln!("no installed game found, skipping");
        return;
    };
    let (mut scripts, mut nodes) = (0usize, 0usize);
    for name in level::level_names(&dir).unwrap() {
        let level = Level::load(&dir, &name).unwrap();
        let ai = Ai::read(&level).unwrap_or_else(|e| panic!("{name}: {e}"));
        let names = Names::new(&level, &ai);
        let printer = Printer { ai: &ai, names: &names, dsg: None };
        let mut check = |s: &Script, what: &str| {
            // a null script pointer is an empty script with no closing node
            if s.end.is_none() {
                assert!(s.nodes.is_empty(), "{name}: {what} has nodes but no end");
                return;
            }
            assert_eq!(s.end, Some(NodeKind::EndTree), "{name}: {what} does not end in an end-of-tree node");
            let trees = s.trees().unwrap_or_else(|e| panic!("{name}: {what}: {e}"));
            // every node ends up in exactly one tree
            fn count(t: &r3_data::level::ai::Tree) -> usize {
                1 + t.children.iter().map(count).sum::<usize>()
            }
            let n: usize = trees.iter().map(count).sum();
            assert_eq!(n, s.nodes.len(), "{name}: {what}: the trees do not hold every node");
            assert!(!printer.script(s).is_empty() || s.nodes.is_empty(), "{name}: {what} prints nothing");
            scripts += 1;
            nodes += s.nodes.len();
        };
        let mut seen = HashSet::new();
        for (at, model) in &ai.models {
            assert!(seen.insert(*at));
            for b in model.rules.iter().chain(&model.reflexes) {
                for s in &b.scripts {
                    check(s, "a behaviour script");
                }
            }
            for m in &model.macros {
                check(&m.script, "a macro");
            }
        }
        // every mind refers to a model that was read
        for mind in &ai.minds {
            assert!(ai.models.contains_key(&mind.model), "{name}: mind of an unknown model");
        }
    }
    assert!(scripts > 10_000 && nodes > 100_000, "{scripts} scripts, {nodes} nodes");
}
