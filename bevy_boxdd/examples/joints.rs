use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{boxdd::JointType, prelude::*};
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn main() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let pin = app
        .world_mut()
        .spawn((RigidBody::Static, Transform::from_xyz(0.0, 4.0, 0.0)))
        .id();
    let arm = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::rectangle(2.0, 0.3),
            Transform::from_xyz(1.0, 4.0, 0.0),
        ))
        .id();
    let pivot = app
        .world_mut()
        .spawn(RevoluteJoint {
            enable_motor: true,
            max_motor_torque: 20.0,
            target_motor_speed: 0.5,
            enable_limit: true,
            lower_angle: -0.75,
            upper_angle: 0.75,
            ..RevoluteJoint::new(pin, arm).with_local_anchors(Vec2::ZERO, Vec2::NEG_X)
        })
        .id();
    app.world_mut().run_schedule(FixedUpdate);
    let id = app
        .world()
        .resource::<BoxddPhysicsWorld>()
        .entity_joint(pivot, JointType::Revolute)
        .unwrap();
    app.world_mut()
        .get_mut::<RevoluteJoint>(pivot)
        .unwrap()
        .target_motor_speed = -1.0;
    app.world_mut().run_schedule(FixedUpdate);
    let physics = app.world().resource::<BoxddPhysicsWorld>();
    assert_eq!(physics.entity_joint(pivot, JointType::Revolute), Some(id));
    let world = physics.world();
    println!(
        "Pivot motor target: {} rad/s",
        world.revolute_joint(id).unwrap().target_motor_speed()
    );
}
