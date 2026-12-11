//! Pure 2D geometric shape primitives (`Circle`, `Capsule`, `Segment`, `Polygon`, `ChainSegment`,
//! `Hull`, `ShapeProxy`).

use boxdd_sys::ffi;

use crate::core::global::{ensure_native_hooks_initialized, ensure_runtime_initialized};
use crate::error::{Error, Result};
use crate::math::{Aabb, Rot, Transform, Vec2, WorldTransform, is_non_negative};
use crate::tuning::MassData;

/// Maximum number of vertices in a Box2D convex [`Polygon`], [`Hull`], or [`ShapeProxy`].
pub const MAX_POLYGON_VERTICES: usize = ffi::B2_MAX_POLYGON_VERTICES as usize;

/// Solid circle in body-local coordinates.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Circle {
    pub center: Vec2,
    pub radius: f32,
}

impl Circle {
    #[inline]
    #[must_use]
    pub fn new(center: impl Into<Vec2>, radius: f32) -> Self {
        Self {
            center: center.into(),
            radius,
        }
    }

    #[inline]
    #[must_use]
    pub fn unit(radius: f32) -> Self {
        Self::new(Vec2::ZERO, radius)
    }

    #[inline]
    #[must_use]
    pub fn test_point(&self, local_point: impl Into<Vec2>) -> bool {
        let local_point = local_point.into();
        assert!(
            self.is_valid() && local_point.is_finite(),
            "invalid circle or point"
        );
        let raw = ffi::b2Circle::from(*self);
        unsafe { ffi::b2PointInCircle(&raw, local_point.into()) }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        assert!(
            self.is_valid() && transform.is_valid(),
            "invalid circle or transform"
        );
        ensure_runtime_initialized();
        let raw = ffi::b2Circle::from(*self);
        Aabb::from(unsafe { ffi::b2ComputeCircleBounds(&raw, transform.into()) })
    }

    /// Compute mass properties. Panics if the input or derived properties are invalid.
    #[must_use]
    pub fn compute_mass(&self, density: f32) -> MassData {
        self.try_mass(density)
            .expect("invalid circle mass properties")
    }

    pub(crate) fn is_valid(self) -> bool {
        self.center.is_finite() && is_non_negative(self.radius)
    }

    pub(super) fn try_mass(self, density: f32) -> Option<MassData> {
        if !self.is_valid() || !is_non_negative(density) {
            return None;
        }
        let raw = ffi::b2Circle::from(self);
        let mass = MassData::from(unsafe { ffi::b2ComputeCircleMass(&raw, density) });
        mass.is_valid().then_some(mass)
    }
}

impl From<ffi::b2Circle> for Circle {
    #[inline]
    fn from(raw: ffi::b2Circle) -> Self {
        Self {
            center: Vec2::from(raw.center),
            radius: raw.radius,
        }
    }
}

impl From<Circle> for ffi::b2Circle {
    #[inline]
    fn from(c: Circle) -> Self {
        Self {
            center: c.center.into(),
            radius: c.radius,
        }
    }
}

/// Solid capsule (swept circle between two local centers).
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Capsule {
    pub center1: Vec2,
    pub center2: Vec2,
    pub radius: f32,
}

impl Capsule {
    #[inline]
    #[must_use]
    pub fn new(center1: impl Into<Vec2>, center2: impl Into<Vec2>, radius: f32) -> Self {
        Self {
            center1: center1.into(),
            center2: center2.into(),
            radius,
        }
    }

    #[inline]
    #[must_use]
    pub fn test_point(&self, local_point: impl Into<Vec2>) -> bool {
        let local_point = local_point.into();
        assert!(
            self.is_valid() && local_point.is_finite(),
            "invalid capsule or point"
        );
        let raw = ffi::b2Capsule::from(*self);
        unsafe { ffi::b2PointInCapsule(&raw, local_point.into()) }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        assert!(
            self.is_valid() && transform.is_valid(),
            "invalid capsule or transform"
        );
        ensure_runtime_initialized();
        let raw = ffi::b2Capsule::from(*self);
        Aabb::from(unsafe { ffi::b2ComputeCapsuleBounds(&raw, transform.into()) })
    }

