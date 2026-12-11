use super::base::is_non_negative;
use crate::Vec2;

joint_definition! {
    /// Drive a dynamic character mover separately along the two axes.
    MoverJointDef(b2MoverJointDef, b2DefaultMoverJointDef);
    create_mover_joint => b2CreateMoverJoint;
    {
        /// Target linear velocity.
        linear_velocity: Vec2 => linearVelocity,
        /// Maximum force along each axis in newtons.
        max_velocity_force: Vec2 => maxVelocityForce,
    }
    validate(def) {
        is_non_negative(def.max_velocity_force.x) && is_non_negative(def.max_velocity_force.y)
            => "mover joint max_velocity_force components must be non-negative"
    }
}

typed_joint! {
    Mover, MoverJointRef, MoverJointMut, as_mover;
    mover_joint, mover_joint_mut;
    get {
        linear_velocity() -> Vec2 = b2MoverJoint_GetLinearVelocity;
        max_velocity_force() -> Vec2 = b2MoverJoint_GetMaxVelocityForce;
    }
    set {
        set_linear_velocity(velocity: Vec2) = b2MoverJoint_SetLinearVelocity;
        set_max_velocity_force(force: Vec2) = b2MoverJoint_SetMaxVelocityForce;
    }
}
