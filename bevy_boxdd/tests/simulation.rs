use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{boxdd, prelude::*};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec2, Vec3};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;

fn physics(app: &App) -> &BoxddPhysicsWorld {
    app.world().resource::<BoxddPhysicsWorld>()
}

fn step(app: &mut App, count: usize) {
    for _ in 0..count {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

#[test]
fn default_plugin_installs_a_send_sync_resource_and_supports_shared_systems() {
    fn resource<T: Resource + Send + Sync>() {}
    resource::<BoxddPhysicsWorld>();
    let world = BoxddPhysicsWorld::default();
    assert_eq!(world.world().gravity(), boxdd::WorldDef::default().gravity);

    fn inspect(physics: Res<BoxddPhysicsWorld>, bodies: Query<Entity, With<RigidBody>>) {
        let world = physics.world();
        let entity = bodies.single().unwrap();
        let id = physics.entity_body(entity).unwrap();
        assert_eq!(physics.body_entity(id), Some(entity));
        assert_eq!(
            world.body(id).unwrap().body_type(),
            boxdd::BodyType::Dynamic
        );
    }

    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.add_systems(FixedUpdate, inspect.after(BoxddPhysicsSet::Writeback));
    app.world_mut().spawn(RigidBody::Dynamic);
    step(&mut app, 2);
    assert!(!app.world().contains_resource::<BoxddWorldOrigin>());
    assert_eq!(physics(&app).world().counters().body_count, 1);
}

#[test]
fn controls_are_bidirectional_and_gravity_does_not_reset_initial_velocity() {
    let mut app = App::new();
    app.add_plugins(
        BoxddPhysicsPlugin::default()
            .with_gravity(Vec2::new(0.0, -9.81))
            .with_worker_count(2)
            .with_sub_steps(6),
    );
    let expected_workers = if cfg!(target_arch = "wasm32") { 1 } else { 2 };
    assert_eq!(physics(&app).world().worker_count(), expected_workers);
    assert_eq!(app.world().resource::<BoxddStepSettings>().sub_steps, 6);
    let dt = app
        .world()
        .resource::<Time<Fixed>>()
        .timestep()
        .as_secs_f32();
    let entity = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Transform::from_xyz(0.0, 5.0, 3.0).with_scale(Vec3::splat(2.0)),
            Collider::square(1.0),
            LinearVelocity(Vec2::new(2.0, 0.0)),
            AngularVelocity(3.0),
            BodySettings {
                angular_damping: 2.0,
                ..Default::default()
            },
        ))
        .id();
    step(&mut app, 1);
    let first = app.world().get::<AngularVelocity>(entity).unwrap().0;
    step(&mut app, 5);
    let velocity = app.world().get::<LinearVelocity>(entity).unwrap().0;
    assert!((velocity.y + 6.0 * 9.81 * dt).abs() < 0.001, "{velocity:?}");
    assert_eq!(velocity.x, 2.0);
    assert!(app.world().get::<AngularVelocity>(entity).unwrap().0 < first);
    let transform = app.world().get::<Transform>(entity).unwrap();
    assert!(transform.translation.y < 5.0);
    assert_eq!(transform.translation.z, 3.0);
    assert_eq!(transform.scale, Vec3::splat(2.0));

    app.world_mut()
        .entity_mut(entity)
        .insert((LinearVelocity(Vec2::new(3.0, 5.0)), AngularVelocity(-2.0)));
    step(&mut app, 1);
    let user_velocity = app.world().get::<LinearVelocity>(entity).unwrap().0;
    assert_eq!(user_velocity.x, 3.0);
    assert!((user_velocity.y - (5.0 - 9.81 * dt)).abs() < 0.001);
    assert!(app.world().get::<AngularVelocity>(entity).unwrap().0 < -1.5);

    let id = physics(&app).entity_body(entity).unwrap();
    app.world_mut()
        .resource_mut::<BoxddPhysicsWorld>()
        .world_mut()
        .body_mut(id)
        .unwrap()
        .set_linear_velocity([9.0, -4.0]);
    step(&mut app, 1);
    let native_velocity = app.world().get::<LinearVelocity>(entity).unwrap().0;
    assert_eq!(native_velocity.x, 9.0);
    assert!((native_velocity.y - (-4.0 - 9.81 * dt)).abs() < 0.001);
}

