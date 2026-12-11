use core::f32::consts::PI;

use boxdd_sys::ffi;

joint_definition! {
    /// Keep both anchors together while allowing relative rotation around the pivot.
    RevoluteJointDef(b2RevoluteJointDef, b2DefaultRevoluteJointDef);
    create_revolute_joint => b2CreateRevoluteJoint;
    axis;
    {
        /// Angle the spring drives toward, in radians.
        target_angle: f32 => targetAngle,
        enable_spring: bool => enableSpring,
        spring_hertz: hertz => hertz,
        spring_damping_ratio: damping => dampingRatio,
        max_spring_torque: non_negative_f32 => maxSpringTorque,
        enable_limit: bool => enableLimit,
        lower_angle: f32 => lowerAngle,
        upper_angle: f32 => upperAngle,
        enable_motor: bool => enableMotor,
        max_motor_torque: non_negative_f32 => maxMotorTorque,
        target_motor_speed: f32 => motorSpeed,
    }
    validate(def) {
        def.lower_angle <= def.upper_angle => "expected ordered angle limits"
    }
}

impl RevoluteJointDef {
    /// Set the lower and upper angles in radians.
    #[must_use]
    pub const fn limits(mut self, lower: f32, upper: f32) -> Self {
        self.lower_angle = lower;
        self.upper_angle = upper;
        self
    }
}

typed_joint! {
    Revolute, RevoluteJointRef, RevoluteJointMut, as_revolute;
    revolute_joint, revolute_joint_mut;
    get {
        is_spring_enabled() -> bool = b2RevoluteJoint_IsSpringEnabled;
        spring_hertz() -> f32 = b2RevoluteJoint_GetSpringHertz;
        spring_damping_ratio() -> f32 = b2RevoluteJoint_GetSpringDampingRatio;
        max_spring_torque() -> f32 = b2RevoluteJoint_GetMaxSpringTorque;
        target_angle() -> f32 = b2RevoluteJoint_GetTargetAngle;
        is_limit_enabled() -> bool = b2RevoluteJoint_IsLimitEnabled;
        lower_limit() -> f32 = b2RevoluteJoint_GetLowerLimit;
        upper_limit() -> f32 = b2RevoluteJoint_GetUpperLimit;
        is_motor_enabled() -> bool = b2RevoluteJoint_IsMotorEnabled;
        target_motor_speed() -> f32 = b2RevoluteJoint_GetTargetMotorSpeed;
        max_motor_torque() -> f32 = b2RevoluteJoint_GetMaxMotorTorque;
        current_angle() -> f32 = b2RevoluteJoint_GetCurrentAngle;
        current_speed() -> f32 = b2RevoluteJoint_GetCurrentSpeed;
        current_motor_torque() -> f32 = b2RevoluteJoint_GetCurrentMotorTorque;
    }
    set {
        enable_spring(flag: bool) = b2RevoluteJoint_EnableSpring;
        set_spring_hertz(hertz: hertz) = b2RevoluteJoint_SetSpringHertz;
        set_spring_damping_ratio(ratio: damping) = b2RevoluteJoint_SetSpringDampingRatio;
        set_max_spring_torque(torque: non_negative_f32) = b2RevoluteJoint_SetMaxSpringTorque;
        enable_limit(flag: bool) = b2RevoluteJoint_EnableLimit;
        enable_motor(flag: bool) = b2RevoluteJoint_EnableMotor;
        set_target_motor_speed(speed: f32) = b2RevoluteJoint_SetTargetMotorSpeed;
        set_max_motor_torque(torque: non_negative_f32) = b2RevoluteJoint_SetMaxMotorTorque;
    }
}

impl RevoluteJointMut<'_> {
    /// Set a finite spring target angle in radians, clamped to `[-π, π]`.
    pub fn set_target_angle(&mut self, angle: f32) {
        if angle.is_finite() {
            unsafe { ffi::b2RevoluteJoint_SetTargetAngle(self.0.raw_mut(), angle.clamp(-PI, PI)) };
        }
    }
}

ordered_joint_limits!(
    RevoluteJointRef,
    RevoluteJointMut,
    b2RevoluteJoint_SetLimits
);
