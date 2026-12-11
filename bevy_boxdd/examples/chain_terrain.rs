use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{boxdd::Polygon, prelude::*};
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn main() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    // The directed terrain edges face up when authored from right to left.
    let mut terrain = ChainCollider::open([
        Vec2::new(6.0, 0.0),
        Vec2::new(2.0, 0.0),
        Vec2::new(-2.0, 0.0),
        Vec2::new(-6.0, 1.0),
    ]);
    terrain.materials = [0.2, 0.6, 0.9]
        .map(|friction| SurfaceMaterial::default().friction(friction))
        .to_vec();
    let ground = app.world_mut().spawn((RigidBody::Static, terrain)).id();
    let (status, loops) = ChainCollider::from_polygons(&[Polygon::square(1.0)], 0.01)
        .expect("valid terrain polygon and weld tolerance");
    for chain in loops {
        app.world_mut()
            .spawn((RigidBody::Static, chain, Transform::from_xyz(8.0, 0.0, 0.0)));
    }
    app.world_mut().run_schedule(FixedUpdate);
    let physics = app.world().resource::<BoxddPhysicsWorld>();
    let id = physics.entity_chain(ground).unwrap();
    let hit = physics
        .cast_ray_closest(Vec2::Y, -2.0 * Vec2::Y, QueryFilter::default())
        .unwrap();
    assert_eq!(hit.entity, Some(ground));
    println!(
        "{} terrain segments, polygon union {status:?}",
        physics.world().chain(id).unwrap().segment_count()
    );
}
