//! Common types for authoring a physics scene and reading simulation results.

#[cfg(feature = "gizmos")]
pub use crate::gizmos::{BoxddDebugDrawPlugin, BoxddGizmoConfigGroup, BoxddGizmoOptions};
pub use crate::{
    components::*,
    effects::*,
    joints::*,
    messages::*,
    origin::BoxddWorldOrigin,
    plugin::*,
    queries::*,
    resources::{BoxddPhysicsWorld, BoxddWorldRead},
};
pub use boxdd::{ConstraintTuning, Filter, JointType, QueryFilter, SurfaceMaterial};
