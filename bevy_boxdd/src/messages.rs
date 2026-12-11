//! Opt-in Bevy messages from a completed physics step.

use bevy_ecs::{prelude::*, system::SystemParam};
use bevy_math::Vec2;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use boxdd::{BodyId, ContactId, JointId, Position, ShapeId, WorldTransform};

use crate::{
    BoxddPhysicsWorld, BoxddStepSettings,
    math::{bevy, pose, project},
};

/// Selects which Box2D event buffers to read and publish. Shape flags and joint thresholds
/// control the generation of the corresponding native events.
#[derive(Resource, Copy, Clone, Debug, Default, Eq, PartialEq)]
pub struct BoxddEventInterests {
    pub body_moves: bool,
    pub contacts: bool,
    pub sensors: bool,
    pub joints: bool,
}

impl BoxddEventInterests {
    pub const NONE: Self = Self {
        body_moves: false,
        contacts: false,
        sensors: false,
        joints: false,
    };
    pub const ALL: Self = Self {
        body_moves: true,
        contacts: true,
        sensors: true,
        joints: true,
    };
}

#[derive(Message, Copy, Clone, Debug, PartialEq)]
pub struct BoxddBodyMoveMessage {
    pub body_id: BodyId,
    pub entity: Option<Entity>,
    /// The pose in the Bevy frame active when this message was emitted.
    pub transform: Transform,
    /// The absolute Box2D pose at emission.
    pub world_transform: WorldTransform,
    /// The absolute origin of [`Self::transform`].
    pub origin: Position,
    pub fell_asleep: bool,
}

impl BoxddBodyMoveMessage {
    /// Projects the recorded pose into the Bevy frame at `origin`.
    pub fn local_transform(&self, origin: Position) -> Transform {
        pose(self.world_transform, origin)
    }
}

#[derive(Message, Copy, Clone, Debug, PartialEq, Eq)]
pub struct BoxddContactBeginMessage {
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub entity_a: Option<Entity>,
    pub entity_b: Option<Entity>,
    pub contact_id: ContactId,
}

/// The shape and contact IDs may already be stale. Entity fields include despawned entities.
#[derive(Message, Copy, Clone, Debug, PartialEq, Eq)]
pub struct BoxddContactEndMessage {
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub entity_a: Option<Entity>,
    pub entity_b: Option<Entity>,
    pub contact_id: ContactId,
}

#[derive(Message, Copy, Clone, Debug, PartialEq)]
pub struct BoxddContactHitMessage {
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub entity_a: Option<Entity>,
    pub entity_b: Option<Entity>,
    pub contact_id: ContactId,
    /// The hit point in the Bevy frame active when this message was emitted.
    pub point: Vec2,
    /// The absolute Box2D hit point.
    pub world_point: Position,
    /// The absolute origin of [`Self::point`].
    pub origin: Position,
    pub normal: Vec2,
    pub approach_speed: f32,
}

impl BoxddContactHitMessage {
    /// Projects the recorded hit into the Bevy frame at `origin`.
    pub fn local_point(&self, origin: Position) -> Vec2 {
        project(self.world_point, origin)
    }
}

#[derive(Message, Copy, Clone, Debug, PartialEq, Eq)]
pub struct BoxddSensorBeginMessage {
    pub sensor_shape: ShapeId,
    pub visitor_shape: ShapeId,
    pub sensor_entity: Option<Entity>,
    pub visitor_entity: Option<Entity>,
}

/// The shape IDs may already be stale. Entity fields include despawned entities.
#[derive(Message, Copy, Clone, Debug, PartialEq, Eq)]
pub struct BoxddSensorEndMessage {
    pub sensor_shape: ShapeId,
    pub visitor_shape: ShapeId,
    pub sensor_entity: Option<Entity>,
    pub visitor_entity: Option<Entity>,
}

/// An awake joint exceeded its force or torque threshold.
#[derive(Message, Copy, Clone, Debug, PartialEq, Eq)]
pub struct BoxddJointMessage {
    pub joint_id: JointId,
    pub entity: Option<Entity>,
}

