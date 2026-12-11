use bevy_ecs::{lifecycle::HookContext, prelude::*, world::DeferredWorld};
use bevy_transform::components::Transform;
use boxdd::{
    BodyId, Capsule, ChainDef, ChainId, Circle, Error, Polygon, Segment, ShapeId, SurfaceMaterial,
    Transform as LocalPose, World,
};

use crate::{
    BoxddPhysicsWorld, ChainCollider, Collider, PhysicsMaterial, RigidBody,
    math::{native, nonnegative, rotation},
    resources::Links,
};

pub(crate) struct ShapeBinding {
    pub id: ShapeId,
    body: BodyId,
    pose: LocalPose,
    geometry: Collider,
    material: PhysicsMaterial,
}

pub(crate) struct ChainBinding {
    pub id: ChainId,
    pub segments: Vec<ShapeId>,
    body: BodyId,
    pose: LocalPose,
    collider: ChainCollider,
}

pub(crate) fn remove_shape(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        let (world, links) = physics.parts_mut();
        destroy_shape(world, links, context.entity);
    }
}

pub(crate) fn remove_chain(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        let (world, links) = physics.parts_mut();
        destroy_chain(world, links, context.entity);
    }
}

pub(crate) fn material_removed(mut world: DeferredWorld, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<BoxddPhysicsWorld>() {
        physics.links.dirty_colliders.insert(context.entity);
    }
}

pub(crate) fn destroy_shape(world: &mut World, links: &mut Links, entity: Entity) {
    if let Some(id) = links.forget_shape(entity) {
        let _ = world.destroy_shape(id, true);
    }
}

pub(crate) fn destroy_chain(world: &mut World, links: &mut Links, entity: Entity) {
    if let Some(id) = links.forget_chain(entity) {
        world.destroy_chain(id);
    }
}

type HasCollider = Or<(With<Collider>, With<ChainCollider>)>;
type ChangedColliders = (
    HasCollider,
    Or<(
        Changed<Collider>,
        Changed<ChainCollider>,
        Changed<PhysicsMaterial>,
        Changed<ChildOf>,
        Changed<RigidBody>,
        (With<ChildOf>, Without<RigidBody>, Changed<Transform>),
    )>,
);
type ColliderInputs<'a> = (
    Option<&'a Collider>,
    Option<&'a ChainCollider>,
    Option<&'a PhysicsMaterial>,
    Option<&'a Transform>,
    Option<&'a ChildOf>,
    Option<&'a RigidBody>,
);

pub(crate) fn prepare_colliders(
    mut physics: ResMut<BoxddPhysicsWorld>,
    changed: Query<Entity, ChangedColliders>,
    colliders: Query<(Entity, ColliderInputs), HasCollider>,
    shapes: Query<(), With<Collider>>,
    chains: Query<(), With<ChainCollider>>,
) {
    let (world, links) = physics.parts_mut();
    let inactive: Vec<_> = links
        .shapes
        .keys()
        .copied()
        .filter(|&entity| !shapes.contains(entity))
        .collect();
    for entity in inactive {
        destroy_shape(world, links, entity);
    }
    let inactive: Vec<_> = links
        .chains
        .keys()
        .copied()
        .filter(|&entity| !chains.contains(entity))
        .collect();
    for entity in inactive {
        destroy_chain(world, links, entity);
    }
    let mut dirty = std::mem::take(&mut links.dirty_colliders);
    dirty.extend(changed.iter());
    dirty.extend(colliders.iter().filter_map(|(entity, (shape, chain, ..))| {
        ((shape.is_some() && !links.shapes.contains_key(&entity))
            || (chain.is_some() && !links.chains.contains_key(&entity)))
        .then_some(entity)
    }));
    for entity in dirty {
        let Ok((_, (collider, chain, material, transform, parent, rigid_body))) =
            colliders.get(entity)
        else {
            continue;
        };
        let on_body = rigid_body.is_some();
        let owner = if on_body {
            Some(entity)
        } else {
            parent.map(ChildOf::parent)
        };
        let Some(body) = owner.and_then(|owner| links.bodies.get(&owner).map(|body| body.id))
        else {
            destroy_shape(world, links, entity);
            destroy_chain(world, links, entity);
            continue;
        };
        let local = match transform {
            Some(value) if !on_body => {
                let xy = value.translation.truncate();
                let Some(rotation) = rotation(value.rotation).filter(|_| xy.is_finite()) else {
                    log::warn!("Collider on {entity}: invalid local transform");
                    if links
                        .shapes
                        .get(&entity)
                        .is_some_and(|entry| entry.body != body)
                    {
                        destroy_shape(world, links, entity);
                    }
                    if links
                        .chains
                        .get(&entity)
                        .is_some_and(|entry| entry.body != body)
                    {
                        destroy_chain(world, links, entity);
                    }
                    continue;
                };
                LocalPose::new(native(xy), rotation)
            }
            _ => LocalPose::IDENTITY,
        };
        if let Some(geometry) = collider
            && let Err(error) = sync_shape(
                world,
                links,
                entity,
                body,
                local,
                geometry,
                material.copied().unwrap_or_default(),
            )
        {
            log::warn!("Collider on {entity}: {error}");
        }
        if let Some(chain) = chain
            && let Err(error) = sync_chain(world, links, entity, body, local, chain)
        {
            log::warn!("ChainCollider on {entity}: {error}");
        }
    }
}

