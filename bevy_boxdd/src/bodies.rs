use bevy_ecs::{
    change_detection::Tick, entity_disabling::Disabled, lifecycle::HookContext, prelude::*,
    system::SystemChangeTick, world::DeferredWorld,
};
use bevy_math::{Quat, Vec2};
use bevy_transform::components::Transform;
use boxdd::{BodyDef, BodyId, Position};

use crate::{
    AngularImpulse, AngularVelocity, BodySettings, BoxddPhysicsWorld, BoxddWorldOrigin,
    ExternalForce, ExternalTorque, LinearImpulse, LinearVelocity, RigidBody,
    math::{bevy, native, nonnegative, pose, rotation},
};

pub(crate) struct BodyBinding {
    pub id: BodyId,
    settings: BodySettings,
    fresh: bool,
    // The 2D pose last published by writeback or accepted from ECS in Prepare.
    last_published: BodyPose,
    linear_written: Option<Tick>,
    angular_written: Option<Tick>,
}

#[derive(Clone, Copy, PartialEq)]
struct BodyPose {
    xy: Vec2,
    rotation: Quat,
}

impl From<&Transform> for BodyPose {
    fn from(transform: &Transform) -> Self {
        Self {
            xy: transform.translation.truncate(),
            rotation: transform.rotation,
        }
    }
}

pub(crate) fn remove_body(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        physics.remove_body(context.entity);
        // A collider on this entity may now belong to its parent body.
        physics.links.dirty_colliders.insert(context.entity);
    }
}

pub(crate) fn body_changed(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        physics.links.dirty_bodies.insert(context.entity);
    }
}

pub(crate) fn parent_removed(
    event: On<Remove, ChildOf>,
    physics: Option<ResMut<BoxddPhysicsWorld>>,
) {
    if let Some(mut physics) = physics {
        physics.links.dirty_bodies.insert(event.entity);
        physics.links.dirty_colliders.insert(event.entity);
    }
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
    Option<&'a Children>,
);

pub(crate) fn prepare_bodies(
    mut physics: ResMut<BoxddPhysicsWorld>,
    origin: Option<Res<BoxddWorldOrigin>>,
    changed: Query<BodyInputs, (BodyChanges, Without<Disabled>)>,
    bodies: Query<BodyInputs, Without<Disabled>>,
) {
    let full_sync = std::mem::take(&mut physics.needs_full_sync);
    if full_sync {
        // A new resource starts with an empty native scene even when ECS data is unchanged.
        physics.origin = origin
            .as_deref()
            .map_or(Position::ZERO, BoxddWorldOrigin::active);
    }
    physics.forget_destroyed();
    let origin = physics.origin;
    let mut dirty = std::mem::take(&mut physics.links.dirty_bodies);
    if full_sync {
        dirty.extend(bodies.iter().map(|(entity, ..)| entity));
    } else {
        for (entity, kind, transform, settings, parent, _) in &changed {
            if kind.is_changed()
                || physics
                    .links
                    .bodies
                    .get(&entity)
                    .is_none_or(|body| body.last_published != BodyPose::from(&*transform))
                || settings.is_some_and(|v| v.is_changed())
                || parent.is_some_and(|v| v.is_changed())
            {
                dirty.insert(entity);
            }
        }
    }
    for entity in dirty {
        let Ok((_, kind, transform, settings, parent, children)) = bodies.get(entity) else {
            continue;
        };
        if parent.is_some() {
            physics.remove_body(entity);
            continue;
        }
        let (world, links) = physics.parts_mut();
        let settings = settings.as_deref().copied().unwrap_or_default();
        let settings = (settings.gravity_scale.is_finite()
            && nonnegative(settings.linear_damping)
            && nonnegative(settings.angular_damping))
        .then_some(settings);
        if settings.is_none() {
            log::warn!(
                "BodySettings on {entity}: expected finite gravity scale and finite nonnegative damping"
            );
        }
        let input = BodyPose::from(&*transform);
        if let Some(entry) = links.bodies.get_mut(&entity) {
            let Some(mut body) = world.body_mut(entry.id) else {
                continue;
            };
            if kind.is_changed() && body.body_type() != (*kind).into() {
                body.set_type((*kind).into());
            }
            if input != entry.last_published {
                let current = body.transform();
                let position = if input.xy == entry.last_published.xy {
                    current.p
                } else {
                    origin + native(input.xy)
                };
                let rotation = if input.rotation == entry.last_published.rotation {
                    current.q
                } else {
                    rotation(&transform)
                };
                body.set_transform(position, rotation);
                entry.last_published = input;
            }
            if let Some(settings) = settings {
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
            }
        } else {
            let settings = settings.unwrap_or_default();
            let id = world.create_body(
                BodyDef::default()
                    .body_type((*kind).into())
                    .position(origin + native(input.xy))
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
                    last_published: input,
                    linear_written: None,
                    angular_written: None,
                },
            );
            links.body_entities.insert(id, entity);
            links.dirty_colliders.insert(entity);
            if let Some(children) = children {
                links.dirty_colliders.extend(children.iter());
            }
        }
    }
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
        // Only defer writeback for an authored change to the 2D pose.
        if BodyPose::from(&*transform) == entry.last_published {
            let mut desired = pose(body.transform(), origin);
            desired.translation.z = transform.translation.z;
            desired.scale = transform.scale;
            transform.set_if_neq(desired);
            entry.last_published = BodyPose::from(&desired);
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
