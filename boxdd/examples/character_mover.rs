//! Slide a query-driven capsule along a wall and clip its incoming velocity.

use boxdd::{
    BodyDef, Capsule, CollisionPlane, Polygon, Position, QueryFilter, ShapeDef, Vec2, World,
    clip_vector, solve_planes,
};

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let wall = world.create_body(BodyDef::static_body());
    world.create_polygon_shape(wall, ShapeDef::default(), Polygon::box_(0.25, 4.0))?;

    let capsule = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.3);
    let filter = QueryFilter::all();
    let mut position = Position::new(-2.0, 0.0);
    let velocity = Vec2::new(3.0, 1.5);
    let target = position + velocity; // One second of requested motion for this scene.
    let mut planes = Vec::with_capacity(4);

    for _ in 0..4 {
        // Gather planes relative to the current position and constrain the remaining motion.
        planes.clear();
        world.collide_mover(position, &capsule, filter, |_, contact| {
            planes.push(CollisionPlane::rigid(contact.plane));
            true
        });
        let motion = solve_planes(target.relative_to(position), &mut planes).translation;
        let fraction = world.cast_mover(position, &capsule, motion, filter);
        let advance = fraction * motion;
        position += advance;
        if advance.length_squared() < 1e-6 {
            break;
        }
    }

    let clipped = clip_vector(velocity, &planes);
    assert!(position.x < -0.5 && (position.y - target.y).abs() < 0.01);
    assert!(clipped.x.abs() < 0.001);
    println!(
        "Capsule slid to ({:.2}, {:.2}) m with velocity ({:.2}, {:.2}) m/s",
        position.x, position.y, clipped.x, clipped.y
    );
    Ok(())
}
