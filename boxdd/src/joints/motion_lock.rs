use boxdd_sys::ffi;

joint_definition! {
    /// Restrict translation along either axis of body A's joint frame.
    MotionLockJointDef(b2MotionLockJointDef, b2DefaultMotionLockJointDef);
    create_motion_lock_joint => b2CreateMotionLockJoint;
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
    /// Test a translation lock in frame A. Axis `0` is x and axis `1` is y.
    /// Other axis indices return `false`.
    #[must_use]
    pub fn is_linear_lock_enabled(&self, axis: i32) -> bool {
        (0..=1).contains(&axis)
            && unsafe { ffi::b2MotionLockJoint_IsLinearLockEnabled(self.0.raw(), axis) }
    }

    #[must_use]
    pub fn lock_linear_x(&self) -> bool {
        self.is_linear_lock_enabled(0)
    }

    #[must_use]
    pub fn lock_linear_y(&self) -> bool {
        self.is_linear_lock_enabled(1)
    }
}

impl MotionLockJointMut<'_> {
    forward_joint_getters! {
        lock_linear_x() -> bool;
        lock_linear_y() -> bool;
    }

    #[must_use]
    pub fn is_linear_lock_enabled(&self, axis: i32) -> bool {
        self.as_ref().is_linear_lock_enabled(axis)
    }

    /// Enable or disable a translation lock in frame A. Axis `0` is x and axis `1` is y.
    /// Other axis indices are ignored.
    pub fn enable_linear_lock(&mut self, axis: i32, flag: bool) {
        if (0..=1).contains(&axis) {
            unsafe { ffi::b2MotionLockJoint_EnableLinearLock(self.0.raw_mut(), axis, flag) };
        }
    }
}