#[test]
fn applies_persistent_forces_and_consumes_impulses_once() {
    assert_eq!(LinearImpulse::default(), LinearImpulse::new(Vec2::ZERO));
    assert_eq!(AngularImpulse::default(), AngularImpulse::new(0.0));
    assert!(!LinearImpulse::without_waking(Vec2::X).wake);
    assert!(!AngularImpulse::without_waking(1.0).wake);
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    let entity = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::square(1.0),
            LinearVelocity::default(),
            AngularVelocity::default(),
            ExternalForce(Vec2::X),
            ExternalTorque(1.0),
            LinearImpulse::new(Vec2::new(0.0, 4.0)),
            AngularImpulse::new(0.5),
        ))
        .id();
    step(&mut app, 1);
    let first = app.world().get::<LinearVelocity>(entity).unwrap().0;
    let first_spin = app.world().get::<AngularVelocity>(entity).unwrap().0;
    assert!(first.x > 0.0 && (first.y - 4.0).abs() < 0.001);
    assert!(first_spin > 3.0);
    assert_eq!(
        app.world().get::<LinearImpulse>(entity).unwrap().impulse,
        Vec2::ZERO
    );
    assert_eq!(
        app.world().get::<AngularImpulse>(entity).unwrap().impulse,
        0.0
    );
    step(&mut app, 1);
    let second = app.world().get::<LinearVelocity>(entity).unwrap().0;
    let second_spin = app.world().get::<AngularVelocity>(entity).unwrap().0;
    assert!((second.x - 2.0 * first.x).abs() < 0.001);
    assert_eq!(second.y, first.y);
    assert!(second_spin > first_spin && second_spin < first_spin + 0.2);
    app.world_mut()
        .entity_mut(entity)
        .remove::<(ExternalForce, ExternalTorque)>();
    step(&mut app, 1);
    assert_eq!(app.world().get::<LinearVelocity>(entity).unwrap().0, second);
    assert_eq!(
        app.world().get::<AngularVelocity>(entity).unwrap().0,
        second_spin
    );
}

#[test]
fn invalid_body_settings_skip_creation_and_preserve_applied_tuning() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let invalid = BodySettings {
        gravity_scale: f32::NAN,
        linear_damping: -1.0,
        angular_damping: f32::INFINITY,
        ..Default::default()
    };
    let actor = app.world_mut().spawn((RigidBody::Dynamic, invalid)).id();
    step(&mut app, 1);
    assert!(physics(&app).entity_body(actor).is_none());
    app.world_mut()
        .entity_mut(actor)
        .insert(BodySettings::default());
    step(&mut app, 1);
    let id = physics(&app).entity_body(actor).unwrap();
    let check = |app: &App, settings: BodySettings| {
        let world = physics(app).world();
        let body = world.body(id).unwrap();
        assert_eq!(body.gravity_scale(), settings.gravity_scale);
        assert_eq!(body.linear_damping(), settings.linear_damping);
        assert_eq!(body.angular_damping(), settings.angular_damping);
        assert_eq!(body.is_bullet(), settings.bullet);
    };
    check(&app, BodySettings::default());

    let first = BodySettings {
        gravity_scale: -0.5,
        linear_damping: 2.0,
        angular_damping: 3.0,
        ..Default::default()
    };
    app.world_mut().entity_mut(actor).insert(first);
    step(&mut app, 1);
    check(&app, first);

    let revised = BodySettings {
        gravity_scale: 2.0,
        linear_damping: 4.0,
        bullet: true,
        ..first
    };
    for invalid in [
        BodySettings {
            gravity_scale: f32::NAN,
            ..revised
        },
        BodySettings {
            linear_damping: -1.0,
            ..revised
        },
        BodySettings {
            angular_damping: f32::INFINITY,
            ..revised
        },
    ] {
        app.world_mut().entity_mut(actor).insert(invalid);
        step(&mut app, 1);
        check(&app, first);
    }
    app.world_mut().entity_mut(actor).insert(revised);
    step(&mut app, 1);
    check(&app, revised);
}

