use core::fmt;
use std::borrow::Borrow;

use boxdd_sys::ffi;

use super::{Capsule, ChainSegment, Circle, Polygon, Segment, ShapeDef, ShapeProxy, ShapeType};
use crate::body::{BodyMut, BodyRef};
use crate::contact::ContactData;
use crate::core::ffi_vec::collect_ffi_vec;
use crate::core::global::{huge_length, length_units_per_meter, linear_slop};
use crate::core::user_data::UserDataKind;
use crate::error::{Error, Result};
use crate::filter::Filter;
use crate::id::{BodyId, ChainId, ShapeId};
use crate::math::{Aabb, Position, Vec2, WorldTransform, is_non_negative};
use crate::tuning::{MassData, SurfaceMaterial};
use crate::world::World;

/// Result of a cast against a shape in a world.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WorldCastOutput {
    pub normal: Vec2,
    pub point: Position,
    pub fraction: f32,
    pub iterations: i32,
    pub hit: bool,
}

impl From<ffi::b2WorldCastOutput> for WorldCastOutput {
    fn from(raw: ffi::b2WorldCastOutput) -> Self {
        Self {
            normal: raw.normal.into(),
            point: raw.point.into(),
            fraction: raw.fraction,
            iterations: raw.iterations,
            hit: raw.hit,
        }
    }
}

/// Shared access to a live collision shape.
#[derive(Copy, Clone)]
pub struct ShapeRef<'w> {
    world: &'w World,
    id: ShapeId,
}

/// Exclusive access to a live collision shape.
pub struct ShapeMut<'w> {
    world: &'w mut World,
    id: ShapeId,
}

impl fmt::Debug for ShapeRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ShapeRef")
            .field("id", &self.id)
            .finish()
    }
}

impl fmt::Debug for ShapeMut<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ShapeMut")
            .field("id", &self.id)
            .finish()
    }
}

impl World {
    /// Destroy an independent shape. Chain segments must be destroyed through their chain.
    pub fn destroy_shape(&mut self, id: ShapeId, update_body_mass: bool) -> Result<()> {
        self.try_shape_mut(id)?.destroy(update_body_mass)
    }

    #[must_use]
    pub fn shape(&self, id: ShapeId) -> Option<ShapeRef<'_>> {
        self.try_shape(id).ok()
    }

    #[must_use]
    pub fn shape_mut(&mut self, id: ShapeId) -> Option<ShapeMut<'_>> {
        self.try_shape_mut(id).ok()
    }

    pub fn try_shape(&self, id: ShapeId) -> Result<ShapeRef<'_>> {
        self.check_shape(id)?;
        Ok(ShapeRef { world: self, id })
    }

    pub fn try_shape_mut(&mut self, id: ShapeId) -> Result<ShapeMut<'_>> {
        self.check_shape(id)?;
        Ok(ShapeMut { world: self, id })
    }
}

impl<'w> ShapeRef<'w> {
    #[must_use]
    pub const fn id(&self) -> ShapeId {
        self.id
    }

