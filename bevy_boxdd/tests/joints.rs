use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{self, JointId, JointType},
    prelude::*,
};
use bevy_ecs::{
    component::Mutable,
    entity::{EntityCloner, EntityHashMap},
    prelude::*,
};
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn scene() -> App {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    app
}

fn physics(app: &App) -> &BoxddPhysicsWorld {
    app.world().resource::<BoxddPhysicsWorld>()
}

fn step(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn exercise<J: Component<Mutability = Mutable>>(
    kind: JointType,
    make: impl FnOnce(Entity, Entity) -> J,
    change: impl FnOnce(&mut J),
    check: impl FnOnce(&boxdd::World, JointId),
) {
    let mut app = scene();
    let a = app.world_mut().spawn(RigidBody::Static).id();
    let b = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(0.5),
            Transform::from_xyz(0.0, 1.0, 0.0),
        ))
        .id();
    let joint = app.world_mut().spawn(make(a, b)).id();
    step(&mut app);
    let id = physics(&app)
        .entity_joint(joint, kind)
        .expect("native joint on first tick");
    assert_eq!(physics(&app).joint_entity(id), Some(joint));
    assert_eq!(physics(&app).world().joint(id).unwrap().joint_type(), kind);
    change(&mut app.world_mut().get_mut::<J>(joint).unwrap());
    step(&mut app);
    assert_eq!(physics(&app).entity_joint(joint, kind), Some(id));
    check(&physics(&app).world(), id);
    app.world_mut().entity_mut(joint).remove::<J>();
    assert!(!physics(&app).world().is_joint_valid(id));
    assert_eq!(physics(&app).joint_entity(id), None);
}