#[test]
fn compound_collider_lifecycle_and_tuning_preserve_the_right_handles() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    let parent = app.world_mut().spawn_empty().id();
    let child = app
        .world_mut()
        .spawn((
            Collider::rectangle(2.0, 1.0),
            Transform::from_xyz(3.0, 0.0, 0.0),
            ChildOf(parent),
        ))
        .id();
    step(&mut app, 2);
    assert!(physics(&app).entity_shape(child).is_none());

    app.world_mut()
        .entity_mut(parent)
        .insert((RigidBody::Dynamic, Collider::circle(0.5)));
    step(&mut app, 1);
    let body = physics(&app).entity_body(parent).unwrap();
    let base = physics(&app).entity_shape(parent).unwrap();
    let part = physics(&app).entity_shape(child).unwrap();
    assert_eq!(physics(&app).shape_entity(part), Some(child));
    {
        let world = physics(&app).world();
        let shape = world.shape(part).unwrap();
        let polygon = shape.polygon().unwrap();
        assert_eq!(shape.body_id(), body);
        assert_eq!(polygon.centroid(), boxdd::Vec2::new(3.0, 0.0));
        assert!(polygon.vertices().contains(&boxdd::Vec2::new(4.0, 0.5)));
    }

    app.world_mut().entity_mut(parent).insert((
        Transform::from_xyz(10.0, 1.0, 0.0).with_rotation(Quat::from_rotation_z(0.25)),
        BodySettings {
            gravity_scale: 0.5,
            bullet: true,
            ..Default::default()
        },
    ));
    let filter = Filter {
        category_bits: 8,
        ..Default::default()
    };
    app.world_mut().entity_mut(child).insert(PhysicsMaterial {
        density: 3.0,
        surface: SurfaceMaterial::default().friction(0.1).restitution(0.8),
        filter,
        enable_hit_events: true,
        ..Default::default()
    });
    step(&mut app, 1);
    {
        let world = physics(&app).world();
        let actor = world.body(body).unwrap();
        let shape = world.shape(part).unwrap();
        assert!(actor.position().distance([10.0_f32, 1.0]) < 0.000_01);
        assert_eq!(actor.gravity_scale(), 0.5);
        assert!(actor.is_bullet());
        assert!(actor.mass() > 6.0);
        assert_eq!(shape.friction(), 0.1);
        assert_eq!(shape.restitution(), 0.8);
        assert_eq!(shape.filter(), filter);
        assert!(shape.are_hit_events_enabled());
    }

    app.world_mut().entity_mut(parent).remove::<BodySettings>();
    app.world_mut()
        .entity_mut(child)
        .remove::<PhysicsMaterial>();
    step(&mut app, 1);
    assert_eq!(
        physics(&app).world().body(body).unwrap().gravity_scale(),
        1.0
    );
    assert_eq!(physics(&app).world().shape(part).unwrap().density(), 1.0);
    app.world_mut()
        .get_mut::<Transform>(child)
        .unwrap()
        .translation
        .x = 2.0;
    step(&mut app, 1);
    let moved = physics(&app).entity_shape(child).unwrap();
    assert_ne!(part, moved);
    assert_eq!(physics(&app).shape_entity(part), None);
    assert!(!physics(&app).world().is_shape_valid(part));

    let other = app
        .world_mut()
        .spawn((RigidBody::Static, Transform::from_xyz(-4.0, 0.0, 0.0)))
        .id();
    app.world_mut().entity_mut(child).insert(ChildOf(other));
    step(&mut app, 1);
    let reparented = physics(&app).entity_shape(child).unwrap();
    let other_body = physics(&app).entity_body(other).unwrap();
    assert!(!physics(&app).world().is_shape_valid(moved));
    assert_eq!(
        physics(&app).world().shape(reparented).unwrap().body_id(),
        other_body
    );

    app.world_mut().entity_mut(child).remove::<ChildOf>();
    app.world_mut().clear_trackers();
    app.world_mut().clear_trackers();
    step(&mut app, 1);
    assert!(physics(&app).entity_shape(child).is_none());
    assert!(!physics(&app).world().is_shape_valid(reparented));
    app.world_mut().entity_mut(parent).remove::<RigidBody>();
    assert_eq!(physics(&app).body_entity(body), None);
    assert_eq!(physics(&app).shape_entity(base), None);
    assert!(!physics(&app).world().is_body_valid(body));
    app.world_mut()
        .entity_mut(parent)
        .insert(RigidBody::Kinematic);
    step(&mut app, 1);
    assert_ne!(physics(&app).entity_body(parent), Some(body));
    assert!(physics(&app).entity_shape(parent).is_some());
    app.world_mut().despawn(parent);
    assert_eq!(physics(&app).world().counters().body_count, 1);
}

#[test]
fn external_native_destruction_recreates_only_objects_still_authored_in_ecs() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let entity = app
        .world_mut()
        .spawn((RigidBody::Dynamic, Collider::square(1.0)))
        .id();
    step(&mut app, 1);
    let body = physics(&app).entity_body(entity).unwrap();
    let shape = physics(&app).entity_shape(entity).unwrap();
    assert!(
        app.world_mut()
            .resource_mut::<BoxddPhysicsWorld>()
            .world_mut()
            .destroy_body(body)
    );
    step(&mut app, 1);
    assert_ne!(physics(&app).entity_body(entity).unwrap(), body);
    assert_ne!(physics(&app).entity_shape(entity).unwrap(), shape);
    assert_eq!(physics(&app).body_entity(body), None);
    assert_eq!(physics(&app).shape_entity(shape), None);
    app.world_mut().entity_mut(entity).remove::<Collider>();
    step(&mut app, 1);
    assert_eq!(physics(&app).world().counters().shape_count, 0);
}