    #[must_use]
    pub const fn world(&self) -> &'w World {
        self.world
    }

    fn raw(&self) -> ffi::b2ShapeId {
        self.id.into_raw()
    }

    #[must_use]
    pub fn body_id(&self) -> BodyId {
        self.world
            .wrap_body(unsafe { ffi::b2Shape_GetBody(self.raw()) })
    }

    /// The body that owns this shape.
    #[must_use]
    pub fn body(&self) -> BodyRef<'w> {
        self.world
            .body(self.body_id())
            .expect("shape owner is live")
    }

    #[must_use]
    pub fn parent_chain(&self) -> Option<ChainId> {
        let raw = unsafe { ffi::b2Shape_GetParentChain(self.raw()) };
        (raw.index1 != 0).then(|| self.world.wrap_chain(raw))
    }

    #[must_use]
    pub fn is_sensor(&self) -> bool {
        unsafe { ffi::b2Shape_IsSensor(self.raw()) }
    }

    #[must_use]
    pub fn shape_type(&self) -> ShapeType {
        ShapeType::from_raw(unsafe { ffi::b2Shape_GetType(self.raw()) })
            .expect("unknown Box2D shape type")
    }

    #[must_use]
    pub fn density(&self) -> f32 {
        unsafe { ffi::b2Shape_GetDensity(self.raw()) }
    }

    #[must_use]
    pub fn friction(&self) -> f32 {
        unsafe { ffi::b2Shape_GetFriction(self.raw()) }
    }

    #[must_use]
    pub fn restitution(&self) -> f32 {
        unsafe { ffi::b2Shape_GetRestitution(self.raw()) }
    }

    #[must_use]
    pub fn user_material_id(&self) -> u64 {
        unsafe { ffi::b2Shape_GetUserMaterial(self.raw()) }
    }

    #[must_use]
    pub fn surface_material(&self) -> SurfaceMaterial {
        unsafe { ffi::b2Shape_GetSurfaceMaterial(self.raw()) }.into()
    }

    #[must_use]
    pub fn filter(&self) -> Filter {
        unsafe { ffi::b2Shape_GetFilter(self.raw()) }.into()
    }

    #[must_use]
    pub fn are_sensor_events_enabled(&self) -> bool {
        unsafe { ffi::b2Shape_AreSensorEventsEnabled(self.raw()) }
    }

    #[must_use]
    pub fn are_contact_events_enabled(&self) -> bool {
        unsafe { ffi::b2Shape_AreContactEventsEnabled(self.raw()) }
    }

    #[must_use]
    pub fn are_hit_events_enabled(&self) -> bool {
        unsafe { ffi::b2Shape_AreHitEventsEnabled(self.raw()) }
    }

    #[must_use]
    pub fn are_pre_solve_events_enabled(&self) -> bool {
        unsafe { ffi::b2Shape_ArePreSolveEventsEnabled(self.raw()) }
    }

    #[must_use]
    pub fn test_point(&self, point: impl Into<Position>) -> bool {
        let point = point.into();
        assert!(
            self.body()
                .transform()
                .inv_transform_point(point)
                .is_finite(),
            "invalid shape test point"
        );
        unsafe { ffi::b2Shape_TestPoint(self.raw(), point.into()) }
    }

    /// Cast against this shape. Panics if the ray cannot be represented in its local frame.
    #[must_use]
    pub fn cast_ray(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
    ) -> WorldCastOutput {
        let origin = origin.into();
        let translation = translation.into();
        let relative_origin = self.body().transform().inv_transform_point(origin);
        assert!(
            origin.is_finite() && translation.is_finite() && relative_origin.is_finite(),
            "invalid ray for shape's local frame"
        );
        unsafe { ffi::b2Shape_CastRay(self.raw(), origin.into(), translation.into()) }.into()
    }

    #[must_use]
    pub fn bounds(&self) -> Aabb {
        unsafe { ffi::b2Shape_GetBounds(self.raw()) }.into()
    }

    #[must_use]
    pub fn mass_data(&self) -> MassData {
        unsafe { ffi::b2Shape_ComputeMassData(self.raw()) }.into()
    }

    /// Panics if the target is non-finite or too far away for the local distance solver.
    #[must_use]
    pub fn closest_point(&self, target: impl Into<Position>) -> Position {
        let target = target.into();
        let relative_target = self.body().transform().inv_transform_point(target);
        assert!(
            target.is_finite()
                && self
                    .geometry_proxy()
                    .points()
                    .iter()
                    .all(|&point| { point.distance_squared(relative_target) <= f32::MAX / 4.0 }),
            "target is outside the shape's local distance range"
        );
        unsafe { ffi::b2Shape_GetClosestPoint(self.raw(), target.into()) }.into()
    }

    #[must_use]
    pub fn sensor_capacity(&self) -> usize {
        unsafe { ffi::b2Shape_GetSensorCapacity(self.raw()) as usize }
    }

    /// Visitors from the last sensor update. An ID can outlive its visitor shape.
    #[must_use]
    pub fn sensor_data(&self) -> Vec<ShapeId> {
        // SAFETY: Box2D fills the prefix it reports, up to `capacity` visitor IDs.
        unsafe {
            collect_ffi_vec(self.sensor_capacity() as i32, |out, capacity| {
                ffi::b2Shape_GetSensorData(self.raw(), out, capacity)
            })
        }
        .into_iter()
        .map(|raw| self.world.wrap_shape(raw))
        .collect()
    }

    #[must_use]
    pub fn contact_capacity(&self) -> usize {
        unsafe { ffi::b2Shape_GetContactCapacity(self.raw()) as usize }
    }

    #[must_use]
    pub fn contact_data(&self) -> Vec<ContactData> {
        // SAFETY: Box2D fills the prefix it reports, up to `capacity` contacts.
        unsafe {
            collect_ffi_vec(self.contact_capacity() as i32, |out, capacity| {
                ffi::b2Shape_GetContactData(self.raw(), out, capacity)
            })
        }
        .into_iter()
        .map(|raw| ContactData::from_raw(self.world, raw))
        .collect()
    }

    #[must_use]
    pub fn user_data<T: 'static>(&self) -> Option<&'w T> {
        self.world.user_data_store().get(
            UserDataKind::Shape,
            self.id.index1(),
            self.id.generation(),
        )
    }

    fn geometry_proxy(&self) -> ShapeProxy {
        match self.shape_type() {
            ShapeType::Circle => self.circle().unwrap().proxy(),
            ShapeType::Capsule => self.capsule().unwrap().proxy(),
            ShapeType::Segment => self.segment().unwrap().proxy(),
            ShapeType::Polygon => self.polygon().unwrap().proxy(),
            ShapeType::ChainSegment => self.chain_segment().unwrap().proxy(),
        }
    }

    pub(crate) fn valid_bounds_at(&self, transform: WorldTransform) -> bool {
        let proxy = self.geometry_proxy();
        valid_world_bounds(proxy.points(), proxy.radius(), transform)
    }

    fn valid_mass_at(&self, density: f32) -> bool {
        match self.shape_type() {
            ShapeType::Circle => valid_shape_mass(self.circle().unwrap(), density),
            ShapeType::Capsule => valid_shape_mass(self.capsule().unwrap(), density),
            ShapeType::Polygon => valid_shape_mass(self.polygon().unwrap(), density),
            ShapeType::Segment | ShapeType::ChainSegment => is_non_negative(density),
        }
    }

    fn radius_about(&self, center: Vec2) -> f32 {
        let proxy = self.geometry_proxy();
        proxy
            .points()
            .iter()
            .map(|&point| point.distance_squared(center))
            .fold(0.0, f32::max)
            .sqrt()
            + proxy.radius()
    }
}

