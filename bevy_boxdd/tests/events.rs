use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{Position, Vec2 as NativeVec2},
    prelude::*,
};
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

#[test]
fn spatial_messages_from_multiple_steps_can_share_a_projection_after_rebasing() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_event_interests(BoxddEventInterests::ALL));
    let start = Position::new(100.0, -200.0);
    let next = start + NativeVec2::new(64.0, 32.0);
    app.insert_resource(BoxddWorldOrigin::new(start));
    let floor = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::rectangle(10.0, 1.0),
            Transform::from_xyz(0.0, -0.5, 0.0),
            PhysicsMaterial {
                enable_hit_events: true,
                ..Default::default()
            },
        ))
        .id();
    let spawn = |app: &mut App, local: Vec2| {
        app.world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(0.5),
                Transform::from_translation(local.extend(0.0)),
                LinearVelocity(Vec2::new(0.0, -12.0)),
            ))
            .id()
    };
    let first = spawn(&mut app, Vec2::new(0.25, 1.0));
    step(&mut app, 8);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(next);
    step(&mut app, 1);
    let second_point = app
        .world()
        .resource::<BoxddWorldOrigin>()
        .to_local(start + NativeVec2::new(3.25, 1.0));
    let second = spawn(&mut app, second_point);
    step(&mut app, 8);

    let moves = read::<BoxddBodyMoveMessage>(&mut app);
    let hits = read::<BoxddContactHitMessage>(&mut app);
    for (entity, emission_origin, x) in [(first, start, 0.25), (second, next, 3.25)] {
        let on_floor = start + NativeVec2::new(x, 0.0);
        let moved = moves
            .iter()
            .find(|m| m.entity == Some(entity) && m.origin == emission_origin)
            .unwrap();
        assert_eq!(moved.local_transform(moved.origin), moved.transform);
        assert_eq!(moved.world_transform.p.x, on_floor.x);
        assert_eq!(moved.local_transform(next).translation.x, x - 64.0);

        let hit = hits
            .iter()
            .find(|m| {
                let entities = [m.entity_a, m.entity_b];
                entities.contains(&Some(entity)) && entities.contains(&Some(floor))
            })
            .unwrap();
        assert_eq!(hit.origin, emission_origin);
        assert_eq!(hit.local_point(hit.origin), hit.point);
        assert!(hit.world_point.distance(on_floor) < 0.1);
        let projected = hit.local_point(next);
        assert!((projected.x - (x - 64.0)).abs() < 0.001);
        assert!((projected.y + 32.0).abs() < 0.1);
    }
}