#[test]
fn invalid_pose_and_tiny_geometry_are_rejected_without_panics() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let invalid = app
        .world_mut()
        .spawn((RigidBody::Static, Transform::from_xyz(f32::NAN, 0.0, 0.0)))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::from_half_extents(Vec2::splat(1e-4)),
            BuoyancyVolume {
                half_extents: Vec2::splat(1e-4),
                ..Default::default()
            },
            WindZone {
                half_extents: Vec2::splat(1e-4),
                ..Default::default()
            },
        ))
        .id();
    step(&mut app, 1);
    assert!(physics(&app).entity_body(invalid).is_none());
    assert!(physics(&app).entity_shape(actor).is_none());
    let id = physics(&app).entity_body(actor).unwrap();
    app.world_mut()
        .get_mut::<Transform>(actor)
        .unwrap()
        .translation
        .x = f32::NAN;
    step(&mut app, 1);
    assert_eq!(
        physics(&app).world().body(id).unwrap().position(),
        boxdd::Position::ZERO
    );
    *app.world_mut().get_mut::<Transform>(actor).unwrap() =
        Transform::from_xyz(5.0, 0.0, 0.0).with_rotation(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
    step(&mut app, 1);
    assert_eq!(
        physics(&app).world().body(id).unwrap().position(),
        boxdd::Position::ZERO
    );
    *app.world_mut().get_mut::<Transform>(actor).unwrap() = Transform::from_xyz(5.0, 0.0, 0.0);
    step(&mut app, 1);
    assert_eq!(
        physics(&app).world().body(id).unwrap().position(),
        boxdd::Position::new(5.0, 0.0)
    );
}

#[test]
fn fixed_step_uses_consumed_delta_when_timestep_changes_mid_tick() {
    use std::time::Duration;
    let mut app = App::new();
    app.add_plugins((
        bevy_time::TimePlugin,
        BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO),
    ));
    app.insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(20)));
    app.insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(
        Duration::from_millis(20),
    ));
    let actor = app
        .world_mut()
        .spawn((RigidBody::Kinematic, LinearVelocity(Vec2::X)))
        .id();
    app.add_systems(
        FixedUpdate,
        (|mut time: ResMut<Time<Fixed>>| time.set_timestep(Duration::from_millis(100)))
            .before(BoxddPhysicsSet::Step),
    );
    app.update();
    app.update();
    assert!((app.world().get::<Transform>(actor).unwrap().translation.x - 0.02).abs() < 1e-6);
}

#[test]
fn plugin_preserves_preinserted_resources_unless_overridden() {
    let mut app = App::new();
    let def = boxdd::WorldDef::default().gravity([1.0, 2.0]);
    let world = BoxddPhysicsWorld::new(def);
    let token = world.world().token();
    app.insert_resource(world);
    app.insert_resource(BoxddStepSettings { sub_steps: 7 });
    app.insert_resource(BoxddEventInterests {
        contacts: true,
        ..Default::default()
    });
    app.add_plugins(BoxddPhysicsPlugin::default());
    assert_eq!(physics(&app).world().token(), token);
    assert_eq!(app.world().resource::<BoxddStepSettings>().sub_steps, 7);
    assert!(app.world().resource::<BoxddEventInterests>().contacts);
    let mut configured = App::new();
    configured.add_plugins(
        BoxddPhysicsPlugin::default()
            .with_world_def(def)
            .with_gravity(Vec2::Y),
    );
    assert_eq!(physics(&configured).world().gravity(), boxdd::Vec2::Y);
}

#[test]
fn custom_filtering_edits_recreate_shape_and_enable_callback() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    let called = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&called);
    app.world_mut()
        .resource_mut::<BoxddPhysicsWorld>()
        .world_mut()
        .set_custom_filter_callback(move |_, _| {
            flag.store(true, Ordering::Relaxed);
            false
        });
    let ground = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::circle(1.0)))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(1.0),
            Transform::from_xyz(1.9, 0.0, 0.0),
        ))
        .id();
    step(&mut app, 1);
    let old = physics(&app).entity_shape(ground).unwrap();
    assert!(!called.load(Ordering::Relaxed));
    app.world_mut().entity_mut(ground).insert(PhysicsMaterial {
        enable_custom_filtering: true,
        ..Default::default()
    });
    app.world_mut()
        .get_mut::<Transform>(actor)
        .unwrap()
        .translation
        .x = 1.5;
    step(&mut app, 1);
    assert_ne!(physics(&app).entity_shape(ground), Some(old));
    assert!(called.load(Ordering::Relaxed));
}
