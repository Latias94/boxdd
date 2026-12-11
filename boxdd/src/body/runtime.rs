use std::ffi::CStr;

use boxdd_sys::ffi;

use super::def::{BodyDef, BodyType, body_name};
use crate::contact::ContactData;
use crate::core::callback_guard::assert_not_in_callback;
use crate::core::ffi_vec::collect_ffi_vec;
use crate::core::user_data::UserDataKind;
use crate::error::Result;
use crate::id::{BodyId, JointId, ShapeId};
use crate::math::{Aabb, Position, Rot, Vec2, WorldTransform};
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

impl World {
    /// Create a rigid body and return its world-branded identifier.
    ///
    /// # Panics
    /// Panics if the definition contains invalid values or the name contains a NUL byte.
    #[must_use]
    pub fn create_body(&mut self, def: BodyDef) -> BodyId {
        assert_not_in_callback("World::create_body");
        assert!(
            def.position.is_finite()
                && def.rotation.is_valid()
                && def.linear_velocity.is_finite()
                && def.angular_velocity.is_finite()
                && def.gravity_scale.is_finite()
                && [
                    def.linear_damping,
                    def.angular_damping,
                    def.sleep_threshold,
                    def.safety_factor
                ]
                .into_iter()
                .all(|value| value.is_finite() && value >= 0.0),
            "invalid BodyDef"
        );
        let name = def
            .name
            .as_deref()
            .map(body_name)
            .transpose()
            .expect("invalid body name");
        let mut raw = def.to_raw();
        if let Some(name) = &name {
            raw.name = name.as_ptr();
        }
        self.wrap_body(unsafe { ffi::b2CreateBody(self.raw(), &raw) })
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

macro_rules! body_getters {
    () => {
        #[must_use]
        pub const fn id(&self) -> BodyId {
            self.id
        }

        #[must_use]
        pub const fn world(&self) -> &World {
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
        pub fn name(&self) -> &str {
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
            collect_ffi_vec(self.shape_count() as i32, |out, capacity| unsafe {
                ffi::b2Body_GetShapes(self.raw(), out, capacity)
            })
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
            collect_ffi_vec(self.joint_count() as i32, |out, capacity| unsafe {
                ffi::b2Body_GetJoints(self.raw(), out, capacity)
            })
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
            collect_ffi_vec(self.contact_capacity() as i32, |out, capacity| unsafe {
                ffi::b2Body_GetContactData(self.raw(), out, capacity)
            })
            .into_iter()
            .map(|raw| ContactData::from_raw(self.world, raw))
            .collect()
        }

        #[must_use]
        pub fn user_data<T: 'static>(&self) -> Option<&T> {
            self.world.user_data_store().get(
                UserDataKind::Body,
                self.id.index1(),
                self.id.generation(),
            )
        }
    };
}

impl BodyRef<'_> {
    body_getters!();
}

impl BodyMut<'_> {
    body_getters!();

    #[must_use]
    pub fn as_ref(&self) -> BodyRef<'_> {
        BodyRef {
            world: self.world,
            id: self.id,
        }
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

    pub fn set_transform(&mut self, position: impl Into<Position>, rotation: Rot) {
        unsafe { ffi::b2Body_SetTransform(self.raw(), position.into().into(), rotation.into()) };
    }

    pub fn set_linear_velocity(&mut self, velocity: impl Into<Vec2>) {
        unsafe { ffi::b2Body_SetLinearVelocity(self.raw(), velocity.into().into()) };
    }

    pub fn set_angular_velocity(&mut self, velocity: f32) {
        unsafe { ffi::b2Body_SetAngularVelocity(self.raw(), velocity) };
    }

    pub fn set_target_transform(&mut self, target: WorldTransform, time_step: f32, wake: bool) {
        unsafe { ffi::b2Body_SetTargetTransform(self.raw(), target.into(), time_step, wake) };
    }

    pub fn apply_force(&mut self, force: impl Into<Vec2>, point: impl Into<Position>, wake: bool) {
        unsafe {
            ffi::b2Body_ApplyForce(self.raw(), force.into().into(), point.into().into(), wake)
        };
    }

