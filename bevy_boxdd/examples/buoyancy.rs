use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn main() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.world_mut().spawn((
        BuoyancyVolume {
            half_extents: Vec2::new(6.0, 2.0),
            density: 2.0,
            ..Default::default()
        },
        Transform::from_xyz(0.0, -2.0, 0.0),
    ));
    app.world_mut().spawn((
        WindZone {
            half_extents: Vec2::new(6.0, 2.0),
            velocity: 3.0 * Vec2::X,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 2.0, 0.0),
    ));
    let boat = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::rectangle(1.0, 0.4),
            Transform::from_xyz(0.0, 1.0, 0.0),
        ))
        .id();
    for _ in 0..120 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let center = app
        .world()
        .get::<Transform>(boat)
        .unwrap()
        .translation
        .truncate();
    assert!(center.x > 0.0 && center.y > -1.0);
    println!("Boat center: {center:?}");
}
