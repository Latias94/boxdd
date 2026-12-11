# WASM Smoke Test

`wasm-smoke` is a small Rust `cdylib` for `wasm32-unknown-unknown`. Its `wasm_smoke_test` export builds and steps a Box2D world, exercises the pull-model scheduler, checks the state hash, and verifies ray, AABB overlap, debug draw, pre-solve, and `DynamicTree` callbacks.

With a Wasm-capable Clang and Node.js on `PATH`, run from the repository root.

```sh
git submodule update --init --recursive
rustup target add wasm32-unknown-unknown
cargo run -p xtask -- verify-wasm
```

The Node runner checks zero imports and executes the export in both precision builds. [Toolchain and linking details](../docs/platforms/wasm.md)
