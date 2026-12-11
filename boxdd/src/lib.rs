//! Safe, idiomatic, high-performance Rust bindings for Box2D v3.
//!
//! - [`World`] is the sole owner of a simulation and is [`Send`] (and `!Sync`).
//! - Creation returns compact, copyable, world-branded handles ([`BodyId`], [`ShapeId`],
//!   [`JointId`], [`ChainId`], [`ContactId`]).
//! - Read-only access (`world.body(id)`, spatial queries, `debug_draw`) takes `&World`, allowing
//!   concurrent read borrows and infallible getters. Mutation takes `&mut World`.
//! - Optional `double-precision` switches [`WorldScalar`] from `f32` to `f64` across both Rust
//!   and the vendored C library while keeping [`Vec2`] and [`Transform`] local `f32`.

const _: () = assert!(
    boxdd_sys::IS_DOUBLE_PRECISION == cfg!(feature = "double-precision"),
    "boxdd and boxdd-sys precision features must be enabled through the same dependency edge"
);

pub mod body;
pub mod collision;
pub mod contact;
pub(crate) mod core;
pub mod debug_draw;
pub mod dynamic_tree;
pub mod error;
pub mod events;
pub mod filter;
pub mod id;
pub mod joints;
pub mod math;
pub mod prelude;
pub mod query;
pub mod shapes;
pub mod tuning;
pub mod world;

pub use crate::contact::{
    LocalManifold, LocalManifoldPoint, MAX_MANIFOLD_POINTS, Manifold, ManifoldPoint,
};
pub use crate::core::global::{
    length_units_per_meter, set_assert_callback, set_length_units_per_meter, set_log_callback,
};
pub use crate::error::{Error, Result};
pub use crate::filter::{Filter, QueryFilter};
pub use crate::id::{BodyId, ChainId, ContactId, JointId, ShapeId, WorldToken};
pub use crate::joints::JointType;
pub use crate::math::{
    Aabb, CosSin, HASH_INIT, Mat22, Plane, Position, Rot, Transform, Vec2, Version, WorldScalar,
    WorldTransform, allocated_byte_count, atan2, compute_cos_sin, hash_bytes, is_avx2_available,
    is_double_precision, is_valid_float, milliseconds_and_reset, milliseconds_since,
    rotation_between_unit_vectors, ticks, version, yield_now,
};
pub use crate::shapes::{
    Capsule, ChainSegment, Circle, Hull, MAX_POLYGON_VERTICES, Polygon, Segment, ShapeProxy,
    ShapeType,
};
pub use crate::tuning::{ConstraintTuning, MassData, SurfaceMaterial};
pub use crate::world::{
    Counters, MAX_WORKERS, Profile, StepTask, TaskType, World, WorldCapacity, WorldDef,
};