impl ShapeMut<'_> {
    #[must_use]
    pub fn as_ref(&self) -> ShapeRef<'_> {
        ShapeRef {
            world: self.world,
            id: self.id,
        }
    }

    #[must_use]
    pub const fn id(&self) -> ShapeId {
        self.id
    }

    #[must_use]
    pub fn world(&self) -> &World {
        self.as_ref().world()
    }

    fn raw(&self) -> ffi::b2ShapeId {
        self.id.into_raw()
    }

    #[must_use]
    pub fn body_id(&self) -> BodyId {
        self.as_ref().body_id()
    }

    #[must_use]
    pub fn body(&self) -> BodyRef<'_> {
        self.as_ref().body()
    }

    #[must_use]
    pub fn parent_chain(&self) -> Option<ChainId> {
        self.as_ref().parent_chain()
    }

    #[must_use]
    pub fn is_sensor(&self) -> bool {
        self.as_ref().is_sensor()
    }

    #[must_use]
    pub fn shape_type(&self) -> ShapeType {
        self.as_ref().shape_type()
    }

    #[must_use]
    pub fn density(&self) -> f32 {
        self.as_ref().density()
    }

    #[must_use]
    pub fn friction(&self) -> f32 {
        self.as_ref().friction()
    }

    #[must_use]
    pub fn restitution(&self) -> f32 {
        self.as_ref().restitution()
    }

    #[must_use]
    pub fn user_material_id(&self) -> u64 {
        self.as_ref().user_material_id()
    }

    #[must_use]
    pub fn surface_material(&self) -> SurfaceMaterial {
        self.as_ref().surface_material()
    }

    #[must_use]
    pub fn filter(&self) -> Filter {
        self.as_ref().filter()
    }

    #[must_use]
    pub fn are_sensor_events_enabled(&self) -> bool {
        self.as_ref().are_sensor_events_enabled()
    }

    #[must_use]
    pub fn are_contact_events_enabled(&self) -> bool {
        self.as_ref().are_contact_events_enabled()
    }

    #[must_use]
    pub fn are_hit_events_enabled(&self) -> bool {
        self.as_ref().are_hit_events_enabled()
    }

    #[must_use]
    pub fn are_pre_solve_events_enabled(&self) -> bool {
        self.as_ref().are_pre_solve_events_enabled()
    }

    #[must_use]
    pub fn test_point(&self, point: impl Into<Position>) -> bool {
        self.as_ref().test_point(point)
    }

    #[must_use]
    pub fn cast_ray(
        &self,
        origin: impl Into<Position>,
        translation: impl Into<Vec2>,
    ) -> WorldCastOutput {
        self.as_ref().cast_ray(origin, translation)
    }

    #[must_use]
    pub fn bounds(&self) -> Aabb {
        self.as_ref().bounds()
    }

    #[must_use]
    pub fn mass_data(&self) -> MassData {
        self.as_ref().mass_data()
    }

    #[must_use]
    pub fn closest_point(&self, target: impl Into<Position>) -> Position {
        self.as_ref().closest_point(target)
    }

    #[must_use]
    pub fn sensor_capacity(&self) -> usize {
        self.as_ref().sensor_capacity()
    }

    #[must_use]
    pub fn sensor_data(&self) -> Vec<ShapeId> {
        self.as_ref().sensor_data()
    }

    #[must_use]
    pub fn contact_capacity(&self) -> usize {
        self.as_ref().contact_capacity()
    }

    #[must_use]
    pub fn contact_data(&self) -> Vec<ContactData> {
        self.as_ref().contact_data()
    }

    #[must_use]
    pub fn user_data<T: 'static>(&self) -> Option<&T> {
        self.as_ref().user_data()
    }

    pub fn set_density(&mut self, density: f32, update_body_mass: bool) {
        if self.as_ref().valid_mass_at(density) {
            unsafe { ffi::b2Shape_SetDensity(self.raw(), density, update_body_mass) };
        }
    }

    pub fn set_friction(&mut self, friction: f32) {
        if is_non_negative(friction) {
            unsafe { ffi::b2Shape_SetFriction(self.raw(), friction) };
        }
    }

    pub fn set_restitution(&mut self, restitution: f32) {
        if is_non_negative(restitution) {
            unsafe { ffi::b2Shape_SetRestitution(self.raw(), restitution) };
        }
    }

    pub fn set_user_material_id(&mut self, material: u64) {
        unsafe { ffi::b2Shape_SetUserMaterial(self.raw(), material) };
    }

    pub fn set_surface_material(&mut self, material: SurfaceMaterial) {
        if valid_material(material) {
            unsafe { ffi::b2Shape_SetSurfaceMaterial(self.raw(), &material.into()) };
        }
    }

    pub fn set_filter(&mut self, filter: Filter) {
        unsafe { ffi::b2Shape_SetFilter(self.raw(), filter.into()) };
    }

    pub fn enable_sensor_events(&mut self, flag: bool) {
        unsafe { ffi::b2Shape_EnableSensorEvents(self.raw(), flag) };
    }

    pub fn enable_contact_events(&mut self, flag: bool) {
        unsafe { ffi::b2Shape_EnableContactEvents(self.raw(), flag) };
    }

    pub fn enable_hit_events(&mut self, flag: bool) {
        unsafe { ffi::b2Shape_EnableHitEvents(self.raw(), flag) };
    }

    pub fn enable_pre_solve_events(&mut self, flag: bool) {
        unsafe { ffi::b2Shape_EnablePreSolveEvents(self.raw(), flag) };
    }

    /// Apply aerodynamic drag and lift using a world-space wind velocity.
    pub fn apply_wind(&mut self, wind: impl Into<Vec2>, drag: f32, lift: f32, wake: bool) {
        let wind = wind.into();
        if !wind.length_squared().is_finite() || !is_non_negative(drag) || !lift.is_finite() {
            return;
        }
        let body = self.body();
        let radius = self.as_ref().radius_about(body.local_center_of_mass());
        let speed = wind.length()
            + drag * (body.linear_velocity().length() + body.angular_velocity().abs() * radius);
        let units = length_units_per_meter();
        let air_density = 1.225 / (units * units * units);
        let force = (air_density * 8.0 * radius) * speed * speed * (1.0 + lift.abs());
        if (speed * speed).is_finite() && force.is_finite() && (force * radius).is_finite() {
            unsafe { ffi::b2Shape_ApplyWind(self.raw(), wind.into(), drag, lift, wake) };
        }
    }

    /// Apply buoyancy and drag to the submerged part of this shape. `water_normal` is a finite
    /// nonzero vector pointing out of the water and is normalized before use. `water_position`
    /// is any point on its surface. Density and drag coefficients must be finite and non-negative.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_buoyancy(
        &mut self,
        water_normal: impl Into<Vec2>,
        water_position: impl Into<Position>,
        density: f32,
        water_velocity: impl Into<Vec2>,
        linear_drag: f32,
        angular_drag: f32,
        wake: bool,
    ) {
        let water_normal = water_normal.into().normalize_or_zero();
        let water_position = water_position.into();
        let water_velocity = water_velocity.into();
        if water_normal == Vec2::ZERO
            || !water_position.is_finite()
            || !water_velocity.is_finite()
            || !is_non_negative(density)
            || !is_non_negative(linear_drag)
            || !is_non_negative(angular_drag)
        {
            return;
        }
        let body = self.body();
        let radius = self.as_ref().radius_about(body.local_center_of_mass());
        let area = (4.0 * radius) * radius;
        let displaced_mass = density * area;
        let flow_speed = (water_velocity - body.linear_velocity()).length()
            + body.angular_velocity().abs() * radius;
        let force = displaced_mass * self.world.gravity().length()
            + (linear_drag * displaced_mass) * flow_speed;
        let angular_torque =
            angular_drag * density * (area * radius * radius) * body.angular_velocity().abs();
        if !water_normal
            .dot(water_position - body.position())
            .is_finite()
            || !displaced_mass.is_finite()
            || !(force * radius + angular_torque).is_finite()
            || !force.is_finite()
        {
            return;
        }
        unsafe {
            ffi::b2Shape_ApplyBuoyancy(
                self.raw(),
                water_normal.into(),
                water_position.into(),
                density,
                water_velocity.into(),
                linear_drag,
                angular_drag,
                wake,
            )
        };
    }

    pub fn set_user_data<T: Send + 'static>(&mut self, value: T) {
        self.world.user_data_store_mut().set(
            UserDataKind::Shape,
            self.id.index1(),
            self.id.generation(),
            value,
        );
    }

    pub fn user_data_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.world.user_data_store_mut().get_mut(
            UserDataKind::Shape,
            self.id.index1(),
            self.id.generation(),
        )
    }

    pub fn take_user_data<T: 'static>(&mut self) -> Option<T> {
        self.world.user_data_store_mut().take(
            UserDataKind::Shape,
            self.id.index1(),
            self.id.generation(),
        )
    }

    pub fn clear_user_data(&mut self) {
        self.world.user_data_store_mut().remove(
            UserDataKind::Shape,
            self.id.index1(),
            self.id.generation(),
        );
    }

    pub fn destroy(mut self, update_body_mass: bool) -> Result<()> {
        self.ensure_independent()?;
        self.clear_user_data();
        unsafe { ffi::b2DestroyShape(self.raw(), update_body_mass) };
        Ok(())
    }

    fn ensure_independent(&self) -> Result<()> {
        if self.parent_chain().is_some() {
            Err(Error::ChainOwnedShape)
        } else {
            Ok(())
        }
    }
}

