//! Shape geometry, definitions, chains, and borrowed handles.

mod chain;
mod def;
pub mod geometry;
mod runtime;

use boxdd_sys::ffi;

pub use chain::{
    ChainBuildResult, ChainDef, ChainLoop, ChainMut, ChainRef, ChainStatus, compute_chains,
};
pub use def::ShapeDef;
pub use geometry::*;
pub(crate) use runtime::valid_world_bounds;
pub use runtime::{ShapeMut, ShapeRef, WorldCastOutput};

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
