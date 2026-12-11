use bevy_ecs::{
    change_detection::Tick, lifecycle::HookContext, prelude::*, system::SystemChangeTick,
    world::DeferredWorld,
};
use bevy_math::Vec2;
use bevy_transform::components::Transform;
use boxdd::{BodyDef, BodyId, Position};

use crate::{
    AngularImpulse, AngularVelocity, BodySettings, BoxddPhysicsWorld, BoxddWorldOrigin,
    ExternalForce, ExternalTorque, LinearImpulse, LinearVelocity, RigidBody,
    math::{bevy, native, pose, rotation},
};

pub(crate) struct BodyBinding {
    pub id: BodyId,
    settings: BodySettings,
    fresh: bool,
    pose_written: Option<Tick>,
    linear_written: Option<Tick>,
    angular_written: Option<Tick>,
}

pub(crate) fn remove_body(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        physics.remove_body(context.entity);
    }
}

pub(crate) fn body_changed(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        physics.links.dirty_bodies.insert(context.entity);
    }
}

pub(crate) fn parent_removed(event: On<Remove, ChildOf>, mut physics: ResMut<BoxddPhysicsWorld>) {
    physics.links.dirty_bodies.insert(event.entity);
    physics.links.dirty_colliders.insert(event.entity);
}

type BodyChanges = (
    With<RigidBody>,
    Or<(
        Changed<RigidBody>,
        Changed<Transform>,
        Changed<BodySettings>,
        Changed<ChildOf>,
    )>,
);
type BodyInputs<'a> = (
    Entity,
    Ref<'a, RigidBody>,
    Ref<'a, Transform>,
    Option<Ref<'a, BodySettings>>,
    Option<Ref<'a, ChildOf>>,
);

pub(crate) fn prepare_bodies(
    mut physics: ResMut<BoxddPhysicsWorld>,
    origin: Option<Res<BoxddWorldOrigin>>,
    tick: SystemChangeTick,
    changed: Query<BodyInputs, BodyChanges>,
    bodies: Query<BodyInputs>,
) {
    if !physics.origin_initialized {
        physics.origin = origin
            .as_deref()
            .map_or(Position::ZERO, BoxddWorldOrigin::active);
        physics.origin_initialized = true;
    }
    physics.forget_destroyed();
    let origin = physics.origin;
    let mut dirty = std::mem::take(&mut physics.links.dirty_bodies);
    for (entity, kind, transform, settings, parent) in &changed {
        let written = physics
            .links
            .bodies
            .get(&entity)
            .and_then(|body| body.pose_written);
        if kind.is_changed()
            || edited(&transform, written)
            || settings.is_some_and(|v| v.is_changed())
            || parent.is_some_and(|v| v.is_changed())
        {
            dirty.insert(entity);
        }
    }
    for entity in dirty {
        let Ok((_, kind, transform, settings, parent)) = bodies.get(entity) else {
            continue;
        };
        if parent.is_some() {
            physics.remove_body(entity);
            continue;
        }
        let (world, links) = physics.parts_mut();
        let settings = settings.as_deref().copied().unwrap_or_default();
        let position = origin + native(transform.translation.truncate());
        if let Some(entry) = links.bodies.get_mut(&entity) {
            let Some(mut body) = world.body_mut(entry.id) else {
                continue;
            };
            if kind.is_changed() && body.body_type() != (*kind).into() {
                body.set_type((*kind).into());
            }
            if edited(&transform, entry.pose_written) {
                let projected = pose(body.transform(), origin);
                if transform.translation.truncate() != projected.translation.truncate()
                    || transform.rotation != projected.rotation
                {
                    body.set_transform(position, rotation(&transform));
                }
            }
            let old = entry.settings;
            if old.gravity_scale != settings.gravity_scale {
                body.set_gravity_scale(settings.gravity_scale);
            }
            if old.linear_damping != settings.linear_damping {
                body.set_linear_damping(settings.linear_damping);
            }
            if old.angular_damping != settings.angular_damping {
                body.set_angular_damping(settings.angular_damping);
            }
            if old.sleep_enabled != settings.sleep_enabled {
                body.enable_sleeping(settings.sleep_enabled);
            }
            if old.bullet != settings.bullet {
                body.set_bullet(settings.bullet);
            }
            if old.fixed_rotation != settings.fixed_rotation {
                body.set_fixed_rotation(settings.fixed_rotation);
            }
            entry.settings = settings;
        } else {
            let id = world.create_body(
                BodyDef::default()
                    .body_type((*kind).into())
                    .position(position)
                    .rotation(rotation(&transform))
                    .gravity_scale(settings.gravity_scale)
                    .linear_damping(settings.linear_damping)
                    .angular_damping(settings.angular_damping)
                    .enable_sleep(settings.sleep_enabled)
                    .is_bullet(settings.bullet)
                    .fixed_rotation(settings.fixed_rotation),
            );
            links.bodies.insert(
                entity,
                BodyBinding {
                    id,
                    settings,
                    fresh: true,
                    pose_written: None,
                    linear_written: None,
                    angular_written: None,
                },
            );
            links.body_entities.insert(id, entity);
            links.dirty_colliders.insert(entity);
        }
    }
    physics.links.pose_input_tick = tick.this_run();
}

