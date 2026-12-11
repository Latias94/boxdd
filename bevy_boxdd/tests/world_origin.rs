use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{Position, Vec2 as NativeVec2, WorldTransform},
    prelude::*,
};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec2, Vec3};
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
        assert_eq!(hit.origin, start);
        assert_eq!(hit.world_point, start + NativeVec2::new(1.5, 1.5));
        assert_eq!(hit.local_point(start + NativeVec2::X), Vec2::new(0.5, 1.5));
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

#[test]
fn late_z_and_scale_edits_survive_writeback_during_a_rebase() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    app.insert_resource(BoxddWorldOrigin::default());
    let body = app
        .world_mut()
        .spawn((
            RigidBody::Kinematic,
            Transform::from_xyz(0.25, 1.5, 0.0),
            LinearVelocity(Vec2::new(2.0, 2.0)),
            AngularVelocity(1.0),
        ))
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    let native_pose = |app: &App| -> WorldTransform {
        let world = app.world().resource::<BoxddPhysicsWorld>().world();
        world
            .body(world.entity_body(body).unwrap())
            .unwrap()
            .transform()
    };
    let before = native_pose(&app);
    app.add_systems(
        FixedUpdate,
        (move |mut transforms: Query<&mut Transform>, mut edited: Local<bool>| {
            if !*edited {
                let mut transform = transforms.get_mut(body).unwrap();
                transform.translation.z = 7.0;
                transform.scale = Vec3::splat(3.0);
                *edited = true;
            }
        })
        .after(BoxddPhysicsSet::Prepare)
        .before(BoxddPhysicsSet::Rebase),
    );
    #[cfg(feature = "double-precision")]
    let next = Position::new(33_554_432.0, -33_554_432.0);
    #[cfg(not(feature = "double-precision"))]
    let next = Position::new(12.0, -7.0);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(next);
    app.world_mut().run_schedule(FixedUpdate);
    let moved = native_pose(&app);
    assert!(moved.p.x > before.p.x && moved.q.radians() > before.q.radians());
    let transform = app.world().get::<Transform>(body).unwrap();
    let xy = moved.p.relative_to(next);
    assert_eq!(transform.translation, Vec3::new(xy.x, xy.y, 7.0));
    assert_eq!(transform.rotation, Quat::from_rotation_z(moved.q.radians()));
    assert_eq!(transform.scale, Vec3::splat(3.0));

    app.world_mut().get_mut::<Transform>(body).unwrap().scale = Vec3::splat(4.0);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::ZERO);
    app.world_mut().run_schedule(FixedUpdate);
    let restored = native_pose(&app);
    assert_eq!(restored.p - moved.p, moved.p - before.p);
    let local = app.world().get::<Transform>(body).unwrap();
    let expected = restored.p.relative_to(Position::ZERO);
    assert_eq!(local.translation, Vec3::new(expected.x, expected.y, 7.0));
    assert_eq!(local.scale, Vec3::splat(4.0));
}

#[test]
fn a_late_xy_and_rotation_edit_is_applied_in_the_next_prepare() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    let entity = app.world_mut().spawn(RigidBody::Static).id();
    app.add_systems(
        FixedUpdate,
        (move |mut transforms: Query<&mut Transform>, mut edited: Local<bool>| {
            if !*edited {
                *transforms.get_mut(entity).unwrap() =
                    Transform::from_xyz(4.0, 3.0, 2.0).with_rotation(Quat::from_rotation_z(0.5));
                *edited = true;
            }
        })
        .after(BoxddPhysicsSet::Step)
        .before(BoxddPhysicsSet::Writeback),
    );
    app.world_mut().run_schedule(FixedUpdate);
    let native_pose = |app: &App| {
        let world = app.world().resource::<BoxddPhysicsWorld>().world();
        world
            .body(world.entity_body(entity).unwrap())
            .unwrap()
            .transform()
    };
    assert_eq!(native_pose(&app).p, Position::ZERO);
    assert_eq!(
        app.world().get::<Transform>(entity).unwrap().translation,
        Vec3::new(4.0, 3.0, 2.0)
    );
    app.world_mut().run_schedule(FixedUpdate);
    let pose = native_pose(&app);
    assert_eq!(pose.p, Position::new(4.0, 3.0));
    assert!((pose.q.radians() - 0.5).abs() < 0.002);
}

