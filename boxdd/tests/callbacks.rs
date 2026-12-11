use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use boxdd::body::BodyDef;
use boxdd::shapes::ShapeDef;
use boxdd::{
    BodyId, Circle, Error, Polygon, Position, Rot, ShapeId, SurfaceMaterial, Vec2, World, WorldDef,
};

const DT: f32 = 1.0 / 60.0;

fn contact_scene(def: WorldDef, shape_def: ShapeDef) -> (World, ShapeId, ShapeId) {
    let mut world = World::new(def.gravity(Vec2::ZERO));
    let ground = world.create_body(BodyDef::static_body());
    let floor = world
        .create_polygon_shape(ground, ShapeDef::default(), Polygon::box_(4.0, 0.25))
        .unwrap();
    let body = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 0.65)));
    let ball = world
        .create_circle_shape(body, shape_def, Circle::unit(0.5))
        .unwrap();
    (world, floor, ball)
}

#[test]
fn custom_filter_receives_branded_ids_and_can_reject_a_pair() {
    let (mut world, floor, ball) = contact_scene(
        WorldDef::default().worker_count(4),
        ShapeDef::default().enable_custom_filtering(true),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    world.set_custom_filter_callback(move |shape_a, shape_b| {
        assert!([(floor, ball), (ball, floor)].contains(&(shape_a, shape_b)));
        observed.fetch_add(1, Ordering::Relaxed);
        false
    });
    world.step(DT, 4);
    assert!(calls.load(Ordering::Relaxed) > 0);
    assert!(world.shape(ball).unwrap().contact_data().is_empty());

    world.clear_custom_filter_callback();
    let body = world.shape(ball).unwrap().body_id();
    world
        .body_mut(body)
        .unwrap()
        .set_transform(Position::new(8.0, 0.65), Rot::IDENTITY);
    world.step(DT, 4);
    world
        .body_mut(body)
        .unwrap()
        .set_transform(Position::new(0.0, 0.65), Rot::IDENTITY);
    world.step(DT, 4);
    assert_eq!(world.shape(ball).unwrap().contact_data().len(), 1);
}

#[test]
fn panic_in_custom_filter_resumes_after_builtin_step() {
    let (mut world, _, ball) = contact_scene(
        WorldDef::default().worker_count(4),
        ShapeDef::default().enable_custom_filtering(true),
    );
    world.set_custom_filter_callback(|_, _| panic!("custom filter failed"));
    let panic = catch_unwind(AssertUnwindSafe(|| world.step(DT, 4))).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"custom filter failed"));
    assert_eq!(world.shape(ball).unwrap().contact_data().len(), 1);
    world.clear_custom_filter_callback();
    world.step(DT, 4);
}

