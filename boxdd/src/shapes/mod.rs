//! Shape geometry, shape definitions, chains, chain builder, and borrowed handles.
//!
//! `geometry` and `ShapeType` are locked in Wave 1A; runtime shapes, definitions, chains, and
//! chain builder are implemented by Wave 1B Worker 1.

pub mod geometry;

use boxdd_sys::ffi;

pub use geometry::{
    Capsule, ChainSegment, Circle, Hull, MAX_POLYGON_VERTICES, Polygon, Segment, ShapeProxy,
};

/// Geometric kind of a Box2D shape.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ShapeType {
    Circle,
    Capsule,
    Segment,
    Polygon,
    ChainSegment,
}

impl ShapeType {
    pub(crate) fn from_raw(raw: ffi::b2ShapeType) -> Option<Self> {
        match raw {
            ffi::b2ShapeType_b2_circleShape => Some(Self::Circle),
            ffi::b2ShapeType_b2_capsuleShape => Some(Self::Capsule),
            ffi::b2ShapeType_b2_segmentShape => Some(Self::Segment),
            ffi::b2ShapeType_b2_polygonShape => Some(Self::Polygon),
            ffi::b2ShapeType_b2_chainSegmentShape => Some(Self::ChainSegment),
            _ => None,
        }
    }
}
