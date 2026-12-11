//! First-class ECS components for the ten Box2D joint types.

use bevy_ecs::{
    entity::{EntityHashMap, EntityHashSet, EntityMapper, MapEntities},
    lifecycle::HookContext,
    prelude::*,
    world::DeferredWorld,
};
use bevy_math::Vec2;
use boxdd::{
    BodyId, ConstraintTuning, Error, JointBase, JointId, JointType, Rot, World, WorldToken,
};

use crate::{
    BoxddPhysicsWorld, BoxddWorldRead,
    math::{bevy, native, nonnegative},
};

pub(crate) const JOINT_TYPES: [JointType; 10] = [
    JointType::Distance,
    JointType::Revolute,
    JointType::Prismatic,
    JointType::Wheel,
    JointType::Weld,
    JointType::Motor,
    JointType::Filter,
    JointType::Mover,
    JointType::Pogo,
    JointType::MotionLock,
];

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
        boxdd::Transform::new(
            native(self.anchor),
            Rot::from_radians(self.angle % std::f32::consts::TAU),
        )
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
    pub const fn new(body_a: Entity, body_b: Entity) -> Self {
        Self {
            body_a,
            body_b,
            frame_a: JointFrame::new(Vec2::ZERO, 0.0),
            frame_b: JointFrame::new(Vec2::ZERO, 0.0),
            collide_connected: false,
            tuning: ConstraintTuning::new(60.0, 2.0),
            force_threshold: f32::MAX,
            torque_threshold: f32::MAX,
        }
    }

    /// Capture local frames from a Bevy-local point and an x axis after both bodies are prepared.
    pub fn at_world_anchor(
        world: &BoxddWorldRead<'_>,
        body_a: Entity,
        body_b: Entity,
        anchor: Vec2,
        axis: Vec2,
    ) -> boxdd::Result<Self> {
        let [id_a, id_b] = Self::resolve(world, body_a, body_b, "JointConfig::at_world_anchor")?;
        let base = JointBase::from_world_anchor_and_axis(
            world.raw(),
            id_a,
            id_b,
            world.to_world(anchor),
            native(axis),
        )?;
        Ok(Self::from_base(body_a, body_b, base))
    }

    /// Capture frames at separate Bevy-local points, with axes aligned to the world axes.
    pub fn at_world_anchors(
        world: &BoxddWorldRead<'_>,
        body_a: Entity,
        body_b: Entity,
        anchor_a: Vec2,
        anchor_b: Vec2,
    ) -> boxdd::Result<Self> {
        let [id_a, id_b] = Self::resolve(world, body_a, body_b, "JointConfig::at_world_anchors")?;
        let base = JointBase::from_world_anchors(
            world.raw(),
            id_a,
            id_b,
            world.to_world(anchor_a),
            world.to_world(anchor_b),
        )?;
        Ok(Self::from_base(body_a, body_b, base))
    }

    fn resolve(
        world: &BoxddWorldRead<'_>,
        body_a: Entity,
        body_b: Entity,
        operation: &'static str,
    ) -> boxdd::Result<[BodyId; 2]> {
        Self::new(body_a, body_b).validate(operation)?;
        Ok([
            world
                .entity_body(body_a)
                .ok_or_else(|| Error::invalid_argument(operation, "body_a has no native body"))?,
            world
                .entity_body(body_b)
                .ok_or_else(|| Error::invalid_argument(operation, "body_b has no native body"))?,
        ])
    }

    fn validate(&self, operation: &'static str) -> boxdd::Result<()> {
        if self.body_a == self.body_b {
            return Err(Error::invalid_argument(
                operation,
                "joint endpoints must be different entities",
            ));
        }
        if [self.frame_a, self.frame_b]
            .iter()
            .any(|frame| !frame.anchor.is_finite() || !frame.angle.is_finite())
        {
            return Err(Error::invalid_argument(
                operation,
                "joint frames must be finite",
            ));
        }
        if !valid_softness(self.tuning.hertz)
            || !valid_softness(self.tuning.damping_ratio)
            || !nonnegative(self.force_threshold)
            || !nonnegative(self.torque_threshold)
        {
            return Err(Error::invalid_argument(
                operation,
                "joint tuning and thresholds must be finite and nonnegative",
            ));
        }
        Ok(())
    }

    fn native(&self, body_a: BodyId, body_b: BodyId) -> JointBase {
        JointBase::new(body_a, body_b)
            .local_frames(self.frame_a.native(), self.frame_b.native())
            .collide_connected(self.collide_connected)
            .constraint_tuning(self.tuning)
            .force_threshold(self.force_threshold)
            .torque_threshold(self.torque_threshold)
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

impl MapEntities for JointConfig {
    fn map_entities<E: EntityMapper>(&mut self, mapper: &mut E) {
        self.body_a = mapper.get_mapped(self.body_a);
        self.body_b = mapper.get_mapped(self.body_b);
    }
}

pub(crate) trait JointComponent: Component + Copy + PartialEq {
    const KIND: JointType;
    fn config(&self) -> JointConfig;
    fn validate(&self) -> boxdd::Result<()>;
    fn needs_replacement(&self, old: &Self) -> bool;
    fn create(&self, world: &mut World, body_a: BodyId, body_b: BodyId) -> boxdd::Result<JointId>;
    fn patch(&self, world: &mut World, id: JointId, old: &Self) -> boxdd::Result<()>;
}

// Each declaration pairs the native definition fields with their runtime setters.
macro_rules! joint_component {
    (
        $(#[$doc:meta])*
        $name:ident : $kind:ident ($def:ident, $create:ident, $get_mut:ident) {
            $($(#[$field_doc:meta])* $field:ident : $ty:ident => $setter:ident $([$check:ident])? $(= $default:expr)?,)*
        }
        $(ranges { $(($lower:ident, $upper:ident) => $range_setter:ident $([$range_check:ident])? $(= [$lower_default:expr, $upper_default:expr])?,)* })?
        $(creation { $($(#[$init_doc:meta])* $initial:ident : $init_ty:ident $([$init_check:ident])?,)* })?
        $(locks { $($lock:ident,)* })?
        $(validate($joint:ident) { $valid:expr => $message:literal })?
    ) => {
        $(#[$doc])*
        #[derive(Component, Clone, Copy, Debug, PartialEq)]
        #[component(on_remove = remove_joint::<$name>)]
        pub struct $name {
            #[entities]
            pub config: JointConfig,
            $($(#[$field_doc])* pub $field: $ty,)*
            $($(pub $lower: f32, pub $upper: f32,)*)?
            $($($(#[$init_doc])* pub $initial: $init_ty,)*)?
            $($(pub $lock: bool,)*)?
        }

        impl $name {
            /// Use Box2D's defaults with local frames at both body origins.
            pub fn new(body_a: Entity, body_b: Entity) -> Self {
                Self {
                    config: JointConfig::new(body_a, body_b),
                    $($field: joint_component!(@default $($default)?),)*
                    $($($lower: joint_component!(@default $($lower_default)?), $upper: joint_component!(@default $($upper_default)?),)*)?
                    $($($initial: Default::default(),)*)?
                    $($($lock: false,)*)?
                }
            }

            pub fn with_local_anchors(mut self, anchor_a: Vec2, anchor_b: Vec2) -> Self {
                self.config.frame_a.anchor = anchor_a;
                self.config.frame_b.anchor = anchor_b;
                self
            }

            pub fn with_local_frames(mut self, frame_a: JointFrame, frame_b: JointFrame) -> Self {
                self.config.frame_a = frame_a;
                self.config.frame_b = frame_b;
                self
            }

            #[cfg(test)]
            fn assert_native_defaults(body_a: Entity, body_b: Entity, base: JointBase) {
                let def = boxdd::$def::new(base);
                let joint = Self::new(body_a, body_b);
                assert_eq!(joint.config, JointConfig::from_base(body_a, body_b, def.base));
                $(assert_eq!(joint.$field, joint_component!(@bevy $ty, def.$field));)*
                $($(assert_eq!((joint.$lower, joint.$upper), (def.$lower, def.$upper));)*)?
                $($(assert_eq!(joint.$initial, joint_component!(@bevy $init_ty, def.$initial));)*)?
                $($(assert_eq!(joint.$lock, def.$lock);)*)?
            }
        }

        impl JointComponent for $name {
            const KIND: JointType = JointType::$kind;

            fn config(&self) -> JointConfig { self.config }

            fn validate(&self) -> boxdd::Result<()> {
                let operation = stringify!($name);
                self.config.validate(operation)?;
                $(joint_component!(@check operation, self.$field: $ty $([$check])?);)*
                $($(joint_component!(@check operation, self.$initial: $init_ty $([$init_check])?);)*)?
                $($(joint_component!(@range operation, self.$lower, $upper $([$range_check])?);)*)?
                $(let $joint = self;
                if !$valid {
                    return Err(Error::invalid_argument(operation, $message));
                })?
                Ok(())
            }
            fn needs_replacement(&self, old: &Self) -> bool {
                self.config.body_a != old.config.body_a || self.config.body_b != old.config.body_b
                    $($(|| self.$initial != old.$initial)*)?
            }

            fn create(&self, world: &mut World, body_a: BodyId, body_b: BodyId) -> boxdd::Result<JointId> {
                world.$create(boxdd::$def {
                    base: self.config.native(body_a, body_b),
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
                $($(if self.$lock != old.$lock { joint.$lock(self.$lock); })*)?
                joint.wake_bodies();
                Ok(())
            }
        }
    };
    (@check $operation:ident, $joint:ident.$field:ident: bool) => {};
    (@check $operation:ident, $joint:ident.$field:ident: $ty:ident) => {
        if !$joint.$field.is_finite() {
            return Err(Error::invalid_argument($operation, concat!(stringify!($field), " must be finite")));
        }
    };
    (@check $operation:ident, $joint:ident.$field:ident: $ty:ident [$check:ident]) => {
        if !$check($joint.$field) {
            return Err(Error::invalid_argument($operation, concat!("invalid ", stringify!($field))));
        }
    };
    (@range $operation:ident, $joint:ident.$lower:ident, $upper:ident) => {
        if !$joint.$lower.is_finite() || !$joint.$upper.is_finite() || $joint.$lower > $joint.$upper {
            return Err(Error::invalid_argument($operation, concat!(
                stringify!($lower), " and ", stringify!($upper), " must be finite and ordered"
            )));
        }
    };
    (@range $operation:ident, $joint:ident.$lower:ident, $upper:ident [finite]) => {
        joint_component!(@check $operation, $joint.$lower: f32);
        joint_component!(@check $operation, $joint.$upper: f32);
    };
    (@bevy Vec2, $value:expr) => { bevy($value) };
    (@bevy $ty:ident, $value:expr) => { $value };
    (@default) => { Default::default() };
    (@default $value:expr) => { $value };
    (@native Vec2, $value:expr) => { native($value) };
    (@native $ty:ident, $value:expr) => { $value };
}

fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}

fn nonnegative_vec2(value: Vec2) -> bool {
    nonnegative(value.x) && nonnegative(value.y)
}

// Match the native wrapper's spring coefficient bounds before patching any joint fields.
fn valid_softness(value: f32) -> bool {
    (0.0..=1.0e6).contains(&value)
}

#[cfg(feature = "double-precision")]
const DEFAULT_MAX_LENGTH: f32 = 100_000_000.0;
#[cfg(not(feature = "double-precision"))]
const DEFAULT_MAX_LENGTH: f32 = 100_000.0;

joint_component! {
    /// Fixed distance or spring between two anchors. Limits and motor require the spring.
    DistanceJoint: Distance (DistanceJointDef, create_distance_joint, distance_joint_mut) {
        rest_length: f32 => set_rest_length [positive] = 1.0,
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz [valid_softness],
        spring_damping_ratio: f32 => set_spring_damping_ratio [valid_softness],
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_force: f32 => set_max_motor_force [nonnegative],
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges {
        (lower_spring_force, upper_spring_force) => set_spring_force_range = [-f32::MAX, f32::MAX],
        // Box2D clamps and orders these bounds on both creation and update.
        (min_length, max_length) => set_limits [finite] = [0.0, DEFAULT_MAX_LENGTH],
    }
}

joint_component! {
    /// A pivot with optional angular spring, limits, and motor.
    RevoluteJoint: Revolute (RevoluteJointDef, create_revolute_joint, revolute_joint_mut) {
        target_angle: f32 => set_target_angle,
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz [valid_softness],
        spring_damping_ratio: f32 => set_spring_damping_ratio [valid_softness],
        max_spring_torque: f32 => set_max_spring_torque [nonnegative] = f32::MAX,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_torque: f32 => set_max_motor_torque [nonnegative],
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges { (lower_angle, upper_angle) => set_limits, }
}

joint_component! {
    /// A slider along frame A's x axis with optional spring, limits, and motor.
    PrismaticJoint: Prismatic (PrismaticJointDef, create_prismatic_joint, prismatic_joint_mut) {
        enable_spring: bool => enable_spring,
        spring_hertz: f32 => set_spring_hertz [valid_softness],
        spring_damping_ratio: f32 => set_spring_damping_ratio [valid_softness],
        target_translation: f32 => set_target_translation,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_force: f32 => set_max_motor_force [nonnegative],
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges { (lower_translation, upper_translation) => set_limits, }
}

joint_component! {
    /// A suspension along frame A's x axis with free or motor-driven rotation.
    WheelJoint: Wheel (WheelJointDef, create_wheel_joint, wheel_joint_mut) {
        enable_spring: bool => enable_spring = true,
        spring_hertz: f32 => set_spring_hertz [valid_softness] = 1.0,
        spring_damping_ratio: f32 => set_spring_damping_ratio [valid_softness] = 0.7,
        enable_limit: bool => enable_limit,
        enable_motor: bool => enable_motor,
        max_motor_torque: f32 => set_max_motor_torque [nonnegative],
        target_motor_speed: f32 => set_target_motor_speed,
    }
    ranges { (lower_translation, upper_translation) => set_limits, }
}

joint_component! {
    /// Holds two frames together with separate linear and angular stiffness.
    WeldJoint: Weld (WeldJointDef, create_weld_joint, weld_joint_mut) {
        linear_hertz: f32 => set_linear_hertz [valid_softness],
        linear_damping_ratio: f32 => set_linear_damping_ratio [valid_softness],
        angular_hertz: f32 => set_angular_hertz [valid_softness],
        angular_damping_ratio: f32 => set_angular_damping_ratio [valid_softness],
    }
}

joint_component! {
    /// Drives relative linear and angular velocity and optionally holds the frames together.
    MotorJoint: Motor (MotorJointDef, create_motor_joint, motor_joint_mut) {
        linear_velocity: Vec2 => set_linear_velocity,
        angular_velocity: f32 => set_angular_velocity,
        max_velocity_force: f32 => set_max_velocity_force [nonnegative],
        max_velocity_torque: f32 => set_max_velocity_torque [nonnegative],
        linear_hertz: f32 => set_linear_hertz [valid_softness],
        linear_damping_ratio: f32 => set_linear_damping_ratio [valid_softness],
        angular_hertz: f32 => set_angular_hertz [valid_softness],
        angular_damping_ratio: f32 => set_angular_damping_ratio [valid_softness],
        max_spring_force: f32 => set_max_spring_force [nonnegative],
        max_spring_torque: f32 => set_max_spring_torque [nonnegative],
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
        max_velocity_force: Vec2 => set_max_velocity_force [nonnegative_vec2],
    }
}

joint_component! {
    /// A dynamic mover's ground spring along frame B's y axis.
    PogoJoint: Pogo (PogoJointDef, create_pogo_joint, pogo_joint_mut) {
        rest_length: f32 => set_rest_length [nonnegative],
        spring_hertz: f32 => set_spring_hertz [valid_softness],
        spring_damping_ratio: f32 => set_spring_damping_ratio [valid_softness],
    }
    creation {
        /// Ground normal in world axes. Changing it creates a new native joint.
        normal: Vec2,
        /// Creation-time tension limit in newtons.
        max_tension_force: f32 [nonnegative],
        /// Creation-time compression limit in newtons.
        max_compression_force: f32 [nonnegative],
        /// Optional initial warm-start impulse.
        impulse: f32,
        /// Optional initial spring velocity.
        velocity: f32,
    }
    validate(joint) {
        (joint.spring_hertz == 0.0 || native(joint.normal).normalize_or_zero() != boxdd::Vec2::ZERO)
            => "an active pogo spring needs a nonzero normal"
    }
}

joint_component! {
    /// Restricts translation along either axis of frame A.
    MotionLockJoint: MotionLock (MotionLockJointDef, create_motion_lock_joint, motion_lock_joint_mut) {}
    locks { lock_linear_x, lock_linear_y, }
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

pub(crate) struct JointSync<J> {
    token: Option<WorldToken>,
    active: EntityHashSet,
    applied: EntityHashMap<J>,
}

impl<J> Default for JointSync<J> {
    fn default() -> Self {
        Self {
            token: None,
            active: EntityHashSet::default(),
            applied: EntityHashMap::default(),
        }
    }
}

pub(crate) fn prepare_joints<J: JointComponent>(
    mut physics: ResMut<BoxddPhysicsWorld>,
    changed: Query<Entity, Changed<J>>,
    joints: Query<(Entity, &J)>,
    mut state: Local<JointSync<J>>,
) {
    let (world, links) = physics.parts_mut();
    let JointSync {
        token,
        active,
        applied,
    } = &mut *state;
    let mut dirty = links.dirty_joints.remove(&J::KIND).unwrap_or_default();
    if *token != Some(world.token()) {
        *token = Some(world.token());
        active.clear();
        applied.clear();
    }
    let inactive: Vec<_> = active
        .iter()
        .copied()
        .filter(|&entity| !joints.contains(entity))
        .collect();
    for entity in inactive {
        links.destroy_joint(world, entity, J::KIND);
        applied.remove(&entity);
        active.remove(&entity);
    }
    dirty.extend(changed.iter());
    dirty.extend(
        joints
            .iter()
            .filter_map(|(entity, _)| active.insert(entity).then_some(entity)),
    );
    for entity in dirty {
        let key = (entity, J::KIND);
        links.clear_joint_wait(key);
        let Ok((_, joint)) = joints.get(entity) else {
            applied.remove(&entity);
            continue;
        };
        if let Err(error) = joint.validate() {
            log::warn!("{:?} joint on {entity}: {error}", J::KIND);
            continue;
        }
        let config = joint.config();
        let body_a = links.bodies.get(&config.body_a).map(|body| body.id);
        let body_b = links.bodies.get(&config.body_b).map(|body| body.id);
        let (Some(body_a), Some(body_b)) = (body_a, body_b) else {
            links.destroy_joint(world, entity, J::KIND);
            applied.remove(&entity);
            links.wait_for_joint_endpoints(
                key,
                [
                    body_a.is_none().then_some(config.body_a),
                    body_b.is_none().then_some(config.body_b),
                ],
            );
            continue;
        };
        let result = if let (Some(&id), Some(old)) = (links.joints.get(&key), applied.get(&entity))
            && !joint.needs_replacement(old)
        {
            if joint == old {
                continue;
            }
            joint.patch(world, id, old)
        } else {
            joint.create(world, body_a, body_b).map(|id| {
                links.destroy_joint(world, entity, J::KIND);
                if J::KIND != JointType::Filter {
                    world
                        .joint_mut(id)
                        .expect("newly created joint")
                        .wake_bodies();
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_defaults_match_native_defaults() {
        let mut world = World::new(boxdd::WorldDef::default());
        assert_eq!(boxdd::length_units_per_meter(), 1.0);
        let body = boxdd::BodyDef::default();
        assert_eq!(
            crate::BodySettings::default(),
            crate::BodySettings {
                gravity_scale: body.gravity_scale,
                linear_damping: body.linear_damping,
                angular_damping: body.angular_damping,
                sleep_enabled: body.enable_sleeping,
                bullet: body.is_bullet,
                fixed_rotation: body.fixed_rotation,
            }
        );
        let material = boxdd::ShapeDef::default();
        assert_eq!(
            crate::PhysicsMaterial::default(),
            crate::PhysicsMaterial {
                density: material.density,
                surface: material.material,
                filter: material.filter,
                is_sensor: material.is_sensor,
                enable_custom_filtering: material.enable_custom_filtering,
                enable_sensor_events: material.enable_sensor_events,
                enable_contact_events: material.enable_contact_events,
                enable_hit_events: material.enable_hit_events,
                enable_pre_solve_events: material.enable_pre_solve_events,
            }
        );
        let explosion = boxdd::ExplosionDef::default();
        assert_eq!(
            crate::BoxddExplosion::default(),
            crate::BoxddExplosion {
                position: bevy(explosion.position.relative_to(boxdd::Position::ZERO)),
                radius: explosion.radius,
                falloff: explosion.falloff,
                impulse_per_length: explosion.impulse_per_length,
                mask_bits: explosion.mask_bits,
            }
        );

        let id_a = world.create_body(&body);
        let id_b = world.create_body(body);
        let mut ecs = bevy_ecs::world::World::new();
        let body_a = ecs.spawn_empty().id();
        let body_b = ecs.spawn_empty().id();
        let base = JointBase::new(id_a, id_b);
        DistanceJoint::assert_native_defaults(body_a, body_b, base);
        RevoluteJoint::assert_native_defaults(body_a, body_b, base);
        PrismaticJoint::assert_native_defaults(body_a, body_b, base);
        WheelJoint::assert_native_defaults(body_a, body_b, base);
        WeldJoint::assert_native_defaults(body_a, body_b, base);
        MotorJoint::assert_native_defaults(body_a, body_b, base);
        FilterJoint::assert_native_defaults(body_a, body_b, base);
        MoverJoint::assert_native_defaults(body_a, body_b, base);
        PogoJoint::assert_native_defaults(body_a, body_b, base);
        MotionLockJoint::assert_native_defaults(body_a, body_b, base);
    }
}
