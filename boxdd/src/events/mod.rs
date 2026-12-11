//! Owned snapshots of the events from a completed simulation step.

use std::slice;

use boxdd_sys::ffi;

use crate::core::callback_guard::assert_not_in_callback;
use crate::id::{BodyId, ContactId, JointId, ShapeId};
use crate::math::{Position, Vec2, WorldTransform};
use crate::world::World;

/// A body's transform changed during the simulation step.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BodyMoveEvent {
    pub body_id: BodyId,
    pub transform: WorldTransform,
    pub fell_asleep: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyEvents {
    pub move_events: Vec<BodyMoveEvent>,
}

impl BodyEvents {
    pub fn iter(&self) -> slice::Iter<'_, BodyMoveEvent> {
        self.move_events.iter()
    }

    pub fn len(&self) -> usize {
        self.move_events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.move_events.is_empty()
    }
}

impl AsRef<[BodyMoveEvent]> for BodyEvents {
    fn as_ref(&self) -> &[BodyMoveEvent] {
        &self.move_events
    }
}

impl IntoIterator for BodyEvents {
    type Item = BodyMoveEvent;
    type IntoIter = std::vec::IntoIter<BodyMoveEvent>;

    fn into_iter(self) -> Self::IntoIter {
        self.move_events.into_iter()
    }
}

impl<'a> IntoIterator for &'a BodyEvents {
    type Item = &'a BodyMoveEvent;
    type IntoIter = slice::Iter<'a, BodyMoveEvent>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Two responding shapes began touching.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ContactBeginTouchEvent {
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub contact_id: ContactId,
}

/// Two shapes stopped touching. The contact and either shape may have been destroyed.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ContactEndTouchEvent {
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub contact_id: ContactId,
}

/// Two shapes collided faster than the world's hit-event speed threshold.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ContactHitEvent {
    pub shape_a: ShapeId,
    pub shape_b: ShapeId,
    pub contact_id: ContactId,
    pub point: Position,
    pub normal: Vec2,
    pub approach_speed: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContactEvents {
    pub begin: Vec<ContactBeginTouchEvent>,
    pub end: Vec<ContactEndTouchEvent>,
    pub hit: Vec<ContactHitEvent>,
}

impl ContactEvents {
    pub fn is_empty(&self) -> bool {
        self.begin.is_empty() && self.end.is_empty() && self.hit.is_empty()
    }
}

/// A visitor began overlapping a sensor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SensorBeginTouchEvent {
    pub sensor_shape: ShapeId,
    pub visitor_shape: ShapeId,
}

/// A visitor stopped overlapping a sensor. Either shape may have been destroyed.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SensorEndTouchEvent {
    pub sensor_shape: ShapeId,
    pub visitor_shape: ShapeId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SensorEvents {
    pub begin: Vec<SensorBeginTouchEvent>,
    pub end: Vec<SensorEndTouchEvent>,
}

impl SensorEvents {
    pub fn is_empty(&self) -> bool {
        self.begin.is_empty() && self.end.is_empty()
    }
}

/// An awake joint exceeded its force or torque threshold.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct JointEvent {
    pub joint_id: JointId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JointEvents {
    pub events: Vec<JointEvent>,
}

impl JointEvents {
    pub fn iter(&self) -> slice::Iter<'_, JointEvent> {
        self.events.iter()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

impl AsRef<[JointEvent]> for JointEvents {
    fn as_ref(&self) -> &[JointEvent] {
        &self.events
    }
}

impl IntoIterator for JointEvents {
    type Item = JointEvent;
    type IntoIter = std::vec::IntoIter<JointEvent>;

