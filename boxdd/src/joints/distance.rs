use boxdd_sys::ffi;

use crate::core::global::{huge_length, linear_slop};
use crate::{BodyId, Error, Position, Result, World};

use super::JointBase;

joint_definition! {
    /// Connect two anchors with a fixed distance or a linear spring.
    DistanceJointDef(b2DistanceJointDef, b2DefaultDistanceJointDef);
    create_distance_joint => b2CreateDistanceJoint;
    anchor;
    {
        /// Rest length in metres. Box2D clamps it to a stable minimum.
        rest_length: positive_f32 => length,
        /// Enable the spring. The motor and limits also require the spring to be enabled.
        enable_spring: bool => enableSpring,
        /// Lower spring force in newtons. Negative values allow tension.
        lower_spring_force: f32 => lowerSpringForce,
        /// Upper spring force in newtons. Positive values allow compression.
        upper_spring_force: f32 => upperSpringForce,
        spring_hertz: hertz => hertz,
        spring_damping_ratio: damping => dampingRatio,
        enable_limit: bool => enableLimit,
        min_length: f32 => minLength,
        max_length: f32 => maxLength,
        enable_motor: bool => enableMotor,
        max_motor_force: non_negative_f32 => maxMotorForce,
        target_motor_speed: f32 => motorSpeed,
    }
    validate(def) {
        def.lower_spring_force <= def.upper_spring_force => "expected an ordered spring force range"
    }
    prepare(def, operation) {
        (def.min_length, def.max_length) = ordered_limits(def.min_length, def.max_length)
            .ok_or_else(|| Error::invalid_argument(operation, "length limits must be finite"))?;
    }
}

impl DistanceJointDef {
    /// Place the two anchors in world space and use their initial distance as the rest length.
    /// Coincident anchors use Box2D's minimum rest length at creation.
    pub fn from_world_anchors(
        world: &World,
        body_a: BodyId,
        body_b: BodyId,
        anchor_a: impl Into<Position>,
        anchor_b: impl Into<Position>,
    ) -> Result<Self> {
        let anchor_a = anchor_a.into();
        let anchor_b = anchor_b.into();
        let base = JointBase::from_world_anchors(world, body_a, body_b, anchor_a, anchor_b)?;
        let delta = anchor_b - anchor_a;
        let length = delta.x.hypot(delta.y);
        if !length.is_finite() {
            return Err(Error::invalid_argument(
                "DistanceJointDef::from_world_anchors",
                "rest length must fit in a finite f32",
            ));
        }
        Ok(Self::new(base).rest_length(length.max(f32::MIN_POSITIVE)))
    }

    #[must_use]
    pub const fn spring_force_range(mut self, lower: f32, upper: f32) -> Self {
        self.lower_spring_force = lower;
        self.upper_spring_force = upper;
        self
    }

    /// Set length limits in metres. At creation, finite bounds are clamped to Box2D's supported
    /// range and ordered from shorter to longer.
    #[must_use]
    pub const fn limits(mut self, lower: f32, upper: f32) -> Self {
        self.min_length = lower;
        self.max_length = upper;
        self
    }
}

fn ordered_limits(first: f32, second: f32) -> Option<(f32, f32)> {
    if !first.is_finite() || !second.is_finite() {
        return None;
    }
    let min = linear_slop();
    let max = huge_length();
    Some((
        first.min(second).clamp(min, max),
        first.max(second).clamp(min, max),
    ))
}

typed_joint! {
    Distance, DistanceJointRef, DistanceJointMut, as_distance;
    distance_joint, distance_joint_mut;
    get {
        rest_length() -> f32 = b2DistanceJoint_GetRestLength;
        is_spring_enabled() -> bool = b2DistanceJoint_IsSpringEnabled;
        spring_hertz() -> f32 = b2DistanceJoint_GetSpringHertz;
        spring_damping_ratio() -> f32 = b2DistanceJoint_GetSpringDampingRatio;
        spring_force() -> f32 = b2DistanceJoint_GetSpringForce;
        is_limit_enabled() -> bool = b2DistanceJoint_IsLimitEnabled;
        lower_limit() -> f32 = b2DistanceJoint_GetLowerLimit;
        upper_limit() -> f32 = b2DistanceJoint_GetUpperLimit;
        is_motor_enabled() -> bool = b2DistanceJoint_IsMotorEnabled;
        target_motor_speed() -> f32 = b2DistanceJoint_GetTargetMotorSpeed;
        max_motor_force() -> f32 = b2DistanceJoint_GetMaxMotorForce;
        current_motor_force() -> f32 = b2DistanceJoint_GetCurrentMotorForce;
        current_length() -> f32 = b2DistanceJoint_GetCurrentLength;
    }
    set {
        set_rest_length(length: positive_f32) = b2DistanceJoint_SetRestLength;
        enable_spring(flag: bool) = b2DistanceJoint_EnableSpring;
        set_spring_hertz(hertz: hertz) = b2DistanceJoint_SetSpringHertz;
        set_spring_damping_ratio(ratio: damping) = b2DistanceJoint_SetSpringDampingRatio;
        enable_limit(flag: bool) = b2DistanceJoint_EnableLimit;
        enable_motor(flag: bool) = b2DistanceJoint_EnableMotor;
        set_target_motor_speed(speed: f32) = b2DistanceJoint_SetTargetMotorSpeed;
        set_max_motor_force(force: non_negative_f32) = b2DistanceJoint_SetMaxMotorForce;
    }
}

impl DistanceJointRef<'_> {
    /// Return the lower and upper spring force in newtons.
    #[must_use]
    pub fn spring_force_range(&self) -> (f32, f32) {
        let mut lower = 0.0;
        let mut upper = 0.0;
        unsafe { ffi::b2DistanceJoint_GetSpringForceRange(self.0.raw(), &mut lower, &mut upper) };
        (lower, upper)
    }

    #[must_use]
    pub fn limits(&self) -> (f32, f32) {
        (self.lower_limit(), self.upper_limit())
    }
}

impl DistanceJointMut<'_> {
    forward_joint_getters! {
        spring_force_range() -> (f32, f32);
        limits() -> (f32, f32);
    }

    /// Set the spring force range in newtons. Both values must be finite and in order.
    pub fn set_spring_force_range(&mut self, lower: f32, upper: f32) {
        if lower <= upper && lower.is_finite() && upper.is_finite() {
            unsafe { ffi::b2DistanceJoint_SetSpringForceRange(self.0.raw_mut(), lower, upper) };
        }
    }

    /// Set the length limits in metres. Box2D clamps and orders the values.
    pub fn set_limits(&mut self, lower: f32, upper: f32) {
        if let Some((lower, upper)) = ordered_limits(lower, upper) {
            unsafe { ffi::b2DistanceJoint_SetLimits(self.0.raw_mut(), lower, upper) };
        }
    }
}
