//! Fixed update scheduling and world creation.

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::{
    entity_disabling::Disabled,
    prelude::*,
    system::{ParamBuilder, QueryParamBuilder, SystemParamBuilder},
};
use bevy_math::Vec2;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use boxdd::WorldDef;

use crate::{
    bodies::{self, BodyPositions},
    colliders, effects,
    joints::{self, *},
    math::native,
    messages::{self, *},
    origin::{self, BoxddWorldOrigin, VolumeCenters},
    resources::BoxddPhysicsWorld,
};

/// Ordering points for systems that exchange data with the simulation.
#[derive(SystemSet, Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BoxddPhysicsSet {
    /// Synchronize ECS changes and apply forces and impulses.
    Prepare,
    /// Track effect centers and commit a requested origin change before stepping.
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
    world_def: Option<WorldDef>,
    settings: Option<BoxddStepSettings>,
    length_units_per_meter: Option<f32>,
    event_interests: Option<BoxddEventInterests>,
}

impl BoxddPhysicsPlugin {
    /// Configures the native world. Gravity and worker-count overrides take precedence.
    pub fn with_world_def(mut self, def: WorldDef) -> Self {
        self.world_def = Some(def);
        self
    }

    pub fn with_gravity(mut self, gravity: Vec2) -> Self {
        self.gravity = Some(gravity);
        self
    }

    pub const fn with_worker_count(mut self, count: u32) -> Self {
        self.worker_count = Some(count);
        self
    }

    pub const fn with_sub_steps(mut self, sub_steps: i32) -> Self {
        self.settings = Some(BoxddStepSettings { sub_steps });
        self
    }

    /// Configures the process-wide length scale before Box2D initializes. An existing runtime
    /// can be shared when its length scale matches `units`.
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
            && let Err(error) = boxdd::set_length_units_per_meter(units)
            && units != boxdd::length_units_per_meter()
        {
            panic!("configure Box2D length units before initializing Box2D: {error}");
        }
        if self.world_def.is_some()
            || self.gravity.is_some()
            || self.worker_count.is_some()
            || !app.world().contains_resource::<BoxddPhysicsWorld>()
        {
            let mut def = self.world_def.unwrap_or_default();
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
            app.insert_resource(physics);
        }
        if let Some(settings) = self.settings {
            app.insert_resource(settings);
        }
        app.init_resource::<BoxddStepSettings>()
            .init_resource::<Time<Fixed>>()
            .init_resource::<BoxddEventInterests>()
            .init_resource::<BodyPositions>()
            .init_resource::<VolumeCenters>()
            .add_message::<BoxddBodyMoveMessage>()
            .add_message::<BoxddContactBeginMessage>()
            .add_message::<BoxddContactEndMessage>()
            .add_message::<BoxddContactHitMessage>()
            .add_message::<BoxddSensorBeginMessage>()
            .add_message::<BoxddSensorEndMessage>()
            .add_message::<BoxddJointMessage>()
            .add_observer(bodies::parent_removed)
            .add_observer(entity_disabled)
            .add_observer(entity_enabled)
            .add_observer(transform_removed);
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
        .add_systems(
            FixedUpdate,
            (
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                QueryParamBuilder::new(origin::allow_disabling),
                QueryParamBuilder::new(origin::allow_disabling),
            )
                .build_system(origin::rebase)
                .in_set(BoxddPhysicsSet::Rebase),
        )
        .add_systems(FixedUpdate, messages::step.in_set(BoxddPhysicsSet::Step))
        .add_systems(
            FixedUpdate,
            bodies::writeback.in_set(BoxddPhysicsSet::Writeback),
        );
    }
}

fn entity_disabled(event: On<Add, Disabled>, physics: Option<ResMut<BoxddPhysicsWorld>>) {
    let Some(mut physics) = physics else {
        return;
    };
    physics.remove_body(event.entity);
    let (world, links) = physics.parts_mut();
    colliders::destroy_shape(world, links, event.entity);
    colliders::destroy_chain(world, links, event.entity);
    for kind in JOINT_TYPES {
        links.destroy_joint(world, event.entity, kind);
    }
}

fn entity_enabled(event: On<Remove, Disabled>, physics: Option<ResMut<BoxddPhysicsWorld>>) {
    let Some(mut physics) = physics else {
        return;
    };
    physics.links.dirty_bodies.insert(event.entity);
    physics.links.dirty_colliders.insert(event.entity);
    for kind in JOINT_TYPES {
        physics
            .links
            .dirty_joints
            .entry(kind)
            .or_default()
            .insert(event.entity);
    }
}

fn transform_removed(
    event: On<Remove, Transform>,
    physics: Option<ResMut<BoxddPhysicsWorld>>,
    positions: Option<ResMut<BodyPositions>>,
) {
    if let Some(mut positions) = positions {
        positions.0.remove(&event.entity);
    }
    if let Some(mut physics) = physics {
        physics.remove_body(event.entity);
        physics.links.dirty_colliders.insert(event.entity);
    }
}
