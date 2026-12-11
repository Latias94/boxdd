joint_definition! {
    /// Allow a wheel to rotate freely and slide along frame A's x axis.
    WheelJointDef(b2WheelJointDef, b2DefaultWheelJointDef);
    create_wheel_joint => b2CreateWheelJoint;
    axis;
    {
        enable_spring: bool => enableSpring,
        spring_hertz: hertz => hertz,
        spring_damping_ratio: damping => dampingRatio,
        enable_limit: bool => enableLimit,
        lower_translation: f32 => lowerTranslation,
        upper_translation: f32 => upperTranslation,
        enable_motor: bool => enableMotor,
        max_motor_torque: non_negative_f32 => maxMotorTorque,
        target_motor_speed: f32 => motorSpeed,
    }
    validate(def) {
        def.lower_translation <= def.upper_translation => "expected ordered translation limits"
    }
}

impl WheelJointDef {
    #[must_use]
    pub const fn limits(mut self, lower: f32, upper: f32) -> Self {
        self.lower_translation = lower;
        self.upper_translation = upper;
        self
    }
}

typed_joint! {
    Wheel, WheelJointRef, WheelJointMut, as_wheel;
    wheel_joint, wheel_joint_mut;
    get {
        is_spring_enabled() -> bool = b2WheelJoint_IsSpringEnabled;
        spring_hertz() -> f32 = b2WheelJoint_GetSpringHertz;
        spring_damping_ratio() -> f32 = b2WheelJoint_GetSpringDampingRatio;
        is_limit_enabled() -> bool = b2WheelJoint_IsLimitEnabled;
        lower_limit() -> f32 = b2WheelJoint_GetLowerLimit;
        upper_limit() -> f32 = b2WheelJoint_GetUpperLimit;
        is_motor_enabled() -> bool = b2WheelJoint_IsMotorEnabled;
        target_motor_speed() -> f32 = b2WheelJoint_GetTargetMotorSpeed;
        max_motor_torque() -> f32 = b2WheelJoint_GetMaxMotorTorque;
        current_motor_torque() -> f32 = b2WheelJoint_GetCurrentMotorTorque;
    }
    set {
        enable_spring(flag: bool) = b2WheelJoint_EnableSpring;
        set_spring_hertz(hertz: hertz) = b2WheelJoint_SetSpringHertz;
        set_spring_damping_ratio(ratio: damping) = b2WheelJoint_SetSpringDampingRatio;
        enable_limit(flag: bool) = b2WheelJoint_EnableLimit;
        enable_motor(flag: bool) = b2WheelJoint_EnableMotor;
        set_target_motor_speed(speed: f32) = b2WheelJoint_SetTargetMotorSpeed;
        set_max_motor_torque(torque: non_negative_f32) = b2WheelJoint_SetMaxMotorTorque;
    }
}

ordered_joint_limits!(WheelJointRef, WheelJointMut, b2WheelJoint_SetLimits);
