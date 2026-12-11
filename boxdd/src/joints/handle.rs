use core::fmt;

use boxdd_sys::ffi;

use crate::core::callback_guard::assert_not_in_callback;
use crate::core::user_data::UserDataKind;
use crate::math::is_non_negative;
use crate::tuning::{is_valid_damping_ratio, is_valid_hertz};
use crate::{BodyId, ConstraintTuning, Error, JointId, Result, Transform, Vec2, World};

use super::JointType;

/// Shared access to a live joint, borrowed from its world.
#[derive(Copy, Clone)]
pub struct JointRef<'w> {
    world: &'w World,
    id: JointId,
}

impl fmt::Debug for JointRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JointRef")
            .field("id", &self.id)
            .finish()
    }
}

impl<'w> JointRef<'w> {
    #[must_use]
    pub const fn id(&self) -> JointId {
        self.id
    }

    #[must_use]
    pub const fn world(&self) -> &'w World {
        self.world
    }

    #[must_use]
    pub fn joint_type(&self) -> JointType {
        JointType::from_raw(unsafe { ffi::b2Joint_GetType(self.raw()) })
            .expect("Box2D created a known joint type")
    }

    #[must_use]
    pub fn body_a(&self) -> BodyId {
        self.world
            .wrap_body(unsafe { ffi::b2Joint_GetBodyA(self.raw()) })
    }

    #[must_use]
    pub fn body_b(&self) -> BodyId {
        self.world
            .wrap_body(unsafe { ffi::b2Joint_GetBodyB(self.raw()) })
    }

    #[must_use]
    pub fn local_frame_a(&self) -> Transform {
        unsafe { ffi::b2Joint_GetLocalFrameA(self.raw()) }.into()
    }

    #[must_use]
    pub fn local_frame_b(&self) -> Transform {
        unsafe { ffi::b2Joint_GetLocalFrameB(self.raw()) }.into()
    }

    #[must_use]
    pub fn collide_connected(&self) -> bool {
        unsafe { ffi::b2Joint_GetCollideConnected(self.raw()) }
    }

    #[must_use]
    pub fn constraint_tuning(&self) -> ConstraintTuning {
        let mut tuning = ConstraintTuning::default();
        unsafe {
            ffi::b2Joint_GetConstraintTuning(
                self.raw(),
                &mut tuning.hertz,
                &mut tuning.damping_ratio,
            )
        };
        tuning
    }

    #[must_use]
    pub fn force_threshold(&self) -> f32 {
        unsafe { ffi::b2Joint_GetForceThreshold(self.raw()) }
    }

    #[must_use]
    pub fn torque_threshold(&self) -> f32 {
        unsafe { ffi::b2Joint_GetTorqueThreshold(self.raw()) }
    }

    /// Constraint force in world coordinates, in newtons.
    #[must_use]
    pub fn constraint_force(&self) -> Vec2 {
        unsafe { ffi::b2Joint_GetConstraintForce(self.raw()) }.into()
    }

    /// Constraint torque in newton-metres. Mover and pogo joints report zero because the native
    /// diagnostic is unavailable for those types.
    #[must_use]
    pub fn constraint_torque(&self) -> f32 {
        match self.joint_type() {
            JointType::Mover | JointType::Pogo => 0.0,
            _ => unsafe { ffi::b2Joint_GetConstraintTorque(self.raw()) },
        }
    }

    /// Linear constraint error in world length units, based on the joint anchors. Motion locks
    /// measure along the locked axes of joint frame A. Box2D's prismatic and wheel diagnostics
    /// project onto body A's local axes, ignoring the rotation of the joint's local frame.
    /// Mover and pogo joints report zero.
    #[must_use]
    pub fn linear_separation(&self) -> f32 {
        match self.joint_type() {
            JointType::Mover | JointType::Pogo => 0.0,
            _ => unsafe { ffi::b2Joint_GetLinearSeparation(self.raw()) },
        }
    }

    /// Angular constraint error in radians. Box2D 3.3 uses the relative rotation of the bodies
    /// and ignores local-frame rotation for this diagnostic. Prismatic and rigid weld joints report a signed angle, while
    /// revolute joints report the amount past an active limit. Mover and pogo joints report zero.
    #[must_use]
    pub fn angular_separation(&self) -> f32 {
        match self.joint_type() {
            JointType::Mover | JointType::Pogo => 0.0,
            _ => unsafe { ffi::b2Joint_GetAngularSeparation(self.raw()) },
        }
    }

    /// Borrow Rust-owned typed user data attached to this joint.
    #[must_use]
    pub fn user_data<T: 'static>(&self) -> Option<&'w T> {
        self.world.user_data_store().get(
            UserDataKind::Joint,
            self.id.index1(),
            self.id.generation(),
        )
    }

    pub(super) const fn raw(&self) -> ffi::b2JointId {
        self.id.into_raw()
    }

    pub(super) fn require_type(&self, expected: JointType) -> Result<()> {
        let actual = self.joint_type();
        if actual == expected {
            Ok(())
        } else {
            Err(Error::WrongJointType { expected, actual })
        }
    }
}

