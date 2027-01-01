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

The host can bind memory buffers and test transferability through
`src/builtins/array_buffer/mod.rs`. The serializer checks the entire transfer
list before detaching any buffers. Growing fixed private memory or changing its wrapper type uses the host key
to detach the old private buffer. Resizable private memory keeps the same wrapper. JavaScript transfer operations use the undefined key.

In `src/builtins/array_buffer/shared.rs`, fixed-length buffers can share the
same atomic allocation while exposing different lengths. The maximum visible
length of each fixed prefix is also its byte length. The WebAssembly backing store has one
atomic size shared by all growable wrappers. A fixed wrapper exposes only the
prefix visible when it was created. The host keeps the full allocation private.

Both resize paths check the declared maximum, the worker limit, whole-page
alignment and monotonic growth. The fixed buffer check precedes argument
conversion. The byte length and detached state are checked after conversion
because invoking valueOf can reenter the host and change either.

Run `cargo test --locked --test scripts wasm_memory` for buffer lifetime,
aliasing, growth, transfer and JavaScript API coverage.

## Structured clone

The host reads the original RegExp source and flags in
`src/builtins/regexp/mod.rs`, and checks bounds and automatic lengths
through `src/builtins/typed_array/object.rs` and `src/builtins/dataview/mod.rs`.
These methods use internal data without calling JS getters.

In `src/builtins/array_buffer/mod.rs`, expose the optional declared maximum.
A resizable copy can have a maximum larger than the allocation it currently
owns. Resize and transfer check capacity with fallible reservation before
growing. A failed transfer restores the input allocation.

Run `cargo test --locked --test scripts clone::` for the Window WPT fixture
and the local graph and reentrancy tests.

## Response body snapshots

`JsSharedArrayBuffer::copy_fixed_range` in
`src/object/builtins/jssharedarraybuffer.rs` checks the internal backing
length mode and copies the selected view with Boa's atomic byte loads.
It exposes no mutable slice to the worker.

## Classic script fetch options

In `src/script.rs`, `Script::parse_with_host_defined` accepts a host metadata
table when constructing a script record. The existing `parse` entry point
supplies the same empty table as before. The browser uses this field to
associate a response base URL and a browser-issued identifier with each
external classic script. An import in a callback can then use its declaring
script's fetch options even after document.currentScript has changed.
