use bevy_ecs::{
    entity::EntityHashMap,
    entity_disabling::{DefaultQueryFilters, Disabled},
    prelude::*,
    query::{Allow, FilteredAccess, QueryBuilder, QueryData, QueryFilter},
};
use bevy_math::Vec2;
use bevy_transform::components::Transform;
use boxdd::Position;

use crate::{
    BoxddPhysicsWorld, BuoyancyVolume, RigidBody, WindZone,
    bodies::{BodyPose, BodyPosition, BodyPositions, teleport},
    math::{bevy, native, pose, project},
};

/// Optional absolute origin for the Bevy-local coordinate frame.
///
/// Install it before the first fixed update to start at a nonzero origin. Rebasing changes
/// the Bevy projection and keeps absolute Box2D positions, velocities, and handles intact.
#[derive(Resource, Copy, Clone, Debug, Default)]
pub struct BoxddWorldOrigin {
    active: Position,
    pending: Option<Position>,
}

impl BoxddWorldOrigin {
    /// Creates a frame at a finite Box2D world position.
    pub fn new(position: impl Into<Position>) -> Self {
        let position = position.into();
        assert!(position.is_finite(), "world origin must be finite");
        Self {
            active: position,
            pending: None,
        }
    }

    /// Schedules a change of frame for the next fixed update.
    pub fn rebase(&mut self, position: impl Into<Position>) {
        let position = position.into();
        assert!(position.is_finite(), "world origin must be finite");
        self.pending = Some(position);
    }

    pub const fn active(&self) -> Position {
        self.active
    }

    pub fn to_world(&self, local: Vec2) -> Position {
        self.active + native(local)
    }

    pub fn to_local(&self, absolute: Position) -> Vec2 {
        project(absolute, self.active)
    }
}

type UnattachedVolume = (
    Without<RigidBody>,
    Without<ChildOf>,
    Or<(With<BuoyancyVolume>, With<WindZone>)>,
    Allow<Disabled>,
);
type RootBody = (With<RigidBody>, Without<ChildOf>, Allow<Disabled>);

// Origin projection also covers custom disabling components registered before the app starts.
pub(crate) fn allow_disabling<D: QueryData, F: QueryFilter>(builder: &mut QueryBuilder<D, F>) {
    let mut access = FilteredAccess::matches_everything();
    if let Some(filters) = builder.world().get_resource::<DefaultQueryFilters>() {
        for component in filters.disabling_ids() {
            access.access_mut().add_archetypal(component);
        }
    }
    builder.extend_access(access);
}

/// ECS volume positions, retained independently of the native world.
#[derive(Resource, Default)]
pub(crate) struct VolumeCenters(EntityHashMap<VolumeCenter>);

struct VolumeCenter {
    absolute: Position,
    projected: Vec2,
}

impl VolumeCenters {
    pub(crate) fn absolute(&self, entity: Entity, local: Vec2, origin: Position) -> Position {
        match self.0.get(&entity) {
            Some(center) if center.projected == local => center.absolute,
            _ => origin + native(local),
        }
    }
}

pub(crate) fn rebase(
    mut physics: ResMut<BoxddPhysicsWorld>,
    mut origin: Option<ResMut<BoxddWorldOrigin>>,
    mut positions: ResMut<BodyPositions>,
    mut centers: ResMut<VolumeCenters>,
    mut bodies: Query<(Entity, &mut Transform), RootBody>,
    mut volumes: Query<(Entity, &mut Transform), UnattachedVolume>,
) {
    let previous = physics.origin;
    let next = origin.as_deref_mut().map_or(Position::ZERO, |origin| {
        origin.pending.take().unwrap_or(origin.active)
    });
    positions.0.retain(|entity, _| bodies.contains(*entity));
    centers.0.retain(|entity, _| volumes.contains(*entity));
    let (world, links) = physics.parts_mut();
    if next != previous {
        let body_fits = bodies.iter().all(|(entity, transform)| {
            let input = BodyPose::from(transform);
            if let Some(entry) = links.bodies.get(&entity)
                && let Some(body) = world.body(entry.id)
            {
                let current = body.transform();
                current.p.checked_relative_to(next).is_some()
                    && (input == entry.last_published
                        || input
                            .edited_native(entry.last_published, current, previous)
                            .is_none_or(|target| target.p.checked_relative_to(next).is_some()))
            } else {
                let absolute = positions.absolute(entity, input.xy, previous);
                if absolute.is_finite() {
                    absolute.checked_relative_to(next).is_some()
                } else {
                    positions
                        .0
                        .get(&entity)
                        .is_none_or(|saved| saved.absolute.checked_relative_to(next).is_some())
                }
            }
        });
        let volumes_fit = volumes.iter().all(|(entity, transform)| {
            let absolute = centers.absolute(entity, transform.translation.truncate(), previous);
            if absolute.is_finite() {
                absolute.checked_relative_to(next).is_some()
            } else {
                centers
                    .0
                    .get(&entity)
                    .is_none_or(|saved| saved.absolute.checked_relative_to(next).is_some())
            }
        });
        if !body_fits || !volumes_fit {
            log::warn!("BoxddWorldOrigin: rebase would overflow a local Transform");
            return;
        }
        for (entity, mut transform) in &mut bodies {
            let input = BodyPose::from(&*transform);
            let absolute = if let Some(entry) = links.bodies.get_mut(&entity)
                && let Some(mut body) = world.body_mut(entry.id)
            {
                if input != entry.last_published {
                    if let Some(target) =
                        input.edited_native(entry.last_published, body.transform(), previous)
                        && teleport(&mut body, target)
                    {
                        entry.last_published = input;
                    } else {
                        log::warn!("RigidBody on {entity}: rejected transform during rebase");
                        transform.rotation = pose(body.transform(), next).rotation;
                        entry.last_published = BodyPose::from(&*transform);
                    }
                }
                let absolute = body.position();
                let projected = project(absolute, next);
                entry.last_published.xy = projected;
                absolute
            } else {
                positions.absolute(entity, input.xy, previous)
            };
            if let Some(projected) = absolute.checked_relative_to(next).map(bevy) {
                transform.translation.x = projected.x;
                transform.translation.y = projected.y;
                positions.0.insert(
                    entity,
                    BodyPosition {
                        absolute,
                        projected,
                    },
                );
            }
        }
    }
    for (entity, mut transform) in &mut volumes {
        let local = transform.translation.truncate();
        let absolute = centers.absolute(entity, local, previous);
        if !absolute.is_finite() {
            centers.0.remove(&entity);
            continue;
        }
        let projected = if next == previous {
            local
        } else {
            project(absolute, next)
        };
        if projected != local {
            transform.translation.x = projected.x;
            transform.translation.y = projected.y;
        }
        centers.0.insert(
            entity,
            VolumeCenter {
                absolute,
                projected,
            },
        );
    }
    physics.origin = next;
    if let Some(mut origin) = origin {
        origin.active = next;
    }
}
