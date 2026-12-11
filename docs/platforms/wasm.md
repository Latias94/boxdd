# Single-Module WebAssembly

`boxdd` builds for Rust's `wasm32-unknown-unknown` target. A Wasm-capable Clang compiles the vendored Box2D C sources and the in-tree `boxdd-sys/wasm-shim`. The build script packages those objects as a static archive, and Rust links it into the application's `.wasm`. The shim supplies the small C runtime surface needed by Box2D, while the upstream sources remain unmodified.

The smoke crate produces one module with zero imports. C and Rust share the same linear memory and indirect-function table, so query closures, debug drawing, pre-solve, and dynamic-tree callbacks run directly in the module. The Wasm world runs with one worker and the scalar solver. `step_with` can still execute pull-model batches synchronously.

Raw `boxdd-sys` callers must keep `workerCount <= 1` when using Box2D's built-in pthread scheduler, which is single-threaded on `wasm32-unknown-unknown`. To drive stepping manually, use the pull-model `b2World_BeginStep` and `b2World_ContinueStep` and execute each task batch synchronously.

## Run the Smoke Test

Install Node.js and a Wasm-capable Clang. If needed, set `CC_wasm32_unknown_unknown` to the Clang executable.

```sh
git submodule update --init --recursive
rustup target add wasm32-unknown-unknown
cargo run -p xtask -- verify-wasm
```

`verify-wasm` builds the same `cdylib` first with default precision and then with `double-precision`. For each build, Node asserts an empty import list, instantiates with `{}`, and passes the expected precision to `wasm_smoke_test`. The smoke test checks precision, motion, contact resolution, the state hash, chain creation, buoyancy, and callbacks, including shared world lookups inside ray callbacks, closure friction mixers, graph colors, explosions, negative-zero formatting, and joint force labels. [Smoke source](../../examples-wasm/wasm-smoke)

An application can export its own functions or add host integration such as rendering. The import list then depends on the application and its dependencies.
