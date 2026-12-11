joint_definition! {
    /// Allow body B to slide along frame A's x axis and constrain relative rotation.
    PrismaticJointDef(b2PrismaticJointDef, b2DefaultPrismaticJointDef);
    create_prismatic_joint => b2CreatePrismaticJoint;
    axis;
    {
        enable_spring: bool => enableSpring,
        spring_hertz: hertz => hertz,
        spring_damping_ratio: damping => dampingRatio,
        /// Translation the spring drives toward, in metres.
        target_translation: f32 => targetTranslation,
        enable_limit: bool => enableLimit,
        lower_translation: f32 => lowerTranslation,
        upper_translation: f32 => upperTranslation,
        enable_motor: bool => enableMotor,
        max_motor_force: non_negative_f32 => maxMotorForce,
        target_motor_speed: f32 => motorSpeed,
    }
    validate(def) {
        def.lower_translation <= def.upper_translation => "expected ordered translation limits"
    }
}

impl PrismaticJointDef {
    #[must_use]
    pub const fn limits(mut self, lower: f32, upper: f32) -> Self {
        self.lower_translation = lower;
        self.upper_translation = upper;
        self
    }
}

typed_joint! {
    Prismatic, PrismaticJointRef, PrismaticJointMut, as_prismatic;
    prismatic_joint, prismatic_joint_mut;
    get {
        is_spring_enabled() -> bool = b2PrismaticJoint_IsSpringEnabled;
        spring_hertz() -> f32 = b2PrismaticJoint_GetSpringHertz;
        spring_damping_ratio() -> f32 = b2PrismaticJoint_GetSpringDampingRatio;
        target_translation() -> f32 = b2PrismaticJoint_GetTargetTranslation;
        is_limit_enabled() -> bool = b2PrismaticJoint_IsLimitEnabled;
        lower_limit() -> f32 = b2PrismaticJoint_GetLowerLimit;
        upper_limit() -> f32 = b2PrismaticJoint_GetUpperLimit;
        is_motor_enabled() -> bool = b2PrismaticJoint_IsMotorEnabled;
        target_motor_speed() -> f32 = b2PrismaticJoint_GetTargetMotorSpeed;
        max_motor_force() -> f32 = b2PrismaticJoint_GetMaxMotorForce;
        current_translation() -> f32 = b2PrismaticJoint_GetCurrentTranslation;
        current_speed() -> f32 = b2PrismaticJoint_GetCurrentSpeed;
        current_motor_force() -> f32 = b2PrismaticJoint_GetCurrentMotorForce;
    }
    set {
        enable_spring(flag: bool) = b2PrismaticJoint_EnableSpring;
        set_spring_hertz(hertz: hertz) = b2PrismaticJoint_SetSpringHertz;
        set_spring_damping_ratio(ratio: damping) = b2PrismaticJoint_SetSpringDampingRatio;
        set_target_translation(translation: f32) = b2PrismaticJoint_SetTargetTranslation;
        enable_limit(flag: bool) = b2PrismaticJoint_EnableLimit;
        enable_motor(flag: bool) = b2PrismaticJoint_EnableMotor;
        set_target_motor_speed(speed: f32) = b2PrismaticJoint_SetTargetMotorSpeed;
        set_max_motor_force(force: non_negative_f32) = b2PrismaticJoint_SetMaxMotorForce;
    }
}

ordered_joint_limits!(
    PrismaticJointRef,
    PrismaticJointMut,
    b2PrismaticJoint_SetLimits
);
