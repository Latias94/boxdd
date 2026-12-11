use boxdd_sys::ffi;

use crate::math::is_non_negative;

joint_definition! {
    /// Hold two bodies together with independently tunable linear and angular stiffness.
    WeldJointDef(b2WeldJointDef, b2DefaultWeldJointDef);
    create_weld_joint => b2CreateWeldJoint;
    {
        /// Linear stiffness in hertz. Zero gives maximum stiffness.
        linear_hertz: f32 => linearHertz,
        /// Angular stiffness in hertz. Zero gives maximum stiffness.
        angular_hertz: f32 => angularHertz,
        linear_damping_ratio: f32 => linearDampingRatio,
        angular_damping_ratio: f32 => angularDampingRatio,
    }
    validate(def) {
        is_non_negative(def.linear_hertz)
            && is_non_negative(def.angular_hertz)
            && is_non_negative(def.linear_damping_ratio)
            && is_non_negative(def.angular_damping_ratio)
            => "weld joint stiffness and damping must be non-negative"
    }
}

typed_joint! {
    Weld, WeldJointRef, WeldJointMut, as_weld;
    weld_joint, weld_joint_mut;
    get {
        linear_hertz() -> f32 = b2WeldJoint_GetLinearHertz;
        linear_damping_ratio() -> f32 = b2WeldJoint_GetLinearDampingRatio;
        angular_hertz() -> f32 = b2WeldJoint_GetAngularHertz;
        angular_damping_ratio() -> f32 = b2WeldJoint_GetAngularDampingRatio;
    }
    set {}
}

impl WeldJointMut<'_> {
    pub fn set_linear_hertz(&mut self, hertz: f32) {
        if is_non_negative(hertz) {
            unsafe { ffi::b2WeldJoint_SetLinearHertz(self.0.raw_mut(), hertz) };
        }
    }

    pub fn set_linear_damping_ratio(&mut self, ratio: f32) {
        if is_non_negative(ratio) {
            unsafe { ffi::b2WeldJoint_SetLinearDampingRatio(self.0.raw_mut(), ratio) };
        }
    }

    pub fn set_angular_hertz(&mut self, hertz: f32) {
        if is_non_negative(hertz) {
            unsafe { ffi::b2WeldJoint_SetAngularHertz(self.0.raw_mut(), hertz) };
        }
    }

    pub fn set_angular_damping_ratio(&mut self, ratio: f32) {
        if is_non_negative(ratio) {
            unsafe { ffi::b2WeldJoint_SetAngularDampingRatio(self.0.raw_mut(), ratio) };
        }
    }
}
