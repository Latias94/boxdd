# boxdd

Safe Rust bindings for the vendored Box2D 3.3-dev rigid-body simulator.

`World` owns the simulation. Creating bodies, shapes, joints, and chains returns
copyable IDs scoped to that world. Use `world.body(id)` to inspect a live body
and `world.body_mut(id)` to edit it. Queries and debug drawing take `&World`.
Their callbacks can inspect live shapes, bodies, and other handles through that
shared borrow.

```rust
use boxdd::prelude::*;

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground = world.try_create_body(BodyDef::static_body().position(Position::new(0.0, -0.5)))?;
    world.create_polygon_shape(ground, ShapeDef::default(), Polygon::try_box(8.0, 0.5)?)?;

    let falling_box = world.try_create_body(BodyDef::dynamic().position(Position::new(0.0, 4.0)))?;
    world.create_polygon_shape(falling_box, ShapeDef::default(), Polygon::try_square(0.5)?)?;

    for _ in 0..120 {
        world.step(1.0 / 60.0, 4);
    }

    let height = world.body(falling_box).expect("falling box").position().y;
    println!("Box settled at y = {height:.2} m");
    Ok(())
}
```

See the [example catalog](https://github.com/Latias94/boxdd/tree/main/boxdd/examples)
for runnable simulations, queries, collision helpers, and the Box2D pull-model task API.

## Callbacks and tuning

- In a ray or shape cast callback, use `world.shape(hit.shape_id)` and `shape.body()` to inspect the hit.
- Step callbacks receive IDs and contact data while Box2D holds the world lock. Friction and restitution mixers accept `Send + Sync + 'static` closures and may run on physics workers.
- Use `ContactTuning` with `WorldDef::contact_tuning` or `World::set_contact_tuning`. Joint definitions start with a `JointBase` containing both body IDs or with a world-anchor constructor. Both expose the common tuning builders.
- `DebugDrawRecorder` owns its commands. Use `debug_draw_collect_into` to reuse a buffer across frames. Worlds containing mover or pogo joints suppress joint extras, and nested draws of the same world panic.

## Optional features

- `double-precision` uses `f64` for world positions and retains `f32` local geometry, vectors, and broad-phase bounds. At extreme coordinates, ray and sweep candidates are subject to `f32` rounding.
- `serde` adds serialization for supported value and configuration types.
- `mint`, `glam`, and `nalgebra` enable math conversions. `bytemuck` enables byte casts for supported math types.
- `disable-simd` disables Box2D SIMD. `validate` enables additional native checks.
