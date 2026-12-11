//! Pure 2D geometric shape primitives (`Circle`, `Capsule`, `Segment`, `Polygon`, `ChainSegment`,
//! `Hull`, `ShapeProxy`).

use boxdd_sys::ffi;

use crate::error::{Error, Result};
use crate::math::{Aabb, Rot, Transform, Vec2, WorldTransform};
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
        let raw = ffi::b2Circle::from(*self);
        unsafe { ffi::b2PointInCircle(&raw, local_point.into().into()) }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        let raw = ffi::b2Circle::from(*self);
        Aabb::from(unsafe { ffi::b2ComputeCircleBounds(&raw, transform.into()) })
    }

    #[inline]
    #[must_use]
    pub fn compute_mass(&self, density: f32) -> MassData {
        let raw = ffi::b2Circle::from(*self);
        MassData::from(unsafe { ffi::b2ComputeCircleMass(&raw, density) })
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
        let raw = ffi::b2Capsule::from(*self);
        unsafe { ffi::b2PointInCapsule(&raw, local_point.into().into()) }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        let raw = ffi::b2Capsule::from(*self);
        Aabb::from(unsafe { ffi::b2ComputeCapsuleBounds(&raw, transform.into()) })
    }

    #[inline]
    #[must_use]
    pub fn compute_mass(&self, density: f32) -> MassData {
        let raw = ffi::b2Capsule::from(*self);
        MassData::from(unsafe { ffi::b2ComputeCapsuleMass(&raw, density) })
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
        let raw = ffi::b2Segment::from(*self);
        Aabb::from(unsafe { ffi::b2ComputeSegmentBounds(&raw, transform.into()) })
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
        if points.len() < 3 {
            return Err(Error::invalid_argument(
                "Hull::compute",
                "at least 3 points are required",
            ));
        }
        if points.iter().any(|p| !p.is_finite()) {
            return Err(Error::invalid_argument(
                "Hull::compute",
                "points must be finite",
            ));
        }
        let raw_pts: Vec<ffi::b2Vec2> = points.iter().copied().map(Into::into).collect();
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
    pub fn points(&self) -> Vec<Vec2> {
        let n = self.raw.count.clamp(0, MAX_POLYGON_VERTICES as i32) as usize;
        self.raw.points[..n]
            .iter()
            .copied()
            .map(Vec2::from)
            .collect()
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
        assert!(
            half_width.is_finite()
                && half_width > 0.0
                && half_height.is_finite()
                && half_height > 0.0,
            "Polygon::box_ requires positive finite half-extents"
        );
        Self {
            raw: unsafe { ffi::b2MakeBox(half_width, half_height) },
        }
    }

    /// Square centered at the local origin with half-extent `half_extent`.
    #[inline]
    #[must_use]
    pub fn square(half_extent: f32) -> Self {
        assert!(
            half_extent.is_finite() && half_extent > 0.0,
            "Polygon::square requires positive finite half_extent"
        );
        Self {
            raw: unsafe { ffi::b2MakeSquare(half_extent) },
        }
    }

    /// Rounded box centered at the local origin.
    #[inline]
    #[must_use]
    pub fn rounded_box(half_width: f32, half_height: f32, radius: f32) -> Self {
        assert!(
            half_width.is_finite()
                && half_width > 0.0
                && half_height.is_finite()
                && half_height > 0.0
                && radius.is_finite()
                && radius >= 0.0,
            "Polygon::rounded_box requires positive finite half-extents and non-negative radius"
        );
        Self {
            raw: unsafe { ffi::b2MakeRoundedBox(half_width, half_height, radius) },
        }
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
        let center = center.into();
        assert!(
            half_width.is_finite()
                && half_width > 0.0
                && half_height.is_finite()
                && half_height > 0.0
                && center.is_finite(),
            "Polygon::offset_box requires valid dimensions and finite center"
        );
        Self {
            raw: unsafe {
                ffi::b2MakeOffsetBox(
                    half_width,
                    half_height,
                    center.into(),
                    rotation.normalize().into(),
                )
            },
        }
    }

    /// Rounded box offset by `(center, rotation)`.
    #[inline]
    #[must_use]
    pub fn offset_rounded_box(
        half_width: f32,
        half_height: f32,
        center: impl Into<Vec2>,
        rotation: Rot,
        radius: f32,
    ) -> Self {
        let center = center.into();
        assert!(
            half_width.is_finite()
                && half_width > 0.0
                && half_height.is_finite()
                && half_height > 0.0
                && center.is_finite()
                && radius.is_finite()
                && radius >= 0.0,
            "Polygon::offset_rounded_box requires valid dimensions"
        );
        Self {
            raw: unsafe {
                ffi::b2MakeOffsetRoundedBox(
                    half_width,
                    half_height,
                    center.into(),
                    rotation.normalize().into(),
                    radius,
                )
            },
        }
    }

    /// Build a convex polygon directly from a validated [`Hull`] with optional rounding `radius`.
    pub fn from_hull(hull: &Hull, radius: f32) -> Result<Self> {
        if !radius.is_finite() || radius < 0.0 {
            return Err(Error::invalid_argument(
                "Polygon::from_hull",
                "radius must be finite and non-negative",
            ));
        }
        Ok(Self {
            raw: unsafe { ffi::b2MakePolygon(hull.as_raw(), radius) },
        })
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
        let position = position.into();
        if !position.is_finite() || !radius.is_finite() || radius < 0.0 {
            return Err(Error::invalid_argument(
                "Polygon::from_offset_hull",
                "position and radius must be valid",
            ));
        }
        let rot = rotation.normalize();
        let raw = if radius > 0.0 {
            unsafe {
                ffi::b2MakeOffsetRoundedPolygon(hull.as_raw(), position.into(), rot.into(), radius)
            }
        } else {
            unsafe { ffi::b2MakeOffsetPolygon(hull.as_raw(), position.into(), rot.into()) }
        };
        Ok(Self { raw })
    }

    /// Return a transformed copy of this polygon.
    #[inline]
    #[must_use]
    pub fn transformed(&self, transform: Transform) -> Self {
        Self {
            raw: unsafe { ffi::b2TransformPolygon(transform.into(), &self.raw) },
        }
    }

    #[inline]
    #[must_use]
    pub fn vertices(&self) -> Vec<Vec2> {
        let n = self.raw.count.clamp(0, MAX_POLYGON_VERTICES as i32) as usize;
        self.raw.vertices[..n]
            .iter()
            .copied()
            .map(Vec2::from)
            .collect()
    }

    #[inline]
    #[must_use]
    pub fn normals(&self) -> Vec<Vec2> {
        let n = self.raw.count.clamp(0, MAX_POLYGON_VERTICES as i32) as usize;
        self.raw.normals[..n]
            .iter()
            .copied()
            .map(Vec2::from)
            .collect()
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
        unsafe { ffi::b2PointInPolygon(&self.raw, local_point.into().into()) }
    }

    #[inline]
    #[must_use]
    pub fn compute_bounds(&self, transform: WorldTransform) -> Aabb {
        Aabb::from(unsafe { ffi::b2ComputePolygonBounds(&self.raw, transform.into()) })
    }

    #[inline]
    #[must_use]
    pub fn compute_mass(&self, density: f32) -> MassData {
        MassData::from(unsafe { ffi::b2ComputePolygonMass(&self.raw, density) })
    }

    #[inline]
    pub(crate) const fn as_raw(&self) -> &ffi::b2Polygon {
        &self.raw
    }

    #[inline]
    pub(crate) const fn from_raw(raw: ffi::b2Polygon) -> Self {
        Self { raw }
    }
}

