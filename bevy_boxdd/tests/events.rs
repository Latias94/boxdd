use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn step(app: &mut App, count: usize) {
    for _ in 0..count {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn read<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut()
        .resource_mut::<Messages<M>>()
        .drain()
        .collect()
}

#[test]
fn contact_sensor_and_move_messages_include_child_and_retired_entities() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_event_interests(BoxddEventInterests::ALL));
    let floor = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::rectangle(6.0, 1.0),
            Transform::from_xyz(0.0, -0.5, 0.0),
            PhysicsMaterial {
                enable_contact_events: true,
                enable_hit_events: true,
                ..Default::default()
            },
        ))
        .id();
    let sensor = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::rectangle(4.0, 4.0),
            Transform::from_xyz(0.0, 1.0, 0.0),
            PhysicsMaterial {
                is_sensor: true,
                enable_sensor_events: true,
                ..Default::default()
            },
        ))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Transform::from_xyz(0.0, 1.8, 0.0),
            LinearVelocity(Vec2::new(0.0, -6.0)),
        ))
        .id();
    let actor_shape = app
        .world_mut()
        .spawn((
            Collider::circle(0.5),
            ChildOf(actor),
            PhysicsMaterial {
                enable_sensor_events: true,
                ..Default::default()
            },
        ))
        .id();
    step(&mut app, 35);
    let pair = |a, b| [a, b].contains(&Some(floor)) && [a, b].contains(&Some(actor_shape));
    assert!(
        read::<BoxddBodyMoveMessage>(&mut app)
            .iter()
            .any(|m| m.entity == Some(actor) && m.transform.translation.y < 1.5)
    );
    assert!(
        read::<BoxddContactBeginMessage>(&mut app)
            .iter()
            .any(|m| pair(m.entity_a, m.entity_b))
    );
    assert!(
        read::<BoxddContactHitMessage>(&mut app)
            .iter()
            .any(|m| pair(m.entity_a, m.entity_b)
                && m.approach_speed > 1.0
                && m.point.y.abs() < 0.1)
    );
    assert!(
        read::<BoxddSensorBeginMessage>(&mut app)
            .iter()
            .any(|m| m.sensor_entity == Some(sensor) && m.visitor_entity == Some(actor_shape))
    );

    let shape = app
        .world()
        .resource::<BoxddPhysicsWorld>()
        .entity_shape(actor_shape)
        .unwrap();
    app.world_mut().despawn(actor);
    assert!(app.world().get_entity(actor_shape).is_err());
    assert_eq!(
        app.world()
            .resource::<BoxddPhysicsWorld>()
            .shape_entity(shape),
        None
    );
    step(&mut app, 1);
    assert!(
        read::<BoxddContactEndMessage>(&mut app)
            .iter()
            .any(|m| pair(m.entity_a, m.entity_b))
    );
    assert!(
        read::<BoxddSensorEndMessage>(&mut app)
            .iter()
            .any(|m| m.sensor_entity == Some(sensor) && m.visitor_entity == Some(actor_shape))
    );
    step(&mut app, 1);
    assert!(read::<BoxddContactEndMessage>(&mut app).is_empty());
    assert!(read::<BoxddSensorEndMessage>(&mut app).is_empty());
}

#[test]
fn event_interests_are_opt_in_and_joint_thresholds_publish() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let a = app.world_mut().spawn(RigidBody::Static).id();
    let b = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(0.5),
            Transform::from_xyz(0.0, -1.0, 0.0),
        ))
        .id();
    let mut tether = DistanceJoint::new(a, b);
    tether.config.force_threshold = 0.1;
    let entity = app.world_mut().spawn(tether).id();
    step(&mut app, 3);
    assert_eq!(
        *app.world().resource::<BoxddEventInterests>(),
        BoxddEventInterests::NONE
    );
    assert!(read::<BoxddJointMessage>(&mut app).is_empty());
    assert!(read::<BoxddBodyMoveMessage>(&mut app).is_empty());
    app.world_mut().resource_mut::<BoxddEventInterests>().joints = true;
    step(&mut app, 3);
    assert!(
        read::<BoxddJointMessage>(&mut app)
            .iter()
            .any(|message| message.entity == Some(entity))
    );
    assert!(read::<BoxddBodyMoveMessage>(&mut app).is_empty());
}
