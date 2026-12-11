//! Constraint joint definitions and typed handles for all 10 Box2D 3.3-dev joint types.
//!
//! Fleshed out by Wave 1B Worker 2 (`JointType` locked here for `Error`).

use boxdd_sys::ffi;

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
