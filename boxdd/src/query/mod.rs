//! Spatial queries and capsule movement in a [`World`].

use core::ffi::c_void;
use core::mem::{align_of, offset_of, size_of};
use core::ptr;

use boxdd_sys::ffi;

use crate::collision::raw_proxy;
use crate::core::callback_guard::{SyncPanicSlot, assert_not_in_callback};
use crate::core::global::{ensure_runtime_initialized, linear_slop};
use crate::{
    Aabb, Capsule, Plane, Position, QueryFilter, ShapeId, ShapeProxy, Vec2, World, WorldTransform,
};

/// Broad-phase traversal counters for a spatial query.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TreeStats {
    pub node_visits: i32,
    pub leaf_visits: i32,
}

impl From<ffi::b2TreeStats> for TreeStats {
    fn from(stats: ffi::b2TreeStats) -> Self {
        Self {
            node_visits: stats.nodeVisits,
            leaf_visits: stats.leafVisits,
        }
    }
}

/// The closest ray hit and the counters for the entire traversal.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct RayResult {
    pub shape_id: ShapeId,
    pub point: Position,
    pub normal: Vec2,
    pub fraction: f32,
    pub node_visits: i32,
    pub leaf_visits: i32,
}

/// A hit reported by a world ray or shape cast.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CastHit {
    pub shape_id: ShapeId,
    pub point: Position,
    pub normal: Vec2,
    pub fraction: f32,
}

/// Controls a world cast after a hit. Callback order depends on the traversal.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum CastControl {
    Ignore,
    Terminate,
    /// Limit the rest of the cast to this fraction of the original translation.
    Clip(f32),
    /// Continue within the current cast limit.
    Continue,
}

impl CastControl {
    fn into_raw(self, max_fraction: f32) -> f32 {
        match self {
            Self::Ignore => -1.0,
            Self::Terminate => 0.0,
            Self::Clip(fraction) if fraction.is_finite() => fraction.clamp(0.0, max_fraction),
            Self::Clip(_) | Self::Continue => max_fraction,
        }
    }
}

/// Contact with a capsule mover. The plane and point are relative to the query origin.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlaneResult {
    pub plane: Plane,
    pub point: Vec2,
    pub hit: bool,
}

/// Constraint for the capsule mover plane solver.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CollisionPlane {
    pub plane: Plane,
    /// Maximum positional correction. Use `f32::MAX` for a rigid plane.
    pub push_limit: f32,
    /// Positional correction computed by [`solve_planes`].
    pub push: f32,
    /// Whether [`clip_vector`] clips velocity into this plane when it applied a push.
    pub clip_velocity: bool,
}

impl CollisionPlane {
    #[must_use]
    pub const fn new(plane: Plane, push_limit: f32, clip_velocity: bool) -> Self {
        Self {
            plane,
            push_limit,
            push: 0.0,
            clip_velocity,
        }
    }

    #[must_use]
    pub const fn rigid(plane: Plane) -> Self {
        Self::new(plane, f32::MAX, true)
    }
}

// These repr(C) types let the solver work directly in the caller's buffer.
const _: () = {
    assert!(size_of::<Vec2>() == size_of::<ffi::b2Vec2>());
    assert!(align_of::<Vec2>() == align_of::<ffi::b2Vec2>());
    assert!(offset_of!(Vec2, x) == offset_of!(ffi::b2Vec2, x));
    assert!(offset_of!(Vec2, y) == offset_of!(ffi::b2Vec2, y));
    assert!(size_of::<Plane>() == size_of::<ffi::b2Plane>());
    assert!(align_of::<Plane>() == align_of::<ffi::b2Plane>());
    assert!(offset_of!(Plane, normal) == offset_of!(ffi::b2Plane, normal));
    assert!(offset_of!(Plane, offset) == offset_of!(ffi::b2Plane, offset));
    assert!(size_of::<CollisionPlane>() == size_of::<ffi::b2CollisionPlane>());
    assert!(align_of::<CollisionPlane>() == align_of::<ffi::b2CollisionPlane>());
    assert!(offset_of!(CollisionPlane, plane) == offset_of!(ffi::b2CollisionPlane, plane));
    assert!(offset_of!(CollisionPlane, push_limit) == offset_of!(ffi::b2CollisionPlane, pushLimit));
    assert!(offset_of!(CollisionPlane, push) == offset_of!(ffi::b2CollisionPlane, push));
    assert!(
        offset_of!(CollisionPlane, clip_velocity)
            == offset_of!(ffi::b2CollisionPlane, clipVelocity)
    );
};

