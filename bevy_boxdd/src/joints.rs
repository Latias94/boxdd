//! First-class ECS components for the ten Box2D joint types.

use bevy_ecs::{entity::EntityHashMap, lifecycle::HookContext, prelude::*, world::DeferredWorld};
use bevy_math::Vec2;
use boxdd::{ConstraintTuning, JointBase, JointId, JointType, Rot, World};

use crate::{
    BoxddPhysicsWorld,
    math::{bevy, native},
};

/// A frame relative to the origin and axes of a body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointFrame {
    pub anchor: Vec2,
    pub angle: f32,
}

impl JointFrame {
    pub const fn new(anchor: Vec2, angle: f32) -> Self {
        Self { anchor, angle }
    }

    fn native(self) -> boxdd::Transform {
        boxdd::Transform::new(native(self.anchor), Rot::from_radians(self.angle))
    }
}

/// Body entities, their local joint frames, and settings common to every constraint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointConfig {
    pub body_a: Entity,
    pub body_b: Entity,
    pub frame_a: JointFrame,
    pub frame_b: JointFrame,
    pub collide_connected: bool,
    pub tuning: ConstraintTuning,
    pub force_threshold: f32,
    pub torque_threshold: f32,
}

impl JointConfig {
    pub fn new(body_a: Entity, body_b: Entity) -> Self {
        Self::from_base(body_a, body_b, JointBase::default())
    }

    /// Capture local frames from a Bevy-local point and an x axis after both bodies are prepared.
    pub fn at_world_anchor(
        physics: &BoxddPhysicsWorld,
        body_a: Entity,
        body_b: Entity,
        anchor: Vec2,
        axis: Vec2,
    ) -> Option<Self> {
        let base = JointBase::from_world_anchor_and_axis(
            &physics.world(),
            physics.entity_body(body_a)?,
            physics.entity_body(body_b)?,
            physics.to_world(anchor),
            native(axis),
        )
        .ok()?;
        Some(Self::from_base(body_a, body_b, base))
    }

    fn from_base(body_a: Entity, body_b: Entity, base: JointBase) -> Self {
        Self {
            body_a,
            body_b,
            frame_a: JointFrame::new(bevy(base.local_frame_a.p), base.local_frame_a.q.radians()),
            frame_b: JointFrame::new(bevy(base.local_frame_b.p), base.local_frame_b.q.radians()),
            collide_connected: base.collide_connected,
            tuning: ConstraintTuning::new(base.constraint_hertz, base.constraint_damping_ratio),
            force_threshold: base.force_threshold,
            torque_threshold: base.torque_threshold,
        }
    }
}

pub(crate) trait JointComponent: Component + Copy + PartialEq {
    const KIND: JointType;
    fn config(&self) -> JointConfig;
    fn needs_replacement(&self, old: &Self) -> bool;
    fn create(&self, world: &mut World, base: JointBase) -> boxdd::Result<JointId>;
    fn patch(&self, world: &mut World, id: JointId, old: &Self) -> boxdd::Result<()>;
}

