//! Safe, idiomatic, high-performance Rust bindings for Box2D v3.
//!
//! - [`World`] is the sole owner of a simulation and is [`Send`] (and `!Sync`).
//! - Creation returns compact, copyable, world-branded handles ([`BodyId`], [`ShapeId`],
//!   [`JointId`], [`ChainId`], [`ContactId`]).
//! - Read-only access takes `&World`. Spatial query and debug-draw callbacks can inspect the
//!   world that invoked them. Step callbacks run while Box2D owns the simulation state and
//!   receive IDs and geometry for making decisions.
//! - Optional `double-precision` switches [`WorldScalar`] from `f32` to `f64` across both Rust
//!   and the vendored C library while keeping [`Vec2`] and [`Transform`] local `f32`.
//!
//! ```
//! use boxdd::prelude::*;
//!
//! let mut world = World::default();
//! let body = world.try_create_body(BodyDef::static_body().name("wall"))?;
//! world.create_polygon_shape(body, ShapeDef::default(), Polygon::try_square(0.5)?)?;
//! world.cast_ray([-2.0, 0.0], [4.0, 0.0], QueryFilter::all(), |hit| {
//!     let shape = world.shape(hit.shape_id).expect("live ray hit");
//!     assert_eq!(shape.body().name(), "wall");
//!     CastControl::Clip(hit.fraction)
//! });
//! # Ok::<(), boxdd::Error>(())
//! ```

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

pub use crate::body::{BodyDef, BodyMut, BodyRef, BodyType};
pub use crate::collision::{
    CastOutput, DistanceInput, DistanceOutput, RayCastInput, SegmentDistanceResult, ShapeCastInput,
    ShapeCastPairInput, SimplexCache, Sweep, ToiInput, ToiOutput, ToiState, cast_ray_capsule,
    cast_ray_circle, cast_ray_polygon, cast_ray_segment, cast_shape, cast_shape_capsule,
    cast_shape_circle, cast_shape_polygon, cast_shape_segment, collide_capsule_and_circle,
    collide_capsules, collide_chain_segment_and_capsule, collide_chain_segment_and_circle,
    collide_chain_segment_and_polygon, collide_circles, collide_polygon_and_capsule,
    collide_polygon_and_circle, collide_polygons, collide_segment_and_capsule,
    collide_segment_and_circle, collide_segment_and_polygon, segment_distance, shape_distance,
    time_of_impact,
};
pub use crate::contact::{
    ContactData, LocalManifold, LocalManifoldPoint, MAX_MANIFOLD_POINTS, Manifold, ManifoldPoint,
};
pub use crate::core::global::{
    clear_assert_callback, clear_log_callback, length_units_per_meter, set_assert_callback,
    set_length_units_per_meter, set_log_callback,
};
pub use crate::debug_draw::{
    DebugDraw, DebugDrawCmd, DebugDrawOptions, DebugDrawRecorder, HexColor,
};
pub use crate::dynamic_tree::{
    DynamicTree, TreeBoxCastInput, TreeCastControl, TreeProxyId, TreeRayCastInput,
};
pub use crate::error::{Error, Result};
pub use crate::events::{
    BodyEvents, BodyMoveEvent, ContactBeginTouchEvent, ContactEndTouchEvent, ContactEvents,
    ContactHitEvent, JointEvent, JointEvents, SensorBeginTouchEvent, SensorEndTouchEvent,
    SensorEvents,
};
pub use crate::filter::{Filter, QueryFilter};
pub use crate::id::{BodyId, ChainId, ContactId, JointId, ShapeId, WorldToken};
pub use crate::joints::{
    DistanceJointDef, DistanceJointMut, DistanceJointRef, FilterJointDef, FilterJointMut,
    FilterJointRef, JointBase, JointMut, JointRef, JointType, MotionLockJointDef,
    MotionLockJointMut, MotionLockJointRef, MotorJointDef, MotorJointMut, MotorJointRef,
    MoverJointDef, MoverJointMut, MoverJointRef, PogoJointDef, PogoJointMut, PogoJointRef,
    PrismaticJointDef, PrismaticJointMut, PrismaticJointRef, RevoluteJointDef, RevoluteJointMut,
    RevoluteJointRef, WeldJointDef, WeldJointMut, WeldJointRef, WheelJointDef, WheelJointMut,
    WheelJointRef,
};
pub use crate::math::{
    Aabb, CosSin, HASH_INIT, Mat22, Plane, Position, Rot, Transform, Vec2, Version, WorldScalar,
    WorldTransform, allocated_byte_count, atan2, compute_cos_sin, hash_bytes, is_avx2_available,
    is_double_precision, is_valid_float, milliseconds_and_reset, milliseconds_since,
    rotation_between_unit_vectors, ticks, version, yield_now,
};
pub use crate::query::{
    CastControl, CastHit, CollisionPlane, PlaneResult, PlaneSolverResult, RayResult, TreeStats,
    clip_vector, solve_planes,
};
pub use crate::shapes::{
    Capsule, ChainBuildResult, ChainDef, ChainLoop, ChainMut, ChainRef, ChainSegment, ChainStatus,
    Circle, Hull, MAX_POLYGON_VERTICES, Polygon, Segment, ShapeDef, ShapeMut, ShapeProxy, ShapeRef,
    ShapeType, WorldCastOutput, compute_chains,
};
pub use crate::tuning::{ConstraintTuning, ContactTuning, MassData, SurfaceMaterial};
pub use crate::world::extras::ExplosionDef;
pub use crate::world::{
    Counters, MAX_WORKERS, Profile, StepTask, TaskType, World, WorldCapacity, WorldDef,
};