macro_rules! shape_geometry {
    ($kind:ident, $get:ident, $create:ident, $set:ident, $ffi_get:ident, $ffi_create:ident, $ffi_set:ident, $valid:ident, $from_raw:expr) => {
        impl World {
            /// Attach a shape to a live body in this world.
            pub fn $create(
                &mut self,
                body: BodyId,
                def: impl Borrow<ShapeDef>,
                geometry: impl Borrow<$kind>,
            ) -> Result<ShapeId> {
                self.try_body_mut(body)?.$create(def, geometry)
            }
        }

        impl BodyMut<'_> {
            /// Attach a shape to this body.
            pub fn $create(
                &mut self,
                def: impl Borrow<ShapeDef>,
                geometry: impl Borrow<$kind>,
            ) -> Result<ShapeId> {
                let def = *def.borrow();
                let geometry = *geometry.borrow();
                let operation = concat!("BodyMut::", stringify!($create));
                if !is_non_negative(def.density) || !valid_material(def.material) {
                    return Err(Error::invalid_argument(
                        operation,
                        "invalid density or surface material",
                    ));
                }
                validate_geometry(geometry, $valid, def.density, self.transform(), operation)?;
                let raw = unsafe {
                    ffi::$ffi_create(self.id().into_raw(), &def.to_raw(), &geometry.into())
                };
                if raw.index1 == 0 {
                    return Err(Error::invalid_argument(
                        operation,
                        "shape definition rejected",
                    ));
                }
                Ok(self.world().wrap_shape(raw))
            }
        }

        impl ShapeRef<'_> {
            /// Copy the geometry if the shape has this type.
            #[must_use]
            pub fn $get(&self) -> Option<$kind> {
                (self.shape_type() == ShapeType::$kind)
                    .then(|| ($from_raw)(unsafe { ffi::$ffi_get(self.raw()) }))
            }
        }

        impl ShapeMut<'_> {
            /// Copy the geometry if the shape has this type.
            #[must_use]
            pub fn $get(&self) -> Option<$kind> {
                self.as_ref().$get()
            }

            /// Replace the geometry of an independent shape. Update the body's mass separately.
            pub fn $set(&mut self, geometry: impl Borrow<$kind>) -> Result<()> {
                self.ensure_independent()?;
                let geometry = *geometry.borrow();
                validate_geometry(
                    geometry,
                    $valid,
                    self.density(),
                    self.body().transform(),
                    concat!("ShapeMut::", stringify!($set)),
                )?;
                unsafe { ffi::$ffi_set(self.raw(), &geometry.into()) };
                Ok(())
            }
        }
    };
}

