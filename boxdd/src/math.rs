//! Core 2D math types, single/double-precision world coordinates, and Box2D utility functions.
//!
//! - [`Vec2`] and [`Transform`] are always `f32` (local offsets, directions, velocities, extents).
//! - [`Position`] and [`WorldTransform`] use [`WorldScalar`] (`f32` by default, `f64` when
//!   `double-precision` is enabled). All world-space APIs accept `impl Into<Position>` so callers
//!   can pass `[f32; 2]`, `(f32, f32)`, `Vec2`, or `Position` seamlessly in both precision modes.

use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use boxdd_sys::ffi;

use crate::core::global::{ensure_native_hooks_initialized, ensure_runtime_initialized};

/// Scalar type for absolute world-space coordinates (`f32` by default, `f64` with `double-precision`).
#[cfg(not(feature = "double-precision"))]
pub type WorldScalar = f32;

/// Scalar type for absolute world-space coordinates (`f32` by default, `f64` with `double-precision`).
#[cfg(feature = "double-precision")]
pub type WorldScalar = f64;

/// Initial seed value for [`hash_bytes`].
pub const HASH_INIT: u32 = ffi::B2_HASH_INIT;

/// Box2D semantic version triple.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Version {
    pub major: i32,
    pub minor: i32,
    pub revision: i32,
}

impl From<ffi::b2Version> for Version {
    #[inline]
    fn from(v: ffi::b2Version) -> Self {
        Self {
            major: v.major,
            minor: v.minor,
            revision: v.revision,
        }
    }
}

/// 2D `f32` vector (local points, directions, velocities, impulses, extents).
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

const _: () = {
    use core::mem::{align_of, offset_of, size_of};

    assert!(size_of::<Vec2>() == size_of::<ffi::b2Vec2>());
    assert!(align_of::<Vec2>() == align_of::<ffi::b2Vec2>());
    assert!(offset_of!(Vec2, x) == offset_of!(ffi::b2Vec2, x));
    assert!(offset_of!(Vec2, y) == offset_of!(ffi::b2Vec2, y));
};

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };
    pub const X: Self = Self { x: 1.0, y: 0.0 };
    pub const Y: Self = Self { x: 0.0, y: 1.0 };

    #[inline]
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    #[must_use]
    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v }
    }

    #[inline]
    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    #[inline]
    #[must_use]
    pub fn cross(self, rhs: Self) -> f32 {
        self.x * rhs.y - self.y * rhs.x
    }

    #[inline]
    #[must_use]
    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    #[inline]
    #[must_use]
    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    #[inline]
    #[must_use]
    pub fn distance(self, rhs: Self) -> f32 {
        (self - rhs).length()
    }

    #[inline]
    #[must_use]
    pub fn distance_squared(self, rhs: Self) -> f32 {
        (self - rhs).length_squared()
    }

    #[inline]
    #[must_use]
    pub const fn perp_left(self) -> Self {
        Self::new(-self.y, self.x)
    }

    #[inline]
    #[must_use]
    pub const fn perp_right(self) -> Self {
        Self::new(self.y, -self.x)
    }

    #[inline]
    #[must_use]
    pub fn lerp(self, rhs: Self, fraction: f32) -> Self {
        self + (rhs - self) * fraction
    }

    #[inline]
    #[must_use]
    /// Normalize a finite nonzero vector. Returns zero for a zero or non-finite vector.
    pub fn normalize_or_zero(self) -> Self {
        let scale = self.x.abs().max(self.y.abs());
        if !self.is_finite() || scale == 0.0 {
            return Self::ZERO;
        }
        let scaled = self / scale;
        scaled / scaled.length()
    }

    #[inline]
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    #[inline]
    #[must_use]
    pub const fn to_array(self) -> [f32; 2] {
        [self.x, self.y]
    }

    #[inline]
    pub(crate) fn as_ffi_slice(points: &[Self]) -> &[ffi::b2Vec2] {
        // SAFETY: Both types consist of the same two f32 fields, with identical layouts.
        unsafe { core::slice::from_raw_parts(points.as_ptr().cast(), points.len()) }
    }

    #[inline]
    pub(crate) fn from_ffi_slice(points: &[ffi::b2Vec2]) -> &[Self] {
        // SAFETY: Both types consist of the same two f32 fields, with identical layouts.
        unsafe { core::slice::from_raw_parts(points.as_ptr().cast(), points.len()) }
    }
}

impl From<[f32; 2]> for Vec2 {
    #[inline]
    fn from([x, y]: [f32; 2]) -> Self {
        Self { x, y }
    }
}

impl From<(f32, f32)> for Vec2 {
    #[inline]
    fn from((x, y): (f32, f32)) -> Self {
        Self { x, y }
    }
}