// Each declaration pairs the native definition fields with their runtime setters.
macro_rules! joint_component {
    (
        $(#[$doc:meta])*
        $name:ident : $kind:ident ($def:ident, $create:ident, $get_mut:ident) {
            $($(#[$field_doc:meta])* $field:ident : $ty:ident => $setter:ident,)*
        }
        $(ranges { $(($lower:ident, $upper:ident) => $range_setter:ident,)* })?
        $(creation { $($(#[$init_doc:meta])* $initial:ident : $init_ty:ident,)* })?
        $(locks { $($lock:ident => $axis:literal,)* })?
    ) => {
        $(#[$doc])*
        #[derive(Component, Clone, Copy, Debug, PartialEq)]
        #[component(on_remove = remove_joint::<$name>)]
        pub struct $name {
            pub config: JointConfig,
            $($(#[$field_doc])* pub $field: $ty,)*
            $($(pub $lower: f32, pub $upper: f32,)*)?
            $($($(#[$init_doc])* pub $initial: $init_ty,)*)?
            $($(pub $lock: bool,)*)?
        }

        impl $name {
            /// Use Box2D's defaults with local frames at both body origins.
            pub fn new(body_a: Entity, body_b: Entity) -> Self {
                let def = boxdd::$def::default();
                Self {
                    config: JointConfig::from_base(body_a, body_b, def.base),
                    $($field: joint_component!(@bevy $ty, def.$field),)*
                    $($($lower: def.$lower, $upper: def.$upper,)*)?
                    $($($initial: joint_component!(@bevy $init_ty, def.$initial),)*)?
                    $($($lock: def.$lock,)*)?
                }
            }

            pub fn with_local_anchors(self, anchor_a: Vec2, anchor_b: Vec2) -> Self {
                self.with_local_frames(JointFrame::new(anchor_a, 0.0), JointFrame::new(anchor_b, 0.0))
            }

            pub fn with_local_frames(mut self, frame_a: JointFrame, frame_b: JointFrame) -> Self {
                self.config.frame_a = frame_a;
                self.config.frame_b = frame_b;
                self
            }
        }

        impl JointComponent for $name {
            const KIND: JointType = JointType::$kind;

            fn config(&self) -> JointConfig { self.config }

            fn needs_replacement(&self, old: &Self) -> bool {
                self.config.body_a != old.config.body_a || self.config.body_b != old.config.body_b
                    $($(|| self.$initial != old.$initial)*)?
            }

            fn create(&self, world: &mut World, base: JointBase) -> boxdd::Result<JointId> {
                world.$create(boxdd::$def {
                    base,
                    $($field: joint_component!(@native $ty, self.$field),)*
                    $($($lower: self.$lower, $upper: self.$upper,)*)?
                    $($($initial: joint_component!(@native $init_ty, self.$initial),)*)?
                    $($($lock: self.$lock,)*)?
                })
            }

            fn patch(&self, world: &mut World, id: JointId, old: &Self) -> boxdd::Result<()> {
                let mut joint = world.$get_mut(id)?;
                let config = self.config;
                if config.frame_a != old.config.frame_a { joint.set_local_frame_a(config.frame_a.native()); }
                if config.frame_b != old.config.frame_b { joint.set_local_frame_b(config.frame_b.native()); }
                if config.collide_connected != old.config.collide_connected { joint.set_collide_connected(config.collide_connected); }
                if config.tuning != old.config.tuning { joint.set_constraint_tuning(config.tuning); }
                if config.force_threshold != old.config.force_threshold { joint.set_force_threshold(config.force_threshold); }
                if config.torque_threshold != old.config.torque_threshold { joint.set_torque_threshold(config.torque_threshold); }
                $(if self.$field != old.$field { joint.$setter(joint_component!(@native $ty, self.$field)); })*
                $($(if (self.$lower, self.$upper) != (old.$lower, old.$upper) {
                    joint.$range_setter(self.$lower, self.$upper);
                })*)?
                $($(if self.$lock != old.$lock { joint.enable_linear_lock($axis, self.$lock); })*)?
                joint.wake_bodies();
                Ok(())
            }
        }
    };
    (@bevy Vec2, $value:expr) => { bevy($value) };
    (@bevy $ty:ident, $value:expr) => { $value };
    (@native Vec2, $value:expr) => { native($value) };
    (@native $ty:ident, $value:expr) => { $value };
}

joint_component! {
    /// Fixed distance or spring between two anchors. Limits and motor require the spring.
    DistanceJoint: Distance (DistanceJointDef, create_distance_joint, distance_joint_mut) {
        rest_length: f32 => set_rest_length,
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz,
        spring_damping_ratio: f32 => set_spring_damping_ratio,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_force: f32 => set_max_motor_force,
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges {
        (lower_spring_force, upper_spring_force) => set_spring_force_range,
        (min_length, max_length) => set_limits,
    }
}

joint_component! {
    /// A pivot with optional angular spring, limits, and motor.
    RevoluteJoint: Revolute (RevoluteJointDef, create_revolute_joint, revolute_joint_mut) {
        target_angle: f32 => set_target_angle,
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz,
        spring_damping_ratio: f32 => set_spring_damping_ratio,
        max_spring_torque: f32 => set_max_spring_torque,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_torque: f32 => set_max_motor_torque,
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges { (lower_angle, upper_angle) => set_limits, }
}

joint_component! {
    /// A slider along frame A's x axis with optional spring, limits, and motor.
    PrismaticJoint: Prismatic (PrismaticJointDef, create_prismatic_joint, prismatic_joint_mut) {
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz,
        spring_damping_ratio: f32 => set_spring_damping_ratio,
        target_translation: f32 => set_target_translation,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_force: f32 => set_max_motor_force,
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges { (lower_translation, upper_translation) => set_limits, }
}

joint_component! {
    /// A suspension along frame A's x axis with free or motor-driven rotation.
    WheelJoint: Wheel (WheelJointDef, create_wheel_joint, wheel_joint_mut) {
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz,
        spring_damping_ratio: f32 => set_spring_damping_ratio,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_torque: f32 => set_max_motor_torque,
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges { (lower_translation, upper_translation) => set_limits, }
}

joint_component! {
    /// Holds two frames together with separate linear and angular stiffness.
    WeldJoint: Weld (WeldJointDef, create_weld_joint, weld_joint_mut) {
        linear_hertz: f32 => set_linear_hertz,
        linear_damping_ratio: f32 => set_linear_damping_ratio,
        angular_hertz: f32 => set_angular_hertz,
        angular_damping_ratio: f32 => set_angular_damping_ratio,
    }
}

joint_component! {
    /// Drives relative linear and angular velocity and optionally holds the frames together.
    MotorJoint: Motor (MotorJointDef, create_motor_joint, motor_joint_mut) {
        linear_velocity: Vec2 => set_linear_velocity,
        angular_velocity: f32 => set_angular_velocity,
        max_velocity_force: f32 => set_max_velocity_force,
        max_velocity_torque: f32 => set_max_velocity_torque,
        linear_hertz: f32 => set_linear_hertz,
        linear_damping_ratio: f32 => set_linear_damping_ratio,
        angular_hertz: f32 => set_angular_hertz,
        angular_damping_ratio: f32 => set_angular_damping_ratio,
        max_spring_force: f32 => set_max_spring_force,
        max_spring_torque: f32 => set_max_spring_torque,
    }
}

joint_component! {
    /// Controls collision between two bodies without constraining their motion.
    FilterJoint: Filter (FilterJointDef, create_filter_joint, filter_joint_mut) {}
}

joint_component! {
    /// Drives a dynamic character mover along two axes with independent force limits.
    MoverJoint: Mover (MoverJointDef, create_mover_joint, mover_joint_mut) {
        linear_velocity: Vec2 => set_linear_velocity,
        max_velocity_force: Vec2 => set_max_velocity_force,
    }
}

joint_component! {
    /// A dynamic mover's ground spring along frame B's y axis.
    PogoJoint: Pogo (PogoJointDef, create_pogo_joint, pogo_joint_mut) {
        rest_length: f32 => set_rest_length,
        spring_hertz: f32 => set_spring_hertz,
        spring_damping_ratio: f32 => set_spring_damping_ratio,
    }
    creation {
        /// Ground normal in world axes. Changing it creates a new native joint.
        normal: Vec2,
        /// Creation-time tension limit in newtons.
        max_tension_force: f32,
        /// Creation-time compression limit in newtons.
        max_compression_force: f32,
        /// Optional initial warm-start impulse.
        impulse: f32,
        /// Optional initial spring velocity.
        velocity: f32,
    }
}

joint_component! {
    /// Restricts translation along either axis of frame A.
    MotionLockJoint: MotionLock (MotionLockJointDef, create_motion_lock_joint, motion_lock_joint_mut) {}
    locks { lock_linear_x => 0, lock_linear_y => 1, }
}

fn remove_joint<J: JointComponent>(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        let (world, links) = physics.parts_mut();
        links.destroy_joint(world, context.entity, J::KIND);
        links
            .dirty_joints
            .entry(J::KIND)
            .or_default()
            .insert(context.entity);
    }
}

pub(crate) fn prepare_joints<J: JointComponent>(
    mut physics: ResMut<BoxddPhysicsWorld>,
    changed: Query<Entity, Changed<J>>,
    joints: Query<&J>,
    mut applied: Local<EntityHashMap<J>>,
) {
    let (world, links) = physics.parts_mut();
    let mut dirty = links.dirty_joints.remove(&J::KIND).unwrap_or_default();
    dirty.extend(changed.iter());
    for entity in dirty {
        let Ok(joint) = joints.get(entity) else {
            applied.remove(&entity);
            continue;
        };
        let config = joint.config();
        let (Some(body_a), Some(body_b)) = (
            links.bodies.get(&config.body_a),
            links.bodies.get(&config.body_b),
        ) else {
            links.destroy_joint(world, entity, J::KIND);
            links
                .dirty_joints
                .entry(J::KIND)
                .or_default()
                .insert(entity);
            continue;
        };
        let key = (entity, J::KIND);
        let result = if let (Some(&id), Some(old)) = (links.joints.get(&key), applied.get(&entity))
            && !joint.needs_replacement(old)
        {
            if joint == old {
                continue;
            }
            joint.patch(world, id, old)
        } else {
            let base = JointBase::new(body_a.id, body_b.id)
                .local_frames(config.frame_a.native(), config.frame_b.native())
                .collide_connected(config.collide_connected)
                .constraint_tuning(config.tuning)
                .force_threshold(config.force_threshold)
                .torque_threshold(config.torque_threshold);
            joint.create(world, base).map(|id| {
                links.destroy_joint(world, entity, J::KIND);
                links.joints.insert(key, id);
                links.joint_entities.insert(id, key);
            })
        };
        match result {
            Ok(()) => {
                applied.insert(entity, *joint);
            }
            Err(error) => log::warn!("{:?} joint on {entity}: {error}", J::KIND),
        }
    }
}