#[cfg(feature = "double-precision")]
#[test]
fn unattached_volume_centers_keep_their_precision_across_a_large_round_trip() {
    use bevy_ecs::entity_disabling::Disabled;

    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    app.insert_resource(BoxddWorldOrigin::default());
    let water_origin = Vec3::new(0.25, -1.5, 3.0);
    let wind_origin = Vec3::new(0.75, -0.5, 4.0);
    let water = app
        .world_mut()
        .spawn((
            BuoyancyVolume::default(),
            Transform::from_translation(water_origin),
        ))
        .id();
    let wind = app
        .world_mut()
        .spawn((
            WindZone {
                half_extents: Vec2::splat(0.25),
                velocity: Vec2::X,
                ..Default::default()
            },
            Transform::from_translation(wind_origin),
        ))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(0.125),
            LinearVelocity::default(),
            Transform::from_translation(wind_origin),
        ))
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().entity_mut(water).insert(Disabled);
    let far = Position::new(33_554_432.0, 33_554_432.0);
    let rebase = |app: &mut App, position| {
        app.world_mut()
            .resource_mut::<BoxddWorldOrigin>()
            .rebase(position);
        app.world_mut().run_schedule(FixedUpdate);
    };
    rebase(&mut app, far);
    let local = |app: &App, entity| app.world().get::<Transform>(entity).unwrap().translation;
    let origin = app.world().resource::<BoxddWorldOrigin>();
    let center = |position: Vec3| Position::new(position.x.into(), position.y.into());
    assert_eq!(
        local(&app, water),
        origin.to_local(center(water_origin)).extend(water_origin.z)
    );
    assert_eq!(
        local(&app, wind),
        origin.to_local(center(wind_origin)).extend(wind_origin.z)
    );
    let speed = |app: &App| app.world().get::<LinearVelocity>(actor).unwrap().0.x;
    let before = speed(&app);
    app.world_mut().run_schedule(FixedUpdate);
    assert!(speed(&app) > before);

    rebase(&mut app, Position::ZERO);
    assert_eq!(local(&app, wind), wind_origin);
    assert_eq!(local(&app, water), water_origin);
    app.world_mut().entity_mut(water).remove::<Disabled>();
    app.world_mut()
        .get_mut::<Transform>(water)
        .unwrap()
        .translation
        .x = 1.25;
    rebase(&mut app, far);
    rebase(&mut app, Position::ZERO);
    assert_eq!(
        local(&app, water),
        Vec3::new(1.25, water_origin.y, water_origin.z)
    );
}

#[test]
fn disabled_body_keeps_absolute_position_across_rebase() {
    use bevy_ecs::entity_disabling::Disabled;
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.insert_resource(BoxddWorldOrigin::default());
    let entity = app
        .world_mut()
        .spawn((RigidBody::Static, Transform::from_xyz(4.0, 0.0, 0.0)))
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().entity_mut(entity).insert(Disabled);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::new(100.0, 0.0));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        app.world().get::<Transform>(entity).unwrap().translation.x,
        -96.0
    );
    app.world_mut().entity_mut(entity).remove::<Disabled>();
    app.world_mut().run_schedule(FixedUpdate);
    let world = app.world().resource::<BoxddPhysicsWorld>().world();
    assert_eq!(
        world
            .body(world.entity_body(entity).unwrap())
            .unwrap()
            .position(),
        Position::new(4.0, 0.0)
    );
}

#[test]
fn late_xy_edit_survives_rebase() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.insert_resource(BoxddWorldOrigin::default());
    let entity = app.world_mut().spawn(RigidBody::Static).id();
    app.add_systems(
        FixedUpdate,
        (move |mut bodies: Query<&mut Transform>, mut edited: Local<bool>| {
            if !*edited {
                bodies.get_mut(entity).unwrap().translation.x = 4.0;
                *edited = true;
            }
        })
        .after(BoxddPhysicsSet::Prepare)
        .before(BoxddPhysicsSet::Rebase),
    );
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::new(100.0, 0.0));
    for _ in 0..2 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    assert_eq!(
        app.world().get::<Transform>(entity).unwrap().translation.x,
        -96.0
    );
    let world = app.world().resource::<BoxddPhysicsWorld>().world();
    assert_eq!(
        world
            .body(world.entity_body(entity).unwrap())
            .unwrap()
            .position(),
        Position::new(4.0, 0.0)
    );
}

