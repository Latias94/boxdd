use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_ecs::message::MessageCursor;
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
    let mut contact_reader = MessageCursor::<BoxddContactBeginMessage>::default();
    let mut sensor_reader = MessageCursor::<BoxddSensorBeginMessage>::default();
    let mut end_reader = MessageCursor::<BoxddSensorEndMessage>::default();
    let (mut contacts, mut overlaps) = (0, 0);
    // App::update() ages messages. Manual fixed ticks leave them in the buffer, so read by cursor.
    for _ in 0..60 {
        app.world_mut().run_schedule(FixedUpdate);
        contacts += contact_reader.read(app.world().resource()).count();
        overlaps += sensor_reader.read(app.world().resource()).count();
        end_reader.clear(app.world().resource());
    }
    app.world_mut().despawn(actor);
    app.world_mut().run_schedule(FixedUpdate);
    let mut actor_ended = false;
    let ends = end_reader
        .read(app.world().resource())
        .inspect(|event| {
            actor_ended |= event.visitor_entity == Some(actor);
        })
        .count();
    assert!(actor_ended);
    println!("{contacts} contact begins, {overlaps} sensor begins, {ends} sensor ends");
}
