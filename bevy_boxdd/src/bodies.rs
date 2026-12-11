use bevy_ecs::{
    change_detection::Tick, entity::EntityHashMap, lifecycle::HookContext, prelude::*,
    system::SystemChangeTick, world::DeferredWorld,
};
use bevy_math::{Quat, Vec2};
use bevy_transform::components::Transform;
use boxdd::{BodyDef, BodyId, BodyMut, BodyType, Position, WorldTransform};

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
    pub(crate) last_published: BodyPose,
    linear_written: Option<Tick>,
    angular_written: Option<Tick>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct BodyPose {
    pub xy: Vec2,
    rotation: Quat,
}

impl BodyPose {
    pub(crate) fn edited_native(
        self,
        previous: Self,
        current: WorldTransform,
        origin: Position,
    ) -> Option<WorldTransform> {
        let position = if self.xy == previous.xy {
            current.p
        } else {
            origin + native(self.xy)
        };
        let rotation = if self.rotation == previous.rotation {
            current.q
        } else {
            rotation(self.rotation)?
        };
        position
            .is_finite()
            .then_some(WorldTransform::new(position, rotation))
    }
}

#[derive(Resource, Default)]
pub(crate) struct BodyPositions(pub EntityHashMap<BodyPosition>);

pub(crate) struct BodyPosition {
    pub absolute: Position,
    pub projected: Vec2,
}

impl BodyPositions {
    pub(crate) fn absolute(&self, entity: Entity, local: Vec2, origin: Position) -> Position {
        self.0
            .get(&entity)
            .filter(|saved| saved.projected == local)
            .map_or_else(|| origin + native(local), |saved| saved.absolute)
    }
}

pub(crate) fn teleport(body: &mut BodyMut<'_>, target: WorldTransform) -> bool {
    if body.body_type() != BodyType::Dynamic {
        body.wake_touching();
    }
    body.set_transform(target.p, target.q);
    if body.transform() != target {
        return false;
    }
    if body.body_type() == BodyType::Dynamic {
        body.set_awake(true);
    }
    true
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
    if let Some(mut positions) = world.get_resource_mut::<BodyPositions>() {
        positions.0.remove(&context.entity);
    }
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
    event: On<Remove<ChildOf>>,
    physics: Option<ResMut<BoxddPhysicsWorld>>,
) {
    if let Some(mut physics) = physics {
        physics.links.dirty_bodies.insert(event.entity);
        physics.links.dirty_colliders.insert(event.entity);
    }
}

type BodyChanges = (
    Or<(
        Changed<RigidBody>,
        Changed<Transform>,
        Changed<BodySettings>,
    )>,
);
type BodyInputs<'a> = (
    Entity,
    Ref<'a, RigidBody>,
    Ref<'a, Transform>,
    Option<Ref<'a, BodySettings>>,
    Option<&'a Children>,
);

pub(crate) fn prepare_bodies(
    mut physics: ResMut<BoxddPhysicsWorld>,
    origin: Option<Res<BoxddWorldOrigin>>,
    mut positions: ResMut<BodyPositions>,
    changed: Query<BodyInputs, (BodyChanges, Without<ChildOf>)>,
    bodies: Query<BodyInputs, Without<ChildOf>>,
) {
    let full_sync = std::mem::take(&mut physics.needs_full_sync);
    if full_sync {
        // A new resource starts with an empty native scene even when ECS data is unchanged.
        physics.origin = origin
            .as_deref()
            .map_or(Position::ZERO, BoxddWorldOrigin::active);
    }
    physics.forget_destroyed();
    let inactive: Vec<_> = physics
        .links
        .bodies
        .keys()
        .copied()
        .filter(|&entity| !bodies.contains(entity))
        .collect();
    for entity in inactive {
        physics.remove_body(entity);
        physics.links.dirty_colliders.insert(entity);
    }
    let origin = physics.origin;
    let mut dirty = std::mem::take(&mut physics.links.dirty_bodies);
    dirty.extend(bodies.iter().filter_map(|(entity, ..)| {
        (!physics.links.bodies.contains_key(&entity)).then_some(entity)
    }));
    if !full_sync {
        for (entity, kind, transform, settings, _) in &changed {
            if kind.is_changed()
                || physics
                    .links
                    .bodies
                    .get(&entity)
                    .is_none_or(|body| body.last_published != BodyPose::from(&*transform))
                || settings.is_some_and(|v| v.is_changed())
            {
                dirty.insert(entity);
            }
        }
    }
    for entity in dirty {
        let Ok((_, kind, transform, settings, children)) = bodies.get(entity) else {
            continue;
        };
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
                if let Some(target) =
                    input.edited_native(entry.last_published, body.transform(), origin)
                    && teleport(&mut body, target)
                {
                    entry.last_published = input;
                    positions.0.insert(
                        entity,
                        BodyPosition {
                            absolute: target.p,
                            projected: input.xy,
                        },
                    );
                } else {
                    log::warn!("RigidBody on {entity}: rejected transform");
                }
            }
            if let Some(settings) = settings {
                let old = entry.settings;
                if old.gravity_scale != settings.gravity_scale {
                    body.set_gravity_scale(settings.gravity_scale);
                    if body.body_type() == BodyType::Dynamic {
                        body.set_awake(true);
                    }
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
            let Some(settings) = settings else { continue };
            let position = positions.absolute(entity, input.xy, origin);
            let Some(rotation) = rotation(input.rotation).filter(|_| position.is_finite()) else {
                log::warn!("RigidBody on {entity}: invalid position or rotation");
                continue;
            };
            let id = match world.try_create_body(
                BodyDef::default()
                    .body_type((*kind).into())
                    .position(position)
                    .rotation(rotation)
                    .gravity_scale(settings.gravity_scale)
                    .linear_damping(settings.linear_damping)
                    .angular_damping(settings.angular_damping)
                    .enable_sleeping(settings.sleep_enabled)
                    .is_bullet(settings.bullet)
                    .fixed_rotation(settings.fixed_rotation),
            ) {
                Ok(id) => id,
                Err(error) => {
                    log::warn!("RigidBody on {entity}: {error}");
                    continue;
                }
            };
            positions.0.insert(
                entity,
                BodyPosition {
                    absolute: position,
                    projected: input.xy,
                },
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
            links.retry_waiting_joints(entity);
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
    mut positions: ResMut<BodyPositions>,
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
        if BodyPose::from(&*transform) == entry.last_published
            && body.position().checked_relative_to(origin).is_some()
        {
            let mut desired = pose(body.transform(), origin);
            desired.translation.z = transform.translation.z;
            desired.scale = transform.scale;
            transform.set_if_neq(desired);
            entry.last_published = BodyPose::from(&desired);
        }
        positions.0.insert(
            entity,
            BodyPosition {
                absolute: body.position(),
                projected: entry.last_published.xy,
            },
        );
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