shape_geometry!(
    Circle,
    circle,
    create_circle_shape,
    set_circle,
    b2Shape_GetCircle,
    b2CreateCircleShape,
    b2Shape_SetCircle,
    valid_circle,
    Circle::from
);
shape_geometry!(
    Capsule,
    capsule,
    create_capsule_shape,
    set_capsule,
    b2Shape_GetCapsule,
    b2CreateCapsuleShape,
    b2Shape_SetCapsule,
    valid_capsule,
    Capsule::from
);
shape_geometry!(
    Segment,
    segment,
    create_segment_shape,
    set_segment,
    b2Shape_GetSegment,
    b2CreateSegmentShape,
    b2Shape_SetSegment,
    valid_segment,
    Segment::from
);
shape_geometry!(
    Polygon,
    polygon,
    create_polygon_shape,
    set_polygon,
    b2Shape_GetPolygon,
    b2CreatePolygonShape,
    b2Shape_SetPolygon,
    valid_polygon,
    Polygon::from_raw
);
shape_geometry!(
    ChainSegment,
    chain_segment,
    create_chain_segment_shape,
    set_chain_segment,
    b2Shape_GetChainSegment,
    b2CreateChainSegmentShape,
    b2Shape_SetChainSegment,
    valid_chain_segment,
    ChainSegment::from
);

