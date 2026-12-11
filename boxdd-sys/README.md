# boxdd-sys

[![Crates.io](https://img.shields.io/crates/v/boxdd-sys)](https://crates.io/crates/boxdd-sys)
[![Docs.rs](https://docs.rs/boxdd-sys/badge.svg)](https://docs.rs/boxdd-sys)

Raw Rust FFI for Box2D 3.3-dev at revision `1b7aa84014e40caeb90cd80523d08f1473a2ebbc`. The build compiles the unmodified vendored C sources into a static library with `cc` and selects the checked-in bindings for the same precision. Use `boxdd` for safe world ownership and callbacks. [Safe Rust API](https://docs.rs/boxdd)

## Build

From a Git checkout, initialize the Box2D submodule and use a C17 compiler. Crates.io packages include the C sources.

```sh
git submodule update --init --recursive
cargo check -p boxdd-sys
```

| Cargo feature | Effect |
| --- | --- |
| `double-precision` | Select `f64` world coordinates in the C and Rust ABI. Local math stays `f32`. |
| `disable-simd` | Use the scalar C solver. |
| `validate` | Enable Box2D validation and assertions in debug and release builds. |
| `bindgen` | Generate bindings from the pinned headers using libclang. |

If using `boxdd`, enable `double-precision` on that dependency so it forwards to `boxdd-sys`. For raw FFI, use the selected `boxdd_sys::ffi` definitions and observe Box2D's lifetime, synchronization, and callback contracts. The ABI and serialized snapshot or recording data are tied to the revision and precision.

The `validate` feature defines `BOX2D_VALIDATE=1` and `B2_ENABLE_ASSERT=1` and undefines `NDEBUG` when compiling the vendored C sources. `ffi::B2_ENABLE_VALIDATION` reflects the selected Cargo feature.

On native targets, `BOX2D_LIB_DIR` can point to a caller-supplied static `box2d` library. It must match the pinned headers, precision, validation setting, and target ABI.

## WebAssembly

Build with the Rust `wasm32-unknown-unknown` target and a Wasm-capable Clang. The C library uses the local `wasm-shim` and links into the Rust module. C and Rust share memory and the indirect-function table for callbacks. [WASM guide](https://github.com/Latias94/boxdd/blob/main/docs/platforms/wasm.md)

Raw callers must keep `workerCount <= 1` when using Box2D's built-in pthread scheduler, which is single-threaded on bare Wasm. To drive stepping manually, use the pull-model `b2World_BeginStep` and `b2World_ContinueStep` and execute each task batch synchronously.

## Refresh Bindings

Run `cargo run -p xtask -- bindgen-sync` from the repository root with libclang installed. It refreshes both precision bindings using the `x86_64-unknown-linux-gnu` Clang target. [Upstream update checklist](https://github.com/Latias94/boxdd/blob/main/docs/development/upstream-sync.md)

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Vendored Box2D is MIT-licensed. [Upstream Box2D](https://github.com/erincatto/box2d)