#[test]
fn all_joint_types_create_and_apply_tuning_in_place() {
    exercise(
        JointType::Distance,
        DistanceJoint::new,
        |joint| {
            joint.enable_spring = true;
            joint.spring_hertz = 3.0;
            joint.rest_length = 1.25;
            joint.enable_motor = true;
            joint.max_motor_force = 11.0;
            joint.target_motor_speed = 0.25;
            joint.enable_limit = true;
            joint.min_length = 0.75;
            joint.max_length = 2.0;
            joint.lower_spring_force = -20.0;
            joint.upper_spring_force = 30.0;
        },
        |world, id| {
            let joint = world.distance_joint(id).unwrap();
            assert_eq!(joint.spring_hertz(), 3.0);
            assert_eq!(joint.rest_length(), 1.25);
            assert!(
                joint.is_spring_enabled() && joint.is_motor_enabled() && joint.is_limit_enabled()
            );
            assert_eq!(joint.max_motor_force(), 11.0);
            assert_eq!(joint.target_motor_speed(), 0.25);
            assert_eq!(joint.limits(), (0.75, 2.0));
            assert_eq!(joint.spring_force_range(), (-20.0, 30.0));
        },
    );

    exercise(
        JointType::Revolute,
        RevoluteJoint::new,
        |joint| {
            joint.config.frame_a.anchor = Vec2::Y;
            joint.enable_limit = true;
            joint.lower_angle = -0.5;
            joint.upper_angle = 0.75;
            joint.enable_motor = true;
            joint.target_motor_speed = 1.0;
            joint.max_motor_torque = 12.0;
            joint.enable_spring = true;
            joint.target_angle = 0.1;
            joint.spring_hertz = 2.0;
        },
        |world, id| {
            let joint = world.revolute_joint(id).unwrap();
            assert_eq!(world.joint(id).unwrap().local_frame_a().p, boxdd::Vec2::Y);
            assert_eq!(joint.limits(), (-0.5, 0.75));
            assert!(
                joint.is_spring_enabled() && joint.is_motor_enabled() && joint.is_limit_enabled()
            );
            assert_eq!(joint.spring_hertz(), 2.0);
            assert_eq!(joint.target_motor_speed(), 1.0);
        },
    );

    exercise(
        JointType::Prismatic,
        PrismaticJoint::new,
        |joint| {
            joint.enable_limit = true;
            joint.enable_spring = true;
            joint.enable_motor = true;
            joint.spring_damping_ratio = 0.45;
            joint.target_translation = 0.25;
            joint.lower_translation = -2.0;
            joint.upper_translation = 2.0;
            joint.max_motor_force = 10.0;
        },
        |world, id| {
            let joint = world.prismatic_joint(id).unwrap();
            assert_eq!(joint.limits(), (-2.0, 2.0));
            assert!(
                joint.is_spring_enabled() && joint.is_motor_enabled() && joint.is_limit_enabled()
            );
            assert_eq!(joint.spring_damping_ratio(), 0.45);
            assert_eq!(joint.target_translation(), 0.25);
            assert_eq!(joint.max_motor_force(), 10.0);
        },
    );

    exercise(
        JointType::Wheel,
        WheelJoint::new,
        |joint| {
            joint.enable_spring = true;
            joint.spring_hertz = 4.0;
            joint.enable_limit = true;
            joint.lower_translation = -0.75;
            joint.upper_translation = 1.0;
            joint.enable_motor = true;
            joint.max_motor_torque = 14.0;
            joint.target_motor_speed = -0.5;
        },
        |world, id| {
            let joint = world.wheel_joint(id).unwrap();
            assert!(
                joint.is_spring_enabled() && joint.is_motor_enabled() && joint.is_limit_enabled()
            );
            assert_eq!(joint.spring_hertz(), 4.0);
            assert_eq!(joint.limits(), (-0.75, 1.0));
            assert_eq!(joint.max_motor_torque(), 14.0);
            assert_eq!(joint.target_motor_speed(), -0.5);
        },
    );

    exercise(
        JointType::Weld,
        WeldJoint::new,
        |joint| {
            joint.linear_hertz = 5.0;
            joint.angular_hertz = 6.0;
            joint.angular_damping_ratio = 0.6;
            joint.config.force_threshold = 3.0;
        },
        |world, id| {
            let joint = world.weld_joint(id).unwrap();
            assert_eq!(joint.linear_hertz(), 5.0);
            assert_eq!(joint.angular_hertz(), 6.0);
            assert_eq!(joint.angular_damping_ratio(), 0.6);
            assert_eq!(world.joint(id).unwrap().force_threshold(), 3.0);
        },
    );

    exercise(
        JointType::Motor,
        MotorJoint::new,
        |joint| {
            joint.linear_velocity = Vec2::new(1.0, 0.75);
            joint.angular_velocity = 0.5;
            joint.max_velocity_force = 10.0;
            joint.max_spring_torque = 1.0;
        },
        |world, id| {
            let joint = world.motor_joint(id).unwrap();
            assert_eq!(joint.linear_velocity(), boxdd::Vec2::new(1.0, 0.75));
            assert_eq!(joint.angular_velocity(), 0.5);
            assert_eq!(joint.max_velocity_force(), 10.0);
            assert_eq!(joint.max_spring_torque(), 1.0);
        },
    );

    exercise(
        JointType::Filter,
        FilterJoint::new,
        |joint| joint.config.collide_connected = true,
        |world, id| assert!(world.joint(id).unwrap().collide_connected()),
    );

    exercise(
        JointType::Mover,
        MoverJoint::new,
        |joint| {
            joint.linear_velocity = Vec2::X;
            joint.max_velocity_force = Vec2::new(10.0, 20.0);
        },
        |world, id| {
            let joint = world.mover_joint(id).unwrap();
            assert_eq!(joint.linear_velocity(), boxdd::Vec2::X);
            assert_eq!(joint.max_velocity_force(), boxdd::Vec2::new(10.0, 20.0));
        },
    );

    exercise(
        JointType::Pogo,
        |a, b| PogoJoint {
            normal: Vec2::Y,
            max_compression_force: 20.0,
            ..PogoJoint::new(a, b)
        },
        |joint| {
            joint.rest_length = 1.5;
            joint.spring_hertz = 3.5;
            joint.spring_damping_ratio = 0.75;
        },
        |world, id| {
            let joint = world.pogo_joint(id).unwrap();
            assert_eq!(joint.rest_length(), 1.5);
            assert_eq!(joint.spring_hertz(), 3.5);
            assert_eq!(joint.spring_damping_ratio(), 0.75);
        },
    );

    exercise(
        JointType::MotionLock,
        MotionLockJoint::new,
        |joint| {
            joint.lock_linear_x = true;
            joint.lock_linear_y = true;
        },
        |world, id| {
            let joint = world.motion_lock_joint(id).unwrap();
            assert!(joint.is_linear_x_locked() && joint.is_linear_y_locked());
        },
    );
}

