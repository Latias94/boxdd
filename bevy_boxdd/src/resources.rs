//! The physics resource and ECS-to-Box2D identity mappings.

use std::{
    collections::{BTreeSet, HashMap},
    ops::Deref,
    sync::{Mutex, MutexGuard, PoisonError},
};

use bevy_ecs::{change_detection::Tick, entity::EntityHashMap, prelude::*};
use bevy_math::Vec2;
use boxdd::{BodyId, ChainId, JointId, JointType, Position, ShapeId, World, WorldDef};

use crate::{
    bodies::BodyBinding,
    colliders::{ChainBinding, ShapeBinding},
    math::{native, project},
};

/// A shared Bevy resource owning a single Box2D simulation.
///
/// Box2D's Rust world is `Send + !Sync`. Shared callers serialize native access through a
/// read guard, while Bevy's exclusive resource borrow grants direct mutable access.
#[derive(Resource)]
pub struct BoxddPhysicsWorld {
    native: Mutex<World>,
    pub(crate) links: Links,
    pub(crate) origin: Position,
    pub(crate) origin_initialized: bool,
    native_edited: bool,
}

impl BoxddPhysicsWorld {
    pub fn new(def: WorldDef) -> Self {
        Self {
            native: Mutex::new(World::new(def)),
            links: Links::default(),
            origin: Position::ZERO,
            origin_initialized: false,
            native_edited: false,
        }
    }

    /// Borrows the native world for inspection or queries. Drop the guard before taking another
    /// native read guard on this resource. Identity and coordinate lookups can run under the guard.
    pub fn world(&self) -> BoxddWorldRead<'_> {
        BoxddWorldRead(self.native.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Gives exclusive access to native methods. The next `Prepare` recreates any ECS objects
    /// destroyed through this borrow whose authoring components are still present.
    pub fn world_mut(&mut self) -> &mut World {
        self.native_edited = true;
        self.native
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The last synchronized native handle for the given body entity.
    pub fn entity_body(&self, entity: Entity) -> Option<BodyId> {
        self.links.bodies.get(&entity).map(|body| body.id)
    }

    pub fn body_entity(&self, id: BodyId) -> Option<Entity> {
        self.links.body_entities.get(&id).copied()
    }

    /// Returns a collider entity, including the origin entity of a chain segment.
    pub fn shape_entity(&self, id: ShapeId) -> Option<Entity> {
        self.links.shape_entities.get(&id).copied()
    }

    pub fn entity_shape(&self, entity: Entity) -> Option<ShapeId> {
        self.links.shapes.get(&entity).map(|shape| shape.id)
    }

    pub fn joint_entity(&self, id: JointId) -> Option<Entity> {
        self.links
            .joint_entities
            .get(&id)
            .map(|(entity, _)| *entity)
    }

    pub fn entity_joint(&self, entity: Entity, kind: JointType) -> Option<JointId> {
        self.links.joints.get(&(entity, kind)).copied()
    }

    pub fn chain_entity(&self, id: ChainId) -> Option<Entity> {
        self.links.chain_entities.get(&id).copied()
    }

    pub fn entity_chain(&self, entity: Entity) -> Option<ChainId> {
        self.links.chains.get(&entity).map(|chain| chain.id)
    }

    /// Converts a Bevy-local point to absolute native coordinates.
    pub fn to_world(&self, point: Vec2) -> Position {
        self.origin + native(point)
    }

    /// Projects an absolute native point into the current Bevy frame.
    pub fn to_local(&self, point: Position) -> Vec2 {
        project(point, self.origin)
    }

    pub(crate) fn parts_mut(&mut self) -> (&mut World, &mut Links) {
        (
            self.native
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner),
            &mut self.links,
        )
    }

    pub(crate) fn remove_body(&mut self, entity: Entity) {
        let (world, links) = self.parts_mut();
        let Some(body) = links.forget_body(entity) else {
            return;
        };
        if let Some(body_ref) = world.body(body) {
            for joint in body_ref.joints() {
                if let Some((entity, kind)) = links.joint_entities.remove(&joint) {
                    links.joints.remove(&(entity, kind));
                    links.dirty_joints.entry(kind).or_default().insert(entity);
                }
            }
            for shape in body_ref.shapes() {
                if let Some(&entity) = links.shape_entities.get(&shape) {
                    links.forget_shape(entity);
                    links.forget_chain(entity);
                    links.dirty_colliders.insert(entity);
                }
            }
            world.destroy_body(body);
        }
    }

    /// Only runs after a caller has used the native mutable escape hatch.
    pub(crate) fn forget_destroyed(&mut self) {
        if !std::mem::take(&mut self.native_edited) {
            return;
        }
        let (world, links) = self.parts_mut();
        let destroyed_bodies: Vec<_> = links
            .bodies
            .iter()
            .filter_map(|(&entity, body)| (!world.is_body_valid(body.id)).then_some(entity))
            .collect();
        for entity in destroyed_bodies {
            links.forget_body(entity);
            links.dirty_bodies.insert(entity);
        }
        let destroyed_shapes: Vec<_> = links
            .shapes
            .iter()
            .filter_map(|(&entity, shape)| (!world.is_shape_valid(shape.id)).then_some(entity))
            .collect();
        for entity in destroyed_shapes {
            links.forget_shape(entity);
            links.dirty_colliders.insert(entity);
        }
        let destroyed_chains: Vec<_> = links
            .chains
            .iter()
            .filter_map(|(&entity, chain)| (!world.is_chain_valid(chain.id)).then_some(entity))
            .collect();
        for entity in destroyed_chains {
            links.forget_chain(entity);
            links.dirty_colliders.insert(entity);
        }
        links.joints.retain(|&(entity, kind), id| {
            let live = world.is_joint_valid(*id);
            if !live {
                links.joint_entities.remove(id);
                links.dirty_joints.entry(kind).or_default().insert(entity);
            }
            live
        });
    }
}

impl Default for BoxddPhysicsWorld {
    fn default() -> Self {
        Self::new(WorldDef::default())
    }
}

/// Scoped shared access to the native world. Supports `&World` methods through `Deref`.
pub struct BoxddWorldRead<'a>(MutexGuard<'a, World>);