/// Exclusive access to a live joint, borrowed from its world.
///
/// Setters skip inputs that would fail Box2D's parameter checks.
pub struct JointMut<'w> {
    world: &'w mut World,
    id: JointId,
}

impl fmt::Debug for JointMut<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JointMut")
            .field("id", &self.id)
            .finish()
    }
}

macro_rules! forward_joint_getters {
    ($($getter:ident() -> $ty:ty;)*) => {
        $(#[must_use]
        pub fn $getter(&self) -> $ty {
            self.as_ref().$getter()
        })*
    };
}

impl JointMut<'_> {
    /// Borrow this joint for shared access.
    #[must_use]
    pub fn as_ref(&self) -> JointRef<'_> {
        JointRef {
            world: self.world,
            id: self.id,
        }
    }

    forward_joint_getters! {
        id() -> JointId;
        world() -> &World;
        joint_type() -> JointType;
        body_a() -> BodyId;
        body_b() -> BodyId;
        local_frame_a() -> Transform;
        local_frame_b() -> Transform;
        collide_connected() -> bool;
        constraint_tuning() -> ConstraintTuning;
        force_threshold() -> f32;
        torque_threshold() -> f32;
        constraint_force() -> Vec2;
        constraint_torque() -> f32;
        linear_separation() -> f32;
        angular_separation() -> f32;
    }

    pub fn set_local_frame_a(&mut self, frame: Transform) {
        if frame.is_valid() {
            unsafe { ffi::b2Joint_SetLocalFrameA(self.raw_mut(), frame.into()) };
        }
    }

    pub fn set_local_frame_b(&mut self, frame: Transform) {
        if frame.is_valid() {
            unsafe { ffi::b2Joint_SetLocalFrameB(self.raw_mut(), frame.into()) };
        }
    }

    pub fn set_collide_connected(&mut self, flag: bool) {
        unsafe { ffi::b2Joint_SetCollideConnected(self.raw_mut(), flag) };
    }

    pub fn set_constraint_tuning(&mut self, tuning: ConstraintTuning) {
        if is_valid_hertz(tuning.hertz) && is_valid_damping_ratio(tuning.damping_ratio) {
            unsafe {
                ffi::b2Joint_SetConstraintTuning(self.raw_mut(), tuning.hertz, tuning.damping_ratio)
            };
        }
    }

    pub fn set_force_threshold(&mut self, threshold: f32) {
        if is_non_negative(threshold) {
            unsafe { ffi::b2Joint_SetForceThreshold(self.raw_mut(), threshold) };
        }
    }

    pub fn set_torque_threshold(&mut self, threshold: f32) {
        if is_non_negative(threshold) {
            unsafe { ffi::b2Joint_SetTorqueThreshold(self.raw_mut(), threshold) };
        }
    }

    /// Wake the two bodies connected by this joint.
    pub fn wake_bodies(&mut self) {
        unsafe { ffi::b2Joint_WakeBodies(self.raw_mut()) };
    }

    /// Attach Rust-owned typed user data, replacing any previous value.
    pub fn set_user_data<T: Send + 'static>(&mut self, value: T) {
        self.world.user_data_store_mut().set(
            UserDataKind::Joint,
            self.id.index1(),
            self.id.generation(),
            value,
        );
    }

    #[must_use]
    pub fn user_data<T: 'static>(&self) -> Option<&T> {
        self.as_ref().user_data()
    }

    #[must_use]
    pub fn user_data_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.world.user_data_store_mut().get_mut(
            UserDataKind::Joint,
            self.id.index1(),
            self.id.generation(),
        )
    }

    #[must_use]
    pub fn take_user_data<T: 'static>(&mut self) -> Option<T> {
        self.world.user_data_store_mut().take(
            UserDataKind::Joint,
            self.id.index1(),
            self.id.generation(),
        )
    }

    pub fn clear_user_data(&mut self) {
        self.world.user_data_store_mut().remove(
            UserDataKind::Joint,
            self.id.index1(),
            self.id.generation(),
        );
    }

    /// Destroy this joint and release its user data.
    pub fn destroy(mut self) {
        let raw = self.raw_mut();
        if !self.as_ref().collide_connected() {
            unsafe { ffi::b2Joint_SetCollideConnected(raw, true) };
        }
        unsafe { ffi::b2DestroyJoint(raw) };
        self.world
            .joints_without_draw_extras
            .retain(|&id| id != self.id);
        self.clear_user_data();
    }

    pub(super) fn raw_mut(&mut self) -> ffi::b2JointId {
        assert_not_in_callback("joint mutation");
        self.id.into_raw()
    }
}