fn sync_shape(
    world: &mut World,
    links: &mut Links,
    entity: Entity,
    body: BodyId,
    pose: LocalPose,
    geometry: &Collider,
    material: PhysicsMaterial,
) -> boxdd::Result<()> {
    if links
        .shapes
        .get(&entity)
        .is_some_and(|entry| entry.body != body)
    {
        destroy_shape(world, links, entity);
    }
    if let Some(entry) = links.shapes.get_mut(&entity)
        && entry.pose == pose
        && entry.geometry == *geometry
        && entry.material.is_sensor == material.is_sensor
        && entry.material.enable_custom_filtering == material.enable_custom_filtering
    {
        let old = entry.material;
        if old == material {
            return Ok(());
        }
        if !valid_material(material.surface) || !nonnegative(material.density) {
            return Err(Error::invalid_argument(
                "PhysicsMaterial",
                "invalid density or surface material",
            ));
        }
        let mut shape = world.try_shape_mut(entry.id)?;
        if old.density != material.density {
            shape.set_density(material.density, true);
        }
        if old.surface != material.surface {
            shape.set_surface_material(material.surface);
        }
        if old.filter != material.filter {
            shape.set_filter(material.filter);
        }
        if old.enable_sensor_events != material.enable_sensor_events {
            shape.enable_sensor_events(material.enable_sensor_events);
        }
        if old.enable_contact_events != material.enable_contact_events {
            shape.enable_contact_events(material.enable_contact_events);
        }
        if old.enable_hit_events != material.enable_hit_events {
            shape.enable_hit_events(material.enable_hit_events);
        }
        if old.enable_pre_solve_events != material.enable_pre_solve_events {
            shape.enable_pre_solve_events(material.enable_pre_solve_events);
        }
        entry.material = material;
        return Ok(());
    }
    let def = boxdd::ShapeDef::from(material);
    let point = |v| pose.transform_point(native(v));
    // Create first so rejected geometry on the same body leaves its last valid shape in place.
    let id = match geometry {
        &Collider::Circle { center, radius } => {
            world.create_circle_shape(body, def, Circle::new(point(center), radius))?
        }
        &Collider::Capsule {
            point_a,
            point_b,
            radius,
        } => world.create_capsule_shape(
            body,
            def,
            Capsule::new(point(point_a), point(point_b), radius),
        )?,
        &Collider::Segment { point_a, point_b } => {
            world.create_segment_shape(body, def, Segment::new(point(point_a), point(point_b)))?
        }
        &Collider::Rectangle {
            half_extents,
            radius,
        } => {
            let polygon = Polygon::try_rounded_box(half_extents.x, half_extents.y, radius)?
                .try_transformed(pose)?;
            world.create_polygon_shape(body, def, polygon)?
        }
        Collider::ConvexPolygon { points, radius } => {
            let vertices: Vec<_> = points.iter().copied().map(point).collect();
            world.create_polygon_shape(body, def, Polygon::from_points(&vertices, *radius)?)?
        }
    };
    destroy_shape(world, links, entity);
    links.shapes.insert(
        entity,
        ShapeBinding {
            id,
            body,
            pose,
            geometry: geometry.clone(),
            material,
        },
    );
    links.shape_entities.insert(id, entity);
    Ok(())
}

fn sync_chain(
    world: &mut World,
    links: &mut Links,
    entity: Entity,
    body: BodyId,
    pose: LocalPose,
    collider: &ChainCollider,
) -> boxdd::Result<()> {
    if links
        .chains
        .get(&entity)
        .is_some_and(|entry| entry.body != body)
    {
        destroy_chain(world, links, entity);
    }
    if let Some(entry) = links.chains.get_mut(&entity)
        && entry.pose == pose
        && entry.collider.points == collider.points
        && entry.collider.is_loop == collider.is_loop
    {
        let old = &entry.collider;
        let count = entry.segments.len();
        if old.materials != collider.materials {
            if !matches!(collider.materials.len(), 1) && collider.materials.len() != count
                || !collider.materials.iter().copied().all(valid_material)
            {
                return Err(Error::invalid_argument(
                    "ChainCollider",
                    "expected one valid material or one per segment",
                ));
            }
            let mut chain = world.try_chain_mut(entry.id)?;
            if let [uniform] = collider.materials.as_slice() {
                chain.set_all_surface_materials(*uniform)?;
            } else {
                for (index, &material) in collider.materials.iter().enumerate() {
                    chain.set_surface_material(index, material)?;
                }
            }
        }
        if old.filter != collider.filter
            || old.enable_sensor_events != collider.enable_sensor_events
        {
            for &segment in &entry.segments {
                let mut shape = world.try_shape_mut(segment)?;
                if old.filter != collider.filter {
                    shape.set_filter(collider.filter);
                }
                if old.enable_sensor_events != collider.enable_sensor_events {
                    shape.enable_sensor_events(collider.enable_sensor_events);
                }
            }
        }
        entry.collider.clone_from(collider);
        return Ok(());
    }
    let def = ChainDef {
        points: collider
            .points
            .iter()
            .map(|&p| pose.transform_point(native(p)))
            .collect(),
        materials: collider.materials.clone(),
        filter: collider.filter,
        is_loop: collider.is_loop,
        enable_sensor_events: collider.enable_sensor_events,
        ghost1: None,
        ghost2: None,
    };
    let id = world.create_chain(body, def)?;
    let segments = world.try_chain(id)?.segments();
    destroy_chain(world, links, entity);
    links
        .shape_entities
        .extend(segments.iter().map(|&id| (id, entity)));
    links.chain_entities.insert(id, entity);
    links.chains.insert(
        entity,
        ChainBinding {
            id,
            segments,
            body,
            pose,
            collider: collider.clone(),
        },
    );
    Ok(())
}

fn valid_material(material: SurfaceMaterial) -> bool {
    nonnegative(material.friction)
        && nonnegative(material.restitution)
        && nonnegative(material.rolling_resistance)
        && material.tangent_speed.is_finite()
}
