//! Continuous buoyancy and wind on dynamic shapes.

use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;
use boxdd::{Polygon, QueryFilter, ShapeId, ShapeProxy};

use crate::{BoxddPhysicsWorld, math::native};

/// A water surface with a Bevy-local point and a unit normal pointing out of the water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterSurface {
    pub position: Vec2,
    pub normal: Vec2,
    pub density: f32,
    pub velocity: Vec2,
    pub linear_drag: f32,
    pub angular_drag: f32,
    pub wake: bool,
}

impl Default for WaterSurface {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            normal: Vec2::Y,
            density: 1.0,
            velocity: Vec2::ZERO,
            linear_drag: 1.0,
            angular_drag: 1.0,
            wake: true,
        }
    }
}

/// Applies buoyancy once per fixed step to shapes overlapping an axis-aligned region. The top
/// edge is the water surface. The root entity's XY translation sets the region center.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform)]
pub struct BuoyancyVolume {
    pub half_extents: Vec2,
    pub density: f32,
    pub velocity: Vec2,
    pub linear_drag: f32,
    pub angular_drag: f32,
    pub filter: QueryFilter,
    pub wake: bool,
}

impl Default for BuoyancyVolume {
    fn default() -> Self {
        let surface = WaterSurface::default();
        Self {
            half_extents: Vec2::ONE,
            density: surface.density,
            velocity: surface.velocity,
            linear_drag: surface.linear_drag,
            angular_drag: surface.angular_drag,
            filter: QueryFilter::default(),
            wake: surface.wake,
        }
    }
}

/// Applies aerodynamic drag and lift within an axis-aligned region centered on the root entity.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform)]
pub struct WindZone {
    pub half_extents: Vec2,
    pub velocity: Vec2,
    pub drag: f32,
    pub lift: f32,
    pub filter: QueryFilter,
    pub wake: bool,
}

impl Default for WindZone {
    fn default() -> Self {
        Self {
            half_extents: Vec2::ONE,
            velocity: Vec2::ZERO,
            drag: 1.0,
            lift: 0.0,
            filter: QueryFilter::default(),
            wake: true,
        }
    }
}

impl BoxddPhysicsWorld {
    /// Add buoyancy and drag to a shape for the next simulation step.
    pub fn apply_buoyancy(&mut self, id: ShapeId, water: &WaterSurface) {
        let position = self.to_world(water.position);
        if let Some(mut shape) = self.parts_mut().0.shape_mut(id)
            && !shape.is_sensor()
        {
            shape.apply_buoyancy(
                native(water.normal),
                position,
                water.density,
                native(water.velocity),
                water.linear_drag,
                water.angular_drag,
                water.wake,
            );
        }
    }

    /// Add drag and lift to a shape for the next simulation step.
    pub fn apply_wind(&mut self, id: ShapeId, velocity: Vec2, drag: f32, lift: f32, wake: bool) {
        if let Some(mut shape) = self.parts_mut().0.shape_mut(id)
            && !shape.is_sensor()
        {
            shape.apply_wind(native(velocity), drag, lift, wake);
        }
    }
}

pub(crate) fn apply_volumes(
    mut physics: ResMut<BoxddPhysicsWorld>,
    water: Query<(&BuoyancyVolume, &Transform), Without<ChildOf>>,
    wind: Query<(&WindZone, &Transform), Without<ChildOf>>,
    mut hits: Local<Vec<ShapeId>>,
) {
    for (volume, transform) in &water {
        let center = transform.translation.truncate();
        let Some(proxy) = region(volume.half_extents) else {
            log::warn!("BuoyancyVolume requires positive finite half_extents");
            continue;
        };
        if !center.is_finite() {
            continue;
        }
        let surface = WaterSurface {
            position: center + Vec2::Y * volume.half_extents.y,
            normal: Vec2::Y,
            density: volume.density,
            velocity: volume.velocity,
            linear_drag: volume.linear_drag,
            angular_drag: volume.angular_drag,
            wake: volume.wake,
        };
        let origin = physics.to_world(center);
        physics
            .parts_mut()
            .0
            .overlap_shape_into(origin, &proxy, volume.filter, &mut hits);
        for &id in hits.iter() {
            physics.apply_buoyancy(id, &surface);
        }
    }
    for (zone, transform) in &wind {
        let center = transform.translation.truncate();
        let Some(proxy) = region(zone.half_extents) else {
            log::warn!("WindZone requires positive finite half_extents");
            continue;
        };
        if !center.is_finite() {
            continue;
        }
        let origin = physics.to_world(center);
        physics
            .parts_mut()
            .0
            .overlap_shape_into(origin, &proxy, zone.filter, &mut hits);
        for &id in hits.iter() {
            physics.apply_wind(id, zone.velocity, zone.drag, zone.lift, zone.wake);
        }
    }
}

fn region(half_extents: Vec2) -> Option<ShapeProxy> {
    (half_extents.is_finite() && half_extents.min_element() > 0.0)
        .then(|| ShapeProxy::from_polygon(&Polygon::box_(half_extents.x, half_extents.y)))
}
