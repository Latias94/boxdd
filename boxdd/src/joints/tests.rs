use std::sync::Arc;

use boxdd_sys::ffi;

use crate::{
    BodyDef, BodyId, ConstraintTuning, Error, JointId, Polygon, Position, Rot, ShapeDef, Transform,
    Vec2, World, WorldDef,
};

use super::*;

mod families;

fn box_body(
    world: &mut World,
    body_type: ffi::b2BodyType,
    position: impl Into<Position>,
    rotation: Rot,
) -> BodyId {
    let body = world.create_body(
        BodyDef::default()
            .body_type(body_type.into())
            .position(position)
            .rotation(rotation),
    );
    world
        .create_polygon_shape(body, ShapeDef::default(), Polygon::square(0.5))
        .unwrap();
    body
}

fn body_pair(world: &mut World) -> (BodyId, BodyId) {
    (
        box_body(
            world,
            ffi::b2BodyType_b2_staticBody,
            Position::ZERO,
            Rot::IDENTITY,
        ),
        box_body(
            world,
            ffi::b2BodyType_b2_dynamicBody,
            (0.0f32, 2.0),
            Rot::IDENTITY,
        ),
    )
}

fn zero_gravity() -> World {
    World::new(WorldDef::default().gravity(Vec2::ZERO))
}

fn drive(world: &mut World) {
    for _ in 0..12 {
        world.step(1.0 / 60.0, 4);
    }
}

fn check_frame(body: BodyId, local: Transform, anchor: Position, axis: Vec2) {
    let world_point =
        Position::from(unsafe { ffi::b2Body_GetWorldPoint(body.into_raw(), local.p.into()) });
    assert!(world_point.distance(anchor) < 0.0001, "{world_point:?}");
    let local_axis = local.q.rotate_vec(Vec2::X);
    let world_axis =
        Vec2::from(unsafe { ffi::b2Body_GetWorldVector(body.into_raw(), local_axis.into()) });
    assert!(world_axis.distance(axis) < 0.0001, "{world_axis:?}");
}

fn check_frames(world: &World, id: JointId, base: JointBase) {
    let joint = world.joint(id).unwrap();
    assert_eq!((joint.body_a(), joint.body_b()), (base.body_a, base.body_b));
    assert_eq!(joint.local_frame_a(), base.local_frame_a);
    assert_eq!(joint.local_frame_b(), base.local_frame_b);
}

fn check_diagnostics(world: &World, id: JointId) {
    let joint = world.joint(id).unwrap();
    assert!(joint.constraint_force().is_finite());
    assert!(joint.constraint_torque().is_finite());
    assert!(joint.linear_separation().is_finite());
    assert!(joint.angular_separation().is_finite());
}

fn check_destroyed(world: &mut World, id: JointId) {
    assert!(!world.is_joint_valid(id));
    assert!(world.joint(id).is_none());
    assert!(world.joint_mut(id).is_none());
    assert!(!world.destroy_joint(id));
}

#[test]
fn world_anchors_preserve_points_and_align_rotated_body_frames() {
    let mut world = zero_gravity();
    let body_a = box_body(
        &mut world,
        ffi::b2BodyType_b2_staticBody,
        Position::new(1.0, 2.0),
        Rot::from_radians(0.7),
    );
    let body_b = box_body(
        &mut world,
        ffi::b2BodyType_b2_dynamicBody,
        Position::new(4.0, 6.0),
        Rot::from_radians(-0.3),
    );

    let base = JointBase::from_world_anchors(&world, body_a, body_b, [2.0f32, 3.0], (3.0f32, 5.0))
        .unwrap();
    check_frame(body_a, base.local_frame_a, [2.0f32, 3.0].into(), Vec2::X);
    check_frame(body_b, base.local_frame_b, [3.0f32, 5.0].into(), Vec2::X);

    let anchor = Position::new(2.5, 4.0);
    let axis_base =
        JointBase::from_world_anchor_and_axis(&world, body_a, body_b, anchor, (3.0, 4.0)).unwrap();
    check_frame(body_a, axis_base.local_frame_a, anchor, [0.6, 0.8].into());
    check_frame(body_b, axis_base.local_frame_b, anchor, [0.6, 0.8].into());

    let def = RevoluteJointDef::from_world_anchor(&world, body_a, body_b, anchor).unwrap();
    check_frame(body_a, def.base.local_frame_a, anchor, Vec2::X);
    check_frame(body_b, def.base.local_frame_b, anchor, Vec2::X);
    let id = world.create_revolute_joint(def).unwrap();
    assert!(world.revolute_joint(id).unwrap().current_angle().abs() < 0.0001);
    assert!(world.destroy_joint(id));
}

