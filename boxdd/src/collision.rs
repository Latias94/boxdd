//! Standalone casts, contact manifolds, distance, and time of impact.
//!
//! Pair queries take shape B's pose relative to shape A. Their geometry and transforms use
//! local `f32` coordinates, independent of the world's precision.

use core::ptr;

use boxdd_sys::ffi;

use crate::contact::LocalManifold;
use crate::core::global::{ensure_native_hooks_initialized, ensure_runtime_initialized};
use crate::{
    Capsule, ChainSegment, Circle, MAX_POLYGON_VERTICES, Polygon, Rot, Segment, ShapeProxy,
    Transform, Vec2,
};

fn valid_fraction(fraction: f32) -> bool {
    fraction.is_finite() && fraction >= 0.0
}

fn checked_transform(transform: Transform) -> ffi::b2Transform {
    assert!(transform.is_valid(), "invalid collision transform");
    transform.into()
}

fn checked_circle(circle: &Circle) -> ffi::b2Circle {
    assert!(circle.is_valid(), "invalid circle");
    (*circle).into()
}

fn checked_capsule(capsule: &Capsule) -> ffi::b2Capsule {
    assert!(capsule.is_valid(), "invalid capsule");
    (*capsule).into()
}

fn assert_non_degenerate(points: [Vec2; 2], operation: &str) {
    let length_squared = (points[1] - points[0]).length_squared();
    assert!(
        length_squared.is_finite() && length_squared > f32::EPSILON,
        "degenerate {operation}"
    );
}

fn checked_segment(segment: &Segment) -> ffi::b2Segment {
    assert!(segment.is_valid(), "invalid segment");
    (*segment).into()
}

fn checked_chain_segment(segment: &ChainSegment) -> ffi::b2ChainSegment {
    assert!(
        segment.ghost1.is_finite() && segment.ghost2.is_finite(),
        "invalid chain segment ghost points"
    );
    assert_non_degenerate(
        [segment.segment.point1, segment.segment.point2],
        "chain segment",
    );
    (*segment).into()
}

fn checked_cast_input(input: ShapeCastInput) -> ffi::b2ShapeCastInput {
    assert!(
        input.translation.is_finite() && valid_fraction(input.max_fraction),
        "invalid shape cast input"
    );
    ffi::b2ShapeCastInput {
        proxy: *raw_proxy(&input.proxy),
        translation: input.translation.into(),
        maxFraction: input.max_fraction,
        canEncroach: input.can_encroach,
    }
}

/// Ray cast in the target shape's coordinate frame.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RayCastInput {
    pub origin: Vec2,
    pub translation: Vec2,
    pub max_fraction: f32,
}

impl RayCastInput {
    #[must_use]
    pub fn new(origin: impl Into<Vec2>, translation: impl Into<Vec2>) -> Self {
        Self {
            origin: origin.into(),
            translation: translation.into(),
            max_fraction: 1.0,
        }
    }

    #[must_use]
    pub const fn max_fraction(mut self, max_fraction: f32) -> Self {
        self.max_fraction = max_fraction;
        self
    }

    pub(crate) fn into_raw(self) -> ffi::b2RayCastInput {
        ensure_runtime_initialized();
        let raw = ffi::b2RayCastInput {
            origin: self.origin.into(),
            translation: self.translation.into(),
            maxFraction: self.max_fraction,
        };
        assert!(
            self.origin.is_finite()
                && self.translation.is_finite()
                && valid_fraction(self.max_fraction)
                && unsafe { ffi::b2IsValidRay(&raw) },
            "invalid ray cast input"
        );
        raw
    }
}

/// Sweep a shape proxy expressed in the target shape's coordinate frame.
#[derive(Copy, Clone, Debug)]
pub struct ShapeCastInput {
    pub proxy: ShapeProxy,
    pub translation: Vec2,
    pub max_fraction: f32,
    pub can_encroach: bool,
}

impl ShapeCastInput {
    #[must_use]
    pub fn new(proxy: ShapeProxy, translation: impl Into<Vec2>) -> Self {
        Self {
            proxy,
            translation: translation.into(),
            max_fraction: 1.0,
            can_encroach: false,
        }
    }

    #[must_use]
    pub const fn max_fraction(mut self, max_fraction: f32) -> Self {
        self.max_fraction = max_fraction;
        self
    }

    /// Allow shapes with a radius to move slightly closer when already touching.
    #[must_use]
    pub const fn can_encroach(mut self, can_encroach: bool) -> Self {
        self.can_encroach = can_encroach;
        self
    }

    fn into_raw(self) -> ffi::b2ShapeCastInput {
        checked_cast_input(self)
    }
}

