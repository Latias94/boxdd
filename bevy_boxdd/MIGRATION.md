# Migration Guide

## Migrating from 0.7 to 0.8 (Bevy 0.20)

- Upgrade Bevy dependencies from `0.19` to `0.20` (`0.20.x`). `bevy_math 0.20` now uses `glam 0.33`, matching `boxdd`.
- Import `Aabb2d` (used by `overlap_aabb` and `BoxddDebugDrawCommand::Bounds`) from `bevy_shape::Aabb2d` (or `bevy::prelude::Aabb2d`) instead of `bevy_math::bounding::Aabb2d`, matching Bevy 0.20's `bevy_shape` crate split.
- `boxdd` and `boxdd-sys` carry no API changes in `0.8.0` and bump in lockstep with `bevy_boxdd`.

## Migrating from 0.6 to 0.7 (Box2D 3.3-dev)

| Previous API | Replacement |
| --- | --- |
| `BoxddPhysicsPlugin::new(foundation, settings)` | `BoxddPhysicsPlugin::default()` with `.with_gravity()`, `.with_worker_count()`, `.with_sub_steps()`, `.with_length_units_per_meter()`, and `.with_event_interests()` as needed |
| `NonSend<BoxddPhysicsContext>` | `Res<BoxddPhysicsWorld>` for queries and `ResMut<BoxddPhysicsWorld>` for native mutation |
| Mandatory `BoxddWorldOrigin` conversions | Pass `Vec2` directly. Install `BoxddWorldOrigin` for a custom frame and call `rebase()` to change it. |
| `Collider::rectangle(half_width, half_height)` | `Collider::rectangle(full_width, full_height)` or `Collider::from_half_extents(Vec2::new(half_width, half_height))` |
| `PhysicsMaterial` surface fields | `PhysicsMaterial::surface` uses `boxdd::SurfaceMaterial` |
| `JointDescriptor` and `JointKind` | A typed joint component with `JointConfig` and body-local frames |
| `BoxddBody`, `BoxddShape`, and `BoxddJoint` handle components | `entity_body`, `entity_shape`, and `entity_joint` lookups on `BoxddPhysicsWorld` |
| `BoxddStepSettings::sub_step_count` | `BoxddStepSettings::sub_steps` |
| `BoxddErrorMessage` and `BoxddErrorPolicy` | Invalid authored definitions log warnings and retain valid bindings or skip creation |
| `CompletedStep` | Systems ordered after `BoxddPhysicsSet::Writeback` |
| `LinearImpulse::new_sleeping`, `AngularImpulse::new_sleeping` | `without_waking` |
| `JointConfig::at_world_anchor` returning `Option` | `boxdd::Result<JointConfig>` |
| `World::create_body` | `World::try_create_body` for recoverable errors, or `create_body` for the panicking convenience API |
| `BoxddJointEventMessage` | `BoxddJointMessage` |
| `TransformSyncMode` | Edit poses before `Prepare` and read the simulated `Transform` after `Writeback` |
| `BoxddPhysicsSet::Validate`, `Reconcile`, and the intermediate synchronization sets | `Prepare`, `Rebase`, `Step`, and `Writeback` |

The default fixed rate changes from 60 Hz to Bevy’s `Time<Fixed>` default of 64 Hz. To preserve 60 Hz, insert a fixed clock before running the app:

```rust
use bevy_time::{Fixed, Time};
app.insert_resource(Time::<Fixed>::from_hz(60.0));
```
 The step uses the consumed fixed delta when available.

Use local anchors when creating joint entities. For a Bevy-space anchor, call `JointConfig::at_world_anchor(&physics.world(), ...)` after both bodies have been prepared. Use `MotionLockJoint` for per-axis linear locks and `BodySettings::fixed_rotation` to lock a body's rotation. Joint components remap body entities when cloned with Bevy's entity mapper.

Save game state using application-owned ECS data in place of the removed snapshot ticket queue and restore messages. Use `world()` to take a scoped `BoxddWorldRead` and `world_mut()` for exclusive native access. Run Bevy-space queries through the guard while it is live. Use `.raw()` for native queries such as `cast_ray_closest` that share a name with a Bevy-space query.

Velocity components carry both authored input and simulation output. Write a new value to set velocity once. Use `ExternalForce` or `ExternalTorque` for a persistent force. To access render-independent debug geometry, call `debug_draw_collect` from a shared resource borrow.

Propagate the `Result` from `ChainCollider::from_polygons` before unpacking the status and contours. Open chains accept two or more points, and closed loops accept three or more points (counterclockwise outer contours, clockwise cavities). Default impulses wake the body. Set `wake` to `false` or use `without_waking` for an impulse that only applies when the body is awake.

Use `local_transform(origin)` and `local_point(origin)` on spatial messages to project the recorded absolute coordinates into your current frame. Move gizmo visibility and line settings to `BoxddGizmoConfigGroup` in Bevy's `GizmoConfigStore`.