    pub fn apply_force_to_center(&mut self, force: impl Into<Vec2>, wake: bool) {
        unsafe { ffi::b2Body_ApplyForceToCenter(self.raw(), force.into().into(), wake) };
    }

    pub fn apply_torque(&mut self, torque: f32, wake: bool) {
        unsafe { ffi::b2Body_ApplyTorque(self.raw(), torque, wake) };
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
        unsafe {
            ffi::b2Body_ApplyLinearImpulse(
                self.raw(),
                impulse.into().into(),
                point.into().into(),
                wake,
            )
        };
    }

    pub fn apply_linear_impulse_to_center(&mut self, impulse: impl Into<Vec2>, wake: bool) {
        unsafe { ffi::b2Body_ApplyLinearImpulseToCenter(self.raw(), impulse.into().into(), wake) };
    }

    pub fn apply_angular_impulse(&mut self, impulse: f32, wake: bool) {
        unsafe { ffi::b2Body_ApplyAngularImpulse(self.raw(), impulse, wake) };
    }

    pub fn set_mass_data(&mut self, mass_data: MassData) {
        unsafe { ffi::b2Body_SetMassData(self.raw(), mass_data.into()) };
    }

    pub fn update_mass_from_shapes(&mut self) {
        unsafe { ffi::b2Body_UpdateMassFromShapes(self.raw()) };
    }

    pub fn set_linear_damping(&mut self, damping: f32) {
        unsafe { ffi::b2Body_SetLinearDamping(self.raw(), damping) };
    }

    pub fn set_angular_damping(&mut self, damping: f32) {
        unsafe { ffi::b2Body_SetAngularDamping(self.raw(), damping) };
    }

    pub fn set_gravity_scale(&mut self, scale: f32) {
        unsafe { ffi::b2Body_SetGravityScale(self.raw(), scale) };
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
        unsafe { ffi::b2Body_SetSleepThreshold(self.raw(), threshold) };
    }

    pub fn enable(&mut self) {
        unsafe { ffi::b2Body_Enable(self.raw()) };
    }

    pub fn disable(&mut self) {
        unsafe { ffi::b2Body_Disable(self.raw()) };
    }

    pub fn set_fixed_rotation(&mut self, flag: bool) {
        unsafe { ffi::b2Body_SetFixedRotation(self.raw(), flag) };
    }

    pub fn set_bullet(&mut self, flag: bool) {
        unsafe { ffi::b2Body_SetBullet(self.raw(), flag) };
    }

    pub fn set_safety_factor(&mut self, factor: f32) {
        unsafe { ffi::b2Body_SetSafetyFactor(self.raw(), factor) };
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
        for id in self.joints() {
            self.world.user_data_store_mut().remove(
                UserDataKind::Joint,
                id.index1(),
                id.generation(),
            );
        }
        unsafe { ffi::b2DestroyBody(self.raw()) };
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::shapes::{Circle, ShapeDef};

    #[test]
    fn destroying_body_releases_attached_joint_data_and_preserves_event_ids() {
        let mut world = World::default();
        let anchor = world.create_body(BodyDef::static_body());
        let bob = world.create_body(BodyDef::dynamic().position(Position::new(0.0, -2.0)));
        world
            .create_circle_shape(bob, ShapeDef::default(), Circle::unit(0.5))
            .unwrap();

        let mut def = unsafe { ffi::b2DefaultDistanceJointDef() };
        def.base.bodyIdA = anchor.into_raw();
        def.base.bodyIdB = bob.into_raw();
        def.base.forceThreshold = 0.0;
        def.length = 2.0;
        let joint = world.wrap_joint(unsafe { ffi::b2CreateDistanceJoint(world.raw(), &def) });
        assert_eq!(world.body(bob).unwrap().joint_count(), 1);
        assert_eq!(world.body(anchor).unwrap().joints(), [joint]);

        let attached = Arc::new(());
        world.user_data_store_mut().set(
            UserDataKind::Joint,
            joint.index1(),
            joint.generation(),
            Arc::clone(&attached),
        );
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
