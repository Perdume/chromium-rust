# Boa integration changes

Sources come from the MIT-licensed [boa_engine 0.22.0](https://github.com/boa-dev/boa/tree/337a3668a0dc86dd401ea20906e782249a64a228/core/engine)
crate. The published crate SHA-256 is
`5d6aaf7fdc4299df68adb67e1a5440a51d34630a1f5271b9698fd74bc97b60d9`.
The normalized Cargo manifest omits the external test and benchmark targets.
The application builds this Rust dependency from source without modifying the Cargo cache.

## Exception unwinding

In `src/vm/mod.rs` at `handle_throw`, when the VM
unwinds one or more calls to reach the frame entered by a host callback,
restore that frame's stack and environment boundary just as for an exception
thrown directly in the entry frame. A host can turn that exception into a
rejected promise while its JS caller is still evaluating a function argument.
The caller then needs the original arguments and callee still on its stack.

The regression test is `nested_callback_throw_preserves_caller` in the worker.
Run it with `cargo test --locked --manifest-path script/Cargo.toml nested_callback_throw_preserves_caller`.

## WebAssembly memory buffers

The host can assign a detach key and test transferability through
`src/builtins/array_buffer/mod.rs`. The serializer checks the entire transfer
list before detaching any buffers. Memory growth uses the host key to detach
the old private buffer. JavaScript transfer operations use the undefined key.

In `src/builtins/array_buffer/shared.rs`, fixed-length buffers can share the
same atomic allocation while exposing different lengths. The maximum visible
length of each fixed prefix is also its byte length. A growable input cannot
produce a fixed prefix. The host keeps the full allocation private.

Run `cargo test --locked --test scripts wasm_memory` for buffer lifetime,
aliasing, growth, transfer and JavaScript API coverage.
