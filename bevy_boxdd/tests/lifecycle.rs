use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{boxdd, prelude::*};
use bevy_ecs::{entity_disabling::Disabled, prelude::*};
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn scene() -> App {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    app
}

fn step(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn physics(app: &App) -> BoxddWorldRead<'_> {
    app.world().resource::<BoxddPhysicsWorld>().world()
}

#[test]
fn replacing_the_physics_resource_rebuilds_unchanged_entities() {
    let mut app = scene();
    let root = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::circle(0.5)))
        .id();
    let actor = app
        .world_mut()
        .spawn((RigidBody::Dynamic, Transform::from_xyz(0.0, 4.0, 0.0)))
        .id();
    let child = app
        .world_mut()
        .spawn((ChildOf(actor), Collider::square(1.0)))
        .id();
    let chain = app
        .world_mut()
        .spawn((ChildOf(root), ChainCollider::open([Vec2::X, Vec2::NEG_X])))
        .id();
    let joint = app.world_mut().spawn(DistanceJoint::new(root, actor)).id();
    step(&mut app);
    step(&mut app);
    let (old_root, old_actor, old_shape, old_child, old_chain, old_joint) = {
        let world = physics(&app);
        (
            world.entity_body(root).unwrap(),
            world.entity_body(actor).unwrap(),
            world.entity_shape(root).unwrap(),
            world.entity_shape(child).unwrap(),
            world.entity_chain(chain).unwrap(),
            world.entity_joint(joint, JointType::Distance).unwrap(),
        )
    };

    app.insert_resource(BoxddPhysicsWorld::new(
        boxdd::WorldDef::default().gravity([0.0, 0.0]),
    ));
    step(&mut app);
    let world = physics(&app);
    let root_id = world.entity_body(root).unwrap();
    let actor_id = world.entity_body(actor).unwrap();
    assert_ne!(root_id, old_root);
    assert_ne!(actor_id, old_actor);
    let shape = world.entity_shape(root).unwrap();
    let child_shape = world.entity_shape(child).unwrap();
    assert_ne!(shape, old_shape);
    assert_ne!(child_shape, old_child);
    assert_eq!(world.shape(shape).unwrap().body_id(), root_id);
    assert_eq!(world.shape(child_shape).unwrap().body_id(), actor_id);
    let chain_id = world.entity_chain(chain).unwrap();
    assert_ne!(chain_id, old_chain);
    let segment = world.chain(chain_id).unwrap().segments()[0];
    assert_eq!(world.shape_entity(segment), Some(chain));
    assert_eq!(world.shape(segment).unwrap().body_id(), root_id);
    let id = world.entity_joint(joint, JointType::Distance).unwrap();
    assert_ne!(id, old_joint);
    let binding = world.joint(id).unwrap();
    assert_eq!((binding.body_a(), binding.body_b()), (root_id, actor_id));
}