impl From<Vec2> for [f32; 2] {
    #[inline]
    fn from(v: Vec2) -> Self {
        [v.x, v.y]
    }
}

impl From<Vec2> for (f32, f32) {
    #[inline]
    fn from(v: Vec2) -> Self {
        (v.x, v.y)
    }
}

impl From<ffi::b2Vec2> for Vec2 {
    #[inline]
    fn from(v: ffi::b2Vec2) -> Self {
        Self { x: v.x, y: v.y }
    }
}

impl From<Vec2> for ffi::b2Vec2 {
    #[inline]
    fn from(v: Vec2) -> Self {
        Self { x: v.x, y: v.y }
    }
}

impl Add for Vec2 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl AddAssign for Vec2 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
    }
}

impl Sub for Vec2 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl SubAssign for Vec2 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Mul<Vec2> for f32 {
    type Output = Vec2;
    #[inline]
    fn mul(self, rhs: Vec2) -> Vec2 {
        Vec2::new(self * rhs.x, self * rhs.y)
    }
}

impl MulAssign<f32> for Vec2 {
    #[inline]
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
    }
}

impl Div<f32> for Vec2 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: f32) -> Self {
        Self::new(self.x / rhs, self.y / rhs)
    }
}

impl DivAssign<f32> for Vec2 {
    #[inline]
    fn div_assign(&mut self, rhs: f32) {
        self.x /= rhs;
        self.y /= rhs;
    }
}

impl Neg for Vec2 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

/// Absolute world-space 2D position (`f32` by default, `f64` with `double-precision`).
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Position {
    pub x: WorldScalar,
    pub y: WorldScalar,
}

impl Position {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    #[must_use]
    pub const fn new(x: WorldScalar, y: WorldScalar) -> Self {
        Self { x, y }
    }

    #[inline]
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    /// Return the local `f32` vector `self - origin` (lossy narrowing only under `double-precision`).
    #[inline]
    #[must_use]
    #[allow(clippy::unnecessary_cast)]
    pub fn relative_to(self, origin: impl Into<Self>) -> Vec2 {
        let origin = origin.into();
        Vec2::new((self.x - origin.x) as f32, (self.y - origin.y) as f32)
    }

    /// Return `self - origin` as a finite `Vec2`, or `None` if the delta overflows `f32`.
    #[inline]
    #[must_use]
    pub fn checked_relative_to(self, origin: impl Into<Self>) -> Option<Vec2> {
        let delta = self.relative_to(origin);
        delta.is_finite().then_some(delta)
    }

    /// Euclidean distance between two world positions.
    #[inline]
    #[must_use]
    pub fn distance(self, other: impl Into<Self>) -> WorldScalar {
        let other = other.into();
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }

    #[inline]
    #[must_use]
    pub fn distance_squared(self, other: impl Into<Self>) -> WorldScalar {
        let other = other.into();
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }

    #[inline]
    #[must_use]
    pub fn lerp(self, other: impl Into<Self>, fraction: WorldScalar) -> Self {
        let other = other.into();
        Self::new(
            self.x + (other.x - self.x) * fraction,
            self.y + (other.y - self.y) * fraction,
        )
    }

    /// Convert to a local `f32` [`Vec2`] (exact in single precision; narrowing in double precision).
    #[inline]
    #[must_use]
    #[allow(clippy::unnecessary_cast)]
    pub const fn to_vec2_lossy(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }

    #[inline]
    #[must_use]
    pub const fn to_array(self) -> [WorldScalar; 2] {
        [self.x, self.y]
    }
}

impl From<Vec2> for Position {
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn from(v: Vec2) -> Self {
        Self {
            x: v.x as WorldScalar,
            y: v.y as WorldScalar,
        }
    }
}

impl From<[f32; 2]> for Position {
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn from([x, y]: [f32; 2]) -> Self {
        Self {
            x: x as WorldScalar,
            y: y as WorldScalar,
        }
    }
}

impl From<(f32, f32)> for Position {
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn from((x, y): (f32, f32)) -> Self {
        Self {
            x: x as WorldScalar,
            y: y as WorldScalar,
        }
    }
}

#[cfg(feature = "double-precision")]
impl From<[f64; 2]> for Position {
    #[inline]
    fn from([x, y]: [f64; 2]) -> Self {
        Self { x, y }
    }
}

#[cfg(feature = "double-precision")]
impl From<(f64, f64)> for Position {
    #[inline]
    fn from((x, y): (f64, f64)) -> Self {
        Self { x, y }
    }
}

#[cfg(not(feature = "double-precision"))]
impl From<Position> for Vec2 {
    #[inline]
    fn from(p: Position) -> Self {
        Self { x: p.x, y: p.y }
    }
}

impl From<Position> for [WorldScalar; 2] {
    #[inline]
    fn from(position: Position) -> Self {
        [position.x, position.y]
    }
}

