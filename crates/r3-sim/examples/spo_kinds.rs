//! Scratch: what the super objects named by scripts are.
use std::collections::{BTreeMap, HashMap, HashSet};
use r3_data::level::ai::{Ai, DsgType, DsgValue, NodeKind as AK};
use r3_data::level::{Level, level_names};
fn main() {
    let dir = r3_data::install::guess().unwrap();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut parents: BTreeMap<String, usize> = BTreeMap::new();
    let mut identity = 0; let mut other = 0; let mut scaled = 0; let mut rotated = 0;
    for name in level_names(&dir).unwrap() {
        let level = Level::load(&dir, &name).unwrap();
        let ai = Ai::read(&level).unwrap();
        let by_at: HashMap<_, _> = level.scene.nodes.iter().enumerate().map(|(i, n)| (n.at, i)).collect();
        let mut seen = HashSet::new();
        let mut add = |p: r3_data::level::memory::Ptr| {
            if !seen.insert(p) { return; }
            let Some(&i) = by_at.get(&p) else { return };
            let n = &level.scene.nodes[i];
            *kinds.entry(format!("{:?}", n.kind)).or_default() += 1;
            if let Some(par) = n.parent { *parents.entry(format!("{:?}", level.scene.nodes[par].kind)).or_default() += 1;
                let id = level.scene.nodes[par].transform.map_or(true, |t| { let c = t.columns; c[0][0]==1.0&&c[1][1]==1.0&&c[2][2]==1.0&&c[3][0]==0.0&&c[3][1]==0.0&&c[3][2]==0.0&&c[0][1]==0.0&&c[1][0]==0.0});
                if id { identity += 1 } else { other += 1 } }
            if let Some(t) = n.transform { let c = t.columns; if (c[0][0]-1.0).abs() > 1e-3 || (c[1][1]-1.0).abs() > 1e-3 { rotated += 1 } ; if t.scale.iter().take(3).any(|s| (s - 1.0).abs() > 1e-3 && *s != 0.0) { scaled += 1 } }
        };
        for m in &ai.minds {
            let Some(model) = ai.model(m.model) else { continue };
            for (e, v) in model.dsg.entries.iter().zip(m.values.iter().chain(m.initial.iter())) {
                match (e.ty, v) {
                    (DsgType::SuperObject, DsgValue::Pointer(Some(p))) => add(*p),
                    (DsgType::SuperObjectArray, DsgValue::Array(items)) => for i in items { if let DsgValue::Pointer(Some(p)) = i { add(*p) } },
                    _ => {}
                }
            }
        }
        for model in ai.models.values() {
            for b in model.rules.iter().chain(&model.reflexes) { for s in &b.scripts { for n in &s.nodes { if n.kind == AK::SuperObjectRef { if let Some(p) = n.ptr { add(p) } } } } }
        }
    }
    println!("{kinds:?} parents {parents:?} identity-parent {identity} other {other}; rotated {rotated} scaled {scaled}");
}
