//! Fixed update scheduling and world creation.

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_time::{Fixed, Time};
use boxdd::WorldDef;

use crate::{
    bodies, colliders, effects,
    joints::{self, *},
    math::native,
    messages::{self, *},
    origin::{self, BoxddWorldOrigin},
    resources::BoxddPhysicsWorld,
};

/// Ordering points for systems that exchange data with the simulation.
#[derive(SystemSet, Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BoxddPhysicsSet {
    /// Synchronize ECS changes and apply forces and impulses.
    Prepare,
    /// Commit a requested origin change before publishing results in the new frame.
    Rebase,
    /// Advance Box2D and publish enabled messages.
    Step,
    /// Write native transforms and velocities back to ECS.
    Writeback,
}

/// Runtime configuration for the fixed step. The step duration comes from `Time<Fixed>`.
#[derive(Resource, Copy, Clone, Debug, PartialEq, Eq)]
pub struct BoxddStepSettings {
    pub sub_steps: i32,
}

impl Default for BoxddStepSettings {
    fn default() -> Self {
        Self { sub_steps: 4 }
    }
}

/// Installs a Box2D world and its ECS systems on Bevy's fixed update schedule.
#[derive(Clone, Debug, Default)]
pub struct BoxddPhysicsPlugin {
    gravity: Option<Vec2>,
    worker_count: Option<u32>,
    settings: BoxddStepSettings,
    length_units_per_meter: Option<f32>,
    event_interests: Option<BoxddEventInterests>,
}

impl BoxddPhysicsPlugin {
    pub fn with_gravity(mut self, gravity: Vec2) -> Self {
        self.gravity = Some(gravity);
        self
    }

    pub const fn with_worker_count(mut self, count: u32) -> Self {
        self.worker_count = Some(count);
        self
    }

    pub const fn with_sub_steps(mut self, sub_steps: i32) -> Self {
        self.settings.sub_steps = sub_steps;
        self
    }

    /// Configures the process-wide Box2D length scale. Set it before the first world is created.
    pub const fn with_length_units_per_meter(mut self, units: f32) -> Self {
        self.length_units_per_meter = Some(units);
        self
    }

    pub const fn with_event_interests(mut self, interests: BoxddEventInterests) -> Self {
        self.event_interests = Some(interests);
        self
    }
}

impl Plugin for BoxddPhysicsPlugin {
    fn build(&self, app: &mut App) {
        if let Some(units) = self.length_units_per_meter
            && units != boxdd::length_units_per_meter()
        {
            boxdd::set_length_units_per_meter(units)
                .expect("configure Box2D length units before creating any worlds");
        }
        let mut def = WorldDef::default();
        if let Some(gravity) = self.gravity {
            def.gravity = native(gravity);
        }
        if let Some(count) = self.worker_count {
            def.worker_count = count;
        }
        let mut physics = BoxddPhysicsWorld::new(def);
        if let Some(origin) = app.world().get_resource::<BoxddWorldOrigin>() {
            physics.origin = origin.active();
        }
        app.insert_resource(physics)
            .insert_resource(self.settings)
            .init_resource::<Time<Fixed>>()
            .init_resource::<BoxddEventInterests>()
            .add_message::<BoxddBodyMoveMessage>()
            .add_message::<BoxddContactBeginMessage>()
            .add_message::<BoxddContactEndMessage>()
            .add_message::<BoxddContactHitMessage>()
            .add_message::<BoxddSensorBeginMessage>()
            .add_message::<BoxddSensorEndMessage>()
            .add_message::<BoxddJointMessage>()
            .add_observer(bodies::parent_removed);
        if let Some(interests) = self.event_interests {
            app.insert_resource(interests);
        }
        app.configure_sets(
            FixedUpdate,
            (
                BoxddPhysicsSet::Prepare,
                BoxddPhysicsSet::Rebase,
                BoxddPhysicsSet::Step,
                BoxddPhysicsSet::Writeback,
            )
                .chain(),
        )
        .add_systems(
            FixedUpdate,
            (
                bodies::prepare_bodies,
                colliders::prepare_colliders,
                joints::prepare_joints::<DistanceJoint>,
                joints::prepare_joints::<RevoluteJoint>,
                joints::prepare_joints::<PrismaticJoint>,
                joints::prepare_joints::<WheelJoint>,
                joints::prepare_joints::<WeldJoint>,
                joints::prepare_joints::<MotorJoint>,
                joints::prepare_joints::<FilterJoint>,
                joints::prepare_joints::<MoverJoint>,
                joints::prepare_joints::<PogoJoint>,
                joints::prepare_joints::<MotionLockJoint>,
                bodies::apply_controls,
                effects::apply_volumes,
            )
                .chain()
                .in_set(BoxddPhysicsSet::Prepare),
        )
        .add_systems(FixedUpdate, origin::rebase.in_set(BoxddPhysicsSet::Rebase))
        .add_systems(FixedUpdate, messages::step.in_set(BoxddPhysicsSet::Step))
        .add_systems(
            FixedUpdate,
            bodies::writeback.in_set(BoxddPhysicsSet::Writeback),
        );
    }
}