impl Deref for BoxddWorldRead<'_> {
    type Target = World;

    fn deref(&self) -> &World {
        &self.0
    }
}

#[derive(Default)]
pub(crate) struct Links {
    pub bodies: EntityHashMap<BodyBinding>,
    pub body_entities: HashMap<BodyId, Entity>,
    pub shapes: EntityHashMap<ShapeBinding>,
    pub shape_entities: HashMap<ShapeId, Entity>,
    pub chains: EntityHashMap<ChainBinding>,
    pub chain_entities: HashMap<ChainId, Entity>,
    pub joints: HashMap<(Entity, JointType), JointId>,
    pub joint_entities: HashMap<JointId, (Entity, JointType)>,
    pub retired_shapes: HashMap<ShapeId, Entity>,
    pub dirty_bodies: BTreeSet<Entity>,
    pub dirty_colliders: BTreeSet<Entity>,
    pub dirty_joints: HashMap<JointType, BTreeSet<Entity>>,
    pub pose_input_tick: Tick,
    pub velocity_input_tick: Tick,
}

impl Links {
    fn forget_body(&mut self, entity: Entity) -> Option<BodyId> {
        let id = self.bodies.remove(&entity)?.id;
        self.body_entities.remove(&id);
        Some(id)
    }

    pub fn forget_shape(&mut self, entity: Entity) -> Option<ShapeId> {
        let id = self.shapes.remove(&entity)?.id;
        self.retire_shape(id, entity);
        Some(id)
    }

    pub fn forget_chain(&mut self, entity: Entity) -> Option<ChainId> {
        let chain = self.chains.remove(&entity)?;
        self.chain_entities.remove(&chain.id);
        for id in chain.segments {
            self.retire_shape(id, entity);
        }
        Some(chain.id)
    }

    fn retire_shape(&mut self, id: ShapeId, entity: Entity) {
        self.shape_entities.remove(&id);
        self.retired_shapes.insert(id, entity);
    }

    pub fn destroy_joint(&mut self, world: &mut World, entity: Entity, kind: JointType) {
        if let Some(id) = self.joints.remove(&(entity, kind)) {
            self.joint_entities.remove(&id);
            world.destroy_joint(id);
        }
    }
}