impl From<Position> for (WorldScalar, WorldScalar) {
    #[inline]
    fn from(position: Position) -> Self {
        (position.x, position.y)
    }
}

impl From<ffi::b2Pos> for Position {
    #[inline]
    fn from(p: ffi::b2Pos) -> Self {
        Self { x: p.x, y: p.y }
    }
}

impl From<Position> for ffi::b2Pos {
    #[inline]
    fn from(p: Position) -> Self {
        Self { x: p.x, y: p.y }
    }
}

impl Add<Vec2> for Position {
    type Output = Self;
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn add(self, rhs: Vec2) -> Self {
        Self::new(self.x + rhs.x as WorldScalar, self.y + rhs.y as WorldScalar)
    }
}

impl AddAssign<Vec2> for Position {
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn add_assign(&mut self, rhs: Vec2) {
        self.x += rhs.x as WorldScalar;
        self.y += rhs.y as WorldScalar;
    }
}

impl Sub<Vec2> for Position {
    type Output = Self;
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn sub(self, rhs: Vec2) -> Self {
        Self::new(self.x - rhs.x as WorldScalar, self.y - rhs.y as WorldScalar)
    }
}

impl SubAssign<Vec2> for Position {
    #[inline]
    #[allow(clippy::unnecessary_cast)]
    fn sub_assign(&mut self, rhs: Vec2) {
        self.x -= rhs.x as WorldScalar;
        self.y -= rhs.y as WorldScalar;
    }
}

impl Sub<Position> for Position {
    type Output = Vec2;
    #[inline]
    fn sub(self, rhs: Position) -> Vec2 {
        self.relative_to(rhs)
    }
}

/// Cosine/sine pair produced by Box2D's deterministic trigonometry.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CosSin {
    pub cosine: f32,
    pub sine: f32,
}

impl From<ffi::b2CosSin> for CosSin {
    #[inline]
    fn from(v: ffi::b2CosSin) -> Self {
        Self {
            cosine: v.cosine,
            sine: v.sine,
        }
    }
}

/// 2D rotation stored as a unit complex number `(cos, sin)`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rot {
    pub c: f32,
    pub s: f32,
}

impl Default for Rot {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Rot {
    pub const IDENTITY: Self = Self { c: 1.0, s: 0.0 };

    #[inline]
    #[must_use]
    pub const fn from_cos_sin(c: f32, s: f32) -> Self {
        Self { c, s }
    }

    /// Construct a rotation from an angle in radians using Box2D's deterministic `b2ComputeCosSin`.
    #[inline]
    #[must_use]
    pub fn from_radians(radians: f32) -> Self {
        let cs = compute_cos_sin(radians);
        Self {
            c: cs.cosine,
            s: cs.sine,
        }
    }

    /// Extract the rotation angle in radians (`[-pi, pi]`).
    #[inline]
    #[must_use]
    pub fn radians(self) -> f32 {
        atan2(self.s, self.c)
    }

    #[inline]
    #[must_use]
    pub const fn x_axis(self) -> Vec2 {
        Vec2::new(self.c, self.s)
    }

    #[inline]
    #[must_use]
    pub const fn y_axis(self) -> Vec2 {
        Vec2::new(-self.s, self.c)
    }

    #[inline]
    #[must_use]
    pub fn relative_angle(self, other: Self) -> f32 {
        atan2(
            self.c * other.s - self.s * other.c,
            self.c * other.c + self.s * other.s,
        )
    }

    /// Normalize the linear blend of these rotations on the unit circle. Exactly opposite
    /// rotations blend to the identity at the midpoint.
    #[inline]
    #[must_use]
    pub fn nlerp(self, other: Self, fraction: f32) -> Self {
        let remainder = 1.0 - fraction;
        Self::from_cos_sin(
            remainder * self.c + fraction * other.c,
            remainder * self.s + fraction * other.s,
        )
        .normalize()
    }

    #[inline]
    #[must_use]
    pub fn normalize(self) -> Self {
        let unit = Vec2::new(self.c, self.s).normalize_or_zero();
        if unit == Vec2::ZERO {
            Self::IDENTITY
        } else {
            Self::from_cos_sin(unit.x, unit.y)
        }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.c.is_finite() && self.s.is_finite()
    }

    #[inline]
    #[must_use]
    pub fn is_valid(self) -> bool {
        unsafe { ffi::b2IsValidRot(self.into()) }
    }

    #[inline]
    #[must_use]
    pub fn rotate_vec(self, v: impl Into<Vec2>) -> Vec2 {
        let v = v.into();
        Vec2::new(self.c * v.x - self.s * v.y, self.s * v.x + self.c * v.y)
    }

