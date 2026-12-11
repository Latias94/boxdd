use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{Capsule, Circle, ShapeProxy},
    prelude::*,
};
use bevy_math::Vec2;
use bevy_shape::Aabb2d;

fn main() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let wall = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::rectangle(1.0, 4.0)))
        .id();
    app.world_mut().run_schedule(FixedUpdate);

    let physics = app.world().resource::<BoxddPhysicsWorld>();
    let world = physics.world();
    let origin = Vec2::new(-3.0, 0.0);
    let translation = Vec2::new(6.0, 0.0);
    let filter = QueryFilter::default();
    let hit = world.cast_ray_closest(origin, translation, filter).unwrap();
    assert_eq!(hit.entity, Some(wall));
    let bounds = world.overlap_aabb(Aabb2d::new(Vec2::ZERO, Vec2::ONE), filter);
    let proxy = ShapeProxy::from_circle(&Circle::unit(0.2));
    let sweep = world.cast_shape(origin, &proxy, translation, filter);
    let mover = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.25);
    let allowed = world.cast_mover(origin, &mover, translation, filter);
    let draw = world.debug_draw_collect(DebugDrawOptions::default());
    println!(
        "Ray hit {:?}, {} overlaps, {} sweep hits, mover fraction {allowed:.2}, {} debug commands",
        hit.point,
        bounds.len(),
        sweep.len(),
        draw.len()
    );
}
