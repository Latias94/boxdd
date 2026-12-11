use crate::Vec2;
use crate::math::is_non_negative;

joint_definition! {
    /// Control the relative velocity and transform of two bodies.
    MotorJointDef(b2MotorJointDef, b2DefaultMotorJointDef);
    create_motor_joint => b2CreateMotorJoint;
    {
        linear_velocity: Vec2 => linearVelocity,
        angular_velocity: f32 => angularVelocity,
        max_velocity_force: f32 => maxVelocityForce,
        max_velocity_torque: f32 => maxVelocityTorque,
        linear_hertz: f32 => linearHertz,
        linear_damping_ratio: f32 => linearDampingRatio,
        angular_hertz: f32 => angularHertz,
        angular_damping_ratio: f32 => angularDampingRatio,
        max_spring_force: f32 => maxSpringForce,
        max_spring_torque: f32 => maxSpringTorque,
    }
    validate(def) {
        is_non_negative(def.max_velocity_force)
            && is_non_negative(def.max_velocity_torque)
            && is_non_negative(def.linear_hertz)
            && is_non_negative(def.linear_damping_ratio)
            && is_non_negative(def.angular_hertz)
            && is_non_negative(def.angular_damping_ratio)
            && is_non_negative(def.max_spring_force)
            && is_non_negative(def.max_spring_torque)
            => "motor joint force, torque, stiffness, and damping values must be non-negative"
    }
}

typed_joint! {
    Motor, MotorJointRef, MotorJointMut, as_motor;
    motor_joint, motor_joint_mut;
    get {
        linear_velocity() -> Vec2 = b2MotorJoint_GetLinearVelocity;
        angular_velocity() -> f32 = b2MotorJoint_GetAngularVelocity;
        max_velocity_force() -> f32 = b2MotorJoint_GetMaxVelocityForce;
        max_velocity_torque() -> f32 = b2MotorJoint_GetMaxVelocityTorque;
        linear_hertz() -> f32 = b2MotorJoint_GetLinearHertz;
        linear_damping_ratio() -> f32 = b2MotorJoint_GetLinearDampingRatio;
        angular_hertz() -> f32 = b2MotorJoint_GetAngularHertz;
        angular_damping_ratio() -> f32 = b2MotorJoint_GetAngularDampingRatio;
        max_spring_force() -> f32 = b2MotorJoint_GetMaxSpringForce;
        max_spring_torque() -> f32 = b2MotorJoint_GetMaxSpringTorque;
    }
    set {
        set_linear_velocity(velocity: Vec2) = b2MotorJoint_SetLinearVelocity;
        set_angular_velocity(velocity: f32) = b2MotorJoint_SetAngularVelocity;
        set_max_velocity_force(force: f32) = b2MotorJoint_SetMaxVelocityForce;
        set_max_velocity_torque(torque: f32) = b2MotorJoint_SetMaxVelocityTorque;
        set_linear_hertz(hertz: f32) = b2MotorJoint_SetLinearHertz;
        set_linear_damping_ratio(ratio: f32) = b2MotorJoint_SetLinearDampingRatio;
        set_angular_hertz(hertz: f32) = b2MotorJoint_SetAngularHertz;
        set_angular_damping_ratio(ratio: f32) = b2MotorJoint_SetAngularDampingRatio;
        set_max_spring_force(force: f32) = b2MotorJoint_SetMaxSpringForce;
        set_max_spring_torque(torque: f32) = b2MotorJoint_SetMaxSpringTorque;
    }
}