    #[inline]
    #[must_use]
    pub fn inv_rotate_vec(self, v: impl Into<Vec2>) -> Vec2 {
        let v = v.into();
        Vec2::new(self.c * v.x + self.s * v.y, -self.s * v.x + self.c * v.y)
    }

    #[inline]
    #[must_use]
    pub const fn inverse(self) -> Self {
        Self {
            c: self.c,
            s: -self.s,
        }
    }

    #[inline]
    #[must_use]
    pub fn inv_mul(self, other: Self) -> Self {
        self.inverse() * other
    }
}

impl Mul for Rot {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            c: self.c * rhs.c - self.s * rhs.s,
            s: self.s * rhs.c + self.c * rhs.s,
        }
    }
}

impl From<ffi::b2Rot> for Rot {
    #[inline]
    fn from(r: ffi::b2Rot) -> Self {
        Self { c: r.c, s: r.s }
    }
}

impl From<Rot> for ffi::b2Rot {
    #[inline]
    fn from(r: Rot) -> Self {
        Self { c: r.c, s: r.s }
    }
}

/// 2D local rigid transform (`f32` translation + [`Rot`]).
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Transform {
    pub p: Vec2,
    pub q: Rot,
}

impl Default for Transform {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self = Self {
        p: Vec2::ZERO,
        q: Rot::IDENTITY,
    };

    #[inline]
    #[must_use]
    pub fn new(p: impl Into<Vec2>, q: Rot) -> Self {
        Self { p: p.into(), q }
    }

    #[inline]
    #[must_use]
    pub fn from_pos_angle(p: impl Into<Vec2>, radians: f32) -> Self {
        Self {
            p: p.into(),
            q: Rot::from_radians(radians),
        }
    }

    #[inline]
    #[must_use]
    pub fn transform_point(self, v: impl Into<Vec2>) -> Vec2 {
        self.p + self.q.rotate_vec(v)
    }

    #[inline]
    #[must_use]
    pub fn inv_transform_point(self, v: impl Into<Vec2>) -> Vec2 {
        self.q.inv_rotate_vec(v.into() - self.p)
    }

    #[inline]
    #[must_use]
    pub fn inv_mul(self, other: Self) -> Self {
        Self::new(
            self.q.inv_rotate_vec(other.p - self.p),
            self.q.inv_mul(other.q),
        )
    }

    #[inline]
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.p.is_finite() && self.q.is_valid()
    }
}

impl Mul<Transform> for Transform {
    type Output = Self;

    fn mul(self, local: Transform) -> Self::Output {
        Self::new(self.transform_point(local.p), self.q * local.q)
    }
}

impl From<ffi::b2Transform> for Transform {
    #[inline]
    fn from(t: ffi::b2Transform) -> Self {
        Self {
            p: Vec2::from(t.p),
            q: Rot::from(t.q),
        }
    }
}

impl From<Transform> for ffi::b2Transform {
    #[inline]
    fn from(t: Transform) -> Self {
        Self {
            p: t.p.into(),
            q: t.q.into(),
        }
    }
}

/// 2D world-space rigid transform (`Position` translation + `f32` [`Rot`]).
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WorldTransform {
    pub p: Position,
    pub q: Rot,
}

impl Default for WorldTransform {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl WorldTransform {
    pub const IDENTITY: Self = Self {
        p: Position::ZERO,
        q: Rot::IDENTITY,
    };

    #[inline]
    #[must_use]
    pub fn new(p: impl Into<Position>, q: Rot) -> Self {
        Self { p: p.into(), q }
    }

    #[inline]
    #[must_use]
    pub fn from_pos_angle(p: impl Into<Position>, radians: f32) -> Self {
        Self {
            p: p.into(),
            q: Rot::from_radians(radians),
        }
    }

    #[inline]
    #[must_use]
    pub fn transform_point(self, local: impl Into<Vec2>) -> Position {
        self.p + self.q.rotate_vec(local)
    }

    #[inline]
    #[must_use]
    pub fn inv_transform_point(self, world_point: impl Into<Position>) -> Vec2 {
        self.q
            .inv_rotate_vec(world_point.into().relative_to(self.p))
    }

    #[inline]
    #[must_use]
    pub fn inv_mul(self, other: Self) -> Transform {
        Transform::new(
            self.q.inv_rotate_vec(other.p.relative_to(self.p)),
            self.q.inv_mul(other.q),
        )
    }

    #[inline]
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, local: Transform) -> Self {
        Self::new(self.transform_point(local.p), self.q * local.q)
    }

    #[inline]
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.p.is_finite() && self.q.is_valid()
    }
}

impl Mul<Transform> for WorldTransform {
    type Output = Self;

    fn mul(self, local: Transform) -> Self::Output {
        WorldTransform::mul(self, local)
    }
}

