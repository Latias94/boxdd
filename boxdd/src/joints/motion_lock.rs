use boxdd_sys::ffi;

joint_definition! {
    /// Restrict translation along either axis of body A's joint frame.
    MotionLockJointDef(b2MotionLockJointDef, b2DefaultMotionLockJointDef);
    create_motion_lock_joint => b2CreateMotionLockJoint;
    axis;
    {
        lock_linear_x: bool => lockLinearX,
        lock_linear_y: bool => lockLinearY,
    }
}

typed_joint! {
    MotionLock, MotionLockJointRef, MotionLockJointMut, as_motion_lock;
    motion_lock_joint, motion_lock_joint_mut;
    get {}
    set {}
}

impl MotionLockJointRef<'_> {
    /// Returns whether translation is locked along joint frame A's x axis.
    #[must_use]
    pub fn is_linear_x_locked(&self) -> bool {
        unsafe { ffi::b2MotionLockJoint_IsLinearLockEnabled(self.0.raw(), 0) }
    }

    /// Returns whether translation is locked along joint frame A's y axis.
    #[must_use]
    pub fn is_linear_y_locked(&self) -> bool {
        unsafe { ffi::b2MotionLockJoint_IsLinearLockEnabled(self.0.raw(), 1) }
    }
}

impl MotionLockJointMut<'_> {
    forward_joint_getters! {
        is_linear_x_locked() -> bool;
        is_linear_y_locked() -> bool;
    }

    /// Enable or disable the translation lock along joint frame A's x axis.
    pub fn lock_linear_x(&mut self, flag: bool) {
        unsafe { ffi::b2MotionLockJoint_EnableLinearLock(self.0.raw_mut(), 0, flag) };
    }

    /// Enable or disable the translation lock along joint frame A's y axis.
    pub fn lock_linear_y(&mut self, flag: bool) {
        unsafe { ffi::b2MotionLockJoint_EnableLinearLock(self.0.raw_mut(), 1, flag) };
    }
}
