//! Share `mint` points and vectors directly with another library.

use boxdd::{BodyDef, Circle, ShapeDef, World, WorldDef, WorldScalar};
use mint::{Point2, Vector2};

fn main() -> boxdd::Result<()> {
    let gravity = Vector2 { x: 0.0, y: -9.8 };
    let initial_velocity = Vector2 { x: 2.0, y: 0.0 };
    // Absolute positions follow WorldScalar. Velocities and other local vectors stay f32.
    let spawn = Point2::<WorldScalar> { x: 3.0, y: 5.0 };
    let mut world = World::new(WorldDef::default().gravity(gravity));
    let body = world.try_create_body(
        BodyDef::dynamic()
            .position(spawn)
            .linear_velocity(initial_velocity),
    )?;
    world.create_circle_shape(body, ShapeDef::default(), Circle::unit(0.5))?;

    for _ in 0..30 {
        world.step(1.0 / 60.0, 4);
    }

    let body = world.body(body).expect("live body");
    let position: Point2<WorldScalar> = body.position().into();
    let velocity: Vector2<f32> = body.linear_velocity().into();
    println!(
        "mint position ({:.2}, {:.2}) m and velocity ({:.2}, {:.2}) m/s",
        position.x, position.y, velocity.x, velocity.y
    );
    Ok(())
}