impl From<ffi::b2Polygon> for Polygon {
    #[inline]
    fn from(raw: ffi::b2Polygon) -> Self {
        Self { raw }
    }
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
        if points.is_empty() || points.len() > MAX_POLYGON_VERTICES {
            return Err(Error::invalid_argument(
                "ShapeProxy::new",
                "point count must be in 1..=8",
            ));
        }
        if !radius.is_finite() || radius < 0.0 || points.iter().any(|p| !p.is_finite()) {
            return Err(Error::invalid_argument(
                "ShapeProxy::new",
                "points and radius must be finite and valid",
            ));
        }
        let mut raw_pts = [ffi::b2Vec2 { x: 0.0, y: 0.0 }; MAX_POLYGON_VERTICES];
        for (dst, &src) in raw_pts.iter_mut().zip(points) {
            *dst = src.into();
        }
        let raw = unsafe { ffi::b2MakeProxy(raw_pts.as_ptr(), points.len() as i32, radius) };
        Ok(Self { raw })
    }

    pub fn offset(
        points: &[Vec2],
        radius: f32,
        position: impl Into<Vec2>,
        rotation: Rot,
    ) -> Result<Self> {
        let position = position.into();
        if points.is_empty() || points.len() > MAX_POLYGON_VERTICES {
            return Err(Error::invalid_argument(
                "ShapeProxy::offset",
                "point count must be in 1..=8",
            ));
        }
        if !radius.is_finite()
            || radius < 0.0
            || !position.is_finite()
            || points.iter().any(|p| !p.is_finite())
        {
            return Err(Error::invalid_argument(
                "ShapeProxy::offset",
                "points, position, and radius must be finite and valid",
            ));
        }
        let mut raw_pts = [ffi::b2Vec2 { x: 0.0, y: 0.0 }; MAX_POLYGON_VERTICES];
        for (dst, &src) in raw_pts.iter_mut().zip(points) {
            *dst = src.into();
        }
        let raw = unsafe {
            ffi::b2MakeOffsetProxy(
                raw_pts.as_ptr(),
                points.len() as i32,
                radius,
                position.into(),
                rotation.normalize().into(),
            )
        };
        Ok(Self { raw })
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
        let raw = unsafe {
            ffi::b2MakeProxy(
                polygon.raw.vertices.as_ptr(),
                polygon.raw.count,
                polygon.raw.radius,
            )
        };
        Self { raw }
    }

    #[inline]
    #[must_use]
    pub fn points(&self) -> Vec<Vec2> {
        let n = self.raw.count.clamp(0, MAX_POLYGON_VERTICES as i32) as usize;
        self.raw.points[..n]
            .iter()
            .copied()
            .map(Vec2::from)
            .collect()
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

impl From<ffi::b2ShapeProxy> for ShapeProxy {
    #[inline]
    fn from(raw: ffi::b2ShapeProxy) -> Self {
        Self { raw }
    }
}

impl From<ShapeProxy> for ffi::b2ShapeProxy {
    #[inline]
    fn from(p: ShapeProxy) -> Self {
        p.raw
    }
}