    /// Compute mass properties. Panics if the input or derived properties are invalid.
    #[must_use]
    pub fn compute_mass(&self, density: f32) -> MassData {
        self.try_mass(density)
            .expect("invalid capsule mass properties")
    }

    pub(crate) fn is_valid(self) -> bool {
        self.center1.is_finite() && self.center2.is_finite() && is_non_negative(self.radius)
    }

    pub(super) fn try_mass(self, density: f32) -> Option<MassData> {
        if !self.is_valid() || !is_non_negative(density) {
            return None;
        }
        let raw = ffi::b2Capsule::from(self);
        let mass = MassData::from(unsafe { ffi::b2ComputeCapsuleMass(&raw, density) });
        mass.is_valid().then_some(mass)
    }
}

impl From<ffi::b2Capsule> for Capsule {
    #[inline]
    fn from(raw: ffi::b2Capsule) -> Self {
        Self {
            center1: Vec2::from(raw.center1),
            center2: Vec2::from(raw.center2),
            radius: raw.radius,
        }
    }
}

impl From<Capsule> for ffi::b2Capsule {
    #[inline]
    fn from(c: Capsule) -> Self {
        Self {
            center1: c.center1.into(),
            center2: c.center2.into(),
            radius: c.radius,
        }
    }
}

/// Two-sided line segment in body-local coordinates.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Segment {
    pub point1: Vec2,
    pub point2: Vec2,
}

impl Segment {
    #[inline]
    #[must_use]
    pub fn new(point1: impl Into<Vec2>, point2: impl Into<Vec2>) -> Self {
        Self {
            point1: point1.into(),
            point2: point2.into(),
        }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        assert!(
            self.is_valid() && transform.is_valid(),
            "invalid segment or transform"
        );
        ensure_runtime_initialized();
        let raw = ffi::b2Segment::from(*self);
        Aabb::from(unsafe { ffi::b2ComputeSegmentBounds(&raw, transform.into()) })
    }

    pub(crate) fn is_valid(self) -> bool {
        self.point1.is_finite() && self.point2.is_finite()
    }
}

impl From<ffi::b2Segment> for Segment {
    #[inline]
    fn from(raw: ffi::b2Segment) -> Self {
        Self {
            point1: Vec2::from(raw.point1),
            point2: Vec2::from(raw.point2),
        }
    }
}

impl From<Segment> for ffi::b2Segment {
    #[inline]
    fn from(s: Segment) -> Self {
        Self {
            point1: s.point1.into(),
            point2: s.point2.into(),
        }
    }
}

/// One-sided segment with ghost vertices for smooth chain collision.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ChainSegment {
    pub ghost1: Vec2,
    pub segment: Segment,
    pub ghost2: Vec2,
    pub(crate) chain_id: i32,
}

impl ChainSegment {
    #[inline]
    #[must_use]
    pub fn new(
        ghost1: impl Into<Vec2>,
        point1: impl Into<Vec2>,
        point2: impl Into<Vec2>,
        ghost2: impl Into<Vec2>,
    ) -> Self {
        Self {
            ghost1: ghost1.into(),
            segment: Segment::new(point1, point2),
            ghost2: ghost2.into(),
            chain_id: ffi::B2_NULL_INDEX,
        }
    }
}

impl From<ffi::b2ChainSegment> for ChainSegment {
    #[inline]
    fn from(raw: ffi::b2ChainSegment) -> Self {
        Self {
            ghost1: Vec2::from(raw.ghost1),
            segment: Segment::from(raw.segment),
            ghost2: Vec2::from(raw.ghost2),
            chain_id: raw.chainId,
        }
    }
}

