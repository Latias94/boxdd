use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn main() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::new(0.0, -9.81)));
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::rectangle(16.0, 1.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
    ));
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::square(1.0),
            Transform::from_xyz(0.0, 4.0, 0.0),
            LinearVelocity(Vec2::ZERO),
        ))
        .id();

    for _ in 0..90 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let pose = app.world().get::<Transform>(actor).unwrap();
    assert!((pose.translation.y - 0.5).abs() < 0.1);
    println!("Resting box center: {:?}", pose.translation.truncate());
}
