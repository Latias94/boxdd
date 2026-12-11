# boxdd

Safe Rust bindings for the vendored Box2D 3.3-dev rigid-body simulator.

`World` owns the simulation. Creating bodies, shapes, joints, and chains returns
copyable IDs scoped to that world. Use `world.body(id)` to inspect a live body
and `world.body_mut(id)` to edit it. Queries and debug drawing take `&World`.

```rust
use boxdd::{BodyDef, Polygon, Position, ShapeDef, World};

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground = world.create_body(BodyDef::static_body().position(Position::new(0.0, -0.5)));
    world.create_polygon_shape(ground, ShapeDef::default(), Polygon::box_(8.0, 0.5))?;

    let falling_box = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 4.0)));
    world.create_polygon_shape(falling_box, ShapeDef::default(), Polygon::square(0.5))?;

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

## Optional features

- `double-precision` uses `f64` for world positions and retains `f32` local geometry and vectors.
- `serde` adds serialization for supported value and configuration types.
- `mint`, `glam`, and `nalgebra` enable math conversions. `bytemuck` enables byte casts for supported math types.
- `disable-simd` disables Box2D SIMD. `validate` enables additional native checks.
