//! Continuous buoyancy and wind on dynamic shapes.

use bevy_ecs::{entity_disabling::Disabled, prelude::*};
use bevy_math::Vec2;
use bevy_transform::components::Transform;
use boxdd::{Polygon, Position, QueryFilter, ShapeId, ShapeProxy, World};

use crate::{
    BoxddPhysicsWorld, RigidBody,
    math::{native, nonnegative},
    origin::VolumeCenters,
};

/// A water surface with a Bevy-local point and a nonzero normal pointing out of the water.
/// The normal is normalized before use.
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

impl WaterSurface {
    fn valid_coefficients(&self) -> bool {
        self.velocity.is_finite()
            && nonnegative(self.density)
            && nonnegative(self.linear_drag)
            && nonnegative(self.angular_drag)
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
        let normal = water.normal.normalize_or_zero();
        if !water.position.is_finite()
            || !position.is_finite()
            || !water.normal.is_finite()
            || normal == Vec2::ZERO
            || !water.valid_coefficients()
        {
            log::warn!(
                "WaterSurface on shape {id:?}: invalid position, normal, velocity, density, or drag"
            );
            return;
        }
        apply_water(self.parts_mut().0, id, water, position, native(normal));
    }

    /// Add drag and lift to a shape for the next simulation step.
    pub fn apply_wind(&mut self, id: ShapeId, velocity: Vec2, drag: f32, lift: f32, wake: bool) {
        if !valid_wind(velocity, drag, lift) {
            log::warn!("Wind on shape {id:?}: invalid velocity, drag, or lift");
            return;
        }
        apply_wind(self.parts_mut().0, id, velocity, drag, lift, wake);
    }
}

type VolumeInputs<'a, V> = (Entity, &'a V, &'a Transform, Has<RigidBody>);
type RootVolume = (Without<ChildOf>, Without<Disabled>);

pub(crate) fn apply_volumes(
    mut physics: ResMut<BoxddPhysicsWorld>,
    positions: Res<crate::bodies::BodyPositions>,
    centers: Res<VolumeCenters>,
    water: Query<VolumeInputs<BuoyancyVolume>, RootVolume>,
    wind: Query<VolumeInputs<WindZone>, RootVolume>,
    mut hits: Local<Vec<ShapeId>>,
) {
    let origin = physics.origin;
    let (world, links) = physics.parts_mut();
    let center = |world: &World, entity, local, attached| {
        if attached {
            links
                .bodies
                .get(&entity)
                .and_then(|entry| world.body(entry.id))
                .map(|body| body.position())
                .or_else(|| positions.0.get(&entity).map(|saved| saved.absolute))
        } else {
            Some(centers.absolute(entity, local, origin))
        }
    };
    for (entity, volume, transform, attached) in &water {
        let Some(region) = region(volume.half_extents, entity, "BuoyancyVolume") else {
            continue;
        };
        let Some(center) = center(world, entity, transform.translation.truncate(), attached) else {
            continue;
        };
        let position = center + boxdd::Vec2::new(0.0, volume.half_extents.y);
        let surface = WaterSurface {
            density: volume.density,
            velocity: volume.velocity,
            linear_drag: volume.linear_drag,
            angular_drag: volume.angular_drag,
            wake: volume.wake,
            ..WaterSurface::default()
        };
        if !position.is_finite()
            || !center.to_vec2_lossy().is_finite()
            || !surface.valid_coefficients()
        {
            log::warn!("BuoyancyVolume on {entity}: invalid position, velocity, density, or drag");
            continue;
        }
        world.overlap_shape_into(center, &region, volume.filter, &mut hits);
        for &id in hits.iter() {
            apply_water(world, id, &surface, position, boxdd::Vec2::Y);
        }
    }
    for (entity, zone, transform, attached) in &wind {
        let Some(region) = region(zone.half_extents, entity, "WindZone") else {
            continue;
        };
        let Some(center) = center(world, entity, transform.translation.truncate(), attached) else {
            continue;
        };
        if !center.to_vec2_lossy().is_finite() || !valid_wind(zone.velocity, zone.drag, zone.lift) {
            log::warn!("WindZone on {entity}: invalid position, velocity, drag, or lift");
            continue;
        }
        world.overlap_shape_into(center, &region, zone.filter, &mut hits);
        for &id in hits.iter() {
            apply_wind(world, id, zone.velocity, zone.drag, zone.lift, zone.wake);
        }
    }
}

fn region(half_extents: Vec2, entity: Entity, kind: &str) -> Option<ShapeProxy> {
    match Polygon::try_box(half_extents.x, half_extents.y) {
        Ok(polygon) => Some(ShapeProxy::from_polygon(&polygon)),
        Err(error) => {
            log::warn!("{kind} on {entity}: {error}");
            None
        }
    }
}

fn valid_wind(velocity: Vec2, drag: f32, lift: f32) -> bool {
    velocity.is_finite() && nonnegative(drag) && lift.is_finite()
}

fn apply_wind(world: &mut World, id: ShapeId, velocity: Vec2, drag: f32, lift: f32, wake: bool) {
    if let Some(mut shape) = world.shape_mut(id)
        && !shape.is_sensor()
    {
        shape.apply_wind(native(velocity), drag, lift, wake);
    }
}

fn apply_water(
    world: &mut World,
    id: ShapeId,
    water: &WaterSurface,
    position: Position,
    normal: boxdd::Vec2,
) {
    if let Some(mut shape) = world.shape_mut(id)
        && !shape.is_sensor()
    {
        shape.apply_buoyancy(
            normal,
            position,
            water.density,
            native(water.velocity),
            water.linear_drag,
            water.angular_drag,
            water.wake,
        );
    }
}
