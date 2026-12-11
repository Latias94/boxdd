//! Build a moving platform and a compound body with typed metadata.

use boxdd::{BodyDef, Capsule, Circle, Polygon, Position, Segment, ShapeDef, Vec2, World};

struct Payload {
    name: &'static str,
    inventory_id: u32,
}

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground = world.create_body(BodyDef::static_body());
    world.create_segment_shape(
        ground,
        ShapeDef::default(),
        Segment::new([-8.0, 0.0], [8.0, 0.0]),
    )?;

    let platform = world.create_body(
        BodyDef::kinematic()
            .position(Position::new(-3.0, 1.0))
            .linear_velocity(Vec2::X),
    );
    world.create_polygon_shape(
        platform,
        ShapeDef::default(),
        Polygon::rounded_box(1.0, 0.2, 0.1),
    )?;

    let payload = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 4.0)));
    let mut body = world.body_mut(payload).expect("payload body");
    body.set_user_data(Payload {
        name: "cargo pod",
        inventory_id: 42,
    });

    // The chassis, skid, and marker share a body and use body-local coordinates.
    let chassis = Polygon::from_points(
        &[
            Vec2::new(-0.55, -0.3),
            Vec2::new(0.55, -0.3),
            Vec2::new(0.35, 0.4),
            Vec2::new(-0.35, 0.4),
        ],
        0.0,
    )?;
    body.create_polygon_shape(ShapeDef::default().density(2.0), chassis)?;
    body.create_capsule_shape(
        ShapeDef::default(),
        Capsule::new([-0.35, -0.42], [0.35, -0.42], 0.12),
    )?;
    let marker = body.create_circle_shape(ShapeDef::default(), Circle::new([0.0, 0.6], 0.2))?;
    world
        .shape_mut(marker)
        .expect("marker")
        .set_user_data("roof marker");

    for _ in 0..60 {
        world.step(1.0 / 60.0, 4);
    }

    // The body mass comes from the density and geometry of its shapes.
    let body = world.body(payload).expect("payload body");
    let data = body.user_data::<Payload>().expect("payload metadata");
    let marker = world.shape(marker).expect("marker");
    let label = marker.user_data::<&str>().expect("marker label");
    let deck_x = world.body(platform).expect("moving platform").position().x;
    println!(
        "{} #{} has {} shapes and weighs {:.2} kg ({label})",
        data.name,
        data.inventory_id,
        body.shape_count(),
        body.mass(),
    );
    println!("Platform traveled to x = {deck_x:.2} m");
    Ok(())
}