#[derive(SystemParam)]
pub(crate) struct EventWriters<'w> {
    moved: MessageWriter<'w, BoxddBodyMoveMessage>,
    contact_begin: MessageWriter<'w, BoxddContactBeginMessage>,
    contact_end: MessageWriter<'w, BoxddContactEndMessage>,
    contact_hit: MessageWriter<'w, BoxddContactHitMessage>,
    sensor_begin: MessageWriter<'w, BoxddSensorBeginMessage>,
    sensor_end: MessageWriter<'w, BoxddSensorEndMessage>,
    joint: MessageWriter<'w, BoxddJointMessage>,
}

pub(crate) fn step(
    mut physics: ResMut<BoxddPhysicsWorld>,
    fixed: Res<Time<Fixed>>,
    settings: Res<BoxddStepSettings>,
    interests: Res<BoxddEventInterests>,
    mut out: EventWriters,
) {
    let origin = physics.origin;
    let (world, links) = physics.parts_mut();
    let dt = if fixed.delta_secs() > 0.0 {
        fixed.delta_secs()
    } else {
        fixed.timestep().as_secs_f32()
    };
    world.step(dt, settings.sub_steps);
    let live_shape = |id| links.shape_entities.get(&id).copied();
    let ended_shape = |id| live_shape(id).or_else(|| links.retired_shapes.get(&id).copied());
    if interests.body_moves {
        out.moved
            .write_batch(world.body_events().move_events.into_iter().map(|event| {
                BoxddBodyMoveMessage {
                    body_id: event.body_id,
                    entity: links.body_entities.get(&event.body_id).copied(),
                    transform: pose(event.transform, origin),
                    world_transform: event.transform,
                    origin,
                    fell_asleep: event.fell_asleep,
                }
            }));
    }
    if interests.contacts {
        let events = world.contact_events();
        out.contact_begin
            .write_batch(
                events
                    .begin
                    .into_iter()
                    .map(|event| BoxddContactBeginMessage {
                        shape_a: event.shape_a,
                        shape_b: event.shape_b,
                        contact_id: event.contact_id,
                        entity_a: live_shape(event.shape_a),
                        entity_b: live_shape(event.shape_b),
                    }),
            );
        out.contact_end
            .write_batch(events.end.into_iter().map(|event| BoxddContactEndMessage {
                shape_a: event.shape_a,
                shape_b: event.shape_b,
                contact_id: event.contact_id,
                entity_a: ended_shape(event.shape_a),
                entity_b: ended_shape(event.shape_b),
            }));
        out.contact_hit
            .write_batch(events.hit.into_iter().map(|event| BoxddContactHitMessage {
                shape_a: event.shape_a,
                shape_b: event.shape_b,
                contact_id: event.contact_id,
                entity_a: live_shape(event.shape_a),
                entity_b: live_shape(event.shape_b),
                point: project(event.point, origin),
                world_point: event.point,
                origin,
                normal: bevy(event.normal),
                approach_speed: event.approach_speed,
            }));
    }
    if interests.sensors {
        let events = world.sensor_events();
        out.sensor_begin
            .write_batch(
                events
                    .begin
                    .into_iter()
                    .map(|event| BoxddSensorBeginMessage {
                        sensor_shape: event.sensor_shape,
                        visitor_shape: event.visitor_shape,
                        sensor_entity: live_shape(event.sensor_shape),
                        visitor_entity: live_shape(event.visitor_shape),
                    }),
            );
        out.sensor_end
            .write_batch(events.end.into_iter().map(|event| BoxddSensorEndMessage {
                sensor_shape: event.sensor_shape,
                visitor_shape: event.visitor_shape,
                sensor_entity: ended_shape(event.sensor_shape),
                visitor_entity: ended_shape(event.visitor_shape),
            }));
    }
    if interests.joints {
        out.joint
            .write_batch(world.joint_events().events.into_iter().map(|event| {
                BoxddJointMessage {
                    joint_id: event.joint_id,
                    entity: links
                        .joint_entities
                        .get(&event.joint_id)
                        .map(|(entity, _)| *entity),
                }
            }));
    }
    // Native end buffers flip each completed step. IDs retired between steps belong here.
    links.retired_shapes.clear();
}