fn edited(value: &impl DetectChanges, own_write: Option<Tick>) -> bool {
    value.is_added() || (value.is_changed() && Some(value.last_changed()) != own_write)
}

type Controls<'a> = (
    Entity,
    Option<Ref<'a, LinearVelocity>>,
    Option<Ref<'a, AngularVelocity>>,
    Option<&'a ExternalForce>,
    Option<&'a ExternalTorque>,
    Option<&'a mut LinearImpulse>,
    Option<&'a mut AngularImpulse>,
);
type HasControls = (
    With<RigidBody>,
    Or<(
        With<LinearVelocity>,
        With<AngularVelocity>,
        With<ExternalForce>,
        With<ExternalTorque>,
        With<LinearImpulse>,
        With<AngularImpulse>,
    )>,
);

pub(crate) fn apply_controls(
    mut physics: ResMut<BoxddPhysicsWorld>,
    tick: SystemChangeTick,
    mut controls: Query<Controls, HasControls>,
) {
    let (world, links) = physics.parts_mut();
    links.velocity_input_tick = tick.this_run();
    for (entity, linear, angular, force, torque, impulse, spin) in &mut controls {
        let Some(entry) = links.bodies.get_mut(&entity) else {
            continue;
        };
        let Some(mut body) = world.body_mut(entry.id) else {
            continue;
        };
        if let Some(value) = linear.filter(|v| entry.fresh || edited(v, entry.linear_written)) {
            body.set_linear_velocity(native(value.0));
        }
        if let Some(value) = angular.filter(|v| entry.fresh || edited(v, entry.angular_written)) {
            body.set_angular_velocity(value.0);
        }
        entry.fresh = false;
        if let Some(force) = force.filter(|f| f.0 != Vec2::ZERO) {
            body.apply_force_to_center(native(force.0), true);
        }
        if let Some(torque) = torque.filter(|t| t.0 != 0.0) {
            body.apply_torque(torque.0, true);
        }
        if let Some(mut impulse) = impulse.filter(|i| i.impulse != Vec2::ZERO) {
            body.apply_linear_impulse_to_center(native(impulse.impulse), impulse.wake);
            impulse.impulse = Vec2::ZERO;
        }
        if let Some(mut spin) = spin.filter(|i| i.impulse != 0.0) {
            body.apply_angular_impulse(spin.impulse, spin.wake);
            spin.impulse = 0.0;
        }
    }
}

type BodyOutputs<'a> = (
    Entity,
    &'a mut Transform,
    Option<&'a mut LinearVelocity>,
    Option<&'a mut AngularVelocity>,
);

pub(crate) fn writeback(
    mut physics: ResMut<BoxddPhysicsWorld>,
    tick: SystemChangeTick,
    mut bodies: Query<BodyOutputs, With<RigidBody>>,
) {
    let origin = physics.origin;
    let (world, links) = physics.parts_mut();
    let now = tick.this_run();
    for (entity, mut transform, linear, angular) in &mut bodies {
        let Some(entry) = links.bodies.get_mut(&entity) else {
            continue;
        };
        let Some(body) = world.body(entry.id) else {
            continue;
        };
        // Keep change detection visible to the rest of Bevy and recognize these writes in Prepare.
        if !transform
            .last_changed()
            .is_newer_than(links.pose_input_tick, now)
        {
            let mut desired = pose(body.transform(), origin);
            desired.translation.z = transform.translation.z;
            desired.scale = transform.scale;
            if transform.set_if_neq(desired) {
                entry.pose_written = Some(now);
            }
        }
        if let Some(mut value) = linear
            && !value
                .last_changed()
                .is_newer_than(links.velocity_input_tick, now)
            && value.set_if_neq(LinearVelocity(bevy(body.linear_velocity())))
        {
            entry.linear_written = Some(now);
        }
        if let Some(mut value) = angular
            && !value
                .last_changed()
                .is_newer_than(links.velocity_input_tick, now)
            && value.set_if_neq(AngularVelocity(body.angular_velocity()))
        {
            entry.angular_written = Some(now);
        }
    }
}
