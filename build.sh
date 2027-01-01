#!/bin/sh
# Separate dependency graphs: Boa and Parley require different ICU4X minor releases.
set -eu
cd "$(dirname "$0")"
cargo build --locked --release --manifest-path script/Cargo.toml --target-dir script/target
cargo build --locked --release --target-dir target
# A running browser can start a worker during a rebuild. Publish the
# executable only after both the bytes and the mode are ready.
worker=$(mktemp target/release/.chromium-rust-js.XXXXXX)
trap 'rm -f "$worker"' EXIT
install -m755 script/target/release/chromium-rust-js "$worker"
mv -f "$worker" target/release/chromium-rust-js