impl From<ChainSegment> for ffi::b2ChainSegment {
    #[inline]
    fn from(s: ChainSegment) -> Self {
        Self {
            ghost1: s.ghost1.into(),
            segment: s.segment.into(),
            ghost2: s.ghost2.into(),
            chainId: s.chain_id,
        }
    }
}

/// Convex hull of up to [`MAX_POLYGON_VERTICES`] points computed by Box2D.
#[derive(Copy, Clone, Debug)]
pub struct Hull {
    raw: ffi::b2Hull,
}

impl Hull {
    /// Compute the convex hull of `points` (must yield 3..=8 valid vertices).
    pub fn compute(points: &[Vec2]) -> Result<Self> {
        ensure_runtime_initialized();
        if !(3..=MAX_POLYGON_VERTICES).contains(&points.len()) {
            return Err(Error::invalid_argument(
                "Hull::compute",
                "point count must be in 3..=8",
            ));
        }
        if points.iter().any(|p| !p.is_finite()) {
            return Err(Error::invalid_argument(
                "Hull::compute",
                "points must be finite",
            ));
        }
        let raw_pts = Vec2::as_ffi_slice(points);
        let raw = unsafe { ffi::b2ComputeHull(raw_pts.as_ptr(), raw_pts.len() as i32) };
        if raw.count < 3 || !unsafe { ffi::b2ValidateHull(&raw) } {
            return Err(Error::invalid_argument(
                "Hull::compute",
                "points do not form a valid convex hull",
            ));
        }
        Ok(Self { raw })
    }

    #[inline]
    #[must_use]
    pub fn points(&self) -> &[Vec2] {
        Vec2::from_ffi_slice(&self.raw.points[..self.len()])
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.raw.count.max(0) as usize
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    #[must_use]
    pub fn validate(&self) -> bool {
        unsafe { ffi::b2ValidateHull(&self.raw) }
    }

    #[inline]
    pub(crate) const fn as_raw(&self) -> &ffi::b2Hull {
        &self.raw
    }
}

/// Solid convex polygon (up to [`MAX_POLYGON_VERTICES`] vertices) with optional skin radius.
#[derive(Copy, Clone, Debug)]
pub struct Polygon {
    raw: ffi::b2Polygon,
}

impl Polygon {
    /// Axis-aligned box centered at the local origin with half-extents `(half_width, half_height)`.
    #[inline]
    #[must_use]
    pub fn box_(half_width: f32, half_height: f32) -> Self {
        Self::try_box(half_width, half_height).expect("invalid box geometry")
    }

    /// Try to construct an axis-aligned box from its half-extents.
    pub fn try_box(half_width: f32, half_height: f32) -> Result<Self> {
        Self::try_rounded_box(half_width, half_height, 0.0)
    }

    /// Square centered at the local origin with half-extent `half_extent`.
    #[inline]
    #[must_use]
    pub fn square(half_extent: f32) -> Self {
        Self::try_square(half_extent).expect("invalid square geometry")
    }

    /// Try to construct a square from its half-extent.
    pub fn try_square(half_extent: f32) -> Result<Self> {
        Self::try_box(half_extent, half_extent)
    }

    /// Rounded box centered at the local origin.
    ///
    /// # Panics
    /// Panics if the dimensions, radius, or derived polygon geometry are invalid.
    #[inline]
    #[must_use]
    pub fn rounded_box(half_width: f32, half_height: f32, radius: f32) -> Self {
        Self::try_rounded_box(half_width, half_height, radius)
            .expect("invalid rounded box geometry")
    }

    /// Try to construct a rounded box from its half-extents and radius.
    pub fn try_rounded_box(half_width: f32, half_height: f32, radius: f32) -> Result<Self> {
        const OPERATION: &str = "Polygon::try_rounded_box";
        check_box_dimensions(half_width, half_height, radius, OPERATION)?;
        ensure_native_hooks_initialized();
        let raw = unsafe { ffi::b2MakeRoundedBox(half_width, half_height, radius) };
        Self::checked(raw, OPERATION)
    }

