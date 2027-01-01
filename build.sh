#!/bin/sh
# Separate dependency graphs: Boa and Parley require different ICU4X minor releases.
set -eu
cd "$(dirname "$0")"
cargo build --locked --release --manifest-path script/Cargo.toml --target-dir script/target
cargo build --locked --release --target-dir target
install -m755 script/target/release/chromium-rust-js target/release/chromium-rust-js
