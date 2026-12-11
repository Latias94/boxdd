# Rustdoc Checklist

Use the checked-out Rust definitions and pinned Box2D headers when documenting APIs. The safe wrapper defines the Rust ownership and callback rules. [FFI lifetime rules](ffi-lifetime-audit.md)

- Show world creation with `World::new(WorldDef::default())` and borrow through the world when using IDs.
- Describe the `Option`, `Result`, or panic behavior of each API where relevant.
- Distinguish absolute `Position` and `WorldTransform` values from `f32` local vectors and rotations.
- Document callback threading, lifetime, and panic behavior where it affects the caller.
- Compile examples and review feature-dependent documentation in both precision modes.
