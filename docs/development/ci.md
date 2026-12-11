# CI and Local Checks

Initialize the Box2D submodule and install a C17 compiler and `cargo-nextest`. The repository uses the toolchain in `rust-toolchain.toml`. Install Clang with Wasm support, Node.js, and the Rust Wasm target for the full check. [WASM setup](../platforms/wasm.md)

```sh
git submodule update --init --recursive
rustup target add wasm32-unknown-unknown
cargo run --locked -p xtask -- verify
```

`verify` runs the native checks, checks the public API inventory, and builds and runs the single- and double-precision zero-import Wasm smoke modules in Node. Use `verify --native` for the native checks or `verify-wasm` for the Wasm smoke tests. These commands pass `--locked` to their Cargo subprocesses.

Native verification runs the following checks.

- The C/Rust ABI probe, `abi-ctest`, and callback panic-abort probe in both precisions.
- Nextest suites for `boxdd-sys`, `boxdd`, and `bevy_boxdd` in both precisions, plus the `boxdd` interop suite with `serde,mint,nalgebra,glam,bytemuck` in both precisions.
- `xtask` unit tests and doctests for `boxdd` and `bevy_boxdd`.
- `cargo check` for all workspace targets and for all `bevy_boxdd` targets with all its features enabled.
- Execution of the seven headless `bevy_boxdd` examples `falling_box`, `revolute_motor`, `queries`, `contact_and_sensor_events`, `chain_terrain`, `buoyancy`, and `child_colliders`.
- Precision contract checks for compatible configurations, mixed Rust dependencies, and external C precision overrides.

Run the formatting and tooling checks independently.

```sh
cargo fmt --all -- --check
cargo clippy --locked -p boxdd-sys -p xtask --all-targets -- -D warnings
cargo test --locked -p xtask
cargo run --locked -p xtask -- api-inventory --check
```

CI runs native verification on Linux, macOS, and Windows. The Linux native job also runs release nextest with `validate,disable-simd` across `boxdd-sys`, `boxdd`, and `bevy_boxdd`. The Linux lint and Wasm jobs run formatting, locked Clippy and workspace checks, the docs.rs build, API inventory and package checks, and both precisions of the Wasm library checks, bindgen checks, and Node smoke tests. [CI workflow](../../.github/workflows/ci.yml)

The Pages workflow deploys the static files in `docs/pages` from protected `main`. It runs on pushes to `main` that change those files or the Pages workflow, and supports manual dispatch. [Pages workflow](../../.github/workflows/pages.yml)