/// Corrected translation and iteration count from the mover plane solver.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlaneSolverResult {
    pub translation: Vec2,
    pub iteration_count: i32,
}

/// Solve for a relative translation and update the `push` field of each plane.
#[must_use]
pub fn solve_planes(
    target_delta: impl Into<Vec2>,
    planes: &mut [CollisionPlane],
) -> PlaneSolverResult {
    ensure_runtime_initialized();
    let target_delta = target_delta.into();
    assert!(
        target_delta.is_finite()
            && planes.iter().all(|plane| plane.plane.is_valid()
                && plane.push_limit.is_finite()
                && plane.push_limit >= 0.0),
        "invalid plane solver input"
    );
    let count = i32::try_from(planes.len()).expect("too many collision planes");
    // SAFETY: The layouts match and the slice is exclusively borrowed for the call.
    let result =
        unsafe { ffi::b2SolvePlanes(target_delta.into(), planes.as_mut_ptr().cast(), count) };
    PlaneSolverResult {
        translation: result.delta.into(),
        iteration_count: result.iterationCount,
    }
}

/// Remove velocity into planes that applied a push and have clipping enabled.
#[must_use]
pub fn clip_vector(vector: impl Into<Vec2>, planes: &[CollisionPlane]) -> Vec2 {
    let vector = vector.into();
    assert!(vector.is_finite(), "invalid vector clipping input");
    let count = i32::try_from(planes.len()).expect("too many collision planes");
    // SAFETY: The layouts match and Box2D reads only the supplied slice.
    unsafe { ffi::b2ClipVector(vector.into(), planes.as_ptr().cast(), count) }.into()
}

struct QueryCallback<'a, F> {
    world: &'a World,
    callback: F,
    panic: SyncPanicSlot,
    stopped: bool,
}

impl<'a, F> QueryCallback<'a, F> {
    fn new(world: &'a World, callback: F) -> Self {
        Self {
            world,
            callback,
            panic: SyncPanicSlot::default(),
            stopped: false,
        }
    }

    fn visit(&mut self, call: impl FnOnce(&World, &mut F) -> bool) -> bool {
        // Box2D may start traversing another body-type tree after a callback stops one tree.
        if !self.stopped {
            self.stopped = !self
                .panic
                .catch(false, || call(self.world, &mut self.callback));
        }
        !self.stopped
    }
}

struct CastCallback<'a, F> {
    world: &'a World,
    callback: F,
    panic: SyncPanicSlot,
    max_fraction: f32,
}

impl<'a, F> CastCallback<'a, F> {
    fn new(world: &'a World, callback: F) -> Self {
        Self {
            world,
            callback,
            panic: SyncPanicSlot::default(),
            max_fraction: 1.0,
        }
    }
}

struct MoverCallback<'a, F> {
    query: QueryCallback<'a, F>,
    origin: Position,
}

