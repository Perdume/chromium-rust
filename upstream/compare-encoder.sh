#!/bin/sh
# Build only the isolated Blink decisions, never link them into the browser.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/modules/encoding/text_encoder_stream.cc"
sed -n '/^  bool Encode16BitString(/,/^  }/p' "$src" >"$tmp/encoder.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/encoder-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_ENCODER_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    blob::streams::codec::blink_chunk_boundaries -- --exact --ignored --nocapture
