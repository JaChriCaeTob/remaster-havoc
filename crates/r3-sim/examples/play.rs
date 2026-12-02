//! Plays a level without a window and traces the main character: where it
//! is, its speed, its state and what it touches, with the stick and buttons
//! held as given.
//!
//! `cargo run --release -p r3-sim --example play -- <level> [seconds] [stick x,y] [Action_Name...]`
//!
//! The stick is camera-relative in the game; here forward is the
//! character's own facing at the start.
//!
//! Environment: `EVERY=n` prints every n ticks (15), `MIND=1` adds the
//! behaviours, `NEAR=<name>` puts the main character next to that
//! character once it stands (at 5 s, or `NEAR_AT` seconds) and traces
//! that one too, and the
//! characters it generates. `HURT=n` takes n from the health the
//! global character keeps for the HUD (its `Int_60`) at that moment.
use std::sync::Arc;

use r3_data::level::ai::Ai;
use r3_data::level::character::Characters;
use r3_data::level::Level;
use r3_sim::World;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().ok_or("usage: play <level> [seconds] [stick x,y] [Action_...]")?;
    let seconds: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let stick: [f32; 2] = args
        .get(2)
        .and_then(|s| {
            let (x, y) = s.split_once(',')?;
            Some([x.parse().ok()?, y.parse().ok()?])
        })
        .unwrap_or([0.0, 0.0]);
    let dir = r3_data::install::guess().ok_or("no game data found (set R3_DATA)")?;
    let level = Level::load(&dir, name)?;
    let ai = Arc::new(Ai::read(&level)?);
    let characters = Characters::read(&level)?;
    let mut world = World::new(&level, ai, &characters);
    let me = world.main_actor.ok_or("no main character")?;
    println!("{} collision triangles; {} has a body: {:?}", world.collision.triangle_count(), world.actors[me].name, world.actors[me].body.as_ref().map(|b| b.spheres[0]));
    let facing = world.actors[me].sighting();
    let right = glam::Vec3::new(-facing.y, facing.x, 0.0) * -1.0;
    world.input.stick = stick;
    world.input.world_stick = (facing * stick[1] + right * stick[0]).clamp_length_max(1.0);
    println!("stick {stick:?} points along {:.3} in the world", world.input.world_stick);
    let buttons: std::collections::HashSet<String> = args.iter().skip(3).cloned().collect();
    let ticks = (seconds * 60.0) as usize;
    let every: usize = std::env::var("EVERY").ok().and_then(|s| s.parse().ok()).unwrap_or(15);
    let near = std::env::var("NEAR").ok().map(|n| world.actors.iter().position(|a| a.name == n).ok_or(format!("no character named {n}")));
    let near = near.transpose()?;
    let mut traced: Vec<usize> = near.into_iter().collect();
    let near_at = std::env::var("NEAR_AT").ok().and_then(|s| s.parse::<f32>().ok()).map_or(300, |s| (s * 60.0) as usize);
    let hit_points = |w: &World| (w.actors[me].hit_points, w.actors[me].hit_points_max);
    let global = world.actors.iter().position(|a| a.name == "global");
    let health = |w: &World| global.and_then(|g| w.actors[g].mind.as_ref()).and_then(|m| m.vars.get(60).cloned());
    println!("hit points {:?}", hit_points(&world));
    for tick in 0..ticks {
        // buttons go down half a second in, once the character has landed
        if tick == 30 {
            world.input.held = buttons.clone();
        }
        if let Some(n) = near.filter(|_| tick == near_at) {
            let at = world.actors[n].position() + glam::Vec3::new(1.5, 0.0, 0.0);
            world.actors[me].set_position(at);
            println!("put next to {} at {at:.2}", world.actors[n].name);
            let hurt: i32 = std::env::var("HURT").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            if let Some(g) = global.filter(|_| hurt > 0) {
                let health = &mut world.actors[g].mind.as_mut().ok_or("global has no mind")?.vars[60];
                *health = r3_sim::Value::Int(health.int() - hurt);
                println!("health lowered to {health:?}");
            }
        }
        let before = hit_points(&world);
        let health_before = health(&world);
        let count = world.actors.len();
        world.step(1.0 / 60.0);
        if hit_points(&world) != before {
            println!("{:5.2}s hit points {before:?} -> {:?}", (tick + 1) as f32 / 60.0, hit_points(&world));
        }
        if health(&world) != health_before {
            println!("{:5.2}s health {health_before:?} -> {:?}", (tick + 1) as f32 / 60.0, health(&world));
        }
        if world.actors.len() != count {
            println!("{:5.2}s {} new characters: {:?}", (tick + 1) as f32 / 60.0, world.actors.len() - count, world.actors[count..].iter().map(|a| a.name.clone()).collect::<Vec<_>>());
            if near.is_some() {
                traced.extend(count..world.actors.len());
            }
        }
        for &n in traced.iter().filter(|_| tick + 10 >= near_at && tick % every == 0) {
            println!("       {}: {} active {} at {:.2} state {:?} spo {:#x} visible {}", world.actors[n].name, world.describe(n), world.actors[n].active, world.actors[n].position(), world.actors[n].state, world.actors[n].spo_flags, world.actors[n].visible());
        }
        if tick % every == 0 || tick == ticks - 1 {
            let a = &world.actors[me];
            let r = &a.motion.report;
            println!(
                "{:5.2}s at {:7.2} {:7.2} {:7.2} speed {:6.2} {:6.2} {:6.2} state {:?} ground {} wall {} water {}",
                (tick + 1) as f32 / 60.0,
                a.position().x,
                a.position().y,
                a.position().z,
                a.speed.x,
                a.speed.y,
                a.speed.z,
                a.state,
                r.ground.is_some(),
                r.wall.is_some(),
                r.water.is_some()
            );
            if std::env::var_os("MIND").is_some() {
                println!("       {} · custom bits {:#x}", world.describe(me), world.actors[me].custom_bits);
            }
        }
    }
    let mut missing: Vec<_> = world.unimplemented.iter().collect();
    missing.sort_by(|a, b| b.1.cmp(a.1));
    println!("most asked for and not simulated: {:?}", missing.iter().take(12).map(|((k, n), c)| format!("{k} {n} {c}")).collect::<Vec<_>>());
    Ok(())
}
