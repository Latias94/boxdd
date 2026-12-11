use super::*;

#[test]
fn distance_spring_limits_and_motor() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let def =
        DistanceJointDef::from_world_anchors(&world, body_a, body_b, Position::ZERO, (0.0f32, 2.0))
            .unwrap()
            .limits(3.0, -1.0);
    let id = world.create_distance_joint(def).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.distance_joint(id).unwrap();
    assert_eq!(joint.current_length(), 2.0);
    assert_eq!(joint.limits(), (crate::core::global::linear_slop(), 3.0));

    let mut joint = world.distance_joint_mut(id).unwrap();
    joint.set_limits(-2.0, 0.0);
    let slop = crate::core::global::linear_slop();
    assert_eq!(joint.limits(), (slop, slop));
    joint.set_limits(3.0, -1.0);
    assert_eq!(joint.limits(), (slop, 3.0));
    assert_eq!(joint.rest_length(), 2.0);
    assert!(!joint.is_spring_enabled());
    joint.set_rest_length(1.0);
    joint.enable_spring(true);
    joint.set_spring_hertz(4.0);
    joint.set_spring_damping_ratio(0.5);
    joint.set_spring_force_range(-60.0, 90.0);
    joint.enable_limit(true);
    joint.set_limits(0.5, 3.0);
    joint.enable_motor(true);
    joint.set_target_motor_speed(-0.4);
    joint.set_max_motor_force(5.0);
    assert_eq!(joint.rest_length(), 1.0);
    assert!(joint.is_spring_enabled());
    assert_eq!(joint.spring_hertz(), 4.0);
    assert_eq!(joint.spring_damping_ratio(), 0.5);
    assert_eq!(joint.spring_force_range(), (-60.0, 90.0));
    assert!(joint.is_limit_enabled());
    assert_eq!(joint.limits(), (0.5, 3.0));
    assert!(joint.is_motor_enabled());
    assert_eq!(joint.target_motor_speed(), -0.4);
    assert_eq!(joint.max_motor_force(), 5.0);

    world.step(1.0 / 60.0, 4);
    let joint = world.distance_joint(id).unwrap();
    assert!(joint.current_length() < 2.0);
    assert!((-60.001..0.0).contains(&joint.spring_force()));
    assert!(joint.current_motor_force().abs() <= 5.001);
    check_diagnostics(&world, id);
    world.distance_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn filter_joint_toggles_contacts() {
    let mut world = zero_gravity();
    let body_a = box_body(
        &mut world,
        ffi::b2BodyType_b2_staticBody,
        Position::ZERO,
        Rot::IDENTITY,
    );
    let anchor = Position::new(0.5, 0.0);
    let body_b = box_body(
        &mut world,
        ffi::b2BodyType_b2_dynamicBody,
        anchor,
        Rot::IDENTITY,
    );
    let def = FilterJointDef::from_world_anchor(&world, body_a, body_b, anchor).unwrap();
    let id = world.create_filter_joint(def).unwrap();
    check_frames(&world, id, def.base);
    world.step(1.0 / 60.0, 4);
    assert!(!world.filter_joint(id).unwrap().collide_connected());
    assert_eq!(
        unsafe { ffi::b2Body_GetContactCapacity(body_b.into_raw()) },
        0
    );

    let mut joint = world.filter_joint_mut(id).unwrap();
    joint.set_collide_connected(true);
    assert!(joint.collide_connected());
    joint.wake_bodies();
    world.step(1.0 / 60.0, 4);
    assert_eq!(
        unsafe { ffi::b2Body_GetContactCapacity(body_b.into_raw()) },
        1
    );
    check_diagnostics(&world, id);
    world.filter_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn motor_joint_controls_velocity_and_springs() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let def = MotorJointDef::from_world_anchor(&world, body_a, body_b, [0.0f32, 2.0])
        .unwrap()
        .linear_velocity((0.1, 0.0))
        .angular_velocity(0.25)
        .max_velocity_force(30.0)
        .max_velocity_torque(20.0)
        .linear_hertz(1.0)
        .angular_hertz(2.0)
        .linear_damping_ratio(0.2)
        .angular_damping_ratio(0.3)
        .max_spring_force(10.0)
        .max_spring_torque(5.0);
    let id = world.create_motor_joint(def).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.motor_joint(id).unwrap();
    assert_eq!(joint.linear_velocity(), def.linear_velocity);
    assert_eq!(joint.angular_velocity(), def.angular_velocity);
    assert_eq!(joint.max_velocity_force(), def.max_velocity_force);
    assert_eq!(joint.max_velocity_torque(), def.max_velocity_torque);
    assert_eq!(joint.linear_hertz(), def.linear_hertz);
    assert_eq!(joint.angular_hertz(), def.angular_hertz);
    assert_eq!(joint.linear_damping_ratio(), def.linear_damping_ratio);
    assert_eq!(joint.angular_damping_ratio(), def.angular_damping_ratio);
    assert_eq!(joint.max_spring_force(), def.max_spring_force);
    assert_eq!(joint.max_spring_torque(), def.max_spring_torque);

    let mut joint = world.motor_joint_mut(id).unwrap();
    joint.set_linear_velocity([1.5, 0.0]);
    joint.set_angular_velocity(0.8);
    joint.set_max_velocity_force(50.0);
    joint.set_max_velocity_torque(40.0);
    joint.set_linear_hertz(3.0);
    joint.set_angular_hertz(4.0);
    joint.set_linear_damping_ratio(0.4);
    joint.set_angular_damping_ratio(0.6);
    joint.set_max_spring_force(0.5);
    joint.set_max_spring_torque(0.25);
    assert_eq!(joint.linear_velocity(), Vec2::new(1.5, 0.0));
    assert_eq!(joint.angular_velocity(), 0.8);
    assert_eq!(joint.max_velocity_force(), 50.0);
    assert_eq!(joint.max_velocity_torque(), 40.0);
    assert_eq!(joint.linear_hertz(), 3.0);
    assert_eq!(joint.angular_hertz(), 4.0);
    assert_eq!(joint.linear_damping_ratio(), 0.4);
    assert_eq!(joint.angular_damping_ratio(), 0.6);
    assert_eq!(joint.max_spring_force(), 0.5);
    assert_eq!(joint.max_spring_torque(), 0.25);

    drive(&mut world);
    assert!(unsafe { ffi::b2Body_GetLinearVelocity(body_b.into_raw()) }.x > 0.5);
    assert!(unsafe { ffi::b2Body_GetAngularVelocity(body_b.into_raw()) } > 0.3);
    check_diagnostics(&world, id);
    world.motor_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn mover_joint_drives_two_linear_axes() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let def = MoverJointDef::from_world_anchor(&world, body_a, body_b, (0.0f32, 2.0))
        .unwrap()
        .linear_velocity([0.5, -0.25])
        .max_velocity_force([30.0, 40.0]);
    let id = world.create_mover_joint(def).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.mover_joint(id).unwrap();
    assert_eq!(joint.linear_velocity(), def.linear_velocity);
    assert_eq!(joint.max_velocity_force(), def.max_velocity_force);

    let mut joint = world.mover_joint_mut(id).unwrap();
    joint.set_linear_velocity((2.0, 0.75));
    joint.set_max_velocity_force((22.0, 33.0));
    joint.set_max_velocity_force((-1.0, 5.0));
    joint.set_max_velocity_force((5.0, f32::NAN));
    assert_eq!(joint.linear_velocity(), Vec2::new(2.0, 0.75));
    assert_eq!(joint.max_velocity_force(), Vec2::new(22.0, 33.0));
    drive(&mut world);
    let velocity = unsafe { ffi::b2Body_GetLinearVelocity(body_b.into_raw()) };
    assert!(velocity.x > 1.0 && velocity.y > 0.5);
    check_diagnostics(&world, id);
    world.mover_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn pogo_joint_pushes_along_the_contact_normal() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let def =
        PogoJointDef::from_world_anchors(&world, body_a, body_b, Position::ZERO, [0.0f32, 2.0])
            .unwrap()
            .rest_length(2.5)
            .spring_hertz(2.0)
            .spring_damping_ratio(0.5)
            .max_tension_force(10.0)
            .max_compression_force(100.0)
            .impulse(0.125)
            .velocity(0.5);
    assert_eq!(def.normal, Vec2::Y);
    assert!(matches!(
        world.create_pogo_joint(def.normal(Vec2::ZERO)),
        Err(crate::Error::InvalidArgument { .. })
    ));
    let id = world.create_pogo_joint(def.normal([0.0, 1.0e30])).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.pogo_joint(id).unwrap();
    assert_eq!(joint.current_length(), 2.0);
    assert_eq!(joint.rest_length(), 2.5);
    assert_eq!(joint.spring_hertz(), 2.0);
    assert_eq!(joint.spring_damping_ratio(), 0.5);
    assert_eq!(joint.impulse(), 0.125);
    assert_eq!(joint.current_speed(), 0.5);

    let mut joint = world.pogo_joint_mut(id).unwrap();
    joint.set_rest_length(3.0);
    joint.set_spring_hertz(4.0);
    joint.set_spring_damping_ratio(0.75);
    assert_eq!(joint.rest_length(), 3.0);
    assert_eq!(joint.spring_hertz(), 4.0);
    assert_eq!(joint.spring_damping_ratio(), 0.75);

    world.step(1.0 / 60.0, 4);
    let joint = world.pogo_joint(id).unwrap();
    assert!(joint.current_length() > 2.0);
    assert!(joint.current_speed().is_finite());
    assert!(joint.impulse().is_finite());
    check_diagnostics(&world, id);
    world.pogo_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn prismatic_joint_slides_along_its_world_axis() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let anchor = Position::new(0.0, 2.0);
    let def =
        PrismaticJointDef::from_world_anchor_and_axis(&world, body_a, body_b, anchor, [0.0, 2.0])
            .unwrap()
            .limits(-1.0, 2.0)
            .target_translation(0.25);
    let id = world.create_prismatic_joint(def).unwrap();
    check_frames(&world, id, def.base);
    check_frame(body_a, def.base.local_frame_a, anchor, Vec2::Y);
    let joint = world.prismatic_joint(id).unwrap();
    assert_eq!(joint.current_translation(), 0.0);
    assert_eq!(joint.target_translation(), 0.25);
    assert_eq!(joint.limits(), (-1.0, 2.0));

    let mut joint = world.prismatic_joint_mut(id).unwrap();
    joint.enable_spring(true);
    joint.set_spring_hertz(1.5);
    joint.set_spring_damping_ratio(0.4);
    joint.set_target_translation(0.5);
    joint.enable_limit(true);
    joint.set_limits(-0.5, 1.0);
    joint.enable_motor(true);
    joint.set_target_motor_speed(1.5);
    joint.set_max_motor_force(30.0);
    assert!(joint.is_spring_enabled());
    assert_eq!(joint.spring_hertz(), 1.5);
    assert_eq!(joint.spring_damping_ratio(), 0.4);
    assert_eq!(joint.target_translation(), 0.5);
    assert!(joint.is_limit_enabled());
    assert_eq!(joint.limits(), (-0.5, 1.0));
    assert!(joint.is_motor_enabled());
    assert_eq!(joint.target_motor_speed(), 1.5);
    assert_eq!(joint.max_motor_force(), 30.0);

    drive(&mut world);
    let joint = world.prismatic_joint(id).unwrap();
    assert!((0.1..1.0).contains(&joint.current_translation()));
    assert!(joint.current_speed() > 0.5);
    assert!(joint.current_motor_force().abs() <= 30.001);
    assert!(
        unsafe { ffi::b2Body_GetPosition(body_b.into_raw()) }
            .x
            .abs()
            < 0.001
    );
    check_diagnostics(&world, id);
    world.prismatic_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn revolute_joint_rotates_with_a_spring_torque_cap() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let anchor = Position::new(0.0, 2.0);
    let def = RevoluteJointDef::from_world_anchor(&world, body_a, body_b, anchor)
        .unwrap()
        .target_angle(0.25)
        .max_spring_torque(2.5)
        .limits(-0.75, 0.75);
    let id = world.create_revolute_joint(def).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.revolute_joint(id).unwrap();
    assert_eq!(joint.current_angle(), 0.0);
    assert_eq!(joint.target_angle(), 0.25);
    assert_eq!(joint.max_spring_torque(), 2.5);
    assert_eq!(joint.limits(), (-0.75, 0.75));

    let mut joint = world.revolute_joint_mut(id).unwrap();
    joint.enable_spring(true);
    joint.set_spring_hertz(2.0);
    joint.set_spring_damping_ratio(0.6);
    joint.set_max_spring_torque(1.5);
    joint.set_target_angle(f32::MAX);
    joint.set_target_angle(f32::NAN);
    assert_eq!(joint.target_angle(), core::f32::consts::PI);
    joint.set_target_angle(0.5);
    joint.enable_limit(true);
    joint.set_limits(-1.0, 1.5);
    joint.enable_motor(true);
    joint.set_target_motor_speed(2.0);
    joint.set_max_motor_torque(10.0);
    assert!(joint.is_spring_enabled());
    assert_eq!(joint.spring_hertz(), 2.0);
    assert_eq!(joint.spring_damping_ratio(), 0.6);
    assert_eq!(joint.max_spring_torque(), 1.5);
    assert_eq!(joint.target_angle(), 0.5);
    assert!(joint.is_limit_enabled());
    assert_eq!(joint.limits(), (-1.0, 1.5));
    assert!(joint.is_motor_enabled());
    assert_eq!(joint.target_motor_speed(), 2.0);
    assert_eq!(joint.max_motor_torque(), 10.0);

    drive(&mut world);
    let joint = world.revolute_joint(id).unwrap();
    assert!((0.1..1.5).contains(&joint.current_angle()));
    assert!(joint.current_speed() > 0.5);
    assert!(joint.current_motor_torque().abs() <= 10.001);
    assert!(joint.linear_separation() < 0.001);
    check_diagnostics(&world, id);
    world.revolute_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn weld_joint_holds_under_gravity() {
    let mut world = World::default();
    let (body_a, body_b) = body_pair(&mut world);
    let anchor = Position::new(0.0, 2.0);
    let def = WeldJointDef::from_world_anchor(&world, body_a, body_b, anchor)
        .unwrap()
        .linear_hertz(7.0)
        .angular_hertz(8.0)
        .linear_damping_ratio(0.3)
        .angular_damping_ratio(0.4);
    let id = world.create_weld_joint(def).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.weld_joint(id).unwrap();
    assert_eq!(joint.linear_hertz(), 7.0);
    assert_eq!(joint.angular_hertz(), 8.0);
    assert_eq!(joint.linear_damping_ratio(), 0.3);
    assert_eq!(joint.angular_damping_ratio(), 0.4);

    let mut joint = world.weld_joint_mut(id).unwrap();
    joint.set_linear_hertz(0.0);
    joint.set_angular_hertz(0.0);
    joint.set_linear_damping_ratio(1.0);
    joint.set_angular_damping_ratio(0.6);
    assert_eq!(joint.linear_hertz(), 0.0);
    assert_eq!(joint.angular_hertz(), 0.0);
    assert_eq!(joint.linear_damping_ratio(), 1.0);
    assert_eq!(joint.angular_damping_ratio(), 0.6);

    drive(&mut world);
    let joint = world.weld_joint(id).unwrap();
    assert!(joint.constraint_force().y > 0.0);
    assert!(joint.linear_separation() < 0.01);
    assert!(joint.angular_separation().abs() < 0.01);
    check_diagnostics(&world, id);
    world.weld_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn wheel_joint_combines_suspension_and_rotation() {
    let mut world = World::default();
    let (body_a, body_b) = body_pair(&mut world);
    let anchor = Position::new(0.0, 2.0);
    let def = WheelJointDef::from_world_anchor_and_axis(&world, body_a, body_b, anchor, Vec2::Y)
        .unwrap()
        .enable_spring(false);
    let id = world.create_wheel_joint(def).unwrap();
    check_frames(&world, id, def.base);
    check_frame(body_a, def.base.local_frame_a, anchor, Vec2::Y);
    let mut joint = world.wheel_joint_mut(id).unwrap();
    assert!(!joint.is_spring_enabled());
    joint.enable_spring(true);
    joint.set_spring_hertz(3.0);
    joint.set_spring_damping_ratio(0.5);
    joint.enable_limit(true);
    joint.set_limits(-0.5, 0.75);
    joint.enable_motor(true);
    joint.set_target_motor_speed(2.0);
    joint.set_max_motor_torque(6.0);
    assert!(joint.is_spring_enabled());
    assert_eq!(joint.spring_hertz(), 3.0);
    assert_eq!(joint.spring_damping_ratio(), 0.5);
    assert!(joint.is_limit_enabled());
    assert_eq!(joint.limits(), (-0.5, 0.75));
    assert!(joint.is_motor_enabled());
    assert_eq!(joint.target_motor_speed(), 2.0);
    assert_eq!(joint.max_motor_torque(), 6.0);

    drive(&mut world);
    let position = unsafe { ffi::b2Body_GetPosition(body_b.into_raw()) };
    assert!(position.x.abs() < 0.001);
    assert!((1.49..2.0).contains(&position.y));
    assert!(unsafe { ffi::b2Body_GetAngularVelocity(body_b.into_raw()) } > 0.5);
    let joint = world.wheel_joint(id).unwrap();
    assert!(joint.current_motor_torque().abs() <= 6.001);
    check_diagnostics(&world, id);
    world.wheel_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}

#[test]
fn motion_lock_can_switch_locked_axes() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let anchor = Position::new(0.0, 2.0);
    let def = MotionLockJointDef::from_world_anchor(&world, body_a, body_b, anchor)
        .unwrap()
        .lock_linear_x(true)
        .lock_linear_y(false);
    let id = world.create_motion_lock_joint(def).unwrap();
    check_frames(&world, id, def.base);
    let joint = world.motion_lock_joint(id).unwrap();
    assert!(joint.is_linear_x_locked());
    assert!(!joint.is_linear_y_locked());

    unsafe { ffi::b2Body_SetLinearVelocity(body_b.into_raw(), Vec2::new(2.0, 2.0).into()) };
    drive(&mut world);
    let position = Position::from(unsafe { ffi::b2Body_GetPosition(body_b.into_raw()) });
    assert!(position.x.abs() < 0.001 && position.y > 2.15);

    let mut joint = world.motion_lock_joint_mut(id).unwrap();
    joint.lock_linear_x(false);
    joint.lock_linear_y(true);
    assert!(!joint.is_linear_x_locked());
    assert!(joint.is_linear_y_locked());

    unsafe { ffi::b2Body_SetLinearVelocity(body_b.into_raw(), Vec2::new(2.0, 2.0).into()) };
    drive(&mut world);
    let position = Position::from(unsafe { ffi::b2Body_GetPosition(body_b.into_raw()) });
    assert!(position.x > 0.15 && position.y < 2.05);
    check_diagnostics(&world, id);
    world.motion_lock_joint_mut(id).unwrap().destroy();
    check_destroyed(&mut world, id);
}