#[test]
fn joints_wait_for_endpoints_and_replace_only_when_the_binding_changes() {
    let mut app = scene();
    let a = app.world_mut().spawn(RigidBody::Static).id();
    let b = app.world_mut().spawn_empty().id();
    let joint = app
        .world_mut()
        .spawn(DistanceJoint::new(a, b).with_local_anchors(Vec2::X, Vec2::ZERO))
        .id();
    step(&mut app);
    assert!(
        physics(&app)
            .entity_joint(joint, JointType::Distance)
            .is_none()
    );
    app.world_mut()
        .entity_mut(b)
        .insert((RigidBody::Dynamic, Transform::from_xyz(2.0, 0.0, 0.0)));
    step(&mut app);
    let physics_world = physics(&app);
    let id = physics_world
        .entity_joint(joint, JointType::Distance)
        .unwrap();
    let world = physics_world.world();
    let config = JointConfig::at_world_anchor(&world, a, b, Vec2::X, Vec2::Y).unwrap();
    assert_eq!(config.frame_a.anchor, Vec2::X);
    assert!((config.frame_a.angle - std::f32::consts::FRAC_PI_2).abs() < 0.001);
    drop(world);
    app.world_mut().entity_mut(b).remove::<RigidBody>();
    assert!(
        physics(&app)
            .entity_joint(joint, JointType::Distance)
            .is_none()
    );
    assert!(!physics(&app).world().is_joint_valid(id));
    app.world_mut().entity_mut(b).insert(RigidBody::Dynamic);
    step(&mut app);
    let new = physics(&app)
        .entity_joint(joint, JointType::Distance)
        .unwrap();
    assert_ne!(id, new);
    let c = app.world_mut().spawn(RigidBody::Static).id();
    app.world_mut()
        .get_mut::<DistanceJoint>(joint)
        .unwrap()
        .config
        .body_a = c;
    step(&mut app);
    let physics_world = physics(&app);
    let latest = physics_world
        .entity_joint(joint, JointType::Distance)
        .unwrap();
    let world = physics_world.world();
    assert!(!world.is_joint_valid(new));
    assert_eq!(
        world.joint(latest).unwrap().body_a(),
        physics_world.entity_body(c).unwrap()
    );
}

#[test]
fn invalid_joint_edits_leave_native_settings_and_applied_values_intact() {
    let mut app = scene();
    let a = app.world_mut().spawn(RigidBody::Static).id();
    let b = app.world_mut().spawn(RigidBody::Dynamic).id();
    let original = RevoluteJoint {
        enable_spring: true,
        spring_hertz: 2.0,
        spring_damping_ratio: 0.5,
        enable_limit: true,
        lower_angle: -0.5,
        upper_angle: 0.5,
        max_motor_torque: 4.0,
        ..RevoluteJoint::new(a, b)
    };
    let entity = app.world_mut().spawn(original).id();
    step(&mut app);
    let id = physics(&app)
        .entity_joint(entity, JointType::Revolute)
        .unwrap();
    let mut updated = original;
    updated.config.frame_a.anchor = Vec2::X;
    updated.config.force_threshold = 3.0;
    updated.spring_hertz = 6.0;
    updated.target_motor_speed = -2.0;
    for invalid in [
        RevoluteJoint {
            lower_angle: 1.0,
            ..updated
        },
        RevoluteJoint {
            max_motor_torque: -1.0,
            ..updated
        },
        RevoluteJoint {
            spring_damping_ratio: f32::NAN,
            ..updated
        },
        RevoluteJoint {
            spring_hertz: -1.0,
            ..updated
        },
    ] {
        app.world_mut().entity_mut(entity).insert(invalid);
        step(&mut app);
        let world = physics(&app).world();
        let joint = world.revolute_joint(id).unwrap();
        let base = world.joint(id).unwrap();
        assert_eq!(base.local_frame_a().p, boxdd::Vec2::ZERO);
        assert_eq!(base.force_threshold(), original.config.force_threshold);
        assert_eq!(joint.spring_hertz(), original.spring_hertz);
        assert_eq!(joint.spring_damping_ratio(), original.spring_damping_ratio);
        assert_eq!(joint.max_motor_torque(), original.max_motor_torque);
        assert_eq!(joint.target_motor_speed(), original.target_motor_speed);
        assert_eq!(joint.limits(), (original.lower_angle, original.upper_angle));
    }
    app.world_mut().entity_mut(entity).insert(updated);
    step(&mut app);
    let world = physics(&app).world();
    assert_eq!(world.entity_joint(entity, JointType::Revolute), Some(id));
    assert_eq!(world.joint(id).unwrap().local_frame_a().p, boxdd::Vec2::X);
    assert_eq!(
        world.joint(id).unwrap().force_threshold(),
        updated.config.force_threshold
    );
    assert_eq!(
        world.revolute_joint(id).unwrap().spring_hertz(),
        updated.spring_hertz
    );
    assert_eq!(
        world.revolute_joint(id).unwrap().target_motor_speed(),
        updated.target_motor_speed
    );
}

