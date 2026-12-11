use bevy_app::{App, FixedUpdate};
use bevy_boxdd::{
    boxdd::{self, Capsule, ChainStatus, Circle, Polygon, ShapeProxy},
    prelude::*,
};
use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_shape::Aabb2d;
use bevy_transform::components::Transform;

fn step(app: &mut App, count: usize) {
    for _ in 0..count {
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn physics(app: &App) -> &BoxddPhysicsWorld {
    app.world().resource::<BoxddPhysicsWorld>()
}

#[test]
fn spatial_queries_explosion_and_debug_draw_use_bevy_coordinates() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::ZERO));
    let wall = app
        .world_mut()
        .spawn((RigidBody::Static, Collider::rectangle(1.0, 4.0)))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::circle(0.5),
            Transform::from_xyz(3.0, 0.0, 0.0),
            LinearVelocity::default(),
        ))
        .id();
    step(&mut app, 1);
    let world = physics(&app).world();
    let shape = world.entity_shape(wall).unwrap();
    let body = world.entity_body(wall).unwrap();
    assert_eq!(world.body_entity(body), Some(wall));
    assert_eq!(world.shape_entity(shape), Some(wall));
    assert_eq!(
        world.body(body).unwrap().position(),
        world.to_world(Vec2::ZERO)
    );
    let filter = QueryFilter::default();
    let origin = Vec2::new(-3.0, 0.0);
    let motion = Vec2::new(8.0, 0.0);
    let hit = world.cast_ray_closest(origin, motion, filter).unwrap();
    assert_eq!(hit.entity, Some(wall));
    assert_eq!(hit.shape_id, shape);
    assert!((hit.point.x + 0.5).abs() < 0.001);
    assert_eq!(hit.normal, Vec2::NEG_X);
    let native_hit = world
        .raw()
        .cast_ray_closest(world.to_world(origin), [8.0, 0.0], filter)
        .unwrap();
    assert_eq!(world.to_local(native_hit.point), hit.point);
    assert_eq!(world.cast_ray_all(origin, motion, filter).len(), 2);
    assert_eq!(
        world.overlap_aabb(Aabb2d::new(Vec2::ZERO, Vec2::ONE), filter),
        [shape]
    );
    let proxy = ShapeProxy::from_circle(&Circle::unit(0.3));
    assert_eq!(
        world.overlap_shape(Vec2::new(0.6, 0.0), &proxy, filter),
        [shape]
    );
    assert!(
        world
            .cast_shape(origin, &proxy, motion, filter)
            .iter()
            .any(|hit| hit.shape_id == shape && hit.fraction < 0.3125)
    );
    let capsule = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.25);
    let fraction = world.cast_mover(origin, &capsule, motion, filter);
    assert!(fraction > 0.2 && fraction < 0.32, "{fraction}");
    let planes = world.collide_mover(Vec2::new(-0.7, 0.0), &capsule, filter);
    assert!(
        planes
            .iter()
            .any(|hit| hit.entity == Some(wall) && hit.normal.x < -0.9)
    );
    let commands = world.debug_draw_collect(DebugDrawOptions::default());
    assert!(commands.iter().any(|cmd| matches!(cmd,
        BoxddDebugDrawCommand::SolidPolygon { vertices, .. } if vertices.contains(&Vec2::new(0.5, 2.0))
    )));
    assert!(commands.iter().any(|cmd| matches!(cmd,
        BoxddDebugDrawCommand::SolidCircle { transform, .. } if transform.translation.x == 3.0
    )));
    drop(world);
    app.world_mut()
        .resource_mut::<BoxddPhysicsWorld>()
        .explode(BoxddExplosion {
            position: Vec2::new(2.0, 0.0),
            radius: 2.0,
            impulse_per_length: 5.0,
            ..Default::default()
        });
    step(&mut app, 1);
    assert!(app.world().get::<LinearVelocity>(actor).unwrap().0.x > 0.0);
}

#[test]
#[cfg(panic = "unwind")]
fn nested_resource_queries_fail_without_reentering_the_mutex() {
    use std::{
        panic::{AssertUnwindSafe, catch_unwind},
        sync::mpsc,
        thread,
        time::Duration,
    };

    let physics = BoxddPhysicsWorld::default();
    let (finished, result) = mpsc::channel();
    let worker = thread::spawn(move || {
        let nested = catch_unwind(AssertUnwindSafe(|| {
            let _world = physics.world();
            physics.cast_ray_closest(Vec2::ZERO, Vec2::X, QueryFilter::default());
        }));
        let panic = nested.expect_err("nested read must panic");
        assert_eq!(
            panic.downcast_ref::<&str>().copied(),
            Some(
                "BoxddPhysicsWorld read guard is already held on this thread; drop the guard or run queries through the guard"
            )
        );
        assert_eq!(physics.world().counters().body_count, 0);
        finished.send(()).unwrap();
    });
    result
        .recv_timeout(Duration::from_secs(2))
        .expect("nested read did not finish");
    worker.join().unwrap();
}