    fn into_iter(self) -> Self::IntoIter {
        self.events.into_iter()
    }
}

impl<'a> IntoIterator for &'a JointEvents {
    type Item = &'a JointEvent;
    type IntoIter = slice::Iter<'a, JointEvent>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// # Safety
/// A nonempty input must point to `count` initialized events for the duration of the copy.
unsafe fn copy_events<T: Copy, E>(events: *const T, count: i32, map: impl FnMut(T) -> E) -> Vec<E> {
    if count <= 0 || events.is_null() {
        return Vec::new();
    }
    unsafe { slice::from_raw_parts(events, count as usize) }
        .iter()
        .copied()
        .map(map)
        .collect()
}

impl World {
    /// Copy move and sleep notifications from the last step.
    #[must_use]
    pub fn body_events(&self) -> BodyEvents {
        assert_not_in_callback("World::body_events");
        let raw = unsafe { ffi::b2World_GetBodyEvents(self.raw()) };
        let move_events = unsafe {
            copy_events(raw.moveEvents, raw.moveCount, |event| BodyMoveEvent {
                body_id: self.wrap_body(event.bodyId),
                transform: event.transform.into(),
                fell_asleep: event.fellAsleep,
            })
        };
        BodyEvents { move_events }
    }

    /// Copy the last step's contact events. Use the world to check whether an ID is still live.
    #[must_use]
    pub fn contact_events(&self) -> ContactEvents {
        assert_not_in_callback("World::contact_events");
        let raw = unsafe { ffi::b2World_GetContactEvents(self.raw()) };
        unsafe {
            ContactEvents {
                begin: copy_events(raw.beginEvents, raw.beginCount, |event| {
                    ContactBeginTouchEvent {
                        shape_a: self.wrap_shape(event.shapeIdA),
                        shape_b: self.wrap_shape(event.shapeIdB),
                        contact_id: self.wrap_contact(event.contactId),
                    }
                }),
                end: copy_events(raw.endEvents, raw.endCount, |event| ContactEndTouchEvent {
                    shape_a: self.wrap_shape(event.shapeIdA),
                    shape_b: self.wrap_shape(event.shapeIdB),
                    contact_id: self.wrap_contact(event.contactId),
                }),
                hit: copy_events(raw.hitEvents, raw.hitCount, |event| ContactHitEvent {
                    shape_a: self.wrap_shape(event.shapeIdA),
                    shape_b: self.wrap_shape(event.shapeIdB),
                    contact_id: self.wrap_contact(event.contactId),
                    point: event.point.into(),
                    normal: event.normal.into(),
                    approach_speed: event.approachSpeed,
                }),
            }
        }
    }

    /// Copy the last step's sensor events. Use the world to check whether a shape ID is still live.
    #[must_use]
    pub fn sensor_events(&self) -> SensorEvents {
        assert_not_in_callback("World::sensor_events");
        let raw = unsafe { ffi::b2World_GetSensorEvents(self.raw()) };
        unsafe {
            SensorEvents {
                begin: copy_events(raw.beginEvents, raw.beginCount, |event| {
                    SensorBeginTouchEvent {
                        sensor_shape: self.wrap_shape(event.sensorShapeId),
                        visitor_shape: self.wrap_shape(event.visitorShapeId),
                    }
                }),
                end: copy_events(raw.endEvents, raw.endCount, |event| SensorEndTouchEvent {
                    sensor_shape: self.wrap_shape(event.sensorShapeId),
                    visitor_shape: self.wrap_shape(event.visitorShapeId),
                }),
            }
        }
    }

    /// Copy the last step's joint threshold events.
    ///
    /// Box2D 3.3 does not set event bits for joints assigned to the solver's overflow color.
    /// Those joints can exceed a threshold without producing an event.
    #[must_use]
    pub fn joint_events(&self) -> JointEvents {
        assert_not_in_callback("World::joint_events");
        let raw = unsafe { ffi::b2World_GetJointEvents(self.raw()) };
        let events = unsafe {
            copy_events(raw.jointEvents, raw.count, |event| JointEvent {
                joint_id: self.wrap_joint(event.jointId),
            })
        };
        JointEvents { events }
    }
}