impl From<Transform> for WorldTransform {
    #[inline]
    fn from(t: Transform) -> Self {
        Self {
            p: Position::from(t.p),
            q: t.q,
        }
    }
}

impl From<ffi::b2WorldTransform> for WorldTransform {
    #[inline]
    fn from(t: ffi::b2WorldTransform) -> Self {
        Self {
            p: Position::from(t.p),
            q: Rot::from(t.q),
        }
    }
}

impl From<WorldTransform> for ffi::b2WorldTransform {
    #[inline]
    fn from(t: WorldTransform) -> Self {
        Self {
            p: t.p.into(),
            q: t.q.into(),
        }
    }
}

/// 2x2 column-major matrix.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mat22 {
    pub cx: Vec2,
    pub cy: Vec2,
}

impl Mat22 {
    pub const IDENTITY: Self = Self {
        cx: Vec2::X,
        cy: Vec2::Y,
    };

    #[inline]
    #[must_use]
    pub const fn new(cx: Vec2, cy: Vec2) -> Self {
        Self { cx, cy }
    }

    #[inline]
    #[must_use]
    pub fn mul_vec(self, vector: impl Into<Vec2>) -> Vec2 {
        let vector = vector.into();
        self.cx * vector.x + self.cy * vector.y
    }

    #[inline]
    #[must_use]
    pub fn inverse(self) -> Self {
        let a = self.cx.x;
        let b = self.cy.x;
        let c = self.cx.y;
        let d = self.cy.y;
        let determinant = a * d - b * c;
        let determinant = if determinant != 0.0 {
            determinant.recip()
        } else {
            0.0
        };
        Self::new(
            Vec2::new(determinant * d, -determinant * c),
            Vec2::new(-determinant * b, determinant * a),
        )
    }

    #[inline]
    #[must_use]
    pub fn solve(self, vector: impl Into<Vec2>) -> Vec2 {
        let vector = vector.into();
        let (a, b, c, d) = (self.cx.x, self.cy.x, self.cx.y, self.cy.y);
        let determinant = a * d - b * c;
        let inverse = if determinant != 0.0 {
            determinant.recip()
        } else {
            0.0
        };
        Vec2::new(
            inverse * (d * vector.x - b * vector.y),
            inverse * (a * vector.y - c * vector.x),
        )
    }
}

impl From<ffi::b2Mat22> for Mat22 {
    #[inline]
    fn from(m: ffi::b2Mat22) -> Self {
        Self {
            cx: Vec2::from(m.cx),
            cy: Vec2::from(m.cy),
        }
    }
}

impl From<Mat22> for ffi::b2Mat22 {
    #[inline]
    fn from(m: Mat22) -> Self {
        Self {
            cx: m.cx.into(),
            cy: m.cy.into(),
        }
    }
}

/// Axis-aligned bounding box in `f32` coordinates (local to a query origin or body).
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Aabb {
    pub lower: Vec2,
    pub upper: Vec2,
}

impl Aabb {
    #[inline]
    #[must_use]
    pub fn new(lower: impl Into<Vec2>, upper: impl Into<Vec2>) -> Self {
        Self {
            lower: lower.into(),
            upper: upper.into(),
        }
    }

    #[inline]
    #[must_use]
    pub fn from_center_half_extents(
        center: impl Into<Vec2>,
        half_extents: impl Into<Vec2>,
    ) -> Self {
        let c = center.into();
        let h = half_extents.into();
        Self {
            lower: c - h,
            upper: c + h,
        }
    }

    #[inline]
    #[must_use]
    pub fn center(self) -> Vec2 {
        (self.lower + self.upper) * 0.5
    }

    #[inline]
    #[must_use]
    pub fn extents(self) -> Vec2 {
        (self.upper - self.lower) * 0.5
    }

    #[inline]
    #[must_use]
    pub fn is_valid(self) -> bool {
        unsafe { ffi::b2IsValidAABB(self.into()) }
    }

    #[inline]
    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.lower.x <= other.lower.x
            && self.lower.y <= other.lower.y
            && other.upper.x <= self.upper.x
            && other.upper.y <= self.upper.y
    }

    #[inline]
    #[must_use]
    pub fn contains_point(self, point: impl Into<Vec2>) -> bool {
        let point = point.into();
        self.lower.x <= point.x
            && self.lower.y <= point.y
            && point.x <= self.upper.x
            && point.y <= self.upper.y
    }

    #[inline]
    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.lower.x <= other.upper.x
            && self.upper.x >= other.lower.x
            && self.lower.y <= other.upper.y
            && self.upper.y >= other.lower.y
    }

    #[inline]
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            lower: Vec2::new(
                self.lower.x.min(other.lower.x),
                self.lower.y.min(other.lower.y),
            ),
            upper: Vec2::new(
                self.upper.x.max(other.upper.x),
                self.upper.y.max(other.upper.y),
            ),
        }
    }
}

