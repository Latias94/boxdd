//! Connect ten payloads to one fixed frame with world-space anchors and axes.

use boxdd::{
    BodyDef, BodyId, DistanceJointDef, FilterJointDef, MotionLockJointDef, MotorJointDef,
    MoverJointDef, PogoJointDef, Polygon, Position, PrismaticJointDef, RevoluteJointDef, Rot,
    ShapeDef, Vec2, WeldJointDef, WheelJointDef, World, WorldScalar,
};

fn payload(world: &mut World, offset: WorldScalar) -> boxdd::Result<(BodyId, Position)> {
    let center = Position::new(offset, 2.0);
    let body = world.create_body(BodyDef::dynamic().position(center));
    world.create_polygon_shape(body, ShapeDef::default(), Polygon::square(0.4))?;
    Ok((body, center))
}

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let frame = world.create_body(BodyDef::static_body());

    // Anchor helpers convert world points and axes into each body's local frame.
    let (body, center) = payload(&mut world, 0.0)?;
    let distance = world.create_distance_joint(
        DistanceJointDef::from_world_anchors(&world, frame, body, center + 2.0 * Vec2::Y, center)?
            .enable_spring(true)
            .spring_hertz(3.0)
            .spring_damping_ratio(0.6),
    )?;

    let (body, center) = payload(&mut world, 4.0)?;
    let revolute = world.create_revolute_joint(
        RevoluteJointDef::from_world_anchor(&world, frame, body, center + 0.35 * Vec2::Y)?
            .enable_motor(true)
            .target_motor_speed(2.0)
            .max_motor_torque(4.0)
            .enable_limit(true)
            .limits(-0.7, 0.7),
    )?;

    let (body, center) = payload(&mut world, 8.0)?;
    let prismatic = world.create_prismatic_joint(
        PrismaticJointDef::from_world_anchor_and_axis(&world, frame, body, center, Vec2::X)?
            .enable_limit(true)
            .limits(-1.0, 1.0)
            .enable_motor(true)
            .target_motor_speed(1.0)
            .max_motor_force(12.0),
    )?;

    let (body, center) = payload(&mut world, 12.0)?;
    let weld = world.create_weld_joint(WeldJointDef::from_world_anchor(
        &world, frame, body, center,
    )?)?;

    let (body, center) = payload(&mut world, 16.0)?;
    let wheel = world.create_wheel_joint(
        WheelJointDef::from_world_anchor_and_axis(&world, frame, body, center, Vec2::Y)?
            .enable_spring(true)
            .spring_hertz(3.0)
            .spring_damping_ratio(0.5),
    )?;

    let (body, center) = payload(&mut world, 20.0)?;
    let motor = world.create_motor_joint(
        MotorJointDef::from_world_anchor(&world, frame, body, center)?
            .linear_velocity([0.5, 0.0])
            .angular_velocity(1.0)
            .max_velocity_force(20.0)
            .max_velocity_torque(4.0),
    )?;

    // The filter joint suppresses contacts with the frame, including this overlapping shape.
    let (filtered, center) = payload(&mut world, 24.0)?;
    world.create_polygon_shape(
        frame,
        ShapeDef::default(),
        Polygon::offset_box(0.4, 0.4, center.relative_to(Position::ZERO), Rot::IDENTITY),
    )?;
    world
        .body_mut(filtered)
        .expect("filtered payload")
        .set_gravity_scale(0.0);
    let filter = world.create_filter_joint(FilterJointDef::from_world_anchor(
        &world, frame, filtered, center,
    )?)?;

    // Mover drives each linear axis, Pogo springs along a normal, and MotionLock locks axes.
    let (body, center) = payload(&mut world, 28.0)?;
    let mover = world.create_mover_joint(
        MoverJointDef::from_world_anchor(&world, frame, body, center)?
            .linear_velocity([1.0, 0.25])
            .max_velocity_force([20.0, 20.0]),
    )?;

    let (body, center) = payload(&mut world, 32.0)?;
    let pogo = world.create_pogo_joint(
        PogoJointDef::from_world_anchors(&world, frame, body, center - Vec2::Y, center)?
            .rest_length(1.2)
            .spring_hertz(3.0)
            .spring_damping_ratio(0.6)
            .max_compression_force(50.0),
    )?;

    let (body, center) = payload(&mut world, 36.0)?;
    let lock = world.create_motion_lock_joint(
        MotionLockJointDef::from_world_anchor(&world, frame, body, center)?
            .lock_linear_x(true)
            .lock_linear_y(false),
    )?;

    for _ in 0..30 {
        world.step(1.0 / 60.0, 4);
    }

    let kinds = [
        distance, revolute, prismatic, weld, wheel, motor, filter, mover, pogo, lock,
    ]
    .map(|joint| world.joint(joint).expect("live joint").joint_type());
    assert!(
        world
            .body(filtered)
            .expect("filtered payload")
            .contact_data()
            .is_empty()
    );
    let mut filter = world.filter_joint_mut(filter)?;
    filter.set_collide_connected(true);
    filter.wake_bodies();
    world.step(1.0 / 60.0, 4);
    let contacts = world
        .body(filtered)
        .expect("filtered payload")
        .contact_data()
        .len();
    assert!(contacts > 0);
    println!("Filter joint allowed {contacts} contacts after enabling collision");
    println!("Simulated {kinds:?}");
    println!(
        "Hinge {:.2} rad, slider {:.2} m, pogo spring {:.2} m",
        world.revolute_joint(revolute)?.current_angle(),
        world.prismatic_joint(prismatic)?.current_translation(),
        world.pogo_joint(pogo)?.current_length(),
    );
    Ok(())
}