#[test]
fn pre_solve_edits_the_manifold_seen_by_the_solver() {
    let (mut world, floor, ball) = contact_scene(
        WorldDef::default(),
        ShapeDef::default()
            .enable_pre_solve_events(true)
            .enable_contact_events(true),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    world.set_pre_solve_callback(move |shape_a, shape_b, manifold| {
        assert!([(floor, ball), (ball, floor)].contains(&(shape_a, shape_b)));
        assert_eq!(manifold.points().len(), 1);
        observed.fetch_add(1, Ordering::Relaxed);
        manifold.point_count = 0;
    });
    world.step(DT, 4);
    assert!(calls.load(Ordering::Relaxed) > 0);
    assert!(world.shape(ball).unwrap().contact_data().is_empty());
    assert!(world.contact_events().is_empty());

    world.clear_pre_solve_callback();
    world.step(DT, 4);
    assert_eq!(world.shape(ball).unwrap().contact_data().len(), 1);
    assert_eq!(world.contact_events().begin.len(), 1);
}

#[test]
fn pre_solve_rejects_nonfinite_edits_and_normalizes_valid_normal_edits() {
    for edit in [
        (|manifold| manifold.rolling_impulse = f32::NAN) as fn(&mut boxdd::Manifold),
        |manifold| manifold.points[0].anchor_a = Vec2::splat(f32::NAN),
        |manifold| manifold.points[0].anchor_b = Vec2::splat(f32::INFINITY),
        |manifold| manifold.points[0].separation = f32::NAN,
        |manifold| manifold.points[0].normal_impulse = f32::INFINITY,
        |manifold| manifold.points[0].tangent_impulse = f32::NAN,
        |manifold| manifold.points[0].total_normal_impulse = f32::NAN,
        |manifold| manifold.points[0].normal_velocity = f32::NAN,
        |manifold| manifold.points[0].base_separation = f32::NAN,
        |manifold| manifold.normal = Vec2::ZERO,
        |manifold| manifold.point_count = 3,
        |manifold| manifold.normal *= 12.0,
    ] {
        let (mut world, _, ball) = contact_scene(
            WorldDef::default(),
            ShapeDef::default().enable_pre_solve_events(true),
        );
        world.set_pre_solve_callback(move |_, _, manifold| edit(manifold));
        world.step(DT, 4);
        let contacts = world.shape(ball).unwrap().contact_data();
        let manifold = contacts[0].manifold;
        assert_eq!(manifold.point_count, 1);
        assert_eq!(manifold.normal, Vec2::Y);
        assert!(manifold.rolling_impulse.is_finite());
        let point = manifold.points()[0];
        assert!(point.anchor_a.is_finite() && point.anchor_b.is_finite());
        assert!(
            [
                point.separation,
                point.normal_impulse,
                point.tangent_impulse,
                point.total_normal_impulse,
                point.normal_velocity,
                point.base_separation,
            ]
            .into_iter()
            .all(f32::is_finite)
        );
    }
}

#[test]
fn worker_callbacks_still_reject_world_calls() {
    let (mut world, _, _) = contact_scene(
        WorldDef::default(),
        ShapeDef::default().enable_pre_solve_events(true),
    );
    let mut other = World::default();
    let body = other.create_body(BodyDef::static_body());
    let other = Mutex::new(other);
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    world.set_pre_solve_callback(move |_, _, _| {
        let world = other.lock().unwrap();
        assert!(matches!(world.try_body(body), Err(Error::InCallback)));
        assert!(catch_unwind(AssertUnwindSafe(|| world.gravity())).is_err());
        observed.fetch_add(1, Ordering::Relaxed);
    });
    world.step(DT, 4);
    assert!(calls.load(Ordering::Relaxed) > 0);
}

#[test]
fn pre_solve_panic_on_scoped_worker_resumes_on_step_owner() {
    let (mut world, _, ball) = contact_scene(
        WorldDef::default().worker_count(4),
        ShapeDef::default().enable_pre_solve_events(true),
    );
    let step_owner = thread::current().id();
    world.set_pre_solve_callback(move |_, _, manifold| {
        assert_ne!(thread::current().id(), step_owner);
        manifold.point_count = 0;
        std::panic::panic_any(41_u32);
    });

    let panic = catch_unwind(AssertUnwindSafe(|| {
        world.step_with(DT, 4, |tasks| {
            thread::scope(|scope| {
                for task in tasks {
                    scope.spawn(|| task.run());
                }
            });
        });
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<u32>(), Some(&41));
    assert_eq!(world.shape(ball).unwrap().contact_data().len(), 1);
    world.clear_pre_solve_callback();
    world.step_with(DT, 4, |_| {});
}

#[test]
fn dropping_a_discarded_callback_panic_cannot_unwind_into_box2d() {
    struct PanicOnDrop;

    impl Drop for PanicOnDrop {
        fn drop(&mut self) {
            panic!("discarded panic payload was dropped");
        }
    }

    let shape_def = ShapeDef::default().enable_pre_solve_events(true);
    let (mut world, _, _) = contact_scene(WorldDef::default().worker_count(1), shape_def);
    let second = world.create_body(BodyDef::dynamic().position(Position::new(2.0, 0.65)));
    world
        .create_circle_shape(second, shape_def, Circle::unit(0.5))
        .unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    world.set_pre_solve_callback(move |_, _, _| {
        if observed.fetch_add(1, Ordering::Relaxed) == 0 {
            panic!("first callback failed");
        }
        std::panic::panic_any(PanicOnDrop);
    });
    let panic = catch_unwind(AssertUnwindSafe(|| world.step(DT, 4))).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"first callback failed"));
    assert!(calls.load(Ordering::Relaxed) >= 2);
    world.clear_pre_solve_callback();
    world.step(DT, 4);
}

fn continuous_scene() -> (World, ShapeId, ShapeId, BodyId) {
    let mut world = World::new(WorldDef::default().gravity(Vec2::ZERO));
    let wall = world.create_body(BodyDef::static_body());
    let wall_shape = world
        .create_polygon_shape(wall, ShapeDef::default(), Polygon::box_(0.05, 4.0))
        .unwrap();
    let bullet = world.create_body(
        BodyDef::dynamic()
            .position(Position::new(-2.0, 0.0))
            .linear_velocity([240.0, 0.0])
            .is_bullet(true),
    );
    let bullet_shape = world
        .create_circle_shape(
            bullet,
            ShapeDef::default().enable_pre_solve_events(true),
            Circle::unit(0.2),
        )
        .unwrap();
    (world, wall_shape, bullet_shape, bullet)
}

#[test]
fn pre_continuous_can_skip_impact_or_panic_without_unwinding_into_box2d() {
    let (mut world, wall, bullet_shape, bullet) = continuous_scene();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    world.set_pre_continuous_callback(move |shape_a, shape_b, point: Position, normal: Vec2| {
        assert_eq!((shape_a, shape_b), (wall, bullet_shape));
        assert!(point.is_finite() && point.x.abs() < 0.25);
        assert!(normal.x < -0.9);
        observed.fetch_add(1, Ordering::Relaxed);
        false
    });
    world.step(DT, 4);
    assert!(calls.load(Ordering::Relaxed) > 0);
    assert!(world.body(bullet).unwrap().position().x > 0.5);

    world
        .body_mut(bullet)
        .unwrap()
        .set_transform([-2.0_f32, 0.0], Rot::IDENTITY);
    world.set_pre_continuous_callback(|_, _, _, _| panic!("pre-continuous failed"));
    let panic = catch_unwind(AssertUnwindSafe(|| world.step(DT, 4))).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"pre-continuous failed"));
    assert!(world.body(bullet).unwrap().position().x < 0.0);
    world.clear_pre_continuous_callback();
    world.step(DT, 4);
}