#[cfg(feature = "double-precision")]
#[test]
fn anchors_preserve_double_precision_before_narrowing_local_offsets() {
    let mut world = zero_gravity();
    let body_a = box_body(
        &mut world,
        ffi::b2BodyType_b2_staticBody,
        [1.0e12_f64, -1.0e12],
        Rot::IDENTITY,
    );
    let body_b = box_body(
        &mut world,
        ffi::b2BodyType_b2_dynamicBody,
        [1.0e12_f64 + 3.0, -1.0e12],
        Rot::IDENTITY,
    );
    let def = DistanceJointDef::from_world_anchors(
        &world,
        body_a,
        body_b,
        [1.0e12_f64 + 0.25, -1.0e12],
        (1.0e12_f64 + 2.75, -1.0e12),
    )
    .unwrap();
    assert_eq!(def.base.local_frame_a.p, Vec2::new(0.25, 0.0));
    assert_eq!(def.base.local_frame_b.p, Vec2::new(-0.25, 0.0));
    assert_eq!(def.rest_length, 2.5);
    let id = world.create_distance_joint(def).unwrap();
    world.step(1.0 / 60.0, 4);
    assert_eq!(world.distance_joint(id).unwrap().current_length(), 2.5);
    assert!(world.destroy_joint(id));
}

#[test]
fn joint_access_checks_world_and_liveness() {
    let mut world = zero_gravity();
    let mut other = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let (foreign, _) = body_pair(&mut other);

    for (first, second) in [(body_a, foreign), (foreign, body_b)] {
        let def = FilterJointDef::new(JointBase::new(first, second));
        assert_eq!(world.create_filter_joint(def), Err(Error::WrongWorld));
        assert_eq!(
            JointBase::from_world_anchor(&world, first, second, Position::ZERO),
            Err(Error::WrongWorld),
        );
    }
    assert!(matches!(
        world.create_filter_joint(FilterJointDef::new(JointBase::new(body_a, body_a))),
        Err(Error::InvalidArgument { .. }),
    ));
    assert!(matches!(
        JointBase::from_world_anchor_and_axis(&world, body_a, body_b, Position::ZERO, Vec2::ZERO),
        Err(Error::InvalidArgument { .. }),
    ));
    assert!(matches!(
        JointBase::from_world_anchor(&world, body_a, body_b, [f32::INFINITY, 0.0]),
        Err(Error::InvalidArgument { .. }),
    ));

    let def = FilterJointDef::new(JointBase::new(body_a, body_b));
    let id = world.create_filter_joint(def).unwrap();
    assert!(other.joint(id).is_none());
    assert_eq!(other.filter_joint(id).unwrap_err(), Error::WrongWorld);
    assert_eq!(other.filter_joint_mut(id).unwrap_err(), Error::WrongWorld);
    assert!(!other.destroy_joint(id));
    assert!(world.destroy_joint(id));
    assert_eq!(world.filter_joint_mut(id).unwrap_err(), Error::InvalidId);

    unsafe { ffi::b2DestroyBody(body_b.into_raw()) };
    assert_eq!(world.create_filter_joint(def), Err(Error::InvalidId));
    assert_eq!(
        JointBase::from_world_anchor(&world, body_a, body_b, Position::ZERO),
        Err(Error::InvalidId),
    );
}

