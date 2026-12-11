use crate::Vec2;

joint_definition! {
    /// Control the relative velocity and transform of two bodies.
    MotorJointDef(b2MotorJointDef, b2DefaultMotorJointDef);
    create_motor_joint => b2CreateMotorJoint;
    axis;
    {
        linear_velocity: Vec2 => linearVelocity,
        angular_velocity: f32 => angularVelocity,
        max_velocity_force: non_negative_f32 => maxVelocityForce,
        max_velocity_torque: non_negative_f32 => maxVelocityTorque,
        linear_hertz: hertz => linearHertz,
        linear_damping_ratio: damping => linearDampingRatio,
        angular_hertz: hertz => angularHertz,
        angular_damping_ratio: damping => angularDampingRatio,
        max_spring_force: non_negative_f32 => maxSpringForce,
        max_spring_torque: non_negative_f32 => maxSpringTorque,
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
        set_max_velocity_force(force: non_negative_f32) = b2MotorJoint_SetMaxVelocityForce;
        set_max_velocity_torque(torque: non_negative_f32) = b2MotorJoint_SetMaxVelocityTorque;
        set_linear_hertz(hertz: hertz) = b2MotorJoint_SetLinearHertz;
        set_linear_damping_ratio(ratio: damping) = b2MotorJoint_SetLinearDampingRatio;
        set_angular_hertz(hertz: hertz) = b2MotorJoint_SetAngularHertz;
        set_angular_damping_ratio(ratio: damping) = b2MotorJoint_SetAngularDampingRatio;
        set_max_spring_force(force: non_negative_f32) = b2MotorJoint_SetMaxSpringForce;
        set_max_spring_torque(torque: non_negative_f32) = b2MotorJoint_SetMaxSpringTorque;
    }
}