pub(super) fn valid_material(material: SurfaceMaterial) -> bool {
    is_non_negative(material.friction)
        && is_non_negative(material.restitution)
        && is_non_negative(material.rolling_resistance)
        && material.tangent_speed.is_finite()
}

pub(super) fn points_separated(first: Vec2, second: Vec2) -> bool {
    let slop = linear_slop();
    let distance_squared = (second - first).length_squared();
    distance_squared.is_finite() && distance_squared > slop * slop
}

fn valid_circle(circle: Circle) -> bool {
    circle.is_valid()
}

fn valid_capsule(capsule: Capsule) -> bool {
    capsule.is_valid() && points_separated(capsule.center1, capsule.center2)
}

fn valid_segment(segment: Segment) -> bool {
    points_separated(segment.point1, segment.point2)
}

fn valid_chain_segment(segment: ChainSegment) -> bool {
    segment.ghost1.is_finite() && segment.ghost2.is_finite() && valid_segment(segment.segment)
}

fn valid_polygon(polygon: Polygon) -> bool {
    polygon.is_valid()
}

trait RuntimeGeometry: Copy {
    fn proxy(self) -> ShapeProxy;
    fn mass(self, density: f32) -> Option<MassData>;
}

macro_rules! solid_geometry {
    ($geometry:ty, $proxy:ident) => {
        impl RuntimeGeometry for $geometry {
            fn proxy(self) -> ShapeProxy {
                ShapeProxy::$proxy(&self)
            }

            fn mass(self, density: f32) -> Option<MassData> {
                self.try_mass(density)
            }
        }
    };
}

