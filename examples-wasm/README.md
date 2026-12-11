# WASM Smoke Test

`wasm-smoke` is a small Rust `cdylib` for `wasm32-unknown-unknown`. Its `wasm_smoke_test` export checks the expected precision, builds and steps a Box2D world, and exercises the pull-model scheduler, state hashing, chain creation, and buoyancy. It verifies ray, AABB overlap, debug draw, pre-solve, and `DynamicTree` callbacks, including shared world lookups inside ray callbacks, closure friction mixers, graph colors, explosions, negative-zero formatting, and small forces in joint debug labels.

With a Wasm-capable Clang and Node.js on `PATH`, run from the repository root.

```sh
git submodule update --init --recursive
rustup target add wasm32-unknown-unknown
cargo run -p xtask -- verify-wasm
```

The Node runner checks zero imports and executes the export in both precision builds. [Toolchain and linking details](../docs/platforms/wasm.md)
