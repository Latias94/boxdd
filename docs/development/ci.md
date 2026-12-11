# CI and Local Checks

Initialize the Box2D submodule and install a C17 compiler and `cargo-nextest`. The repository uses the toolchain in `rust-toolchain.toml`. Install Clang with Wasm support, Node.js, and the Rust Wasm target for the full check. [WASM setup](../platforms/wasm.md)

```sh
git submodule update --init --recursive
rustup target add wasm32-unknown-unknown
cargo run -p xtask -- verify
```

`verify` runs the C/Rust ABI probe and `abi-ctest`, core nextest suites, and callback panic-abort probe in both precisions. It also checks valid and invalid precision combinations, the public API inventory, and both Wasm smoke builds. Run `verify --native` to execute the native checks alone or `verify-wasm` to execute only the Wasm check.

Run the formatting and tooling checks independently.

```sh
cargo fmt --all -- --check
cargo clippy -p xtask -p boxdd-wasm-smoke --all-targets -- -D warnings
cargo test -p xtask
cargo run -p xtask -- api-inventory --check
```

CI runs the native suite on Linux, macOS, and Windows. Linux also tests release validation with the scalar solver, checks both sets of bindings against the API inventory, and verifies that the package includes the vendored C sources, headers, and Wasm shim. The Linux jobs run formatting, Clippy, the locked workspace and docs.rs checks, and both the Wasm bindgen and Node smoke tests. Pages deploys `docs/pages` directly. [CI workflow](../../.github/workflows/ci.yml) · [Pages workflow](../../.github/workflows/pages.yml)
