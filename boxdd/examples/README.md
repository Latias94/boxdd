# boxdd Examples

Run these commands from the workspace root. Each example is a standalone
console program using the Box2D 3.3-dev API. Start with `basic` to see how to
create a world, attach shapes, and step the simulation.

| Example | What it shows | Command |
| --- | --- | --- |
| [`basic`](basic.rs) | A falling box and a static floor | `cargo run -p boxdd --example basic` |
| [`bodies_and_shapes`](bodies_and_shapes.rs) | Body types, compound shapes, mass, and typed user data | `cargo run -p boxdd --example bodies_and_shapes` |
| [`joints`](joints.rs) | All ten joint types with world-space anchors and axes | `cargo run -p boxdd --example joints` |
| [`queries_and_raycast`](queries_and_raycast.rs) | Read-only overlaps and casts with reusable buffers | `cargo run -p boxdd --example queries_and_raycast` |
| [`events_and_sensors`](events_and_sensors.rs) | Body, contact, sensor, and joint threshold events | `cargo run -p boxdd --example events_and_sensors` |
| [`callbacks_and_presolve`](callbacks_and_presolve.rs) | Custom filters, manifold edits, continuous hits, and material mixing | `cargo run -p boxdd --example callbacks_and_presolve` |
| [`chain_builder`](chain_builder.rs) | Smooth one-sided terrain and welded polygon contours | `cargo run -p boxdd --example chain_builder` |
| [`buoyancy_and_wind`](buoyancy_and_wind.rs) | A floating box in a current, wind force, and radial impulse | `cargo run -p boxdd --example buoyancy_and_wind` |
| [`pull_model_parallel`](pull_model_parallel.rs) | Scoped parallel step batches with exact state-hash comparison | `cargo run -p boxdd --example pull_model_parallel` |
| [`character_mover`](character_mover.rs) | Capsule casts, collision planes, and velocity clipping | `cargo run -p boxdd --example character_mover` |
| [`collision_and_toi`](collision_and_toi.rs) | Standalone manifolds, cached distance, casts, and time of impact | `cargo run -p boxdd --example collision_and_toi` |
| [`dynamic_tree`](dynamic_tree.rs) | Standalone broad-phase proxies, casts, and rebuilds | `cargo run -p boxdd --example dynamic_tree` |
| [`debug_draw`](debug_draw.rs) | Debug draw callbacks and owned drawing commands | `cargo run -p boxdd --example debug_draw` |
| [`mint_interop`](mint_interop.rs) | `mint` points and vectors across the public API | `cargo run -p boxdd --features mint --example mint_interop` |
