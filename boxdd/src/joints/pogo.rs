use crate::{BodyId, Position, Result, Vec2, World};

use super::JointBase;

joint_definition! {
    /// Model the ground spring of a dynamic character mover along frame B's y axis.
    PogoJointDef(b2PogoJointDef, b2DefaultPogoJointDef);
    create_pogo_joint => b2CreatePogoJoint;
    {
        /// World-space normal at the ground contact.
        normal: Vec2 => normal,
        spring_hertz: f32 => hertz,
        spring_damping_ratio: f32 => dampingRatio,
        rest_length: f32 => restLength,
        max_tension_force: f32 => maxTensionForce,
        max_compression_force: f32 => maxCompressionForce,
        /// Warm-start impulse carried over from the previous pogo joint.
        impulse: f32 => impulse,
        /// Warm-start spring velocity carried over from the previous pogo joint.
        velocity: f32 => velocity,
    }
    validate(def) {
        [def.rest_length, def.spring_hertz, def.spring_damping_ratio,
         def.max_tension_force, def.max_compression_force].into_iter().all(|value| value >= 0.0)
            => "pogo rest length, spring tuning, and force magnitudes must be nonnegative"
    }
}

impl PogoJointDef {
    /// Place the ground and mover anchors at separate world points with a world-up spring axis.
    pub fn from_world_anchors(
        world: &World,
        body_a: BodyId,
        body_b: BodyId,
        anchor_a: impl Into<Position>,
        anchor_b: impl Into<Position>,
    ) -> Result<Self> {
        JointBase::from_world_anchors(world, body_a, body_b, anchor_a, anchor_b).map(Self::new)
    }
}

typed_joint! {
    Pogo, PogoJointRef, PogoJointMut, as_pogo;
    pogo_joint, pogo_joint_mut;
    get {
        rest_length() -> f32 = b2PogoJoint_GetRestLength;
        spring_hertz() -> f32 = b2PogoJoint_GetSpringHertz;
        spring_damping_ratio() -> f32 = b2PogoJoint_GetSpringDampingRatio;
        current_length() -> f32 = b2PogoJoint_GetCurrentLength;
        current_speed() -> f32 = b2PogoJoint_GetCurrentSpeed;
        impulse() -> f32 = b2PogoJoint_GetImpulse;
    }
    set {
        set_rest_length(length: f32) = b2PogoJoint_SetRestLength;
        set_spring_hertz(hertz: f32) = b2PogoJoint_SetSpringHertz;
        set_spring_damping_ratio(ratio: f32) = b2PogoJoint_SetSpringDampingRatio;
    }
}