impl From<ffi::b2AABB> for Aabb {
    #[inline]
    fn from(a: ffi::b2AABB) -> Self {
        Self {
            lower: Vec2::from(a.lowerBound),
            upper: Vec2::from(a.upperBound),
        }
    }
}

impl From<Aabb> for ffi::b2AABB {
    #[inline]
    fn from(a: Aabb) -> Self {
        Self {
            lowerBound: a.lower.into(),
            upperBound: a.upper.into(),
        }
    }
}

/// 2D plane defined by `separation = dot(normal, point) - offset`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Plane {
    pub normal: Vec2,
    pub offset: f32,
}

impl Plane {
    #[inline]
    #[must_use]
    pub fn new(normal: impl Into<Vec2>, offset: f32) -> Self {
        Self {
            normal: normal.into(),
            offset,
        }
    }

    #[inline]
    #[must_use]
    pub fn is_valid(self) -> bool {
        unsafe { ffi::b2IsValidPlane(self.into()) }
    }

    #[inline]
    #[must_use]
    pub fn separation(self, point: impl Into<Vec2>) -> f32 {
        self.normal.dot(point.into()) - self.offset
    }
}

impl From<ffi::b2Plane> for Plane {
    #[inline]
    fn from(p: ffi::b2Plane) -> Self {
        Self {
            normal: Vec2::from(p.normal),
            offset: p.offset,
        }
    }
}

impl From<Plane> for ffi::b2Plane {
    #[inline]
    fn from(p: Plane) -> Self {
        Self {
            normal: p.normal.into(),
            offset: p.offset,
        }
    }
}

// ---------------------------------------------------------------------------
// Box2D math & runtime utility functions
// ---------------------------------------------------------------------------

/// Return the version of the linked Box2D library.
#[inline]
#[must_use]
pub fn version() -> Version {
    Version::from(unsafe { ffi::b2GetVersion() })
}

/// Return whether the linked Box2D library was built in double-precision world mode.
#[inline]
#[must_use]
pub fn is_double_precision() -> bool {
    unsafe { ffi::b2IsDoublePrecision() }
}

/// Return whether the current CPU supports AVX2 instructions for Box2D's runtime SIMD dispatch.
#[inline]
#[must_use]
pub fn is_avx2_available() -> bool {
    unsafe { ffi::b2IsAVX2Available() }
}

/// Total bytes currently allocated by Box2D across all worlds.
#[inline]
#[must_use]
pub fn allocated_byte_count() -> usize {
    unsafe { ffi::b2GetByteCount() }
}

/// Deterministic `atan2(y, x)` matching Box2D's internal implementation.
#[inline]
#[must_use]
pub fn atan2(y: f32, x: f32) -> f32 {
    unsafe { ffi::b2Atan2(y, x) }
}

/// Deterministic cosine/sine pair matching Box2D's internal implementation.
#[inline]
#[must_use]
pub fn compute_cos_sin(radians: f32) -> CosSin {
    ensure_native_hooks_initialized();
    CosSin::from(unsafe { ffi::b2ComputeCosSin(radians) })
}

/// Shortest rotation aligning unit vector `v1` onto unit vector `v2`.
#[inline]
#[must_use]
pub fn rotation_between_unit_vectors(v1: impl Into<Vec2>, v2: impl Into<Vec2>) -> Rot {
    let v1 = v1.into().normalize_or_zero();
    let v2 = v2.into().normalize_or_zero();
    if v1 == Vec2::ZERO || v2 == Vec2::ZERO {
        Rot::IDENTITY
    } else {
        ensure_native_hooks_initialized();
        Rot::from(unsafe { ffi::b2ComputeRotationBetweenUnitVectors(v1.into(), v2.into()) })
    }
}

/// Validate a float using Box2D's `b2IsValidFloat`.
#[inline]
#[must_use]
pub fn is_valid_float(a: f32) -> bool {
    unsafe { ffi::b2IsValidFloat(a) }
}

#[inline]
pub(crate) fn is_non_negative(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}

/// Platform-specific high-resolution tick counter.
#[inline]
#[must_use]
pub fn ticks() -> u64 {
    ensure_runtime_initialized();
    unsafe { ffi::b2GetTicks() }
}

/// Elapsed milliseconds since `initial_ticks`.
#[inline]
#[must_use]
pub fn milliseconds_since(initial_ticks: u64) -> f32 {
    ensure_runtime_initialized();
    unsafe { ffi::b2GetMilliseconds(initial_ticks) }
}

/// Elapsed milliseconds since `*ticks`, updating `*ticks` to now.
#[inline]
pub fn milliseconds_and_reset(ticks: &mut u64) -> f32 {
    ensure_runtime_initialized();
    unsafe { ffi::b2GetMillisecondsAndReset(ticks) }
}

