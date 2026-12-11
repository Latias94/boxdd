use core::fmt;
use std::borrow::Borrow;
use std::ffi::CStr;

use boxdd_sys::ffi;

use super::def::{BodyDef, BodyType, body_name};
use crate::contact::ContactData;
use crate::core::callback_guard::check_not_in_callback;
use crate::core::ffi_vec::collect_ffi_vec;
use crate::core::user_data::UserDataKind;
use crate::error::{Error, Result};
use crate::id::{BodyId, JointId, ShapeId};
use crate::math::{Aabb, Position, Rot, Vec2, WorldTransform, atan2, is_non_negative};
use crate::shapes::valid_world_bounds;
use crate::tuning::MassData;
use crate::world::World;

/// Shared access to a live rigid body.
#[derive(Copy, Clone)]
pub struct BodyRef<'w> {
    world: &'w World,
    id: BodyId,
}

/// Exclusive access to a live rigid body.
pub struct BodyMut<'w> {
    world: &'w mut World,
    id: BodyId,
}

impl fmt::Debug for BodyRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BodyRef")
            .field("id", &self.id)
            .finish()
    }
}

impl fmt::Debug for BodyMut<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BodyMut")
            .field("id", &self.id)
            .finish()
    }
}

impl World {
    /// Create a rigid body from an owned or borrowed definition.
    ///
    /// # Panics
    /// Panics if the definition contains invalid values or the name contains a NUL byte.
    #[must_use]
    pub fn create_body(&mut self, def: impl Borrow<BodyDef>) -> BodyId {
        self.try_create_body(def).expect("invalid BodyDef")
    }

    /// Create a body after validating its definition and native coordinate range.
    pub fn try_create_body(&mut self, def: impl Borrow<BodyDef>) -> Result<BodyId> {
        const OPERATION: &str = "World::try_create_body";
        check_not_in_callback()?;
        let def = def.borrow();
        if !(valid_body_transform(WorldTransform::new(def.position, def.rotation))
            && def.linear_velocity.is_finite()
            && def.angular_velocity.is_finite()
            && def.gravity_scale.is_finite()
            && [
                def.linear_damping,
                def.angular_damping,
                def.sleep_threshold,
                def.safety_factor,
            ]
            .into_iter()
            .all(is_non_negative))
        {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid BodyDef or coordinates outside the native range",
            ));
        }
        let name = def.name.as_deref().map(body_name).transpose()?;
        let mut raw = def.to_raw();
        if let Some(name) = &name {
            raw.name = name.as_ptr();
        }
        let raw = unsafe { ffi::b2CreateBody(self.raw(), &raw) };
        if raw.index1 == 0 {
            return Err(Error::invalid_argument(
                OPERATION,
                "body definition rejected",
            ));
        }
        Ok(self.wrap_body(raw))
    }

    /// Destroy a body and its attached shapes, chains, and joints.
    pub fn destroy_body(&mut self, id: BodyId) -> bool {
        let Some(body) = self.body_mut(id) else {
            return false;
        };
        body.destroy();
        true
    }

    #[must_use]
    pub fn body(&self, id: BodyId) -> Option<BodyRef<'_>> {
        self.try_body(id).ok()
    }

    #[must_use]
    pub fn body_mut(&mut self, id: BodyId) -> Option<BodyMut<'_>> {
        self.try_body_mut(id).ok()
    }

    pub fn try_body(&self, id: BodyId) -> Result<BodyRef<'_>> {
        self.check_body(id)?;
        Ok(BodyRef { world: self, id })
    }

    pub fn try_body_mut(&mut self, id: BodyId) -> Result<BodyMut<'_>> {
        self.check_body(id)?;
        Ok(BodyMut { world: self, id })
    }
}

fn valid_body_transform(transform: WorldTransform) -> bool {
    valid_world_bounds(&[Vec2::ZERO], 0.0, transform)
}

impl<'w> BodyRef<'w> {
    #[must_use]
    pub const fn id(&self) -> BodyId {
        self.id
    }

