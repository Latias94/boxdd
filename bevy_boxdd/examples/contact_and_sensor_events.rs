use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_ecs::prelude::*;
use bevy_transform::components::Transform;

fn main() {
    let mut app = App::new();
    app.add_plugins(
        BoxddPhysicsPlugin::default().with_event_interests(BoxddEventInterests {
            contacts: true,
            sensors: true,
            ..Default::default()
        }),
    );
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::rectangle(6.0, 1.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
        PhysicsMaterial {
            enable_contact_events: true,
            ..Default::default()
        },
    ));
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::rectangle(4.0, 5.0),
        Transform::from_xyz(0.0, 1.0, 0.0),
        PhysicsMaterial {
            is_sensor: true,
            enable_sensor_events: true,
            ..Default::default()
        },
    ));
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(0.5),
            Transform::from_xyz(0.0, 2.0, 0.0),
            PhysicsMaterial {
                enable_sensor_events: true,
                ..Default::default()
            },
        ))
        .id();
    for _ in 0..60 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let contacts = app
        .world()
        .resource::<Messages<BoxddContactBeginMessage>>()
        .len();
    let overlaps = app
        .world()
        .resource::<Messages<BoxddSensorBeginMessage>>()
        .len();
    app.world_mut().despawn(actor);
    app.world_mut().run_schedule(FixedUpdate);
    let ends = app.world().resource::<Messages<BoxddSensorEndMessage>>();
    assert!(
        ends.get_cursor()
            .read(ends)
            .any(|event| event.visitor_entity == Some(actor))
    );
    println!(
        "{contacts} contact begins, {overlaps} sensor begins, {} sensor ends",
        ends.len()
    );
}