impl World {
    /// Borrow a joint by ID if it is live and belongs to this world.
    #[must_use]
    pub fn joint(&self, id: JointId) -> Option<JointRef<'_>> {
        self.try_joint(id).ok()
    }

    /// Borrow a joint exclusively if it is live and belongs to this world.
    #[must_use]
    pub fn joint_mut(&mut self, id: JointId) -> Option<JointMut<'_>> {
        self.try_joint_mut(id).ok()
    }

    /// Destroy a live joint in this world and release its user data.
    pub fn destroy_joint(&mut self, id: JointId) -> bool {
        if let Some(joint) = self.joint_mut(id) {
            joint.destroy();
            true
        } else {
            false
        }
    }

    /// Borrow a live joint, returning an error for a foreign or stale ID.
    pub fn try_joint(&self, id: JointId) -> Result<JointRef<'_>> {
        self.check_joint(id)?;
        Ok(JointRef { world: self, id })
    }

    /// Borrow a live joint exclusively, returning an error for a foreign or stale ID.
    pub fn try_joint_mut(&mut self, id: JointId) -> Result<JointMut<'_>> {
        self.check_joint(id)?;
        Ok(JointMut { world: self, id })
    }
}

macro_rules! typed_joint {
    (
        $kind:ident, $ref:ident, $mut:ident, $convert:ident;
        $world_ref:ident, $world_mut:ident;
        get { $($getter:ident() -> $ret:ident = $read:ident;)* }
        set { $($setter:ident($arg:ident: $ty:ident) = $write:ident;)* }
    ) => {
        #[doc = concat!("Shared access to a [`crate::JointType::", stringify!($kind), "`] joint.")]
        #[derive(Copy, Clone, Debug)]
        pub struct $ref<'w>($crate::joints::JointRef<'w>);

        #[doc = concat!("Exclusive access to a [`crate::JointType::", stringify!($kind), "`] joint.")]
        #[derive(Debug)]
        pub struct $mut<'w>($crate::joints::JointMut<'w>);

        impl<'w> $crate::joints::JointRef<'w> {
            #[doc = concat!("View this joint as a [`", stringify!($ref), "`].")]
            pub fn $convert(self) -> $crate::Result<$ref<'w>> {
                self.require_type($crate::joints::JointType::$kind)?;
                Ok($ref(self))
            }
        }

        impl<'w> $crate::joints::JointMut<'w> {
            #[doc = concat!("Convert this exclusive handle to a [`", stringify!($mut), "`].")]
            pub fn $convert(self) -> $crate::Result<$mut<'w>> {
                self.as_ref().require_type($crate::joints::JointType::$kind)?;
                Ok($mut(self))
            }
        }

        impl $crate::World {
            #[doc = concat!("Borrow a live [`crate::JointType::", stringify!($kind), "`] joint by ID.")]
            pub fn $world_ref(&self, id: $crate::JointId) -> $crate::Result<$ref<'_>> {
                self.try_joint(id)?.$convert()
            }

            #[doc = concat!("Borrow a live [`crate::JointType::", stringify!($kind), "`] joint exclusively.")]
            pub fn $world_mut(&mut self, id: $crate::JointId) -> $crate::Result<$mut<'_>> {
                self.try_joint_mut(id)?.$convert()
            }
        }

        impl<'w> core::ops::Deref for $ref<'w> {
            type Target = $crate::joints::JointRef<'w>;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl<'w> core::ops::Deref for $mut<'w> {
            type Target = $crate::joints::JointMut<'w>;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl $ref<'_> {
            $(#[must_use]
            pub fn $getter(&self) -> $ret {
                let value = unsafe { boxdd_sys::ffi::$read(self.0.raw()) };
                typed_joint!(@convert $ret, value)
            })*
        }

        impl $mut<'_> {
            /// Borrow this joint for shared, typed access.
            #[must_use]
            pub fn as_ref(&self) -> $ref<'_> {
                $ref(self.0.as_ref())
            }

            forward_joint_mutators!();
            forward_joint_getters! { $($getter() -> $ret;)* }
            $(typed_joint!(@setter $setter($arg: $ty) = $write);)*
        }
    };
    (@convert Vec2, $value:expr) => { $value.into() };
    (@convert $ty:ident, $value:expr) => { $value };
    (@setter $setter:ident($arg:ident: bool) = $write:ident) => {
        pub fn $setter(&mut self, $arg: bool) {
            unsafe { boxdd_sys::ffi::$write(self.0.raw_mut(), $arg) };
        }
    };
    (@setter $setter:ident($arg:ident: Vec2) = $write:ident) => {
        pub fn $setter(&mut self, $arg: impl Into<$crate::Vec2>) {
            let $arg = $arg.into();
            if joint_value_is_valid!(Vec2, $arg) {
                unsafe { boxdd_sys::ffi::$write(self.0.raw_mut(), $arg.into()) };
            }
        }
    };
    (@setter $setter:ident($arg:ident: $class:ident) = $write:ident) => {
        pub fn $setter(&mut self, $arg: f32) {
            if joint_value_is_valid!($class, $arg) {
                unsafe { boxdd_sys::ffi::$write(self.0.raw_mut(), $arg) };
            }
        }
    };
}

