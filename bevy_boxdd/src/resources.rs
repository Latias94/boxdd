//! The physics resource and ECS-to-Box2D identity mappings.

use std::{
    cell::RefCell,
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

thread_local! {
    // The shared resource borrow keeps this address stable for the lifetime of its guard.
    static HELD_WORLDS: RefCell<Vec<*const Mutex<World>>> = const { RefCell::new(Vec::new()) };
}

/// A shared Bevy resource owning a single Box2D simulation.
///
/// Box2D's Rust world is `Send + !Sync`. Shared callers serialize native access through a
/// read guard, while Bevy's exclusive resource borrow grants direct mutable access.
#[derive(Resource)]
pub struct BoxddPhysicsWorld {
    native: Mutex<World>,
    pub(crate) links: Links,
    pub(crate) origin: Position,
    pub(crate) needs_full_sync: bool,
    native_edited: bool,
}

impl BoxddPhysicsWorld {
    pub fn new(def: WorldDef) -> Self {
        Self {
            native: Mutex::new(World::new(def)),
            links: Links::default(),
            origin: Position::ZERO,
            needs_full_sync: true,
            native_edited: false,
        }
    }

    /// Borrows the world for native inspection and Bevy-space queries. A reader on another
    /// thread waits for the current guard to be released.
    ///
    /// # Panics
    ///
    /// Panics if this thread already holds a read guard for this resource. Run queries through
    /// that guard or drop it before borrowing the world again.
    pub fn world(&self) -> BoxddWorldRead<'_> {
        let key = std::ptr::from_ref(&self.native);
        HELD_WORLDS.with(|held| {
            assert!(
                !held.borrow().contains(&key),
                "BoxddPhysicsWorld read guard is already held on this thread; drop the guard or run queries through the guard"
            );
        });
        let native = self.native.lock().unwrap_or_else(PoisonError::into_inner);
        HELD_WORLDS.with(|held| held.borrow_mut().push(key));
        BoxddWorldRead {
            native,
            physics: self,
        }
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

/// Scoped shared access to the world, its entity mappings, and Bevy-space queries.
/// Use [`Self::raw`] to call a native query with the same name as a Bevy-space query.
pub struct BoxddWorldRead<'a> {
    native: MutexGuard<'a, World>,
    pub(crate) physics: &'a BoxddPhysicsWorld,
}

impl BoxddWorldRead<'_> {
    /// The native world borrowed under this guard.
    pub fn raw(&self) -> &World {
        &self.native
    }

    pub fn entity_body(&self, entity: Entity) -> Option<BodyId> {
        self.physics.entity_body(entity)
    }

    pub fn body_entity(&self, id: BodyId) -> Option<Entity> {
        self.physics.body_entity(id)
    }

    pub fn shape_entity(&self, id: ShapeId) -> Option<Entity> {
        self.physics.shape_entity(id)
    }

    pub fn entity_shape(&self, entity: Entity) -> Option<ShapeId> {
        self.physics.entity_shape(entity)
    }

    pub fn joint_entity(&self, id: JointId) -> Option<Entity> {
        self.physics.joint_entity(id)
    }

    pub fn entity_joint(&self, entity: Entity, kind: JointType) -> Option<JointId> {
        self.physics.entity_joint(entity, kind)
    }

    pub fn chain_entity(&self, id: ChainId) -> Option<Entity> {
        self.physics.chain_entity(id)
    }

    pub fn entity_chain(&self, entity: Entity) -> Option<ChainId> {
        self.physics.entity_chain(entity)
    }

    /// Converts a Bevy-local point to absolute native coordinates.
    pub fn to_world(&self, point: Vec2) -> Position {
        self.physics.to_world(point)
    }

    /// Projects an absolute native point into the current Bevy frame.
    pub fn to_local(&self, point: Position) -> Vec2 {
        self.physics.to_local(point)
    }
}

impl Deref for BoxddWorldRead<'_> {
    type Target = World;

    fn deref(&self) -> &World {
        self.raw()
    }
}

impl Drop for BoxddWorldRead<'_> {
    fn drop(&mut self) {
        let key = std::ptr::from_ref(&self.physics.native);
        let _ = HELD_WORLDS.try_with(|held| {
            let mut held = held.borrow_mut();
            if let Some(index) = held.iter().position(|&world| world == key) {
                held.swap_remove(index);
            }
        });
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
    waiting_joints: EntityHashMap<Vec<(Entity, JointType)>>,
    waiting_endpoints: HashMap<(Entity, JointType), [Option<Entity>; 2]>,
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
        self.clear_joint_wait((entity, kind));
        if let Some(id) = self.joints.remove(&(entity, kind)) {
            self.joint_entities.remove(&id);
            world.destroy_joint(id);
        }
    }

    pub fn wait_for_joint_endpoints(
        &mut self,
        key: (Entity, JointType),
        missing: [Option<Entity>; 2],
    ) {
        for endpoint in missing.into_iter().flatten() {
            self.waiting_joints.entry(endpoint).or_default().push(key);
        }
        self.waiting_endpoints.insert(key, missing);
    }

    pub fn clear_joint_wait(&mut self, key: (Entity, JointType)) {
        if let Some(missing) = self.waiting_endpoints.remove(&key) {
            for endpoint in missing.into_iter().flatten() {
                if let Some(waiters) = self.waiting_joints.get_mut(&endpoint) {
                    waiters.retain(|&waiter| waiter != key);
                    if waiters.is_empty() {
                        self.waiting_joints.remove(&endpoint);
                    }
                }
            }
        }
    }

    pub fn retry_waiting_joints(&mut self, endpoint: Entity) {
        if let Some(waiters) = self.waiting_joints.remove(&endpoint) {
            for (entity, kind) in waiters {
                self.clear_joint_wait((entity, kind));
                self.dirty_joints.entry(kind).or_default().insert(entity);
            }
        }
    }
}
