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

Use local anchors when creating joint entities. For a world-space anchor, call `JointConfig::at_world_anchor` after the two bodies have been prepared. Use `MotionLockJoint` for per-axis linear locks and `BodySettings::fixed_rotation` to lock a body's rotation.

The snapshot ticket queue and restore messages have been removed. Save game state using application-owned ECS data. Use `world()` for scoped access to the `boxdd::World` and `world_mut()` for exclusive access.

Velocity components carry both authored input and simulation output. Write a new value to set velocity once. Use `ExternalForce` or `ExternalTorque` for a persistent force. To access render-independent debug geometry, call `debug_draw_collect` from a shared resource borrow.
