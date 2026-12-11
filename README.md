# boxdd

[![Crates.io](https://img.shields.io/crates/v/boxdd)](https://crates.io/crates/boxdd)
[![Docs.rs](https://docs.rs/boxdd/badge.svg)](https://docs.rs/boxdd)
[![CI](https://github.com/Latias94/boxdd/actions/workflows/ci.yml/badge.svg)](https://github.com/Latias94/boxdd/actions/workflows/ci.yml)

`boxdd` provides safe Rust bindings for Box2D on native targets and WebAssembly. This checkout documents the upcoming 0.7 API and builds unmodified Box2D 3.3-dev sources from revision `1b7aa84014e40caeb90cd80523d08f1473a2ebbc`. [Breaking changes](CHANGELOG.md#07-breaking-changes)

- `boxdd` owns worlds and exposes safe APIs for bodies, shapes, joints, queries, events, and callbacks. [API docs](https://docs.rs/boxdd)
- `boxdd-sys` builds the vendored engine and exposes its raw C API in both precisions. [Build details](boxdd-sys/README.md)
- `bevy_boxdd` integrates physics with Bevy 0.19 ECS. [Bevy guide](bevy_boxdd/README.md)

## Quick Start

```rust
use boxdd::{BodyDef, Circle, Position, ShapeDef, World, WorldDef};

fn main() -> boxdd::Result<()> {
    let mut world = World::try_new(WorldDef::default().gravity([0.0, -9.8]))?;
    let body = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 2.0)));
    world.create_circle_shape(body, ShapeDef::default(), Circle::unit(0.5))?;

    world.step(1.0 / 60.0, 4);
    if let Some(body) = world.body(body) {
        println!("height = {}", body.position().y);
    }
    Ok(())
}
```

Create worlds with `World::try_new` to handle configuration errors or exhausted world slots, or use `World::new` and `World::default`. Store the IDs returned by creation, then borrow views as needed. `world.body(id)`, spatial queries, and debug drawing borrow `&World`. Changes require `&mut World`. `World: Send` lets you move the world to another thread between steps. `World` is `!Sync`.

## Physics APIs

- Ten joint types include distance, filter, motion lock, motor, mover, pogo, prismatic, revolute, weld, and wheel.
- `World::step_with` gives your executor batches of `StepTask`s to run. `World::step` uses Box2D's scheduler.
- `compute_chains` returns `Result<ChainBuildResult>` with the merge status and closed contours. Open chains need at least two points and closed loops need at least three counterclockwise points. `ShapeMut::apply_buoyancy` applies forces to submerged shapes.
- Queries, `DynamicTree`, and debug drawing support Rust callbacks. `World::set_pre_solve_callback` handles contact manifolds and `World::set_pre_continuous_callback` can skip the response to a continuous collision. `World::state_hash` helps compare simulation states in deterministic runs.
- `bevy_boxdd` provides scoped Bevy-space queries and optional diagnostics through `BoxddDebugDrawPlugin` and `BoxddGizmoConfigGroup`.

World-space coordinates use `Position` and `WorldTransform`. The `double-precision` Cargo feature selects `f64` world coordinates in both Rust and C. Local vectors, rotations, and transforms use `f32` in both modes. Enable precision on `boxdd` (or `bevy_boxdd` when using its integration) so it propagates to `boxdd-sys`.

Optional features include `serde`, `mint`, `nalgebra`, `glam`, and `bytemuck` for data and math interop, plus `disable-simd` and `validate` for the C build.

## WebAssembly

For `wasm32-unknown-unknown`, the C engine and Rust link into a single `.wasm` with zero imports in the smoke crate. Rust callbacks run within the same module. The smoke test exercises stepping, ray casts, overlaps, debug draw, and pre-solve in Node.js in both precisions. [WASM guide](docs/platforms/wasm.md)

## Development

```sh
git submodule update --init --recursive
cargo run -p xtask -- verify
```

Install a C17 compiler, `cargo-nextest`, and the WASM prerequisites to run the full suite. [CI and local checks](docs/development/ci.md) · [Upstream updates](docs/development/upstream-sync.md)

Explore 14 `boxdd` examples and seven headless `bevy_boxdd` examples. [Native examples](boxdd/examples) · [Bevy examples](bevy_boxdd/examples) · [WASM smoke](examples-wasm)

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Vendored Box2D is MIT-licensed. [Upstream Box2D](https://github.com/erincatto/box2d)
