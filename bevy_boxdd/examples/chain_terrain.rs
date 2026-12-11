use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{Polygon, Rot},
    prelude::*,
};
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
    let tiles = [
        Polygon::try_square(1.0).expect("first tile"),
        Polygon::try_offset_box(1.0, 1.0, [2.0, 0.0], Rot::IDENTITY).expect("adjacent tile"),
    ];
    let (status, loops) = ChainCollider::from_polygons(&tiles, 0.01)
        .expect("valid touching tiles and weld tolerance");
    assert_eq!(loops.len(), 1);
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
        "{} terrain segments, shared-edge contour extraction {status:?}",
        physics.world().chain(id).unwrap().segment_count()
    );
}
