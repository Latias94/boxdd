//! Abort-only subprocess probe verifying a panic inside a Box2D callback terminates cleanly
//! without returning across the C boundary.

use boxdd::{Aabb, BodyDef, Circle, Position, QueryFilter, ShapeDef, Vec2, World};

const CALLBACK_MARKER: &str = "boxdd-panic-abort-probe: callback-entered";
const AFTER_MARKER: &str = "boxdd-panic-abort-probe: after-query";

fn main() {
    if !cfg!(panic = "abort") {
        eprintln!(
            "boxdd-panic-abort-probe: expected panic=abort, got {}",
            if cfg!(panic = "unwind") {
                "panic=unwind"
            } else {
                "an unknown panic strategy"
            }
        );
        std::process::exit(91);
    }

    let mut world = World::default();
    let body = world.create_body(BodyDef::static_body().position([0.0_f32, 0.0]));
    world
        .create_circle_shape(body, &ShapeDef::default(), &Circle::unit(0.5))
        .expect("probe shape creation");

    eprintln!("boxdd-panic-abort-probe: before-query");
    world.overlap_aabb(
        Position::ZERO,
        Aabb::from_center_half_extents(Vec2::ZERO, [1.0, 1.0]),
        QueryFilter::default(),
        |_| {
            eprintln!("{CALLBACK_MARKER}");
            panic!("intentional panic=abort callback probe");
        },
    );

    // Reaching this line would mean native traversal continued after a Rust callback panic.
    eprintln!("{AFTER_MARKER}");
}