unsafe extern "C" fn overlap_callback<F: FnMut(ShapeId) -> bool>(
    shape: ffi::b2ShapeId,
    context: *mut c_void,
) -> bool {
    // SAFETY: World supplies this stack context for the duration of the synchronous query.
    let context = unsafe { &mut *context.cast::<QueryCallback<'_, F>>() };
    context.visit(|world, callback| callback(world.wrap_shape(shape)))
}

unsafe extern "C" fn cast_callback<F: FnMut(CastHit) -> CastControl>(
    shape: ffi::b2ShapeId,
    point: ffi::b2Pos,
    normal: ffi::b2Vec2,
    fraction: f32,
    context: *mut c_void,
) -> f32 {
    // SAFETY: World supplies this stack context for the duration of the synchronous cast.
    let context = unsafe { &mut *context.cast::<CastCallback<'_, F>>() };
    let control = context.panic.catch(0.0, || {
        (context.callback)(CastHit {
            shape_id: context.world.wrap_shape(shape),
            point: point.into(),
            normal: normal.into(),
            fraction,
        })
        .into_raw(context.max_fraction)
    });
    // Box2D forwards the last accepted fraction to the next body-type tree.
    if (0.0..=context.max_fraction).contains(&control) {
        context.max_fraction = context.max_fraction.min(control);
        context.max_fraction
    } else {
        control
    }
}

unsafe extern "C" fn plane_callback<F: FnMut(ShapeId, PlaneResult) -> bool>(
    shape: ffi::b2ShapeId,
    result: *const ffi::b2PlaneResult,
    context: *mut c_void,
) -> bool {
    // SAFETY: Both pointers come from the synchronous mover query. The plane lives for this call.
    let context = unsafe { &mut *context.cast::<MoverCallback<'_, F>>() };
    context.query.visit(|world, callback| {
        let result = unsafe { &*result };
        // Box2D rotates the plane into query axes but leaves its witness in the shape's frame.
        let transform: WorldTransform =
            unsafe { ffi::b2Body_GetTransform(ffi::b2Shape_GetBody(shape)) }.into();
        let point = transform.p.relative_to(context.origin)
            + transform.q.rotate_vec(Vec2::from(result.point));
        callback(
            world.wrap_shape(shape),
            PlaneResult {
                plane: result.plane.into(),
                point,
                hit: result.hit,
            },
        )
    })
}

impl World {
    /// Visit shapes whose broad-phase bounds overlap an AABB relative to `origin`.
    /// Return `false` from `callback` to stop receiving shapes.
    pub fn overlap_aabb<F: FnMut(ShapeId) -> bool>(
        &self,
        origin: impl Into<Position>,
        aabb: Aabb,
        filter: QueryFilter,
        callback: F,
    ) -> TreeStats {
        assert_not_in_callback("World::overlap_aabb");
        let origin = origin.into();
        assert!(
            valid_query_origin(origin)
                && aabb.is_valid()
                && valid_query_origin(origin + aabb.lower)
                && valid_query_origin(origin + aabb.upper),
            "invalid overlap AABB or origin"
        );
        let mut context = QueryCallback::new(self, callback);
        let stats = unsafe {
            ffi::b2World_OverlapAABB(
                self.raw(),
                origin.into(),
                aabb.into(),
                filter.into(),
                Some(overlap_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Collect overlaps, replacing the contents of `out` and reusing its capacity.
    pub fn overlap_aabb_into(
        &self,
        origin: impl Into<Position>,
        aabb: Aabb,
        filter: QueryFilter,
        out: &mut Vec<ShapeId>,
    ) -> TreeStats {
        out.clear();
        self.overlap_aabb(origin, aabb, filter, |shape| {
            out.push(shape);
            true
        })
    }

    /// Collect all shapes whose broad-phase bounds overlap an AABB relative to `origin`.
    #[must_use]
    pub fn overlap_aabb_all(
        &self,
        origin: impl Into<Position>,
        aabb: Aabb,
        filter: QueryFilter,
    ) -> Vec<ShapeId> {
        let mut out = Vec::new();
        self.overlap_aabb_into(origin, aabb, filter, &mut out);
        out
    }

    /// Visit shapes overlapping `proxy`, whose points are relative to `origin`.
    /// Return `false` from `callback` to stop receiving shapes.
    pub fn overlap_shape<F: FnMut(ShapeId) -> bool>(
        &self,
        origin: impl Into<Position>,
        proxy: &ShapeProxy,
        filter: QueryFilter,
        callback: F,
    ) -> TreeStats {
        assert_not_in_callback("World::overlap_shape");
        let origin = origin.into();
        assert!(valid_query_origin(origin), "invalid overlap origin");
        let mut context = QueryCallback::new(self, callback);
        let stats = unsafe {
            ffi::b2World_OverlapShape(
                self.raw(),
                origin.into(),
                raw_proxy(proxy),
                filter.into(),
                Some(overlap_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Collect shape overlaps, replacing the contents of `out` and reusing its capacity.
    pub fn overlap_shape_into(
        &self,
        origin: impl Into<Position>,
        proxy: &ShapeProxy,
        filter: QueryFilter,
        out: &mut Vec<ShapeId>,
    ) -> TreeStats {
        out.clear();
        self.overlap_shape(origin, proxy, filter, |shape| {
            out.push(shape);
            true
        })
    }

    /// Collect all shapes overlapping the query proxy.
    #[must_use]
    pub fn overlap_shape_all(
        &self,
        origin: impl Into<Position>,
        proxy: &ShapeProxy,
        filter: QueryFilter,
    ) -> Vec<ShapeId> {
        let mut out = Vec::new();
        self.overlap_shape_into(origin, proxy, filter, &mut out);
        out
    }

    /// Cast a ray through the world. Hits arrive in traversal order.
    ///
    /// With `double-precision`, the broad phase rounds the origin to `f32`. Grazing rays at
    /// large coordinates can miss by up to one `f32` ULP of the origin coordinate. Per-shape
    /// intersection tests use the full-precision origin.
    pub fn cast_ray<F: FnMut(CastHit) -> CastControl>(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
        callback: F,
    ) -> TreeStats {
        assert_not_in_callback("World::cast_ray");
        let (origin, translation) = cast_motion(origin, translation);
        let mut context = CastCallback::new(self, callback);
        let stats = unsafe {
            ffi::b2World_CastRay(
                self.raw(),
                origin.into(),
                translation.into(),
                filter.into(),
                Some(cast_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Collect ray hits in traversal order, replacing the contents of `out`.
    pub fn cast_ray_into(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
        out: &mut Vec<CastHit>,
    ) -> TreeStats {
        out.clear();
        self.cast_ray(origin, translation, filter, |hit| {
            out.push(hit);
            CastControl::Continue
        })
    }

    /// Collect all ray hits in traversal order.
    #[must_use]
    pub fn cast_ray_all(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
    ) -> Vec<CastHit> {
        let mut out = Vec::new();
        self.cast_ray_into(origin, translation, filter, &mut out);
        out
    }

    /// Find the closest ray hit. Box2D skips shapes that initially overlap the ray origin.
    ///
    /// With `double-precision`, the broad-phase origin still rounds to `f32`, giving grazing
    /// rays the same one-ULP miss tolerance as [`World::cast_ray`].
    #[must_use]
    pub fn cast_ray_closest(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
    ) -> Option<RayResult> {
        self.cast_ray_closest_with_stats(origin, translation, filter)
            .0
    }

    /// Find the closest ray hit and return traversal counters even when the cast misses.
    #[must_use]
    pub fn cast_ray_closest_with_stats(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
    ) -> (Option<RayResult>, TreeStats) {
        assert_not_in_callback("World::cast_ray_closest");
        let (origin, translation) = cast_motion(origin, translation);
        let raw = unsafe {
            ffi::b2World_CastRayClosest(
                self.raw(),
                origin.into(),
                translation.into(),
                filter.into(),
            )
        };
        let stats = TreeStats {
            node_visits: raw.nodeVisits,
            leaf_visits: raw.leafVisits,
        };
        let hit = raw.hit.then(|| RayResult {
            shape_id: self.wrap_shape(raw.shapeId),
            point: raw.point.into(),
            normal: raw.normal.into(),
            fraction: raw.fraction,
            node_visits: stats.node_visits,
            leaf_visits: stats.leaf_visits,
        });
        (hit, stats)
    }

    /// Sweep a shape proxy whose points are relative to `origin`. Hit points are world positions.
    ///
    /// The broad-phase boxes are `f32`, including with `double-precision`. At large coordinates,
    /// hit candidates are subject to `f32` rounding of the world bounds and sweep endpoints.
    pub fn cast_shape<F: FnMut(CastHit) -> CastControl>(
        &self,
        origin: impl Into<Position>,
        proxy: &ShapeProxy,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
        callback: F,
    ) -> TreeStats {
        assert_not_in_callback("World::cast_shape");
        let (origin, translation) = cast_motion(origin, translation);
        let mut context = CastCallback::new(self, callback);
        let stats = unsafe {
            ffi::b2World_CastShape(
                self.raw(),
                origin.into(),
                raw_proxy(proxy),
                translation.into(),
                filter.into(),
                Some(cast_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Collect shape cast hits in traversal order, replacing the contents of `out`.
    pub fn cast_shape_into(
        &self,
        origin: impl Into<Position>,
        proxy: &ShapeProxy,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
        out: &mut Vec<CastHit>,
    ) -> TreeStats {
        out.clear();
        self.cast_shape(origin, proxy, translation, filter, |hit| {
            out.push(hit);
            CastControl::Continue
        })
    }

    /// Collect all shape cast hits in traversal order.
    #[must_use]
    pub fn cast_shape_all(
        &self,
        origin: impl Into<Position>,
        proxy: &ShapeProxy,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
    ) -> Vec<CastHit> {
        let mut out = Vec::new();
        self.cast_shape_into(origin, proxy, translation, filter, &mut out);
        out
    }

    /// Sweep an origin-relative capsule mover. Returns the allowed fraction of `translation`.
    /// The capsule's radius must exceed twice Box2D's linear slop.
    #[must_use]
    pub fn cast_mover(
        &self,
        origin: impl Into<Position>,
        mover: &Capsule,
        translation: impl Into<Vec2>,
        filter: QueryFilter,
    ) -> f32 {
        assert_not_in_callback("World::cast_mover");
        let (origin, translation) = cast_motion(origin, translation);
        assert!(
            mover.is_valid() && mover.radius > 2.0 * linear_slop(),
            "expected finite mover geometry with radius greater than twice Box2D's linear slop"
        );
        unsafe {
            ffi::b2World_CastMover(
                self.raw(),
                origin.into(),
                &(*mover).into(),
                translation.into(),
                filter.into(),
            )
        }
    }

    /// Visit the origin-relative collision planes for a capsule mover.
    /// Return `false` from `callback` to stop receiving planes.
    pub fn collide_mover<F: FnMut(ShapeId, PlaneResult) -> bool>(
        &self,
        origin: impl Into<Position>,
        mover: &Capsule,
        filter: QueryFilter,
        callback: F,
    ) {
        assert_not_in_callback("World::collide_mover");
        let origin = origin.into();
        assert!(valid_query_origin(origin), "invalid mover origin");
        assert!(mover.is_valid(), "invalid mover capsule");
        let mut context = MoverCallback {
            query: QueryCallback::new(self, callback),
            origin,
        };
        unsafe {
            ffi::b2World_CollideMover(
                self.raw(),
                origin.into(),
                &(*mover).into(),
                filter.into(),
                Some(plane_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            );
        }
        context.query.panic.resume_if_panicked();
    }

    /// Collect mover collision planes, replacing the contents of `out`.
    pub fn collide_mover_into(
        &self,
        origin: impl Into<Position>,
        mover: &Capsule,
        filter: QueryFilter,
        out: &mut Vec<(ShapeId, PlaneResult)>,
    ) {
        out.clear();
        self.collide_mover(origin, mover, filter, |shape, plane| {
            out.push((shape, plane));
            true
        });
    }

    /// Collect every plane from a capsule mover collision query.
    #[must_use]
    pub fn collide_mover_all(
        &self,
        origin: impl Into<Position>,
        mover: &Capsule,
        filter: QueryFilter,
    ) -> Vec<(ShapeId, PlaneResult)> {
        let mut hits = Vec::new();
        self.collide_mover(origin, mover, filter, |shape, plane| {
            hits.push((shape, plane));
            true
        });
        hits
    }
}

fn cast_motion(origin: impl Into<Position>, translation: impl Into<Vec2>) -> (Position, Vec2) {
    let origin = origin.into();
    let translation = translation.into();
    assert!(
        valid_query_origin(origin)
            && translation.is_finite()
            && (origin.to_vec2_lossy() + translation).is_finite(),
        "invalid cast origin or translation"
    );
    (origin, translation)
}

fn valid_query_origin(origin: Position) -> bool {
    origin.is_finite() && origin.to_vec2_lossy().is_finite()
}

#[cfg(test)]
pub(crate) mod tests;