#[test]
fn joint_frames_tuning_wake_and_user_data_follow_the_joint_lifetime() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let frame_a = Transform::from_pos_angle([0.0, 2.0], 0.25);
    let frame_b = Transform::from_pos_angle(Vec2::ZERO, -0.5);
    let tuning = ConstraintTuning::new(30.0, 1.5);
    let base = JointBase::new(body_a, body_b)
        .local_frame_a(frame_a)
        .local_frame_b(frame_b)
        .constraint_tuning(tuning)
        .force_threshold(100.0)
        .torque_threshold(200.0)
        .draw_scale(2.0)
        .collide_connected(true);
    let id = world.create_filter_joint(FilterJointDef { base }).unwrap();
    check_frames(&world, id, base);
    let joint = world.joint(id).unwrap();
    assert_eq!((joint.id(), joint.joint_type()), (id, JointType::Filter));
    assert!(joint.collide_connected());
    assert_eq!(joint.constraint_tuning(), tuning);
    assert_eq!(
        (joint.force_threshold(), joint.torque_threshold()),
        (100.0, 200.0)
    );

    unsafe { ffi::b2Body_SetAwake(body_b.into_raw(), false) };
    assert!(!unsafe { ffi::b2Body_IsAwake(body_b.into_raw()) });
    let mut joint = world.joint_mut(id).unwrap();
    joint.wake_bodies();
    assert!(unsafe { ffi::b2Body_IsAwake(body_b.into_raw()) });
    joint.set_local_frame_a(frame_b);
    joint.set_local_frame_b(frame_a);
    joint.set_collide_connected(false);
    joint.set_constraint_tuning(ConstraintTuning::new(24.0, 0.75));
    joint.set_force_threshold(300.0);
    joint.set_torque_threshold(400.0);
    assert_eq!(
        (joint.local_frame_a(), joint.local_frame_b()),
        (frame_b, frame_a)
    );
    assert!(!joint.collide_connected());
    assert_eq!(joint.constraint_tuning(), ConstraintTuning::new(24.0, 0.75));
    assert_eq!(
        (joint.force_threshold(), joint.torque_threshold()),
        (300.0, 400.0)
    );

    joint.set_user_data(String::from("joint"));
    assert!(joint.take_user_data::<u32>().is_none());
    joint.user_data_mut::<String>().unwrap().push_str(" data");
    assert_eq!(joint.as_ref().user_data::<String>().unwrap(), "joint data");
    assert_eq!(joint.take_user_data::<String>().unwrap(), "joint data");
    joint.set_user_data(42);
    joint.clear_user_data();
    assert!(joint.user_data::<i32>().is_none());

    let owner = Arc::new(());
    joint.set_user_data(Arc::clone(&owner));
    assert_eq!(Arc::strong_count(&owner), 2);
    assert!(world.destroy_joint(id));
    assert_eq!(Arc::strong_count(&owner), 1);
    check_destroyed(&mut world, id);

    let replacement = world.create_filter_joint(FilterJointDef { base }).unwrap();
    assert_ne!(replacement, id);
    let mut typed = world.joint_mut(replacement).unwrap().as_filter().unwrap();
    assert!(typed.user_data::<Arc<()>>().is_none());
    typed.set_user_data(Arc::clone(&owner));
    typed.destroy();
    assert_eq!(Arc::strong_count(&owner), 1);
    check_destroyed(&mut world, replacement);
}