/// Sweep shape B against stationary shape A. The pose and translation are in A's frame.
#[derive(Copy, Clone, Debug)]
pub struct ShapeCastPairInput {
    pub proxy_a: ShapeProxy,
    pub proxy_b: ShapeProxy,
    pub transform_b_in_a: Transform,
    pub translation_b_in_a: Vec2,
    pub max_fraction: f32,
    pub can_encroach: bool,
}

impl ShapeCastPairInput {
    #[must_use]
    pub fn new(
        proxy_a: ShapeProxy,
        proxy_b: ShapeProxy,
        transform_b_in_a: Transform,
        translation_b_in_a: impl Into<Vec2>,
    ) -> Self {
        Self {
            proxy_a,
            proxy_b,
            transform_b_in_a,
            translation_b_in_a: translation_b_in_a.into(),
            max_fraction: 1.0,
            can_encroach: false,
        }
    }

    #[must_use]
    pub const fn max_fraction(mut self, max_fraction: f32) -> Self {
        self.max_fraction = max_fraction;
        self
    }

    /// Allow shapes with a radius to move slightly closer when already touching.
    #[must_use]
    pub const fn can_encroach(mut self, can_encroach: bool) -> Self {
        self.can_encroach = can_encroach;
        self
    }
}

/// Standalone cast result in the stationary shape's frame.
/// An initial overlap reports a hit with a zero fraction and zero normal.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CastOutput {
    pub normal: Vec2,
    pub point: Vec2,
    pub fraction: f32,
    pub iterations: i32,
    pub hit: bool,
}

impl From<ffi::b2CastOutput> for CastOutput {
    fn from(raw: ffi::b2CastOutput) -> Self {
        Self {
            normal: raw.normal.into(),
            point: raw.point.into(),
            fraction: raw.fraction,
            iterations: raw.iterations,
            hit: raw.hit,
        }
    }
}

// Defense in depth: Box2D indexes fixed-size arrays with `count`, so verify invariants before FFI.
pub(crate) fn raw_proxy(proxy: &ShapeProxy) -> &ffi::b2ShapeProxy {
    let raw = proxy.as_raw();
    assert!(
        (1..=MAX_POLYGON_VERTICES as i32).contains(&raw.count)
            && raw.radius.is_finite()
            && raw.radius >= 0.0
            && raw.points[..raw.count as usize]
                .iter()
                .all(|point| Vec2::from(*point).is_finite()),
        "invalid shape proxy"
    );
    raw
}

fn raw_polygon(polygon: &Polygon) -> &ffi::b2Polygon {
    ensure_runtime_initialized();
    let raw = polygon.as_raw();
    assert!(
        (3..=MAX_POLYGON_VERTICES as i32).contains(&raw.count),
        "invalid polygon vertex count"
    );
    raw
}

/// Cast a ray against a circle in local space.
#[must_use]
pub fn cast_ray_circle(circle: &Circle, input: RayCastInput) -> CastOutput {
    unsafe { ffi::b2CastRayCircle(&checked_circle(circle), &input.into_raw()) }.into()
}

/// Cast a ray against a capsule in local space.
#[must_use]
pub fn cast_ray_capsule(capsule: &Capsule, input: RayCastInput) -> CastOutput {
    unsafe { ffi::b2CastRayCapsule(&checked_capsule(capsule), &input.into_raw()) }.into()
}

/// Cast a ray against a segment. With `one_sided`, rays from the left side miss.
#[must_use]
pub fn cast_ray_segment(segment: &Segment, input: RayCastInput, one_sided: bool) -> CastOutput {
    unsafe { ffi::b2CastRaySegment(&checked_segment(segment), &input.into_raw(), one_sided) }.into()
}

/// Cast a ray against a convex polygon in local space.
#[must_use]
pub fn cast_ray_polygon(polygon: &Polygon, input: RayCastInput) -> CastOutput {
    unsafe { ffi::b2CastRayPolygon(raw_polygon(polygon), &input.into_raw()) }.into()
}

/// Sweep a proxy against a circle in local space.
#[must_use]
pub fn cast_shape_circle(circle: &Circle, input: ShapeCastInput) -> CastOutput {
    ensure_runtime_initialized();
    unsafe { ffi::b2CastShapeCircle(&checked_circle(circle), &input.into_raw()) }.into()
}

/// Sweep a proxy against a capsule in local space.
#[must_use]
pub fn cast_shape_capsule(capsule: &Capsule, input: ShapeCastInput) -> CastOutput {
    ensure_runtime_initialized();
    unsafe { ffi::b2CastShapeCapsule(&checked_capsule(capsule), &input.into_raw()) }.into()
}

