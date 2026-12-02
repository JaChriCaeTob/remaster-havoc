//! Plays a level without a window and traces the main character: where it
//! is, its speed, its state and what it touches, with the stick and buttons
//! held as given.
//!
//! `cargo run --release -p r3-sim --example play -- <level> [seconds] [stick x,y] [Action_Name...]`
//!
//! The stick is camera-relative in the game; here forward is the
//! character's own facing at the start.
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
    for tick in 0..ticks {
        // buttons go down half a second in, once the character has landed
        if tick == 30 {
            world.input.held = buttons.clone();
        }
        world.step(1.0 / 60.0);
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