    /// Box offset by `(center, rotation)`.
    #[inline]
    #[must_use]
    pub fn offset_box(
        half_width: f32,
        half_height: f32,
        center: impl Into<Vec2>,
        rotation: Rot,
    ) -> Self {
        Self::try_offset_box(half_width, half_height, center, rotation)
            .expect("invalid offset box geometry")
    }

    /// Try to construct a box at the given local center and rotation.
    pub fn try_offset_box(
        half_width: f32,
        half_height: f32,
        center: impl Into<Vec2>,
        rotation: Rot,
    ) -> Result<Self> {
        Self::try_offset_rounded_box(half_width, half_height, center, rotation, 0.0)
    }

    /// Rounded box offset by `(center, rotation)`.
    ///
    /// # Panics
    /// Panics if the dimensions, transform, radius, or derived polygon geometry are invalid.
    #[inline]
    #[must_use]
    pub fn offset_rounded_box(
        half_width: f32,
        half_height: f32,
        center: impl Into<Vec2>,
        rotation: Rot,
        radius: f32,
    ) -> Self {
        Self::try_offset_rounded_box(half_width, half_height, center, rotation, radius)
            .expect("invalid offset rounded box geometry")
    }

    /// Try to construct a rounded box at the given local center and rotation.
    pub fn try_offset_rounded_box(
        half_width: f32,
        half_height: f32,
        center: impl Into<Vec2>,
        rotation: Rot,
        radius: f32,
    ) -> Result<Self> {
        const OPERATION: &str = "Polygon::try_offset_rounded_box";
        check_box_dimensions(half_width, half_height, radius, OPERATION)?;
        let center = center.into();
        if !center.is_finite() || !rotation.is_finite() {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid box center or rotation",
            ));
        }
        ensure_native_hooks_initialized();
        let raw = unsafe {
            ffi::b2MakeOffsetRoundedBox(
                half_width,
                half_height,
                center.into(),
                rotation.normalize().into(),
                radius,
            )
        };
        Self::checked(raw, OPERATION)
    }

    /// Build a convex polygon directly from a validated [`Hull`] with optional rounding `radius`.
    pub fn from_hull(hull: &Hull, radius: f32) -> Result<Self> {
        const OPERATION: &str = "Polygon::from_hull";
        if !is_non_negative(radius) || !valid_polygon_edges_and_area(hull.points()) {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid hull geometry or radius",
            ));
        }
        Self::checked(
            unsafe { ffi::b2MakePolygon(hull.as_raw(), radius) },
            OPERATION,
        )
    }

    /// Build a convex polygon from arbitrary local points by computing their convex hull.
    pub fn from_points(points: &[Vec2], radius: f32) -> Result<Self> {
        let hull = Hull::compute(points)?;
        Self::from_hull(&hull, radius)
    }

    /// Build an offset and rotated convex polygon from a [`Hull`].
    pub fn from_offset_hull(
        hull: &Hull,
        position: impl Into<Vec2>,
        rotation: Rot,
        radius: f32,
    ) -> Result<Self> {
        const OPERATION: &str = "Polygon::from_offset_hull";
        let position = position.into();
        if !position.is_finite() || !rotation.is_finite() || !is_non_negative(radius) {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid position, rotation, or radius",
            ));
        }
        let rot = rotation.normalize();
        let transform = Transform::new(position, rot);
        let mut vertices = [Vec2::ZERO; MAX_POLYGON_VERTICES];
        for (vertex, &point) in vertices.iter_mut().zip(hull.points()) {
            *vertex = transform.transform_point(point);
        }
        // The native constructor asserts on collapsed edges or area after transforming.
        if !valid_polygon_edges_and_area(&vertices[..hull.len()]) {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid offset hull geometry",
            ));
        }
        let raw = unsafe {
            ffi::b2MakeOffsetRoundedPolygon(hull.as_raw(), position.into(), rot.into(), radius)
        };
        Self::checked(raw, OPERATION)
    }

    /// Return a transformed copy of this polygon.
    #[inline]
    #[must_use]
    pub fn transformed(&self, transform: Transform) -> Self {
        self.try_transformed(transform)
            .expect("invalid transformed polygon geometry")
    }

    /// Try to transform this polygon, rejecting collapsed edges or invalid geometry.
    pub fn try_transformed(&self, transform: Transform) -> Result<Self> {
        const OPERATION: &str = "Polygon::try_transformed";
        if !transform.p.is_finite() || !transform.q.is_finite() {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid polygon transform",
            ));
        }
        let transform = Transform::new(transform.p, transform.q.normalize());
        let raw = unsafe { ffi::b2TransformPolygon(transform.into(), &self.raw) };
        Self::checked(raw, OPERATION)
    }

    #[inline]
    #[must_use]
    pub fn vertices(&self) -> &[Vec2] {
        let n = self.raw.count.clamp(0, MAX_POLYGON_VERTICES as i32) as usize;
        Vec2::from_ffi_slice(&self.raw.vertices[..n])
    }

    #[inline]
    #[must_use]
    pub fn normals(&self) -> &[Vec2] {
        let n = self.raw.count.clamp(0, MAX_POLYGON_VERTICES as i32) as usize;
        Vec2::from_ffi_slice(&self.raw.normals[..n])
    }

    #[inline]
    #[must_use]
    pub fn centroid(&self) -> Vec2 {
        Vec2::from(self.raw.centroid)
    }

    #[inline]
    #[must_use]
    pub const fn radius(&self) -> f32 {
        self.raw.radius
    }

    #[inline]
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.raw.count.max(0) as usize
    }

    #[inline]
    #[must_use]
    pub fn test_point(&self, local_point: impl Into<Vec2>) -> bool {
        let local_point = local_point.into();
        assert!(local_point.is_finite(), "invalid polygon test point");
        ensure_native_hooks_initialized();
        unsafe { ffi::b2PointInPolygon(&self.raw, local_point.into()) }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        assert!(transform.is_valid(), "invalid polygon transform");
        ensure_runtime_initialized();
        Aabb::from(unsafe { ffi::b2ComputePolygonBounds(&self.raw, transform.into()) })
    }

    /// Compute mass properties. Panics if the input or derived properties are invalid.
    #[must_use]
    pub fn compute_mass(&self, density: f32) -> MassData {
        self.try_mass(density)
            .expect("invalid polygon mass properties")
    }

    /// Mirror Box2D's f32 triangle fan so derived inertia can be checked before the native assertion.
    pub(super) fn try_mass(&self, density: f32) -> Option<MassData> {
        if !is_non_negative(density) || !self.is_valid() {
            return None;
        }
        let expanded;
        let vertices = if self.radius() > 0.0 {
            expanded = self.expanded_vertices();
            &expanded[..self.vertex_count()]
        } else {
            self.vertices()
        };
        let origin = vertices[0];
        let mut area = 0.0;
        let mut center = Vec2::ZERO;
        let mut inertia = 0.0;
        const ONE_THIRD: f32 = 1.0 / 3.0;
        for pair in vertices[1..].windows(2) {
            let first = pair[0] - origin;
            let second = pair[1] - origin;
            let cross = first.cross(second);
            let triangle_area = 0.5 * cross;
            area += triangle_area;
            center += (first + second) * (triangle_area * ONE_THIRD);
            let integral_x = first.x * first.x + second.x * first.x + second.x * second.x;
            let integral_y = first.y * first.y + second.y * first.y + second.y * second.y;
            inertia += (0.25 * ONE_THIRD * cross) * (integral_x + integral_y);
        }
        center *= area.recip();
        let mass = density * area;
        let mass_data = MassData::new(
            mass,
            origin + center,
            density * inertia - mass * center.length_squared(),
        );
        mass_data.is_valid().then_some(mass_data)
    }

    fn checked(raw: ffi::b2Polygon, operation: &'static str) -> Result<Self> {
        let polygon = Self { raw };
        if !polygon.is_valid() {
            return Err(Error::invalid_argument(
                operation,
                "invalid polygon geometry",
            ));
        }
        Ok(polygon)
    }

    pub(crate) fn is_valid(&self) -> bool {
        (3..=MAX_POLYGON_VERTICES).contains(&self.vertex_count())
            && is_non_negative(self.radius())
            && self.centroid().is_finite()
            && self.normals().iter().all(|normal| normal.is_finite())
            && valid_polygon_edges_and_area(self.vertices())
            && (self.radius() == 0.0
                || valid_polygon_edges_and_area(&self.expanded_vertices()[..self.vertex_count()]))
    }

    /// Box2D approximates rounded mass by expanding vertices along the normal bisectors.
    fn expanded_vertices(&self) -> [Vec2; MAX_POLYGON_VERTICES] {
        let offset = 1.412 * self.radius();
        let vertices = self.vertices();
        let normals = self.normals();
        let mut expanded = [Vec2::ZERO; MAX_POLYGON_VERTICES];
        let mut previous = normals[normals.len() - 1];
        for ((&vertex, &normal), output) in vertices.iter().zip(normals).zip(&mut expanded) {
            let mid = previous + normal;
            let length_squared = mid.length_squared();
            let unit = if length_squared > 1000.0 * f32::MIN_POSITIVE {
                mid * length_squared.sqrt().recip()
            } else {
                Vec2::ZERO
            };
            *output = vertex + unit * offset;
            previous = normal;
        }
        expanded
    }

    #[inline]
    pub(crate) const fn from_raw(raw: ffi::b2Polygon) -> Self {
        Self { raw }
    }

    #[inline]
    pub(crate) const fn as_raw(&self) -> &ffi::b2Polygon {
        &self.raw
    }
}

