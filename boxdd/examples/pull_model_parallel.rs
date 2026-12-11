//! Execute Box2D's pull-model task batches and compare state hashes at every step.

use std::thread;

use boxdd::{BodyDef, Polygon, Position, ShapeDef, World, WorldDef, WorldScalar};

const STEPS: usize = 30;
const TIMESTEP: f32 = 1.0 / 60.0;

fn stack(workers: u32) -> boxdd::Result<World> {
    let mut world = World::new(WorldDef::default().worker_count(workers));
    let ground =
        world.try_create_body(BodyDef::static_body().position(Position::new(0.0, -0.5)))?;
    world.create_polygon_shape(ground, ShapeDef::default(), Polygon::box_(9.0, 0.5))?;

    // Create enough contacts to give the pull executor batches with multiple tasks.
    for row in 0..10 {
        for column in 0..16 {
            let position = Position::new(column as WorldScalar - 7.5, row as WorldScalar + 0.5);
            let body = world.create_body(BodyDef::dynamic().position(position));
            world.create_polygon_shape(body, ShapeDef::default(), Polygon::square(0.48))?;
        }
    }
    Ok(world)
}

fn main() -> boxdd::Result<()> {
    let mut serial = stack(1)?;
    let mut parallel = stack(4)?;
    let tuning = serial.contact_tuning();
    parallel.set_contact_tuning(tuning);
    let mut parallel_batches = 0;

    for frame in 1..=STEPS {
        serial.step(TIMESTEP, 4);
        parallel.step_with(TIMESTEP, 4, |tasks| {
            if tasks.len() > 1 {
                parallel_batches += 1;
                // The scope joins the batch before Box2D advances to the next stage.
                thread::scope(|scope| {
                    for task in tasks {
                        scope.spawn(move || task.run());
                    }
                });
            } else {
                for task in tasks {
                    task.run();
                }
            }
        });
        assert_eq!(parallel.state_hash(), serial.state_hash(), "step {frame}");
    }

    assert!(parallel_batches > 0, "expected at least one parallel batch");
    println!(
        "Matched state hashes for {STEPS} steps using {parallel_batches} parallel batches ({:#018x})",
        parallel.state_hash(),
    );
    Ok(())
}
