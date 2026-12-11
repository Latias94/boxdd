//! Constraint joint definitions and typed handles for all 10 Box2D 3.3-dev joint types.
//!
//! Definitions describe the joint frames and tuning at creation time. A [`crate::World`] creates
//! joints by ID and lends out shared or exclusive handles for inspecting and changing them.

use boxdd_sys::ffi;

mod base;
#[macro_use]
mod definition;
#[macro_use]
mod handle;

mod distance;
mod filter;
mod motion_lock;
mod motor;
mod mover;
mod pogo;
mod prismatic;
mod revolute;
mod weld;
mod wheel;

pub use base::JointBase;
pub use distance::{DistanceJointDef, DistanceJointMut, DistanceJointRef};
pub use filter::{FilterJointDef, FilterJointMut, FilterJointRef};
pub use handle::{JointMut, JointRef};
pub use motion_lock::{MotionLockJointDef, MotionLockJointMut, MotionLockJointRef};
pub use motor::{MotorJointDef, MotorJointMut, MotorJointRef};
pub use mover::{MoverJointDef, MoverJointMut, MoverJointRef};
pub use pogo::{PogoJointDef, PogoJointMut, PogoJointRef};
pub use prismatic::{PrismaticJointDef, PrismaticJointMut, PrismaticJointRef};
pub use revolute::{RevoluteJointDef, RevoluteJointMut, RevoluteJointRef};
pub use weld::{WeldJointDef, WeldJointMut, WeldJointRef};
pub use wheel::{WheelJointDef, WheelJointMut, WheelJointRef};

#[cfg(test)]
mod tests;

/// Concrete kind of a Box2D joint.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum JointType {
    Distance,
    Filter,
    Motor,
    Mover,
    Pogo,
    Prismatic,
    Revolute,
    Weld,
    Wheel,
    MotionLock,
}

impl JointType {
    pub(crate) fn from_raw(raw: ffi::b2JointType) -> Option<Self> {
        match raw {
            ffi::b2JointType_b2_distanceJoint => Some(Self::Distance),
            ffi::b2JointType_b2_filterJoint => Some(Self::Filter),
            ffi::b2JointType_b2_motorJoint => Some(Self::Motor),
            ffi::b2JointType_b2_moverJoint => Some(Self::Mover),
            ffi::b2JointType_b2_pogoJoint => Some(Self::Pogo),
            ffi::b2JointType_b2_prismaticJoint => Some(Self::Prismatic),
            ffi::b2JointType_b2_revoluteJoint => Some(Self::Revolute),
            ffi::b2JointType_b2_weldJoint => Some(Self::Weld),
            ffi::b2JointType_b2_wheelJoint => Some(Self::Wheel),
            ffi::b2JointType_b2_motionLockJoint => Some(Self::MotionLock),
            _ => None,
        }
    }
}