solid_geometry!(Circle, from_circle);
solid_geometry!(Capsule, from_capsule);
solid_geometry!(Polygon, from_polygon);

impl RuntimeGeometry for Segment {
    fn proxy(self) -> ShapeProxy {
        ShapeProxy::from_segment(&self)
    }

    fn mass(self, _density: f32) -> Option<MassData> {
        Some(MassData::default())
    }
}

impl RuntimeGeometry for ChainSegment {
    fn proxy(self) -> ShapeProxy {
        self.segment.proxy()
    }

    fn mass(self, density: f32) -> Option<MassData> {
        self.segment.mass(density)
    }
}

fn validate_geometry<Geometry: RuntimeGeometry>(
    geometry: Geometry,
    is_valid: impl FnOnce(Geometry) -> bool,
    density: f32,
    transform: WorldTransform,
    operation: &'static str,
) -> Result<()> {
    if !is_valid(geometry) || !valid_shape_mass(geometry, density) {
        return Err(Error::invalid_argument(
            operation,
            "invalid geometry or derived mass properties",
        ));
    }
    let proxy = geometry.proxy();
    if !valid_world_bounds(proxy.points(), proxy.radius(), transform) {
        return Err(Error::invalid_argument(
            operation,
            "shape bounds exceed the broad-phase range",
        ));
    }
    Ok(())
}

fn valid_shape_mass(geometry: impl RuntimeGeometry, density: f32) -> bool {
    geometry.mass(density).is_some_and(|mass| {
        mass.mass == 0.0
            || (mass.mass.recip().is_finite()
                && (mass.center * mass.mass).is_finite()
                && (mass.rotational_inertia + mass.mass * mass.center.length_squared()).is_finite())
    })
}

/// Check the fat bounds that Box2D stores in its float broad phase. Leave room for
/// outward rounding and the largest proxy margin even at double-precision coordinates.
pub(crate) fn valid_world_bounds(points: &[Vec2], radius: f32, transform: WorldTransform) -> bool {
    if !transform.is_valid() {
        return false;
    }
    let to_wide = |coordinate: Position| -> [f64; 2] {
        fn widen(value: impl Into<f64>) -> f64 {
            value.into()
        }
        [widen(coordinate.x), widen(coordinate.y)]
    };
    let mut lower = [f64::INFINITY; 2];
    let mut upper = [f64::NEG_INFINITY; 2];
    for &point in points {
        let world_point = transform.transform_point(point);
        if !world_point.is_finite() || !point.length_squared().is_finite() {
            return false;
        }
        let [world_x, world_y] = to_wide(world_point);
        lower = [lower[0].min(world_x), lower[1].min(world_y)];
        upper = [upper[0].max(world_x), upper[1].max(world_y)];
    }
    let skinned_radius = f64::from(radius) + f64::from(4.0 * linear_slop());
    let margin = 0.05 * length_units_per_meter();
    let lower = lower.map(|value| ((value - skinned_radius) as f32).next_down() - margin);
    let upper = upper.map(|value| ((value + skinned_radius) as f32).next_up() + margin);
    let aabb = Aabb::new(lower, upper);
    let span = aabb.upper - aabb.lower;
    let limit = huge_length();
    aabb.is_valid() && span.x < limit && span.y < limit
}
