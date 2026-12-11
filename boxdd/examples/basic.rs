//! Drop a box onto the ground and print its resting height.

use boxdd::{BodyDef, Polygon, Position, ShapeDef, World};

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground =
        world.try_create_body(BodyDef::static_body().position(Position::new(0.0, -0.5)))?;
    world.create_polygon_shape(ground, ShapeDef::default(), Polygon::try_box(8.0, 0.5)?)?;

    let falling_box =
        world.try_create_body(BodyDef::dynamic().position(Position::new(0.0, 4.0)))?;
    world.create_polygon_shape(falling_box, ShapeDef::default(), Polygon::try_square(0.5)?)?;

    for _ in 0..120 {
        world.step(1.0 / 60.0, 4);
    }

    let height = world.body(falling_box).expect("falling box").position().y;
    println!("Box settled at y = {height:.2} m");
    Ok(())
}
