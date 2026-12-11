# bevy_boxdd

Headless Bevy 0.20 integration for Box2D 3.3-dev. The default configuration uses Bevy `Vec2` and `Transform` for 2D positions and runs on Bevy's `FixedUpdate` schedule.

## Quick Start

This guide targets the 0.8 API. When developing against a repository checkout (with its Box2D submodule initialized), depend on the crate by path; once published, use `bevy_boxdd = "0.8"`. Add the Bevy crates below to run the example.

```toml
[dependencies]
bevy_boxdd = { path = "../boxdd/bevy_boxdd" }
bevy_app = "0.20"
bevy_ecs = "0.20"
bevy_math = "0.20"
bevy_transform = "0.20"
```

```rust
use bevy_app::{App, FixedUpdate};
use bevy_boxdd::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;

fn main() {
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
}
```

In an app driven by Bevy's `TimePlugin`, `FixedUpdate` runs automatically at the rate configured by `Time<Fixed>`. Configure Box2D's substep count with `.with_sub_steps(4)` or edit `BoxddStepSettings` at runtime. `.with_worker_count(n)` configures the native scheduler, which uses one worker on WebAssembly. To change Box2D's process-wide length scale, install the plugin with `.with_length_units_per_meter(units)` before invoking APIs that initialize Box2D, including world creation. Body, material, explosion, and joint component defaults use pure Rust data and can be constructed before the plugin. Use `.with_world_def(def)` for full native world configuration. Explicit gravity and worker-count overrides take precedence. Pre-inserted physics world, step settings, and event interests are preserved unless the plugin explicitly overrides them.

## Bodies and constraints

- Put `RigidBody` on a root entity. Its `Transform` supplies the XY position and Z rotation. Editing that pose teleports the body on the next fixed update. Writeback preserves the Z layer and scale. For a moving kinematic body, author `LinearVelocity` and `AngularVelocity`.
- Put each `Collider` or `ChainCollider` on the body or a direct `ChildOf` entity. Child transforms supply body-local XY offsets and Z rotations and default to identity when absent. Resize collider geometry by editing `Collider`. `Collider::rectangle` and `Collider::from_size` take full dimensions. `Collider::from_half_extents` takes half-extents explicitly.
- Change `BodySettings` and `PhysicsMaterial` to tune existing bodies and shapes. Invalid body tuning leaves the last valid settings in effect and prevents creation until corrected. Geometry, collider ownership, custom filtering, and sensor status changes create new shape handles. Chain material, filter, and sensor-event edits preserve chain and segment handles.
- Edit `LinearVelocity` and `AngularVelocity` to set the velocity for the next step. Read those same components for the simulated result. `ExternalForce` and `ExternalTorque` apply on every fixed step. Impulses apply once and zero their impulse fields. `LinearImpulse` and `AngularImpulse` wake the body by default. Use `without_waking` to apply only to an awake body. A sleeping body ignores the impulse, which is still consumed. Forces and linear impulses use mass × length / time² and mass × length / time respectively; torque and angular impulse use mass × length² / time² and mass × length² / time. With a custom length scale, scale linear quantities by units per metre and angular force quantities by its square (mass and time remain kg and seconds).
- Spawn `DistanceJoint`, `RevoluteJoint`, `PrismaticJoint`, `WheelJoint`, `WeldJoint`, `MotorJoint`, `FilterJoint`, `MoverJoint`, `PogoJoint`, or `MotionLockJoint` with the two body entities. `with_local_anchors` and `with_local_frames` use body-local coordinates. After the bodies are ready, `JointConfig::at_world_anchor(&physics.world(), ...)` returns a `Result` containing frames from a Bevy-local point and axis. `at_world_anchors` captures separate points. Valid spring, limit, and motor changes apply in place. Endpoint changes and edits to Pogo's creation-time fields replace the joint.
- Author one-sided terrain on static bodies. `ChainCollider::open` needs at least two points and uses one edge per adjacent pair, with ghost edges extending the ends. The front normal points to the right of each directed edge. Use counterclockwise winding for an outer solid contour and clockwise winding for a cavity with inward-facing normals. Closed chains require at least three points. `ChainCollider::from_polygons` extracts closed contours from tiles sharing coincident edges, removing shared interior edges, and returns a `boxdd::Result` containing the merge status and contours.

Adding Bevy's `Disabled` component or a custom component registered with `DefaultQueryFilters` removes the entity's native bindings, including colliders and joints attached to a disabled body. Removing the disabling component rebuilds the eligible bindings on the next fixed update. Removing a body's `Transform` detaches it from the simulation until a transform is restored.

Order input systems before `BoxddPhysicsSet::Prepare` and systems that consume the simulated pose after `BoxddPhysicsSet::Writeback`. The intervening `Rebase` and `Step` sets commit a requested origin change and advance the simulation.

