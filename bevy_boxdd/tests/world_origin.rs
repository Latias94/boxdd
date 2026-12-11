use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{Position, Vec2 as NativeVec2},
    prelude::*,
};
use bevy_math::Vec2;
use bevy_transform::components::Transform;

#[test]
fn optional_origin_rebases_queries_and_transforms_without_moving_box2d() {
    #[cfg(feature = "double-precision")]
    let start = Position::new(10_000_000.25, -10_000_000.25);
    #[cfg(not(feature = "double-precision"))]
    let start = Position::new(32_768.25, -32_768.25);

    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.insert_resource(BoxddWorldOrigin::new(start));
    let body = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_xyz(2.5, 1.5, 7.0),
            Collider::rectangle(2.0, 2.0),
        ))
        .id();
    let child = app
        .world_mut()
        .spawn((
            bevy_ecs::hierarchy::ChildOf(body),
            Transform::from_xyz(4.0, 0.0, 0.0),
            Collider::circle(0.5),
        ))
        .id();
    let wind = app
        .world_mut()
        .spawn((WindZone::default(), Transform::from_xyz(10.0, 10.0, 0.0)))
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    let id;
    let shape;
    let absolute = start + NativeVec2::new(2.5, 1.5);
    {
        let physics = app.world().resource::<BoxddPhysicsWorld>();
        id = physics.entity_body(body).unwrap();
        shape = physics.entity_shape(child).unwrap();
        assert_eq!(physics.world().body(id).unwrap().position(), absolute);
        assert_eq!(physics.to_world(Vec2::new(2.5, 1.5)), absolute);
        let hit = physics
            .cast_ray_closest(
                Vec2::new(-2.0, 1.5),
                Vec2::new(8.0, 0.0),
                QueryFilter::default(),
            )
            .unwrap();
        assert_eq!(hit.entity, Some(body));
        assert_eq!(hit.point, Vec2::new(1.5, 1.5));
    }

    // A teleport authored before the rebase still uses the frame active when it was written.
    app.world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation
        .y = 2.5;
    let next = start + NativeVec2::new(3.0, -4.0);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(next);
    app.world_mut().run_schedule(FixedUpdate);
    let local = app.world().get::<Transform>(body).unwrap().translation;
    assert_eq!(local.truncate(), Vec2::new(-0.5, 6.5));
    assert_eq!(local.z, 7.0);
    assert_eq!(
        app.world().get::<Transform>(child).unwrap().translation.x,
        4.0
    );
    assert_eq!(
        app.world()
            .get::<Transform>(wind)
            .unwrap()
            .translation
            .truncate(),
        Vec2::new(7.0, 14.0),
    );
    assert_eq!(app.world().resource::<BoxddWorldOrigin>().active(), next);
    let physics = app.world().resource::<BoxddPhysicsWorld>();
    assert_eq!(physics.entity_body(body), Some(id));
    assert_eq!(physics.entity_shape(child), Some(shape));
    assert_eq!(
        physics.world().body(id).unwrap().position(),
        absolute + NativeVec2::Y
    );
    let hit = physics
        .cast_ray_closest(
            Vec2::new(-3.0, 6.5),
            Vec2::new(8.0, 0.0),
            QueryFilter::default(),
        )
        .unwrap();
    assert_eq!(hit.point, Vec2::new(-1.5, 6.5));
    assert!(physics.debug_draw_collect(DebugDrawOptions::default()).iter().any(|cmd| matches!(cmd,
        BoxddDebugDrawCommand::SolidPolygon { transform, .. } if transform.translation.truncate() == local.truncate()
    )));
    app.world_mut().run_schedule(FixedUpdate);
    let physics = app.world().resource::<BoxddPhysicsWorld>();
    assert_eq!(
        physics.world().body(id).unwrap().position(),
        absolute + NativeVec2::Y
    );
}