#[cfg(feature = "double-precision")]
#[test]
fn overflow_rebase_is_rejected_and_replacement_preserves_fractional_position() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.insert_resource(BoxddWorldOrigin::new(Position::new(33_554_432.0, 0.0)));
    let entity = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_xyz(0.25, 0.0, 0.0),
            BuoyancyVolume::default(),
            WindZone::default(),
        ))
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::ZERO);
    app.world_mut().run_schedule(FixedUpdate);
    app.insert_resource(BoxddPhysicsWorld::default());
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::new(f64::MAX, 0.0));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        app.world().resource::<BoxddWorldOrigin>().active(),
        Position::ZERO
    );
    assert!(
        app.world()
            .get::<Transform>(entity)
            .unwrap()
            .translation
            .is_finite()
    );
    let world = app.world().resource::<BoxddPhysicsWorld>().world();
    assert_eq!(
        world
            .body(world.entity_body(entity).unwrap())
            .unwrap()
            .position(),
        Position::new(33_554_432.25, 0.0)
    );
}

#[cfg(feature = "double-precision")]
#[test]
fn attached_water_and_wind_use_fractional_native_centers_after_rebuild() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::NEG_Y * 10.0));
    let far = Position::new(33_554_432.0, 33_554_432.0);
    app.insert_resource(BoxddWorldOrigin::new(far));
    let volume = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_xyz(0.25, 0.25, 0.0),
            BuoyancyVolume {
                half_extents: Vec2::splat(0.1),
                density: 10.0,
                ..Default::default()
            },
            WindZone {
                half_extents: Vec2::splat(0.1),
                velocity: Vec2::X * 2.0,
                ..Default::default()
            },
        ))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(0.05),
            Transform::from_xyz(0.25, 0.25, 0.0),
            LinearVelocity::default(),
        ))
        .id();
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::ZERO);
    app.world_mut().run_schedule(FixedUpdate);
    app.insert_resource(BoxddPhysicsWorld::new(
        bevy_boxdd::boxdd::WorldDef::default().gravity([0.0, -10.0]),
    ));
    for _ in 0..3 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let world = app.world().resource::<BoxddPhysicsWorld>().world();
    assert_eq!(
        world
            .body(world.entity_body(volume).unwrap())
            .unwrap()
            .position(),
        far + NativeVec2::splat(0.25)
    );
    let speed = app.world().get::<LinearVelocity>(actor).unwrap().0;
    assert!(speed.x > 0.0 && speed.y > 0.0, "{speed:?}");
}

#[test]
fn custom_disabled_bodies_and_volumes_are_reprojected() {
    #[derive(Component)]
    struct Paused;
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.world_mut().register_disabling_component::<Paused>();
    app.insert_resource(BoxddWorldOrigin::default());
    let body = app
        .world_mut()
        .spawn((RigidBody::Static, Transform::from_xyz(4.0, 0.0, 0.0)))
        .id();
    let wind = app
        .world_mut()
        .spawn((WindZone::default(), Transform::from_xyz(8.0, 0.0, 0.0)))
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().entity_mut(body).insert(Paused);
    app.world_mut().entity_mut(wind).insert(Paused);
    app.world_mut()
        .resource_mut::<BoxddWorldOrigin>()
        .rebase(Position::new(100.0, 0.0));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        app.world().get::<Transform>(body).unwrap().translation.x,
        -96.0
    );
    assert_eq!(
        app.world().get::<Transform>(wind).unwrap().translation.x,
        -92.0
    );
    app.world_mut().entity_mut(body).remove::<Paused>();
    app.world_mut().entity_mut(wind).remove::<Paused>();
    app.world_mut().run_schedule(FixedUpdate);
    let world = app.world().resource::<BoxddPhysicsWorld>().world();
    assert_eq!(
        world
            .body(world.entity_body(body).unwrap())
            .unwrap()
            .position(),
        Position::new(4.0, 0.0)
    );
}
