//! Shared definitions for native defaults, builders, and joint creation.

macro_rules! joint_value_is_valid {
    (bool, $value:expr) => {
        true
    };
    (Vec2, $value:expr) => {
        $value.is_finite()
    };
    (f32, $value:expr) => {
        $value.is_finite()
    };
    (non_negative_f32, $value:expr) => {
        $crate::math::is_non_negative($value)
    };
    (positive_f32, $value:expr) => {
        $value.is_finite() && $value > 0.0
    };
    (hertz, $value:expr) => {
        $crate::tuning::is_valid_hertz($value)
    };
    (damping, $value:expr) => {
        $crate::tuning::is_valid_damping_ratio($value)
    };
}

macro_rules! joint_definition {
    (
        $(#[$doc:meta])*
        $def:ident($native:ident, $default:ident);
        $create:ident => $native_create:ident;
        $frame:ident;
        $(track($tracked:ident);)?
        {
            $($(#[$field_doc:meta])* $field:ident: $ty:ident => $member:ident),* $(,)?
        }
        $(validate($value:ident) { $check:expr => $message:literal })?
        $(prepare($prepared:ident, $operation_arg:ident) $prepare:block)?
    ) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $def {
            /// Attached bodies, local frames, and shared constraint settings.
            pub base: $crate::joints::JointBase,
            $($(#[$field_doc])* pub $field: joint_definition!(@type $ty),)*
        }

        impl $def {
            /// Start with Box2D's defaults and the supplied joint frames and bodies.
            #[must_use]
            pub fn new(base: $crate::joints::JointBase) -> Self {
                $crate::core::global::ensure_runtime_initialized();
                let _raw = unsafe { boxdd_sys::ffi::$default() };
                Self {
                    base,
                    $($field: joint_definition!(@convert $ty, _raw.$member),)*
                }
            }

            /// Start with both joint frames at the given world point and aligned to the world axes.
            pub fn from_world_anchor(
                world: &$crate::World,
                body_a: $crate::BodyId,
                body_b: $crate::BodyId,
                anchor: impl Into<$crate::Position>,
            ) -> $crate::Result<Self> {
                $crate::joints::JointBase::from_world_anchor(world, body_a, body_b, anchor)
                    .map(Self::new)
            }

            joint_definition!(@frame $frame);

            joint_definition!(@base_builders
                body_a(body: $crate::BodyId);
                body_b(body: $crate::BodyId);
                bodies(body_a: $crate::BodyId, body_b: $crate::BodyId);
                local_frames(frame_a: $crate::Transform, frame_b: $crate::Transform);
                local_frame_a(frame: $crate::Transform);
                local_frame_b(frame: $crate::Transform);
                collide_connected(flag: bool);
                force_threshold(threshold: f32);
                torque_threshold(threshold: f32);
                constraint_tuning(tuning: $crate::ConstraintTuning);
                draw_scale(scale: f32);
            );

            $(joint_definition!(@builder $field: $ty);)*
        }

        impl $crate::World {
            #[doc = concat!("Create a joint from a [`", stringify!($def), "`].")]
            pub fn $create(&mut self, def: $def) -> $crate::Result<$crate::JointId> {
                let operation = concat!("World::", stringify!($create));
                let base = def.base.to_raw(self, operation)?;
                $(joint_definition!(@check $ty, def.$field, operation);)*
                $(let $value = &def;
                let valid_invariant: bool = $check;
                if !valid_invariant {
                    return Err($crate::Error::invalid_argument(operation, $message));
                })?
                $(let def = {
                    let mut $prepared = def;
                    let $operation_arg = operation;
                    $prepare
                    $prepared
                };)?

                let raw = boxdd_sys::ffi::$native {
                    base,
                    $($member: joint_definition!(@convert $ty, def.$field),)*
                    ..unsafe { boxdd_sys::ffi::$default() }
                };
                let joint = unsafe { boxdd_sys::ffi::$native_create(self.raw(), &raw) };
                if joint.index1 == 0 {
                    return Err($crate::Error::invalid_argument(operation, "joint definition rejected"));
                }
                let id = self.wrap_joint(joint);
                $(self.$tracked.push(id);)?
                Ok(id)
            }
        }
    };
    (@type bool) => { bool };
    (@type Vec2) => { $crate::Vec2 };
    (@type $float:ident) => { f32 };
    (@frame anchor) => {};
    (@frame axis) => {
        /// Start with both joint frames at the given world point and x axes along `axis`.
        pub fn from_world_anchor_and_axis(
            world: &$crate::World,
            body_a: $crate::BodyId,
            body_b: $crate::BodyId,
            anchor: impl Into<$crate::Position>,
            axis: impl Into<$crate::Vec2>,
        ) -> $crate::Result<Self> {
            $crate::joints::JointBase::from_world_anchor_and_axis(world, body_a, body_b, anchor, axis)
                .map(Self::new)
        }
    };
    (@base_builders $($method:ident($($arg:ident: $ty:ty),+);)*) => {
        $(#[doc = concat!("Configure the joint with [`JointBase::", stringify!($method), "`](crate::JointBase::", stringify!($method), ").")]
        #[must_use]
        pub const fn $method(mut self, $($arg: $ty),+) -> Self {
            self.base = self.base.$method($($arg),+);
            self
        })*
    };
    (@convert Vec2, $value:expr) => { $value.into() };
    (@convert $ty:ident, $value:expr) => { $value };
    (@check bool, $def:ident.$field:ident, $operation:ident) => {};
    (@check $ty:ident, $def:ident.$field:ident, $operation:ident) => {
        if !joint_value_is_valid!($ty, $def.$field) {
            return Err($crate::Error::invalid_argument(
                $operation,
                concat!(stringify!($field), " is outside its supported range"),
            ));
        }
    };
    (@builder $field:ident: Vec2) => {
        #[must_use]
        pub fn $field(mut self, value: impl Into<$crate::Vec2>) -> Self {
            self.$field = value.into();
            self
        }
    };
    (@builder $field:ident: $ty:ident) => {
        #[must_use]
        pub const fn $field(mut self, value: joint_definition!(@type $ty)) -> Self {
            self.$field = value;
            self
        }
    };
}