fn check_box_dimensions(
    width: f32,
    height: f32,
    radius: f32,
    operation: &'static str,
) -> Result<()> {
    if width.is_finite()
        && width > 0.0
        && height.is_finite()
        && height > 0.0
        && is_non_negative(radius)
    {
        Ok(())
    } else {
        Err(Error::invalid_argument(
            operation,
            "invalid box half-extents or radius",
        ))
    }
}

fn valid_polygon_edges_and_area(vertices: &[Vec2]) -> bool {
    if vertices.len() < 3 || vertices.iter().any(|vertex| !vertex.is_finite()) {
        return false;
    }
    let edges = vertices.iter().zip(vertices.iter().cycle().skip(1));
    if !edges
        .map(|(&a, &b)| (b - a).length_squared())
        .all(|length_squared| {
            length_squared.is_finite() && length_squared > f32::EPSILON * f32::EPSILON
        })
    {
        return false;
    }

    // Use the same f32 triangle fan and minimum area as Box2D's centroid and mass routines.
    let origin = vertices[0];
    let area: f32 = vertices[1..]
        .windows(2)
        .map(|pair| 0.5 * (pair[0] - origin).cross(pair[1] - origin))
        .sum();
    area.is_finite() && area > f32::EPSILON
}

impl From<Polygon> for ffi::b2Polygon {
    #[inline]
    fn from(p: Polygon) -> Self {
        p.raw
    }
}

