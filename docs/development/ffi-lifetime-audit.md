# FFI Lifetime Rules

- `World` owns the native world and its callback registrations. It is `Send` and `!Sync`. The owner can move between threads between steps.
- IDs carry a world token. Resolve them through the owning world before dereferencing them. Reads borrow `&World`, while mutation borrows `&mut World`. User data owned by the safe wrapper lives in Rust.
- Query, tree, and debug-draw callbacks borrow context for one C call. Keep callback borrows local to that invocation, including borrowed primitive buffers supplied by Box2D.
- World callbacks may run on native physics workers. Captured state must be `Send + Sync + 'static`. Pass values and IDs across the callback boundary and perform world operations after the call returns.
- Callback trampolines contain unwinding panics before they cross C. The abort-only probe verifies that a panic under `panic=abort` terminates the process during a callback.
- `step_with` scopes tasks to one batch and completes skipped tasks before advancing Box2D. Keep all task execution within that scope.

When adding a wrapper, review ID validation, context ownership, thread affinity, and callback panic behavior. Exercise C/Rust ABI tests in both precisions and check callback routes on Wasm. [CI and local checks](ci.md)
