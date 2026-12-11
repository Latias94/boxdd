use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use boxdd::{
    Aabb, BodyDef, CastControl, ChainDef, ChainStatus, Circle, DebugDrawCmd, DebugDrawOptions,
    DebugDrawRecorder, DynamicTree, ExplosionDef, HexColor, JointBase, Polygon, Position,
    QueryFilter, ShapeDef, Vec2, WeldJointDef, World, compute_chains,
};

const TIME_STEP: f32 = 1.0 / 60.0;

#[cfg(target_arch = "wasm32")]
fn check_negative_zero_formatting() {
    use std::ffi::{CStr, c_char, c_int};

    unsafe extern "C" {
        fn boxdd_wasm_snprintf(
            buffer: *mut c_char,
            size: usize,
            format: *const c_char,
            ...
        ) -> c_int;
    }

    let mut buffer = [0 as c_char; 32];
    // The wasm C shim implements snprintf for Box2D debug labels.
    unsafe {
        let written = boxdd_wasm_snprintf(
            buffer.as_mut_ptr(),
            buffer.len(),
            c"%g %.1f".as_ptr(),
            -0.0_f64,
            -0.0_f64,
        );
        assert_eq!(written, 7);
        assert_eq!(CStr::from_ptr(buffer.as_ptr()), c"-0 -0.0");
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_smoke_test(expected_double: i32) -> i32 {
    #[cfg(target_arch = "wasm32")]
    check_negative_zero_formatting();
    let expected_double = expected_double != 0;
    assert_eq!(boxdd::is_double_precision(), expected_double);
    assert_eq!(cfg!(feature = "double-precision"), expected_double);

    let mut world = World::default();
    let floor = world.create_body(BodyDef::static_body());
    let floor_shape = world
        .create_polygon_shape(floor, ShapeDef::default(), Polygon::box_(4.0, 0.5))
        .expect("static floor shape");
    let tri = Polygon::from_points(
        &[[6.0, -1.0].into(), [8.0, -1.0].into(), [7.0, 1.0].into()],
        0.0,
    )
    .expect("triangle polygon");
    let built = compute_chains(&[tri], 0.01).expect("compute_chains");
    assert_eq!(built.status, ChainStatus::Success);
    assert_eq!(built.chains.len(), 1);
    let chain = world
        .create_chain(
            floor,
            ChainDef::new(built.chains[0].points.iter().copied()).is_loop(true),
        )
        .expect("static chain from compute_chains");
    assert_eq!(world.chain(chain).expect("live chain").segment_count(), 3);
    let body = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 3.0)));
    let circle = world
        .create_circle_shape(
            body,
            ShapeDef::default().enable_pre_solve_events(true),
            Circle::unit(0.5),
        )
        .expect("dynamic circle shape");

    let pre_solve_called = Arc::new(AtomicBool::new(false));
    let friction_called = Arc::new(AtomicBool::new(false));
    let mixed = Arc::clone(&friction_called);
    world.set_friction_callback(move |a, _, b, _| {
        mixed.store(true, Ordering::Relaxed);
        (a * b).sqrt()
    });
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
    assert!(friction_called.load(Ordering::Relaxed));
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
            assert!(world.shape(hit.shape_id).is_some());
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

    world
        .shape_mut(circle)
        .expect("dynamic circle shape")
        .apply_buoyancy(
            Vec2::Y,
            Position::new(0.0, 2.0),
            4.0,
            Vec2::ZERO,
            0.0,
            0.0,
            true,
        );
    world.step(TIME_STEP, 4);
    assert!(
        world.body(body).expect("dynamic body").linear_velocity().y > 0.0,
        "buoyancy did not lift the submerged circle"
    );

    let anchor = Position::new(-8.0, 2.0);
    let joint_body = world.create_body(BodyDef::dynamic().position(anchor).gravity_scale(0.0));
    let _base = JointBase::new(floor, joint_body);
    world
        .create_circle_shape(joint_body, ShapeDef::default(), Circle::unit(0.25))
        .expect("joint body shape");
    let weld = WeldJointDef::from_world_anchor(&world, floor, joint_body, anchor)
        .expect("weld joint definition");
    world.create_weld_joint(weld).expect("weld joint");
    world
        .body_mut(joint_body)
        .expect("joint body")
        .apply_force_to_center([0.001, 0.0], true);
    world.step(TIME_STEP, 4);

    let mut recorder = DebugDrawRecorder::new();
    world.debug_draw(
        &mut recorder,
        DebugDrawOptions::default().joints(true).joint_extras(true),
    );
    assert!(
        recorder.commands.iter().any(|command| matches!(
            command,
            DebugDrawCmd::SolidCircle { radius, .. } if *radius == 0.5
        )),
        "debug draw callback did not draw the circle"
    );
    let label = recorder
        .commands
        .iter()
        .find_map(|command| match command {
            DebugDrawCmd::String { text, .. } => text.strip_prefix("f = ["),
            _ => None,
        })
        .expect("debug draw joint force label");
    let (force_x, _) = label.split_once(',').expect("joint force components");
    let force_x: f32 = force_x.parse().expect("numeric joint force");
    assert!(
        (-0.0011..-0.0009).contains(&force_x),
        "joint force label lost significant digits: {label}"
    );

    let mut tree = DynamicTree::new(16);
    let proxy = tree.create_proxy(bounds, 1, 42);
    let mut tree_called = false;
    tree.overlap_aabb(bounds, 1, |hit, data| {
        tree_called = (hit, data) == (proxy, 42);
        false
    });
    assert!(tree_called, "dynamic tree callback did not find its proxy");
    assert!(HexColor::graph_color(23).is_some());
    assert!(HexColor::graph_color(24).is_none());
    world.explode(ExplosionDef {
        position,
        radius: 1.0,
        impulse_per_length: 1.0,
        ..Default::default()
    });
    0
}
