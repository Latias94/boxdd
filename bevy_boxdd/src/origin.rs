use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;
use boxdd::Position;

use crate::{
    BoxddPhysicsWorld, BuoyancyVolume, RigidBody, WindZone,
    math::{native, project},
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
);

pub(crate) fn rebase(
    mut physics: ResMut<BoxddPhysicsWorld>,
    origin: Option<ResMut<BoxddWorldOrigin>>,
    mut volumes: Query<&mut Transform, UnattachedVolume>,
) {
    let next = match origin {
        Some(mut origin) => {
            if let Some(request) = origin.pending {
                origin.active = request;
                origin.pending = None;
            }
            origin.active
        }
        None => Position::ZERO,
    };
    if next != physics.origin {
        let offset = project(physics.origin, next).extend(0.0);
        for mut transform in &mut volumes {
            transform.translation += offset;
        }
        physics.origin = next;
    }
}
