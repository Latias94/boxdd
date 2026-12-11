use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use boxdd::{
    Aabb, BodyDef, CastControl, Circle, DebugDrawCmd, DebugDrawOptions, DebugDrawRecorder,
    DynamicTree, Polygon, Position, QueryFilter, ShapeDef, World,
};

const TIME_STEP: f32 = 1.0 / 60.0;

#[unsafe(no_mangle)]
pub extern "C" fn wasm_smoke_test() -> i32 {
    assert_eq!(
        boxdd::is_double_precision(),
        cfg!(feature = "double-precision")
    );

    let mut world = World::default();
    let floor = world.create_body(BodyDef::static_body());
    let floor_shape = world
        .create_polygon_shape(floor, ShapeDef::default(), Polygon::box_(4.0, 0.5))
        .expect("static floor shape");
    let body = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 3.0)));
    let circle = world
        .create_circle_shape(
            body,
            ShapeDef::default().enable_pre_solve_events(true),
            Circle::unit(0.5),
        )
        .expect("dynamic circle shape");

    let pre_solve_called = Arc::new(AtomicBool::new(false));
    let called = Arc::clone(&pre_solve_called);
    world.set_pre_solve_callback(move |first, second, manifold| {
        if ((first == circle && second == floor_shape)
            || (second == circle && first == floor_shape))
            && manifold.point_count > 0
        {
            called.store(true, Ordering::Relaxed);
        }
    });

    let initial_hash = world.state_hash();
    world.step(TIME_STEP, 4);
    assert!(world.body(body).expect("dynamic body").position().y < 3.0);
    assert_ne!(initial_hash, world.state_hash());

    let mut ran_tasks = false;
    for _ in 0..90 {
        world.step_with(TIME_STEP, 4, |tasks| {
            for task in tasks {
                task.run();
                ran_tasks = true;
            }
        });
    }
    assert!(ran_tasks, "step_with dispatched no tasks");
    assert!(
        pre_solve_called.load(Ordering::Relaxed),
        "pre-solve callback did not see contact"
    );
    let position = world.body(body).expect("dynamic body").position();
    assert!(
        (0.9..1.1).contains(&position.y),
        "circle did not settle on the floor"
    );

    let mut ray_called = false;
    world.cast_ray(
        Position::new(-2.0, position.y),
        [4.0, 0.0],
        QueryFilter::default(),
        |hit| {
            ray_called |= hit.shape_id == circle && (0.0..1.0).contains(&hit.fraction);
            CastControl::Continue
        },
    );
    assert!(ray_called, "ray callback did not hit the circle");

    let bounds = Aabb::new([-0.25, -0.25], [0.25, 0.25]);
    let mut overlap_called = false;
    world.overlap_aabb(position, bounds, QueryFilter::default(), |shape| {
        overlap_called |= shape == circle;
        !overlap_called
    });
    assert!(overlap_called, "overlap callback did not find the circle");

    let mut recorder = DebugDrawRecorder::new();
    world.debug_draw(&mut recorder, DebugDrawOptions::default());
    assert!(
        recorder.into_commands().iter().any(|command| matches!(
            command,
            DebugDrawCmd::SolidCircle { radius, .. } if *radius == 0.5
        )),
        "debug draw callback did not draw the circle"
    );

    let mut tree = DynamicTree::new(16);
    let proxy = tree.create_proxy(bounds, 1, 42);
    let mut tree_called = false;
    tree.overlap_aabb(bounds, 1, |hit, data| {
        tree_called = (hit, data) == (proxy, 42);
        false
    });
    assert!(tree_called, "dynamic tree callback did not find its proxy");
    0
}