    #[must_use]
    pub const fn world(&self) -> &'w World {
        self.world
    }

    fn raw(&self) -> ffi::b2BodyId {
        self.id.into_raw()
    }

    #[must_use]
    pub fn body_type(&self) -> BodyType {
        unsafe { ffi::b2Body_GetType(self.raw()) }.into()
    }

    /// The debug name. Unnamed bodies return an empty string.
    #[must_use]
    pub fn name(&self) -> &'w str {
        let name = unsafe { CStr::from_ptr(ffi::b2Body_GetName(self.raw())) };
        name.to_str().expect("body names are UTF-8")
    }

    #[must_use]
    pub fn position(&self) -> Position {
        unsafe { ffi::b2Body_GetPosition(self.raw()) }.into()
    }

    #[must_use]
    pub fn rotation(&self) -> Rot {
        unsafe { ffi::b2Body_GetRotation(self.raw()) }.into()
    }

    #[must_use]
    pub fn transform(&self) -> WorldTransform {
        unsafe { ffi::b2Body_GetTransform(self.raw()) }.into()
    }

    #[must_use]
    pub fn local_point(&self, point: impl Into<Position>) -> Vec2 {
        unsafe { ffi::b2Body_GetLocalPoint(self.raw(), point.into().into()) }.into()
    }

    #[must_use]
    pub fn world_point(&self, point: impl Into<Vec2>) -> Position {
        unsafe { ffi::b2Body_GetWorldPoint(self.raw(), point.into().into()) }.into()
    }

    #[must_use]
    pub fn local_vector(&self, vector: impl Into<Vec2>) -> Vec2 {
        unsafe { ffi::b2Body_GetLocalVector(self.raw(), vector.into().into()) }.into()
    }

    #[must_use]
    pub fn world_vector(&self, vector: impl Into<Vec2>) -> Vec2 {
        unsafe { ffi::b2Body_GetWorldVector(self.raw(), vector.into().into()) }.into()
    }

    #[must_use]
    pub fn linear_velocity(&self) -> Vec2 {
        unsafe { ffi::b2Body_GetLinearVelocity(self.raw()) }.into()
    }

    #[must_use]
    pub fn angular_velocity(&self) -> f32 {
        unsafe { ffi::b2Body_GetAngularVelocity(self.raw()) }
    }

    #[must_use]
    pub fn local_point_velocity(&self, point: impl Into<Vec2>) -> Vec2 {
        unsafe { ffi::b2Body_GetLocalPointVelocity(self.raw(), point.into().into()) }.into()
    }

    #[must_use]
    pub fn world_point_velocity(&self, point: impl Into<Position>) -> Vec2 {
        unsafe { ffi::b2Body_GetWorldPointVelocity(self.raw(), point.into().into()) }.into()
    }

    #[must_use]
    pub fn mass(&self) -> f32 {
        unsafe { ffi::b2Body_GetMass(self.raw()) }
    }

    #[must_use]
    pub fn rotational_inertia(&self) -> f32 {
        unsafe { ffi::b2Body_GetRotationalInertia(self.raw()) }
    }

    #[must_use]
    pub fn local_center_of_mass(&self) -> Vec2 {
        unsafe { ffi::b2Body_GetLocalCenter(self.raw()) }.into()
    }

    #[must_use]
    pub fn world_center_of_mass(&self) -> Position {
        unsafe { ffi::b2Body_GetWorldCenter(self.raw()) }.into()
    }

    #[must_use]
    pub fn mass_data(&self) -> MassData {
        unsafe { ffi::b2Body_GetMassData(self.raw()) }.into()
    }

    #[must_use]
    pub fn linear_damping(&self) -> f32 {
        unsafe { ffi::b2Body_GetLinearDamping(self.raw()) }
    }

    #[must_use]
    pub fn angular_damping(&self) -> f32 {
        unsafe { ffi::b2Body_GetAngularDamping(self.raw()) }
    }

    #[must_use]
    pub fn gravity_scale(&self) -> f32 {
        unsafe { ffi::b2Body_GetGravityScale(self.raw()) }
    }

    #[must_use]
    pub fn is_awake(&self) -> bool {
        unsafe { ffi::b2Body_IsAwake(self.raw()) }
    }

    #[must_use]
    pub fn is_sleeping_enabled(&self) -> bool {
        unsafe { ffi::b2Body_IsSleepingEnabled(self.raw()) }
    }

    #[must_use]
    pub fn sleep_threshold(&self) -> f32 {
        unsafe { ffi::b2Body_GetSleepThreshold(self.raw()) }
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        unsafe { ffi::b2Body_IsEnabled(self.raw()) }
    }

    #[must_use]
    pub fn is_fixed_rotation(&self) -> bool {
        unsafe { ffi::b2Body_IsFixedRotation(self.raw()) }
    }

    #[must_use]
    pub fn is_bullet(&self) -> bool {
        unsafe { ffi::b2Body_IsBullet(self.raw()) }
    }

    #[must_use]
    pub fn is_contact_recycling_enabled(&self) -> bool {
        unsafe { ffi::b2Body_IsContactRecyclingEnabled(self.raw()) }
    }

    #[must_use]
    pub fn safety_factor(&self) -> f32 {
        unsafe { ffi::b2Body_GetSafetyFactor(self.raw()) }
    }

    #[must_use]
    pub fn min_extent(&self) -> f32 {
        unsafe { ffi::b2Body_GetMinExtent(self.raw()) }
    }

    #[must_use]
    pub fn max_extent(&self) -> f32 {
        unsafe { ffi::b2Body_GetMaxExtent(self.raw()) }
    }

    #[must_use]
    pub fn max_extent_from_origin(&self) -> f32 {
        unsafe { ffi::b2Body_GetMaxExtentFromOrigin(self.raw()) }
    }

    #[must_use]
    pub fn compute_bounds(&self) -> Aabb {
        unsafe { ffi::b2Body_ComputeBounds(self.raw()) }.into()
    }

    #[must_use]
    pub fn shape_count(&self) -> usize {
        unsafe { ffi::b2Body_GetShapeCount(self.raw()) as usize }
    }

    #[must_use]
    pub fn shapes(&self) -> Vec<ShapeId> {
        // SAFETY: Box2D fills the prefix it reports, up to `capacity` IDs.
        unsafe {
            collect_ffi_vec(self.shape_count() as i32, |out, capacity| {
                ffi::b2Body_GetShapes(self.raw(), out, capacity)
            })
        }
        .into_iter()
        .map(|raw| self.world.wrap_shape(raw))
        .collect()
    }

    #[must_use]
    pub fn joint_count(&self) -> usize {
        unsafe { ffi::b2Body_GetJointCount(self.raw()) as usize }
    }

    #[must_use]
    pub fn joints(&self) -> Vec<JointId> {
        // SAFETY: Box2D fills the prefix it reports, up to `capacity` IDs.
        unsafe {
            collect_ffi_vec(self.joint_count() as i32, |out, capacity| {
                ffi::b2Body_GetJoints(self.raw(), out, capacity)
            })
        }
        .into_iter()
        .map(|raw| self.world.wrap_joint(raw))
        .collect()
    }

    #[must_use]
    pub fn contact_capacity(&self) -> usize {
        unsafe { ffi::b2Body_GetContactCapacity(self.raw()) as usize }
    }

    #[must_use]
    pub fn contact_data(&self) -> Vec<ContactData> {
        // SAFETY: Box2D fills the prefix it reports, up to `capacity` contacts.
        unsafe {
            collect_ffi_vec(self.contact_capacity() as i32, |out, capacity| {
                ffi::b2Body_GetContactData(self.raw(), out, capacity)
            })
        }
        .into_iter()
        .map(|raw| ContactData::from_raw(self.world, raw))
        .collect()
    }

    #[must_use]
    pub fn user_data<T: 'static>(&self) -> Option<&'w T> {
        self.world
            .user_data_store()
            .get(UserDataKind::Body, self.id.index1(), self.id.generation())
    }
}