## Queries, effects, and messages

Take `Res<BoxddPhysicsWorld>` to use `cast_ray_closest`, `cast_ray_all`, `overlap_aabb`, `overlap_shape`, `cast_shape`, `cast_mover`, `collide_mover`, or `debug_draw_collect`. Rays and sweeps take a start point and a displacement. Shape proxies and mover capsules use geometry relative to the start. Cast hits have Bevy-local `point`, absolute `world_point`, and the query-time `origin`; call `local_point(origin)` to reproject them. A mover capsule radius must exceed `0.01 * boxdd::length_units_per_meter()`. `overlap_aabb` reports broad-phase candidates. Shape overlap uses a tolerance of `0.1 * linear_slop` (`0.0005 * length_units_per_meter()` in Box2D 3.3-dev), so very small separations within that tolerance may be reported as overlaps. `BoxddMoverHit::plane` returns an origin-relative plane for Box2D's mover solver.

Take one `physics.world()` guard to run several queries or mix Bevy-space and native queries. The `BoxddWorldRead` guard exposes the Bevy-space methods, entity mappings, and coordinate conversions. It dereferences to `&boxdd::World`. Use `world.raw()` for native queries with the same names as the Bevy-space methods. Locking the resource again on the same thread while the guard is live panics. Concurrent readers wait for the guard to be released.

A `ResMut<BoxddPhysicsWorld>` gives access to `world_mut()` for native mutations and `explode()` for a Bevy-local explosion. The next `Prepare` rebuilds objects destroyed through `world_mut()` when their authoring components are still present. Replacing `BoxddPhysicsWorld` rebuilds the whole managed scene on the next fixed update and issues new native IDs.

Use `BuoyancyVolume` or `WindZone` with a root `Transform` to apply forces to overlapping shapes at every step. Their XY translation is the center of the axis-aligned region, and its top edge is the water surface for buoyancy. `WaterSurface` and the per-shape `apply_buoyancy` and `apply_wind` helpers support custom region selection. Box2D starts applying these effects after it has taken a nonzero step.

Enable the desired `BoxddEventInterests` and read the corresponding Bevy `Message` types. Configure `PhysicsMaterial` to generate contact, hit, or sensor events and `JointConfig` to set joint force or torque thresholds. Enable sensor events on both the sensor and visitor. When `enable_contact_events` is toggled on a shape that is already touching, Box2D applies the new flag to newly created contacts. Contact and sensor end messages retain the associated entity IDs through the step that reports retirement, including IDs of despawned entities.

Body move and contact hit messages carry the emission `origin` and an absolute `world_transform` or `world_point`. Their `transform` and `point` fields use the frame from the step that emitted them. Use `local_transform(origin)` and `local_point(origin)` to reproject messages when a frame spans several fixed steps and a rebase.

## Large worlds and diagnostics

The `double-precision` feature enables `f64` Box2D positions while Bevy positions remain `Vec2`. Insert `BoxddWorldOrigin::new(boxdd::Position::new(x, y))` before the first fixed update to place the Bevy frame in absolute Box2D space. Call `rebase(...)` to move the frame at the next fixed update. Managed absolute body positions and effect centers are preserved, even when disabled or when the native world is replaced. Rebases that would overflow a local `f32` projection are rejected. Managed body transforms, effect volumes, and query results use the new origin. Update non-physics scene objects in application code when changing the scene frame. Single precision also supports rebasing within the native world's `f32` position range and precision.

`debug_draw_collect` works headlessly on native and single-module WebAssembly builds. The optional `gizmos` feature adds `BoxddDebugDrawPlugin` for Bevy apps with `GizmoPlugin` and gizmo rendering. Use `GizmoConfigStore::config_mut::<BoxddGizmoConfigGroup>()` for visibility and line settings and `BoxddGizmoOptions` for diagnostic flags and annotation size. Optional `drawing_bounds` use native absolute `f32` broad-phase coordinates, including when a Bevy origin is active. The gizmo plugin streams primitives directly from Box2D.

## Headless examples

From a repository checkout with the Box2D submodule initialized, run each with `cargo run -p bevy_boxdd --example <name>`.

| Example | Demonstrates |
| --- | --- |
| `falling_box` | Spawn and simulate a dynamic body |
| `revolute_motor` | Update a revolute motor in place |
| `queries` | Ray, overlap, shape cast, capsule mover, and debug commands |
| `contact_and_sensor_events` | Opt-in messages and a despawned visitor |
| `chain_terrain` | Open terrain, per-segment materials, and polygon contours |
| `buoyancy` | Water and wind acting on a floating body |
| `child_colliders` | Compound shape ownership and removal |

See [MIGRATION.md](MIGRATION.md) for upgrade notes (including Bevy 0.20 and Box2D 3.3-dev changes).