/// Sweep a proxy against a segment in local space.
#[must_use]
pub fn cast_shape_segment(segment: &Segment, input: ShapeCastInput) -> CastOutput {
    ensure_runtime_initialized();
    unsafe { ffi::b2CastShapeSegment(&checked_segment(segment), &input.into_raw()) }.into()
}

/// Sweep a proxy against a polygon in local space.
#[must_use]
pub fn cast_shape_polygon(polygon: &Polygon, input: ShapeCastInput) -> CastOutput {
    unsafe { ffi::b2CastShapePolygon(raw_polygon(polygon), &input.into_raw()) }.into()
}

/// Sweep shape B against stationary shape A and report the hit in A's frame.
#[must_use]
pub fn cast_shape(input: ShapeCastPairInput) -> CastOutput {
    ensure_runtime_initialized();
    assert!(
        input.translation_b_in_a.is_finite() && valid_fraction(input.max_fraction),
        "invalid shape cast pair input"
    );
    let raw = ffi::b2ShapeCastPairInput {
        proxyA: *raw_proxy(&input.proxy_a),
        proxyB: *raw_proxy(&input.proxy_b),
        transform: checked_transform(input.transform_b_in_a),
        translationB: input.translation_b_in_a.into(),
        maxFraction: input.max_fraction,
        canEncroach: input.can_encroach,
    };
    unsafe { ffi::b2CastShape(&raw) }.into()
}

/// Cached support vertices for GJK. Use a fresh cache for each shape pair and reuse it as the pair
/// moves. Call [`Self::clear`] when either shape's geometry changes.
#[derive(Copy, Clone, Debug)]
pub struct SimplexCache(ffi::b2SimplexCache);

