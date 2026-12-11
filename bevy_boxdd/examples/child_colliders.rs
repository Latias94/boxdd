use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_ecs::hierarchy::ChildOf;
use bevy_transform::components::Transform;

fn main() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let chassis = app
        .world_mut()
        .spawn((RigidBody::Dynamic, Collider::rectangle(2.0, 0.6)))
        .id();
    let left = app
        .world_mut()
        .spawn((
            Collider::circle(0.4),
            Transform::from_xyz(-0.7, -0.3, 0.0),
            ChildOf(chassis),
        ))
        .id();
    app.world_mut().spawn((
        Collider::circle(0.4),
        Transform::from_xyz(0.7, -0.3, 0.0),
        ChildOf(chassis),
    ));
    app.world_mut().run_schedule(FixedUpdate);
    let physics = app.world().resource::<BoxddPhysicsWorld>();
    let body = physics.entity_body(chassis).unwrap();
    assert_eq!(physics.world().body(body).unwrap().shape_count(), 3);
    app.world_mut().despawn(left);
    let physics = app.world().resource::<BoxddPhysicsWorld>();
    assert_eq!(physics.world().body(body).unwrap().shape_count(), 2);
    println!("Compound body kept its handle after a child collider was removed");
}