/// Point-cloud distance/cast proxy (1..=8 points + optional radius).
#[derive(Copy, Clone, Debug)]
pub struct ShapeProxy {
    raw: ffi::b2ShapeProxy,
}

impl ShapeProxy {
    pub fn new(points: &[Vec2], radius: f32) -> Result<Self> {
        Self::with_points(points, radius, |point| point, "ShapeProxy::new")
    }

    fn with_points(
        points: &[Vec2],
        radius: f32,
        transform: impl Fn(Vec2) -> Vec2,
        operation: &'static str,
    ) -> Result<Self> {
        if points.is_empty() || points.len() > MAX_POLYGON_VERTICES {
            return Err(Error::invalid_argument(
                operation,
                "point count must be in 1..=8",
            ));
        }
        if !is_non_negative(radius) {
            return Err(Error::invalid_argument(
                operation,
                "radius must be finite and non-negative",
            ));
        }
        let mut raw = ffi::b2ShapeProxy {
            points: [ffi::b2Vec2 { x: 0.0, y: 0.0 }; MAX_POLYGON_VERTICES],
            count: points.len() as i32,
            radius,
        };
        for (dst, &point) in raw.points.iter_mut().zip(points) {
            let point = transform(point);
            if !point.is_finite() {
                return Err(Error::invalid_argument(
                    operation,
                    "proxy points must be finite",
                ));
            }
            *dst = point.into();
        }
        Ok(Self { raw })
    }

