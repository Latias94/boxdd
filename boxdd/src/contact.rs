//! Contact manifolds and runtime contact data.

use boxdd_sys::ffi;

use crate::id::{ContactId, ShapeId};
use crate::math::Vec2;
use crate::world::World;

/// Maximum number of contact points in a 2D Box2D manifold.
pub const MAX_MANIFOLD_POINTS: usize = 2;

/// Single point in a runtime contact [`Manifold`].
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ManifoldPoint {
    pub anchor_a: Vec2,
    pub anchor_b: Vec2,
    pub separation: f32,
    pub normal_impulse: f32,
    pub tangent_impulse: f32,
    pub total_normal_impulse: f32,
    pub normal_velocity: f32,
    pub base_separation: f32,
    pub id: u16,
    pub persisted: bool,
}

impl From<ffi::b2ManifoldPoint> for ManifoldPoint {
    #[inline]
    fn from(raw: ffi::b2ManifoldPoint) -> Self {
        Self {
            anchor_a: Vec2::from(raw.anchorA),
            anchor_b: Vec2::from(raw.anchorB),
            separation: raw.separation,
            normal_impulse: raw.normalImpulse,
            tangent_impulse: raw.tangentImpulse,
            total_normal_impulse: raw.totalNormalImpulse,
            normal_velocity: raw.normalVelocity,
            base_separation: raw.baseSeparation,
            id: raw.id,
            persisted: raw.persisted,
        }
    }
}

impl From<ManifoldPoint> for ffi::b2ManifoldPoint {
    #[inline]
    fn from(p: ManifoldPoint) -> Self {
        Self {
            anchorA: p.anchor_a.into(),
            anchorB: p.anchor_b.into(),
            separation: p.separation,
            normalImpulse: p.normal_impulse,
            tangentImpulse: p.tangent_impulse,
            totalNormalImpulse: p.total_normal_impulse,
            normalVelocity: p.normal_velocity,
            baseSeparation: p.base_separation,
            id: p.id,
            persisted: p.persisted,
        }
    }
}

/// Runtime contact manifold between two shapes (world-space normal, body-CoM-relative anchors).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Manifold {
    pub normal: Vec2,
    pub rolling_impulse: f32,
    pub points: [ManifoldPoint; MAX_MANIFOLD_POINTS],
    pub point_count: usize,
}

impl Manifold {
    #[inline]
    #[must_use]
    pub fn points(&self) -> &[ManifoldPoint] {
        let count = self.point_count.min(MAX_MANIFOLD_POINTS);
        &self.points[..count]
    }

    #[inline]
    #[must_use]
    pub fn points_mut(&mut self) -> &mut [ManifoldPoint] {
        let count = self.point_count.min(MAX_MANIFOLD_POINTS);
        &mut self.points[..count]
    }
}

impl From<ffi::b2Manifold> for Manifold {
    #[inline]
    fn from(raw: ffi::b2Manifold) -> Self {
        Self {
            normal: Vec2::from(raw.normal),
            rolling_impulse: raw.rollingImpulse,
            points: [
                ManifoldPoint::from(raw.points[0]),
                ManifoldPoint::from(raw.points[1]),
            ],
            point_count: raw.pointCount.clamp(0, MAX_MANIFOLD_POINTS as i32) as usize,
        }
    }
}

impl From<Manifold> for ffi::b2Manifold {
    #[inline]
    fn from(m: Manifold) -> Self {
        Self {
            normal: m.normal.into(),
            rollingImpulse: m.rolling_impulse,
            points: [m.points[0].into(), m.points[1].into()],
            pointCount: m.point_count.min(MAX_MANIFOLD_POINTS) as i32,
        }
    }
}

/// Single point in a standalone [`LocalManifold`] (expressed in shape A's local frame).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LocalManifoldPoint {
    pub point: Vec2,
    pub separation: f32,
    pub id: u16,
}

impl From<ffi::b2LocalManifoldPoint> for LocalManifoldPoint {
    #[inline]
    fn from(raw: ffi::b2LocalManifoldPoint) -> Self {
        Self {
            point: Vec2::from(raw.point),
            separation: raw.separation,
            id: raw.id,
        }
    }
}

/// Contact manifold returned by standalone narrow-phase collision functions (in shape A's frame).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LocalManifold {
    pub normal: Vec2,
    pub points: [LocalManifoldPoint; MAX_MANIFOLD_POINTS],
    pub point_count: usize,
}

impl LocalManifold {
    #[inline]
    #[must_use]
    pub fn points(&self) -> &[LocalManifoldPoint] {
        let count = self.point_count.min(MAX_MANIFOLD_POINTS);
        &self.points[..count]
    }
}

impl From<ffi::b2LocalManifold> for LocalManifold {
    #[inline]
    fn from(raw: ffi::b2LocalManifold) -> Self {
        Self {
            normal: Vec2::from(raw.normal),
            points: [
                LocalManifoldPoint::from(raw.points[0]),
                LocalManifoldPoint::from(raw.points[1]),
            ],
            point_count: raw.pointCount.clamp(0, MAX_MANIFOLD_POINTS as i32) as usize,
        }
    }
}

/// Snapshot of a contact between two shapes. The normal points from shape A to shape B.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ContactData {
    pub contact_id: ContactId,
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub manifold: Manifold,
}

impl ContactData {
    pub(crate) fn from_raw(world: &World, raw: ffi::b2ContactData) -> Self {
        Self {
            contact_id: world.wrap_contact(raw.contactId),
            shape_a: world.wrap_shape(raw.shapeIdA),
            shape_b: world.wrap_shape(raw.shapeIdB),
            manifold: raw.manifold.into(),
        }
    }
}

impl World {
    /// Copy a live contact's data. It may currently have no touching points.
    #[must_use]
    pub fn contact_data(&self, id: ContactId) -> Option<ContactData> {
        self.try_contact_data(id).ok()
    }

    /// Copy a contact's data, returning an error for a foreign or stale ID.
    pub fn try_contact_data(&self, id: ContactId) -> crate::Result<ContactData> {
        let raw = self.check_contact(id)?;
        Ok(ContactData::from_raw(self, unsafe {
            ffi::b2Contact_GetData(raw)
        }))
    }
}