#[test]
fn material_mixers_are_per_world_and_can_be_cleared_independently() {
    static FRICTION_CALLS: AtomicUsize = AtomicUsize::new(0);
    static RESTITUTION_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn friction(coefficient_a: f32, id_a: u64, coefficient_b: f32, id_b: u64) -> f32 {
        assert!([(coefficient_a, id_a), (coefficient_b, id_b)].contains(&(0.25, 11)));
        assert!([id_a, id_b].contains(&0));
        FRICTION_CALLS.fetch_add(1, Ordering::Relaxed);
        coefficient_a.min(coefficient_b)
    }

    fn restitution(coefficient_a: f32, id_a: u64, coefficient_b: f32, id_b: u64) -> f32 {
        assert!([(coefficient_a, id_a), (coefficient_b, id_b)].contains(&(0.5, 22)));
        assert!([id_a, id_b].contains(&0));
        RESTITUTION_CALLS.fetch_add(1, Ordering::Relaxed);
        coefficient_a.max(coefficient_b)
    }

    let (mut first, _, _) = contact_scene(
        WorldDef::default(),
        ShapeDef::default().material(
            SurfaceMaterial::default()
                .friction(0.25)
                .user_material_id(11),
        ),
    );
    let (mut second, _, second_ball) = contact_scene(
        WorldDef::default(),
        ShapeDef::default().material(
            SurfaceMaterial::default()
                .restitution(0.5)
                .user_material_id(22),
        ),
    );
    first.set_friction_callback(friction);
    second.set_friction_callback(|_, _, _, _| panic!("cleared friction mixer ran"));
    second.set_restitution_callback(restitution);
    second.clear_friction_callback();
    thread::scope(|scope| {
        scope.spawn(|| first.step(DT, 4));
        scope.spawn(|| second.step(DT, 4));
    });
    assert!(FRICTION_CALLS.load(Ordering::Relaxed) > 0);
    assert!(RESTITUTION_CALLS.load(Ordering::Relaxed) > 0);
    second.clear_restitution_callback();
    let calls = RESTITUTION_CALLS.load(Ordering::Relaxed);
    second.shape_mut(second_ball).unwrap().set_restitution(0.0);
    second.step(DT, 4);
    assert_eq!(RESTITUTION_CALLS.load(Ordering::Relaxed), calls);
}

#[test]
fn material_mixer_panics_resume_for_both_step_paths() {
    let (mut first, _, first_ball) = contact_scene(WorldDef::default(), ShapeDef::default());
    first.set_friction_callback(|_, _, _, _| panic!("friction failed"));
    let panic = catch_unwind(AssertUnwindSafe(|| first.step(DT, 4))).unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"friction failed"));
    assert_eq!(first.shape(first_ball).unwrap().contact_data().len(), 1);
    first.clear_friction_callback();
    first.step(DT, 4);

    let (mut second, _, second_ball) = contact_scene(WorldDef::default(), ShapeDef::default());
    second.set_restitution_callback(|_, _, _, _| panic!("restitution failed"));
    let panic = catch_unwind(AssertUnwindSafe(|| {
        second.step_with(DT, 4, |tasks| {
            for task in tasks {
                task.run();
            }
        });
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"restitution failed"));
    assert_eq!(second.shape(second_ball).unwrap().contact_data().len(), 1);
    second.clear_restitution_callback();
    second.step(DT, 4);
}
