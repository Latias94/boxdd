# Updating Upstream Box2D

The submodule at `boxdd-sys/third-party/box2d` pins upstream Box2D. The unmodified C source, checked-in Rust bindings, and API inventory are reviewed together. Install libclang to refresh the bindings.

1. Check out the new upstream revision within the submodule. Review the public headers and upstream C source list alongside `boxdd-sys/build.rs`.
2. Run `cargo run --locked -p xtask -- bindgen-sync`. The command regenerates `boxdd-sys/src/bindings_single.rs` and `boxdd-sys/src/bindings_double.rs`. Review both diffs.
3. Run `cargo run --locked -p xtask -- api-inventory`. The refresh retains existing dispositions, removes deleted exports, and marks new exports `planned`. Review each new function and run `cargo run --locked -p xtask -- api-inventory --check`.
4. Run `cargo run --locked -p xtask -- verify` to run the C/Rust ABI probe, `abi-ctest`, native test suites, and Wasm smoke tests in both precisions. [Verification prerequisites](ci.md)
5. Include the new submodule revision, bindings, inventory, and corresponding wrapper changes in the same update.

The inventory has one entry per `B2_API` function.

- `safe` means the function has a public safe Rust wrapper or a safe Rust equivalent. `ShapeProxy::offset` provides the safe equivalent of `b2MakeOffsetProxy`.
- `sys-only` means the function is deliberately exposed only through raw FFI in `boxdd-sys`. `b2World_IsValid` is `sys-only` because a safe `World` owns a live Box2D world until it is dropped.
- `planned` tracks deferred wrapper work and is the initial disposition for new exports.

`api-inventory --check` compares the recorded upstream revision with the checked-out commit of the pinned Box2D submodule. It requires an exact match between the inventory and the public `B2_API` function names in `include/box2d`, and verifies that both checked-in bindings declare every inventoried function. It accounts for the double-precision name `b2CreateWorldDoublePrecision`. ABI probes and behavioral tests validate the compiled implementation.
