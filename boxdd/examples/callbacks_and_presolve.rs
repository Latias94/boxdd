//! Customize collision filtering, contact manifolds, continuous hits, and material mixing.

use boxdd::{
    BodyDef, Circle, Manifold, Polygon, Position, ShapeDef, ShapeId, SurfaceMaterial, Vec2, World,
    WorldDef, WorldScalar,
};

const SLICK_FLOOR: u64 = 1;

fn falling_ball(world: &mut World, offset: WorldScalar, shape: ShapeDef) -> boxdd::Result<ShapeId> {
    let body = world.create_body(
        BodyDef::dynamic()
            .position(Position::new(offset, 0.65))
            .linear_velocity([1.0, -5.0]),
    );
    world.create_circle_shape(body, shape, Circle::unit(0.5))
}

fn main() -> boxdd::Result<()> {
    let mut world = World::new(WorldDef::default().gravity(Vec2::ZERO));
    let ground = world.create_body(BodyDef::static_body());
    world.create_polygon_shape(
        ground,
        ShapeDef::default().material(SurfaceMaterial::default().user_material_id(SLICK_FLOOR)),
        Polygon::box_(4.0, 0.25),
    )?;
    let filtered = falling_ball(
        &mut world,
        -2.0,
        ShapeDef::default().enable_custom_filtering(true),
    )?;
    let ghost = falling_ball(
        &mut world,
        0.0,
        ShapeDef::default().enable_pre_solve_events(true),
    )?;
    let solid = falling_ball(
        &mut world,
        2.0,
        ShapeDef::default().material(SurfaceMaterial::default().restitution(0.8)),
    )?;

    let wall = world.create_body(BodyDef::static_body().position(Position::new(0.0, 8.0)));
    world.create_polygon_shape(wall, ShapeDef::default(), Polygon::box_(0.05, 2.0))?;
    let fast_ball = world.create_body(
        BodyDef::dynamic()
            .position(Position::new(-2.0, 8.0))
            .linear_velocity([240.0, 0.0])
            .is_bullet(true),
    );
    let fast_shape = world.create_circle_shape(
        fast_ball,
        ShapeDef::default().enable_pre_solve_events(true),
        Circle::unit(0.2),
    )?;

    // Capture shape IDs for decisions. These callbacks may run on physics workers.
    world.set_custom_filter_callback(move |shape_a, shape_b| {
        ![shape_a, shape_b].contains(&filtered)
    });
    world.set_pre_solve_and_continuous_callbacks(
        Some(move |shape_a, shape_b, manifold: &mut Manifold| {
            if [shape_a, shape_b].contains(&ghost) {
                // Zero contact points disables this manifold for the current step.
                manifold.point_count = 0;
            }
        }),
        Some(move |shape_a, shape_b, _point, _normal| {
            // Returning false from PreContinuous skips the fast ball's time-of-impact response.
            ![shape_a, shape_b].contains(&fast_shape)
        }),
    );
    world.set_friction_callback(|friction_a, id_a, friction_b, id_b| {
        if [id_a, id_b].contains(&SLICK_FLOOR) {
            0.0
        } else {
            (friction_a * friction_b).sqrt()
        }
    });
    world.set_restitution_callback(|bounce_a, _, bounce_b, _| 0.5 * (bounce_a + bounce_b));

    world.step(1.0 / 60.0, 4);
    let filtered_contacts = world
        .shape(filtered)
        .expect("filtered ball")
        .contact_data()
        .len();
    let ghost_contacts = world.shape(ghost).expect("ghost ball").contact_data().len();
    let solid = world.shape(solid).expect("solid ball").body_id();
    let bounce = world
        .body(solid)
        .expect("solid ball body")
        .linear_velocity();
    let fast_x = world.body(fast_ball).expect("fast ball").position().x;
    assert_eq!((filtered_contacts, ghost_contacts), (0, 0));
    assert!(bounce.y > 0.0 && fast_x > 0.0);
    println!("Custom filter left {filtered_contacts} contacts and PreSolve left {ghost_contacts}");
    println!(
        "Solid ball bounced at {bounce:?} m/s and fast ball passed the wall to x = {fast_x:.2} m"
    );
    Ok(())
}
