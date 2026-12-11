# Migrating to the Box2D 3.3-dev Bevy integration

| Previous API | Replacement |
| --- | --- |
| `BoxddPhysicsPlugin::new(foundation, settings)` | `BoxddPhysicsPlugin::default()` with `.with_gravity()`, `.with_worker_count()`, `.with_sub_steps()`, `.with_length_units_per_meter()`, and `.with_event_interests()` as needed |
| `NonSend<BoxddPhysicsContext>` | `Res<BoxddPhysicsWorld>` for queries and `ResMut<BoxddPhysicsWorld>` for native mutation |
| Mandatory `BoxddWorldOrigin` conversions | Pass `Vec2` directly. Install `BoxddWorldOrigin` for a custom frame and call `rebase()` to change it. |
| `Collider::rectangle(half_width, half_height)` | `Collider::rectangle(full_width, full_height)` or `Collider::from_half_extents(Vec2::new(half_width, half_height))` |
| `PhysicsMaterial` surface fields | `PhysicsMaterial::surface` uses `boxdd::SurfaceMaterial` |
| `JointDescriptor` and `JointKind` | A typed joint component with `JointConfig` and body-local frames |
| `BoxddBody`, `BoxddShape`, and `BoxddJoint` handle components | `entity_body`, `entity_shape`, and `entity_joint` lookups on `BoxddPhysicsWorld` |
| `BoxddJointEventMessage` | `BoxddJointMessage` |
| `TransformSyncMode` | Edit poses before `Prepare` and read the simulated `Transform` after `Writeback` |
| `BoxddPhysicsSet::Validate`, `Reconcile`, and the intermediate synchronization sets | `Prepare`, `Rebase`, `Step`, and `Writeback` |

Use local anchors when creating joint entities. For a Bevy-space anchor, call `JointConfig::at_world_anchor(&physics.world(), ...)` after both bodies have been prepared. Use `MotionLockJoint` for per-axis linear locks and `BodySettings::fixed_rotation` to lock a body's rotation. Joint components remap body entities when cloned with Bevy's entity mapper.

Save game state using application-owned ECS data in place of the removed snapshot ticket queue and restore messages. Use `world()` to take a scoped `BoxddWorldRead` and `world_mut()` for exclusive native access. Run Bevy-space queries through the guard while it is live. Use `.raw()` for native queries such as `cast_ray_closest` that share a name with a Bevy-space query.

Velocity components carry both authored input and simulation output. Write a new value to set velocity once. Use `ExternalForce` or `ExternalTorque` for a persistent force. To access render-independent debug geometry, call `debug_draw_collect` from a shared resource borrow.

Propagate the `Result` from `ChainCollider::from_polygons` before unpacking the status and contours. Open chains accept two or more points, and closed loops accept three or more counterclockwise points. Default impulses wake the body. Set `wake` to `false` or use `new_sleeping` for an impulse that only applies when the body is awake.

Use `local_transform(origin)` and `local_point(origin)` on spatial messages to project the recorded absolute coordinates into your current frame. Move gizmo visibility and line settings to `BoxddGizmoConfigGroup` in Bevy's `GizmoConfigStore`.
