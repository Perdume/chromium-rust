#!/bin/sh
# Build only the isolated Blink decisions, never link them into the browser.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
streams="$ref/third_party/blink/renderer/core/streams"
sed -n '
/^std::optional<double> ReadableStreamDefaultController::GetDesiredSize(/,/^}/p
/^bool ReadableStreamDefaultController::CanCloseOrEnqueue(/,/^}/p
/^bool ReadableStreamDefaultController::ShouldCallPull(/,/^}/p
' "$streams/readable_stream_default_controller.cc" >"$tmp/controller.inc"
sed -n '/^  const size_t max_bytes_to_copy = std::min(/,/^  \/\/ 10\. Let queue be/p' \
    "$streams/readable_byte_stream_controller.cc" >"$tmp/fill.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/streams-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_STREAM_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    blob::streams::blink_decisions -- --exact --ignored --nocapture