#[test]
fn all_typed_conversions_check_the_joint_kind() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let base = JointBase::new(body_a, body_b);
    let distance = world
        .create_distance_joint(DistanceJointDef::new(base))
        .unwrap();
    let filter = world
        .create_filter_joint(FilterJointDef::new(base))
        .unwrap();
    let motor = world.create_motor_joint(MotorJointDef::new(base)).unwrap();
    let mover = world.create_mover_joint(MoverJointDef::new(base)).unwrap();
    let pogo = world.create_pogo_joint(PogoJointDef::new(base)).unwrap();
    let prismatic = world
        .create_prismatic_joint(PrismaticJointDef::new(base))
        .unwrap();
    let revolute = world
        .create_revolute_joint(RevoluteJointDef::new(base))
        .unwrap();
    let weld = world.create_weld_joint(WeldJointDef::new(base)).unwrap();
    let wheel = world.create_wheel_joint(WheelJointDef::new(base)).unwrap();
    let motion_lock = world
        .create_motion_lock_joint(MotionLockJointDef::new(base))
        .unwrap();

    macro_rules! check_family {
        ($id:ident, $other:ident, $kind:ident, $convert:ident, $read:ident, $write:ident) => {{
            let joint = world.joint($id).unwrap();
            let typed = joint.$convert().unwrap();
            let copied = typed;
            assert_eq!((copied.id(), typed.id(), joint.id()), ($id, $id, $id));
            assert_eq!(world.joint_mut($id).unwrap().$convert().unwrap().id(), $id);

            let wrong = world.joint($other).unwrap();
            let error = Error::WrongJointType {
                expected: JointType::$kind,
                actual: wrong.joint_type(),
            };
            assert_eq!(wrong.$convert().unwrap_err(), error);
            assert_eq!(
                world.joint_mut($other).unwrap().$convert().unwrap_err(),
                error
            );
            assert_eq!(world.$read($other).unwrap_err(), error);
            assert_eq!(world.$write($other).unwrap_err(), error);
        }};
    }

    check_family!(
        distance,
        filter,
        Distance,
        as_distance,
        distance_joint,
        distance_joint_mut
    );
    check_family!(
        filter,
        motor,
        Filter,
        as_filter,
        filter_joint,
        filter_joint_mut
    );
    check_family!(motor, mover, Motor, as_motor, motor_joint, motor_joint_mut);
    check_family!(mover, pogo, Mover, as_mover, mover_joint, mover_joint_mut);
    check_family!(pogo, prismatic, Pogo, as_pogo, pogo_joint, pogo_joint_mut);
    check_family!(
        prismatic,
        revolute,
        Prismatic,
        as_prismatic,
        prismatic_joint,
        prismatic_joint_mut
    );
    check_family!(
        revolute,
        weld,
        Revolute,
        as_revolute,
        revolute_joint,
        revolute_joint_mut
    );
    check_family!(weld, wheel, Weld, as_weld, weld_joint, weld_joint_mut);
    check_family!(
        wheel,
        motion_lock,
        Wheel,
        as_wheel,
        wheel_joint,
        wheel_joint_mut
    );
    check_family!(
        motion_lock,
        distance,
        MotionLock,
        as_motion_lock,
        motion_lock_joint,
        motion_lock_joint_mut
    );
}

#[test]
fn constructors_use_box2d_defaults_and_require_bodies() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let base = JointBase::new(body_b, body_a).bodies(body_a, body_b);
    let def = DistanceJointDef::new(base);
    let raw = unsafe { ffi::b2DefaultDistanceJointDef() };
    assert_eq!(def.base.local_frame_a, Transform::IDENTITY);
    assert_eq!(def.base.local_frame_b, Transform::IDENTITY);
    assert_eq!(def.base.constraint_hertz, raw.base.constraintHertz);
    assert_eq!(
        def.base.constraint_damping_ratio,
        raw.base.constraintDampingRatio
    );
    assert_eq!(def.base.draw_scale, raw.base.drawScale);
    assert_eq!(def.base.force_threshold, raw.base.forceThreshold);
    assert_eq!(def.base.torque_threshold, raw.base.torqueThreshold);
    assert_eq!(def.base.collide_connected, raw.base.collideConnected);
    assert_eq!(def.rest_length, raw.length);
    assert_eq!(def.max_length, raw.maxLength);
    assert_eq!(def.lower_spring_force, raw.lowerSpringForce);
    assert_eq!(def.upper_spring_force, raw.upperSpringForce);
    let id = world.create_distance_joint(def).unwrap();
    check_frames(&world, id, base);
    assert!(world.destroy_joint(id));

    let wheel = WheelJointDef::new(base);
    let raw_wheel = unsafe { ffi::b2DefaultWheelJointDef() };
    assert_eq!(wheel.enable_spring, raw_wheel.enableSpring);
    assert_eq!(wheel.spring_hertz, raw_wheel.hertz);
    assert_eq!(wheel.spring_damping_ratio, raw_wheel.dampingRatio);
    assert_eq!(
        RevoluteJointDef::new(base).max_spring_torque,
        unsafe { ffi::b2DefaultRevoluteJointDef() }.maxSpringTorque,
    );
}