/// Yield the current thread inside a busy loop.
#[inline]
pub fn yield_now() {
    unsafe { ffi::b2Yield() }
}

/// Box2D's djb2 hash helper for determinism testing.
#[inline]
#[must_use]
pub fn hash_bytes(hash: u32, data: &[u8]) -> u32 {
    if data.is_empty() {
        return hash;
    }
    let mut acc = hash;
    for chunk in data.chunks(i32::MAX as usize) {
        acc = unsafe { ffi::b2Hash(acc, chunk.as_ptr(), chunk.len() as i32) };
    }
    acc
}

// ---------------------------------------------------------------------------
// Optional third-party math interop (`glam`, `nalgebra`, `mint`)
// ---------------------------------------------------------------------------

#[cfg(feature = "bytemuck")]
mod bytemuck_interop {
    use core::mem::size_of;

    use super::*;

    const _: () = {
        assert!(size_of::<Vec2>() == 2 * size_of::<f32>());
        assert!(size_of::<Position>() == 2 * size_of::<WorldScalar>());
        assert!(size_of::<CosSin>() == 2 * size_of::<f32>());
        assert!(size_of::<Rot>() == 2 * size_of::<f32>());
        assert!(size_of::<Transform>() == size_of::<Vec2>() + size_of::<Rot>());
        assert!(size_of::<WorldTransform>() == size_of::<Position>() + size_of::<Rot>());
        assert!(size_of::<Mat22>() == 2 * size_of::<Vec2>());
        assert!(size_of::<Aabb>() == 2 * size_of::<Vec2>());
        assert!(size_of::<Plane>() == size_of::<Vec2>() + size_of::<f32>());
    };

    // SAFETY: All listed types are `#[repr(C)]` aggregates of `f32`/`f64` with zero padding bytes,
    // verified by the compile-time size assertions above.
    unsafe impl bytemuck::Zeroable for Vec2 {}
    unsafe impl bytemuck::Pod for Vec2 {}
    unsafe impl bytemuck::Zeroable for Position {}
    unsafe impl bytemuck::Pod for Position {}
    unsafe impl bytemuck::Zeroable for CosSin {}
    unsafe impl bytemuck::Pod for CosSin {}
    unsafe impl bytemuck::Zeroable for Rot {}
    unsafe impl bytemuck::Pod for Rot {}
    unsafe impl bytemuck::Zeroable for Transform {}
    unsafe impl bytemuck::Pod for Transform {}
    unsafe impl bytemuck::Zeroable for WorldTransform {}
    unsafe impl bytemuck::Pod for WorldTransform {}
    unsafe impl bytemuck::Zeroable for Mat22 {}
    unsafe impl bytemuck::Pod for Mat22 {}
    unsafe impl bytemuck::Zeroable for Aabb {}
    unsafe impl bytemuck::Pod for Aabb {}
    unsafe impl bytemuck::Zeroable for Plane {}
    unsafe impl bytemuck::Pod for Plane {}
}

#[cfg(feature = "glam")]
mod glam_interop {
    use super::*;

    impl From<glam::Vec2> for Vec2 {
        #[inline]
        fn from(v: glam::Vec2) -> Self {
            Self::new(v.x, v.y)
        }
    }

    impl From<Vec2> for glam::Vec2 {
        #[inline]
        fn from(v: Vec2) -> Self {
            Self::new(v.x, v.y)
        }
    }

    impl From<Mat22> for glam::Mat2 {
        #[inline]
        fn from(matrix: Mat22) -> Self {
            Self::from_cols(matrix.cx.into(), matrix.cy.into())
        }
    }

    impl From<glam::Mat2> for Mat22 {
        #[inline]
        fn from(matrix: glam::Mat2) -> Self {
            Self::new(matrix.x_axis.into(), matrix.y_axis.into())
        }
    }

    impl From<glam::Vec2> for Position {
        #[inline]
        #[allow(clippy::unnecessary_cast)]
        fn from(v: glam::Vec2) -> Self {
            Self::new(v.x as WorldScalar, v.y as WorldScalar)
        }
    }

    #[cfg(feature = "double-precision")]
    impl From<glam::DVec2> for Position {
        #[inline]
        fn from(v: glam::DVec2) -> Self {
            Self::new(v.x, v.y)
        }
    }

    #[cfg(feature = "double-precision")]
    impl From<Position> for glam::DVec2 {
        #[inline]
        fn from(p: Position) -> Self {
            Self::new(p.x, p.y)
        }
    }

    #[cfg(not(feature = "double-precision"))]
    impl From<Position> for glam::Vec2 {
        #[inline]
        fn from(p: Position) -> Self {
            Self::new(p.x, p.y)
        }
    }