#[test]
fn cloning_a_joint_remaps_both_body_entities() {
    let mut app = scene();
    let world = app.world_mut();
    let a = world.spawn(RigidBody::Static).id();
    let b = world.spawn(RigidBody::Dynamic).id();
    let source = world.spawn(WeldJoint::new(a, b)).id();
    let a_clone = world.spawn_empty().id();
    let b_clone = world.spawn_empty().id();
    let joint_clone = world.spawn_empty().id();
    let mut map: EntityHashMap<_> = [(a, a_clone), (b, b_clone), (source, joint_clone)]
        .into_iter()
        .collect();
    let mut cloner = EntityCloner::build_opt_out(world).finish();
    for entity in [a, b, source] {
        cloner.clone_entity_mapped(world, entity, &mut map);
    }
    let config = world.get::<WeldJoint>(joint_clone).unwrap().config;
    assert_eq!((config.body_a, config.body_b), (a_clone, b_clone));
    step(&mut app);
    let world = physics(&app).world();
    let joint = world
        .joint(world.entity_joint(joint_clone, JointType::Weld).unwrap())
        .unwrap();
    assert_eq!(world.body_entity(joint.body_a()), Some(a_clone));
    assert_eq!(world.body_entity(joint.body_b()), Some(b_clone));
}

#[test]
fn invalid_endpoint_edits_preserve_last_valid_joint() {
    let mut app = scene();
    let a = app.world_mut().spawn(RigidBody::Static).id();
    let b = app.world_mut().spawn(RigidBody::Dynamic).id();
    let missing = app.world_mut().spawn_empty().id();
    let joint = app.world_mut().spawn(DistanceJoint::new(a, b)).id();
    step(&mut app);
    let id = physics(&app)
        .entity_joint(joint, JointType::Distance)
        .unwrap();
    {
        let mut config = app.world_mut().get_mut::<DistanceJoint>(joint).unwrap();
        config.config.body_b = missing;
        config.rest_length = f32::NAN;
    }
    step(&mut app);
    assert_eq!(
        physics(&app).entity_joint(joint, JointType::Distance),
        Some(id)
    );
    {
        let mut config = app.world_mut().get_mut::<DistanceJoint>(joint).unwrap();
        config.config.body_b = a;
        config.rest_length = 1.0;
    }
    step(&mut app);
    assert_eq!(
        physics(&app).entity_joint(joint, JointType::Distance),
        Some(id)
    );
}

#[test]
fn removing_filter_joint_restores_resting_contacts() {
    let mut app = scene();
    let a = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::circle(1.0)))
        .id();
    let b = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(1.0),
            Transform::from_xyz(1.5, 0.0, 0.0),
        ))
        .id();
    let joint = app.world_mut().spawn(FilterJoint::new(a, b)).id();
    for _ in 0..100 {
        step(&mut app);
    }
    let id = physics(&app).entity_body(b).unwrap();
    {
        let world = physics(&app).world();
        let body = world.body(id).unwrap();
        assert!(!body.is_awake());
        assert!(body.contact_data().is_empty());
    }
    app.world_mut().despawn(joint);
    step(&mut app);
    let world = physics(&app).world();
    assert!(!world.body(id).unwrap().contact_data().is_empty());
}

#[test]
fn local_anchor_edits_preserve_joint_frame_angles() {
    let mut ecs = bevy_ecs::world::World::new();
    let a = ecs.spawn_empty().id();
    let b = ecs.spawn_empty().id();
    let joint = RevoluteJoint::new(a, b)
        .with_local_frames(
            JointFrame::new(Vec2::ZERO, 0.25),
            JointFrame::new(Vec2::ZERO, 0.5),
        )
        .with_local_anchors(Vec2::X, Vec2::Y);
    assert_eq!(joint.config.frame_a, JointFrame::new(Vec2::X, 0.25));
    assert_eq!(joint.config.frame_b, JointFrame::new(Vec2::Y, 0.5));
}
