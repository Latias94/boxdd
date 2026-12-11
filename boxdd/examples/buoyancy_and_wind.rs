//! Float a low-density box in a current, then give it a radial impulse.

use boxdd::{BodyDef, ExplosionDef, Polygon, Position, ShapeDef, Vec2, World};

const TIMESTEP: f32 = 1.0 / 60.0;

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let start = Position::new(0.0, -0.65);
    let body = world.create_body(BodyDef::dynamic().position(start));
    let hull =
        world.create_polygon_shape(body, ShapeDef::default().density(0.8), Polygon::square(0.5))?;

    // Force helpers use the last step's duration. Step once to initialize it.
    world.step(TIMESTEP, 4);
    let mut crest = start.y;
    for _ in 0..180 {
        let mut hull = world.shape_mut(hull).expect("floating hull");
        // Water fills y < 0 and flows right. Buoyancy uses the submerged area.
        hull.apply_buoyancy(Vec2::Y, Position::ZERO, 1.5, [0.9, 0.0], 2.0, 1.0, true);
        hull.apply_wind([1.0, 0.0], 0.5, 0.0, true);
        world.step(TIMESTEP, 4);
        crest = crest.max(world.body(body).expect("floating body").position().y);
    }

    let float = world.body(body).expect("floating body");
    let position = float.position();
    let drift = float.linear_velocity().x;
    world.explode(
        &ExplosionDef::default()
            .position(position - 2.0 * Vec2::X)
            .radius(3.0)
            .falloff(1.0)
            .impulse_per_length(1.5),
    );
    let after = world.body(body).expect("floating body").linear_velocity().x;
    assert!(crest > start.y && after > drift);
    println!(
        "Box rose from y = {:.2} m to a crest of {crest:.2} m and settled at y = {:.2} m",
        start.y, position.y,
    );
    println!("Radial impulse changed drift speed from {drift:.2} to {after:.2} m/s");
    Ok(())
}