// Forward mutation while keeping the verified joint ID private to the typed handle.
macro_rules! forward_joint_mutators {
    () => {
        pub fn set_local_frame_a(&mut self, frame: $crate::Transform) {
            self.0.set_local_frame_a(frame);
        }

        pub fn set_local_frame_b(&mut self, frame: $crate::Transform) {
            self.0.set_local_frame_b(frame);
        }

        pub fn set_collide_connected(&mut self, flag: bool) {
            self.0.set_collide_connected(flag);
        }

        pub fn set_constraint_tuning(&mut self, tuning: $crate::ConstraintTuning) {
            self.0.set_constraint_tuning(tuning);
        }

        pub fn set_force_threshold(&mut self, threshold: f32) {
            self.0.set_force_threshold(threshold);
        }

        pub fn set_torque_threshold(&mut self, threshold: f32) {
            self.0.set_torque_threshold(threshold);
        }

        /// Wake the two bodies connected by this joint.
        pub fn wake_bodies(&mut self) {
            self.0.wake_bodies();
        }

        /// Attach Rust-owned typed user data, replacing any previous value.
        pub fn set_user_data<T: Send + 'static>(&mut self, value: T) {
            self.0.set_user_data(value);
        }

        #[must_use]
        pub fn user_data_mut<T: 'static>(&mut self) -> Option<&mut T> {
            self.0.user_data_mut()
        }

        #[must_use]
        pub fn take_user_data<T: 'static>(&mut self) -> Option<T> {
            self.0.take_user_data()
        }

        pub fn clear_user_data(&mut self) {
            self.0.clear_user_data();
        }

        /// Destroy this joint and release its user data.
        pub fn destroy(self) {
            self.0.destroy();
        }
    };
}

macro_rules! ordered_joint_limits {
    ($ref:ident, $mut:ident, $set:ident) => {
        impl $ref<'_> {
            #[must_use]
            pub fn limits(&self) -> (f32, f32) {
                (self.lower_limit(), self.upper_limit())
            }
        }

        impl $mut<'_> {
            forward_joint_getters! { limits() -> (f32, f32); }

            /// Set the lower and upper limits. Both values must be finite and in order.
            pub fn set_limits(&mut self, lower: f32, upper: f32) {
                if lower <= upper && lower.is_finite() && upper.is_finite() {
                    unsafe { boxdd_sys::ffi::$set(self.0.raw_mut(), lower, upper) };
                }
            }
        }
    };
}