    pub fn offset(
        points: &[Vec2],
        radius: f32,
        position: impl Into<Vec2>,
        rotation: Rot,
    ) -> Result<Self> {
        const OPERATION: &str = "ShapeProxy::offset";
        let position = position.into();
        if !position.is_finite() || !rotation.is_finite() {
            return Err(Error::invalid_argument(
                OPERATION,
                "position and rotation must be finite",
            ));
        }
        let transform = Transform::new(position, rotation.normalize());
        Self::with_points(
            points,
            radius,
            |point| transform.transform_point(point),
            OPERATION,
        )
    }

    #[inline]
    #[must_use]
    pub fn from_circle(circle: &Circle) -> Self {
        Self::new(&[circle.center], circle.radius).expect("valid circle proxy")
    }

    #[inline]
    #[must_use]
    pub fn from_capsule(capsule: &Capsule) -> Self {
        Self::new(&[capsule.center1, capsule.center2], capsule.radius).expect("valid capsule proxy")
    }

    #[inline]
    #[must_use]
    pub fn from_segment(segment: &Segment) -> Self {
        Self::new(&[segment.point1, segment.point2], 0.0).expect("valid segment proxy")
    }

    #[inline]
    #[must_use]
    pub fn from_polygon(polygon: &Polygon) -> Self {
        Self::new(polygon.vertices(), polygon.radius()).expect("valid polygon proxy")
    }

    #[inline]
    #[must_use]
    pub fn points(&self) -> &[Vec2] {
        Vec2::from_ffi_slice(&self.raw.points[..self.raw.count as usize])
    }

    #[inline]
    #[must_use]
    pub const fn radius(&self) -> f32 {
        self.raw.radius
    }

    #[inline]
    pub(crate) const fn as_raw(&self) -> &ffi::b2ShapeProxy {
        &self.raw
    }
}

impl From<ShapeProxy> for ffi::b2ShapeProxy {
    #[inline]
    fn from(p: ShapeProxy) -> Self {
        p.raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxies_preserve_active_points_and_zero_the_unused_tail() {
        let polygon = Polygon::square(0.5);
        let proxy = ShapeProxy::from_polygon(&polygon);
        assert_eq!(proxy.points(), polygon.vertices());

        let offset =
            ShapeProxy::offset(&[Vec2::X], 0.25, [3.0, 2.0], Rot::from_cos_sin(0.0, 1.0e30))
                .unwrap();
        assert_eq!(offset.points(), &[Vec2::new(3.0, 3.0)]);
        assert_eq!(offset.radius(), 0.25);
        for proxy in [proxy, offset, ShapeProxy::new(&[Vec2::Y], 0.0).unwrap()] {
            let raw = ffi::b2ShapeProxy::from(proxy);
            assert!(
                raw.points[raw.count as usize..]
                    .iter()
                    .all(|p| p.x == 0.0 && p.y == 0.0)
            );
        }
    }

    #[test]
    fn polygon_rejects_degenerate_derived_geometry() {
        let hull = Hull::compute(&[Vec2::ZERO, Vec2::X, Vec2::Y]).unwrap();
        assert!(matches!(
            Polygon::from_offset_hull(&hull, [1.0e9, 1.0e9], Rot::IDENTITY, 0.0),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            Polygon::from_hull(&hull, f32::MAX),
            Err(Error::InvalidArgument { .. })
        ));
    }
}