#[test]
fn other_threads_can_read_after_the_current_guard_is_released() {
    use std::{sync::mpsc, thread, time::Duration};

    let physics = BoxddPhysicsWorld::default();
    let world = physics.world();
    let gravity = world.gravity();
    thread::scope(|scope| {
        let (started, ready) = mpsc::channel();
        let (done, result) = mpsc::channel();
        let physics = &physics;
        scope.spawn(move || {
            started.send(()).unwrap();
            done.send(physics.world().gravity()).unwrap();
        });
        ready.recv().unwrap();
        let while_held = result.recv_timeout(Duration::from_millis(50));
        drop(world);
        assert_eq!(while_held, Err(mpsc::RecvTimeoutError::Timeout));
        assert_eq!(result.recv().unwrap(), gravity);
    });
}

#[test]
fn chains_support_segments_polygon_contours_and_in_place_material_updates() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let ground = app.world_mut().spawn(RigidBody::Static).id();
    let points = [
        Vec2::new(5.0, 0.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(-1.0, 0.0),
        Vec2::new(-5.0, 0.0),
    ];
    let terrain = app
        .world_mut()
        .spawn((ChainCollider::open(points), ChildOf(ground)))
        .id();
    let (status, closed) = ChainCollider::from_polygons(
        &[
            Polygon::offset_box(1.0, 1.0, [0.0, 0.0], boxdd::Rot::IDENTITY),
            Polygon::offset_box(1.0, 1.0, [2.0, 0.0], boxdd::Rot::IDENTITY),
        ],
        0.01,
    )
    .unwrap();
    assert_eq!(status, ChainStatus::Success);
    assert_eq!(closed.len(), 1);
    assert!(closed[0].is_loop);
    let contour = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_xyz(0.0, -8.0, 0.0),
            closed.into_iter().next().unwrap(),
        ))
        .id();
    let polygon =
        Polygon::from_points(&[boxdd::Vec2::ZERO, boxdd::Vec2::X, boxdd::Vec2::Y], 0.0).unwrap();
    assert!(ChainCollider::from_polygons(&[polygon], -1.0).is_err());
    let (status, triangles) = ChainCollider::from_polygons(&[polygon], 0.01).unwrap();
    assert_eq!(status, ChainStatus::Success);
    assert_eq!(triangles.len(), 1);
    assert_eq!(triangles[0].points.len(), 3);
    let triangle = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_xyz(0.0, -12.0, 0.0),
            ChainCollider::closed([Vec2::ZERO, Vec2::X, Vec2::Y]),
        ))
        .id();
    let single_edge = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_xyz(0.0, -16.0, 0.0),
            ChainCollider::open([Vec2::X, Vec2::NEG_X]),
        ))
        .id();
    step(&mut app, 1);
    let id = physics(&app).entity_chain(terrain).unwrap();
    assert_eq!(physics(&app).chain_entity(id), Some(terrain));
    let segments = physics(&app).world().chain(id).unwrap().segments();
    assert_eq!(segments.len(), 3);
    for &segment in &segments {
        assert_eq!(physics(&app).shape_entity(segment), Some(terrain));
    }
    let hit = physics(&app)
        .cast_ray_closest(Vec2::Y, Vec2::NEG_Y * 2.0, QueryFilter::default())
        .unwrap();
    assert_eq!(hit.entity, Some(terrain));
    assert_eq!(hit.normal, Vec2::Y);
    assert!(physics(&app).entity_chain(contour).is_some());
    {
        let world = physics(&app).world();
        for (entity, count) in [(triangle, 3), (single_edge, 1)] {
            let chain = world.entity_chain(entity).unwrap();
            assert_eq!(world.chain(chain).unwrap().segment_count(), count);
        }
    }

    let filter = Filter {
        category_bits: 2,
        ..Default::default()
    };
    {
        let mut chain = app.world_mut().get_mut::<ChainCollider>(terrain).unwrap();
        chain.materials = [0.15, 0.25, 0.35]
            .map(|friction| SurfaceMaterial::default().friction(friction))
            .to_vec();
        chain.filter = filter;
        chain.enable_sensor_events = true;
    }
    step(&mut app, 1);
    assert_eq!(physics(&app).entity_chain(terrain), Some(id));
    {
        let world = physics(&app).world();
        let chain = world.chain(id).unwrap();
        assert_eq!(chain.segments(), segments);
        assert_eq!(chain.surface_material(1).unwrap().friction, 0.25);
        let shape = world.shape(segments[1]).unwrap();
        assert_eq!(shape.filter(), filter);
        assert!(shape.are_sensor_events_enabled());
    }
    app.world_mut()
        .get_mut::<ChainCollider>(terrain)
        .unwrap()
        .points[1]
        .y -= 0.5;
    step(&mut app, 1);
    assert_ne!(physics(&app).entity_chain(terrain), Some(id));
    assert_eq!(physics(&app).chain_entity(id), None);
    assert!(!physics(&app).world().is_chain_valid(id));
    assert!(
        segments
            .iter()
            .all(|&segment| physics(&app).shape_entity(segment).is_none())
    );
    let replacement = physics(&app).entity_chain(terrain).unwrap();
    app.world_mut().despawn(ground);
    assert_eq!(physics(&app).chain_entity(replacement), None);
    assert!(!physics(&app).world().is_chain_valid(replacement));
}