#[test]
fn disabling_entities_destroys_bindings_and_reenabling_rebuilds_them() {
    let mut app = scene();
    let ground = app.world_mut().spawn(RigidBody::Static).id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(ground),
            Collider::circle(0.5),
            ChainCollider::open([Vec2::X, Vec2::NEG_X]),
        ))
        .id();
    let actor = app
        .world_mut()
        .spawn((RigidBody::Dynamic, Collider::circle(0.5)))
        .id();
    let joint = app.world_mut().spawn(FilterJoint::new(ground, actor)).id();
    step(&mut app);
    let (ground_id, shape, chain, joint_id) = {
        let world = physics(&app);
        (
            world.entity_body(ground).unwrap(),
            world.entity_shape(child).unwrap(),
            world.entity_chain(child).unwrap(),
            world.entity_joint(joint, JointType::Filter).unwrap(),
        )
    };
    app.world_mut().entity_mut(child).insert(Disabled);
    app.world_mut().entity_mut(joint).insert(Disabled);
    {
        let world = physics(&app);
        assert!(world.is_body_valid(ground_id));
        assert!(!world.is_shape_valid(shape));
        assert!(!world.is_chain_valid(chain));
        assert!(!world.is_joint_valid(joint_id));
    }
    app.world_mut()
        .entity_mut(child)
        .insert(Collider::circle(0.75));
    app.world_mut()
        .get_mut::<FilterJoint>(joint)
        .unwrap()
        .config
        .collide_connected = true;
    step(&mut app);
    {
        let world = physics(&app);
        assert_eq!(world.entity_shape(child), None);
        assert_eq!(world.entity_chain(child), None);
        assert_eq!(world.entity_joint(joint, JointType::Filter), None);
    }
    app.world_mut().entity_mut(child).remove::<Disabled>();
    app.world_mut().entity_mut(joint).remove::<Disabled>();
    step(&mut app);
    let (shape, chain, joint_id) = {
        let world = physics(&app);
        let rebuilt_shape = world.entity_shape(child).unwrap();
        let rebuilt_chain = world.entity_chain(child).unwrap();
        let rebuilt_joint = world.entity_joint(joint, JointType::Filter).unwrap();
        assert_ne!(
            (rebuilt_shape, rebuilt_chain, rebuilt_joint),
            (shape, chain, joint_id)
        );
        assert_eq!(
            world.shape(rebuilt_shape).unwrap().circle().unwrap().radius,
            0.75
        );
        assert!(world.joint(rebuilt_joint).unwrap().collide_connected());
        (rebuilt_shape, rebuilt_chain, rebuilt_joint)
    };
    app.world_mut().entity_mut(ground).insert(Disabled);
    step(&mut app);
    {
        let world = physics(&app);
        assert!(world.entity_body(actor).is_some());
        assert_eq!(world.entity_body(ground), None);
        assert!(!world.is_body_valid(ground_id));
        assert!(!world.is_shape_valid(shape));
        assert!(!world.is_chain_valid(chain));
        assert!(!world.is_joint_valid(joint_id));
    }
    app.world_mut().entity_mut(ground).remove::<Disabled>();
    step(&mut app);
    let world = physics(&app);
    let new_ground = world.entity_body(ground).unwrap();
    assert_ne!(new_ground, ground_id);
    let shape = world.entity_shape(child).unwrap();
    assert_eq!(world.shape(shape).unwrap().body_id(), new_ground);
    assert!(world.entity_chain(child).is_some());
    let joint = world.entity_joint(joint, JointType::Filter).unwrap();
    assert_eq!(world.joint(joint).unwrap().body_a(), new_ground);
}

#[test]
fn removing_and_restoring_transforms_resynchronizes_bodies_and_local_shapes() {
    let mut app = scene();
    let root = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::square(1.0)))
        .id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(root),
            Collider::circle(0.5),
            Transform::from_xyz(3.0, 0.0, 0.0),
        ))
        .id();
    step(&mut app);
    let body = physics(&app).entity_body(root).unwrap();
    let center = |app: &App| {
        let world = physics(app);
        world
            .shape(world.entity_shape(child).unwrap())
            .unwrap()
            .circle()
            .unwrap()
            .center
    };
    assert_eq!(center(&app), boxdd::Vec2::new(3.0, 0.0));
    app.world_mut().entity_mut(child).remove::<Transform>();
    step(&mut app);
    assert_eq!(center(&app), boxdd::Vec2::ZERO);
    app.world_mut()
        .entity_mut(child)
        .insert(Transform::from_xyz(4.0, 0.0, 0.0));
    step(&mut app);
    assert_eq!(center(&app), boxdd::Vec2::new(4.0, 0.0));

    app.world_mut().entity_mut(root).remove::<Transform>();
    step(&mut app);
    {
        let world = physics(&app);
        assert_eq!(world.entity_body(root), None);
        assert_eq!(world.entity_shape(root), None);
        assert_eq!(world.entity_shape(child), None);
        assert!(!world.is_body_valid(body));
    }
    app.world_mut()
        .entity_mut(root)
        .insert(Transform::from_xyz(6.0, 0.0, 0.0));
    step(&mut app);
    let world = physics(&app);
    let rebuilt = world.body(world.entity_body(root).unwrap()).unwrap();
    assert_ne!(rebuilt.id(), body);
    assert_eq!(rebuilt.position(), boxdd::Position::new(6.0, 0.0));
    assert_eq!(rebuilt.shape_count(), 2);
}

#[test]
fn reparenting_invalid_geometry_retires_old_shape_and_chain() {
    let mut app = scene();
    let a = app.world_mut().spawn(RigidBody::Static).id();
    let b = app.world_mut().spawn(RigidBody::Static).id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(a),
            Collider::circle(0.5),
            ChainCollider::open([Vec2::X, Vec2::NEG_X]),
        ))
        .id();
    step(&mut app);
    let (shape, chain, segment) = {
        let world = physics(&app);
        let chain = world.entity_chain(child).unwrap();
        (
            world.entity_shape(child).unwrap(),
            chain,
            world.chain(chain).unwrap().segments()[0],
        )
    };
    app.world_mut()
        .entity_mut(child)
        .insert((Collider::circle(-1.0), ChainCollider::open([Vec2::ZERO])));
    step(&mut app);
    {
        let world = physics(&app);
        assert_eq!(world.entity_shape(child), Some(shape));
        assert_eq!(world.entity_chain(child), Some(chain));
    }
    app.world_mut().entity_mut(child).insert(ChildOf(b));
    step(&mut app);
    let world = physics(&app);
    assert_eq!(world.entity_shape(child), None);
    assert_eq!(world.entity_chain(child), None);
    assert_eq!(world.shape_entity(segment), None);
    assert!(!world.is_shape_valid(shape));
    assert!(!world.is_shape_valid(segment));
    assert!(!world.is_chain_valid(chain));
}