impl BodyMut<'_> {
    #[must_use]
    pub fn as_ref(&self) -> BodyRef<'_> {
        BodyRef {
            world: self.world,
            id: self.id,
        }
    }

    #[must_use]
    pub const fn id(&self) -> BodyId {
        self.id
    }

    #[must_use]
    pub fn world(&self) -> &World {
        self.as_ref().world()
    }

    fn raw(&self) -> ffi::b2BodyId {
        self.id.into_raw()
    }

    #[must_use]
    pub fn body_type(&self) -> BodyType {
        self.as_ref().body_type()
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.as_ref().name()
    }

    #[must_use]
    pub fn position(&self) -> Position {
        self.as_ref().position()
    }

    #[must_use]
    pub fn rotation(&self) -> Rot {
        self.as_ref().rotation()
    }

    #[must_use]
    pub fn transform(&self) -> WorldTransform {
        self.as_ref().transform()
    }

    #[must_use]
    pub fn local_point(&self, point: impl Into<Position>) -> Vec2 {
        self.as_ref().local_point(point)
    }

    #[must_use]
    pub fn world_point(&self, point: impl Into<Vec2>) -> Position {
        self.as_ref().world_point(point)
    }

    #[must_use]
    pub fn local_vector(&self, vector: impl Into<Vec2>) -> Vec2 {
        self.as_ref().local_vector(vector)
    }

    #[must_use]
    pub fn world_vector(&self, vector: impl Into<Vec2>) -> Vec2 {
        self.as_ref().world_vector(vector)
    }

    #[must_use]
    pub fn linear_velocity(&self) -> Vec2 {
        self.as_ref().linear_velocity()
    }

    #[must_use]
    pub fn angular_velocity(&self) -> f32 {
        self.as_ref().angular_velocity()
    }

    #[must_use]
    pub fn local_point_velocity(&self, point: impl Into<Vec2>) -> Vec2 {
        self.as_ref().local_point_velocity(point)
    }

    #[must_use]
    pub fn world_point_velocity(&self, point: impl Into<Position>) -> Vec2 {
        self.as_ref().world_point_velocity(point)
    }

    #[must_use]
    pub fn mass(&self) -> f32 {
        self.as_ref().mass()
    }

    #[must_use]
    pub fn rotational_inertia(&self) -> f32 {
        self.as_ref().rotational_inertia()
    }

    #[must_use]
    pub fn local_center_of_mass(&self) -> Vec2 {
        self.as_ref().local_center_of_mass()
    }

    #[must_use]
    pub fn world_center_of_mass(&self) -> Position {
        self.as_ref().world_center_of_mass()
    }

    #[must_use]
    pub fn mass_data(&self) -> MassData {
        self.as_ref().mass_data()
    }

    #[must_use]
    pub fn linear_damping(&self) -> f32 {
        self.as_ref().linear_damping()
    }

    #[must_use]
    pub fn angular_damping(&self) -> f32 {
        self.as_ref().angular_damping()
    }

    #[must_use]
    pub fn gravity_scale(&self) -> f32 {
        self.as_ref().gravity_scale()
    }

    #[must_use]
    pub fn is_awake(&self) -> bool {
        self.as_ref().is_awake()
    }

    #[must_use]
    pub fn is_sleeping_enabled(&self) -> bool {
        self.as_ref().is_sleeping_enabled()
    }

    #[must_use]
    pub fn sleep_threshold(&self) -> f32 {
        self.as_ref().sleep_threshold()
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.as_ref().is_enabled()
    }

    #[must_use]
    pub fn is_fixed_rotation(&self) -> bool {
        self.as_ref().is_fixed_rotation()
    }

    #[must_use]
    pub fn is_bullet(&self) -> bool {
        self.as_ref().is_bullet()
    }

    #[must_use]
    pub fn is_contact_recycling_enabled(&self) -> bool {
        self.as_ref().is_contact_recycling_enabled()
    }

    #[must_use]
    pub fn safety_factor(&self) -> f32 {
        self.as_ref().safety_factor()
    }

    #[must_use]
    pub fn min_extent(&self) -> f32 {
        self.as_ref().min_extent()
    }

    #[must_use]
    pub fn max_extent(&self) -> f32 {
        self.as_ref().max_extent()
    }

    #[must_use]
    pub fn max_extent_from_origin(&self) -> f32 {
        self.as_ref().max_extent_from_origin()
    }

    #[must_use]
    pub fn compute_bounds(&self) -> Aabb {
        self.as_ref().compute_bounds()
    }

    #[must_use]
    pub fn shape_count(&self) -> usize {
        self.as_ref().shape_count()
    }

    #[must_use]
    pub fn shapes(&self) -> Vec<ShapeId> {
        self.as_ref().shapes()
    }

    #[must_use]
    pub fn joint_count(&self) -> usize {
        self.as_ref().joint_count()
    }

    #[must_use]
    pub fn joints(&self) -> Vec<JointId> {
        self.as_ref().joints()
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

    pub fn set_type(&mut self, body_type: BodyType) {
        unsafe { ffi::b2Body_SetType(self.raw(), body_type.into()) };
    }

    /// Set the debug name. An empty string clears the name.
    pub fn set_name(&mut self, name: &str) -> Result<()> {
        let name = body_name(name)?;
        unsafe { ffi::b2Body_SetName(self.raw(), name.as_ptr()) };
        Ok(())
    }

    /// Move the body. A transform that would exceed the broad-phase bounds is ignored.
    pub fn set_transform(&mut self, position: impl Into<Position>, rotation: Rot) {
        let position = position.into();
        let transform = WorldTransform::new(position, rotation);
        if valid_body_transform(transform)
            && self.shapes().into_iter().all(|id| {
                self.world
                    .shape(id)
                    .expect("attached shape is live")
                    .valid_bounds_at(transform)
            })
        {
            unsafe { ffi::b2Body_SetTransform(self.raw(), position.into(), rotation.into()) };
        }
    }

    pub fn set_linear_velocity(&mut self, velocity: impl Into<Vec2>) {
        let velocity = velocity.into();
        if velocity.is_finite() {
            unsafe { ffi::b2Body_SetLinearVelocity(self.raw(), velocity.into()) };
        }
    }

    pub fn set_angular_velocity(&mut self, velocity: f32) {
        if velocity.is_finite() {
            unsafe { ffi::b2Body_SetAngularVelocity(self.raw(), velocity) };
        }
    }

    /// Set the velocities needed to reach `target` in `time_step` seconds. The time step must
    /// be positive and the target transform, reciprocal time step, and resulting velocities
    /// must be finite.
    pub fn set_target_transform(&mut self, target: WorldTransform, time_step: f32, wake: bool) {
        if !time_step.is_finite()
            || time_step <= 0.0
            || !target.p.is_finite()
            || !target.q.is_valid()
        {
            return;
        }
        let inverse_time_step = time_step.recip();
        if !inverse_time_step.is_finite() {
            return;
        }

        // Match Box2D's COM difference in world precision before narrowing to local f32 velocity.
        let rotation = self.rotation();
        let fixed_rotation = self.is_fixed_rotation();
        let target_rotation = if fixed_rotation { rotation } else { target.q };
        let target_center = WorldTransform::new(target.p, target_rotation)
            .transform_point(self.local_center_of_mass());
        let linear_velocity = (target_center - self.world_center_of_mass()) * inverse_time_step;
        let angle = atan2(
            rotation.c * target_rotation.s - rotation.s * target_rotation.c,
            rotation.c * target_rotation.c + rotation.s * target_rotation.s,
        );
        if !linear_velocity.is_finite() || !(angle * inverse_time_step).is_finite() {
            return;
        }
        unsafe { ffi::b2Body_SetTargetTransform(self.raw(), target.into(), time_step, wake) };
    }

    pub fn apply_force(&mut self, force: impl Into<Vec2>, point: impl Into<Position>, wake: bool) {
        let force = force.into();
        let point = point.into();
        if force.is_finite() && point.is_finite() {
            unsafe { ffi::b2Body_ApplyForce(self.raw(), force.into(), point.into(), wake) };
        }
    }

    pub fn apply_force_to_center(&mut self, force: impl Into<Vec2>, wake: bool) {
        let force = force.into();
        if force.is_finite() {
            unsafe { ffi::b2Body_ApplyForceToCenter(self.raw(), force.into(), wake) };
        }
    }

    pub fn apply_torque(&mut self, torque: f32, wake: bool) {
        if torque.is_finite() {
            unsafe { ffi::b2Body_ApplyTorque(self.raw(), torque, wake) };
        }
    }

    pub fn clear_forces(&mut self) {
        unsafe { ffi::b2Body_ClearForces(self.raw()) };
    }

    pub fn apply_linear_impulse(
        &mut self,
        impulse: impl Into<Vec2>,
        point: impl Into<Position>,
        wake: bool,
    ) {
        let impulse = impulse.into();
        let point = point.into();
        if impulse.is_finite() && point.is_finite() {
            unsafe {
                ffi::b2Body_ApplyLinearImpulse(self.raw(), impulse.into(), point.into(), wake)
            };
        }
    }

    pub fn apply_linear_impulse_to_center(&mut self, impulse: impl Into<Vec2>, wake: bool) {
        let impulse = impulse.into();
        if impulse.is_finite() {
            unsafe { ffi::b2Body_ApplyLinearImpulseToCenter(self.raw(), impulse.into(), wake) };
        }
    }

    pub fn apply_angular_impulse(&mut self, impulse: f32, wake: bool) {
        if impulse.is_finite() {
            unsafe { ffi::b2Body_ApplyAngularImpulse(self.raw(), impulse, wake) };
        }
    }

    pub fn set_mass_data(&mut self, mass_data: MassData) {
        if is_non_negative(mass_data.mass)
            && is_non_negative(mass_data.rotational_inertia)
            && mass_data.center.is_finite()
        {
            unsafe { ffi::b2Body_SetMassData(self.raw(), mass_data.into()) };
        }
    }

    pub fn update_mass_from_shapes(&mut self) {
        unsafe { ffi::b2Body_UpdateMassFromShapes(self.raw()) };
    }

    pub fn set_linear_damping(&mut self, damping: f32) {
        if is_non_negative(damping) {
            unsafe { ffi::b2Body_SetLinearDamping(self.raw(), damping) };
        }
    }

    pub fn set_angular_damping(&mut self, damping: f32) {
        if is_non_negative(damping) {
            unsafe { ffi::b2Body_SetAngularDamping(self.raw(), damping) };
        }
    }

    pub fn set_gravity_scale(&mut self, scale: f32) {
        if scale.is_finite() {
            unsafe { ffi::b2Body_SetGravityScale(self.raw(), scale) };
        }
    }

    pub fn set_awake(&mut self, flag: bool) {
        unsafe { ffi::b2Body_SetAwake(self.raw(), flag) };
    }

    pub fn wake_touching(&mut self) {
        unsafe { ffi::b2Body_WakeTouching(self.raw()) };
    }

    pub fn enable_sleeping(&mut self, flag: bool) {
        unsafe { ffi::b2Body_EnableSleeping(self.raw(), flag) };
    }

    pub fn set_sleep_threshold(&mut self, threshold: f32) {
        if is_non_negative(threshold) {
            unsafe { ffi::b2Body_SetSleepThreshold(self.raw(), threshold) };
        }
    }

    pub fn enable(&mut self) {
        self.set_enabled(true);
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        unsafe {
            if enabled {
                ffi::b2Body_Enable(self.raw())
            } else {
                ffi::b2Body_Disable(self.raw())
            }
        };
    }

    pub fn disable(&mut self) {
        self.set_enabled(false);
    }

    pub fn set_fixed_rotation(&mut self, flag: bool) {
        unsafe { ffi::b2Body_SetFixedRotation(self.raw(), flag) };
    }

    pub fn set_bullet(&mut self, flag: bool) {
        unsafe { ffi::b2Body_SetBullet(self.raw(), flag) };
    }

    pub fn set_safety_factor(&mut self, factor: f32) {
        if is_non_negative(factor) {
            unsafe { ffi::b2Body_SetSafetyFactor(self.raw(), factor) };
        }
    }

    pub fn enable_contact_recycling(&mut self, flag: bool) {
        unsafe { ffi::b2Body_EnableContactRecycling(self.raw(), flag) };
    }

    pub fn enable_contact_events(&mut self, flag: bool) {
        unsafe { ffi::b2Body_EnableContactEvents(self.raw(), flag) };
    }

    pub fn enable_hit_events(&mut self, flag: bool) {
        unsafe { ffi::b2Body_EnableHitEvents(self.raw(), flag) };
    }

    pub fn set_user_data<T: Send + 'static>(&mut self, value: T) {
        self.world.user_data_store_mut().set(
            UserDataKind::Body,
            self.id.index1(),
            self.id.generation(),
            value,
        );
    }

    pub fn user_data_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.world.user_data_store_mut().get_mut(
            UserDataKind::Body,
            self.id.index1(),
            self.id.generation(),
        )
    }

    pub fn take_user_data<T: 'static>(&mut self) -> Option<T> {
        self.world.user_data_store_mut().take(
            UserDataKind::Body,
            self.id.index1(),
            self.id.generation(),
        )
    }

    pub fn clear_user_data(&mut self) {
        self.world.user_data_store_mut().remove(
            UserDataKind::Body,
            self.id.index1(),
            self.id.generation(),
        );
    }

    /// Destroy this body and its attached shapes, chains, and joints.
    pub fn destroy(mut self) {
        self.clear_user_data();
        for id in self.shapes() {
            self.world.user_data_store_mut().remove(
                UserDataKind::Shape,
                id.index1(),
                id.generation(),
            );
        }
        let joints = self.joints();
        for &id in &joints {
            self.world.user_data_store_mut().remove(
                UserDataKind::Joint,
                id.index1(),
                id.generation(),
            );
        }
        unsafe { ffi::b2DestroyBody(self.raw()) };
        self.world
            .joints_without_draw_extras
            .retain(|id| !joints.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{Circle, DistanceJointDef, JointBase, ShapeDef};

    #[test]
    fn target_transform_rejects_unrepresentable_velocities() {
        let mut world = World::default();
        let body = world.create_body(BodyDef::dynamic().linear_velocity(Vec2::Y));
        let mut body = world.body_mut(body).unwrap();
        let target = WorldTransform::new(Position::new(8.0, 0.0), Rot::IDENTITY);

        for time_step in [0.0, f32::from_bits(1), f32::MIN_POSITIVE] {
            body.set_target_transform(target, time_step, true);
            assert_eq!(body.linear_velocity(), Vec2::Y);
        }

        body.set_target_transform(target, 0.5, true);
        assert_eq!(body.linear_velocity(), Vec2::new(16.0, 0.0));
    }

    #[test]
    fn destroying_body_releases_attached_joint_data_and_preserves_event_ids() {
        let mut world = World::default();
        let anchor = world.create_body(BodyDef::static_body());
        let bob = world.create_body(BodyDef::dynamic().position(Position::new(0.0, -2.0)));
        world
            .create_circle_shape(bob, ShapeDef::default(), Circle::unit(0.5))
            .unwrap();

        let def = DistanceJointDef::new(JointBase::new(anchor, bob))
            .force_threshold(0.0)
            .rest_length(2.0);
        let joint = world.create_distance_joint(def).unwrap();
        assert_eq!(world.body(bob).unwrap().joint_count(), 1);
        assert_eq!(world.body(anchor).unwrap().joints(), [joint]);

        let attached = Arc::new(());
        world
            .joint_mut(joint)
            .unwrap()
            .set_user_data(Arc::clone(&attached));
        world.step(1.0 / 60.0, 4);
        let events = world.joint_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events.events[0].joint_id, joint);

        world.body_mut(bob).unwrap().destroy();
        assert_eq!(Arc::strong_count(&attached), 1);
        assert!(!world.is_joint_valid(joint));
        assert!(world.body(anchor).unwrap().joints().is_empty());
        assert!(
            events
                .iter()
                .all(|event| event.joint_id.world_token() == world.token())
        );
    }
}
