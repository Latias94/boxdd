# Updating Upstream Box2D

The submodule at `boxdd-sys/third-party/box2d` pins upstream Box2D. The unmodified C source, checked-in Rust bindings, and API inventory are reviewed together. Install libclang to refresh the bindings.

1. Check out the new upstream revision within the submodule. Review the public headers and upstream C source list alongside `boxdd-sys/build.rs`.
2. Run `cargo run -p xtask -- bindgen-sync`. The command regenerates `boxdd-sys/src/bindings_single.rs` and `boxdd-sys/src/bindings_double.rs`. Review both diffs.
3. Run `cargo run -p xtask -- api-inventory`. The refresh retains existing dispositions, removes deleted exports, and marks new exports `planned`. Review each new function and run `cargo run -p xtask -- api-inventory --check`.
4. Run `cargo run -p xtask -- verify` to cover both ABI probes, `abi-ctest`, native behavior, and Wasm callbacks in both precisions. [Verification prerequisites](ci.md)
5. Include the new submodule revision, bindings, inventory, and corresponding wrapper changes in the same update.

The inventory has one entry per `B2_API` function. Use `safe` for a function reached through the safe wrapper, `sys-only` for deliberate raw FFI, and `planned` for deferred wrapper work. `--check` compares the revision and function set. ABI probes and behavioral tests check the compiled implementation.
