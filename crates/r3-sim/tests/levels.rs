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

#[test]
fn intro_10_exit_triggers_changemap_to_intro_15() {
    let Some(dir) = data() else {
        eprintln!("no installed game found, skipping");
        return;
    };
    let level = Level::load(&dir, "intro_10").unwrap();
    let ai = Arc::new(Ai::read(&level).unwrap());
    let characters = Characters::read(&level).unwrap();
    let mut world = World::new(&level, ai, &characters);
    let ray = world.actors.iter().position(|a| a.name == "Rayman").expect("Rayman");

    // Warm up past intro_10's start, then simulate Murfy's exact drop-off
    // (NIN_m_MurfyIntro10.rule[2]: unhide/unfreeze Rayman at 783.68, -439.99,
    // -39.71, kill Murfy, set XAP_ChangeMap_Intro_15 custom bit 33).
    for _ in 0..30 {
        world.step(1.0 / 60.0);
    }
    world.main_actor = Some(ray);
    world.actors[ray].spo_flags &= !0x3;
    world.actors[ray].custom_bits &= !106496u64;
    let pos = glam::Vec3::new(783.68, -439.99, -39.71);
    world.actors[ray].transform.w_axis = pos.extend(1.0);
    world.actors[ray].prev_transform = world.actors[ray].transform;
    for a in &mut world.actors {
        if a.name.contains("MurfyIntro10") || a.name.contains("GenFlyIntro_10") {
            a.spo_flags |= 0x3;
            a.custom_bits |= 1 << 16;
        }
    }
    // Wait 0.5s like Murfy rule[2] (IsTimeElapsed(Int_1, 500)) so Rayman lands
    // and leaves rule[0] before XAP_ChangeMap_Intro_15 fires.
    for _ in 0..45 {
        world.step(1.0 / 60.0);
    }
    let cm = world.actors.iter().position(|a| a.name == "XAP_ChangeMap_Intro_15").expect("XAP_ChangeMap_Intro_15");
    if let Some((gi, g)) = world.actors.iter().enumerate().find(|(_, a)| a.name == "YAM_GenGratificator_I1") {
        eprintln!("Grat idx={gi} pos={:?} too_far={} always={} awake={} bits={:#x} spo={:#x}", g.position(), g.too_far, g.always_active, world.awake(gi), g.custom_bits, g.spo_flags);
    }
    if let Some((gl_i, gl)) = world.actors.iter().enumerate().find(|(_, a)| a.name == "global") {
        eprintln!("global idx={gl_i} awake={} b126={:?}", world.awake(gl_i), gl.mind.as_ref().and_then(|m| m.vars.get(126)));
    }
    world.actors[cm].custom_bits |= 1u64 << 32; // bit 33 (1-based)

    let mut target = None;
    for tick in 0..1800 {
        world.step(1.0 / 60.0);
        if let Some(map) = world.game_flow.take_pending_map() {
            eprintln!("ChangeMap({map:?}) triggered at tick {tick} ({:.2}s)", tick as f32 / 60.0);
            target = Some(map);
            break;
        }
        if tick % 120 == 0 {
            let r = &world.actors[ray];
            let rule_name = r.mind.as_ref().and_then(|m| m.rule).and_then(|p| world.ai().behavior_ref(p)).map(|b| format!("rule[{}]", b.index));
            let t106 = r.mind.as_ref().and_then(|m| m.vars.get(106)).cloned();
            let f195 = r.mind.as_ref().and_then(|m| m.vars.get(195)).cloned();
            let grat = world.actors.iter().find(|a| a.name == "YAM_GenGratificator_I1");
            let g_rule = grat.and_then(|g| g.mind.as_ref()).and_then(|m| m.rule).and_then(|p| world.ai().behavior_ref(p)).map(|b| format!("rule[{}]", b.index));
            let g_bits = grat.map(|g| g.custom_bits);
            eprintln!("t={:.1}s: Rayman pos={:?} rule={:?} Text_106={:?} f195={:?} | Grat rule={:?} bits={:#x?}", tick as f32 / 60.0, r.position(), rule_name, t106, f195, g_rule, g_bits);
        }
    }
    assert!(
        target.as_deref().is_some_and(|m| m.eq_ignore_ascii_case("intro_15")),
        "expected intro_10 exit to request ChangeMap(\"intro_15\"), got {target:?}"
    );
}