#[test]
fn prepare_reconciles_changes_made_during_resource_scope() {
    for action in 0..3 {
        let mut app = scene();
        let root = app
            .world_mut()
            .spawn((RigidBody::Static, Collider::circle(0.5)))
            .id();
        let actor = app.world_mut().spawn(RigidBody::Dynamic).id();
        let joint = app.world_mut().spawn(FilterJoint::new(root, actor)).id();
        step(&mut app);
        let body_id = physics(&app).entity_body(root).unwrap();
        let shape_id = physics(&app).entity_shape(root).unwrap();
        let joint_id = physics(&app)
            .entity_joint(joint, JointType::Filter)
            .unwrap();
        app.world_mut()
            .resource_scope(|world, _: Mut<BoxddPhysicsWorld>| match action {
                0 => {
                    world.despawn(root);
                }
                1 => {
                    world.entity_mut(root).remove::<RigidBody>();
                }
                _ => {
                    world.entity_mut(root).insert(Disabled);
                }
            });
        step(&mut app);
        let world = physics(&app);
        assert!(!world.is_body_valid(body_id));
        assert!(!world.is_shape_valid(shape_id));
        assert!(!world.is_joint_valid(joint_id));
    }
}

#[test]
fn custom_disabling_components_reconcile_and_reenable_bindings() {
    #[derive(Component)]
    struct Paused;
    let mut app = scene();
    let component = app.world_mut().register_component::<Paused>();
    app.world_mut()
        .resource_mut::<bevy_ecs::entity_disabling::DefaultQueryFilters>()
        .register_disabling_component(component);
    let root = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::circle(0.5)))
        .id();
    let actor = app.world_mut().spawn(RigidBody::Dynamic).id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(root),
            Collider::circle(0.5),
            ChainCollider::open([Vec2::X, Vec2::NEG_X]),
        ))
        .id();
    let joint = app.world_mut().spawn(FilterJoint::new(root, actor)).id();
    step(&mut app);
    for entity in [root, child, joint] {
        app.world_mut().entity_mut(entity).insert(Paused);
    }
    step(&mut app);
    {
        let world = physics(&app);
        assert!(world.entity_body(root).is_none());
        assert!(world.entity_shape(child).is_none());
        assert!(world.entity_chain(child).is_none());
        assert!(world.entity_joint(joint, JointType::Filter).is_none());
    }
    for entity in [root, child, joint] {
        app.world_mut().entity_mut(entity).remove::<Paused>();
    }
    step(&mut app);
    let world = physics(&app);
    assert!(world.entity_body(root).is_some());
    assert!(world.entity_shape(child).is_some());
    assert!(world.entity_chain(child).is_some());
    assert!(world.entity_joint(joint, JointType::Filter).is_some());
}

#[test]
fn prepare_reconciles_independent_collider_and_joint_removals_in_resource_scope() {
    let mut app = scene();
    let a = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::circle(0.5),
            ChainCollider::open([Vec2::X, Vec2::NEG_X]),
        ))
        .id();
    let b = app.world_mut().spawn(RigidBody::Dynamic).id();
    let joint = app.world_mut().spawn(FilterJoint::new(a, b)).id();
    step(&mut app);
    let (shape, chain, constraint) = {
        let world = physics(&app);
        (
            world.entity_shape(a).unwrap(),
            world.entity_chain(a).unwrap(),
            world.entity_joint(joint, JointType::Filter).unwrap(),
        )
    };
    app.world_mut()
        .resource_scope(|world, _: Mut<BoxddPhysicsWorld>| {
            world.entity_mut(a).remove::<(Collider, ChainCollider)>();
            world.despawn(joint);
        });
    step(&mut app);
    let world = physics(&app);
    assert!(world.entity_body(a).is_some());
    assert!(!world.is_shape_valid(shape));
    assert!(!world.is_chain_valid(chain));
    assert!(!world.is_joint_valid(constraint));
}
