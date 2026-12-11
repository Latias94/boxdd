use boxdd_sys::ffi;

use crate::Vec2;
use crate::math::is_non_negative;

fn valid_force(force: Vec2) -> bool {
    is_non_negative(force.x) && is_non_negative(force.y)
}

joint_definition! {
    /// Drive a dynamic character mover separately along the two axes.
    MoverJointDef(b2MoverJointDef, b2DefaultMoverJointDef);
    create_mover_joint => b2CreateMoverJoint;
    axis;
    track(joints_without_draw_extras);
    {
        /// Target linear velocity.
        linear_velocity: Vec2 => linearVelocity,
        /// Maximum force along each axis in newtons.
        max_velocity_force: Vec2 => maxVelocityForce,
    }
    validate(def) {
        valid_force(def.max_velocity_force)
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
    }
}

impl MoverJointMut<'_> {
    /// Set finite, non-negative force limits along the two axes.
    pub fn set_max_velocity_force(&mut self, force: impl Into<Vec2>) {
        let force = force.into();
        if valid_force(force) {
            unsafe { ffi::b2MoverJoint_SetMaxVelocityForce(self.0.raw_mut(), force.into()) };
        }
    }
}