#[test]
fn buoyancy_and_wind_zones_act_on_overlapping_dynamic_shapes() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    app.world_mut().spawn(BuoyancyVolume {
        half_extents: Vec2::splat(4.0),
        density: 1.0,
        ..Default::default()
    });
    app.world_mut().spawn((
        WindZone {
            half_extents: Vec2::splat(4.0),
            velocity: Vec2::new(5.0, 0.0),
            ..Default::default()
        },
        Transform::from_xyz(20.0, 0.0, 0.0),
    ));
    let mut floating = |x| {
        app.world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::square(1.0),
                Transform::from_xyz(x, 0.0, 0.0),
                LinearVelocity::default(),
            ))
            .id()
    };
    let wet = floating(0.0);
    let control = floating(10.0);
    let windy = floating(20.0);
    step(&mut app, 12);
    let velocity = |entity| app.world().get::<LinearVelocity>(entity).unwrap().0;
    assert!(velocity(wet).y > -0.3, "wet velocity {:?}", velocity(wet));
    assert!(velocity(control).y < -1.5);
    assert!(
        velocity(windy).x > 0.5,
        "windy velocity {:?}",
        velocity(windy)
    );
    assert_eq!(velocity(control).x, 0.0);
}

#[test]
fn invalid_effect_inputs_are_ignored_and_corrected_inputs_apply_forces() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(-Vec2::Y * 10.0));
    let water = BuoyancyVolume {
        half_extents: Vec2::splat(4.0),
        density: 4.0,
        ..Default::default()
    };
    let wind = WindZone {
        half_extents: Vec2::splat(4.0),
        velocity: Vec2::X * 5.0,
        ..Default::default()
    };
    let water_entity = app
        .world_mut()
        .spawn(BuoyancyVolume {
            density: -1.0,
            ..water
        })
        .id();
    let wind_entity = app.world_mut().spawn(WindZone { drag: -1.0, ..wind }).id();
    let mut spawn_body = |x| {
        app.world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(0.5),
                LinearVelocity::default(),
                Transform::from_xyz(x, 0.0, 0.0),
            ))
            .id()
    };
    let actor = spawn_body(0.0);
    let control = spawn_body(12.0);
    step(&mut app, 1);
    let shape = physics(&app).entity_shape(actor).unwrap();
    let surface = WaterSurface {
        position: Vec2::Y,
        density: 4.0,
        ..Default::default()
    };
    {
        let mut physics = app.world_mut().resource_mut::<BoxddPhysicsWorld>();
        for invalid in [
            WaterSurface {
                normal: Vec2::ZERO,
                ..surface
            },
            WaterSurface {
                normal: Vec2::new(f32::NAN, 0.0),
                ..surface
            },
            WaterSurface {
                position: Vec2::splat(f32::INFINITY),
                ..surface
            },
            WaterSurface {
                density: -1.0,
                ..surface
            },
            WaterSurface {
                linear_drag: -1.0,
                ..surface
            },
            WaterSurface {
                angular_drag: f32::NAN,
                ..surface
            },
            WaterSurface {
                velocity: Vec2::splat(f32::NAN),
                ..surface
            },
        ] {
            physics.apply_buoyancy(shape, &invalid);
        }
        physics.apply_wind(shape, wind.velocity, -1.0, 0.0, true);
        physics.apply_wind(shape, wind.velocity, 1.0, f32::INFINITY, true);
        physics.apply_wind(shape, Vec2::splat(f32::NAN), 1.0, 0.0, true);
    }
    step(&mut app, 1);
    let velocity = |app: &App, entity| app.world().get::<LinearVelocity>(entity).unwrap().0;
    assert_eq!(velocity(&app, actor), velocity(&app, control));
    app.world_mut().entity_mut(water_entity).insert(water);
    app.world_mut().entity_mut(wind_entity).insert(wind);
    step(&mut app, 1);
    assert!(velocity(&app, actor).y > velocity(&app, control).y);
    assert!(velocity(&app, actor).x > 0.0);
}

#[test]
fn chain_conveyor_material_edit_wakes_resting_body() {
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default());
    let ground = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            ChainCollider::open([Vec2::new(10.0, 0.0), Vec2::new(-10.0, 0.0)]),
        ))
        .id();
    let actor = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Transform::from_xyz(0.0, 1.0, 0.0),
            Collider::square(1.0),
            LinearVelocity::default(),
        ))
        .id();
    for _ in 0..180 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let id = app
        .world()
        .resource::<BoxddPhysicsWorld>()
        .entity_body(actor)
        .unwrap();
    assert!(
        !app.world()
            .resource::<BoxddPhysicsWorld>()
            .world()
            .body(id)
            .unwrap()
            .is_awake()
    );
    app.world_mut()
        .get_mut::<ChainCollider>(ground)
        .unwrap()
        .materials[0]
        .tangent_speed = 2.0;
    for _ in 0..10 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    assert!(app.world().get::<LinearVelocity>(actor).unwrap().0.x.abs() > 0.1);
}
