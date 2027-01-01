# Boa exception unwinding

Sources come from the MIT-licensed [boa_engine 0.22.0](https://github.com/boa-dev/boa/tree/337a3668a0dc86dd401ea20906e782249a64a228/core/engine)
crate. The published crate SHA-256 is
`5d6aaf7fdc4299df68adb67e1a5440a51d34630a1f5271b9698fd74bc97b60d9`.
The normalized Cargo manifest omits the external test and benchmark targets.
The application builds this Rust dependency from source without modifying the Cargo cache.

Only `src/vm/mod.rs` differs under src. In `handle_throw`, when the VM
unwinds one or more calls to reach the frame entered by a host callback,
restore that frame's stack and environment boundary just as for an exception
thrown directly in the entry frame. A host can turn that exception into a
rejected promise while its JS caller is still evaluating a function argument.
The caller then needs the original arguments and callee still on its stack.

The regression test is `nested_callback_throw_preserves_caller` in the worker.
Run it with `cargo test --locked --manifest-path script/Cargo.toml nested_callback_throw_preserves_caller`.