#[test]
fn invalid_parameters_are_rejected_before_native_assertions() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let base = JointBase::new(body_a, body_b);
    assert!(matches!(
        world.create_distance_joint(DistanceJointDef::new(base).rest_length(0.0)),
        Err(Error::InvalidArgument { .. }),
    ));
    assert!(matches!(
        world.create_revolute_joint(RevoluteJointDef::new(base).limits(1.0, -1.0)),
        Err(Error::InvalidArgument { .. }),
    ));
    assert!(matches!(
        world.create_mover_joint(MoverJointDef::new(base).linear_velocity([f32::NAN, 1.0])),
        Err(Error::InvalidArgument { .. }),
    ));
    let invalid = base.local_frame_a(Transform::new(Vec2::ZERO, Rot::from_cos_sin(0.0, 0.0)));
    assert!(matches!(
        world.create_weld_joint(WeldJointDef::new(invalid)),
        Err(Error::InvalidArgument { .. }),
    ));

    let id = world.create_weld_joint(WeldJointDef::new(base)).unwrap();
    let mut joint = world.weld_joint_mut(id).unwrap();
    joint.set_linear_hertz(-1.0);
    joint.set_force_threshold(f32::NAN);
    assert_eq!(joint.linear_hertz(), 0.0);
    assert_eq!(joint.force_threshold(), base.force_threshold);
    joint.destroy();
}

#[test]
fn rejected_spring_and_motor_parameters_leave_live_joints_unchanged() {
    let mut world = zero_gravity();
    let (body_a, body_b) = body_pair(&mut world);
    let base = JointBase::new(body_a, body_b);
    for invalid in [-1.0, f32::MAX, f32::INFINITY, f32::NAN] {
        assert!(
            world
                .create_distance_joint(DistanceJointDef::new(base).spring_hertz(invalid))
                .is_err()
        );
        assert!(
            world
                .create_wheel_joint(WheelJointDef::new(base).spring_damping_ratio(invalid))
                .is_err()
        );
        assert!(
            world
                .create_filter_joint(
                    FilterJointDef::new(base)
                        .constraint_tuning(ConstraintTuning::new(invalid, 1.0))
                )
                .is_err()
        );
    }
    for invalid in [-1.0, f32::INFINITY, f32::NAN] {
        assert!(
            world
                .create_prismatic_joint(PrismaticJointDef::new(base).max_motor_force(invalid))
                .is_err()
        );
        assert!(
            world
                .create_revolute_joint(RevoluteJointDef::new(base).max_motor_torque(invalid))
                .is_err()
        );
    }
    let id = world
        .create_prismatic_joint(
            PrismaticJointDef::new(base)
                .spring_hertz(5.0)
                .spring_damping_ratio(0.75)
                .max_motor_force(10.0),
        )
        .unwrap();
    let mut joint = world.prismatic_joint_mut(id).unwrap();
    joint.set_spring_hertz(f32::MAX);
    joint.set_spring_damping_ratio(f32::MAX);
    joint.set_max_motor_force(-1.0);
    assert_eq!(joint.spring_hertz(), 5.0);
    assert_eq!(joint.spring_damping_ratio(), 0.75);
    assert_eq!(joint.max_motor_force(), 10.0);
    world.step(1.0 / 60.0, 4);
    assert!(world.body(body_b).unwrap().position().is_finite());
}

#[test]
fn destroying_filter_joint_restores_contacts_between_resting_bodies() {
    let mut world = zero_gravity();
    let body_a = box_body(
        &mut world,
        ffi::b2BodyType_b2_staticBody,
        Position::ZERO,
        Rot::IDENTITY,
    );
    let body_b = box_body(
        &mut world,
        ffi::b2BodyType_b2_dynamicBody,
        [0.75, 0.0],
        Rot::IDENTITY,
    );
    let filter = world
        .create_filter_joint(
            FilterJointDef::new(JointBase::new(body_a, body_b)).collide_connected(false),
        )
        .unwrap();
    for _ in 0..60 {
        world.step(1.0 / 60.0, 4);
    }
    let resting = world.body(body_b).unwrap();
    assert!(!resting.is_awake());
    assert!(resting.contact_data().is_empty());
    assert!(world.destroy_joint(filter));
    world.step(1.0 / 60.0, 4);
    assert_eq!(world.body(body_b).unwrap().contact_data().len(), 1);
}