    #[cfg(not(feature = "double-precision"))]
    impl From<Position> for glam::DVec2 {
        #[inline]
        fn from(p: Position) -> Self {
            Self::new(f64::from(p.x), f64::from(p.y))
        }
    }
}

#[cfg(feature = "nalgebra")]
mod nalgebra_interop {
    use super::*;

    impl From<nalgebra::Vector2<f32>> for Vec2 {
        #[inline]
        fn from(v: nalgebra::Vector2<f32>) -> Self {
            Self::new(v.x, v.y)
        }
    }

    impl From<Vec2> for nalgebra::Vector2<f32> {
        #[inline]
        fn from(v: Vec2) -> Self {
            Self::new(v.x, v.y)
        }
    }

    impl From<nalgebra::Point2<f32>> for Vec2 {
        #[inline]
        fn from(point: nalgebra::Point2<f32>) -> Self {
            Self::new(point.x, point.y)
        }
    }

    impl From<Vec2> for nalgebra::Point2<f32> {
        #[inline]
        fn from(vector: Vec2) -> Self {
            Self::new(vector.x, vector.y)
        }
    }

    impl From<nalgebra::UnitComplex<f32>> for Rot {
        #[inline]
        fn from(rotation: nalgebra::UnitComplex<f32>) -> Self {
            Self::from_cos_sin(rotation.re, rotation.im)
        }
    }

    impl From<Rot> for nalgebra::UnitComplex<f32> {
        #[inline]
        fn from(rotation: Rot) -> Self {
            let rotation = rotation.normalize();
            Self::new_unchecked(nalgebra::Complex::new(rotation.c, rotation.s))
        }
    }

    impl From<nalgebra::Point2<f32>> for Position {
        #[inline]
        #[allow(clippy::unnecessary_cast)]
        fn from(p: nalgebra::Point2<f32>) -> Self {
            Self::new(p.x as WorldScalar, p.y as WorldScalar)
        }
    }

    #[cfg(feature = "double-precision")]
    impl From<nalgebra::Point2<f64>> for Position {
        #[inline]
        fn from(p: nalgebra::Point2<f64>) -> Self {
            Self::new(p.x, p.y)
        }
    }

    impl From<Position> for nalgebra::Point2<WorldScalar> {
        #[inline]
        fn from(p: Position) -> Self {
            Self::new(p.x, p.y)
        }
    }
}

#[cfg(feature = "mint")]
mod mint_interop {
    use super::*;

    impl From<mint::Vector2<f32>> for Vec2 {
        #[inline]
        fn from(v: mint::Vector2<f32>) -> Self {
            Self::new(v.x, v.y)
        }
    }

    impl From<Vec2> for mint::Vector2<f32> {
        #[inline]
        fn from(v: Vec2) -> Self {
            Self { x: v.x, y: v.y }
        }
    }

    impl From<mint::Point2<f32>> for Vec2 {
        #[inline]
        fn from(point: mint::Point2<f32>) -> Self {
            Self::new(point.x, point.y)
        }
    }

    impl From<Vec2> for mint::Point2<f32> {
        #[inline]
        fn from(point: Vec2) -> Self {
            Self {
                x: point.x,
                y: point.y,
            }
        }
    }

    impl From<mint::Vector2<f32>> for Position {
        #[inline]
        #[allow(clippy::unnecessary_cast)]
        fn from(vector: mint::Vector2<f32>) -> Self {
            Self::new(vector.x as WorldScalar, vector.y as WorldScalar)
        }
    }

    impl From<mint::Point2<f32>> for Position {
        #[inline]
        #[allow(clippy::unnecessary_cast)]
        fn from(p: mint::Point2<f32>) -> Self {
            Self::new(p.x as WorldScalar, p.y as WorldScalar)
        }
    }

    #[cfg(feature = "double-precision")]
    impl From<mint::Point2<f64>> for Position {
        #[inline]
        fn from(p: mint::Point2<f64>) -> Self {
            Self::new(p.x, p.y)
        }
    }

    impl From<Position> for mint::Point2<WorldScalar> {
        #[inline]
        fn from(p: Position) -> Self {
            Self { x: p.x, y: p.y }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_between_vectors_handles_nonunit_and_invalid_inputs() {
        let rotation = rotation_between_unit_vectors(2.0 * Vec2::X, 3.0 * Vec2::Y);
        assert!((rotation.rotate_vec(Vec2::X) - Vec2::Y).length() < 1e-4);
        assert_eq!(
            rotation_between_unit_vectors(Vec2::ZERO, Vec2::X),
            Rot::IDENTITY
        );
        assert_eq!(
            rotation_between_unit_vectors(Vec2::X, [f32::NAN, 0.0]),
            Rot::IDENTITY
        );
    }
}
