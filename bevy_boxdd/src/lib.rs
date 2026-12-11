//! Headless Bevy 0.19 integration for Box2D 3.3-dev.
//!
//! Add [`BoxddPhysicsPlugin::default()`], spawn a [`RigidBody`] with a [`Collider`], and
//! read the results in or after [`BoxddPhysicsSet::Writeback`]. Coordinates are Bevy-local.
#![forbid(unsafe_code)]

pub mod components;
pub mod effects;
#[cfg(feature = "gizmos")]
pub mod gizmos;
pub mod joints;
pub mod messages;
pub mod origin;
pub mod plugin;
pub mod prelude;
pub mod queries;
pub mod resources;

mod bodies;
mod colliders;
mod math;

pub use boxdd;
pub use components::*;
pub use effects::*;
#[cfg(feature = "gizmos")]
pub use gizmos::{BoxddDebugDrawPlugin, BoxddGizmoConfigGroup, BoxddGizmoOptions};
pub use joints::*;
pub use messages::*;
pub use origin::*;
pub use plugin::*;
pub use queries::*;
pub use resources::{BoxddPhysicsWorld, BoxddWorldRead};