impl Default for SimplexCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SimplexCache {
    #[must_use]
    pub const fn new() -> Self {
        Self(ffi::b2SimplexCache {
            count: 0,
            indexA: [0; 3],
            indexB: [0; 3],
        })
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    #[must_use]
    pub const fn count(&self) -> usize {
        self.0.count as usize
    }

    #[must_use]
    pub fn index_a(&self) -> &[u8] {
        &self.0.indexA[..self.count()]
    }

    #[must_use]
    pub fn index_b(&self) -> &[u8] {
        &self.0.indexB[..self.count()]
    }

    fn for_pair(&mut self, count_a: i32, count_b: i32) -> &mut ffi::b2SimplexCache {
        // An incompatible cache can index uninitialized vertices in Box2D's local point cloud.
        if self
            .index_a()
            .iter()
            .any(|&index| i32::from(index) >= count_a)
            || self
                .index_b()
                .iter()
                .any(|&index| i32::from(index) >= count_b)
        {
            self.clear();
        }
        &mut self.0
    }
}

/// Compute a circle-circle contact manifold in A's frame.
#[must_use]
pub fn collide_circles(a: &Circle, b: &Circle, transform_b_in_a: Transform) -> LocalManifold {
    ensure_runtime_initialized();
    unsafe {
        ffi::b2CollideCircles(
            &checked_circle(a),
            &checked_circle(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a capsule-circle contact manifold in A's frame.
#[must_use]
pub fn collide_capsule_and_circle(
    a: &Capsule,
    b: &Circle,
    transform_b_in_a: Transform,
) -> LocalManifold {
    ensure_runtime_initialized();
    unsafe {
        ffi::b2CollideCapsuleAndCircle(
            &checked_capsule(a),
            &checked_circle(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a segment-circle contact manifold in A's frame.
#[must_use]
pub fn collide_segment_and_circle(
    a: &Segment,
    b: &Circle,
    transform_b_in_a: Transform,
) -> LocalManifold {
    ensure_runtime_initialized();
    unsafe {
        ffi::b2CollideSegmentAndCircle(
            &checked_segment(a),
            &checked_circle(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a polygon-circle contact manifold in A's frame.
#[must_use]
pub fn collide_polygon_and_circle(
    a: &Polygon,
    b: &Circle,
    transform_b_in_a: Transform,
) -> LocalManifold {
    unsafe {
        ffi::b2CollidePolygonAndCircle(
            raw_polygon(a),
            &checked_circle(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a capsule-capsule contact manifold in A's frame.
#[must_use]
pub fn collide_capsules(a: &Capsule, b: &Capsule, transform_b_in_a: Transform) -> LocalManifold {
    ensure_runtime_initialized();
    assert_non_degenerate([a.center1, a.center2], "capsule");
    assert_non_degenerate([b.center1, b.center2], "capsule");
    unsafe {
        ffi::b2CollideCapsules(
            &checked_capsule(a),
            &checked_capsule(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a segment-capsule contact manifold in A's frame.
#[must_use]
pub fn collide_segment_and_capsule(
    a: &Segment,
    b: &Capsule,
    transform_b_in_a: Transform,
) -> LocalManifold {
    ensure_runtime_initialized();
    assert_non_degenerate([b.center1, b.center2], "capsule");
    assert_non_degenerate([a.point1, a.point2], "segment");
    unsafe {
        ffi::b2CollideSegmentAndCapsule(
            &checked_segment(a),
            &checked_capsule(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a polygon-capsule contact manifold in A's frame.
#[must_use]
pub fn collide_polygon_and_capsule(
    a: &Polygon,
    b: &Capsule,
    transform_b_in_a: Transform,
) -> LocalManifold {
    assert_non_degenerate([b.center1, b.center2], "capsule");
    unsafe {
        ffi::b2CollidePolygonAndCapsule(
            raw_polygon(a),
            &checked_capsule(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a polygon-polygon contact manifold in A's frame.
#[must_use]
pub fn collide_polygons(a: &Polygon, b: &Polygon, transform_b_in_a: Transform) -> LocalManifold {
    unsafe {
        ffi::b2CollidePolygons(
            raw_polygon(a),
            raw_polygon(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a segment-polygon contact manifold in A's frame.
#[must_use]
pub fn collide_segment_and_polygon(
    a: &Segment,
    b: &Polygon,
    transform_b_in_a: Transform,
) -> LocalManifold {
    assert_non_degenerate([a.point1, a.point2], "segment");
    unsafe {
        ffi::b2CollideSegmentAndPolygon(
            &checked_segment(a),
            raw_polygon(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a one-sided chain segment-circle contact manifold in A's frame.
#[must_use]
pub fn collide_chain_segment_and_circle(
    a: &ChainSegment,
    b: &Circle,
    transform_b_in_a: Transform,
) -> LocalManifold {
    ensure_runtime_initialized();
    unsafe {
        ffi::b2CollideChainSegmentAndCircle(
            &checked_chain_segment(a),
            &checked_circle(b),
            checked_transform(transform_b_in_a),
        )
    }
    .into()
}

/// Compute a one-sided chain segment-capsule contact manifold in A's frame.
#[must_use]
pub fn collide_chain_segment_and_capsule(
    a: &ChainSegment,
    b: &Capsule,
    transform_b_in_a: Transform,
    cache: &mut SimplexCache,
) -> LocalManifold {
    assert_non_degenerate([b.center1, b.center2], "capsule");
    ensure_runtime_initialized();
    unsafe {
        ffi::b2CollideChainSegmentAndCapsule(
            &checked_chain_segment(a),
            &checked_capsule(b),
            checked_transform(transform_b_in_a),
            cache.for_pair(2, 2),
        )
    }
    .into()
}

/// Compute a one-sided chain segment-polygon contact manifold in A's frame.
#[must_use]
pub fn collide_chain_segment_and_polygon(
    a: &ChainSegment,
    b: &Polygon,
    transform_b_in_a: Transform,
    cache: &mut SimplexCache,
) -> LocalManifold {
    let b = raw_polygon(b);
    unsafe {
        ffi::b2CollideChainSegmentAndPolygon(
            &checked_chain_segment(a),
            b,
            checked_transform(transform_b_in_a),
            cache.for_pair(2, b.count),
        )
    }
    .into()
}

/// Closest points and their fractions along each of two line segments.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SegmentDistanceResult {
    pub closest1: Vec2,
    pub closest2: Vec2,
    pub fraction1: f32,
    pub fraction2: f32,
    pub distance_squared: f32,
}

/// Compute the closest points on two segments, clamping to their endpoints.
#[must_use]
pub fn segment_distance(
    p1: impl Into<Vec2>,
    q1: impl Into<Vec2>,
    p2: impl Into<Vec2>,
    q2: impl Into<Vec2>,
) -> SegmentDistanceResult {
    let raw = unsafe {
        ffi::b2ComputeSegmentDistance(
            p1.into().into(),
            q1.into().into(),
            p2.into().into(),
            q2.into().into(),
        )
    };
    SegmentDistanceResult {
        closest1: raw.closest1.into(),
        closest2: raw.closest2.into(),
        fraction1: raw.fraction1,
        fraction2: raw.fraction2,
        distance_squared: raw.distanceSquared,
    }
}

/// Distance query between two proxies with B's pose expressed in A's local frame.
#[derive(Copy, Clone, Debug)]
pub struct DistanceInput {
    pub proxy_a: ShapeProxy,
    pub proxy_b: ShapeProxy,
    pub transform_b_in_a: Transform,
    pub use_radii: bool,
}

impl DistanceInput {
    #[must_use]
    pub const fn new(
        proxy_a: ShapeProxy,
        proxy_b: ShapeProxy,
        transform_b_in_a: Transform,
    ) -> Self {
        Self {
            proxy_a,
            proxy_b,
            transform_b_in_a,
            use_radii: false,
        }
    }

    #[must_use]
    pub const fn use_radii(mut self, use_radii: bool) -> Self {
        self.use_radii = use_radii;
        self
    }
}

/// Witness points and normal in A's frame. The distance is zero for overlapping shapes.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DistanceOutput {
    pub point_a: Vec2,
    pub point_b: Vec2,
    /// Points from A to B and is undefined at zero distance.
    pub normal: Vec2,
    pub distance: f32,
    pub iterations: i32,
    pub simplex_count: i32,
}

/// Compute closest points and update the supplied simplex cache.
#[must_use]
pub fn shape_distance(input: DistanceInput, cache: &mut SimplexCache) -> DistanceOutput {
    ensure_native_hooks_initialized();
    let raw = ffi::b2DistanceInput {
        proxyA: *raw_proxy(&input.proxy_a),
        proxyB: *raw_proxy(&input.proxy_b),
        transform: checked_transform(input.transform_b_in_a),
        useRadii: input.use_radii,
    };
    let cache = cache.for_pair(raw.proxyA.count, raw.proxyB.count);
    let result = unsafe { ffi::b2ComputeShapeDistance(&raw, cache, ptr::null_mut(), 0) };
    DistanceOutput {
        point_a: result.pointA.into(),
        point_b: result.pointB.into(),
        normal: result.normal.into(),
        distance: result.distance,
        iterations: result.iterations,
        simplex_count: result.simplexCount,
    }
}

/// Motion for a time-of-impact query. Start and end centers share the query's local frame.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Sweep {
    pub local_center: Vec2,
    pub start_center: Vec2,
    pub end_center: Vec2,
    pub start_rotation: Rot,
    pub end_rotation: Rot,
}

impl Sweep {
    #[must_use]
    pub fn new(
        local_center: impl Into<Vec2>,
        start_center: impl Into<Vec2>,
        end_center: impl Into<Vec2>,
        start_rotation: Rot,
        end_rotation: Rot,
    ) -> Self {
        Self {
            local_center: local_center.into(),
            start_center: start_center.into(),
            end_center: end_center.into(),
            start_rotation,
            end_rotation,
        }
    }

    /// Evaluate the shape transform at a fraction of the sweep.
    #[must_use]
    pub fn transform_at(self, fraction: f32) -> Transform {
        assert!(
            fraction.is_finite() && self.is_valid(),
            "invalid sweep or fraction"
        );
        unsafe { ffi::b2GetSweepTransform(&self.into_raw(), fraction) }.into()
    }

    fn is_valid(self) -> bool {
        self.local_center.is_finite()
            && self.start_center.is_finite()
            && self.end_center.is_finite()
            && self.start_rotation.is_valid()
            && self.end_rotation.is_valid()
    }

    fn into_raw(self) -> ffi::b2Sweep {
        ffi::b2Sweep {
            localCenter: self.local_center.into(),
            c1: self.start_center.into(),
            c2: self.end_center.into(),
            q1: self.start_rotation.into(),
            q2: self.end_rotation.into(),
        }
    }
}

/// Two moving proxies for a time-of-impact query.
#[derive(Copy, Clone, Debug)]
pub struct ToiInput {
    pub proxy_a: ShapeProxy,
    pub proxy_b: ShapeProxy,
    pub sweep_a: Sweep,
    pub sweep_b: Sweep,
    pub max_fraction: f32,
}

impl ToiInput {
    #[must_use]
    pub const fn new(
        proxy_a: ShapeProxy,
        proxy_b: ShapeProxy,
        sweep_a: Sweep,
        sweep_b: Sweep,
    ) -> Self {
        Self {
            proxy_a,
            proxy_b,
            sweep_a,
            sweep_b,
            max_fraction: 1.0,
        }
    }

    #[must_use]
    pub const fn max_fraction(mut self, max_fraction: f32) -> Self {
        self.max_fraction = max_fraction;
        self
    }
}

/// Outcome of the time-of-impact solver.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ToiState {
    #[default]
    Unknown,
    Failed,
    Overlapped,
    Hit,
    Separated,
}

/// Time of impact, with hit geometry in the common frame of the sweeps.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ToiOutput {
    pub state: ToiState,
    pub point: Vec2,
    pub normal: Vec2,
    pub fraction: f32,
}

/// Compute the upper bound on the fraction of the sweeps before the shapes penetrate.
#[must_use]
pub fn time_of_impact(input: ToiInput) -> ToiOutput {
    ensure_runtime_initialized();
    assert!(
        input.sweep_a.is_valid() && input.sweep_b.is_valid() && valid_fraction(input.max_fraction),
        "invalid time-of-impact input"
    );
    let raw = ffi::b2TOIInput {
        proxyA: *raw_proxy(&input.proxy_a),
        proxyB: *raw_proxy(&input.proxy_b),
        sweepA: input.sweep_a.into_raw(),
        sweepB: input.sweep_b.into_raw(),
        maxFraction: input.max_fraction,
    };
    let result = unsafe { ffi::b2ComputeTimeOfImpact(&raw) };
    let state = match result.state {
        ffi::b2TOIState_b2_toiStateFailed => ToiState::Failed,
        ffi::b2TOIState_b2_toiStateOverlapped => ToiState::Overlapped,
        ffi::b2TOIState_b2_toiStateHit => ToiState::Hit,
        ffi::b2TOIState_b2_toiStateSeparated => ToiState::Separated,
        _ => ToiState::Unknown,
    };
    ToiOutput {
        state,
        point: result.point.into(),
        normal: result.normal.into(),
        fraction: result.fraction,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::catch_unwind;

    #[test]
    fn collision_inputs_reject_invalid_geometry_and_transforms() {
        let circle = Circle::unit(1.0);
        let capsule = Capsule::new(Vec2::ZERO, Vec2::Y, 0.5);
        let degenerate_capsule = Capsule::new(Vec2::ZERO, Vec2::ZERO, 0.5);
        let degenerate_segment = Segment::new(Vec2::ZERO, Vec2::ZERO);
        let chain = ChainSegment::new([f32::NAN, 0.0], Vec2::X, -Vec2::X, Vec2::ZERO);
        let polygon = Polygon::square(1.0);
        let transform = Transform::IDENTITY;
        for result in [
            catch_unwind(|| collide_circles(&circle, &Circle::unit(-1.0), transform)),
            catch_unwind(|| {
                collide_circles(
                    &circle,
                    &circle,
                    Transform::new([f32::NAN, 0.0], Rot::IDENTITY),
                )
            }),
            catch_unwind(|| collide_capsules(&capsule, &degenerate_capsule, transform)),
            catch_unwind(|| collide_polygon_and_capsule(&polygon, &degenerate_capsule, transform)),
            catch_unwind(|| collide_segment_and_capsule(&degenerate_segment, &capsule, transform)),
            catch_unwind(|| collide_segment_and_polygon(&degenerate_segment, &polygon, transform)),
            catch_unwind(|| collide_chain_segment_and_circle(&chain, &circle, transform)),
        ] {
            assert!(result.is_err());
        }
    }

    #[test]
    fn casts_and_sweeps_reject_invalid_motion() {
        let circle = Circle::unit(1.0);
        let proxy = ShapeProxy::from_circle(&circle);
        let transform = Transform::new(Vec2::ZERO, Rot { c: 0.0, s: 0.0 });
        let shape = ShapeCastInput::new(proxy, Vec2::X);
        let pair = ShapeCastPairInput::new(proxy, proxy, Transform::IDENTITY, Vec2::X);
        assert!(catch_unwind(|| cast_shape_circle(&circle, shape.max_fraction(-1.0))).is_err());
        assert!(
            catch_unwind(|| cast_shape_circle(
                &circle,
                ShapeCastInput::new(proxy, [f32::INFINITY, 0.0])
            ))
            .is_err()
        );
        assert!(catch_unwind(|| cast_shape(pair.max_fraction(f32::NAN))).is_err());
        assert!(
            catch_unwind(|| cast_shape(ShapeCastPairInput::new(proxy, proxy, transform, Vec2::X)))
                .is_err()
        );
        assert!(
            catch_unwind(|| shape_distance(
                DistanceInput::new(proxy, proxy, transform),
                &mut SimplexCache::new()
            ))
            .is_err()
        );

        let sweep = Sweep::default();
        let bad_center = Sweep::new(
            [f32::INFINITY, 0.0],
            Vec2::ZERO,
            Vec2::ZERO,
            Rot::IDENTITY,
            Rot::IDENTITY,
        );
        let bad_rotation = Sweep::new(
            Vec2::ZERO,
            Vec2::ZERO,
            Vec2::ZERO,
            Rot::IDENTITY,
            transform.q,
        );
        assert!(catch_unwind(|| sweep.transform_at(f32::NAN)).is_err());
        assert!(catch_unwind(|| bad_center.transform_at(0.5)).is_err());
        assert!(
            catch_unwind(|| time_of_impact(ToiInput::new(proxy, proxy, sweep, bad_rotation)))
                .is_err()
        );
        assert!(
            catch_unwind(|| time_of_impact(
                ToiInput::new(proxy, proxy, sweep, sweep).max_fraction(-1.0)
            ))
            .is_err()
        );
    }

    #[test]
    fn cast_rays_against_each_geometry() {
        let circle = Circle::unit(1.0);
        let capsule = Capsule::new([0.0, -0.5], [0.0, 0.5], 1.0);
        let polygon = Polygon::square(1.0);
        let segment = Segment::new([0.0, 1.0], [0.0, -1.0]);
        let input = RayCastInput::new((-3.0, 0.0), [6.0, 0.0]);
        for output in [
            cast_ray_circle(&circle, input),
            cast_ray_capsule(&capsule, input),
            cast_ray_polygon(&polygon, input),
        ] {
            assert!(output.hit);
            assert_eq!(output.point, -Vec2::X);
            assert_eq!(output.normal, -Vec2::X);
            assert!((output.fraction - 1.0 / 3.0).abs() < 1.0e-6);
        }
        let output = cast_ray_segment(&segment, input, true);
        assert!(output.hit);
        assert_eq!(output.point, Vec2::ZERO);
        assert_eq!(output.normal, -Vec2::X);
        assert_eq!(output.fraction, 0.5);
        let back = RayCastInput::new([3.0, 0.0], [-6.0, 0.0]);
        assert!(!cast_ray_segment(&segment, back, true).hit);
        assert!(cast_ray_segment(&segment, back, false).hit);
        assert!(!cast_ray_circle(&circle, input.max_fraction(0.25)).hit);
        let inside = cast_ray_circle(&circle, RayCastInput::new(Vec2::ZERO, [6.0, 0.0]));
        assert!(inside.hit);
        assert_eq!(inside.fraction, 0.0);
        assert_eq!(inside.normal, Vec2::ZERO);
    }

    #[test]
    fn cast_shapes_against_each_geometry_and_as_a_pair() {
        let input = ShapeCastInput::new(
            ShapeProxy::from_circle(&Circle::new([-3.0, 0.0], 0.5)),
            [6.0, 0.0],
        );
        let circle = Circle::unit(1.0);
        let capsule = Capsule::new([0.0, -0.5], [0.0, 0.5], 1.0);
        let polygon = Polygon::square(1.0);
        let pair = ShapeCastPairInput::new(
            ShapeProxy::from_circle(&circle),
            ShapeProxy::from_circle(&Circle::unit(0.5)),
            Transform::new([-3.0, 0.0], Rot::IDENTITY),
            [6.0, 0.0],
        );
        for output in [
            cast_shape_circle(&circle, input),
            cast_shape_capsule(&capsule, input),
            cast_shape_polygon(&polygon, input),
            cast_shape(pair),
        ] {
            assert!(output.hit);
            assert!((output.point + Vec2::X).length() < 1.0e-6);
            assert!((output.normal + Vec2::X).length() < 1.0e-6);
            assert!((output.fraction - 0.25).abs() < 0.002);
            assert!(output.iterations > 0);
        }
        let segment = Segment::new([0.0, -1.0], [0.0, 1.0]);
        let output = cast_shape_segment(&segment, input);
        assert!(output.hit);
        assert!((output.fraction - 2.5 / 6.0).abs() < 0.002);
        assert!(!cast_shape(pair.max_fraction(0.2)).hit);
        let touching = ShapeCastPairInput {
            transform_b_in_a: Transform::new([-1.495, 0.0], Rot::IDENTITY),
            ..pair
        };
        assert_eq!(cast_shape(touching).fraction, 0.0);
        let initially_inside = ShapeCastPairInput {
            transform_b_in_a: Transform::IDENTITY,
            ..pair
        };
        let overlap = cast_shape(initially_inside);
        assert!(overlap.hit);
        assert_eq!(overlap.fraction, 0.0);
        assert_eq!(overlap.normal, Vec2::ZERO);
        let allowed = cast_shape(touching.can_encroach(true));
        assert!(allowed.hit && allowed.fraction > 0.0);
    }

    #[test]
    fn collide_every_pair_returns_a_manifold_in_frame_a() {
        let circle = Circle::unit(0.5);
        let capsule = Capsule::new([-0.25, 0.0], [0.25, 0.0], 0.5);
        let polygon = Polygon::square(0.5);
        let segment = Segment::new([1.0, 0.0], [-1.0, 0.0]);
        let chain = ChainSegment::new([2.0, 0.0], segment.point1, segment.point2, [-2.0, 0.0]);
        let xf = |y| Transform::new([0.0, y], Rot::IDENTITY);
        let mut capsule_cache = SimplexCache::new();
        let mut polygon_cache = SimplexCache::new();
        for manifold in [
            collide_circles(&circle, &circle, xf(0.75)),
            collide_capsule_and_circle(&capsule, &circle, xf(0.75)),
            collide_segment_and_circle(&segment, &circle, xf(0.25)),
            collide_polygon_and_circle(&polygon, &circle, xf(0.75)),
            collide_capsules(&capsule, &capsule, xf(0.75)),
            collide_segment_and_capsule(&segment, &capsule, xf(0.25)),
            collide_polygon_and_capsule(&polygon, &capsule, xf(0.75)),
            collide_polygons(&polygon, &polygon, xf(0.75)),
            collide_segment_and_polygon(&segment, &polygon, xf(0.25)),
            collide_chain_segment_and_circle(&chain, &circle, xf(0.25)),
            collide_chain_segment_and_capsule(&chain, &capsule, xf(0.25), &mut capsule_cache),
            collide_chain_segment_and_polygon(&chain, &polygon, xf(0.25), &mut polygon_cache),
        ] {
            assert!(!manifold.points().is_empty());
            assert_eq!(manifold.normal, Vec2::Y);
            assert!(manifold.points().iter().all(|point| {
                (point.separation + 0.25).abs() < 1.0e-6 && point.point.is_finite()
            }));
        }
        assert!(
            collide_circles(&circle, &circle, xf(2.0))
                .points()
                .is_empty()
        );
        assert!(
            collide_chain_segment_and_circle(&chain, &circle, xf(-0.25))
                .points()
                .is_empty()
        );
        assert!(capsule_cache.count() > 0 && polygon_cache.count() > 0);
    }

    #[test]
    fn distances_and_cache_reuse() {
        let segment = segment_distance([0.0, 0.0], [2.0, 0.0], [1.0, 2.0], [1.0, 4.0]);
        assert_eq!(segment.closest1, Vec2::X);
        assert_eq!(segment.closest2, Vec2::new(1.0, 2.0));
        assert_eq!(segment.fraction1, 0.5);
        assert_eq!(segment.fraction2, 0.0);
        assert_eq!(segment.distance_squared, 4.0);

        let circle = ShapeProxy::from_circle(&Circle::unit(1.0));
        let square = ShapeProxy::from_polygon(&Polygon::square(1.0));
        let input = DistanceInput::new(circle, square, Transform::new([4.0, 0.25], Rot::IDENTITY));
        let mut cache = SimplexCache::new();
        let core = shape_distance(input, &mut cache);
        assert_eq!(cache.count(), 2);
        assert!(cache.index_b().iter().any(|&index| index > 0));
        assert_eq!(core.distance, 3.0);
        let surface = shape_distance(input.use_radii(true), &mut cache);
        assert_eq!(surface.point_a, Vec2::X);
        assert_eq!(surface.point_b, Vec2::new(3.0, 0.0));
        assert_eq!(surface.distance, 2.0);
        assert_eq!(surface.normal, Vec2::X);

        let smaller = shape_distance(
            DistanceInput {
                proxy_b: circle,
                ..input
            },
            &mut cache,
        );
        assert_eq!(smaller.distance, Vec2::new(4.0, 0.25).length());
        assert_eq!(cache.index_b(), [0]);
        cache.clear();
        assert_eq!(cache.count(), 0);
    }

    #[test]
    fn time_of_impact_reports_hit_separation_and_initial_overlap() {
        let proxy = ShapeProxy::from_circle(&Circle::unit(0.5));
        let sweep_a = Sweep::default();
        let sweep_b = Sweep::new(
            Vec2::ZERO,
            [4.0, 0.0],
            [-2.0, 0.0],
            Rot::IDENTITY,
            Rot::IDENTITY,
        );
        assert_eq!(sweep_b.transform_at(0.5).p, Vec2::X);
        let input = ToiInput::new(proxy, proxy, sweep_a, sweep_b);
        let hit = time_of_impact(input);
        assert_eq!(hit.state, ToiState::Hit);
        assert!((hit.fraction - 0.5).abs() < 0.002);
        assert!((hit.point.x - 0.5).abs() < 0.01);
        assert_eq!(hit.normal, Vec2::X);

        let miss = time_of_impact(input.max_fraction(0.25));
        assert_eq!(miss.state, ToiState::Separated);
        assert_eq!(miss.fraction, 0.25);
        let overlap = time_of_impact(ToiInput::new(proxy, proxy, sweep_a, sweep_a));
        assert_eq!(overlap.state, ToiState::Overlapped);
        assert_eq!(overlap.fraction, 0.0);
    }
}
