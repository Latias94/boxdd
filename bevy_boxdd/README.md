# bevy_boxdd

Headless Bevy 0.19 integration for Box2D 3.3-dev. The default configuration uses Bevy `Vec2` and `Transform` for 2D positions and runs on Bevy's `FixedUpdate` schedule.

```toml
[dependencies]
bevy_boxdd = "0.6"
```

```rust
use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;

let mut app = App::new();
app.add_plugins(BoxddPhysicsPlugin::default().with_gravity(Vec2::new(0.0, -9.81)));
let actor = app.world_mut().spawn((
    RigidBody::Dynamic,
    Transform::from_xyz(0.0, 4.0, 0.0),
    Collider::rectangle(2.0, 1.0),
    LinearVelocity::default(),
)).id();
app.world_mut().run_schedule(FixedUpdate);
assert!(app.world().get::<LinearVelocity>(actor).unwrap().0.y < 0.0);
```

In an app driven by Bevy's `TimePlugin`, `FixedUpdate` runs automatically at the rate configured by `Time<Fixed>`. Configure Box2D's substep count with `.with_sub_steps(4)` or edit `BoxddStepSettings` at runtime. `.with_worker_count(n)` configures the native scheduler, which uses one worker on WebAssembly. `.with_length_units_per_meter(units)` configures Box2D's process-wide length scale and must run before the first world is created.

## Bodies and constraints

- Put `RigidBody` on a root entity. Its `Transform` supplies the XY position and Z rotation. Editing that pose teleports the body on the next fixed update. For a moving kinematic body, author `LinearVelocity` and `AngularVelocity`.
- Put each `Collider` or `ChainCollider` on the body or a direct `ChildOf` entity. Child transforms supply body-local XY offsets and Z rotations. Resize collider geometry by editing `Collider`. `Collider::rectangle` and `Collider::from_size` take full dimensions. `Collider::from_half_extents` takes half-extents explicitly.
- Change `BodySettings` and `PhysicsMaterial` to tune existing bodies and shapes. Geometry, collider ownership, and sensor status changes create new shape handles. Chain material, filter, and sensor-event edits preserve chain and segment handles.
- Edit `LinearVelocity` and `AngularVelocity` to set the velocity for the next step. Read those same components for the simulated result. `ExternalForce` and `ExternalTorque` apply on every fixed step. `LinearImpulse::new` and `AngularImpulse::new` apply once and zero their impulse fields.
- Spawn `DistanceJoint`, `RevoluteJoint`, `PrismaticJoint`, `WheelJoint`, `WeldJoint`, `MotorJoint`, `FilterJoint`, `MoverJoint`, `PogoJoint`, or `MotionLockJoint` with the two body entities. `with_local_anchors` and `with_local_frames` use body-local coordinates. `JointConfig::at_world_anchor` captures frames from a Bevy-local point after the bodies are ready. Runtime spring, limit, and motor changes use native setters. Endpoint changes and edits to Pogo's creation-time fields replace the joint.
- Author chains on static bodies with at least four points. `ChainCollider::open` uses one edge per adjacent pair of points, with ghost edges extending the ends. `ChainCollider::closed` connects the last point to the first in a counterclockwise loop. `ChainCollider::from_polygons` returns Box2D's merge status and one component per resulting contour.

Order input systems before `BoxddPhysicsSet::Prepare` and systems that consume the simulated pose after `BoxddPhysicsSet::Writeback`. The intervening `Rebase` and `Step` sets commit a requested origin change and advance the simulation.

## Queries, effects, and messages

Take `Res<BoxddPhysicsWorld>` to use `cast_ray_closest`, `cast_ray_all`, `overlap_aabb`, `overlap_shape`, `cast_shape`, `cast_mover`, `collide_mover`, or `debug_draw_collect`. Rays and sweeps take a start point and a displacement. Shape proxies and mover capsules use geometry relative to the start. Cast hit points are Bevy-local. `BoxddMoverHit::plane` returns an origin-relative plane for Box2D's mover solver.

`physics.world()` returns a scoped read guard that dereferences to `&boxdd::World`. Use it for native inspection and advanced queries. Drop the guard before taking another native read guard on the same resource. A `ResMut<BoxddPhysicsWorld>` gives access to `world_mut()` for native mutations and `explode()` for a Bevy-local explosion. The resource's entity and handle lookups reflect the last synchronized ownership. The next `Prepare` rebuilds managed objects destroyed directly through `world_mut()` when their authoring components are still present.

Use `BuoyancyVolume` or `WindZone` with a root `Transform` to apply forces to overlapping shapes at every step. Their XY translation is the center of the axis-aligned region, and its top edge is the water surface for buoyancy. `WaterSurface` and the per-shape `apply_buoyancy` and `apply_wind` helpers support custom region selection. Box2D starts applying these effects after it has taken a nonzero step.

Enable the desired `BoxddEventInterests` and read the corresponding Bevy `Message` types. Configure `PhysicsMaterial` to generate contact, hit, or sensor events and `JointConfig` to set joint force or torque thresholds. Enable sensor events on both the sensor and visitor. Contact and sensor end messages retain the associated entity IDs through the step that reports retirement, including IDs of despawned entities.

## Large worlds and diagnostics

The `double-precision` feature enables `f64` Box2D positions while Bevy positions remain `Vec2`. Insert `BoxddWorldOrigin::new(boxdd::Position::new(x, y))` before the first fixed update to place the Bevy frame in absolute Box2D space. Call `rebase(...)` to move the frame at the next fixed update. Managed body transforms, effect volumes, and query results use the new origin. Update non-physics scene objects in application code when changing the scene frame. Single precision also supports rebasing within the native world's `f32` position range and precision.

`debug_draw_collect` works headlessly on native and single-module WebAssembly builds. The optional `gizmos` feature adds `BoxddDebugDrawPlugin` for Bevy apps with `GizmoPlugin` and gizmo rendering. Use `gizmos::BoxddGizmoOptions` to configure the diagnostic flags and annotation size.

## Headless examples

Run each with `cargo run -p bevy_boxdd --example <name>`.

| Example | Demonstrates |
| --- | --- |
| `falling_box` | Spawn and simulate a dynamic body |
| `revolute_motor` | Update a revolute motor in place |
| `queries` | Ray, overlap, shape cast, capsule mover, and debug commands |
| `contact_and_sensor_events` | Opt-in messages and a despawned visitor |
| `chain_terrain` | Open terrain, per-segment materials, and polygon contours |
| `buoyancy` | Water and wind acting on a floating body |
| `child_colliders` | Compound shape ownership and removal |

See [MIGRATION.md](MIGRATION.md) for the 3.3-dev integration changes.
